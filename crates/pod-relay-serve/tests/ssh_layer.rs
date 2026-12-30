//! The forward road in the resumable layer (`/v1/layer/`), as podssh's
//! `session_relay_resume.rs` runs its role: the road is the far end of the
//! layer for a target that speaks no layer, a standard sshd among them. A
//! forwarder in front of the road cuts the client's link at 20 points of its
//! own, with no word to either end, while 32 MiB go each way; the client of
//! `pod-relay` resumes on a new link to the same host each time, the road
//! dials the target once for the whole session, the digests are equal, and
//! each link's request names the target alone, never the layer's secret.
//! OpenSSH's client and server do the same where this host has them. The
//! road offers itself in `/relays.json`, and refuses a link before the upgrade as `/connect/`
//! does. Behind one name that two processes share, each link goes to the
//! process that named itself in its offer; and a new session past the
//! budget is refused in its handshake, before its client sent a byte of it.
//! A client that asks for the end of one direction gets the answer of a
//! target that reads to the end of its input; one that does not ask keeps
//! the old end.

mod layer_harness;
mod ssh_harness;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use base64::Engine as _;
use layer_harness::{Cutter, OpenSsh, Scratch, byte_at, data_file, echo_target, exit_of, received, send_data};
use pod_relay::forward_layer::{Dialer, carry, no_room, offer};
use pod_relay::relay::Relay;
use pod_relay_serve::ssh::Resumes;
use pod_session::client::{self, Found, Outcome};
use pod_session::{Ask, End, Ended, OsEntropy, Settings, half_close};
use sha2::{Digest, Sha256};
use ssh_harness::{Role, refusal, token};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MIB: usize = 1 << 20;
/// The bytes of each way.
const SIZE: usize = 32 * MIB;
/// The cuts of a session, each at a point of its own.
const CUTS: usize = 20;
/// The bytes of each way, and the cuts, of a session behind a shared name.
const NAMED_SIZE: usize = 16 * MIB;
const NAMED_CUTS: usize = 10;
/// The bytes of a link, both ways, before its cut: 256 KiB and up to 2 MiB
/// more, so that each cut comes before the session carried its 64 MiB.
const CUT_AT: (usize, usize) = (256 * 1024, 2 * MIB);
const LIMIT: Duration = Duration::from_secs(300);

/// The road that dials the loopback, with `resumes` for its sessions.
async fn role_with(resumes: Resumes) -> Role {
    Role::start(|ssh| {
        ssh.policy.private = true;
        ssh.resumes = resumes;
    })
    .await
}

/// The road that dials the loopback, with the default sessions.
async fn private_role() -> Role {
    role_with(Resumes::default()).await
}

/// The road as a client of `pod-relay` names it.
/// The `User-Agent` of the test's reads of `/relays.json`.
const AGENT: &str = "pod-relay-serve-test";

fn relay(role: &Role) -> Relay {
    Relay { host: "127.0.0.1".into(), port: role.port }
}

/// Whether a session ended well: its far end's `CLOSE`, with no reason, as
/// its target ended, or this side's, answered.
fn ended_well(outcome: &Outcome) -> bool {
    match outcome {
        Outcome::Layer(Ended { end: End::Closed(why), .. }) => why.is_empty(),
        Outcome::Layer(Ended { end: End::LocalEnd, .. }) => true,
        _ => false,
    }
}

/// Until the road keeps no session, 20 s at most: a session that ended is
/// forgotten at once, its target shut.
async fn until_forgotten(role: &Role) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    while role.ssh.resumes.kept() > 0 {
        assert!(tokio::time::Instant::now() < deadline, "the road still keeps {} sessions", role.ssh.resumes.kept());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_through_the_role_lives_on_20_cuts_with_one_dial_of_its_target() {
    let (role, token) = (private_role().await, token());
    let (target, dials) = echo_target(SIZE).await;
    let seed = 0x5eed_0173;
    let cutter = Cutter::start(role.port, CUTS, CUT_AT, seed).await;
    let dialer = Dialer::on_loopback(cutter.relay(), "127.0.0.1", target, &token).unwrap();
    let first = dialer.link(&mut |_: &str| {}).await.expect("the first link");
    let client = client::start(first, Ask::New, Settings::default(), &mut OsEntropy).await.expect("the handshake");
    assert!(matches!(client.found(), Found::Layer { resumed: false, .. }), "{}", client.found());
    let secret = *client.established().expect("a session of the layer").secret.bytes();

    let (app, ours) = tokio::io::duplex(256 * 1024);
    let (mut from_app, mut to_app) = tokio::io::split(ours);
    let sent = tokio::spawn(async move { send_data(&mut to_app, SIZE).await });
    let back = tokio::spawn(async move { received(&mut from_app).await });
    let mut notes = Vec::new();
    let session = carry(&dialer, client, app, |note| notes.push(note));
    let outcome = tokio::time::timeout(LIMIT, session).await.expect("the session ended within the limit");
    assert!(
        ended_well(&outcome),
        "the session did not live on its cuts: {outcome:?}, after {} cuts (seed {seed:#x}); {notes:?}",
        cutter.cuts()
    );
    let (count, digest) = tokio::time::timeout(LIMIT, back).await.expect("the bytes back").unwrap();
    assert_eq!(count, SIZE, "each byte came back");
    assert_eq!(digest, sent.await.unwrap(), "the digests of what went and what came back");
    assert!(cutter.cuts() >= CUTS, "{} cuts", cutter.cuts());
    assert_eq!(dials.load(Ordering::SeqCst), 1, "one connection to the target for the whole session");
    assert!(role.said("layer resumed"), "the road resumed the session on a new link");
    until_forgotten(&role).await;

    // No URL holds the layer's secret: each link asked for the target's
    // path alone, and a resume proves the secret inside the layer's records.
    let want = format!("GET /v1/layer/127.0.0.1/{target} HTTP/1.1");
    let heads = cutter.heads();
    assert!(heads.len() > CUTS, "a link for each cut and the last: {}", heads.len());
    let engines = [&base64::engine::general_purpose::STANDARD, &base64::engine::general_purpose::URL_SAFE_NO_PAD];
    let mut shown: Vec<String> = engines.iter().map(|e| e.encode(secret)).collect();
    shown.push(secret.iter().map(|b| format!("{b:02x}")).collect());
    for head in &heads {
        assert_eq!(head.lines().next(), Some(want.as_str()), "the request line of a link");
        assert!(!shown.iter().any(|s| head.contains(s.as_str())), "a link's request holds the layer's secret");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn openssh_through_the_role_lives_on_20_cuts_with_equal_digests() {
    let Some(openssh) = OpenSsh::find() else {
        eprintln!("did not run: no OpenSSH (ssh, sshd, ssh-keygen) or no user name here");
        return;
    };
    let dir = Scratch::new("openssh");
    let (_sshd, sshd_port) = match openssh.sshd(&dir.0) {
        Ok(server) => server,
        Err(why) => {
            eprintln!("did not run: {why}");
            return;
        }
    };
    let (role, token) = (private_role().await, token());
    let cutter = Cutter::start(role.port, CUTS, CUT_AT, 0x0173_5eed).await;
    let dialer = Dialer::on_loopback(cutter.relay(), "127.0.0.1", sshd_port, &token).unwrap();
    let want = data_file(&dir.0.join("data"), SIZE);
    // OpenSSH's client reaches the layer's client through a socket of the
    // test, as it would reach a proxy command through its stdin and stdout.
    let door = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let door_port = door.local_addr().unwrap().port();
    let ssh = openssh.cat(&dir.0, door_port, &dir.0.join("data"), &dir.0.join("back")).expect("ssh");
    let (app, _) = tokio::time::timeout(LIMIT, door.accept()).await.expect("ssh connected").unwrap();
    let first = dialer.link(&mut |_: &str| {}).await.expect("the first link");
    let client = client::start(first, Ask::New, Settings::default(), &mut OsEntropy).await.expect("the handshake");
    let outcome = tokio::time::timeout(LIMIT, carry(&dialer, client, app, |_| {})).await.expect("the session's end");
    let status = exit_of(ssh, LIMIT).await;
    let said = std::fs::read_to_string(dir.0.join("ssh.log")).unwrap_or_default();
    assert!(ended_well(&outcome), "the session did not live on its cuts: {outcome:?}; ssh said {said:?}");
    assert!(status.is_some_and(|s| s.success()), "ssh exited {status:?}: {said}");
    let back = std::fs::read(dir.0.join("back")).unwrap();
    assert_eq!(back.len(), SIZE, "each byte came back through sshd's cat");
    assert_eq!(Sha256::digest(&back).to_vec(), want, "the digests");
    assert!(cutter.cuts() >= CUTS, "{} cuts", cutter.cuts());
    assert!(role.said("layer resumed"), "the road resumed the session on a new link");
    until_forgotten(&role).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_role_offers_the_road_and_refuses_a_link_before_the_upgrade_as_connect_does() {
    let role = Role::start(|_| {}).await;
    let token = token();
    let mut tcp = TcpStream::connect(("127.0.0.1", role.port)).await.unwrap();
    let offered = offer::over(&mut tcp, AGENT, &format!("127.0.0.1:{}", role.port), &relay(&role)).await;
    let offered = offered.expect("/relays.json");
    assert!(offered.layer, "/relays.json offers the road");
    assert_eq!(offered.at, None, "a road with no name of its own names none: {offered:?}");
    let (status, body) = refusal(role.socket("/v1/layer/127.0.0.1/22", "wrong").await);
    assert_eq!((status, body.contains("missing or wrong token")), (403, true), "{body}");
    // The default policy dials public targets alone, as on `/connect/`.
    let (status, body) = refusal(role.socket("/v1/layer/127.0.0.1/22", &token).await);
    assert_eq!((status, body.contains("ALLOW list")), (403, true), "{body}");
    let (status, body) = refusal(role.socket("/v1/layer/target/25", &token).await);
    assert_eq!(status, 400);
    assert!(body.contains("layer: port 25 is blocked"));
    let (status, body) = refusal(role.socket("/v1/layer/127.0.0.1", &token).await);
    assert_eq!((status, body.contains("/v1/layer/HOST/PORT")), (400, true), "{body}");
    assert_eq!(role.http("GET", "/v1/layer/127.0.0.1/22", Some(&token)).await.0, 426, "no upgrade");
    assert!(!role.said("upgrade layer"), "no link was taken");
}

/// Two processes of the road behind one name, each with a name of its own
/// in its offer: the client reads the offer through the shared name, and
/// sends each link of the session to the process that answered, by its own
/// name, where each cut and resume then goes; the other process never sees
/// a link. Through the shared name, a resume would reach the other process
/// half the time, which does not know the session.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn behind_one_name_each_link_goes_to_the_process_that_named_itself() {
    let (door_a, door_b) = (bind().await, bind().await);
    let own = |door: &TcpListener| Relay { host: "127.0.0.1".into(), port: door.local_addr().unwrap().port() };
    let a = role_with(Resumes::default().named(own(&door_a))).await;
    let b = role_with(Resumes::default().named(own(&door_b))).await;
    // The harness's roads share the secret of their tokens, as the
    // processes behind one name must for a client's token to hold at each.
    let token = token();
    let (target, dials) = echo_target(NAMED_SIZE).await;
    let seed = 0x0173_0003;
    let to_a = Cutter::among(door_a, vec![a.port], NAMED_CUTS, CUT_AT, seed);
    let to_b = Cutter::among(door_b, vec![b.port], NAMED_CUTS, CUT_AT, seed ^ 0x55);
    let shared = Cutter::among(bind().await, vec![a.port, b.port], NAMED_CUTS, CUT_AT, seed ^ 0xaa);
    // The client reads the offer through the shared name, as a balancer
    // gives it one of the processes.
    let mut tcp = TcpStream::connect(("127.0.0.1", shared.port)).await.unwrap();
    let offered = offer::over(&mut tcp, AGENT, &format!("127.0.0.1:{}", shared.port), &shared.relay()).await;
    drop(tcp);
    let offered = offered.expect("the offer, through the shared name");
    assert!(offered.layer && offered.refused.is_none(), "{offered:?}");
    let dialer = Dialer::on_loopback_for(&shared.relay(), &offered, "127.0.0.1", target, &token).unwrap();
    let (held, other, door) = if dialer.relay().port == to_a.port { (&a, &b, &to_a) } else { (&b, &a, &to_b) };

    let first = dialer.link(&mut |_: &str| {}).await.expect("the first link");
    let client = client::start(first, Ask::New, Settings::default(), &mut OsEntropy).await.expect("the handshake");
    let (app, ours) = tokio::io::duplex(256 * 1024);
    let (mut from_app, mut to_app) = tokio::io::split(ours);
    let sent = tokio::spawn(async move { send_data(&mut to_app, NAMED_SIZE).await });
    let back = tokio::spawn(async move { received(&mut from_app).await });
    let mut notes = Vec::new();
    let session = carry(&dialer, client, app, |note| notes.push(note));
    let outcome = tokio::time::timeout(LIMIT, session).await.expect("the session ended within the limit");
    assert!(
        ended_well(&outcome),
        "the session did not live on its cuts: {outcome:?}, after {} cuts at the door of {} and {} at the shared \
         name; {notes:?}",
        door.cuts(),
        dialer.relay().port,
        shared.cuts()
    );
    let (count, digest) = tokio::time::timeout(LIMIT, back).await.expect("the bytes back").unwrap();
    assert_eq!((count, digest), (NAMED_SIZE, sent.await.unwrap()), "each byte came back, in order");
    assert!(door.cuts() >= NAMED_CUTS, "{} cuts at the process's own name", door.cuts());
    assert_eq!(dials.load(Ordering::SeqCst), 1, "one connection to the target for the whole session");
    assert!(held.said("layer resumed"), "the process that named itself resumed the session");
    assert!(!other.said("upgrade layer"), "no link of the session went to the other process");
    until_forgotten(held).await;
}

/// A road whose budget holds one session: a second new session is refused
/// in its handshake with the layer's `REFUSE` (busy) and the road's words,
/// before its client sent a byte of it, and its target is never dialed; the
/// session that holds the budget resumes on a new link meanwhile, as a
/// resume needs no more room.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_new_session_past_the_budget_is_refused_in_its_handshake_and_dials_nothing() {
    let role = role_with(Resumes::new(Settings::default(), 4 * MIB)).await;
    let token = token();
    // It sends back each byte, and ends the connection after 2 MiB.
    let (target, dials) = echo_target(2 * MIB).await;
    // One cut of the first link of the session that holds the budget.
    let cutter = Cutter::start(role.port, 1, (64 * 1024, 64 * 1024), 0x0173_0005).await;
    let dialer = Dialer::on_loopback(cutter.relay(), "127.0.0.1", target, &token).unwrap();
    let first = dialer.link(&mut |_: &str| {}).await.expect("the first link");
    let client = client::start(first, Ask::New, Settings::default(), &mut OsEntropy).await.expect("the first session");
    let (app, ours) = tokio::io::duplex(256 * 1024);
    let (mut from_app, mut to_app) = tokio::io::split(ours);
    let want: Vec<u8> = (0..(2 * MIB) as u64).map(byte_at).collect();
    let probe = async {
        let mut back = vec![0u8; MIB];
        // Each MiB up while it comes back, as the pipes hold less.
        let up = to_app.write_all(&want[..MIB]);
        let (wrote, read) = tokio::join!(up, tokio::time::timeout(LIMIT, from_app.read_exact(&mut back)));
        wrote.unwrap();
        read.expect("the first MiB back").unwrap();
        assert!(back[..] == want[..MIB], "the first MiB came back whole across its cut");
        // The budget is full: a second new session, on a link of its own.
        let second = Dialer::on_loopback(relay(&role), "127.0.0.1", target, &token).unwrap();
        let link = second.link(&mut |_: &str| {}).await.expect("a link of the second session");
        let refused = client::start(link, Ask::New, Settings::default(), &mut OsEntropy).await;
        let up = to_app.write_all(&want[MIB..]);
        let (wrote, read) = tokio::join!(up, tokio::time::timeout(LIMIT, from_app.read_exact(&mut back)));
        wrote.unwrap();
        read.expect("the second MiB back").unwrap();
        assert!(back[..] == want[MIB..], "the second MiB came back whole");
        refused
    };
    // The second MiB comes back through the session after the refusal, so
    // the session held the budget then; it ends in the poll that hands the
    // probe its last bytes, so the two run side by side.
    let session = carry(&dialer, client, app, |_| {});
    let (refused, outcome) = tokio::join!(probe, tokio::time::timeout(LIMIT, session));
    let outcome = outcome.expect("the session's end");
    assert!(ended_well(&outcome), "{outcome:?}");
    let e = match refused {
        Ok(_) => panic!("a second session was let in past the budget of one"),
        Err(e) => e,
    };
    let words = no_room(&e).unwrap_or_else(|| panic!("not the refusal of the budget: {e}"));
    let head = "this relay keeps 1 resumable session (4 MiB of replay buffers): 1 with a link";
    assert!(words.starts_with(head), "{words}");
    assert_eq!(dials.load(Ordering::SeqCst), 1, "the refused session dialed nothing");
    assert!(cutter.cuts() >= 1 && role.said("layer resumed"), "the session resumed on a full budget");
    assert!(role.said(&format!("layer: {head}")), "the owner heard the refusal");
    until_forgotten(&role).await;
}

/// A target that reads each connection to the end of its input, then
/// answers with the count of its bytes and their digest, and closes it, as an
/// HTTP/1.0 server or `wc` does; with the count of its connections.
async fn answers_at_its_end() -> (u16, Arc<AtomicUsize>) {
    let listener = bind().await;
    let port = listener.local_addr().unwrap().port();
    let dials = Arc::new(AtomicUsize::new(0));
    let counted = dials.clone();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            counted.fetch_add(1, Ordering::SeqCst);
            tokio::spawn(async move {
                let mut got = Vec::new();
                if stream.read_to_end(&mut got).await.is_ok() {
                    let answer = format!("{} bytes, sha256 {}\n", got.len(), hex(&Sha256::digest(&got)));
                    let _ = stream.write_all(answer.as_bytes()).await;
                    let _ = stream.shutdown().await;
                }
            });
        }
    });
    (port, dials)
}

/// Through the road's layer, a request, its end and the answer after it:
/// the client asks for the end of one direction, the road half-closes its
/// connection to the target, which reads to that end and only then
/// answers, and the answer comes back; the session then ends, and the road
/// forgets it. A client that does not ask gets the old end: the end of its
/// bytes ends the session, and the answer that follows is lost.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn through_the_role_the_answer_after_the_end_of_a_request_comes_back() {
    let (role, token) = (private_role().await, token());
    let (target, dials) = answers_at_its_end().await;
    let dialer = Dialer::on_loopback(relay(&role), "127.0.0.1", target, &token).unwrap();
    let request: Vec<u8> = (0..(3 * MIB) as u64).map(byte_at).collect();
    let want = format!("{} bytes, sha256 {}\n", request.len(), hex(&Sha256::digest(&request)));
    let asking = Settings { half_close: true, ..Settings::default() };
    let first = dialer.link(&mut |_: &str| {}).await.expect("the first link");
    let client = client::start(first, Ask::New, asking, &mut OsEntropy).await.expect("the handshake");
    let agreed = matches!(client.found(), Found::Layer { features, .. } if half_close::agreed(features));
    assert!(agreed, "the road named end.v1: {}", client.found());
    let (app, ours) = tokio::io::duplex(256 * 1024);
    let (mut from_app, mut to_app) = tokio::io::split(ours);
    let exchange = async {
        to_app.write_all(&request).await.unwrap();
        to_app.shutdown().await.unwrap();
        let mut back = Vec::new();
        tokio::time::timeout(LIMIT, from_app.read_to_end(&mut back)).await.expect("the answer").unwrap();
        back
    };
    let session = carry(&dialer, client, app, |_| {});
    let (back, outcome) = tokio::join!(exchange, tokio::time::timeout(LIMIT, session));
    let outcome = outcome.expect("the session's end");
    assert_eq!(String::from_utf8_lossy(&back), want, "the answer after the end of the request");
    assert!(ended_well(&outcome), "{outcome:?}");
    assert_eq!(dials.load(Ordering::SeqCst), 1);
    until_forgotten(&role).await;

    let first = dialer.link(&mut |_: &str| {}).await.expect("a link of the second session");
    let client = client::start(first, Ask::New, Settings::default(), &mut OsEntropy).await.expect("the handshake");
    let agreed = matches!(client.found(), Found::Layer { features, .. } if half_close::agreed(features));
    assert!(!agreed, "the client did not ask: {}", client.found());
    let (app, ours) = tokio::io::duplex(256 * 1024);
    let (mut from_app, mut to_app) = tokio::io::split(ours);
    to_app.write_all(b"query").await.unwrap();
    to_app.shutdown().await.unwrap();
    let outcome = tokio::time::timeout(LIMIT, carry(&dialer, client, app, |_| {})).await.expect("the old end");
    assert!(ended_well(&outcome), "{outcome:?}");
    let mut back = Vec::new();
    tokio::time::timeout(LIMIT, from_app.read_to_end(&mut back)).await.expect("the end of the bytes").unwrap();
    assert!(back.is_empty(), "the old end loses the answer: {:?}", String::from_utf8_lossy(&back));
    until_forgotten(&role).await;
}

/// The bytes of each way of a session that is longer than 64 MiB.
const LONG: usize = 40 * MIB;

/// One session of the layer, [`LONG`] each way, at a road whose cap of a
/// session is `cap`, with the settings that the offer gives to a client that
/// trusts the relay. Each byte comes back, and the target is dialed once. The
/// links that the session took.
async fn links_of_a_long_session(cap: u64) -> usize {
    let role = Role::start(|ssh| {
        ssh.policy.private = true;
        ssh.limits.bytes = cap;
    })
    .await;
    let token = token();
    let (target, dials) = echo_target(LONG).await;
    let mut tcp = TcpStream::connect(("127.0.0.1", role.port)).await.unwrap();
    let offered = offer::over(&mut tcp, AGENT, &format!("127.0.0.1:{}", role.port), &relay(&role)).await;
    let settings = offered.expect("/relays.json").fit_at(Settings::default(), true);
    let dialer = Dialer::on_loopback(relay(&role), "127.0.0.1", target, &token).unwrap();
    let first = dialer.link(&mut |_: &str| {}).await.expect("the first link");
    let client = client::start(first, Ask::New, settings, &mut OsEntropy).await.expect("the handshake");
    let (app, ours) = tokio::io::duplex(256 * 1024);
    let (mut from_app, mut to_app) = tokio::io::split(ours);
    let sent = tokio::spawn(async move { send_data(&mut to_app, LONG).await });
    let back = tokio::spawn(async move { received(&mut from_app).await });
    let mut notes = Vec::new();
    let session = carry(&dialer, client, app, |note| notes.push(note));
    let outcome = tokio::time::timeout(LIMIT, session).await.expect("the session ended within the limit");
    assert!(ended_well(&outcome), "{outcome:?}; {notes:?}");
    let (count, digest) = tokio::time::timeout(LIMIT, back).await.expect("the bytes back").unwrap();
    assert_eq!((count, digest), (LONG, sent.await.unwrap()), "each byte came back, in order");
    assert_eq!(dials.load(Ordering::SeqCst), 1, "one connection to the target for the whole session");
    role.events.lock().unwrap().iter().filter(|line| line.starts_with("upgrade layer")).count()
}

/// The move of a session goes by the cap that the road publishes: none at a
/// road with no cap, and one before each cap of 64 MiB.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_long_session_moves_at_a_road_with_a_cap_alone() {
    let no_cap = pod_relay_core::contract::ssh::NO_BYTE_CAP;
    assert_eq!(links_of_a_long_session(no_cap).await, 1, "no move at a road with no cap");
    assert!(links_of_a_long_session(64 << 20).await >= 2, "a move before the cap of 64 MiB");
}

async fn bind() -> TcpListener {
    TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback")
}

/// The digest in lowercase hex: sha2's array has no `LowerHex` of its own.
fn hex(digest: &[u8]) -> String {
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
