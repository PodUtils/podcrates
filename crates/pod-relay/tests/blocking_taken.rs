//! The window of an upload (`?taken=frame`) under the blocking facade: a
//! caller on one thread writes a whole body and reads only after it. Nobody
//! reads the session meanwhile, so the write reads the counts itself; it
//! keeps the window, loses no byte of the answer, and never stands still. The
//! stand-in relay reads each frame at once, as a Worker does.
#![cfg(all(feature = "blocking", feature = "plain-ws"))]

mod support;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use pod_relay::blocking::{Client, Config};
use pod_relay::relay::Relay;
use pod_ws::frame::{self, Frame, Role};
use pod_ws::taken::{HEADER, READ_AHEAD};

const TOKEN: &str = "testonlytaken000000000000000000000000000000000000000000000000000";
const WINDOW: usize = 3 << 20;
/// More than the window and the bytes read ahead together.
const BODY: usize = 12 << 20;
const LIMIT: Duration = Duration::from_secs(120);

fn body() -> Vec<u8> {
    (0..BODY / 4).flat_map(|n| (n as u32).wrapping_mul(2_654_435_761).to_be_bytes()).collect()
}

fn encoded(opcode: u8, payload: Vec<u8>) -> Vec<u8> {
    frame::encode(&Frame { fin: true, opcode, payload }, Role::Server, [0; 4])
}

/// One session of the stand-in: what its target took, and the most bytes
/// that waited for the target. A target that `echoes` takes at once and
/// sends each byte back; the other one is slow and says nothing.
fn serve(listener: &TcpListener, echoes: bool) -> (Vec<u8>, usize) {
    let (mut tcp, _) = listener.accept().expect("a connection");
    let (mut head, mut byte) = (Vec::new(), [0u8; 1]);
    while !head.ends_with(b"\r\n\r\n") {
        tcp.read_exact(&mut byte).expect("a request head");
        head.push(byte[0]);
    }
    let head = pod_proxy::http::request::parse_request(&head).expect("a request");
    assert_eq!(head.target, "/connect/target.test/22?taken=frame");
    let key = pod_ws::server::check_upgrade(&head).expect("an upgrade");
    let window = WINDOW.to_string();
    tcp.write_all(&pod_ws::server::switching_with(&key, &[(HEADER, window.as_str())])).unwrap();
    let mut out = tcp.try_clone().unwrap();
    let (down, downs) = mpsc::channel::<Vec<u8>>();
    let (queue, queued) = mpsc::channel::<Vec<u8>>();
    let (waits, peak) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let hello = format!(r#"{{"type":"hello","taken":"frame","window":{window}}}"#);
    down.send(encoded(frame::OPCODE_TEXT, hello.into_bytes())).unwrap();
    std::thread::scope(|s| {
        // One writer with no bound, so that the read below never waits.
        s.spawn(move || downs.into_iter().all(|bytes| out.write_all(&bytes).is_ok()));
        let target = s.spawn(|| {
            let (mut took, mut said) = (Vec::new(), 0);
            // Moved here, so that the writer ends after the target.
            let down = down;
            for bytes in queued {
                if !echoes {
                    std::thread::sleep(Duration::from_millis(2));
                }
                took.extend_from_slice(&bytes);
                let left = waits.fetch_sub(bytes.len(), Ordering::SeqCst) - bytes.len();
                if echoes {
                    let _ = down.send(encoded(frame::OPCODE_BINARY, bytes));
                }
                let fresh = took.len() - said;
                if fresh >= WINDOW / 8 || (left == 0 && fresh >= 64 * 1024) {
                    said = took.len();
                    let text = format!(r#"{{"type":"taken","bytes":{said}}}"#);
                    let _ = down.send(encoded(frame::OPCODE_TEXT, text.into_bytes()));
                }
            }
            let _ = down.send(encoded(frame::OPCODE_CLOSE, 1000u16.to_be_bytes().to_vec()));
            took
        });
        read(&mut tcp, |bytes| {
            let now = waits.fetch_add(bytes.len(), Ordering::SeqCst) + bytes.len();
            peak.fetch_max(now, Ordering::SeqCst);
            queue.send(bytes).unwrap();
        });
        drop(queue);
        (target.join().unwrap(), peak.load(Ordering::SeqCst))
    })
}

/// Each payload of the client, until its Close.
fn read(tcp: &mut TcpStream, mut each: impl FnMut(Vec<u8>)) {
    let (mut buf, mut chunk) = (Vec::new(), vec![0u8; 64 * 1024]);
    loop {
        while let Some((f, used)) = frame::decode(&buf, Role::Client).expect("a client frame") {
            buf.drain(..used);
            match f.opcode {
                frame::OPCODE_CLOSE => return,
                frame::OPCODE_BINARY => each(f.payload),
                _ => {}
            }
        }
        let n = tcp.read(&mut chunk).expect("the client's bytes");
        assert!(n > 0, "the client went with no Close");
        buf.extend_from_slice(&chunk[..n]);
    }
}

/// A `write_all` of the body, the end of the writes, and then the first read:
/// what the target took, the peak, and the answer.
fn write_then_read(echoes: bool) -> (Vec<u8>, usize, Vec<u8>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port on the loopback");
    let relay = Relay { host: "127.0.0.1".into(), port: listener.local_addr().unwrap().port() };
    let (done, ended) = mpsc::channel();
    // Not joined when it hangs, so that the test says so.
    std::thread::spawn(move || {
        let client = Client::new(Config::new(support::context())).expect("a client");
        let mut forward = client.forward_on_loopback(&relay, "target.test", 22, TOKEN).expect("a session");
        forward.write_all(&body()).expect("the body");
        forward.shutdown_write().expect("the end of the writes");
        let mut answer = Vec::new();
        forward.read_to_end(&mut answer).expect("the answer, with no text frame in it");
        let _ = done.send(answer);
    });
    let role = std::thread::spawn(move || serve(&listener, echoes));
    let answer = ended.recv_timeout(LIMIT).expect("the caller stands still, or failed");
    let (took, peak) = role.join().unwrap();
    (took, peak, answer)
}

#[test]
fn a_blocking_write_with_no_reader_keeps_the_window_of_a_slow_target() {
    let (took, peak, answer) = write_then_read(false);
    assert!(took == body(), "the target took {} bytes of {BODY}", took.len());
    assert!(peak <= WINDOW, "{peak} bytes waited for the target");
    assert!(answer.is_empty(), "{} bytes that the target did not send", answer.len());
}

/// The answers fill what the write reads ahead: the write then goes on with
/// no window, and the reads give each byte in its order.
#[test]
fn a_blocking_write_with_no_reader_ends_when_the_target_answers_meanwhile() {
    const { assert!(BODY > WINDOW + READ_AHEAD) };
    let (took, _, answer) = write_then_read(true);
    assert!(took == body(), "the target took {} bytes of {BODY}", took.len());
    assert!(answer == took, "{} bytes of {BODY} came back", answer.len());
}
