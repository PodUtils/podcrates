//! The flags of `podrelay serve` and `podrelay print-unit`, the words of
//! `ExecStart` that give them again, and the secret files.

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use pod_relay_core::token::Secret;
use pod_relay_serve::unit::STATE;
use pod_unit::Secret as SecretFile;

/// The variable of the file of the iroh secrets.
pub const IROH_SECRET_VAR: &str = "PODRELAY_IROH_SECRET_FILE";
/// The variable of the file of the bearer of the feed of DERP keys.
pub const DERP_TOKEN_VAR: &str = "PODRELAY_DERP_KEYS_TOKEN_FILE";
/// The variable of the file of the secrets of the forward road.
pub const FORWARD_SECRET_VAR: &str = "PODRELAY_FORWARD_SECRET_FILE";
/// The variable of the file of the TLS key.
pub const TLS_KEY_VAR: &str = "PODRELAY_TLS_KEY_FILE";
/// The variable of the file of the issuer key of the cover.
pub const COVER_KEY_VAR: &str = "PODRELAY_COVER_ISSUER_KEY_FILE";
/// The names of the credentials of the unit.
pub const IROH_SECRET: &str = "iroh-secret";
pub const FORWARD_SECRET: &str = "forward-secret";
pub const DERP_TOKEN: &str = "derp-keys-token";
pub const TLS_KEY: &str = "tls-key";
pub const COVER_KEY: &str = "cover-issuer-key";
/// The most bytes of a file of secrets.
const SECRETS_MOST: u64 = 64 << 10;

/// The flags of the daemon.
#[derive(clap::Args, Debug, Clone)]
pub struct Flags {
    /// A DNS name of this host. Give each name of the certificate: the
    /// names of the relays that this host serves.
    #[arg(long = "name", value_name = "NAME", required = true)]
    pub names: Vec<String>,
    /// The certificate chain of the names, in PEM.
    #[arg(long, value_name = "FILE", conflicts_with = "acme")]
    pub cert: Option<PathBuf>,
    /// The P-256 key of the certificate, in PEM.
    #[arg(long, value_name = "FILE", env = TLS_KEY_VAR)]
    pub key: Option<PathBuf>,
    /// Get one certificate of the names from an ACME CA (Let's Encrypt by
    /// default) by TLS-ALPN-01 on the HTTPS port, and renew it.
    #[arg(long)]
    pub acme: bool,
    /// The directory of the ACME account and certificate.
    #[arg(long, value_name = "DIR", default_value = "/var/lib/podrelay/acme")]
    pub acme_dir: PathBuf,
    /// The directory URL of the ACME CA.
    #[arg(long, value_name = "URL")]
    pub acme_ca: Option<String>,
    /// Trust only the CA certificates in this PEM file for the fetches of
    /// the daemon: ACME, the list of keys of a URL and the DERP keys.
    #[arg(long, value_name = "FILE")]
    pub ca_file: Option<PathBuf>,
    /// The address of the TLS listener.
    #[arg(long, value_name = "ADDR", default_value = "0.0.0.0:443")]
    pub https: SocketAddr,
    /// The address of the plain listener, or off.
    #[arg(long, value_name = "ADDR", default_value = "0.0.0.0:80")]
    pub http: Port,
    /// The UDP address of STUN, or off.
    #[arg(long, value_name = "ADDR", default_value = "0.0.0.0:3478")]
    pub stun: Port,
    /// The UDP address of the QUIC address discovery of iroh, or off.
    #[arg(long, value_name = "ADDR", default_value = "0.0.0.0:7842")]
    pub qad: Port,
    /// The file of the secrets of the iroh tokens, one secret on each line,
    /// the current one first. It turns on the iroh road.
    #[arg(long, value_name = "FILE", env = IROH_SECRET_VAR, conflicts_with = "iroh_open")]
    pub iroh_secret: Option<PathBuf>,
    /// Turn on the iroh road with no token.
    #[arg(long)]
    pub iroh_open: bool,
    /// The file of the secrets of the tokens of the forward road of the ssh
    /// contract, one secret on each line, the current one first. It turns on
    /// the forward road and its mint.
    #[arg(long, value_name = "FILE", env = FORWARD_SECRET_VAR)]
    pub forward_secret: Option<PathBuf>,
    /// Whom /v1/mint and /v1/pair serve: anyone; nobody, as the owner
    /// gives the tokens; the keys of a list, keys:FILE or keys:https://URL;
    /// the members of a net, net; or both, net,keys:FILE. Each key signs a
    /// challenge.
    #[arg(long, value_name = "WHOM", default_value = "anyone")]
    pub mint: String,
    /// The signed document of the net of --mint net, read again for each
    /// request. The default is /var/lib/podrelay/net.doc.
    #[arg(long, value_name = "FILE")]
    pub net: Option<PathBuf>,
    /// How often the list of keys of a URL is fetched again, in seconds.
    #[arg(long, value_name = "SECS", value_parser = clap::value_parser!(u64).range(1..=86_400))]
    pub list_ttl: Option<u64>,
    /// How long past its time the copy of a list of keys of a URL is read
    /// while its server fails, in seconds.
    #[arg(long, value_name = "SECS", value_parser = clap::value_parser!(u64).range(0..=604_800))]
    pub list_stale: Option<u64>,
    /// The directory of the pairs of the reverse road and of the nets, made
    /// when it is missing. A restart reads it, so that each node joins again
    /// with its old pair. With none, the pairs are in memory.
    #[arg(long, value_name = "DIR")]
    pub state: Option<PathBuf>,
    /// Keep the signed member lists of nets, and let the members of one list
    /// reach each other: the lists of anyone, or of the owners whose keys
    /// are in a file, keys:FILE. It needs --state.
    #[arg(long, value_name = "WHOM")]
    pub nets: Option<String>,
    /// The most lists of --nets at once, 256 by default. A new owner past it
    /// is refused, and no owner that is there loses its list.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..=4096))]
    pub nets_lists: Option<u64>,
    /// A deployment of the list that the ssh road signs in /relays.json:
    /// NAME=HOSTS, each host HOST or HOST:PORT, apart by commas. Give one
    /// flag for each deployment.
    #[arg(long = "deployment", value_name = "NAME=HOSTS")]
    pub deployments: Vec<String>,
    /// The Ed25519 key that signs the list of --deployment, made when it is
    /// missing.
    #[arg(long, value_name = "FILE", default_value = "/var/lib/podrelay/relay-list.key")]
    pub list_key: PathBuf,
    /// Serve TLS alone on the HTTPS port: no cleartext road beside it.
    #[arg(long)]
    pub no_cleartext: bool,
    /// Offer HTTP/1.1 alone on the HTTPS port: no HTTP/2 by ALPN.
    #[arg(long)]
    pub no_http2: bool,
    /// The owner's sshd, ADDR:PORT, for a connection of the HTTPS port whose
    /// first bytes are SSH-: a shell on the port of the relays.
    #[arg(long, value_name = "ADDR:PORT")]
    pub sshd: Option<String>,
    /// The owner's TCP balancers, ADDR/BITS or ADDR apart by commas. A
    /// connection from one begins with a PROXY header that names the client.
    #[arg(long, value_name = "RANGES")]
    pub proxy_protocol: Option<String>,
    /// The tree of a static site that the HTTPS port shows to each client
    /// with no credential, in place of the built-in site.
    #[arg(long, value_name = "DIR", conflicts_with = "no_cover")]
    pub cover: Option<PathBuf>,
    /// Turn off the cover: the HTTPS port answers its own page at /.
    #[arg(long)]
    pub no_cover: bool,
    /// The Server value of the cover site, else web.
    #[arg(long, value_name = "VALUE")]
    pub cover_server: Option<String>,
    /// The cover script, a TOML file of the measured record sizes and
    /// timing of the site.
    #[arg(long, value_name = "FILE")]
    pub cover_script: Option<PathBuf>,
    /// The file of the seed of the Ed25519 key that signs the credentials of
    /// the cover, in hexadecimal. With none, each start makes a key.
    #[arg(long, value_name = "FILE", env = COVER_KEY_VAR)]
    pub cover_issuer_key: Option<PathBuf>,
    /// The Ed25519 public key, in hexadecimal, that checks each credential
    /// of the cover.
    #[arg(long, value_name = "HEX")]
    pub cover_issuer_public: Option<String>,
    /// The Unix socket of mode 0600 that serves the documents and the
    /// probes under a cover.
    #[arg(long, value_name = "PATH")]
    pub control_socket: Option<PathBuf>,
    /// Dial private, loopback and link-local targets too.
    #[arg(long)]
    pub allow_private: bool,
    /// A range of addresses (ADDR or ADDR/BITS) whose targets the forward
    /// road dials too, though they are not public.
    #[arg(long = "route", value_name = "RANGE")]
    pub routes: Vec<String>,
    #[command(flatten)]
    pub limits: super::limits::LimitFlags,
    /// How long the road keeps a session of the resumable layer whose link
    /// is lost: a span of time from 1m to 3d.
    #[arg(long, value_name = "TIME")]
    pub resume_deadline: Option<String>,
    /// The MiB of replay buffers of the sessions of the resumable layer in
    /// all, from 4 (one session) to 16384, or 0 for no session.
    #[arg(long, value_name = "MIB")]
    pub resume_budget: Option<String>,
    /// The name of this process in the offer of the resumable layer,
    /// HOST or HOST:PORT, where several processes share one name.
    #[arg(long, value_name = "HOST")]
    pub resume_host: Option<String>,
    /// The file of the DERP node keys that the relay admits, one key on each
    /// line. It turns on the DERP road.
    #[arg(long, value_name = "FILE", conflicts_with_all = ["derp_keys_url", "derp_open"])]
    pub derp_keys: Option<PathBuf>,
    /// The URL of the list of DERP node keys, asked each minute. It turns
    /// on the DERP road.
    #[arg(long, value_name = "URL", conflicts_with = "derp_open")]
    pub derp_keys_url: Option<String>,
    /// The file of the bearer token of the URL of the DERP keys.
    #[arg(long, value_name = "FILE", env = DERP_TOKEN_VAR)]
    pub derp_keys_token: Option<PathBuf>,
    /// The file of the copy of the list from the URL.
    #[arg(long, value_name = "FILE", default_value = "/var/lib/podrelay/derp-keys")]
    pub derp_keys_copy: PathBuf,
    /// Turn on the DERP road for each node key.
    #[arg(long)]
    pub derp_open: bool,
    /// The most open connections of all listeners.
    #[arg(long, value_name = "N", default_value_t = pod_relay_serve::budget::CONNECTIONS)]
    pub max_connections: usize,
    /// The most open connections of one source address, or of one /64 of
    /// IPv6. The loopback has no cap of its own. 0 sets no cap.
    #[arg(long, value_name = "N", default_value_t = pod_relay_serve::budget::PER_ADDRESS)]
    pub max_connections_per_address: usize,
    /// The memory ceiling in MiB: over it, each new session is refused. 0
    /// sets no ceiling.
    #[arg(long, value_name = "MIB", default_value_t = pod_relay_serve::budget::MEMORY >> 20)]
    pub memory_ceiling: u64,
}

/// An address, or `off`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Port(pub Option<SocketAddr>);

impl std::str::FromStr for Port {
    type Err = String;

    fn from_str(text: &str) -> Result<Port, String> {
        if text == "off" {
            return Ok(Port(None));
        }
        text.parse().map(|a| Port(Some(a))).map_err(|_| format!("{text:?} is not an ADDR:PORT or off"))
    }
}

impl std::fmt::Display for Port {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Some(addr) => write!(f, "{addr}"),
            None => f.write_str("off"),
        }
    }
}

impl Flags {
    /// The words of `serve` that give these flags again, with no file of a
    /// secret: the unit gives each one as a credential.
    pub fn words(&self) -> Vec<String> {
        let mut out = vec!["serve".to_string()];
        let mut flag = |name: &str, value: String| out.extend([format!("--{name}"), value]);
        for name in &self.names {
            flag("name", name.clone());
        }
        if let Some(cert) = &self.cert {
            flag("cert", cert.display().to_string());
        }
        if self.acme {
            out.push("--acme".into());
            let mut flag = |name: &str, value: String| out.extend([format!("--{name}"), value]);
            flag("acme-dir", self.acme_dir.display().to_string());
            if let Some(ca) = &self.acme_ca {
                flag("acme-ca", ca.clone());
            }
        }
        let mut flag = |name: &str, value: String| out.extend([format!("--{name}"), value]);
        if let Some(ca) = &self.ca_file {
            flag("ca-file", ca.display().to_string());
        }
        flag("https", self.https.to_string());
        flag("http", self.http.to_string());
        flag("stun", self.stun.to_string());
        flag("qad", self.qad.to_string());
        if let Some(keys) = &self.derp_keys {
            flag("derp-keys", keys.display().to_string());
        }
        if let Some(url) = &self.derp_keys_url {
            flag("derp-keys-url", url.clone());
            flag("derp-keys-copy", self.derp_keys_copy.display().to_string());
        }
        if self.mint != "anyone" {
            flag("mint", self.mint.clone());
        }
        if let Some(net) = &self.net {
            flag("net", net.display().to_string());
        }
        for (name, value) in [("list-ttl", self.list_ttl), ("list-stale", self.list_stale)] {
            if let Some(value) = value {
                flag(name, value.to_string());
            }
        }
        if let Some(dir) = &self.state {
            flag("state", dir.display().to_string());
        }
        if let Some(whom) = &self.nets {
            flag("nets", whom.clone());
        }
        if let Some(lists) = self.nets_lists {
            flag("nets-lists", lists.to_string());
        }
        for deployment in &self.deployments {
            flag("deployment", deployment.clone());
        }
        if !self.deployments.is_empty() {
            flag("list-key", self.list_key.display().to_string());
        }
        for range in &self.routes {
            flag("route", range.clone());
        }
        for (name, value) in [
            ("sshd", &self.sshd),
            ("proxy-protocol", &self.proxy_protocol),
            ("cover-server", &self.cover_server),
            ("cover-issuer-public", &self.cover_issuer_public),
        ] {
            if let Some(value) = value {
                flag(name, value.clone());
            }
        }
        let paths =
            [("cover", &self.cover), ("cover-script", &self.cover_script), ("control-socket", &self.control_socket)];
        for (name, value) in paths {
            if let Some(value) = value {
                flag(name, value.display().to_string());
            }
        }
        for (name, value) in self.limits.given() {
            flag(name, value.to_string());
        }
        let resumes = [
            ("resume-deadline", &self.resume_deadline),
            ("resume-budget", &self.resume_budget),
            ("resume-host", &self.resume_host),
        ];
        for (name, value) in resumes {
            if let Some(value) = value {
                flag(name, value.clone());
            }
        }
        flag("max-connections", self.max_connections.to_string());
        flag("max-connections-per-address", self.max_connections_per_address.to_string());
        flag("memory-ceiling", self.memory_ceiling.to_string());
        let switches = [
            (self.iroh_open, "--iroh-open"),
            (self.derp_open, "--derp-open"),
            (self.no_cleartext, "--no-cleartext"),
            (self.no_cover, "--no-cover"),
            (self.no_http2, "--no-http2"),
            (self.allow_private, "--allow-private"),
        ];
        for (on, name) in switches {
            if on {
                out.push(name.into());
            }
        }
        out
    }

    /// The secret files of the unit: each file that a flag names.
    pub fn secret_files(&self) -> Vec<SecretFile> {
        let file = |name: &str, path: &Option<PathBuf>, variable: &str| {
            path.as_ref().map(|p| SecretFile { name: name.into(), path: p.clone(), variable: variable.into() })
        };
        [
            file(TLS_KEY, &self.key, TLS_KEY_VAR),
            file(IROH_SECRET, &self.iroh_secret, IROH_SECRET_VAR),
            file(FORWARD_SECRET, &self.forward_secret, FORWARD_SECRET_VAR),
            file(DERP_TOKEN, &self.derp_keys_token, DERP_TOKEN_VAR),
            file(COVER_KEY, &self.cover_issuer_key, COVER_KEY_VAR),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// The memory ceiling in bytes.
    pub fn ceiling(&self) -> Option<u64> {
        (self.memory_ceiling > 0).then_some(self.memory_ceiling << 20)
    }

    /// The flags that name a file under the state directory of the unit,
    /// which the account of the unit can write.
    pub fn state_paths(&self) -> Vec<&Path> {
        [
            self.acme.then_some(self.acme_dir.as_path()),
            self.derp_keys_url.as_ref().map(|_| self.derp_keys_copy.as_path()),
            (!self.deployments.is_empty()).then_some(self.list_key.as_path()),
            self.state.as_deref(),
        ]
        .into_iter()
        .flatten()
        .filter(|p| !p.starts_with(STATE))
        .collect()
    }
}

/// The file that a secret flag names, else the copy of the credential
/// `name` that systemd keeps (`$CREDENTIALS_DIRECTORY/NAME`), where there
/// is one.
pub fn secret_path(flag: &Option<PathBuf>, name: &str) -> Option<PathBuf> {
    flag.clone().or_else(|| {
        let copy = Path::new(&std::env::var_os("CREDENTIALS_DIRECTORY")?).join(name);
        copy.is_file().then_some(copy)
    })
}

/// The secrets of a file: one on each line, the current one first.
pub fn read_secrets(path: &Path) -> Result<Vec<Secret>, String> {
    let bytes = pod_core::files::read_secret(path, SECRETS_MOST)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| format!("{}: not UTF-8", path.display()))?;
    let secrets = parse_secrets(text).map_err(|why| format!("{}: {why}", path.display()))?;
    Ok(secrets)
}

/// The secrets of `text`: each line that is not empty, with no space at
/// its ends.
pub fn parse_secrets(text: &str) -> Result<Vec<Secret>, String> {
    let mut out = Vec::new();
    for (n, line) in text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
        out.push(Secret::new(line.trim().as_bytes()).map_err(|e| format!("line {}: {e}", n + 1))?);
    }
    if out.is_empty() {
        return Err("no secret".into());
    }
    Ok(out)
}
