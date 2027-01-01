//! A command that runs over a session while the line stands still or is cut: both
//! ends write 20 MB each second into the silence, wait, and lose nothing.

use std::sync::atomic::AtomicUsize;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;

use super::tests::{byte, keeping};
use super::*;
use crate::testing::{soon, until};

/// What happens to the line.
#[derive(Clone, Copy, Debug)]
enum Line {
    /// It stands still, and then the same connections go on.
    Still,
    /// It stands still, and its connections are lost.
    StillThenCut,
    /// Each connection ends, and no other one comes.
    Cut,
}

/// The bytes of one write, and the pause after it: 20 MB each second.
const PART: usize = 100_000;
const PAUSE: Duration = Duration::from_millis(5);

/// The most bytes that one end holds for the other: the replay buffer of the
/// layer, and the pipes and parts on the way to it.
const HELD: usize = pod_session::replay::DEFAULT_CAPACITY + (2 << 20);

/// The bytes of one direction: taken from the writer, and given to the reader.
#[derive(Clone, Default)]
struct Way {
    taken: Arc<AtomicUsize>,
    given: Arc<AtomicUsize>,
}

fn now(count: &AtomicUsize) -> usize {
    count.load(Ordering::SeqCst)
}

/// A program that writes until `enough`, whose write waits and never fails.
async fn writes(mut to: impl AsyncWrite + Unpin, way: Way, enough: Arc<AtomicBool>) {
    while !enough.load(Ordering::SeqCst) {
        let at = now(&way.taken);
        let part: Vec<u8> = (at..at + PART).map(byte).collect();
        let mut rest = &part[..];
        while !rest.is_empty() {
            let n = to.write(rest).await.expect("a write waits, and does not fail");
            way.taken.fetch_add(n, Ordering::SeqCst);
            rest = &rest[n..];
        }
        tokio::time::sleep(PAUSE).await;
    }
    to.shutdown().await.unwrap();
}

/// Each byte one time and in its order, to the end.
async fn reads(mut from: impl AsyncRead + Unpin, way: Way) {
    let mut part = vec![0; 1 << 16];
    loop {
        let n = from.read(&mut part).await.expect("no error comes through");
        let at = now(&way.given);
        let good = part[..n].iter().enumerate().all(|(i, got)| *got == byte(at + i));
        assert!(good, "a byte lost or doubled after {at}");
        way.given.fetch_add(n, Ordering::SeqCst);
        if n == 0 {
            return;
        }
    }
}

async fn outlives(line: Line, silence: Duration) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let vm = listener.local_addr().unwrap();
    let name = format!("silence-{line:?}-{}", silence.as_secs());
    let (_dir, served, road, target, told) = keeping(&name, vm, silence + Duration::from_secs(300)).await;
    let stream = target.open().await.unwrap();
    let end = stream.end();
    let (command, _) = soon("the target", listener.accept()).await.unwrap();
    let (near_read, near_write) = tokio::io::split(stream);
    let (far_read, far_write) = command.into_split();
    let (up, down, enough) = (Way::default(), Way::default(), Arc::new(AtomicBool::new(false)));
    let tasks = [
        tokio::spawn(writes(near_write, up.clone(), enough.clone())),
        tokio::spawn(reads(far_read, up.clone())),
        tokio::spawn(writes(far_write, down.clone(), enough.clone())),
        tokio::spawn(reads(near_read, down.clone())),
    ];
    until("the command runs", || now(&up.given) > 10 * PART && now(&down.given) > 10 * PART).await;

    let start = Instant::now();
    match line {
        Line::Still | Line::StillThenCut => road.stop(),
        Line::Cut => road.block(),
    }
    // Both writers stand, long before the silence is over.
    let steady = async {
        loop {
            let before = (now(&up.taken), now(&down.taken));
            sleep(Duration::from_secs(1)).await;
            if before == (now(&up.taken), now(&down.taken)) {
                return before;
            }
        }
    };
    let stood = soon("both writers wait", steady).await;
    sleep((start + silence).saturating_duration_since(Instant::now())).await;
    assert_eq!((now(&up.taken), now(&down.taken)), stood, "a writer went on into the silence");
    // What the library took and the server did not give, and the other way. The
    // buffers of the kernel are outside of this.
    let status = served.portal.status();
    let connection = &status.connections[0];
    let held = [stood.0 - connection.bytes_in as usize, connection.bytes_out as usize - now(&down.given)];
    assert!(held.iter().all(|held| *held <= HELD), "{held:?} bytes are held, {HELD} at most");
    assert_eq!((status.open, end.get()), (1, None), "{}", told.text());

    if matches!(line, Line::StillThenCut) {
        road.cut();
    }
    road.open();
    let (up_to, down_to) = (stood.0 + 50 * PART, stood.1 + 50 * PART);
    let goes_on = async {
        while now(&up.given) < up_to || now(&down.given) < down_to {
            sleep(Duration::from_millis(20)).await;
        }
    };
    let limit = pod_testkit::host::scaled(Duration::from_secs(90));
    timeout(limit, goes_on).await.unwrap_or_else(|_| panic!("the command stands still: {}", told.text()));
    enough.store(true, Ordering::SeqCst);
    for task in tasks {
        soon("the end of the command", task).await.unwrap();
    }
    assert_eq!((now(&up.given), now(&down.given)), (now(&up.taken), now(&down.taken)));
    until("a free slot", || served.portal.status().open == 0).await;
}

/// Short, for each run: the writers wait, and the bound holds.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_command_writes_into_a_cut_and_goes_on() {
    pod_testkit::need_loopback!();
    outlives(Line::Cut, Duration::from_secs(5)).await;
}

/// A target that reads nothing, over a good line: the server takes the bytes and
/// acknowledges none, so the writer fills the replay buffer, and waits at its bound.
/// Over a dead line it waits sooner, as the link itself takes no more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_target_that_reads_nothing_stops_the_writer_at_the_bound() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let vm = listener.local_addr().unwrap();
    let (_dir, served, _road, target, _) = keeping("silence-target", vm, Duration::from_secs(300)).await;
    let stream = target.open().await.unwrap();
    let (_mute, _) = soon("the target", listener.accept()).await.unwrap();
    let way = Way::default();
    let writer = tokio::spawn(writes(stream, way.clone(), Arc::default()));
    let steady = async {
        loop {
            let before = now(&way.taken);
            sleep(Duration::from_secs(1)).await;
            if before > HELD / 2 && before == now(&way.taken) {
                return before;
            }
        }
    };
    let stood = soon("the writer waits", steady).await;
    let held = stood - served.portal.status().connections[0].bytes_in as usize;
    assert!((HELD / 2..=HELD).contains(&held), "{held} bytes are held, {HELD} at most");
    assert!(!writer.is_finished());
    writer.abort();
}

/// The mark: a running command outlives a line that stands still or is cut for ten
/// minutes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "takes eleven minutes"]
async fn a_command_outlives_ten_minutes_of_silence() {
    pod_testkit::need_loopback!();
    let ten = Duration::from_secs(600);
    tokio::join!(outlives(Line::Still, ten), outlives(Line::StillThenCut, ten), outlives(Line::Cut, ten));
}

/// The times that ended commands for a consumer.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "takes 26 minutes"]
async fn a_command_outlives_each_silence_of_a_bad_night() {
    pod_testkit::need_loopback!();
    let each = [60, 300, 900, 1500].map(Duration::from_secs);
    tokio::join!(
        outlives(Line::Still, each[0]),
        outlives(Line::Still, each[1]),
        outlives(Line::Still, each[2]),
        outlives(Line::Still, each[3]),
    );
}
