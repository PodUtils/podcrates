//! The server road on tokio: one request of DERP's, then the frames of a
//! node until its end. The caller's listener reads the request's head
//! (`pod_proxy::http::request::read_request`) and gives it here with the
//! bytes after it. The state is the sans-IO [`Hub`]; each client's queue is
//! a channel of [`QUEUE`] frames and [`QUEUE_BYTES`] bytes, whose writer
//! sends the frames that wait in one write and a keepalive each minute, as
//! derper does. At a planned stop ([`DerpServer::stop`]), the writer sends
//! DERP's restart frame and the close `1012 relay restarting`, and the
//! reader waits for the client's end.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use pod_core::entropy::Entropy;
use pod_core::http1::Request;
use pod_core::stop::{Socket, Stop};
use pod_core::{Event, Events};
use pod_ws::frame::{OPCODE_BINARY, OPCODE_CLOSE, OPCODE_TEXT};
use pod_ws::session::RelaySession;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::sync::mpsc;

use super::http::{self, Asked};
use super::hub::{self, Counts, Hub, QUEUE, QUEUE_BYTES, Unrouted, add};
use super::keys::Admission;
use super::*;
use crate::frame::{self, Decoder, HEADER, MAX_FRAME, NONCE, kind};
use crate::key::{Key, Secret};

/// How long a client has for its info after the server's key.
pub const HANDSHAKE: Duration = Duration::from_secs(30);
/// A keepalive frame this often, so that a proxy on the way keeps an idle
/// link.
pub const KEEPALIVE: Duration = Duration::from_millis(pod_relay_core::contract::ts::limits::KEEPALIVE_MS);
/// The bound of each write of the raw form, as a WebSocket's session
/// bounds its own: a reader that takes nothing ends its link.
const WRITE_WAIT: Duration = Duration::from_secs(30);
/// How long a link waits for its client's end after the close of a planned
/// stop: the whole wait of the stop.
const STOP_WAIT: Duration = Duration::from_millis(pod_relay_core::stop::WAIT_MS);

/// The most bytes of frames that one write carries: one TLS record and one
/// flush for many packets, as derper's writer flushes only when its queue
/// is empty.
const BATCH: usize = 64 * 1024;
/// The most bytes of whole frames in one WebSocket message. Tailscale's
/// WebSocket client (`derp/derphttp/websocket.go`, coder/websocket) reads
/// each message with that library's default limit of 32768 bytes, and ends
/// the link with 1009 above it.
const BATCH_WS: usize = 16 * 1024;

/// A client's queue: its channel, and the bytes that wait in it now.
#[derive(Clone)]
struct Queue {
    tx: mpsc::Sender<Vec<u8>>,
    queued: Arc<AtomicUsize>,
}

/// A client's end of its queue: each frame taken gives its bytes back.
struct Waiting {
    rx: mpsc::Receiver<Vec<u8>>,
    queued: Arc<AtomicUsize>,
}

impl Waiting {
    async fn recv(&mut self) -> Option<Vec<u8>> {
        let frame = self.rx.recv().await?;
        self.queued.fetch_sub(frame.len(), Ordering::Relaxed);
        Some(frame)
    }

    fn try_recv(&mut self) -> Option<Vec<u8>> {
        let frame = self.rx.try_recv().ok()?;
        self.queued.fetch_sub(frame.len(), Ordering::Relaxed);
        Some(frame)
    }
}

/// A new queue of [`QUEUE`] frames.
fn queue() -> (Queue, Waiting) {
    let (tx, rx) = mpsc::channel(QUEUE);
    let queued = Arc::new(AtomicUsize::new(0));
    (Queue { tx, queued: queued.clone() }, Waiting { rx, queued })
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A DERP server: its key, what it admits, the clients that are up.
pub struct DerpServer {
    secret: Secret,
    admission: Admission,
    hub: Mutex<Hub<Queue>>,
    events: Arc<dyn Events>,
    entropy: Mutex<Box<dyn Entropy + Send>>,
    counts: Arc<Counts>,
    stop: Stop,
}

impl DerpServer {
    /// A server of the key `secret` (new for each run, from the caller's
    /// entropy), which admits by `admission`, says its lines to `events`,
    /// and takes the nonce of each server info from `entropy`.
    pub fn new(
        secret: Secret,
        admission: Admission,
        events: Arc<dyn Events>,
        entropy: Box<dyn Entropy + Send>,
    ) -> Arc<DerpServer> {
        Arc::new(DerpServer {
            secret,
            admission,
            hub: Mutex::new(Hub::new()),
            events,
            entropy: Mutex::new(entropy),
            counts: Arc::default(),
            stop: Stop::default(),
        })
    }

    /// The server's public key, which its first frame and its 101 name.
    pub fn public(&self) -> Key {
        self.secret.public()
    }

    pub fn admission(&self) -> &Admission {
        &self.admission
    }

    /// Whether it admits a node now (`/health`'s `roads.derp`).
    pub fn ready(&self) -> bool {
        self.admission.ready(SystemTime::now())
    }

    /// The clients that are up.
    pub fn connected(&self) -> usize {
        lock(&self.hub).len()
    }

    /// What the server carried and dropped since its start (`/health`).
    pub fn counts(&self) -> &Counts {
        &self.counts
    }

    /// A planned stop: each client gets DERP's restart frame
    /// (`pod_relay_core::stop::derp`), then the close `1012 relay
    /// restarting` (the raw form: the end of the link); a client that
    /// connects after the stop began gets the close at once. Whether each
    /// link ended within `limit`.
    pub async fn stop(&self, limit: Duration) -> bool {
        self.stop.run(limit).await
    }

    /// A SendPacket of `from` with `body`: to the queue of the key that it
    /// names, or dropped and counted by its reason. A queue past
    /// [`QUEUE_BYTES`] drops the packet as a full one does.
    fn forward(&self, from: &Key, body: &[u8]) {
        let routed = lock(&self.hub).route(from, body).map(|(queue, frame)| (queue.clone(), frame));
        let (queue, frame) = match routed {
            Ok(routed) => routed,
            Err(Unrouted::NoPeer) => return add(&self.counts.dropped_no_peer, 1),
            Err(Unrouted::Malformed) => return,
        };
        let packet = (body.len() - frame::KEY) as u64;
        let size = frame.len();
        if queue.queued.fetch_add(size, Ordering::Relaxed) + size > QUEUE_BYTES {
            queue.queued.fetch_sub(size, Ordering::Relaxed);
            return add(&self.counts.dropped_queue_full, 1);
        }
        match queue.tx.try_send(frame) {
            Ok(()) => {
                add(&self.counts.forwarded, 1);
                add(&self.counts.forwarded_bytes, packet);
            }
            Err(e) => {
                queue.queued.fetch_sub(size, Ordering::Relaxed);
                let full = matches!(e, mpsc::error::TrySendError::Full(_));
                add(if full { &self.counts.dropped_queue_full } else { &self.counts.dropped_no_peer }, 1);
            }
        }
    }

    /// Serve one request at a path of [`super::serves`]: a probe, or the
    /// connection of a node in either form. `pending` holds the bytes that
    /// came after the request's head.
    pub async fn request<S>(self: Arc<Self>, mut stream: S, head: &Request, pending: Vec<u8>)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        match http::asked(head) {
            Asked::Answer(bytes) => {
                let _ = stream.write_all(&bytes).await;
                let _ = stream.shutdown().await;
            }
            Asked::Raw { fast } => {
                if !fast && stream.write_all(&http::switching_raw(&self.public())).await.is_err() {
                    return;
                }
                let (reader, writer) = tokio::io::split(stream);
                let link =
                    Link::Raw { reader: tokio::sync::Mutex::new(reader), writer: tokio::sync::Mutex::new(writer) };
                self.serve(Arc::new(link), pending).await;
            }
            Asked::Ws { key } => {
                if stream.write_all(&http::switching(&key)).await.is_err() {
                    return;
                }
                let session = pod_ws::server::session(stream, pending, None);
                // A message may hold a whole frame of DERP.
                session.set_receive_cap(MAX_FRAME + HEADER);
                self.serve(Arc::new(Link::Ws(Box::new(session))), Vec::new()).await;
            }
        }
    }

    /// The handshake, then the packets of one node until its end.
    async fn serve<S>(&self, link: Arc<Link<S>>, pending: Vec<u8>)
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let mut held = self.stop.socket();
        if held.stopping() {
            link.close(RESTART_CODE, RESTART_REASON).await;
            return;
        }
        let mut decoder = Decoder::new();
        decoder.push(&pending);
        if !link.send(&hub::server_key_frame(&self.public())).await {
            return;
        }
        let info = tokio::select! {
            info = tokio::time::timeout(HANDSHAKE, next(&link, &mut decoder)) => info,
            () = held.stopped() => {
                link.close(RESTART_CODE, RESTART_REASON).await;
                return;
            }
        };
        let info = match info {
            Ok(Some((kind::CLIENT_INFO, body))) => body,
            _ => return,
        };
        let Ok(key) = hub::client_key(&self.secret, &info) else {
            link.close(REFUSED_CODE, BAD_INFO_REASON).await;
            return;
        };
        if let Some(why) = self.refused(&key) {
            add(&self.counts.refused, 1);
            if let Some(again) = lock(&self.hub).to_say(&key, Instant::now()) {
                let again =
                    if again > 0 { format!(" (and {again} times more since it was said)") } else { String::new() };
                self.events.event(Event::warn(event::REFUSED, format!("derp: refused the node key {why}{again}")));
            }
            link.close(REFUSED_CODE, REFUSED_REASON).await;
            return;
        }
        let mut nonce = [0u8; NONCE];
        if lock(&self.entropy).fill(&mut nonce).is_err() {
            link.close(1011, "the server has no random bytes").await;
            return;
        }
        let (queue, waiting) = queue();
        let (id, older) = lock(&self.hub).join(key, queue);
        // The older connection's writer sees its queue end, and closes it.
        drop(older);
        if !link.send(&hub::server_info_frame(&self.secret, &key, nonce)).await {
            lock(&self.hub).leave(&key, id);
            return;
        }
        add(&self.counts.accepted, 1);
        self.events.event(Event::info(event::UP, format!("derp: the node key {} is up", key.short())));
        let mut writer = tokio::spawn(write_queue(link.clone(), waiting, self.counts.clone(), self.stop.socket()));
        loop {
            let frame = tokio::select! {
                frame = next(&link, &mut decoder) => frame,
                // A newer connection of the key took its queue.
                _ = &mut writer => None,
            };
            let Some((t, body)) = frame else { break };
            match hub::asked(t, &body) {
                hub::Asked::Send(body) => self.forward(&key, body),
                hub::Asked::Pong(pong) => {
                    let _ = link.send(&pong).await;
                }
                hub::Asked::Nothing => {}
            }
        }
        writer.abort();
        lock(&self.hub).leave(&key, id);
        if held.stopping() {
            // The writer sent the close of the stop: the client's answer, or
            // its end, tells that the close came.
            let _ = tokio::time::timeout(STOP_WAIT, async { while next(&link, &mut decoder).await.is_some() {} }).await;
        }
        self.events.event(Event::info(event::DOWN, format!("derp: the node key {} is down", key.short())));
    }

    /// Why the list does not admit `key` now; none when it does. The whole
    /// key, which is public, so that its owner can list it.
    fn refused(&self, key: &Key) -> Option<String> {
        match self.admission.admits(key, SystemTime::now()) {
            Ok(true) => None,
            Ok(false) => Some(format!("nodekey:{}, not in {}", key.hex(), self.admission.file())),
            Err(why) => Some(format!("nodekey:{}: {why}", key.hex())),
        }
    }
}

/// A node's connection, in either of derper's forms: frames that span the
/// messages of a WebSocket, or the bytes of the HTTP upgrade.
enum Link<S> {
    // Boxed: a session is much larger than the halves of the other form.
    Ws(Box<RelaySession<S>>),
    Raw { reader: tokio::sync::Mutex<ReadHalf<S>>, writer: tokio::sync::Mutex<WriteHalf<S>> },
}

/// What a read of the link gave.
enum More {
    Bytes,
    End,
    /// A message of text: the close of the contract, then the end.
    Text,
}

impl<S: AsyncRead + AsyncWrite + Send> Link<S> {
    /// The most bytes of whole frames that one send carries: a WebSocket
    /// message stays under the reader's limit of Tailscale's client.
    fn batch_most(&self) -> usize {
        match self {
            Link::Ws(_) => BATCH_WS,
            Link::Raw { .. } => BATCH,
        }
    }

    /// Send one frame; `false` when the link is gone.
    async fn send(&self, frame: &[u8]) -> bool {
        match self {
            Link::Ws(session) => session.send_binary(frame).await.is_ok(),
            Link::Raw { writer, .. } => {
                let mut writer = writer.lock().await;
                let write = async {
                    writer.write_all(frame).await?;
                    writer.flush().await
                };
                matches!(tokio::time::timeout(WRITE_WAIT, write).await, Ok(Ok(())))
            }
        }
    }

    /// More of the client's bytes into `decoder`.
    async fn more(&self, decoder: &mut Decoder) -> More {
        match self {
            Link::Ws(session) => loop {
                let Ok(message) = session.read_frame().await else { return More::End };
                match message.opcode {
                    OPCODE_BINARY => {
                        decoder.push(&message.payload);
                        return More::Bytes;
                    }
                    OPCODE_TEXT => return More::Text,
                    OPCODE_CLOSE => return More::End,
                    _ => {}
                }
            },
            Link::Raw { reader, .. } => {
                // Spare room, not zeroed bytes: no write of 64 KiB for each read.
                let mut chunk = Vec::with_capacity(64 * 1024);
                match reader.lock().await.read_buf(&mut chunk).await {
                    Ok(n) if n > 0 => {
                        decoder.push(&chunk[..n]);
                        More::Bytes
                    }
                    _ => More::End,
                }
            }
        }
    }

    /// The end of the link, with a WebSocket's close code where it has one;
    /// derper ends the raw form with no word.
    async fn close(&self, code: u16, reason: &str) {
        match self {
            Link::Ws(session) => {
                let _ = session.send_close(code, reason).await;
            }
            Link::Raw { writer, .. } => {
                let _ = tokio::time::timeout(WRITE_WAIT, writer.lock().await.shutdown()).await;
            }
        }
    }
}

/// Fill `batch` with `first` and then each frame that `next` gives, while the
/// batch stays within `most` bytes; a frame that does not fit is given back,
/// for the next batch. `first` goes alone when it is larger than `most`.
/// Returns the frames in the batch and the frame given back.
fn fill(
    batch: &mut Vec<u8>,
    first: Vec<u8>,
    most: usize,
    mut next: impl FnMut() -> Option<Vec<u8>>,
) -> (u64, Option<Vec<u8>>) {
    batch.clear();
    batch.extend_from_slice(&first);
    let mut frames = 1u64;
    while batch.len() < most {
        let Some(more) = next() else { return (frames, None) };
        if batch.len() + more.len() > most {
            return (frames, Some(more));
        }
        batch.extend_from_slice(&more);
        frames += 1;
    }
    (frames, None)
}

/// The frames of a client's queue to its link, and a keepalive each
/// [`KEEPALIVE`]; ends when the queue's sender goes, or a write fails. Each
/// write carries each frame that waits, up to [`Link::batch_most`]: one packet
/// a write held the road to one record, one syscall and one segment a packet.
/// At a planned stop, the restart frame and the close of the stop end it,
/// after the write that runs: no frame is cut.
async fn write_queue<S>(link: Arc<Link<S>>, mut waiting: Waiting, counts: Arc<Counts>, mut stop: Socket)
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let mut tick = tokio::time::interval(KEEPALIVE);
    tick.tick().await;
    let most = link.batch_most();
    let mut batch = Vec::with_capacity(most);
    // A frame that did not fit the last batch: the first of the next.
    let mut carried: Option<Vec<u8>> = None;
    loop {
        tokio::select! {
            // A planned stop and a keepalive that is due come also in a row of full batches.
            frame = async {
                match carried.take() {
                    Some(frame) => Some(frame),
                    None => waiting.recv().await,
                }
            } => match frame {
                Some(frame) => {
                    let (frames, back) = fill(&mut batch, frame, most, || waiting.try_recv());
                    carried = back;
                    if !link.send(&batch).await {
                        add(&counts.dropped_write, frames + u64::from(carried.is_some()));
                        return;
                    }
                }
                None => {
                    link.close(REFUSED_CODE, DUPLICATE_REASON).await;
                    return;
                }
            },
            _ = tick.tick() => {
                if !link.send(&frame::encode(kind::KEEP_ALIVE, &[])).await {
                    return;
                }
            }
            () = stop.stopped() => {
                if link.send(&hub::restarting_frame()).await {
                    link.close(RESTART_CODE, RESTART_REASON).await;
                }
                return;
            }
        }
    }
}

/// The next DERP frame of the client: its kind and its body; `None` at the
/// end of the link. A frame past DERP's largest closes with 1009, a
/// message of text with 1003.
async fn next<S>(link: &Link<S>, decoder: &mut Decoder) -> Option<(u8, Vec<u8>)>
where
    S: AsyncRead + AsyncWrite + Send,
{
    loop {
        match decoder.decode_raw() {
            Ok(Some(frame)) => return Some(frame),
            Ok(None) => {}
            Err(_) => {
                link.close(TOO_LARGE_CODE, TOO_LARGE_REASON).await;
                return None;
            }
        }
        match link.more(decoder).await {
            More::Bytes => {}
            More::End => return None,
            More::Text => {
                link.close(BINARY_ONLY_CODE, BINARY_ONLY_REASON).await;
                return None;
            }
        }
    }
}

#[cfg(test)]
#[path = "serve_tests.rs"]
mod tests;
