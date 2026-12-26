//! Pairing by a short code at the daemon's mailbox (`/v1/mailbox`), on the
//! loopback, with `pod-relay`'s own ends of a code, as podssh's tests ran
//! them at its relay role's mailbox: two ends of one code agree and move each
//! part; a wrong code fails both ends and spends the code; a second use finds
//! nobody; a third end is refused while two hold the code; a client of
//! another AppID is refused at its bind.

mod reverse_harness;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_identity::PublicKey;
use pod_relay::code::exchange::{Done, Offer};
use pod_relay::code::mailbox::Mood;
use pod_relay::code::run::{self, Ends, Given, Taken, Waits};
use pod_relay::code::{Code, Failed};
use pod_relay::pair::OperatorPart;
use pod_relay_serve::ssh::mailbox::APPID;
use pod_wormhole::words;
use pod_ws::url::WsUrl;
use reverse_harness::{LIMIT, Role, closed, next_text};
use serde_json::json;
use zeroize::Zeroizing;

const NODE: PublicKey = PublicKey([0x22; 32]);
const OPERATOR: PublicKey = PublicKey([0x11; 32]);

/// Each line that a run said.
type Said = Arc<Mutex<Vec<String>>>;

/// The road, and its mailbox's URL.
async fn mailbox() -> (Role, WsUrl) {
    let role = Role::start().await;
    let url = WsUrl::parse(&format!("ws://127.0.0.1:{}/v1/mailbox", role.relay.port)).unwrap();
    (role, url)
}

fn waits() -> Waits {
    // A taker at a mailbox that lists no nameplate waits `giver` for nobody.
    Waits { life: Duration::from_secs(60), giver: Duration::from_secs(5), step: Duration::from_secs(20) }
}

fn ends(url: &WsUrl, said: &Said) -> Ends {
    let said = said.clone();
    let way = reverse_harness::context().way;
    let mut config = pod_wormhole::Config::new(APPID, "pod-relay-serve-test", "0.0.0", way);
    config.events = Arc::new(move |event: pod_core::Event| said.lock().unwrap().push(event.text));
    Ends::new(vec![url.clone()], config)
}

/// The offer of a node of a pair that `role` made: the operator's part of
/// it, which the code moves through the same road's mailbox.
fn offer(role: &Role) -> Offer {
    let now = pod_relay_serve::ssh::now_ms();
    let made = role.ssh.pairs.make(now).expect("a pair");
    let token = Zeroizing::new(made.connect.clone());
    let relay = format!("127.0.0.1:{}", role.relay.port);
    let part = OperatorPart::checked(&relay, made.name.clone(), token, made.expires_ms as i64, now as i64).unwrap();
    Offer { label: "lab".into(), node: NODE, part: Some(part) }
}

/// What a pairing of two ends gave, and the code that the giver showed.
struct Pairing {
    offer: Offer,
    given: Result<Given, Failed>,
    taken: Result<Taken, Failed>,
    code: String,
}

/// A pairing at `url`, the taker typing `typed` of the code that the giver
/// showed.
async fn pairing(role: &Role, url: &WsUrl, said: &Said, typed: fn(&str) -> String) -> Pairing {
    let ends = ends(url, said);
    let offer = offer(role);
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
        let given = run::give(&ends, &waits, &offer, &mut show, &mut admit).await;
        drop(show);
        given
    };
    let taking = async {
        let shown = shown_rx.await.expect("the giver showed a code");
        let code = Code::parse(&typed(&shown)).expect("a code");
        let mut check = |offer: &Offer| if offer.node == NODE { Ok(()) } else { Err("another node".to_string()) };
        (run::take(&ends, &waits, &code, &OPERATOR, &mut check).await, shown)
    };
    let (given, (taken, code)) = tokio::join!(giving, taking);
    Pairing { offer, given, taken, code }
}

/// A taker alone of `shown` at `url`.
async fn take_only(url: &WsUrl, said: &Said, shown: &str) -> Result<Taken, Failed> {
    let code = Code::parse(shown).expect("a code");
    let mut check = |_: &Offer| Ok(());
    run::take(&ends(url, said), &waits(), &code, &OPERATOR, &mut check).await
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_podssh_ends_of_one_code_agree_and_move_each_part() {
    let (role, url) = mailbox().await;
    let said = Said::default();
    let p = pairing(&role, &url, &said, same).await;
    let given = p.given.unwrap_or_else(|e| panic!("the giver: {e}"));
    let taken = p.taken.unwrap_or_else(|e| panic!("the taker: {e}"));
    assert_eq!(given.operator, OPERATOR);
    assert!(given.done.admitted);
    assert_eq!((taken.offer.label.as_str(), taken.offer.node), ("lab", NODE));
    let (part, sent) = (taken.offer.part.as_ref().expect("the operator's part"), p.offer.part.as_ref().unwrap());
    assert_eq!((part.name.as_str(), part.connect_token()), (sent.name.as_str(), sent.connect_token()));
    assert_eq!(part.relay.port, role.relay.port, "the part names the road");
    assert_eq!(taken.done, Done { admitted: true, said: "in the test's allowlist".into() });
    // The road learns no code: no line of its holds a word of it.
    let lines = role.events.lock().unwrap().clone();
    for word in p.code.split('-').skip(1) {
        assert!(!lines.iter().any(|l| l.contains(word)), "{word} in {lines:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wrong_code_fails_both_ends_and_spends_the_code() {
    let (role, url) = mailbox().await;
    let said = Said::default();
    let p = pairing(&role, &url, &said, wrong).await;
    assert_eq!(p.given.err(), Some(Failed::WrongCode), "the giver");
    assert_eq!(p.taken.err(), Some(Failed::WrongCode), "the taker");
    // The right code, after the one failed exchange: nobody holds it.
    let again = take_only(&url, &said, &p.code).await;
    assert_eq!(again.err(), Some(Failed::Nobody), "the right code after a wrong one");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_use_of_a_code_finds_nobody() {
    let (role, url) = mailbox().await;
    let said = Said::default();
    let p = pairing(&role, &url, &said, same).await;
    assert!(p.given.is_ok() && p.taken.is_ok(), "the first use");
    let again = take_only(&url, &said, &p.code).await;
    assert_eq!(again.err(), Some(Failed::Nobody), "the second use");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_third_end_is_refused_while_two_hold_the_code() {
    let (_role, url) = mailbox().await;
    let said = Said::default();
    let ends = ends(&url, &said);
    let versions = json!({ "podssh-test": 1 });
    let (mut giver, code) = run::opened(&ends, versions.clone()).await.expect("a code");
    let first = run::joined(&ends, &code, versions.clone(), &waits()).await;
    let mut first = first.unwrap_or_else(|e| panic!("the first taker: {e}"));
    match run::joined(&ends, &code, versions.clone(), &waits()).await {
        Err(Failed::Refused(why)) => assert!(why.contains("two ends hold this code"), "{why}"),
        other => panic!("a third end of the code was not refused: {:?}", other.err()),
    }
    // The two that hold it go on.
    assert!(giver.agree(LIMIT).await.unwrap(), "the giver hears the first taker");
    assert_eq!(giver.confirm(LIMIT).await.unwrap(), versions);
    assert_eq!(first.confirm(LIMIT).await.unwrap(), versions);
    giver.close(Mood::Happy).await;
    first.close(Mood::Happy).await;
}

/// The mailbox serves podssh's AppID alone: a bind of another gets an
/// `error`, and the connection's next command is refused as unbound.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_of_another_appid_is_refused_at_its_bind() {
    let (role, _url) = mailbox().await;
    let client = role.socket("/v1/mailbox", "").await.expect("the mailbox's socket");
    assert_eq!(next_text(&client).await["type"], "welcome");
    let bind = json!({ "type": "bind", "appid": "example.org/other", "side": "a", "id": "1" });
    client.send_text(&bind.to_string()).await.unwrap();
    assert_eq!(next_text(&client).await["type"], "ack");
    let refused = next_text(&client).await;
    assert_eq!(refused["type"], "error", "{refused}");
}

/// A message larger than a body needs ends its connection, before the road
/// holds it. The road reads the rest of the message, so that no reset takes
/// the Close away: with less than the buffers of the sockets, only Windows
/// shows the reset.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_message_past_the_mailbox_s_size_ends_its_connection() {
    let (role, _url) = mailbox().await;
    let client = role.socket("/v1/mailbox", "").await.expect("the mailbox's socket");
    assert_eq!(next_text(&client).await["type"], "welcome");
    // Not much more than the bound: the answer to it would be a message that
    // the client takes.
    let ping = json!({ "type": "ping", "ping": "x".repeat(pod_relay_core::ssh::mailbox::MESSAGE_MOST) });
    client.send_text(&ping.to_string()).await.unwrap();
    assert_eq!(closed(&client).await.0, Some(1009));
}
