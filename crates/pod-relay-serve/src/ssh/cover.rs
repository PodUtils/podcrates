//! The static cover site of the relay's names (podssh #225, T-764), and the
//! application-layer credential that its authenticated client is given
//! (T-765). The tree, the routing of a name to it and the `Server` value are
//! `pod-cover`'s: this module only hands it the request and the name, and
//! issues the credential with an operator key.
//!
//! The credential is not RFC 9345 and not TLS-level delegation: it is signed
//! after the handshake with an operator-held Ed25519 key, whose public half
//! the road pins, and it is checked against that key, the same name, its
//! window, the TLS exporter of the connection and the signatures already
//! spent (`pod_cover::wire`).

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use ed25519_dalek::{SigningKey, VerifyingKey};
use pod_core::entropy::{Entropy, OsEntropy};
use pod_cover::{Credential, CredentialError, Record, Script, Site, Sites, wire};
use pod_proxy::http::request::Request;

/// How long a credential lives, in seconds.
pub const WINDOW_SECS: i64 = 300;
/// How far before the issue a credential is already valid, for a clock that
/// is a little behind.
pub const BACKDATE_SECS: i64 = 5;
/// The most signatures kept before the expired ones are pruned.
const SPENT_PRUNE: usize = 1024;

/// The operator's Ed25519 issuer: the secret half that signs, when this
/// process holds it, and the public half that the road pins and checks.
#[derive(Clone)]
pub struct Issuer {
    signing: Option<SigningKey>,
    pinned: VerifyingKey,
}

impl fmt::Debug for Issuer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Issuer").field("signs", &self.signing.is_some()).field("key", &self.fingerprint()).finish()
    }
}

impl Issuer {
    /// A fresh key of this process's: the public half is pinned for the
    /// process. `--cover-issuer-key` keeps one across restarts. `None` where
    /// the system gives no random bytes.
    pub fn random() -> Option<Issuer> {
        let mut seed = [0u8; 32];
        OsEntropy.fill(&mut seed).ok()?;
        Some(Issuer::from_signing(wire::issuer_signing_key(&seed)))
    }

    /// The operator's key from a signing key read elsewhere.
    pub fn from_signing(signing: SigningKey) -> Issuer {
        Issuer { pinned: signing.verifying_key(), signing: Some(signing) }
    }

    /// A road that pins `pinned` and holds no secret of its own: it verifies
    /// a credential that an operator signed elsewhere, and issues none.
    pub fn verify_only(pinned: VerifyingKey) -> Issuer {
        Issuer { signing: None, pinned }
    }

    /// The pinned public key, which each upgrade is checked against.
    pub fn pinned(&self) -> VerifyingKey {
        self.pinned
    }

    /// Whether this process holds the signing half.
    pub fn signs(&self) -> bool {
        self.signing.is_some()
    }

    /// The first eight bytes of the pinned key, in hexadecimal: enough to
    /// name the key in a line, not enough to use it.
    pub fn fingerprint(&self) -> String {
        self.pinned.as_bytes()[..8].iter().map(|byte| format!("{byte:02x}")).collect()
    }
}

/// Why the road did not admit a credential on an upgrade. Each refusal
/// names the field that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VerifyError {
    /// The credential's own check failed: another key, name, window or
    /// exporter.
    Credential(CredentialError),
    /// The signature was already spent on an earlier upgrade.
    Replayed,
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            VerifyError::Credential(why) => why.fmt(f),
            VerifyError::Replayed => f.write_str("the credential was replayed"),
        }
    }
}

impl std::error::Error for VerifyError {}

impl From<CredentialError> for VerifyError {
    fn from(why: CredentialError) -> Self {
        VerifyError::Credential(why)
    }
}

/// The cover site of one road, and the operator key that issues and checks
/// its credentials.
pub struct Cover {
    sites: Sites,
    /// The first name of the certificate, which a credential names as its
    /// issuer and as its subject name where no other own name is asked.
    pub name: String,
    issuer: Issuer,
    /// Each signature already spent on an upgrade, with the end of its
    /// window: a credential is single use because the road remembers it.
    spent: Mutex<HashMap<[u8; 64], i64>>,
    /// The `Server` value of the site.
    pub server: String,
    /// Each name that this road terminates, in lower case: `name` first,
    /// then each other name of the certificate.
    owned: Vec<String>,
    /// The cover script that the road was given, if any (podnet#491).
    pub script: Option<Script>,
}

impl fmt::Debug for Cover {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Cover")
            .field("name", &self.name)
            .field("server", &self.server)
            .field("owned", &self.owned)
            .finish_non_exhaustive()
    }
}

impl Cover {
    /// A cover that serves `site` for `name` and each name of `owned`, with
    /// the operator `issuer` and `server` as its `Server` value when one is
    /// named. The same site is the default, so a name that is none of these
    /// gets the site's own 404 page. `script` is the cover script, if one.
    pub fn new(
        mut site: Site,
        name: &str,
        owned: &[String],
        issuer: Issuer,
        server: Option<&str>,
        script: Option<Script>,
    ) -> Result<Arc<Cover>, String> {
        if let Some(value) = server {
            site.set_server(value).map_err(|e| e.to_string())?;
        }
        let shown = site.server().to_string();
        let mut sites = Sites::new(site.clone());
        let mut names = vec![name.to_ascii_lowercase()];
        sites.insert(name, site.clone());
        for extra in owned {
            let extra = extra.to_ascii_lowercase();
            if !names.contains(&extra) {
                sites.insert(&extra, site.clone());
                names.push(extra);
            }
        }
        Ok(Arc::new(Cover {
            sites,
            name: name.to_string(),
            issuer,
            spent: Mutex::new(HashMap::new()),
            server: shown,
            owned: names,
            script,
        }))
    }

    /// The first `len` records of the script, as a replay: the same script
    /// and length give the same sizes and delays. `None` without a script.
    pub fn first_records(&self, len: usize) -> Option<Vec<Record>> {
        self.script.as_ref().map(|script| script.replay(len))
    }

    /// Each name that this road terminates, in lower case.
    pub fn owned_names(&self) -> &[String] {
        &self.owned
    }

    /// The answer of the site to `head`, for the name of the `Host` header
    /// or of the handshake.
    pub fn respond(&self, sni: Option<&str>, head: &Request) -> Vec<u8> {
        let host = head.header("host").map(host_name).or(sni);
        self.sites.respond(host, &request_bytes(head)).to_bytes()
    }

    /// The site's own 404 page, with the head of a HEAD when `head` is one.
    pub fn not_found(&self, head: &Request) -> Vec<u8> {
        self.sites.default.not_found(head.method == "HEAD").to_bytes()
    }

    /// The operator key that this road pins, and signs with when it holds
    /// the secret half.
    pub fn issuer(&self) -> &Issuer {
        &self.issuer
    }

    /// The own name of `name`, in lower case, else the first name.
    fn chosen(&self, name: Option<&str>) -> String {
        name.map(str::to_ascii_lowercase).filter(|name| self.owned.contains(name)).unwrap_or_else(|| self.name.clone())
    }

    /// The credential of `subject` at `now`, bound to `exporter`: the name
    /// that this connection presented as issuer and subject when it is one
    /// that the road terminates, else the first name; a short window. A road
    /// that pins a key it does not hold issues none.
    pub fn issue(
        &self,
        subject: [u8; 32],
        now: i64,
        exporter: &[u8],
        name: Option<&str>,
    ) -> Result<Credential, String> {
        let key = self
            .issuer
            .signing
            .as_ref()
            .ok_or("this relay pins the issuer key and holds no secret half: no credential is issued here")?;
        let chosen = self.chosen(name);
        Credential::issue(key, &chosen, &chosen, now - BACKDATE_SECS, now + WINDOW_SECS, subject, Some(exporter))
            .map_err(|e| e.to_string())
    }

    /// Whether the road admits `credential` on an upgrade of the name that
    /// the connection presented, at `now`, with `exporter`. The pinned key
    /// checks the signature, the name, the window and the exporter; a
    /// signature already spent is refused as a replay.
    pub fn admit(
        &self,
        credential: &Credential,
        exporter: &[u8],
        now: i64,
        name: Option<&str>,
    ) -> Result<(), VerifyError> {
        // One lock over the replay check, the check itself and the record,
        // so that two upgrades of the same credential cannot both pass.
        let mut spent = self.spent.lock().unwrap_or_else(PoisonError::into_inner);
        if spent.contains_key(&credential.signature) {
            return Err(VerifyError::Replayed);
        }
        credential.verify(&self.chosen(name), now, Some(exporter), &self.issuer.pinned)?;
        // An expired signature can never verify again, so its record can go.
        if spent.len() >= SPENT_PRUNE {
            spent.retain(|_, until| *until >= now);
        }
        spent.insert(credential.signature, credential.not_after);
        Ok(())
    }
}

/// The name of a `Host` header, with its port removed: `example.org:443` is
/// `example.org`, and an IPv6 literal in brackets is left as it came.
fn host_name(value: &str) -> &str {
    if value.starts_with('[') {
        return value;
    }
    match value.rsplit_once(':') {
        Some((name, port)) if !name.contains(':') && port.parse::<u16>().is_ok() => name,
        _ => value,
    }
}

/// The request head as the bytes that `Site::respond` reads: the request
/// line, each header, and the empty line. A body is no part of it.
fn request_bytes(head: &Request) -> Vec<u8> {
    let mut out = format!("{} {} HTTP/1.{}\r\n", head.method, head.target, head.minor).into_bytes();
    for (name, value) in &head.headers {
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(b": ");
        out.extend_from_slice(value.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(b"\r\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(text: &str) -> Request {
        pod_core::http1::parse_request(text.as_bytes()).unwrap()
    }

    #[test]
    fn a_host_header_loses_its_port_and_a_name_is_taken_as_it_came() {
        assert_eq!(host_name("example.org:443"), "example.org");
        assert_eq!(host_name("example.org"), "example.org");
        assert_eq!(host_name("[::1]:443"), "[::1]:443");
        assert_eq!(host_name("example.org:no"), "example.org:no");
    }

    #[test]
    fn the_head_of_a_site_request_is_its_request_line_and_headers() {
        let text = "GET /a?b=1 HTTP/1.1\r\nHost: example.org\r\nAccept: */*\r\n\r\n";
        assert_eq!(
            String::from_utf8(request_bytes(&head(text))).unwrap(),
            "GET /a?b=1 HTTP/1.1\r\nhost: example.org\r\naccept: */*\r\n\r\n"
        );
    }

    /// A credential that the road issued is admitted once, on its own name
    /// and exporter; a replay, another exporter and a road that pins a key
    /// it does not hold are refused by name.
    #[test]
    fn a_credential_is_issued_admitted_once_and_refused_again() {
        let dir = std::env::temp_dir().join(format!("pod-relay-serve-cover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<html>a site</html>").unwrap();
        let site = Site::load(&dir).unwrap();
        let issuer = Issuer::from_signing(wire::issuer_signing_key(&[3; 32]));
        let cover =
            Cover::new(site.clone(), "Relay.Test", &["www.relay.test".into()], issuer.clone(), None, None).unwrap();
        assert_eq!(cover.owned_names(), ["relay.test", "www.relay.test"]);
        let made = cover.issue([5; 32], 1_000, b"exporter", Some("WWW.relay.test")).unwrap();
        assert_eq!((made.name.as_str(), made.not_before, made.not_after), ("www.relay.test", 995, 1_300));
        assert_eq!(
            cover.admit(&made, b"another", 1_001, Some("www.relay.test")),
            Err(VerifyError::Credential(CredentialError::WrongBinding))
        );
        assert_eq!(cover.admit(&made, b"exporter", 1_001, Some("www.relay.test")), Ok(()));
        let again = cover.admit(&made, b"exporter", 1_002, Some("www.relay.test")).unwrap_err();
        assert_eq!((again, again.to_string().as_str()), (VerifyError::Replayed, "the credential was replayed"));
        let pinned = Cover::new(site, "relay.test", &[], Issuer::verify_only(issuer.pinned()), None, None).unwrap();
        let why = pinned.issue([5; 32], 1_000, b"exporter", None).unwrap_err();
        assert!(why.contains("holds no secret half"), "{why}");
        assert!(!pinned.issuer().signs() && issuer.signs());
        assert_eq!(issuer.fingerprint().len(), 16);
        assert_eq!(pinned.first_records(64), None, "no script");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The cover script of the road: its replay is the first records, the
    /// sizes add up to the payload and each is within the measurement's
    /// range.
    #[test]
    fn the_cover_script_replays_the_first_record_sizes() {
        let script = Script::parse(
            "date = \"2026-11-20\"\ncover_version = \"pod-cover test\"\nseed = 7\n\
             [[record_size]]\nmin = 16\nmax = 256\ncount = 8\n\
             [[record_size]]\nmin = 1024\nmax = 4096\ncount = 2\n\
             [[timing]]\nmicros = 1000\njitter_micros = 10\ncount = 100\n\
             [split]\nmin = 16\nmax = 4096\n",
        )
        .unwrap();
        let dir = std::env::temp_dir().join(format!("pod-relay-serve-cover-script-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<html>a site</html>").unwrap();
        let site = Site::load(&dir).unwrap();
        let issuer = Issuer::from_signing(wire::issuer_signing_key(&[0x33; 32]));
        let cover = Cover::new(site, "relay.test", &[], issuer, None, Some(script.clone())).unwrap();
        let records = cover.first_records(8192).expect("the script's replay");
        assert_eq!(records.iter().map(|r| r.size).sum::<usize>(), 8192);
        assert!(records.iter().all(|r| (16..=4096).contains(&r.size)), "{records:?}");
        assert_eq!(records, script.replay(8192), "the same script and length give the same records");
        let payload = vec![0u8; 4096];
        let split = script.split_payload(&payload);
        assert_eq!(split.concat(), payload);
        for part in &split[..split.len() - 1] {
            assert!((16..=4096).contains(&part.len()), "{split:?}");
        }
        assert!(split.last().is_some_and(|part| !part.is_empty() && part.len() <= 4096), "{split:?}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
