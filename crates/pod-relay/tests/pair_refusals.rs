//! The refusals of a pair (PodUtils/podssh#362, ask 2), against a stand-in
//! control host of TLS on the loopback that answers each request with a
//! `403` and its own words: a refused new pair names no pair, a refused
//! token carries the relay's words on one line, and a pair whose connect
//! token takes one upgrade is kept with its mark, so that its `403` names a
//! spent token.
#![cfg(feature = "pair")]

mod control_host;

use std::path::PathBuf;
use std::time::Duration;

use control_host::{NAME, context};
use pod_relay::cache;
use pod_relay::pair::{self, OperatorPart, PairContext, PairError};
use pod_relay::relay::Relay;
use pod_ws::Trust;

const LIMIT: Duration = Duration::from_secs(10);
const PAIR: &str = "0123456789abcdef0123456789abcdef";
const TOKEN: &str = "testonlytoken00000000000000000000000000000000000000000000000000";
const NOW_LATER: i64 = 4_000_000_000_000;

/// A stand-in control host that answers each request `403` with `body`.
async fn control_host(body: &'static str, tag: &str) -> (u16, PathBuf) {
    control_host::answering(&format!("refusals-{tag}"), move |_| (403, body.to_string())).await
}

/// A pair of the relay's answer, with `"once": true` when `once` is set.
fn made(relay: &Relay, once: bool) -> pair::Pair {
    let once = if once { r#","once":true"# } else { "" };
    let body = format!(
        r#"{{"name":"{PAIR}","node_token":"{TOKEN}","connect_token":"{TOKEN}","stop_token":"{TOKEN}","expires":{NOW_LATER}{once}}}"#
    );
    pair::parse(relay, body.as_bytes(), 0).unwrap()
}

/// A `403` of `/v1/pair` names no pair, as none was made: the relay's words
/// come first, and no stopped or expired pair is said.
#[tokio::test]
async fn a_refused_new_pair_is_said_as_one_and_not_as_a_stopped_pair() {
    let (port, root) = control_host("keys: this key is not on the list", "made").await;
    let (ctx, relay, trust) = (context(), Relay { host: NAME.into(), port }, Trust::File(root));
    let pc = PairContext { ctx: &ctx, relay: &relay, trust: &trust, timeout: LIMIT };
    let error = pair::create(&pc).await.expect_err("a 403");
    assert!(matches!(&error, PairError::NotMade { .. }), "{error:?}");
    let said = error.to_string();
    assert!(said.starts_with("the relay refused to make a pair (403: keys: this key is not on the list)"), "{said}");
    assert!(!said.contains("expired") && !said.contains("stopped"), "{said}");
    assert_eq!(pod_relay::failure::pair(&error).1, pod_core::Class::Refused);
}

/// A `403` of a pair's token carries the relay's own words, and a pair of
/// one upgrade kept in the store and read back names its spent token.
#[tokio::test]
async fn a_refused_token_carries_the_relays_words_and_a_spent_once_token_is_named() {
    let (port, root) = control_host("reverse: forbidden", "token").await;
    let (ctx, relay, trust) = (context(), Relay { host: NAME.into(), port }, Trust::File(root));
    let pc = PairContext { ctx: &ctx, relay: &relay, trust: &trust, timeout: LIMIT };
    let dir = std::env::temp_dir().join(format!("pod-relay-pair-once-{}", std::process::id()));
    cache::private_dir(&dir).unwrap();
    let dirs = [dir.clone()];
    pair::store_in_first(&dirs, "once", &made(&relay, true)).unwrap();
    pair::store_in_first(&dirs, "plain", &made(&relay, false)).unwrap();
    let once = pair::load_from(&dirs, "once").unwrap().unwrap();
    let plain = pair::load_from(&dirs, "plain").unwrap().unwrap();
    assert!(once.once && !plain.once, "the store keeps the mark of one upgrade");
    let _ = std::fs::remove_dir_all(&dir);

    let error = pair::status(&pc, &OperatorPart::of(&once)).await.expect_err("a 403");
    assert!(matches!(&error, PairError::Forbidden { once: true, .. }), "{error:?}");
    let said = error.to_string();
    assert!(said.starts_with("the relay refused the token (403: reverse: forbidden)"), "{said}");
    assert!(said.contains("is for one upgrade, and that upgrade is used"), "{said}");

    let error = pair::status(&pc, &OperatorPart::of(&plain)).await.expect_err("a 403");
    let said = error.to_string();
    assert_eq!(said, "the relay refused the token (403: reverse: forbidden): the pair is stopped or has expired");
    // The stop token takes no upgrade: its refusal never names one.
    let said = pair::stop(&pc, &once).await.expect_err("a 403").to_string();
    assert!(!said.contains("upgrade"), "{said}");
}

/// The relay's words of a `403` are one line and short, whatever it sent.
#[tokio::test]
async fn the_words_of_a_403_are_one_short_line() {
    const LONG: &str = concat!(
        "reverse: forbidden\r\nX-Injected: 1\r\n",
        "0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789",
        "0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789",
        "0123456789012345678901234567890123456789012345678901234567890123456789012345678901234567890123456789"
    );
    let (port, root) = control_host(LONG, "long").await;
    let (ctx, relay, trust) = (context(), Relay { host: NAME.into(), port }, Trust::File(root));
    let pc = PairContext { ctx: &ctx, relay: &relay, trust: &trust, timeout: LIMIT };
    let error = pair::status(&pc, &OperatorPart::of(&made(&relay, false))).await.expect_err("a 403");
    let PairError::Forbidden { detail, .. } = &error else { panic!("{error:?}") };
    assert!(detail.starts_with(": reverse: forbidden"), "{detail}");
    assert!(!detail.contains(['\r', '\n']), "{detail:?}");
    assert!(detail.chars().count() <= 203, "{} characters", detail.chars().count());
}

/// The operator's file and the part kept under a label keep the mark too.
#[test]
fn the_operator_s_part_keeps_the_mark_of_one_upgrade() {
    let relay = Relay { host: NAME.into(), port: 443 };
    let dir = std::env::temp_dir().join(format!("pod-relay-pair-part-once-{}", std::process::id()));
    cache::private_dir(&dir).unwrap();
    let file = dir.join("operator.json");
    let _ = std::fs::remove_file(&file);
    pair::write_operator_file(&file, &made(&relay, true)).unwrap();
    assert!(pair::read_operator_file(&file).unwrap().once);
    let dirs = [dir.clone()];
    pair::part::store_in_first(&dirs, "lab", &OperatorPart::of(&made(&relay, true))).unwrap();
    assert!(pair::part::load_from(&dirs, "lab").unwrap().unwrap().once);
    pair::part::store_in_first(&dirs, "lab", &OperatorPart::of(&made(&relay, false))).unwrap();
    assert!(!pair::part::load_from(&dirs, "lab").unwrap().unwrap().once);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A label that is no name is said with "label" once, in the store of
/// pairs and in the store of operators' parts.
#[test]
fn a_bad_label_is_said_once_in_both_stores() {
    for said in [pair::file_name("").unwrap_err().to_string(), pair::part::file_name("").unwrap_err().to_string()] {
        assert_eq!(said, "\"\" is not a label: it is empty");
        assert_eq!(said.matches("label").count(), 1, "{said}");
    }
}
