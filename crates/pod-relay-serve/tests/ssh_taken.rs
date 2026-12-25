//! `?taken=frame` of the forward road at podrelay's role, on the loopback:
//! the window in the head of the `101` and in the one hello for all options;
//! the counts of an upload to a slow target, which the client of `pod-ws`
//! keeps its window by; nothing of it for a client that did not ask; and, by
//! hand, the time of a fast upload with the option and without it:
//!
//!     cargo test --release -p pod-relay-serve --all-features --test ssh_taken -- --ignored --nocapture

mod ssh_harness;

use std::time::{Duration, Instant};

use pod_relay_core::ssh::asked::{end_frame, taken};
use pod_ws::frame::{OPCODE_BINARY, OPCODE_CLOSE, OPCODE_TEXT};
use pod_ws::session::{RelaySession, close_code_and_reason};
use sha2::{Digest, Sha256};
use ssh_harness::{Role, next, relays, token, until_close};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const MIB: usize = 1 << 20;
const LIMIT: Duration = Duration::from_secs(60);

/// A target that reads to the end of its input, with a `pause` after each
/// MiB, and then answers with the digest of it.
async fn digests(pause: Duration) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                let (mut digest, mut buf, mut since) = (Sha256::new(), vec![0u8; 64 * 1024], 0);
                while let Ok(n) = tcp.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    digest.update(&buf[..n]);
                    since += n;
                    if since >= MIB && !pause.is_zero() {
                        since = 0;
                        tokio::time::sleep(pause).await;
                    }
                }
                let _ = tcp.write_all(&digest.finalize()).await;
            });
        }
    });
    port
}

/// A session of the client that keeps the window of the role.
async fn counted(role: &Role, port: u16, query: &str) -> RelaySession<TcpStream> {
    let (token, path) = (token(), format!("/connect/127.0.0.1/{port}{query}"));
    let (path, offer) = pod_ws::taken::ask(&path, &token);
    role.socket(&path, &token).await.expect("a forward session").with_taken(offer)
}

/// `len` bytes up and the Close; the target's answer, and the relay's Close.
async fn upload(session: &RelaySession<TcpStream>, len: usize) -> ([u8; 32], Vec<u8>, Option<u16>) {
    let chunk: Vec<u8> = (0..32 * 1024u32).map(|n| (n % 251) as u8).collect();
    let up = async {
        let mut digest = Sha256::new();
        for _ in 0..len / chunk.len() {
            session.send_binary(&chunk).await.expect("a message");
            digest.update(&chunk);
        }
        session.send_close(1000, "").await.expect("the Close");
        let sent: [u8; 32] = digest.finalize().into();
        sent
    };
    let down = async {
        let mut got = Vec::new();
        loop {
            let f = session.read_frame().await.expect("a frame");
            match f.opcode {
                OPCODE_CLOSE => return (got, close_code_and_reason(&f.payload).0),
                OPCODE_BINARY => got.extend_from_slice(&f.payload),
                other => panic!("a frame of the opcode {other} for the caller"),
            }
        }
    };
    let (sent, (got, close)) =
        tokio::time::timeout(LIMIT, async { tokio::join!(up, down) }).await.expect("the upload in time");
    (sent, got, close)
}

/// The header and the hello of each option; a client that did not ask gets
/// neither, and its text frame is still refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_window_is_in_the_head_and_in_one_hello_for_a_client_that_asked() {
    let port = digests(Duration::ZERO).await;
    let role = Role::private().await;
    assert_eq!(relays(&role).await["forward"]["taken"], "frame");
    let window = 16 * MIB;
    for (query, hello) in [
        ("?taken=frame", format!(r#"{{"type":"hello","taken":"frame","window":{window}}}"#)),
        ("?end=frame&taken=frame", format!(r#"{{"type":"hello","end":"frame","taken":"frame","window":{window}}}"#)),
    ] {
        let (status, head) = role
            .upgrade(&format!("/connect/127.0.0.1/{port}{query}"), &format!("X-Relay-Token: {}\r\n", token()))
            .await;
        assert!(status == 101 && head.contains(&format!("\r\n{}: {window}\r\n", taken::HEADER)), "{head}");
        let raw = role.socket(&format!("/connect/127.0.0.1/{port}{query}"), &token()).await.expect("a session");
        assert_eq!(next(&raw).await, Some((OPCODE_TEXT, hello.into_bytes())), "{query}");
    }
    let path = format!("/connect/127.0.0.1/{port}");
    let (status, head) = role.upgrade(&path, &format!("X-Relay-Token: {}\r\n", token())).await;
    assert!(status == 101 && !head.contains(taken::HEADER), "{head}");
    let old = role.socket(&path, &token()).await.expect("a session");
    old.send_binary(&vec![1u8; 200_000]).await.unwrap();
    old.send_close(1000, "").await.unwrap();
    let mut texts = 0;
    while let Some((opcode, _)) = next(&old).await {
        texts += usize::from(opcode == OPCODE_TEXT);
    }
    assert_eq!(texts, 0, "an old client gets no text");
    let refused = role.socket(&format!("{path}?taken=frame"), &token()).await.expect("a session");
    refused.send_text(end_frame::END).await.unwrap();
    assert_eq!(until_close(&refused, LIMIT).await.1.0, Some(1003), "the end frame was not asked for");
}

/// More than the window, to a target slower than the client: each byte
/// comes, the count follows it to its end, and the caller reads no text.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_upload_to_a_slow_target_is_whole_and_counted() {
    let port = digests(Duration::from_millis(40)).await;
    let role = Role::private().await;
    let len = 32 * MIB;
    let session = counted(&role, port, "").await;
    let (sent, got, close) = upload(&session, len).await;
    assert_eq!((close, got.as_slice()), (Some(1000), &sent[..]));
    let left = len as u64 - session.taken().expect("a count");
    // The end of the target can come before the last old count goes.
    assert!(left < taken::step(16 * MIB as u64) + taken::LEAST, "{left} bytes with no count");
}

/// Both options, and a lazy dial: the first bytes, which the target takes
/// before the pump starts, count too.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_count_holds_the_first_bytes_of_a_lazy_dial_and_goes_with_the_end_frame() {
    let port = digests(Duration::ZERO).await;
    let role = Role::private().await;
    let session = counted(&role, port, "?dial=lazy&end=frame").await;
    let first = vec![5u8; 200_000];
    session.send_binary(&first).await.unwrap();
    let hello = next(&session).await.expect("the hello, which the caller of the end frame reads");
    assert!(hello.0 == OPCODE_TEXT && String::from_utf8_lossy(&hello.1).contains(r#""end":"frame""#), "{hello:?}");
    let counts = async {
        // The target is silent, so the reader waits and the counts still come.
        tokio::select! {
            f = session.read_frame() => panic!("{f:?}"),
            () = async {
                while session.taken() != Some(first.len() as u64) {
                    tokio::time::sleep(Duration::from_millis(20)).await;
                }
            } => {}
        }
    };
    tokio::time::timeout(LIMIT, counts).await.expect("a count of the first bytes");
    session.send_text(end_frame::END).await.unwrap();
    let (answer, close) = until_close(&session, LIMIT).await;
    assert_eq!((answer.as_slice(), close.0), (&Sha256::digest(&first)[..], Some(1000)));
}

/// The time of a fast upload, with no assertion: the two numbers are for a
/// person.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "measures"]
async fn measure_a_fast_upload_with_the_option_and_without_it() {
    let port = digests(Duration::ZERO).await;
    let role = Role::private().await;
    let len = 512 * MIB;
    for round in 1..=3 {
        for option in [false, true] {
            let session = match option {
                true => counted(&role, port, "").await,
                false => role.socket(&format!("/connect/127.0.0.1/{port}"), &token()).await.expect("a session"),
            };
            let start = Instant::now();
            let (sent, got, _) = upload(&session, len).await;
            let rate = (len / MIB) as f64 / start.elapsed().as_secs_f64();
            assert_eq!(got, sent);
            println!("round {round}, the option {option}: {rate:.0} MiB/s");
        }
    }
}
