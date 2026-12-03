// The files of a server of `cert_server.rs` as PEM text, for a TLS stack
// that reads files (Go's crypto/tls, OpenSSL). A file of its own: it needs
// `base64`, and the other crates that include `cert_server.rs` do not have it.

use super::server::{anchor_and_leaf, key_for};

/// The files of a server for `dns_name` as PEM text, for a TLS stack that
/// reads files: the anchor, the leaf and the SEC1 key of the leaf, with a
/// store that trusts the anchor. They are the ones of `server::server_on`.
pub struct PemFiles {
    pub anchor: String,
    pub leaf: String,
    pub key: String,
    pub roots: rustls::RootCertStore,
}

pub fn pem_files(dns_name: &str) -> Result<PemFiles, String> {
    let (anchor, leaf, roots) = anchor_and_leaf(dns_name)?;
    let key = key_for(&leaf)?;
    Ok(PemFiles {
        anchor: pem("CERTIFICATE", &anchor.der),
        leaf: pem("CERTIFICATE", &leaf.der),
        key: pem("EC PRIVATE KEY", key.secret_der()),
        roots,
    })
}

fn pem(label: &str, der: &[u8]) -> String {
    use base64::Engine as _;
    let text = base64::engine::general_purpose::STANDARD.encode(der);
    let lines: Vec<&str> = text.as_bytes().chunks(64).map(|c| std::str::from_utf8(c).unwrap_or_default()).collect();
    format!("-----BEGIN {label}-----\n{}\n-----END {label}-----\n", lines.join("\n"))
}
