//! The mint for keys at the road (podssh T-448, T-455): whom a mint or a
//! pair lets in ([`super::Mint::Keys`], [`super::Mint::Net`]), the proof of
//! a key at `/v1/mint` and `/v1/pair` (`pod_relay_core::ssh::keys`), its
//! `401` with a challenge and its `403`. The list is read again for each
//! request, so that a key added counts at once and one removed at its next
//! request; a list of an `https://` URL is its copy, fetched again each TTL
//! ([`list`]).

pub mod list;
pub mod net;

use pod_core::entropy::{Entropy, OsEntropy};
use pod_identity::PublicKey;
use pod_identity::allow::Allowlist;
use pod_proxy::http::request::Request;

use crate::ssh::request::refusal;
use pod_relay_core::ssh::keys::{Asked, Listed, Names, Proof, Prover, Whom, ask_body};

pub use list::List;
pub use net::NetFile;
pub use pod_relay_core::ssh::keys::{Answered, CHALLENGE_MS, Members};

use super::{Mint, Ssh, now_ms};

impl Listed for List {
    fn read(&self) -> Result<Allowlist, String> {
        List::read(self)
    }
}

/// Whom `mint` asks a key of; none for a mint that asks no key.
pub fn whom(mint: &Mint) -> Option<Whom<'_>> {
    match mint {
        Mint::Keys(list) => Some(Whom::list(list)),
        Mint::Net(net, list) => Some(Whom { list: list.as_ref().map(|l| l as &dyn Listed), net: Some(net.as_ref()) }),
        Mint::Anyone | Mint::Nobody => None,
    }
}

/// The key that proved itself for a mint or a pair, whose share of the pairs
/// counts it; none where the road asks for no key.
pub type Maker = Option<PublicKey>;

/// Whether a mint or a pair of `body` to `path` may go on, by whom the road
/// mints for; `sni` is the name that its TLS asked for. `Ok` holds the key
/// that proved itself, `Err` the answer: a `401` that asks for a key, or a
/// `403`.
pub fn proven(ssh: &Ssh, head: &Request, sni: Option<&str>, path: &str, body: &[u8]) -> Result<Maker, Vec<u8>> {
    let Some(whom) = whom(&ssh.mint) else { return Ok(None) };
    let mut nonce = [0u8; 16];
    if OsEntropy.fill(&mut nonce).is_err() {
        return Err(refusal(503, &format!("{path}: this host gives no random bytes"), &[]));
    }
    let names = if ssh.names.is_empty() { Names::Unknown } else { Names::Own(&ssh.names) };
    let asked = Asked { host: head.header("host").unwrap_or_default(), sni, names, path, body };
    let prover = Prover { once: &ssh.once, answered: &ssh.answered };
    match prover.prove(&whom, &asked, now_ms(), nonce) {
        Proof::Key(key, member) => {
            // A member of the net by its name too, for the owner.
            let member = member.map(|words| format!(", {words}")).unwrap_or_default();
            ssh.event(&format!("{path}: the key {}{member}", key.fingerprint()));
            Ok(Some(key))
        }
        Proof::Ask(challenge, ends) => Err(ask(&challenge, ends)),
        Proof::Refused(why) => {
            let cause = misnamed(ssh, asked.host, sni).unwrap_or_else(|| why.clone());
            ssh.event(&format!("{path}: refused, {cause}"));
            Err(refusal(403, &format!("{path}: {why}"), &[]))
        }
    }
}

/// For the owner's line alone: the name by which a client dialed that is none
/// of this relay's, and the repair. The client hears neither the names nor
/// the flag.
pub(super) fn misnamed(ssh: &Ssh, host: &str, sni: Option<&str>) -> Option<String> {
    if ssh.names.is_empty() || Names::Own(&ssh.names).take(host, sni) {
        return None;
    }
    // A client writes both: one line, and no longer than a DNS name.
    let shown = |name: &str| pod_core::text::one_line(name).chars().take(255).collect::<String>();
    let tls = sni.map(|sni| format!(" (TLS: {})", shown(sni))).unwrap_or_default();
    let names = ssh.names.join(", ");
    Some(format!(
        "the client dialed {}{tls}, which is none of the names of this relay: {names}; it must dial one of them, or \
         the relay needs one more --name",
        shown(host)
    ))
}

/// The `401` that asks for a key: the challenge and its end, in JSON.
pub fn ask(challenge: &str, ends: u64) -> Vec<u8> {
    let body = ask_body(challenge, ends);
    format!(
        "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: podssh-key\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ask_is_a_401_with_the_challenge_and_its_end() {
        let text = String::from_utf8(ask("c1.x", 5)).unwrap();
        assert!(
            text.starts_with("HTTP/1.1 401 ")
                && text.ends_with(r#""challenge":"c1.x","expires":5,"sign":"podssh relay key, version 1"}"#),
            "{text}"
        );
        assert!(text.contains("\r\nWWW-Authenticate: podssh-key\r\n"), "{text}");
    }

    /// A net that mints for nobody: the caller's reader of a net.
    struct Nobody;

    impl Members for Nobody {
        fn mints(&self, key: &PublicKey) -> Result<String, String> {
            Err(format!("the key {} is not a member", key.fingerprint()))
        }

        fn shown(&self) -> Result<String, String> {
            Err("no net".into())
        }

        fn count(&self) -> usize {
            0
        }
    }

    #[test]
    fn whom_each_mint_asks_a_key_of_and_its_word_in_health() {
        let file = List::File("allow".into());
        let both = Mint::Net(std::sync::Arc::new(Nobody), Some(file.clone()));
        assert!(whom(&both).is_some_and(|w| w.list.is_some() && w.net.is_some()));
        assert!(whom(&Mint::Keys(file)).is_some_and(|w| w.list.is_some() && w.net.is_none()));
        assert_eq!((both.word(), Mint::Net(std::sync::Arc::new(Nobody), None).word()), ("net,keys", "net"));
        assert!(whom(&Mint::Anyone).is_none() && whom(&Mint::Nobody).is_none());
        assert!(both.keyed() && !Mint::Anyone.keyed());
        assert_eq!((Mint::Anyone.word(), Mint::Nobody.word()), ("anyone", "nobody"));
    }
}
