//! Pairing by a short code (podssh T-086), offline, at each mailbox that this
//! host runs on the loopback (`mailbox_harness`): the stand-in of
//! pod-wormhole, and magic-wormhole's own mailbox server. Two ends of one
//! code agree and move each part; a wrong code fails both ends and spends
//! the code; a second use, and a code past its life, find nobody; a third
//! end is refused while two hold the code; no line and no `Debug` holds the
//! code. A code of the net's invitation (podssh T-616) taken by the
//! pairing's command is told apart at the version phase, with the command
//! that takes it. The peer of magic-wormhole's own Python library is
//! pod-wormhole's test. Planted (`scripts/plants/relay-t086-code-said`):
//! the code said in a line; (`relay-t616-kind-unchecked`) a version of
//! another kind taken. Where no mailbox answers, the ends meet at an MQTT
//! broker (T-277), after an event; a taker that finds no giver at a mailbox
//! looks at the brokers (call C115). The Nostr relays come between the
//! mailboxes and the brokers (T-550, podssh's ruling Q77), after an event
//! of their own; planted (`relay-code-nostr-after-brokers`): the brokers
//! first. The stand-in relay drops an event of a connection that ended
//! before it took the event, as a public relay does: the giver's last word
//! reaches the taker all the same (T-634); planted
//! (`relay-code-nostr-last-word-lost`): the giver closes at once. The
//! WebTorrent trackers come between the relays and the brokers (T-551),
//! after an event of their own; planted
//! (`relay-code-trackers-after-brokers`): the brokers first. The ntfy
//! servers come between the mailboxes and the relays (T-554), after an
//! event of their own; planted (`relay-code-ntfy-after-relays`): the relays
//! first. Where the way out refuses the upgrade, the ntfy servers come
//! before the mailboxes; planted (`relay-code-ntfy-not-first`): the
//! mailboxes first.
#![cfg(all(feature = "pair", feature = "code"))]

mod cleanup;
mod mailbox_harness;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use mailbox_harness::{LIMIT, config, mailboxes, nobody_there};
use pod_identity::PublicKey;
use pod_relay::code::exchange::{self, Done, Offer};
use pod_relay::code::mailbox::Mood;
use pod_relay::code::run::{self, Ends, Given, Taken, Waits};
use pod_relay::code::{Code, Failed};
use pod_relay::pair::OperatorPart;
use pod_wormhole::{WORDS, words};
use pod_ws::url::WsUrl;
use serde_json::json;
use zeroize::Zeroizing;

const NAME: &str = "0123456789abcdef0123456789abcdef";
// The repository's fixture form: a token with no digit but zeros.
const TOKEN: &str = "testonlyconnect0000000000000000000000000000000000000000000000000";
const NODE: PublicKey = PublicKey([0x22; 32]);
const OPERATOR: PublicKey = PublicKey([0x11; 32]);

/// Each line that a run said.
type Said = Arc<Mutex<Vec<String>>>;

fn waits() -> Waits {
    // A taker at a mailbox that lists no nameplate waits `giver` for nobody.
    Waits { life: Duration::from_secs(60), giver: Duration::from_secs(5), step: Duration::from_secs(20) }
}

fn ends(mailboxes: Vec<WsUrl>, said: &Said) -> Ends {
    let said = said.clone();
    let mut config = config();
    config.events = Arc::new(move |event: pod_core::Event| said.lock().unwrap().push(event.text));
    Ends::new(mailboxes, config)
}

fn offer() -> Offer {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let token = Zeroizing::new(TOKEN.to_string());
    let mut part = OperatorPart::checked("relay.example.org", NAME.into(), token, now + 3_600_000, now).unwrap();
    part.layered = Some(true);
    Offer { label: "lab".into(), node: NODE, part: Some(part) }
}

/// What a pairing of two podssh ends gave, and the code that the giver
/// showed.
struct Pairing {
    given: Result<Given, Failed>,
    taken: Result<Taken, Failed>,
    code: String,
}

/// A pairing at `mailboxes`, the taker typing `typed` of the code that the
/// giver showed.
async fn pairing(mailboxes: Vec<WsUrl>, said: &Said, typed: fn(&str) -> String) -> Pairing {
    let ends = ends(mailboxes, said);
    pairing_between(&ends, &ends, typed).await
}

/// A pairing of a giver at `giver` and a taker at `taker`.
async fn pairing_between(giver: &Ends, taker: &Ends, typed: fn(&str) -> String) -> Pairing {
    let offer = offer();
    let (shown_tx, shown_rx) = tokio::sync::oneshot::channel::<String>();
    let mut shown_tx = Some(shown_tx);
    let show = move |made: &Code, _: &str| {
        if let Some(tx) = shown_tx.take() {
            let _ = tx.send(made.for_terminal().to_string());
        }
    };
    let mut admit = |key: &PublicKey| Done { admitted: *key == OPERATOR, said: "in the test's allowlist".into() };
    let waits = waits();
    // The giving owns `show`: a giver that fails before it shows a code
    // drops it, and the taker ends at once.
    let giving = async {
        let mut show = show;
        let given = run::give(giver, &waits, &offer, &mut show, &mut admit).await;
        drop(show);
        given
    };
    let taking = async {
        let shown = shown_rx.await.expect("the giver showed a code");
        let code = Code::parse(&typed(&shown)).expect("a code");
        let mut check = |offer: &Offer| if offer.node == NODE { Ok(()) } else { Err("another node".to_string()) };
        (run::take(taker, &waits, &code, &OPERATOR, &mut check).await, shown)
    };
    let (given, (taken, code)) = tokio::join!(giving, taking);
    Pairing { given, taken, code }
}

/// A taker alone of `shown` at `url`.
async fn take_only(url: &WsUrl, said: &Said, shown: &str) -> Result<Taken, Failed> {
    let code = Code::parse(shown).expect("a code");
    let mut check = |_: &Offer| Ok(());
    run::take(&ends(vec![url.clone()], said), &waits(), &code, &OPERATOR, &mut check).await
}

/// The code with its last word another of its list.
fn wrong(shown: &str) -> String {
    let (head, last) = shown.rsplit_once('-').expect("a word");
    let other = if last == words::ODD[0] { words::ODD[1] } else { words::ODD[0] };
    format!("{head}-{other}")
}

fn same(shown: &str) -> String {
    shown.to_string()
}

#[tokio::test]
async fn two_podssh_ends_of_one_code_agree_and_move_each_part() {
    for (name, url, _server) in mailboxes("agree").await {
        let said = Said::default();
        let p = pairing(vec![url.clone()], &said, same).await;
        let given = p.given.unwrap_or_else(|e| panic!("{name}: the giver: {e}"));
        let taken = p.taken.unwrap_or_else(|e| panic!("{name}: the taker: {e}"));
        assert_eq!(given.operator, OPERATOR, "{name}");
        assert!(given.done.admitted, "{name}");
        assert_eq!(given.mailbox, url.shown(), "{name}");
        assert_eq!((taken.offer.label.as_str(), taken.offer.node), ("lab", NODE), "{name}");
        let part = taken.offer.part.as_ref().expect("the operator's part");
        assert_eq!((part.name.as_str(), part.connect_token()), (NAME, TOKEN), "{name}");
        assert_eq!((part.relay.host.as_str(), part.layered), ("relay.example.org", Some(true)), "{name}");
        assert_eq!(taken.done, Done { admitted: true, said: "in the test's allowlist".into() }, "{name}");
    }
}

#[tokio::test]
async fn a_wrong_code_fails_both_ends_and_spends_the_code() {
    for (name, url, _server) in mailboxes("wrong").await {
        let said = Said::default();
        let p = pairing(vec![url.clone()], &said, wrong).await;
        assert_eq!(p.given.err(), Some(Failed::WrongCode), "{name}: the giver");
        assert_eq!(p.taken.err(), Some(Failed::WrongCode), "{name}: the taker");
        // The right code, after the one failed exchange: nobody holds it.
        let again = take_only(&url, &said, &p.code).await;
        assert_eq!(again.err(), Some(Failed::Nobody), "{name}: the right code after a wrong one");
    }
}

#[tokio::test]
async fn a_second_use_of_a_code_finds_nobody() {
    for (name, url, _server) in mailboxes("second").await {
        let said = Said::default();
        let p = pairing(vec![url.clone()], &said, same).await;
        assert!(p.given.is_ok() && p.taken.is_ok(), "{name}: the first use");
        let again = take_only(&url, &said, &p.code).await;
        assert_eq!(again.err(), Some(Failed::Nobody), "{name}: the second use");
    }
}

#[tokio::test]
async fn a_code_past_its_life_finds_nobody() {
    for (name, url, _server) in mailboxes("life").await {
        let said = Said::default();
        let ends = ends(vec![url.clone()], &said);
        let short = Waits { life: Duration::from_secs(2), ..waits() };
        let mut shown = None;
        let mut show = |made: &Code, _: &str| shown = Some(made.for_terminal().to_string());
        let mut admit = |_: &PublicKey| Done { admitted: false, said: String::new() };
        let given = run::give(&ends, &short, &offer(), &mut show, &mut admit).await;
        assert_eq!(given.err(), Some(Failed::Expired(Duration::from_secs(2))), "{name}");
        let shown = shown.expect("the giver showed its code");
        assert_eq!(take_only(&url, &said, &shown).await.err(), Some(Failed::Nobody), "{name}: a code past its life");
    }
}

#[tokio::test]
async fn a_third_end_is_refused_while_two_hold_the_code() {
    for (name, url, _server) in mailboxes("third").await {
        let said = Said::default();
        let ends = ends(vec![url.clone()], &said);
        let versions = json!({ "podssh-test": 1 });
        let (mut giver, code) = run::opened(&ends, versions.clone()).await.expect("a code");
        let first = run::joined(&ends, &code, versions.clone(), &waits()).await;
        let mut first = first.unwrap_or_else(|e| panic!("{name}: the first taker: {e}"));
        match run::joined(&ends, &code, versions.clone(), &waits()).await {
            Err(Failed::Refused(why)) => assert!(why.contains("two ends hold this code"), "{name}: {why}"),
            other => panic!("{name}: a third end of the code was not refused: {:?}", other.err()),
        }
        // The two that hold it go on.
        assert!(giver.agree(LIMIT).await.unwrap(), "{name}: the giver hears the first taker");
        assert_eq!(giver.confirm(LIMIT).await.unwrap(), versions, "{name}");
        assert_eq!(first.confirm(LIMIT).await.unwrap(), versions, "{name}");
        giver.close(Mood::Happy).await;
        first.close(Mood::Happy).await;
    }
}

#[tokio::test]
async fn a_code_given_to_the_other_kind_s_command_is_told_apart_before_a_word() {
    for (name, url, _server) in mailboxes("kind").await {
        let said = Said::default();
        let ends = ends(vec![url.clone()], &said);
        let (shown_tx, shown_rx) = tokio::sync::oneshot::channel::<String>();
        let mut shown_tx = Some(shown_tx);
        let mut show = move |made: &Code, _: &str| {
            if let Some(tx) = shown_tx.take() {
                let _ = tx.send(made.for_terminal().to_string());
            }
        };
        let mut answer = |_: &[u8]| -> Result<Vec<Vec<u8>>, Failed> { Ok(Vec::new()) };
        let (invited, waits) = (br#"{"net": "home"}"#, waits());
        let giving = run::give_with(&ends, &waits, exchange::NET_INVITE, invited, &mut show, &mut answer);
        let taking = async {
            let code = Code::parse(&shown_rx.await.expect("the giver showed a code")).expect("a code");
            let mut check = |_: &Offer| Ok(());
            run::take(&ends, &waits, &code, &OPERATOR, &mut check).await
        };
        let (given, taken) = tokio::join!(giving, taking);
        let Err(Failed::Peer(why)) = taken else { panic!("{name}: the pairing's taker went on") };
        assert!(why.contains("one of podssh net invite NAME by podssh net join"), "{name}: {why}");
        match given {
            Err(Failed::Peer(why)) => {
                assert!(why.contains("runs podssh's pairing, not its invitation"), "{name}: {why}")
            }
            other => panic!("{name}: the invitation's giver went on: {other:?}"),
        }
    }
}

#[tokio::test]
async fn the_code_is_in_no_line_and_no_debug() {
    for (name, url, _server) in mailboxes("quiet").await {
        let said = Said::default();
        // A mailbox where nothing listens first, so that each end has lines.
        let p = pairing(vec![nobody_there(), url.clone()], &said, same).await;
        let (given, taken) = (p.given.expect("the giver"), p.taken.expect("the taker"));
        let lines = said.lock().unwrap().clone();
        assert!(lines.len() >= 2, "{name}: each end said the mailbox that failed: {lines:?}");
        let secret: Vec<&str> = p.code.split('-').skip(1).collect();
        assert_eq!(secret.len(), WORDS);
        let debug = format!("{given:?} {:?} {:?}", Code::parse(&p.code).unwrap(), taken.done);
        for word in secret {
            for line in lines.iter().chain([&debug]) {
                // A whole word: a word of the code can be a part of a key in base64 or of an English word.
                let whole = line.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| w == word);
                assert!(!whole, "{name}: a word of the code in {line:?}");
            }
        }
    }
}

/// The ends at `mailboxes`, then at the broker `url`.
#[cfg(feature = "plain-ws")]
fn ends_with_broker(mailboxes: Vec<WsUrl>, url: &WsUrl, said: &Said) -> Ends {
    let mut ends = ends(mailboxes, said);
    ends.brokers = vec![pod_wormhole::mqtt::Point { url: url.clone(), login: None }];
    ends.resend = Duration::from_millis(200);
    ends
}

#[cfg(feature = "plain-ws")]
#[tokio::test]
async fn where_no_mailbox_answers_the_ends_meet_at_a_broker() {
    let broker = mailbox_harness::broker::start().await;
    let said = Said::default();
    let ends = ends_with_broker(vec![nobody_there()], &broker.url, &said);
    let p = pairing_between(&ends, &ends, same).await;
    let given = p.given.unwrap_or_else(|e| panic!("the giver: {e}"));
    let taken = p.taken.unwrap_or_else(|e| panic!("the taker: {e}"));
    assert_eq!((given.operator, given.done.admitted), (OPERATOR, true));
    assert_eq!(taken.offer.node, NODE);
    assert_eq!(given.mailbox, broker.url.shown(), "the lines name the broker");
    assert_eq!(taken.mailbox, broker.url.shown());
    let said = said.lock().unwrap();
    let told = said.iter().filter(|line| line.contains(run::BROKER_WORDS)).count();
    assert_eq!(told, 2, "one event at each end before its first broker: {said:?}");
    assert!(said.iter().all(|line| !line.contains(&p.code)), "no line holds the code");
}

#[cfg(feature = "plain-ws")]
#[tokio::test]
async fn a_taker_that_finds_no_giver_at_a_mailbox_looks_at_the_brokers() {
    let broker = mailbox_harness::broker::start().await;
    let (_, mailbox, _server) = mailboxes("broker").await.into_iter().next().expect("the stand-in mailbox");
    let said = Said::default();
    // The giver reaches no mailbox; the taker reaches one, which has no
    // giver of the code.
    let giver = ends_with_broker(vec![nobody_there()], &broker.url, &said);
    let taker = ends_with_broker(vec![mailbox], &broker.url, &said);
    let p = pairing_between(&giver, &taker, same).await;
    p.given.unwrap_or_else(|e| panic!("the giver: {e}"));
    let taken = p.taken.unwrap_or_else(|e| panic!("the taker: {e}"));
    assert_eq!(taken.mailbox, broker.url.shown());
    assert!(said.lock().unwrap().iter().any(|l| l.starts_with("no mailbox has the giver")), "{said:?}");
}

/// The ends at `mailboxes`, then at the Nostr relay `relay`, then at the
/// broker `broker`.
#[cfg(feature = "plain-ws")]
fn ends_with_relay(mailboxes: Vec<WsUrl>, relay: &WsUrl, broker: &WsUrl, said: &Said) -> Ends {
    let mut ends = ends_with_broker(mailboxes, broker, said);
    ends.relays = vec![relay.clone()];
    ends
}

#[cfg(feature = "plain-ws")]
#[tokio::test]
async fn where_no_mailbox_answers_the_ends_meet_at_a_nostr_relay_before_a_broker() {
    let relay = mailbox_harness::nostr::start().await;
    let broker = mailbox_harness::broker::start().await;
    let said = Said::default();
    let ends = ends_with_relay(vec![nobody_there()], &relay.url, &broker.url, &said);
    let p = pairing_between(&ends, &ends, same).await;
    let given = p.given.unwrap_or_else(|e| panic!("the giver: {e}"));
    let taken = p.taken.unwrap_or_else(|e| panic!("the taker: {e}"));
    assert_eq!((given.operator, given.done.admitted, taken.offer.node), (OPERATOR, true, NODE));
    assert_eq!(given.mailbox, relay.url.shown(), "the lines name the relay");
    assert_eq!(taken.mailbox, relay.url.shown());
    assert!(broker.published().is_empty(), "no byte at the broker");
    let said = said.lock().unwrap();
    let told = said.iter().filter(|line| line.contains(run::NOSTR_WORDS)).count();
    assert_eq!(told, 2, "one event at each end before its first relay: {said:?}");
    assert!(said.iter().all(|line| !line.contains(run::BROKER_WORDS)), "{said:?}");
    assert!(said.iter().all(|line| !line.contains(&p.code)), "no line holds the code");
}

#[cfg(feature = "plain-ws")]
#[tokio::test]
async fn a_taker_that_finds_no_giver_at_a_mailbox_or_a_relay_looks_at_the_brokers() {
    let relay = mailbox_harness::nostr::start().await;
    let broker = mailbox_harness::broker::start().await;
    let (_, mailbox, _server) = mailboxes("relay").await.into_iter().next().expect("the stand-in mailbox");
    let said = Said::default();
    // The giver reaches no mailbox and no relay; the taker reaches one of
    // each, which have no giver of the code.
    let giver = ends_with_relay(vec![nobody_there()], &nobody_there(), &broker.url, &said);
    let taker = ends_with_relay(vec![mailbox], &relay.url, &broker.url, &said);
    let p = pairing_between(&giver, &taker, same).await;
    p.given.unwrap_or_else(|e| panic!("the giver: {e}"));
    let taken = p.taken.unwrap_or_else(|e| panic!("the taker: {e}"));
    assert_eq!(taken.mailbox, broker.url.shown());
    let said = said.lock().unwrap();
    for line in ["no mailbox has the giver", "no Nostr relay has the giver", "no Nostr relay answered"] {
        assert!(said.iter().any(|l| l.starts_with(line)), "{line}: {said:?}");
    }
}

/// The ends at `mailboxes`, then at the Nostr relay `relay`, then at the
/// WebTorrent tracker `tracker`, then at the broker `broker`.
#[cfg(feature = "plain-ws")]
fn ends_with_tracker(mailboxes: Vec<WsUrl>, relay: &WsUrl, tracker: &WsUrl, broker: &WsUrl, said: &Said) -> Ends {
    let mut ends = ends_with_relay(mailboxes, relay, broker, said);
    ends.trackers = vec![tracker.clone()];
    ends
}

#[cfg(feature = "plain-ws")]
#[tokio::test]
async fn where_no_mailbox_or_relay_answers_the_ends_meet_at_a_tracker_before_a_broker() {
    let tracker = mailbox_harness::tracker::start().await;
    let broker = mailbox_harness::broker::start().await;
    let said = Said::default();
    let ends = ends_with_tracker(vec![nobody_there()], &nobody_there(), &tracker.url, &broker.url, &said);
    let p = pairing_between(&ends, &ends, same).await;
    let given = p.given.unwrap_or_else(|e| panic!("the giver: {e}"));
    let taken = p.taken.unwrap_or_else(|e| panic!("the taker: {e}"));
    assert_eq!((given.operator, given.done.admitted, taken.offer.node), (OPERATOR, true, NODE));
    assert_eq!(given.mailbox, tracker.url.shown(), "the lines name the tracker");
    assert_eq!(taken.mailbox, tracker.url.shown());
    assert!(broker.published().is_empty(), "no byte at the broker");
    let said = said.lock().unwrap();
    for words in [run::NOSTR_WORDS, run::TRACKER_WORDS] {
        let told = said.iter().filter(|line| line.contains(words)).count();
        assert_eq!(told, 2, "one event at each end before its first place of the kind: {said:?}");
    }
    assert!(said.iter().any(|l| l.starts_with("no Nostr relay answered")), "{said:?}");
    assert!(said.iter().all(|line| !line.contains(run::BROKER_WORDS)), "{said:?}");
    assert!(said.iter().all(|line| !line.contains(&p.code)), "no line holds the code");
}

#[cfg(feature = "plain-ws")]
#[tokio::test]
async fn a_taker_that_finds_no_giver_at_a_tracker_looks_at_the_brokers() {
    let tracker = mailbox_harness::tracker::start().await;
    let broker = mailbox_harness::broker::start().await;
    let said = Said::default();
    // The giver reaches no tracker; the taker reaches one, which has no
    // giver of the code.
    let giver = ends_with_tracker(vec![nobody_there()], &nobody_there(), &nobody_there(), &broker.url, &said);
    let taker = ends_with_tracker(vec![nobody_there()], &nobody_there(), &tracker.url, &broker.url, &said);
    let p = pairing_between(&giver, &taker, same).await;
    p.given.unwrap_or_else(|e| panic!("the giver: {e}"));
    let taken = p.taken.unwrap_or_else(|e| panic!("the taker: {e}"));
    assert_eq!(taken.mailbox, broker.url.shown());
    let said = said.lock().unwrap();
    for line in ["no WebTorrent tracker has the giver", "no WebTorrent tracker answered"] {
        assert!(said.iter().any(|l| l.starts_with(line)), "{line}: {said:?}");
    }
}

/// The ends at `mailboxes`, then at the ntfy server `server`, then at the
/// Nostr relay `relay`, then at the broker `broker`.
#[cfg(feature = "plain-ws")]
fn ends_with_ntfy(
    mailboxes: Vec<WsUrl>,
    server: &pod_wormhole::ntfy::Point,
    relay: &WsUrl,
    broker: &WsUrl,
    said: &Said,
) -> Ends {
    let mut ends = ends_with_relay(mailboxes, relay, broker, said);
    ends.ntfy = vec![server.clone()];
    let poll = Duration::from_millis(100);
    ends.pace = pod_wormhole::ntfy::Pace { poll, waiting: poll * 2, retry: poll };
    ends
}

#[cfg(feature = "plain-ws")]
#[tokio::test]
async fn where_no_mailbox_answers_the_ends_meet_at_an_ntfy_server_before_a_relay() {
    let server = mailbox_harness::ntfy::start().await;
    let relay = mailbox_harness::nostr::start().await;
    let broker = mailbox_harness::broker::start().await;
    let said = Said::default();
    let ends = ends_with_ntfy(vec![nobody_there()], &server.url, &relay.url, &broker.url, &said);
    let p = pairing_between(&ends, &ends, same).await;
    let given = p.given.unwrap_or_else(|e| panic!("the giver: {e}"));
    let taken = p.taken.unwrap_or_else(|e| panic!("the taker: {e}"));
    assert_eq!((given.operator, given.done.admitted, taken.offer.node), (OPERATOR, true, NODE));
    assert_eq!(given.mailbox, server.url.shown(), "the lines name the ntfy server");
    assert_eq!(taken.mailbox, server.url.shown());
    assert!(relay.events().is_empty(), "no event at the relay");
    let said = said.lock().unwrap();
    let told: Vec<&String> = said.iter().filter(|line| line.contains(run::NTFY_WORDS)).collect();
    assert_eq!(told.len(), 2, "one event at each end before its first ntfy server: {said:?}");
    assert!(told.iter().all(|l| l.starts_with("no mailbox answered")), "{said:?}");
    assert!(said.iter().all(|line| !line.contains(run::NOSTR_WORDS)), "{said:?}");
    assert!(said.iter().all(|line| !line.contains(&p.code)), "no line holds the code");
}

#[cfg(feature = "plain-ws")]
#[tokio::test]
async fn where_the_upgrade_is_refused_the_ends_meet_at_an_ntfy_server_before_a_mailbox() {
    let server = mailbox_harness::ntfy::start().await;
    let (_, mailbox, _keep) = mailboxes("ntfy").await.into_iter().next().expect("the stand-in mailbox");
    let said = Said::default();
    let mut ends = ends_with_ntfy(vec![mailbox], &server.url, &nobody_there(), &nobody_there(), &said);
    ends.upgrade_refused = true;
    let p = pairing_between(&ends, &ends, same).await;
    let given = p.given.unwrap_or_else(|e| panic!("the giver: {e}"));
    let taken = p.taken.unwrap_or_else(|e| panic!("the taker: {e}"));
    assert_eq!((given.mailbox, taken.mailbox), (server.url.shown(), server.url.shown()), "the ntfy server first");
    let said = said.lock().unwrap();
    let told = said.iter().filter(|l| l.starts_with(run::UPGRADE_REFUSED) && l.contains(run::NTFY_WORDS)).count();
    assert_eq!(told, 2, "one event at each end before its first ntfy server: {said:?}");
}

#[tokio::test]
async fn with_no_broker_a_run_that_reaches_no_mailbox_fails_as_before() {
    let said = Said::default();
    let opened = run::opened(&ends(vec![nobody_there()], &said), exchange::PAIR.versions()).await;
    assert!(matches!(opened, Err(Failed::Unreachable(_))), "{:?}", opened.err());
    assert!(said.lock().unwrap().iter().all(|line| !line.contains(run::BROKER_WORDS)));
}
