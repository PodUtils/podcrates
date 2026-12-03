// **OpenSSL 3.5 or later through Python's `ssl`**, a TLS stack that the
// crate did not write and whose default groups put X25519MLKEM768 first.
// Included by the tests of the hybrid group; not a test target of its own.
// A host whose python3 has an older OpenSSL, or no python3, says that the
// check did not run; `POD_TLS_TEST_PYTHON_ML_KEM` set makes that a failure.

use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Each Python socket times out after this many seconds.
const LIMIT_S: u32 = 10;

const SERVER: &str = r#"
import socket, ssl, sys
socket.setdefaulttimeout(float(sys.argv[3]))
ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
ctx.minimum_version = ssl.TLSVersion.TLSv1_3
ctx.load_cert_chain(sys.argv[1], sys.argv[2])
s = socket.socket()
s.bind(("127.0.0.1", 0))
s.listen(1)
print(s.getsockname()[1], flush=True)
c, _ = s.accept()
t = ctx.wrap_socket(c, server_side=True)
line = b""
while not line.endswith(b"\n"):
    part = t.recv(64)
    if not part:
        break
    line += part
t.sendall(line.upper())
t.close()
"#;

const CLIENT: &str = r#"
import socket, ssl, sys
socket.setdefaulttimeout(float(sys.argv[5]))
ctx = ssl.create_default_context(cafile=sys.argv[4])
ctx.minimum_version = ssl.TLSVersion.TLSv1_3
s = socket.create_connection((sys.argv[1], int(sys.argv[2])))
t = ctx.wrap_socket(s, server_hostname=sys.argv[3])
if t.recv(1) != b"x":
    sys.exit("no byte from the server")
t.close()
"#;

/// A python3 whose `ssl` has OpenSSL 3.5 or later.
pub struct Python;

pub fn with_ml_kem() -> Option<Python> {
    let probe = Command::new("python3")
        .args(["-I", "-c", "import ssl, sys; sys.exit(0 if ssl.OPENSSL_VERSION_INFO >= (3, 5) else 1)"])
        .stdin(Stdio::null())
        .output();
    if probe.is_ok_and(|out| out.status.success()) {
        return Some(Python);
    }
    if std::env::var_os("POD_TLS_TEST_PYTHON_ML_KEM").is_some() {
        panic!("POD_TLS_TEST_PYTHON_ML_KEM is set, and python3 has no ssl of OpenSSL 3.5 or later");
    }
    eprintln!("did not run: python3 has no ssl of OpenSSL 3.5 or later");
    None
}

/// A directory of the temporary directory, removed when it is dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Scratch, String> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("pod-tls-python-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Scratch(dir))
    }

    fn file(&self, name: &str, text: &str) -> Result<String, String> {
        let path = self.0.join(name);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path.display().to_string())
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A Python server for one connection: it reads a line and sends it back
/// in upper case. Stopped when it is dropped.
pub struct Server {
    child: Child,
    pub addr: SocketAddr,
    _files: Scratch,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Python {
    /// A server that presents `leaf` with `key` (PEM).
    pub fn server(&self, leaf: &str, key: &str) -> Result<Server, String> {
        let files = Scratch::new()?;
        let (leaf, key) = (files.file("leaf.pem", leaf)?, files.file("key.pem", key)?);
        let mut child = Command::new("python3")
            .args(["-I", "-c", SERVER, &leaf, &key, &LIMIT_S.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("python3: {e}"))?;
        let mut line = String::new();
        let stdout = child.stdout.take().ok_or("no stdout")?;
        BufReader::new(stdout).read_line(&mut line).map_err(|e| format!("the port: {e}"))?;
        let port: u16 = line.trim().parse().map_err(|_| format!("no port: {line:?}"))?;
        Ok(Server { child, addr: SocketAddr::from(([127, 0, 0, 1], port)), _files: files })
    }

    /// A client of `addr` under `name` that trusts `ca` (PEM) and reads one
    /// byte; blocking.
    pub fn client(&self, addr: SocketAddr, name: &str, ca: &str) -> Result<(), String> {
        let files = Scratch::new()?;
        let ca = files.file("ca.pem", ca)?;
        let out = Command::new("python3")
            .args(["-I", "-c", CLIENT, &addr.ip().to_string(), &addr.port().to_string(), name, &ca])
            .arg(LIMIT_S.to_string())
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("python3: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!("the Python client: {}", String::from_utf8_lossy(&out.stderr).trim()))
        }
    }
}
