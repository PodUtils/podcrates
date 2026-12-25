//! What a far end's budget has left is lent to the sessions whose window is
//! larger than their replay buffer: the count of the sessions that the budget
//! takes stays, a loan goes back when a new session needs its bytes, and the
//! session that held it loses no byte.

use std::sync::Arc;
use std::time::Duration;

use pod_session::client::{self, Outcome};
use pod_session::keep::Keeper;
use pod_session::record::Role;
use pod_session::replay::{DEFAULT_CAPACITY, PAIR_WINDOW_MAX};
use pod_session::{Ask, End, OsEntropy, Settings, far};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

const MIB: usize = 1 << 20;
const PIPE: usize = 256 * 1024;
const LIMIT: Duration = Duration::from_secs(60);
const LOAN: usize = PAIR_WINDOW_MAX - DEFAULT_CAPACITY;

/// The settings of a far end at a relay that holds 8 MiB for a slow receiver,
/// with the whole window in flight, so that a buffer fills.
fn wide() -> Settings {
    Settings { pair_window: PAIR_WINDOW_MAX, paced: false, ..Settings::default() }.on_the_pair()
}

/// `len` bytes that repeat after 251 of them.
fn pattern(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i * 31 % 251) as u8).collect()
}

/// A link to the far end of `keeper`, whose target writes `sends` and then
/// echoes.
fn link(keeper: &Arc<Keeper<DuplexStream>>, budget: usize, sends: Vec<u8>) -> DuplexStream {
    let (ours, theirs) = tokio::io::duplex(PIPE);
    let keeper = keeper.clone();
    tokio::spawn(async move {
        let open = || async move {
            let (target, mut end) = tokio::io::duplex(PIPE);
            tokio::spawn(async move {
                if end.write_all(&sends).await.is_ok() {
                    let (mut r, mut w) = tokio::io::split(end);
                    let _ = tokio::io::copy(&mut r, &mut w).await;
                }
            });
            Ok(target)
        };
        far::serve(theirs, Role::NODE, wide(), &keeper, budget, open).await;
    });
    ours
}

/// A session over [`link`]: its application, and the task that carries it.
async fn session(
    keeper: &Arc<Keeper<DuplexStream>>,
    budget: usize,
    sends: Vec<u8>,
) -> (DuplexStream, tokio::task::JoinHandle<Outcome>) {
    let link = link(keeper, budget, sends);
    let client = client::start(link, Ask::New, Settings::default(), &mut OsEntropy).await.expect("a session");
    let (app, app_end) = tokio::io::duplex(PIPE);
    (app, tokio::spawn(client.run(app_end)))
}

async fn until(what: &str, done: impl Fn() -> bool) {
    let looked = async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(LIMIT, looked).await.unwrap_or_else(|_| panic!("not within {LIMIT:?}: {what}"));
}

/// With a budget of 64 MiB, one session has a buffer of 6 MiB, sixteen have
/// 4 MiB each, and the capacities of all never pass the budget. The
/// seventeenth is refused, as with no loan.
#[tokio::test]
async fn a_loan_never_costs_a_session_its_place() {
    let budget = 16 * DEFAULT_CAPACITY;
    let keeper = Arc::new(Keeper::new(LIMIT));
    let mut held = Vec::new();
    for n in 1..=16 {
        held.push(session(&keeper, budget, Vec::new()).await);
        until("the session has its target", || keeper.kept() == n).await;
        let charged = n * DEFAULT_CAPACITY;
        let loans = ((budget - charged) / LOAN).min(n);
        assert_eq!(keeper.lent(), loans * LOAN, "{n} sessions");
        assert!(charged + keeper.lent() <= budget, "{n} sessions pass the budget");
    }
    assert_eq!(keeper.lent(), 0, "each byte of the budget is a session's own");
    let (_app, refused) = session(&keeper, budget, Vec::new()).await;
    let outcome = tokio::time::timeout(LIMIT, refused).await.expect("an end in time").expect("the session");
    let Outcome::Layer(ended) = outcome else { panic!("{outcome:?}") };
    assert!(matches!(&ended.end, End::Closed(why) if why.contains("keeps 16 resumable sessions")), "{ended:?}");
}

/// A session fills the window of 6 MiB that its loan allows; then a second
/// session needs the bytes. The first one keeps what it has, and its client
/// gets each byte once.
#[tokio::test]
async fn a_loan_goes_back_for_a_new_session_and_no_byte_is_lost() {
    let budget = 2 * DEFAULT_CAPACITY;
    let keeper = Arc::new(Keeper::new(LIMIT));
    let sent = pattern(16 * MIB);
    let (mut first, _carried) = session(&keeper, budget, sent.clone()).await;
    // Its application reads nothing, so nothing is acknowledged past the pipes.
    until("the window fills", || keeper.replay_bytes() > PAIR_WINDOW_MAX - MIB).await;
    assert_eq!(keeper.lent(), LOAN);

    let (mut second, _carried) = session(&keeper, budget, Vec::new()).await;
    until("the second session has its target", || keeper.kept() == 2).await;
    assert_eq!(keeper.lent(), 0, "the budget is of the two buffers now");
    second.write_all(b"ping").await.unwrap();
    let mut got = [0u8; 4];
    tokio::time::timeout(LIMIT, second.read_exact(&mut got)).await.expect("in time").unwrap();
    assert_eq!(&got, b"ping");

    let mut got = vec![0u8; sent.len()];
    tokio::time::timeout(LIMIT, first.read_exact(&mut got)).await.expect("in time").unwrap();
    assert_eq!(Sha256::digest(&got), Sha256::digest(&sent), "each byte of the first session");
}
