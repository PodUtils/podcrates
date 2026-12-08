//! The files of a headscale stand-in: a CA of the run and the certificate
//! of 127.0.0.1 that it signs, the configuration of headscale and its
//! policy. The configuration follows podssh's `scripts/ts-headscale-lib.sh`
//! at `df6c729` (`SOURCES`), with each path in the directory of the run.

use std::path::Path;

use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair, KeyUsagePurpose, SanType};

/// The ports of one start of headscale on 127.0.0.1.
#[derive(Clone, Copy, Debug)]
pub struct Ports {
    /// The control protocol over TLS, and the embedded DERP server.
    pub http: u16,
    /// The metrics.
    pub metrics: u16,
    /// The gRPC API (headscale's CLI uses the Unix socket instead).
    pub grpc: u16,
    /// The STUN server of the embedded DERP region (UDP).
    pub stun: u16,
}

/// The file of the CA (PEM) in the directory of the run.
pub const CA: &str = "ca.pem";
/// The certificate of headscale (PEM).
pub const CERT: &str = "tls.crt";
/// The key of the certificate of headscale (PKCS#8 PEM).
pub const KEY: &str = "tls.key";
/// The configuration of headscale.
pub const CONFIG: &str = "config.yaml";
/// The policy of headscale.
pub const POLICY_FILE: &str = "policy.json";
/// The Unix socket of headscale's CLI.
pub const SOCKET: &str = "headscale.sock";

/// The policy: each node reaches each other node, and Tailscale SSH lets a
/// node of the user in as root and as each other user.
pub const POLICY: &str = r#"{
  "acls": [{ "action": "accept", "src": ["*"], "dst": ["*:*"] }],
  "ssh": [
    {
      "action": "accept",
      "src": ["autogroup:member"],
      "dst": ["autogroup:self"],
      "users": ["root", "autogroup:nonroot"]
    }
  ]
}
"#;

/// Write the CA of the run ([`CA`]) and the certificate of headscale for
/// 127.0.0.1 and `localhost` ([`CERT`], [`KEY`]) in `dir`, P-256 keys. The
/// key of the CA is not kept: the run signs one certificate only. The key
/// file has the mode 0600.
pub fn certificates(dir: &Path) -> Result<(), String> {
    let fail = |what: &str, e: rcgen::Error| format!("headscale stand-in: {what}: {e}");
    let ca_key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(|e| fail("a CA key", e))?;
    let mut ca = CertificateParams::new(Vec::<String>::new()).map_err(|e| fail("the CA parameters", e))?;
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    ca.distinguished_name.push(DnType::CommonName, "pod-testkit headscale stand-in CA");
    let ca_pem = ca.self_signed(&ca_key).map_err(|e| fail("the CA certificate", e))?.pem();
    let issuer = Issuer::new(ca, ca_key);
    let leaf_key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(|e| fail("a leaf key", e))?;
    let mut leaf = CertificateParams::new(vec!["localhost".to_string()]).map_err(|e| fail("the leaf parameters", e))?;
    leaf.subject_alt_names.push(SanType::IpAddress([127, 0, 0, 1].into()));
    leaf.distinguished_name.push(DnType::CommonName, "127.0.0.1");
    let leaf_pem = leaf.signed_by(&leaf_key, &issuer).map_err(|e| fail("the leaf certificate", e))?.pem();
    write(&dir.join(CA), ca_pem.as_bytes(), 0o644)?;
    write(&dir.join(CERT), leaf_pem.as_bytes(), 0o644)?;
    write(&dir.join(KEY), leaf_key.serialize_pem().as_bytes(), 0o600)
}

/// Write `data` to `path` with `mode` (on Unix).
pub fn write(path: &Path, data: &[u8], mode: u32) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("headscale stand-in: write {}: {e}", path.display());
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, mode);
    #[cfg(not(unix))]
    let _ = mode;
    let mut file = options.open(path).map_err(fail)?;
    std::io::Write::write_all(&mut file, data).map_err(fail)
}

/// A path as a YAML string in single quotes, where a quote is doubled.
fn quoted(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "''"))
}

/// The configuration of headscale in `dir` on `ports`: TLS with the
/// certificate of [`certificates`], the embedded DERP server as the only
/// region (999) with its STUN server, no DERP map from Tailscale, no check
/// of updates, no log to Tailscale, SQLite and the state in `dir`.
pub fn config(dir: &Path, ports: Ports) -> String {
    let at = |leaf: &str| quoted(&dir.join(leaf));
    let Ports { http, metrics, grpc, stun } = ports;
    format!(
        "server_url: https://127.0.0.1:{http}
listen_addr: 127.0.0.1:{http}
metrics_listen_addr: 127.0.0.1:{metrics}
grpc_listen_addr: 127.0.0.1:{grpc}
grpc_allow_insecure: false
tls_cert_path: {cert}
tls_key_path: {key}
noise:
  private_key_path: {noise}
prefixes:
  v4: 100.64.0.0/10
  v6: fd7a:115c:a1e0::/48
  allocation: sequential
derp:
  server:
    enabled: true
    region_id: 999
    region_code: pod
    region_name: pod-testkit stand-in
    verify_clients: true
    stun_listen_addr: 127.0.0.1:{stun}
    private_key_path: {derp}
    automatically_add_embedded_derp_region: true
  urls: []
  paths: []
  auto_update_enabled: false
  update_frequency: 24h
disable_check_updates: true
database:
  type: sqlite
  sqlite:
    path: {db}
    write_ahead_log: true
log:
  level: info
  format: text
policy:
  mode: file
  path: {policy}
dns:
  magic_dns: false
  base_domain: ts.pod.test
  override_local_dns: false
  nameservers:
    global: []
unix_socket: {socket}
unix_socket_permission: \"0770\"
logtail:
  enabled: false
",
        cert = at(CERT),
        key = at(KEY),
        noise = at("noise_private.key"),
        derp = at("derp_server_private.key"),
        db = at("db.sqlite"),
        policy = at(POLICY_FILE),
        socket = at(SOCKET),
    )
}

/// A pre-auth key from the output of `headscale preauthkeys create`: the
/// text with no space and no line end. `None` when nothing is left.
pub fn key_of(out: &[u8]) -> Option<String> {
    let key: String = String::from_utf8_lossy(out).chars().filter(|c| !c.is_whitespace()).collect();
    (!key.is_empty()).then_some(key)
}

/// The id of the user `name` in the JSON of `headscale users list -o
/// json`: a number, or a number in a string (the JSON of protobuf).
pub fn user_id(json: &[u8], name: &str) -> Option<u64> {
    let users: serde_json::Value = serde_json::from_slice(json).ok()?;
    let user = users.as_array()?.iter().find(|u| u["name"] == name)?;
    match &user["id"] {
        serde_json::Value::Number(n) => n.as_u64(),
        serde_json::Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_names_each_port_and_path_of_the_run() {
        let dir = Path::new("/tmp/hs-it's");
        let text = config(dir, Ports { http: 1001, metrics: 1002, grpc: 1003, stun: 1004 });
        for want in [
            "server_url: https://127.0.0.1:1001\n",
            "listen_addr: 127.0.0.1:1001\n",
            "metrics_listen_addr: 127.0.0.1:1002\n",
            "grpc_listen_addr: 127.0.0.1:1003\n",
            "stun_listen_addr: 127.0.0.1:1004\n",
            "unix_socket: '/tmp/hs-it''s/headscale.sock'\n",
            "tls_key_path: '/tmp/hs-it''s/tls.key'\n",
        ] {
            assert!(text.contains(want), "{want:?} not in the configuration:\n{text}");
        }
    }

    #[test]
    fn a_key_loses_its_spaces_and_line_ends() {
        assert_eq!(key_of(b"  hskey-auth-abc\r\n").as_deref(), Some("hskey-auth-abc"));
        assert_eq!(key_of(b" \n"), None);
    }

    #[test]
    fn the_user_id_is_a_number_or_a_string() {
        assert_eq!(user_id(br#"[{"id":"7","name":"pod"},{"id":"8","name":"x"}]"#, "pod"), Some(7));
        assert_eq!(user_id(br#"[{"id":3,"name":"pod"}]"#, "pod"), Some(3));
        assert_eq!(user_id(br#"[{"id":3,"name":"x"}]"#, "pod"), None);
        assert_eq!(user_id(b"not json", "pod"), None);
    }

    #[test]
    fn the_certificates_are_pem_and_the_key_is_private_and_p256() {
        let dir = std::env::temp_dir().join(format!("pod-testkit-hs-certs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        certificates(&dir).unwrap();
        for leaf in [CA, CERT] {
            let text = std::fs::read_to_string(dir.join(leaf)).unwrap();
            assert!(text.starts_with("-----BEGIN CERTIFICATE-----"), "{leaf}: {text}");
        }
        let key = std::fs::read_to_string(dir.join(KEY)).unwrap();
        assert!(key.starts_with("-----BEGIN PRIVATE KEY-----"), "{key}");
        // pod_tls::server takes P-256 alone; rcgen 0.14.11 makes P-384 its default.
        assert_eq!(KeyPair::from_pem(&key).unwrap().algorithm(), &rcgen::PKCS_ECDSA_P256_SHA256);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(dir.join(KEY)).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
