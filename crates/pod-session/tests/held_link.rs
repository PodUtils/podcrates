//! The held link over a WebSocket on the loopback (T-110, A-C-08). A
//! stand-in server takes each upgrade with two headers, one from a file and
//! one from a command that gives a new value for each dial, and drops the
//! socket with no Close (1006) at 3 % of the WebSocket frames, each way
//! (each message is one frame). The
//! frames of a local socket go both ways for a long run: none is lost or
//! repeated. A refused upgrade ends the link at once with exit 77, and a
//! header file that other users can read with exit 78.

#![cfg(unix)]

use std::os::unix::fs::PermissionsExt as _;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_session::held::frames::{self, Frames, HEAD, Left, MAX_FRAME, Unframer};
use pod_session::held::upgrade::Upgrade;
use pod_session::held::ws::WsDial;
use pod_session::held::{self, Held, HeldEnd};
use pod_session::resume::Note;
use pod_ws::url::WsUrl;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::sync::mpsc;

mod support;

use support::{PIPE, Seen, far_end, server};

const LIMIT: Duration = Duration::from_secs(240);
/// The frames of the long run, each way, and the bytes of each.
const COUNT: u64 = 60_000;
const PAYLOAD: usize = 600;
/// The chance in a million that one WebSocket frame drops the socket: 3 %.
const DROP_PER_MILLION: u64 = 30_000;
/// Each WebSocket frame has the chance once, whatever its size.
const ONE_CHANCE: usize = usize::MAX;

/// Frame `seq`: its number, then bytes that depend on it.
fn numbered(seq: u64) -> Vec<u8> {
    let mut payload = seq.to_be_bytes().to_vec();
    payload.extend((0..PAYLOAD).map(|i| (seq as usize).wrapping_mul(31).wrapping_add(i) as u8));
    frames::frame(&payload)
}

/// Write frames 0 to [`COUNT`], and read as many: each in order, with no
/// gap and no repeat, its bytes whole.
async fn exchange<S: AsyncRead + AsyncWrite + Unpin + Send + 'static>(stream: S) {
    let (mut r, mut w) = tokio::io::split(stream);
    let writer = tokio::spawn(async move {
        for seq in 0..COUNT {
            w.write_all(&numbered(seq)).await.unwrap();
        }
        w.flush().await.unwrap();
        w
    });
    let mut unframer = Unframer::new(MAX_FRAME);
    let mut buf = vec![0u8; 64 * 1024];
    let mut next = 0u64;
    while next < COUNT {
        let n = r.read(&mut buf).await.unwrap();
        assert!(n > 0, "the stream ended after {next} frames");
        unframer.push(&buf[..n]);
        while let Some(f) = unframer.next_frame().unwrap() {
            assert_eq!(f, numbered(next), "frame {next} came whole and in order");
            next += 1;
        }
    }
    let _keep_open = writer.await.unwrap();
}

/// A private file of `text` in a new directory.
fn private_file(text: &str, mode: u32) -> (tempdir::Dir, PathBuf) {
    let dir = tempdir::Dir::new();
    let path = dir.0.join("node-id");
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    (dir, path)
}

mod tempdir {
    /// A directory that is removed at its drop.
    pub struct Dir(pub std::path::PathBuf);

    impl Dir {
        pub fn new() -> Dir {
            Dir(pod_core::files::new_temp_dir(&std::env::temp_dir(), "held-link").unwrap())
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// The dial of the stand-in on `port`, with both headers.
fn dial(port: u16, id_file: &std::path::Path) -> WsDial {
    let url = WsUrl::parse(&format!("ws://127.0.0.1:{port}/agent")).unwrap();
    let upgrade = Upgrade::none().file("X-Node-Id", id_file).command(
        "/bin/sh",
        vec!["-c".into(), "echo X-Node-Signature: sig-$$".into()],
        &["X-Node-Signature"],
    );
    let mut dial = WsDial::new(url, support::way()).with_upgrade(upgrade);
    // The stand-in is on the loopback: the headers go on `ws://`.
    dial.cleartext = true;
    dial
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn frames_go_both_ways_whole_while_3_percent_of_frames_drop_the_socket() {
    let settings =
        pod_session::Settings { window: Some(16 << 10), resume_deadline: Duration::from_secs(120), ..Held::settings() };
    let seen = Arc::new(Seen::default());
    let (links_tx, links_rx) = mpsc::unbounded_channel();
    let (targets_tx, mut targets_rx) = mpsc::unbounded_channel();
    far_end(settings, links_rx, targets_tx);
    let port = server(seen.clone(), links_tx, DROP_PER_MILLION, ONE_CHANCE).await;
    let (_dir, id_file) = private_file("node-7\n", 0o600);
    let ws = dial(port, &id_file);

    let held_link = Held { settings, jitter: Duration::from_millis(20), first_wait: Duration::from_secs(20) };
    let notes: Arc<Mutex<Vec<Note>>> = Arc::default();
    let note = {
        let notes = notes.clone();
        move |n: Note| notes.lock().unwrap().push(n)
    };
    let (app, app_end) = tokio::io::duplex(PIPE);
    let run = tokio::spawn(async move { held::run(&held_link, || ws.link(), app_end, note).await });

    // The local socket: one client, through the frames of the link.
    let (local, socket) = UnixStream::pair().unwrap();
    let frames = tokio::spawn(async move {
        let mut frames = Frames::new(app, MAX_FRAME);
        frames.serve(socket).await
    });
    let target = tokio::time::timeout(LIMIT, targets_rx.recv()).await.unwrap().unwrap();
    let both = tokio::spawn(async { tokio::join!(exchange(local), exchange(target)) });
    // The local client leaves at its end, and the frames end with it: the
    // held link alone must not end first.
    let mut run = run;
    let both = tokio::time::timeout(LIMIT, both);
    tokio::pin!(both);
    tokio::select! {
        done = &mut both => done.expect("the frames came through within the limit").unwrap(),
        ended = &mut run => match ended.unwrap() {
            // The local client took all and left: the session ends with it.
            HeldEnd::Ended(_) => both.await.expect("the frames came through within the limit").unwrap(),
            failed => panic!("the held link failed: {failed:?}"),
        },
    };

    let drops = seen.drops.load(Ordering::SeqCst);
    let notes = notes.lock().unwrap().clone();
    let lost = notes.iter().filter(|n| matches!(n, Note::Lost { .. })).count();
    let resumed = notes.iter().filter(|n| matches!(n, Note::Resumed { .. })).count();
    assert!(drops >= 50, "the stand-in dropped {drops} sockets");
    assert!(lost >= 50 && resumed >= 50, "{lost} losses and {resumed} resumes");
    eprintln!("{drops} sockets dropped, {lost} losses, {resumed} resumes");
    // Each upgrade ran the command again.
    let signatures = seen.signatures.lock().unwrap().len();
    assert!(signatures > 50, "{signatures} signatures");
    run.abort();
    frames.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_upgrade_ends_the_link_at_once_with_77() {
    let seen = Arc::new(Seen::default());
    let (links_tx, _links_rx) = mpsc::unbounded_channel();
    let port = server(seen, links_tx, 0, ONE_CHANCE).await;
    let (_dir, id_file) = private_file("node-8\n", 0o600);
    let ws = dial(port, &id_file);
    let (_app, app_end) = tokio::io::duplex(PIPE);
    let ended = tokio::time::timeout(LIMIT, held::run(&Held::default(), || ws.link(), app_end, |_| {})).await.unwrap();
    assert!(matches!(&ended, HeldEnd::Failed(f) if f.to_string().contains("403")), "{ended:?}");
    assert_eq!(ended.exit_code(), 77);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_header_file_open_to_others_ends_the_link_with_78_and_shows_no_value() {
    let (_dir, id_file) = private_file("node-secret-value\n", 0o644);
    // No server: the file is read before the dial.
    let ws = dial(1, &id_file);
    let (_app, app_end) = tokio::io::duplex(PIPE);
    let ended = tokio::time::timeout(LIMIT, held::run(&Held::default(), || ws.link(), app_end, |_| {})).await.unwrap();
    let HeldEnd::Failed(failure) = &ended else { panic!("{ended:?}") };
    assert!(failure.to_string().contains("X-Node-Id"), "{failure}");
    assert!(!failure.chain().contains("node-secret-value"), "{failure}");
    assert_eq!(ended.exit_code(), 78);
}

#[tokio::test]
async fn a_part_of_a_frame_of_a_client_that_left_never_reaches_the_session() {
    let (app, mut session) = tokio::io::duplex(PIPE);
    let mut frames = Frames::new(app, MAX_FRAME);
    // The first client writes one frame and half of the next, and leaves.
    let (mut first, socket) = tokio::io::duplex(PIPE);
    let mut half = frames::frame(b"one");
    half.extend_from_slice(&frames::frame(b"lost")[..5]);
    first.write_all(&half).await.unwrap();
    drop(first);
    assert_eq!(frames.serve(socket).await.unwrap(), Left::Client);
    // The second client's frame comes next, whole.
    let (mut second, socket) = tokio::io::duplex(PIPE);
    second.write_all(&frames::frame(b"two")).await.unwrap();
    drop(second);
    assert_eq!(frames.serve(socket).await.unwrap(), Left::Client);
    let mut got = vec![0u8; 2 * (HEAD + 3)];
    session.read_exact(&mut got).await.unwrap();
    let mut want = frames::frame(b"one");
    want.extend(frames::frame(b"two"));
    assert_eq!(got, want);
}
