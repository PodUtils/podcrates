// **A TLS peer of Go's crypto/tls with X25519MLKEM768 alone**
// (`tests/go/peer/main.go`, Go 1.24 or later), a TLS stack that the crate
// did not write. Included by the tests of the hybrid group; not a test
// target of its own. A host with no `go`, or an older one, says that the
// check did not run; `POD_TLS_TEST_GO` set makes that a failure (the step
// of CI after its Go).

use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The peer, built once for each run of the tests, in the target directory.
pub struct Go(PathBuf);

pub fn peer() -> Option<&'static Go> {
    static BUILT: OnceLock<Result<Go, String>> = OnceLock::new();
    match BUILT.get_or_init(build) {
        Ok(go) => Some(go),
        Err(why) if std::env::var_os("POD_TLS_TEST_GO").is_some() => {
            panic!("POD_TLS_TEST_GO is set, and the Go peer is not there: {why}")
        }
        Err(why) => {
            eprintln!("did not run: {why}");
            None
        }
    }
}

fn build() -> Result<Go, String> {
    let version = Command::new("go").arg("version").stdin(Stdio::null()).output().map_err(|e| format!("go: {e}"))?;
    let version = String::from_utf8_lossy(&version.stdout).into_owned();
    // "go version go1.24.7 linux/amd64": X25519MLKEM768 is in crypto/tls
    // from Go 1.24.
    let minor = version
        .split_whitespace()
        .nth(2)
        .and_then(|v| v.strip_prefix("go1."))
        .and_then(|v| v.split('.').next())
        .and_then(|v| v.parse::<u32>().ok());
    if !minor.is_some_and(|m| m >= 24) {
        return Err(format!("no Go 1.24 or later: {}", version.trim()));
    }
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/go/peer/main.go");
    // One name, so that the runs leave one binary; `go build` writes it
    // by a rename.
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pod-tls-go-peer");
    let built = Command::new("go")
        .arg("build")
        .arg("-o")
        .arg(&out)
        .arg(&source)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("go build: {e}"))?;
    if !built.status.success() {
        return Err(format!("go build: {}", String::from_utf8_lossy(&built.stderr).trim()));
    }
    Ok(Go(out))
}

/// A directory of the temporary directory, removed when it is dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Result<Scratch, String> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("pod-tls-go-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        Ok(Scratch(dir))
    }

    fn file(&self, name: &str, text: &str) -> Result<PathBuf, String> {
        let path = self.0.join(name);
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A Go server for one connection: it reads a line and sends it back in
/// upper case. Stopped when it is dropped.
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

impl Go {
    /// A server that presents `leaf` with `key` (PEM).
    pub fn server(&self, leaf: &str, key: &str) -> Result<Server, String> {
        let files = Scratch::new()?;
        let (leaf, key) = (files.file("leaf.pem", leaf)?, files.file("key.pem", key)?);
        let mut child = Command::new(&self.0)
            .arg("server")
            .arg(&leaf)
            .arg(&key)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .spawn()
            .map_err(|e| format!("the Go peer: {e}"))?;
        let mut line = String::new();
        let stdout = child.stdout.take().ok_or("no stdout")?;
        BufReader::new(stdout).read_line(&mut line).map_err(|e| format!("the port: {e}"))?;
        let port: u16 = line.trim().parse().map_err(|_| format!("no port: {line:?}"))?;
        Ok(Server { child, addr: SocketAddr::from(([127, 0, 0, 1], port)), _files: files })
    }

    /// A client of `addr` under `name` that trusts `ca` (PEM) and reads one
    /// byte; blocking, at most 10 s for each step.
    pub fn client(&self, addr: SocketAddr, name: &str, ca: &str) -> Result<(), String> {
        let files = Scratch::new()?;
        let ca = files.file("ca.pem", ca)?;
        let out = Command::new(&self.0)
            .arg("client")
            .arg(addr.to_string())
            .arg(name)
            .arg(&ca)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("the Go peer: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            Err(format!("the Go client: {}", String::from_utf8_lossy(&out.stderr).trim()))
        }
    }
}
