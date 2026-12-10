//! A node of the stand-in tailnet: `tailscaled` in userspace networking,
//! with its state, its socket and its log in a directory of the run, the
//! CA of the run as its one root, no log sent to Tailscale, and a SOCKS5
//! server on 127.0.0.1. It joins headscale with a key file, as podssh's
//! `ts_node` of `scripts/ts-headscale-lib.sh` does in a container.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpStream};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Output};
use std::time::{Duration, Instant};

use super::{Headscale, LIMIT, Tools, command, log_file, stop, tail};
use crate::{host, listener};

/// The leaf of the socket of a node in its directory.
const SOCKET: &str = "ts.sock";

/// A node of `tailscaled` that joined the stand-in tailnet. Its drop stops
/// it and removes its directory.
pub struct Node {
    name: String,
    dir: PathBuf,
    child: Child,
    tailscale: PathBuf,
    socks5: SocketAddr,
    ipv4: Ipv4Addr,
}

impl Node {
    /// Start `tailscaled` as the node `name` in the directory of `hs`, and
    /// `tailscale up` with the key file `key`, with `--ssh` when `ssh`.
    pub(super) fn join(tools: &Tools, hs: &Headscale, name: &str, key: &Path, ssh: bool) -> Result<Node, String> {
        let dir = hs.dir().join(name);
        std::fs::create_dir_all(&dir).map_err(|e| format!("node {name}: mkdir {}: {e}", dir.display()))?;
        let (child, port) = listener::start(host::scaled(LIMIT), |port| {
            let (out, err) = log_file(&dir, "tailscaled.log");
            command(&tools.tailscaled)
                .env("SSL_CERT_FILE", hs.ca())
                .env("SSL_CERT_DIR", &dir)
                .env("TS_LOGS_DIR", &dir)
                .envs(hs.node_env().iter().map(|(k, v)| (k, v)))
                .arg("--tun=userspace-networking")
                .arg(format!("--statedir={}", dir.display()))
                .arg(format!("--socket={}", dir.join(SOCKET).display()))
                .arg("--port=0")
                .arg("--no-logs-no-support")
                .arg(format!("--socks5-server=127.0.0.1:{port}"))
                .stdout(out)
                .stderr(err)
                .spawn()
                .expect("tailscaled starts")
        })
        .map_err(|e| format!("node {name}: tailscaled: {e}\n{}", tail(&dir, "tailscaled.log")))?;
        let mut node = Node {
            name: name.to_string(),
            dir,
            child,
            tailscale: tools.tailscale.clone(),
            socks5: SocketAddr::from((Ipv4Addr::LOCALHOST, port)),
            ipv4: Ipv4Addr::UNSPECIFIED,
        };
        node.up(&hs.url(), key, ssh).map_err(|why| format!("{why}\n{}", tail(&node.dir, "tailscaled.log")))?;
        Ok(node)
    }

    /// Wait for the socket of the daemon, then `tailscale up` once, then
    /// read the IPv4 address of the node.
    fn up(&mut self, url: &str, key: &Path, ssh: bool) -> Result<(), String> {
        let socket = self.socket();
        let deadline = Instant::now() + host::scaled(LIMIT);
        while UnixStream::connect(&socket).is_err() {
            if Instant::now() >= deadline {
                return Err(format!("node {}: tailscaled did not answer on {}", self.name, socket.display()));
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let limit = host::scaled(LIMIT).as_secs();
        let mut args = vec![
            "up".to_string(),
            format!("--login-server={url}"),
            format!("--authkey=file:{}", key.display()),
            format!("--hostname={}", self.name),
            "--accept-dns=false".to_string(),
            format!("--timeout={limit}s"),
        ];
        if ssh {
            args.push("--ssh".to_string());
        }
        let out = self.tailscale(&args)?;
        if !out.status.success() {
            return Err(format!(
                "node {}: tailscale up exited with {}: {}",
                self.name,
                out.status,
                String::from_utf8_lossy(&out.stderr).trim()
            ));
        }
        let out = self.tailscale(&["ip", "-4"])?;
        let text = String::from_utf8_lossy(&out.stdout);
        self.ipv4 =
            text.trim().parse().map_err(|e| format!("node {}: tailscale ip -4 gave {text:?}: {e}", self.name))?;
        Ok(())
    }

    /// The CLI `tailscale` of this node, on its socket, with `args`.
    pub fn tailscale<S: AsRef<std::ffi::OsStr>>(&self, args: &[S]) -> Result<Output, String> {
        command(&self.tailscale)
            .arg(format!("--socket={}", self.socket().display()))
            .args(args)
            .output()
            .map_err(|e| format!("node {}: tailscale: {e}", self.name))
    }

    /// The JSON of `tailscale status --json`: `Self.PublicKey` is the node
    /// key (`nodekey:HEX`) that a DERP server admits, and each peer has its
    /// `Relay` and its `CurAddr` (empty while DERP carries the peer).
    pub fn status(&self) -> Result<serde_json::Value, String> {
        let out = self.tailscale(&["status", "--json"])?;
        serde_json::from_slice(&out.stdout).map_err(|e| format!("node {}: the status is not JSON: {e}", self.name))
    }

    /// The name of the node in the tailnet.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The socket of the local API of this `tailscaled`.
    pub fn socket(&self) -> PathBuf {
        self.dir.join(SOCKET)
    }

    /// The tailnet address of the node (100.64.0.0/10).
    pub fn ipv4(&self) -> Ipv4Addr {
        self.ipv4
    }

    /// The SOCKS5 server of the node on 127.0.0.1: a connection through it
    /// goes into the tailnet.
    pub fn socks5(&self) -> SocketAddr {
        self.socks5
    }

    /// The log of this `tailscaled`.
    pub fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("tailscaled.log")).unwrap_or_default()
    }

    /// A TCP connection to `to` through the SOCKS5 server of this node
    /// (RFC 1928, CONNECT with no authentication). `Err`: the refusal or
    /// the failure, with the reply code.
    pub fn connect(&self, to: SocketAddrV4) -> Result<TcpStream, String> {
        let fail = |e: std::io::Error| format!("node {}: SOCKS5 to {to}: {e}", self.name);
        let mut s = TcpStream::connect_timeout(&self.socks5, host::scaled(LIMIT)).map_err(fail)?;
        s.set_read_timeout(Some(host::scaled(LIMIT))).map_err(fail)?;
        s.write_all(&[5, 1, 0]).map_err(fail)?;
        let mut method = [0u8; 2];
        s.read_exact(&mut method).map_err(fail)?;
        if method != [5, 0] {
            return Err(format!("node {}: SOCKS5 to {to}: the server chose the method {method:?}", self.name));
        }
        let mut ask = vec![5, 1, 0, 1];
        ask.extend_from_slice(&to.ip().octets());
        ask.extend_from_slice(&to.port().to_be_bytes());
        s.write_all(&ask).map_err(fail)?;
        let mut reply = [0u8; 10];
        s.read_exact(&mut reply).map_err(fail)?;
        if reply[0] != 5 || reply[1] != 0 {
            return Err(format!("node {}: SOCKS5 to {to}: the reply code is {}", self.name, reply[1]));
        }
        if reply[3] != 1 {
            return Err(format!("node {}: SOCKS5 to {to}: the reply has the address type {}", self.name, reply[3]));
        }
        s.set_read_timeout(None).map_err(fail)?;
        Ok(s)
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        stop(&mut self.child);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
