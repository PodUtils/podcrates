//! A stand-in tailnet for the tests of a Tailscale node (feature
//! `headscale`): headscale, a self-hosted control server of Tailscale, with
//! its embedded DERP server and a CA of the run on 127.0.0.1, and nodes of
//! `tailscaled` in userspace networking that join it with a pre-auth key.
//! Each part is a child process of the test, and each file is in one
//! directory of the run, which [`Headscale`] removes at its drop.
//!
//! * [`Tools::find`]: the programs `headscale`, `tailscaled` and `tailscale`
//!   in the directory `POD_TESTKIT_HEADSCALE_BIN`, else in `PATH`.
//!   [`need_headscale!`](crate::need_headscale) skips a test on a host that
//!   has not all three, unless `POD_TESTKIT_HEADSCALE=required`, where a
//!   skip is a failure.
//! * [`Headscale::start`]: headscale, its user and its DERP server;
//!   [`Headscale::key`]: a pre-auth key in a file of the mode 0600;
//!   [`Headscale::join`]: a node of `tailscaled` that joins with a key file.
//! * [`Tailnet::start`]: headscale, a target node with Tailscale SSH and a
//!   peer node, each with a SOCKS5 server on 127.0.0.1.
//! * [`Headscale::start_with`]: the DERP of one outside region alone
//!   ([`Derp::Region`]) and the environment of each node, as
//!   [`ALWAYS_DERP`], for the test bed of a DERP relay.
//!
//! The contract for a consumer: `scripts/ci/headscale-tests.sh --fetch DIR`
//! puts the pinned releases of the three programs in DIR, each checked by
//! its SHA-256; the tests run with `POD_TESTKIT_HEADSCALE_BIN=DIR` and
//! `POD_TESTKIT_HEADSCALE=required`. A test gives a `tailscaled` its own
//! socket ([`Node::socket`]), the tailnet address of the target
//! ([`Node::ipv4`]) or a key file ([`Headscale::key`]).

mod config;
mod derp;
mod node;

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

pub use config::Ports;
pub use derp::{ALWAYS_DERP, Derp, Region};
pub use node::Node;

use crate::host;
use crate::listener;

/// The user of the tailnet in headscale.
pub const USER: &str = "pod";

/// The bound of each start and each wait of the stand-in.
const LIMIT: Duration = Duration::from_secs(60);

/// `POD_TESTKIT_HEADSCALE=required`: a skip of
/// [`need_headscale!`](crate::need_headscale) is a failure.
pub fn required() -> bool {
    std::env::var("POD_TESTKIT_HEADSCALE").is_ok_and(|v| v == "required")
}

/// The three programs of the stand-in tailnet.
#[derive(Clone, Debug)]
pub struct Tools {
    /// The control server.
    pub headscale: PathBuf,
    /// The daemon of a node.
    pub tailscaled: PathBuf,
    /// The CLI of a node.
    pub tailscale: PathBuf,
}

impl Tools {
    /// The programs in the directory `POD_TESTKIT_HEADSCALE_BIN`, else in
    /// `PATH`. `Err`: which program this host does not have.
    pub fn find() -> Result<Tools, String> {
        let dir = std::env::var_os("POD_TESTKIT_HEADSCALE_BIN").filter(|d| !d.is_empty());
        let find = |name: &str| -> Result<PathBuf, String> {
            let found = match &dir {
                Some(dir) => Some(Path::new(dir).join(name)).filter(|p| pod_manual::program::runnable(p)),
                None => pod_manual::program::find(name, std::env::var_os("PATH"), None),
            };
            found.ok_or_else(|| match &dir {
                Some(dir) => format!("{} has no {name} that can execute", Path::new(dir).display()),
                None => format!("this host has no {name} in PATH (POD_TESTKIT_HEADSCALE_BIN is not set)"),
            })
        };
        Ok(Tools { headscale: find("headscale")?, tailscaled: find("tailscaled")?, tailscale: find("tailscale")? })
    }
}

/// The tools of the stand-in tailnet, else skip the test (return from it)
/// with a reason. With `POD_TESTKIT_HEADSCALE=required`, a host without
/// them fails the test. Give a value for a test that returns one:
/// `need_headscale!(Ok(()))`.
#[macro_export]
macro_rules! need_headscale {
    () => {
        $crate::need_headscale!(())
    };
    ($ret:expr) => {
        match $crate::headscale::Tools::find() {
            Ok(tools) => tools,
            Err(why) => {
                if $crate::headscale::required() {
                    panic!("POD_TESTKIT_HEADSCALE=required, but {why}");
                }
                $crate::host::skip_line(&why);
                return $ret;
            }
        }
    };
}

/// A command with no proxy of the environment: each part speaks to
/// 127.0.0.1 alone.
fn command(program: &Path) -> Command {
    let mut cmd = Command::new(program);
    for var in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
        cmd.env_remove(var);
    }
    cmd.env("NO_PROXY", "*").stdin(Stdio::null());
    cmd
}

/// A log file of a child in `dir`, for its standard output and error.
fn log_file(dir: &Path, leaf: &str) -> (Stdio, Stdio) {
    let file = std::fs::File::create(dir.join(leaf)).expect("a log file of the stand-in tailnet");
    let err = file.try_clone().expect("a second handle of the log file");
    (Stdio::from(file), Stdio::from(err))
}

/// The last 40 lines of a log file in `dir`, for an error.
fn tail(dir: &Path, leaf: &str) -> String {
    let text = std::fs::read_to_string(dir.join(leaf)).unwrap_or_default();
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(40)..].join("\n")
}

/// Kill a child and reap it.
fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// What a start of headscale takes beside the tools.
#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Where the nodes find DERP.
    pub derp: Derp,
    /// The environment of each `tailscaled` that joins, as [`ALWAYS_DERP`].
    pub node_env: Vec<(String, String)>,
}

/// headscale on 127.0.0.1 with the DERP of its [`Options`] and the user
/// [`USER`]. Its drop stops it and removes the directory of the run, with
/// each key file.
pub struct Headscale {
    tools: Tools,
    options: Options,
    dir: PathBuf,
    child: Child,
    ports: Ports,
    user: u64,
    files: AtomicU32,
}

impl Headscale {
    /// Start headscale in a new directory of the run, and make its user.
    /// `Err`: why it did not start, with the end of its log.
    pub fn start(tools: &Tools) -> Result<Headscale, String> {
        Self::start_with(tools, &Options::default())
    }

    /// [`Headscale::start`] with `options`: an outside DERP region writes
    /// its map, and its roots join the CA file of the nodes.
    pub fn start_with(tools: &Tools, options: &Options) -> Result<Headscale, String> {
        static RUNS: AtomicU32 = AtomicU32::new(0);
        let dir = host::socket_dir(&format!("pod-hs{}", RUNS.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("headscale stand-in: mkdir {}: {e}", dir.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        let started = Self::serve(tools, options, &dir);
        let (child, ports) = match started {
            Ok(started) => started,
            Err(why) => {
                let why = format!("{why}\n{}", tail(&dir, "headscale.log"));
                let _ = std::fs::remove_dir_all(&dir);
                return Err(why);
            }
        };
        let mut hs = Headscale {
            tools: tools.clone(),
            options: options.clone(),
            dir,
            child,
            ports,
            user: 0,
            files: AtomicU32::new(0),
        };
        hs.user = hs.make_user().map_err(|why| format!("{why}\n{}", tail(&hs.dir, "headscale.log")))?;
        Ok(hs)
    }

    /// The certificates, the policy and the configuration in `dir`, and
    /// `headscale serve` on new ports until it holds its own listener.
    fn serve(tools: &Tools, options: &Options, dir: &Path) -> Result<(Child, Ports), String> {
        config::certificates(dir)?;
        if let Derp::Region(region) = &options.derp {
            config::write(&dir.join(derp::MAP), derp::map(region).as_bytes(), 0o644)?;
            let mut roots = std::fs::read(dir.join(config::CA)).map_err(|e| format!("headscale stand-in: {e}"))?;
            for root in &region.roots {
                let pem = std::fs::read(root).map_err(|e| format!("headscale stand-in: {}: {e}", root.display()))?;
                roots.push(b'\n');
                roots.extend_from_slice(&pem);
            }
            config::write(&dir.join(config::CA), &roots, 0o644)?;
        }
        config::write(&dir.join(config::POLICY_FILE), config::POLICY.as_bytes(), 0o644)?;
        let mut ports = None;
        let (child, _) = listener::start(host::scaled(LIMIT), |http| {
            let p = Ports {
                http,
                metrics: listener::free_port(),
                grpc: listener::free_port(),
                stun: listener::free_port(),
            };
            ports = Some(p);
            config::write(&dir.join(config::CONFIG), config::config(dir, p, &options.derp).as_bytes(), 0o600)
                .expect("the configuration of headscale");
            let (out, err) = log_file(dir, "headscale.log");
            command(&tools.headscale)
                .arg("--config")
                .arg(dir.join(config::CONFIG))
                .arg("serve")
                .stdout(out)
                .stderr(err)
                .spawn()
                .expect("headscale starts")
        })
        .map_err(|e| format!("headscale stand-in: {e}"))?;
        Ok((child, ports.expect("the ports of the last try")))
    }

    /// The user [`USER`] and its id. The CLI answers on the Unix socket
    /// after the server; each try waits for it, within the bound.
    fn make_user(&self) -> Result<u64, String> {
        let deadline = Instant::now() + host::scaled(LIMIT);
        loop {
            match self.cli(&["users", "create", USER]) {
                Ok(_) => break,
                Err(why) if Instant::now() >= deadline => return Err(why),
                Err(_) => std::thread::sleep(Duration::from_millis(250)),
            }
        }
        let list = self.cli(&["users", "list", "--output", "json"])?;
        config::user_id(&list, USER).ok_or_else(|| {
            format!("headscale stand-in: no user {USER} in the list: {}", String::from_utf8_lossy(&list))
        })
    }

    /// headscale's CLI with `args`, on the configuration of the run: its
    /// standard output, else its exit and its standard error.
    pub fn cli(&self, args: &[&str]) -> Result<Vec<u8>, String> {
        let out = command(&self.tools.headscale)
            .arg("--config")
            .arg(self.dir.join(config::CONFIG))
            .args(args)
            .output()
            .map_err(|e| format!("headscale stand-in: headscale {}: {e}", args.join(" ")))?;
        if out.status.success() {
            return Ok(out.stdout);
        }
        Err(format!(
            "headscale stand-in: headscale {} exited with {}: {}",
            args.join(" "),
            out.status,
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }

    /// The URL of the control server: `https://127.0.0.1:PORT`.
    pub fn url(&self) -> String {
        format!("https://127.0.0.1:{}", self.ports.http)
    }

    /// The ports of this start.
    pub fn ports(&self) -> Ports {
        self.ports
    }

    /// The environment of each node that joins.
    pub fn node_env(&self) -> &[(String, String)] {
        &self.options.node_env
    }

    /// The CA of the run (PEM), the one root of each node, with the roots of
    /// an outside DERP region.
    pub fn ca(&self) -> PathBuf {
        self.dir.join(config::CA)
    }

    /// The directory of the run.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The log of headscale.
    pub fn log(&self) -> String {
        std::fs::read_to_string(self.dir.join("headscale.log")).unwrap_or_default()
    }

    /// A new file of the mode 0600 in the directory of the run.
    fn private_file(&self, stem: &str, data: &[u8]) -> Result<PathBuf, String> {
        let path = self.dir.join(format!("{stem}-{}.key", self.files.fetch_add(1, Ordering::Relaxed)));
        config::write(&path, data, 0o600)?;
        Ok(path)
    }

    /// A new pre-auth key of [`USER`], reusable, for 2 hours, in a file of
    /// the mode 0600 with no line end: the key goes from headscale's output
    /// to the file and never into an argument. An `ephemeral` key makes
    /// nodes that headscale removes when they go away.
    pub fn key(&self, ephemeral: bool) -> Result<PathBuf, String> {
        let user = self.user.to_string();
        let mut args = vec!["preauthkeys", "create", "--user", &user, "--reusable", "--expiration", "2h"];
        if ephemeral {
            args.push("--ephemeral");
        }
        let out = self.cli(&args)?;
        let key = config::key_of(&out).ok_or("headscale stand-in: headscale gave an empty pre-auth key")?;
        self.private_file("auth", key.as_bytes())
    }

    /// A pre-auth key that headscale does not know, of the form of one
    /// (`hskey-auth-` PREFIX `-` SECRET, 88 bytes), in a file of the mode
    /// 0600: `tailscale up` and headscale parse it, and headscale refuses
    /// it as unknown. A node that joins with it must fail.
    pub fn unknown_key(&self) -> Result<PathBuf, String> {
        let mut bytes = [0u8; UNKNOWN_KEY_RANDOM];
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| std::io::Read::read_exact(&mut f, &mut bytes))
            .map_err(|e| format!("headscale stand-in: read /dev/urandom: {e}"))?;
        self.private_file("unknown", unknown_key_text(&bytes).as_bytes())
    }

    /// The nodes that headscale knows, as the JSON of `nodes list`.
    pub fn nodes(&self) -> Result<serde_json::Value, String> {
        let out = self.cli(&["nodes", "list", "--output", "json"])?;
        serde_json::from_slice(&out).map_err(|e| format!("headscale stand-in: the list of nodes is not JSON: {e}"))
    }

    /// Start a node `name` of `tailscaled` that joins this tailnet with the
    /// key file `key`, with Tailscale SSH when `ssh`. `Err`: why it did not
    /// join, with the end of its log.
    pub fn join(&self, name: &str, key: &Path, ssh: bool) -> Result<Node, String> {
        Node::join(&self.tools, self, name, key, ssh)
    }
}

impl Drop for Headscale {
    fn drop(&mut self) {
        stop(&mut self.child);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The stand-in tailnet of the consumers (PodUtils/podnet#760): headscale,
/// a target node with Tailscale SSH and a peer node, joined with one key.
/// The nodes stop before headscale.
pub struct Tailnet {
    /// The node that a test reaches: Tailscale SSH is on.
    pub target: Node,
    /// The node that a test reaches the target from, by its SOCKS5 server
    /// ([`Node::connect`]) or its socket.
    pub peer: Node,
    /// The control server.
    pub headscale: Headscale,
    key: PathBuf,
}

impl Tailnet {
    /// Start headscale, make a reusable key, and join the target and the
    /// peer with it. `Err`: the first part that did not start, and why.
    pub fn start(tools: &Tools) -> Result<Tailnet, String> {
        let headscale = Headscale::start(tools)?;
        let key = headscale.key(false)?;
        let target = headscale.join("target", &key, true)?;
        let peer = headscale.join("peer", &key, false)?;
        Ok(Tailnet { target, peer, headscale, key })
    }

    /// The key file that the nodes joined with (mode 0600).
    pub fn key(&self) -> &Path {
        &self.key
    }
}

/// The random bytes of an unknown key: the prefix and the secret.
const UNKNOWN_KEY_RANDOM: usize = 12 + 64;

/// The text of a pre-auth key of headscale 0.29: `hskey-auth-`, 12
/// characters, `-`, 64 characters, each of the base64 URL-safe alphabet.
fn unknown_key_text(bytes: &[u8; UNKNOWN_KEY_RANDOM]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let (prefix, secret) = bytes.split_at(12);
    let text = |part: &[u8]| part.iter().map(|b| ALPHABET[usize::from(b & 63)] as char).collect::<String>();
    format!("hskey-auth-{}-{}", text(prefix), text(secret))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_key_has_the_form_and_length_of_a_real_key() {
        for fill in [0u8, 63, 64, 255] {
            let key = unknown_key_text(&[fill; UNKNOWN_KEY_RANDOM]);
            assert_eq!(key.len(), 88, "{key}");
            let rest = key.strip_prefix("hskey-auth-").expect("the prefix");
            assert_eq!(rest.as_bytes()[12], b'-', "{key}");
            assert!(rest.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_'), "{key}");
        }
    }
}
