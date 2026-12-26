//! The nets of a public relay (`docs/relay-nets.md`, T-4529) against a live
//! relay, on request only: `PODSSH_LIVE_RELAY=HOST cargo test -p pod-relay
//! --features pair --test nets_live -- --ignored --nocapture --test-threads 1`.
//! Each run makes its keys, and each test ends with a deletion of its list.
//! Each test takes one of the 8 new owners that a relay lets an address have
//! in a day. No test prints a token.
#![cfg(feature = "pair")]

mod support;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use pod_core::entropy::Entropy as _;
use pod_identity::Identity;
use pod_relay::pair::nets::{Got, Index, Listed, Member, NetError, Put, Taken, owner_id, put, sshsig};
use pod_relay::pair::renew::{Renewed, renew};
use pod_relay::pair::{Pair, PairContext};
use pod_relay::relay::{self, Relay};
use pod_relay::reverse::several::NODE_ENDS;
use pod_relay::reverse::{
    Exit, Handler, Layered, NodeConfig, Opening, OperatorConfig, OperatorLimits, Outcome, SessionId, Settings, Wire,
    operator, run,
};
use pod_relay_core::ssh::nets::{Ask as Asked, path};
use pod_session::client::{self, Found};
use pod_session::resume::{self, Next};
use pod_session::{Ask, OsEntropy};
use pod_ws::Trust;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

const MIB: usize = 1024 * 1024;
const LIMIT: Duration = Duration::from_secs(30);
/// The relay of the run, `HOST` or `HOST:PORT`. There is no default: a relay
/// that keeps no nets fails each test.
const LIVE_RELAY: &str = "PODSSH_LIVE_RELAY";
/// The words of the close of what a removed key had open.
const GONE: &str = "not a member of the net";

/// Each session echoes its bytes.
struct Echo;

impl Handler for Echo {
    type Stream = DuplexStream;

    fn open(&self, _id: SessionId) -> Opening<DuplexStream> {
        Box::pin(async {
            let (ours, theirs) = tokio::io::duplex(256 * 1024);
            let (mut from, mut to) = tokio::io::split(theirs);
            tokio::spawn(async move {
                let _ = tokio::io::copy(&mut from, &mut to).await;
                let _ = to.shutdown().await;
            });
            Ok(ours)
        })
    }
}

/// The context of a run, which lives as long as the test binary.
fn context() -> &'static PairContext<'static> {
    let named = std::env::var(LIVE_RELAY).expect("PODSSH_LIVE_RELAY: the relay of the run, HOST or HOST:PORT");
    let relay: &'static Relay = Box::leak(Box::new(relay::parse_relay(&named).expect("PODSSH_LIVE_RELAY")));
    let file = std::env::var_os("SSL_CERT_FILE").map(|file| Trust::File(file.into()));
    let trust: &'static Trust = Box::leak(Box::new(file.unwrap_or(Trust::Default)));
    Box::leak(Box::new(PairContext { ctx: support::live(), relay, trust, timeout: LIMIT }))
}

/// A key of this run alone.
fn fresh() -> Identity {
    let mut seed = [0u8; 32];
    pod_core::entropy::OsEntropy.fill(&mut seed).expect("the system's randomness");
    Identity::from_seed(&seed)
}

fn now_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

fn signed(owner: &Identity, index: &Index, body: Option<Vec<u8>>) -> Put {
    let index = index.to_text();
    let signature = owner.sign(&sshsig::to_sign(sshsig::NAMESPACE, index.as_bytes()));
    let signature = STANDARD.encode(sshsig::blob(&owner.public().0, sshsig::NAMESPACE, &signature));
    Put { index, signature, body }
}

/// The list of `serial` with the machines of `members`, for one day.
fn list(owner: &Identity, serial: u64, members: &[&Identity]) -> Put {
    let body = format!("the document of the serial {serial}\n").repeat(500).into_bytes();
    let issued = now_s();
    let listed = Listed {
        expires: issued + 86_400,
        body: Sha256::digest(&body).into(),
        size: body.len() as u64,
        members: members.iter().map(|member| member.public().0).collect(),
    };
    signed(owner, &Index { owner: owner.public().0, serial, issued, list: Some(listed) }, Some(body))
}

fn deletion(owner: &Identity, serial: u64, issued: u64) -> Put {
    signed(owner, &Index { owner: owner.public().0, serial, issued, list: None }, None)
}

/// The value of `asked`, with its time on stderr.
async fn timed<T>(what: &str, asked: impl Future<Output = T>) -> T {
    let start = Instant::now();
    let answer = asked.await;
    eprintln!("time   {what}: {} ms", start.elapsed().as_millis());
    answer
}

/// The refusal of `answer`, which must have the status and the code, and
/// whose words a person can read: they go to stderr.
fn refused<T>(what: &str, answer: Result<T, NetError>, status: u16, code: &str) {
    let Err(error) = answer else { panic!("{what}: not refused, and {code} is due") };
    eprintln!("words  {what}: {error}");
    match error {
        NetError::Refused(why) => {
            assert_eq!((why.status, why.code.as_str()), (status, code), "{what}: {}", why.words);
            assert!(!why.words.is_empty(), "{what}: no words");
        }
        other => panic!("{what}: {other}"),
    }
}

/// A node that runs: its lines with their times, its stop and its end.
struct Node {
    lines: Arc<Mutex<Vec<(Instant, String)>>>,
    stop: Arc<Notify>,
    task: JoinHandle<Exit>,
}

impl Node {
    /// The node of `pair` with `handler`, once the relay has its socket.
    async fn start<H: Handler>(ctx: &'static PairContext<'static>, pair: Pair, handler: H) -> Node {
        let (lines, stop) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Notify::new()));
        let (said, stopper) = (lines.clone(), stop.clone());
        let task = tokio::spawn(async move {
            let say = move |line: String| said.lock().unwrap().push((Instant::now(), line));
            let settings = Settings { first_conflict: LIMIT, ..Settings::default() };
            let mut config = NodeConfig {
                pair,
                label: None,
                trust: ctx.trust,
                ctx: ctx.ctx,
                timeout: LIMIT,
                settings,
                repair: None,
                wire: Wire::Tls,
                say: Some(&say),
            };
            run(&mut config, Arc::new(handler), async move { stopper.notified().await }).await
        });
        let node = Node { lines, stop, task };
        node.said("online").await;
        node
    }

    /// The time of the first line with `words`.
    async fn said(&self, words: &str) -> (Instant, String) {
        let deadline = Instant::now() + LIMIT;
        loop {
            let found = self.lines.lock().unwrap().iter().find(|(_, line)| line.contains(words)).cloned();
            if let Some(found) = found {
                return found;
            }
            assert!(Instant::now() < deadline, "no line with {words:?}: {:?}", self.lines.lock().unwrap());
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }

    async fn stop(self) {
        self.stop.notify_one();
        let exit = tokio::time::timeout(LIMIT, self.task).await.expect("the node stops").unwrap();
        assert!(matches!(exit, Exit::Stopped), "{exit:?}");
    }
}

/// The name and the token of one leg.
type Token = (String, String);

async fn draw(ctx: &PairContext<'_>, owner: &Identity, member: &Identity, node: &Identity) -> Result<Token, NetError> {
    let mut member = Member::new(ctx, owner_id(&owner.public()), member);
    let drawn = member.leg(&node.public()).await?;
    Ok((drawn.name.clone(), drawn.token().to_string()))
}

/// The operator's end of a leg: its stream, and how it ends.
type Leg = (DuplexStream, JoinHandle<Outcome>);

async fn open(ctx: &PairContext<'_>, (name, token): &Token, layer: bool) -> Result<Leg, pod_ws::ConnectError> {
    let config = OperatorConfig {
        relay: ctx.relay,
        name,
        connect_token: token,
        trust: ctx.trust,
        ctx: ctx.ctx,
        timeout: LIMIT,
        limits: OperatorLimits { node_ends: layer.then_some(NODE_ENDS), ..OperatorLimits::default() },
        wire: Wire::Tls,
    };
    let (io, user) = tokio::io::duplex(256 * 1024);
    Ok((user, operator::start(&config, io).await?))
}

fn pattern(seed: u8) -> Vec<u8> {
    (0..MIB).map(|i| (i as u8).wrapping_mul(31).wrapping_add(seed)).collect()
}

/// `payload` goes to the node on `user`, and the same bytes come back.
async fn echoes(user: &mut DuplexStream, payload: &[u8]) {
    let (mut from, mut to) = tokio::io::split(user);
    let mut back = vec![0; payload.len()];
    let both = async { tokio::join!(to.write_all(payload), from.read_exact(&mut back)) };
    let (sent, read) = tokio::time::timeout(LIMIT, both).await.expect("the echo in time");
    sent.expect("the bytes go");
    read.expect("the bytes come back");
    assert!(back == payload, "the bytes came back changed");
}

/// 1 MiB each way in a session of the resumable layer. Its first leg is cut
/// in the middle, and it goes on with a leg that the member draws then.
async fn layered(ctx: &'static PairContext<'static>, owner: &Identity, member: &Identity, node: &Identity) {
    let (first, leg) =
        open(ctx, &draw(ctx, owner, member, node).await.expect("a leg"), true).await.expect("its upgrade");
    let settings = pod_session::Settings::default().on_the_pair();
    let client = client::start(first, Ask::New, settings, &mut OsEntropy).await.expect("the layer's handshake");
    assert!(matches!(client.found(), Found::Layer { .. }), "{}", client.found());
    let (app, mut user) = tokio::io::duplex(256 * 1024);
    let connect = |_: &pod_session::Ended| async {
        match draw(ctx, owner, member, node).await {
            Ok(token) => match open(ctx, &token, true).await {
                Ok((link, _)) => Next::Link(link),
                Err(e) => Next::Retry(e.to_string()),
            },
            Err(e) => Next::Retry(e.to_string()),
        }
    };
    let resumed = Mutex::new(0);
    let note = |note: resume::Note| {
        if matches!(note, resume::Note::Resumed { .. }) {
            *resumed.lock().unwrap() += 1;
        }
    };
    let (payload, entropy) = (pattern(7), &mut OsEntropy);
    let used = async {
        echoes(&mut user, &payload[..MIB / 2]).await;
        leg.abort();
        echoes(&mut user, &payload[MIB / 2..]).await;
        user.shutdown().await.expect("the end of the input");
        let mut rest = Vec::new();
        user.read_to_end(&mut rest).await.expect("the end of the session");
    };
    let session = Box::pin(resume::run(client, app, connect, note, entropy));
    let (outcome, ()) = tokio::time::timeout(LIMIT * 2, async { tokio::join!(session, used) }).await.expect("in time");
    let resumed = *resumed.lock().unwrap();
    eprintln!("layer  1 MiB each way, {resumed} resume: {outcome:?}");
    assert!(resumed >= 1, "the cut leg was not replaced");
}

/// The time at which `leg` ended, as that of a removed key.
async fn ended(leg: JoinHandle<Outcome>) -> Instant {
    let outcome = tokio::time::timeout(LIMIT, leg).await.expect("the leg ends").unwrap();
    assert_eq!(outcome, Outcome::Ended { code: 1008, reason: GONE.into() });
    Instant::now()
}

/// The owner lists two machines, which read, join, and carry bytes to each
/// other; a new list ends all that the second one has; a deletion ends the
/// rest, and a list comes back after it with a higher serial alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "a live relay that keeps nets: run with PODSSH_LIVE_RELAY and --ignored"]
async fn a_net_from_its_first_list_to_its_deletion() {
    let ctx = context();
    let (owner, laptop, lab, phone) = (fresh(), fresh(), fresh(), fresh());
    let id = owner_id(&owner.public());
    let first = now_s() - 1000;
    let begin = list(&owner, first, &[&laptop, &lab]);
    let taken = timed("a first list", put(ctx, &begin)).await.expect("the relay takes the list");
    assert!(taken.changed && taken.times.serial == first, "{taken:?}");

    for machine in [&laptop, &lab, &owner] {
        let mut member = Member::new(ctx, id, machine);
        let got = timed("a read, two round trips", member.get(0)).await.expect("the list");
        assert!(matches!(&got, Got::Newer(_, list) if *list.put() == begin), "{got:?}");
        let again = timed("a read of nothing new, one round trip", member.get(first)).await.expect("no change");
        assert!(matches!(again, Got::Same(times) if times.serial == first), "{again:?}");
    }
    let mut member = Member::new(ctx, id, &laptop);
    refused("a leg to a machine with no node", member.leg(&lab.public()).await, 404, "no_node");
    refused("a leg to a key on no list", member.leg(&phone.public()).await, 404, "not_in_net");
    let mut stranger = Member::new(ctx, id, &phone);
    refused("a read of a stranger", stranger.get(0).await, 403, "not_listed");
    refused("a pair of a stranger", stranger.pair().await, 403, "not_listed");
    refused("a leg of a stranger", stranger.leg(&lab.public()).await, 403, "not_listed");

    // The node of the lab, plain, and then with the resumable layer.
    let pair = timed("a pair", Member::new(ctx, id, &lab).pair()).await.expect("a pair");
    let copy = || Pair::for_node(ctx.relay.clone(), &pair.name, pair.node_token()).expect("the node's part");
    let node = Node::start(ctx, copy(), Echo).await;
    let token = timed("a draw, two round trips", draw(ctx, &owner, &laptop, &lab)).await.expect("a leg");
    let (mut user, leg) = timed("an upgrade", open(ctx, &token, false)).await.expect("the leg opens");
    timed("1 MiB each way", echoes(&mut user, &pattern(1))).await;
    user.shutdown().await.unwrap();
    let outcome = tokio::time::timeout(LIMIT, leg).await.expect("in time").unwrap();
    assert!(outcome.is_success(), "{outcome:?}");
    assert!(open(ctx, &token, false).await.is_err(), "the token of one leg opened two");
    node.stop().await;
    let budget = pod_relay::reverse::layered::NODE_BUDGET;
    let layer = Layered::new(Echo, pod_session::Settings::default().on_the_pair(), budget);
    let node = Node::start(ctx, copy(), layer).await;
    layered(ctx, &owner, &laptop, &lab).await;
    node.stop().await;
    let renewed = renew(ctx, &copy()).await.expect("the node token renews the pair");
    assert!(matches!(renewed, Renewed::Until(end) if end >= pair.expires_ms), "{renewed:?}");

    // Each machine has a node and a leg to the other, and the lab a token.
    let lab_node = Node::start(ctx, copy(), Echo).await;
    let own = Member::new(ctx, id, &laptop).pair().await.expect("a pair");
    let laptop_node = Node::start(ctx, own, Echo).await;
    let (mut to_lab, at_lab) =
        open(ctx, &draw(ctx, &owner, &laptop, &lab).await.expect("a leg"), false).await.expect("it opens");
    let (mut of_lab, by_lab) =
        open(ctx, &draw(ctx, &owner, &lab, &laptop).await.expect("a leg"), false).await.expect("it opens");
    echoes(&mut to_lab, b"to the lab").await;
    echoes(&mut of_lab, b"of the lab").await;
    let unused = draw(ctx, &owner, &lab, &laptop).await.expect("a token before the removal");
    let next = list(&owner, first + 1, &[&laptop, &phone]);
    let (theirs, own) = (tokio::spawn(ended(at_lab)), tokio::spawn(ended(by_lab)));
    let start = Instant::now();
    let taken = put(ctx, &next).await.expect("the relay takes the new list");
    let answered = start.elapsed();
    assert!(taken.changed);
    let (closed, line) = lab_node.said(GONE).await;
    assert!(line.contains("1008"), "{line}");
    let (theirs, own) = (theirs.await.expect("the leg to the lab"), own.await.expect("the leg of the lab"));
    let since = |at: Instant| at.duration_since(start).as_millis();
    eprintln!("time   the put of a removal: {} ms", answered.as_millis());
    eprintln!("time   from the start of it to the close at the node of the lab: {} ms", since(closed));
    eprintln!("time   to the close of the leg to the lab, and of the lab: {}, {} ms", since(theirs), since(own));
    let exit = tokio::time::timeout(LIMIT, lab_node.task).await.expect("the node ends").unwrap();
    eprintln!("words  the node of a removed machine: {line}; then {exit:?}");
    assert!(matches!(&exit, Exit::Forbidden(why) if why.contains(GONE)), "{exit:?}");

    let again = put(ctx, &next).await.expect("the same index");
    assert_eq!(again, Taken { times: again.times, changed: false });
    assert_eq!(again.times.taken_ms, taken.times.taken_ms);
    let mut removed = Member::new(ctx, id, &lab);
    refused("a read after the removal", removed.get(first).await, 403, "not_listed");
    refused("a pair after the removal", removed.pair().await, 403, "not_listed");
    refused("a leg after the removal", removed.leg(&laptop.public()).await, 403, "not_listed");
    let late = open(ctx, &unused, false).await.map(|_| ()).expect_err("a token of before the removal");
    eprintln!("words  a token of before the removal: {late}");
    assert!(matches!(late, pod_ws::ConnectError::Refused { status: 403, .. }), "{late:?}");
    let ended_pair = renew(ctx, &copy()).await.expect_err("the pair of a removed machine");
    eprintln!("words  the renewal of a removed pair: {ended_pair}");

    // The laptop keeps its pair and its node; the phone is a member now.
    let (mut user, leg) =
        open(ctx, &draw(ctx, &owner, &phone, &laptop).await.expect("a leg"), false).await.expect("it opens");
    echoes(&mut user, b"of the phone").await;
    let gone = deletion(&owner, first + 2, now_s());
    let done = timed("a deletion", put(ctx, &gone)).await.expect("the relay takes the deletion");
    assert!(done.changed);
    laptop_node.said(GONE).await;
    ended(leg).await;
    refused("a read after the deletion", Member::new(ctx, id, &laptop).get(0).await, 403, "not_listed");
    let floor = Member::new(ctx, id, &owner).get(0).await.expect("the owner reads the floor");
    assert!(matches!(floor, Got::Gone { times, deleted: true } if times.serial == first + 2), "{floor:?}");
    refused("a list under the deletion", put(ctx, &next).await, 409, "old_serial");
    let other = list(&owner, first + 2, &[&laptop]);
    refused("a list of the serial of the deletion", put(ctx, &other).await, 409, "serial_conflict");
    let back = put(ctx, &list(&owner, first + 3, &[&laptop])).await.expect("a list after a deletion");
    assert!(back.changed);
    let read = Member::new(ctx, id, &laptop).get(first).await.expect("the list is back");
    assert!(matches!(&read, Got::Newer(times, _) if times.serial == first + 3), "{read:?}");
    put(ctx, &deletion(&owner, first + 4, now_s())).await.expect("the last deletion");
}

/// What the relay says to the three fields of a put, sent as they are.
async fn raw(ctx: &PairContext<'_>, owner: &str, fields: &Value) -> (u16, Value) {
    let target = format!("/v1/net/{owner}/put");
    let body = fields.to_string().into_bytes();
    let (host, port) = (&ctx.relay.host, ctx.relay.port);
    let asked = pod_ws::client::https_post_json(&ctx.ctx.way, host, port, &target, &body, ctx.trust, ctx.timeout);
    let answer = asked.await.expect("an answer");
    (answer.status, serde_json::from_slice(&answer.body).unwrap_or(Value::Null))
}

/// The status and the word of `answer` that the vectors use.
fn word((status, answer): &(u16, Value)) -> (u16, String) {
    let word = match (status, answer["changed"].as_bool()) {
        (200, Some(true)) => "taken",
        (200, Some(false)) => "same",
        _ => answer["code"].as_str().unwrap_or("no code"),
    };
    (*status, word.to_string())
}

fn status_of(word: &str) -> u16 {
    match word {
        "taken" | "same" => 200,
        "bad_request" => 400,
        "old_serial" | "serial_conflict" => 409,
        "too_large" => 413,
        _ => 422,
    }
}

/// The rows of a story that one owner can live now, each with the number that
/// its serial goes up by, so that the row before it is the record of `held`.
const STORY: [(&str, u64); 14] = [
    ("a first list", 0),
    ("the same list again", 0),
    ("an older serial", 0),
    ("another list of the same serial", 0),
    ("an issue before that of the last serial", 0),
    ("a higher serial", 0),
    ("a deletion", 1),
    ("the same deletion again", 1),
    ("an older serial after a deletion", 1),
    ("a list of the serial of a deletion", 1),
    ("a list after a deletion", 1),
    ("a list with no member", 4),
    ("a list of the longest life", 5),
    ("a serial as high as its issue", 0),
];

/// Each put of `net-index.json` that the time of the run allows: a fault of
/// the bytes goes as the row has it, and a row that needs a record goes in a
/// story that an owner of this run signs.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "a live relay that keeps nets: run with PODSSH_LIVE_RELAY and --ignored"]
async fn each_put_of_the_vectors_gets_its_code() {
    let ctx = context();
    let file = concat!(env!("CARGO_MANIFEST_DIR"), "/../pod-relay-core/vectors/net-index.json");
    let doc: Value = serde_json::from_str(&std::fs::read_to_string(file).expect("the vectors")).expect("JSON");
    let rows: HashMap<&str, &Value> =
        doc["puts"].as_array().unwrap().iter().map(|row| (row["name"].as_str().unwrap(), row)).collect();
    let (mut wrong, mut count) = (Vec::new(), 0);
    let mut judge = |name: &str, want: &str, answer: &(u16, Value)| {
        count += 1;
        if word(answer) != (status_of(want), want.to_string()) {
            wrong.push(format!("{name}: {:?}, not {want}: {}", word(answer), answer.1));
        }
    };
    let by_time = ["taken", "same", "old_serial", "serial_conflict", "ended", "clock"];
    for (name, row) in &rows {
        let want = row["want"].as_str().unwrap();
        if by_time.contains(&want) {
            continue;
        }
        let zeros = row["body_zeros"].as_u64().map(|zeros| json!(STANDARD.encode(vec![0; zeros as usize])));
        let body = zeros.unwrap_or_else(|| row["body"].clone());
        let fields = json!({ "index": row["index"], "signature": row["signature"], "body": body });
        judge(name, want, &raw(ctx, row["owner"].as_str().unwrap(), &fields).await);
    }

    let owner = fresh();
    let id = owner_id(&owner.public()).hex();
    let ours = |row: &Value, up: u64| {
        let mut index = Index::parse(row["index"].as_str().unwrap()).unwrap_or_else(|_| panic!("{}", row["name"]));
        (index.owner, index.serial) = (owner.public().0, index.serial + up);
        let body = row["body"].as_str().map(|body| STANDARD.decode(body).unwrap());
        signed(&owner, &index, body).json()
    };
    for (name, up) in STORY {
        let row = rows[name];
        judge(name, row["want"].as_str().unwrap(), &raw(ctx, &id, &ours(row, up)).await);
    }
    // The two bounds of `issued`, some seconds from the relay's own clock.
    let last = 1_793_577_600;
    for (serial, ahead, want) in [(last + 1, 700, "clock"), (last + 1, 580, "taken")] {
        let name = format!("an issue {ahead} s ahead of now");
        judge(&name, want, &raw(ctx, &id, &deletion(&owner, serial, now_s() + ahead).json()).await);
    }
    eprintln!("{count} puts of the vectors, {} wrong", wrong.len());
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(path(&owner_id(&owner.public()), &Asked::Put), format!("/v1/net/{id}/put"));
}
