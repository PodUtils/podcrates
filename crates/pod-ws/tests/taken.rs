//! The window of an upload (`?taken=frame`) against a stand-in of a relay
//! that cannot make its client wait: it reads each frame at once, holds what
//! the target did not take in a queue of 4 MiB, and past it closes `1013
//! target write backlog`, as the Worker of the default relay does. The clock
//! is paused, so a slow target costs no time of the test.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_ws::frame::{OPCODE_BINARY, OPCODE_CLOSE, OPCODE_TEXT};
use pod_ws::session::{RelaySession, close_code_and_reason};
use pod_ws::taken::{self, READ_AHEAD};
use pod_ws::{SessionError, server};
use tokio::io::DuplexStream;
use tokio::sync::{Notify, mpsc};
use tokio::time::Instant;

const MIB: usize = 1 << 20;
/// The queue of the stand-in, and the window that it says.
const BOUND: usize = 4 * MIB;
const WINDOW: u64 = 3 << 20;
/// The target of the measurement takes 2 MB in a second.
const RATE: usize = 2_000_000;
const FAST: usize = usize::MAX;
/// An upload of the tests: five times the queue.
const UPLOAD: usize = 20 * MIB;
/// The payload of one message, as podssh and podnet send it.
const CHUNK: usize = 32 * 1024;
/// On the paused clock: a test that stands still ends at once.
const LIMIT: Duration = Duration::from_secs(3600);

/// What the stand-in does.
#[derive(Clone, Copy)]
struct How {
    /// It says its window in the head of the `101`.
    header: bool,
    /// It says the hello once it read this many bytes; `None`: never, as a
    /// relay that does not know the option.
    hello: Option<usize>,
    /// The bytes that the target takes in a second; [`FAST`]: at once.
    rate: usize,
    /// The target takes nothing for a minute after its first 5 MiB.
    stalls: bool,
    /// The target sends back what it takes.
    echoes: bool,
    /// It takes the end frame of `?end=frame`; the Worker does not.
    ends: bool,
}

/// A relay that knows the option, and the slow target.
const KNOWS: How = How { header: true, hello: Some(0), rate: RATE, stalls: false, echoes: false, ends: true };
/// A relay of today, and the slow target.
const TODAY: How = How { header: false, hello: None, ..KNOWS };

/// What the stand-in saw.
#[derive(Default)]
struct Seen {
    /// The bytes that the target took.
    target: Vec<u8>,
    /// The most bytes that the target had not taken.
    peak: usize,
    queued: usize,
    queue: VecDeque<Vec<u8>>,
    /// The client's Close came.
    ended: bool,
}

/// A text or the bytes that go down.
enum Down {
    Text(String),
    Bytes(Vec<u8>),
    Close(u16, &'static str),
}

/// The stand-in `how`, and the client's session with it, whose path had
/// `query`.
fn relay(how: How, query: &str) -> (RelaySession<DuplexStream>, Arc<Mutex<Seen>>) {
    let (near, far) = tokio::io::duplex(64 * 1024);
    let seen = Arc::new(Mutex::new(Seen::default()));
    // The client's Close is its half-close: the counts still go after it.
    let session = Arc::new(server::session(far, Vec::new(), None).holding_close_answer());
    let more = Arc::new(Notify::new());
    let (down, mut downs) = mpsc::unbounded_channel();
    // One writer, so that a count comes behind the bytes before it.
    let writer = session.clone();
    tokio::spawn(async move {
        while let Some(next) = downs.recv().await {
            let sent = match next {
                Down::Text(text) => writer.send_text(&text).await,
                Down::Bytes(bytes) => writer.send_binary(&bytes).await,
                Down::Close(code, reason) => writer.send_close(code, reason).await,
            };
            if sent.is_err() {
                return;
            }
        }
    });
    tokio::spawn(target(how, seen.clone(), more.clone(), down.clone()));
    let kept = seen.clone();
    let both = how.ends && query.contains("end=frame");
    tokio::spawn(async move {
        let (mut read, mut hello) = (0, how.hello);
        loop {
            if hello.is_some_and(|at| read >= at) {
                hello = None;
                let end = if both { r#""end":"frame","# } else { "" };
                let text = format!(r#"{{"type":"hello",{end}"taken":"frame","window":{WINDOW}}}"#);
                let _ = down.send(Down::Text(text));
            }
            let Ok(f) = session.read_frame().await else { return };
            let mut seen = kept.lock().unwrap();
            if f.opcode == OPCODE_BINARY {
                read += f.payload.len();
                seen.queued += f.payload.len();
                seen.peak = seen.peak.max(seen.queued);
                if seen.queued > BOUND {
                    let _ = down.send(Down::Close(1013, "target write backlog"));
                    return;
                }
                seen.queue.push_back(f.payload);
            } else {
                seen.ended = true;
            }
            more.notify_one();
        }
    });
    let (_, offer) = taken::ask(&format!("/connect/target.test/22{query}"), "made-up-token");
    let header = WINDOW.to_string();
    let offer = offer.answered(how.header.then_some(header.as_str()));
    (RelaySession::new(near, Vec::new(), None, Duration::from_secs(60)).with_taken(offer), seen)
}

/// The target: it takes the queue at its rate, and the relay counts each
/// message once it is taken.
async fn target(how: How, seen: Arc<Mutex<Seen>>, more: Arc<Notify>, down: mpsc::UnboundedSender<Down>) {
    let (mut taken, mut said, mut stalls) = (0, 0, how.stalls);
    loop {
        let next = {
            let mut seen = seen.lock().unwrap();
            match seen.queue.pop_front() {
                None if seen.ended => {
                    let _ = down.send(Down::Close(1000, "target closed"));
                    return;
                }
                next => next,
            }
        };
        let Some(bytes) = next else {
            more.notified().await;
            continue;
        };
        if stalls && taken >= 5 * MIB {
            stalls = false;
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
        if how.rate != FAST {
            tokio::time::sleep(Duration::from_secs_f64(bytes.len() as f64 / how.rate as f64)).await;
        }
        taken += bytes.len();
        let empty = {
            let mut seen = seen.lock().unwrap();
            seen.queued -= bytes.len();
            seen.target.extend_from_slice(&bytes);
            seen.queued == 0
        };
        if how.echoes {
            let _ = down.send(Down::Bytes(bytes));
        }
        let fresh = taken - said;
        if how.hello.is_some() && (fresh >= WINDOW as usize / 8 || (empty && fresh >= 64 * 1024)) {
            said = taken;
            let _ = down.send(Down::Text(format!(r#"{{"type":"taken","bytes":{taken}}}"#)));
        }
    }
}

/// Bytes whose order a test can see.
fn bytes(len: usize) -> Vec<u8> {
    (0..len.div_ceil(4) as u32).flat_map(|n| n.wrapping_mul(2_654_435_761).to_be_bytes()).take(len).collect()
}

/// `data` in messages, then the Close.
async fn upload(session: &RelaySession<DuplexStream>, data: &[u8]) -> Result<(), SessionError> {
    for chunk in data.chunks(CHUNK) {
        session.send_binary(chunk).await?;
    }
    session.send_close(1000, "").await
}

/// What comes until the relay's Close: the texts, the bytes, the Close.
async fn download(session: &RelaySession<DuplexStream>) -> (Vec<String>, Vec<u8>, (Option<u16>, String)) {
    let (mut texts, mut got) = (Vec::new(), Vec::new());
    loop {
        let f = session.read_frame().await.expect("a frame or the Close");
        match f.opcode {
            OPCODE_TEXT => texts.push(String::from_utf8(f.payload).unwrap()),
            OPCODE_CLOSE => return (texts, got, close_code_and_reason(&f.payload)),
            _ => got.extend_from_slice(&f.payload),
        }
    }
}

/// An upload with a reader beside it, as each bridge has one.
async fn both_ways(how: How, query: &str) -> (Arc<Mutex<Seen>>, Vec<String>, (Option<u16>, String), Option<u64>) {
    let (session, seen) = relay(how, query);
    let data = bytes(UPLOAD);
    let both = async { tokio::join!(upload(&session, &data), download(&session)) };
    let (_, (texts, _, close)) = tokio::time::timeout(LIMIT, both).await.expect("the upload stands still");
    (seen, texts, close, session.taken())
}

fn whole(seen: &Mutex<Seen>) {
    let seen = seen.lock().unwrap();
    assert!(seen.target == bytes(UPLOAD), "the target has {} bytes of {UPLOAD}", seen.target.len());
    assert!(seen.peak <= WINDOW as usize, "{} bytes that the target had not taken", seen.peak);
}

/// The fault that podnet measured, and its end: the same target and the same
/// upload, with a relay of today and with one that counts.
#[tokio::test(start_paused = true)]
async fn an_upload_to_a_slow_target_is_whole_with_the_count_and_ends_with_1013_without() {
    let (_, texts, close, counted) = both_ways(TODAY, "").await;
    assert_eq!(close, (Some(1013), "target write backlog".into()));
    assert_eq!((texts.len(), counted), (0, None), "a relay of today says nothing, and the client waits for nothing");
    let (seen, texts, close, counted) = both_ways(KNOWS, "").await;
    assert_eq!(close, (Some(1000), "target closed".into()));
    whole(&seen);
    assert!(texts.is_empty(), "the caller reads no text of the option: {texts:?}");
    let left = UPLOAD as u64 - counted.expect("a count");
    assert!(left < 64 * 1024, "{left} bytes that no count said");
}

#[tokio::test(start_paused = true)]
async fn a_target_that_stops_for_a_minute_gets_the_rest_after_it() {
    let start = Instant::now();
    let (seen, _, close, _) = both_ways(How { stalls: true, ..KNOWS }, "").await;
    assert_eq!(close.0, Some(1000));
    assert!(start.elapsed() >= Duration::from_secs(60), "{:?}", start.elapsed());
    whole(&seen);
}

/// `?end=frame` of the caller and the count together: the caller reads the
/// one hello, and none of the counts.
#[tokio::test(start_paused = true)]
async fn both_options_give_the_caller_the_hello_and_keep_the_window() {
    let (seen, texts, close, _) = both_ways(KNOWS, "?end=frame").await;
    assert_eq!(close.0, Some(1000));
    whole(&seen);
    assert_eq!(texts, [r#"{"type":"hello","end":"frame","taken":"frame","window":3145728}"#]);
}

/// The Worker of the default relay counts and takes no end frame. A caller
/// that asked for both reads no hello, as from a relay that does not know the
/// end frame, so it ends its side with its Close; the window holds.
#[tokio::test(start_paused = true)]
async fn a_relay_that_counts_and_takes_no_end_frame_says_no_hello_to_the_caller() {
    let (seen, texts, close, counted) = both_ways(How { ends: false, ..KNOWS }, "?end=frame").await;
    assert_eq!(close.0, Some(1000));
    whole(&seen);
    assert!(texts.is_empty(), "the caller would send an end frame: {texts:?}");
    assert!(counted.is_some());
}

/// A proxy that takes the header away: the client sends with no wait until
/// the hello, and what it sent before counts.
#[tokio::test(start_paused = true)]
async fn a_late_hello_with_no_header_holds_the_window_from_there() {
    let (seen, _, close, _) = both_ways(How { header: false, hello: Some(2 * MIB), ..KNOWS }, "").await;
    assert_eq!(close.0, Some(1000));
    whole(&seen);
}

/// The header alone holds the window from the first byte: the hello comes
/// late here, and the target takes nothing meanwhile.
#[tokio::test(start_paused = true)]
async fn the_header_holds_the_window_before_the_hello() {
    let (session, seen) = relay(How { hello: Some(usize::MAX), rate: 1, ..KNOWS }, "");
    let data = bytes(UPLOAD);
    let sent = tokio::time::timeout(Duration::from_secs(60), upload(&session, &data)).await;
    assert!(sent.is_err(), "the upload waits");
    let seen = seen.lock().unwrap();
    assert!(seen.peak <= WINDOW as usize && seen.peak > WINDOW as usize - 2 * CHUNK, "{} bytes went", seen.peak);
}

/// A hello that never comes costs a fast target no time.
#[tokio::test(start_paused = true)]
async fn a_hello_that_never_comes_holds_nothing_back() {
    let start = Instant::now();
    let (seen, _, close, counted) = both_ways(How { rate: FAST, ..TODAY }, "").await;
    assert_eq!((close.0, counted), (Some(1000), None));
    assert_eq!(seen.lock().unwrap().target.len(), UPLOAD);
    assert!(start.elapsed() < Duration::from_secs(5), "{:?}", start.elapsed());
}

/// A program that sends a large body and reads the answers only at its end,
/// with a target that writes while it reads: the counts come behind the
/// answers. The first body fits the bytes read ahead, the second does not.
#[tokio::test(start_paused = true)]
async fn a_program_that_reads_only_at_the_end_does_not_stand_still() {
    for len in [READ_AHEAD - MIB / 2, 3 * READ_AHEAD] {
        let (session, seen) = relay(How { rate: FAST, echoes: true, ..KNOWS }, "");
        let data = bytes(len);
        let sent = tokio::time::timeout(LIMIT, upload(&session, &data)).await;
        sent.expect("the upload stands still").expect("the upload");
        let (_, got, close) = tokio::time::timeout(LIMIT, download(&session)).await.expect("the answers stand still");
        assert_eq!(close.0, Some(1000), "{len}");
        assert!(got == data, "{} bytes of {len} came back", got.len());
        assert!(seen.lock().unwrap().target == data, "{len}");
    }
}

/// A layer above sends its acknowledgements from the task that reads: they
/// wait behind the upload, and the upload goes on without that task.
#[tokio::test(start_paused = true)]
async fn an_acknowledgement_of_the_reader_waits_for_the_window_and_blocks_nothing() {
    let (session, seen) = relay(How { echoes: true, ..KNOWS }, "");
    let data = bytes(UPLOAD);
    let up = async {
        for chunk in data.chunks(CHUNK) {
            session.send_binary(chunk).await.unwrap();
        }
    };
    let down = async {
        let (mut got, mut acks) = (0, 0);
        while got < UPLOAD + acks {
            got += session.read_frame().await.unwrap().payload.len();
            if got / MIB > acks && got < UPLOAD {
                session.send_binary(b"a").await.unwrap();
                acks += 1;
            }
        }
        acks
    };
    let ((), acks) = tokio::time::timeout(LIMIT, async { tokio::join!(up, down) }).await.expect("a deadlock");
    let seen = seen.lock().unwrap();
    assert!(acks > 0 && seen.target.len() == UPLOAD + acks && seen.peak <= WINDOW as usize, "{acks} acks");
}
