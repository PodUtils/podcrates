//! The way out of the tests of the held link: TLS on ring, the system's
//! resolver, and a proxy: none, or one that the test gives.

#![allow(dead_code)]

use std::sync::Arc;

use pod_proxy::resolve::System;
use pod_proxy::{Dialer, ProxyChoice};
use pod_tls::{Context, Words};

/// The way out through `proxy`.
pub fn way_via(proxy: ProxyChoice) -> pod_ws::Way {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let tls = Arc::new(Context::new(provider, pod_tls::Settings::new(Words::new("pod-session"))));
    let settings = pod_proxy::Settings::new("pod-session", proxy);
    let dial: Arc<dyn pod_core::Dial> = Arc::new(Dialer::new(settings, Arc::new(System::new())));
    pod_ws::Way::new(tls, dial, "pod-session-test")
}

/// The way out with no proxy.
pub fn way() -> pod_ws::Way {
    way_via(ProxyChoice::Direct)
}

use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use pod_session::keep::Keeper;
use pod_session::{OsEntropy, Role, Settings, far};
use pod_ws::frame::OPCODE_BINARY;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

/// Each direction of a pipe of the tests.
pub const PIPE: usize = 256 * 1024;

/// A source of pseudo-random numbers for the stand-in.
struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// When the stand-in drops a socket: each `frame` bytes of a message have
/// the chance `per_million`.
struct Drops {
    rng: XorShift,
    per_million: u64,
    frame: usize,
}

impl Drops {
    fn now(&mut self, len: usize) -> bool {
        let frames = len.div_ceil(self.frame.max(1)).max(1);
        (0..frames).any(|_| self.rng.next() % 1_000_000 < self.per_million)
    }
}

/// What the stand-in saw.
#[derive(Default)]
pub struct Seen {
    /// The sockets that it dropped with no Close.
    pub drops: AtomicUsize,
    /// The upgrades that it took.
    pub upgrades: AtomicUsize,
    /// Each value of `X-Node-Signature`.
    pub signatures: Mutex<HashSet<String>>,
}

/// The value of the header `name` in `head`.
fn header<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|l| l.split_once(':').filter(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim()))
}

/// The stand-in server of a held link: it takes an upgrade with
/// `X-Node-Id: node-7` and an `X-Node-Signature` of `sig-...`, else it
/// answers 403. Then it carries the messages both ways between the socket
/// and a new link of the far end, which goes to `links`, and drops the
/// socket with no Close at the chance of [`Drops`] (0: never). Its port.
pub async fn server(
    seen: Arc<Seen>,
    links: mpsc::UnboundedSender<DuplexStream>,
    per_million: u64,
    frame: usize,
) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seed = Arc::new(AtomicU64::new(1));
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let (seen, links) = (seen.clone(), links.clone());
            let rng = XorShift(seed.fetch_add(1, Ordering::SeqCst).wrapping_mul(0x9e37_79b9_7f4a_7c15));
            tokio::spawn(serve(socket, seen, links, Drops { rng, per_million, frame }));
        }
    });
    port
}

async fn serve(mut socket: TcpStream, seen: Arc<Seen>, links: mpsc::UnboundedSender<DuplexStream>, drops: Drops) {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if socket.read_exact(&mut byte).await.is_err() {
            return;
        }
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).to_string();
    let key = header(&head, "sec-websocket-key");
    let signed = header(&head, "x-node-signature").filter(|s| s.starts_with("sig-"));
    let (Some(key), Some("node-7"), Some(signed)) = (key, header(&head, "x-node-id"), signed) else {
        let answer = "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
        let _ = socket.write_all(answer.as_bytes()).await;
        return;
    };
    seen.signatures.lock().unwrap().insert(signed.to_string());
    seen.upgrades.fetch_add(1, Ordering::SeqCst);
    socket.write_all(&pod_ws::server::switching(key)).await.unwrap();
    let session = pod_ws::server::session(socket, Vec::new(), None);
    let (far_side, ours) = tokio::io::duplex(PIPE);
    if links.send(far_side).is_err() {
        return;
    }
    let (mut from_far, mut to_far) = tokio::io::split(ours);
    let drops = Mutex::new(drops);
    let drop_now = |len: usize| drops.lock().unwrap().now(len);
    let session = &session;
    let up = async {
        while let Ok(message) = session.read_frame().await {
            if message.opcode != OPCODE_BINARY || drop_now(message.payload.len()) {
                return;
            }
            if to_far.write_all(&message.payload).await.is_err() {
                return;
            }
        }
    };
    let down = async {
        let mut buf = vec![0u8; 32 * 1024];
        while let Ok(n @ 1..) = from_far.read(&mut buf).await {
            if drop_now(n) || session.send_binary(&buf[..n]).await.is_err() {
                return;
            }
        }
    };
    tokio::select! {
        () = up => {}
        () = down => {}
    }
    // The socket goes with no Close: the client sees 1006.
    seen.drops.fetch_add(1, Ordering::SeqCst);
}

/// The far end of the layer: each new session's target goes to `targets`;
/// a resume goes on through the keeper.
pub fn far_end(
    settings: Settings,
    mut links: mpsc::UnboundedReceiver<DuplexStream>,
    targets: mpsc::UnboundedSender<DuplexStream>,
) {
    let keeper = Arc::new(Keeper::new(Duration::from_secs(60)));
    tokio::spawn(async move {
        while let Some(link) = links.recv().await {
            let (keeper, targets) = (keeper.clone(), targets.clone());
            tokio::spawn(async move {
                let Ok(accepted) = far::accept(link, Role::NODE, settings, &keeper.sessions, &mut OsEntropy).await
                else {
                    return;
                };
                if accepted.established().resumed {
                    let _ = keeper.run_resumed(accepted).await;
                } else {
                    let (target, app) = tokio::io::duplex(PIPE);
                    let _ = targets.send(app);
                    keeper.run_new(accepted, target).await;
                }
            });
        }
    });
}
