//! One connection of the listener: the head of its request within a time
//! and a size, the decision, the slot, the dial of its target, the upgrade,
//! and the copy of its bytes. For a client that opens it ahead of its login
//! ([`crate::ahead`]), the upgrade comes before the slot and the dial.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use pod_core::http1::{Bounds, Request, RequestError};
use pod_core::stop::Socket;
use pod_proxy::http::request::read_request_within;
use pod_ws::{Limits, RelaySession, server};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

use crate::code::{Code, Refusal};
use crate::host::Host;
use crate::layer::{self, Asked, Layer};
use crate::note::Note;
use crate::portal::Portal;
use crate::state::Slot;
use crate::{ahead, carry, queue};

/// The bounds of the head of a request. A line ends with CRLF alone: a proxy
/// in front could take a bare LF for a part of a value.
pub(crate) const HEAD: Bounds = Bounds { bytes: 16 * 1024, lines: 100, crlf: true };

/// The most bytes of one read of a client's socket.
pub(crate) const READ: usize = 64 * 1024;

/// The time for the write of a refusal, and for the client to take it.
const REFUSE: Duration = Duration::from_secs(1);

/// The most bytes that a client sends after its refusal and that are read.
const REFUSE_REST: usize = 64 * 1024;

/// Serve the connection `tcp` of the peer `from` until its end.
/// `socket` is held to the end: a stop waits for it.
pub(crate) async fn serve(portal: Arc<Portal>, mut socket: Socket, mut tcp: TcpStream, from: SocketAddr) {
    let start = Instant::now();
    let (ticket, mut cut) = portal.waiting.enter();
    tune(&tcp, portal.settings.dead_after);
    let head = tokio::select! {
        biased;
        _ = &mut cut => return crowded(&portal, &tcp, from),
        () = hurried(&portal, &mut socket) => return,
        head = tokio::time::timeout(portal.settings.bounds.head, admitted(&portal, &mut tcp)) => head,
    };
    let (target, key, pending, lazy, asked) = match head {
        Ok(Ok(admitted)) => admitted,
        Ok(Err(Some(refusal))) => {
            portal.refused(&refusal, None, from);
            // It keeps its place in the line: a newer connection can cut it.
            tokio::select! {
                _ = &mut cut => {}
                () = refuse(tcp, &refusal) => {}
            }
            return;
        }
        // The client left, or its head did not end in time.
        Ok(Err(None)) | Err(_) => return,
    };
    drop(ticket);
    let mut request =
        Admitted { target, key, pending, from, took: start.elapsed(), whole: Instant::now(), headers: &[] };
    if let Some(layer) = portal.layer.as_ref().filter(|_| asked != Asked::Plain) {
        request.headers = if lazy { &[ahead::HEADER, layer::HEADER] } else { &[layer::HEADER] };
        return Box::pin(kept(&portal, layer, tcp, request, (asked, lazy), &mut socket)).await;
    }
    let ready = match lazy {
        true => opened_ahead(&portal, tcp, request, &mut socket).await,
        false => opened(&portal, tcp, request, &mut socket).await,
    };
    // Boxed: a connection that waits ahead does not hold the room of a copy.
    if let Some(ready) = ready {
        Box::pin(run(&portal, ready, target, from, socket)).await;
    }
}

/// A request that passed its checks.
struct Admitted {
    target: usize,
    key: String,
    /// The bytes that came after the head.
    pending: Vec<u8>,
    from: SocketAddr,
    /// The time from the accept to the whole request, and its end.
    took: Duration,
    whole: Instant,
    /// The headers of the 101.
    headers: &'static [(&'static str, &'static str)],
}

/// The times of a login for the log, in ms.
struct Steps {
    /// From the accept to the whole request.
    request: u64,
    /// From the whole request to the 101.
    answer: u64,
    /// In the line for a slot.
    queue: u64,
    /// The owner check and the dial.
    dial: u64,
}

fn millis(time: Duration) -> u64 {
    u64::try_from(time.as_millis()).unwrap_or(u64::MAX)
}

/// An open connection with its slot and its target.
struct Ready {
    session: RelaySession<TcpStream>,
    slot: Slot,
    up: TcpStream,
    /// The number of the place where it waited, and the time.
    ahead: Option<(u64, Duration)>,
    steps: Steps,
}

/// No idle bound: [`crate::quiet`] finds a dead client.
fn session(portal: &Portal, tcp: TcpStream, pending: Vec<u8>, read: usize) -> RelaySession<TcpStream> {
    let most = portal.settings.max_message;
    server::session(tcp, pending, None)
        .with_limits(Limits { message: most, frame: most })
        .with_read_chunk(read)
        .holding_close_answer()
}

/// A slot, after a wait in the line, and that time. The client that `left` gets
/// none, and nobody counts it. A stop ends the wait, as a full server does.
async fn slot(
    portal: &Portal,
    target: usize,
    from: SocketAddr,
    socket: &mut Socket,
    left: impl Future<Output = ()>,
) -> Result<(Slot, u64), Option<Refusal>> {
    let (start, most) = (Instant::now(), portal.settings.max_connections);
    let taken = tokio::select! {
        biased;
        taken = queue::wait(&portal.state, target, portal.settings.queue, portal.settings.bounds.queue) => taken,
        () = left => return Err(None),
        () = hurried(portal, socket) => Err(most),
    };
    taken.map(|slot| (slot, millis(start.elapsed()))).map_err(|open| {
        let refusal = Refusal::full(Code::Busy, open, most);
        portal.refused(&refusal, None, from);
        Some(refusal)
    })
}

/// Until the client ends its connection, when it sent nothing before that.
async fn left(tcp: &TcpStream) {
    if tcp.peek(&mut [0]).await.is_ok_and(|bytes| bytes > 0) {
        std::future::pending::<()>().await;
    }
}

/// The connection to the target; else the refusal, which is counted.
async fn reached(portal: &Portal, slot: Slot, target: usize, from: SocketAddr) -> Result<(Slot, TcpStream), Refusal> {
    match portal.settings.targets[target].dial(portal.settings.bounds.dial).await {
        Ok(up) => Ok((slot, up)),
        Err(code) => {
            drop(slot);
            let refusal = Refusal::from(code);
            portal.refused(&refusal, Some(target), from);
            Err(refusal)
        }
    }
}

/// Dial the target, then answer the upgrade.
async fn opened(portal: &Portal, mut tcp: TcpStream, request: Admitted, socket: &mut Socket) -> Option<Ready> {
    let Admitted { target, key, pending, from, took, whole, headers } = request;
    let dialed = async {
        let (slot, queue) = slot(portal, target, from, socket, left(&tcp)).await?;
        let start = Instant::now();
        let (slot, up) = reached(portal, slot, target, from).await?;
        Ok((slot, up, queue, millis(start.elapsed())))
    };
    let (slot, up, queue, dial) = match dialed.await {
        Ok(dialed) => dialed,
        Err(refusal) => {
            if let Some(refusal) = refusal {
                refuse(tcp, &refusal).await;
            }
            return None;
        }
    };
    tcp.write_all(&server::switching_with(&key, headers)).await.ok()?;
    let steps = Steps { request: millis(took), answer: millis(whole.elapsed()), queue, dial };
    Some(Ready { session: session(portal, tcp, pending, READ), slot, up, ahead: None, steps })
}

/// Serve a session that outlives its WebSocket, or one more WebSocket of it.
async fn kept(
    portal: &Arc<Portal>,
    layer: &Layer,
    mut tcp: TcpStream,
    request: Admitted,
    (asked, lazy): (Asked, bool),
    socket: &mut Socket,
) {
    let (target, from) = (request.target, request.from);
    let full = async |tcp, code, open, most| {
        let refusal = Refusal::full(code, open, most);
        portal.refused(&refusal, None, from);
        refuse(tcp, &refusal).await;
    };
    if asked == Asked::New && !lazy {
        let Some(ready) = opened(portal, tcp, request, socket).await else { return };
        let Ready { session, slot, up, steps, .. } = ready;
        portal.note(told(portal, &slot, target, from, &steps).with("resume", true));
        let host = Host::open(portal, target, up, slot);
        return layer::carry(portal, layer, session, Some(host), None, socket).await;
    }
    let (host, proving) = if asked == Asked::New {
        match portal.state.ahead() {
            Ok(place) => (Some(Host::waits(portal, target, place, from)), None),
            Err(open) => return full(tcp, Code::AheadFull, open, portal.settings.max_ahead).await,
        }
    } else {
        // It takes no slot: its session has one.
        match layer.resume() {
            Some(proving) => (None, Some(proving)),
            None => return full(tcp, Code::Busy, layer::RESUMES, layer::RESUMES).await,
        }
    };
    if tcp.write_all(&server::switching_with(&request.key, request.headers)).await.is_ok() {
        let session = session(portal, tcp, request.pending, READ);
        layer::carry(portal, layer, session, host, proving, socket).await;
    }
}

/// The line of a connection that is open.
fn told(portal: &Portal, slot: &Slot, target: usize, from: SocketAddr, steps: &Steps) -> Note {
    Note::info("portal.open")
        .with("id", slot.id)
        .with("target", portal.settings.targets[target].name.as_str())
        .with("from", from.to_string())
        .with("request_ms", steps.request)
        .with("answer_ms", steps.answer)
        .with("queue_ms", steps.queue)
        .with("dial_ms", steps.dial)
}

/// Answer the upgrade, wait for the first data, then dial the target. A target
/// that is not reached is a Close with the word of its refusal.
async fn opened_ahead(portal: &Portal, mut tcp: TcpStream, request: Admitted, socket: &mut Socket) -> Option<Ready> {
    let Admitted { target, key, pending, from, took, whole, .. } = request;
    let place = match portal.state.ahead() {
        Ok(place) => place,
        Err(open) => {
            let refusal = Refusal::full(Code::AheadFull, open, portal.settings.max_ahead);
            portal.refused(&refusal, None, from);
            refuse(tcp, &refusal).await;
            return None;
        }
    };
    tcp.write_all(&server::switching_with(&key, &[ahead::HEADER])).await.ok()?;
    let session = session(portal, tcp, pending, ahead::READ);
    let (start, times) = (Instant::now(), portal.times());
    let mut steps = Steps { request: millis(took), answer: millis(whole.elapsed()), queue: 0, dial: 0 };
    let name = portal.settings.targets[target].name.as_str();
    let line = |event| Note::info(event).with("id", place.id).with("target", name);
    portal.note(line("portal.ahead").with("from", from.to_string()));
    let waited = ahead::wait(&session, times, portal.settings.ahead_life, &portal.room, socket.stopped()).await;
    let took = start.elapsed();
    if let Err(ended) = waited {
        let mut note = line("portal.ahead_close").with("why", ended.why).with("seconds", took.as_secs());
        if let Some(failure) = &ended.failure {
            note = note.failed(failure);
        }
        drop(place);
        portal.note(note);
        return None;
    }
    let id = place.id;
    drop(place);
    let dialed = async {
        // The client is not read here: a Close waits with its first data.
        let (slot, queue) = slot(portal, target, from, socket, std::future::pending()).await?;
        let start = Instant::now();
        let (slot, up) = reached(portal, slot, target, from).await?;
        (steps.queue, steps.dial) = (queue, millis(start.elapsed()));
        Ok((slot, up))
    };
    match dialed.await {
        Ok((slot, up)) => {
            Some(Ready { session: session.with_read_chunk(READ), slot, up, ahead: Some((id, took)), steps })
        }
        Err(refusal) => {
            let refusal: Option<Refusal> = refusal;
            ahead::refuse(&session, times.close, refusal.map_or(Code::Busy, |refusal| refusal.code)).await;
            None
        }
    }
}

/// Copy the bytes of an open connection until its end.
async fn run(portal: &Portal, ready: Ready, target: usize, from: SocketAddr, mut socket: Socket) {
    let Ready { session, slot, up, ahead, steps } = ready;
    let session = Arc::new(session);
    let heard = session.clone();
    slot.opened(Arc::new(move || heard.last_heard().elapsed()));
    let name = portal.settings.targets[target].name.as_str();
    let line = |note: Note| note.with("id", slot.id).with("target", name);
    let mut open = told(portal, &slot, target, from, &steps);
    if let Some((id, waited)) = ahead {
        open = open.with("ahead", id).with("ahead_seconds", waited.as_secs());
    }
    portal.note(open);
    let start = Instant::now();
    let ended = carry::carry(&session, up, &*slot.counts, portal.times(), &portal.room, socket.stopped()).await;
    let (bytes_in, bytes_out) = slot.counts.both();
    let mut note = line(Note::info("portal.close"))
        .with("why", ended.why)
        .with("seconds", start.elapsed().as_secs())
        .with("bytes_in", bytes_in)
        .with("bytes_out", bytes_out);
    if let Some(failure) = &ended.failure {
        note = note.failed(failure);
    }
    if ended.why == carry::STALLED {
        portal.state.fault(target, ended.why);
    }
    // The slot is free before the line: a reader of the log can use it.
    drop(slot);
    portal.note(note);
    // The client closed first, and a Pong of it can come after its Close. No
    // login and no stop waits for the end of its socket.
    if ended.why == "client_closed" {
        tokio::select! {
            () = session.finish(portal.settings.bounds.close) => {}
            () = socket.stopped() => {}
        }
    }
}

/// Until a stop that does not wait for a request with no answer.
pub(crate) async fn hurried(portal: &Portal, socket: &mut Socket) {
    socket.stopped().await;
    if portal.patient.load(Ordering::SeqCst) {
        std::future::pending::<()>().await;
    }
}

/// The options of a client's socket: no wait before a small frame, a bound
/// of the bytes that wait unsent in the kernel, so that a ping or a key does
/// not wait behind megabytes, and the end of a connection whose bytes nobody
/// acknowledges.
fn tune(tcp: &TcpStream, dead_after: Duration) {
    let _ = tcp.set_nodelay(true);
    let _ = pod_proxy::lowat::set(tcp, carry::CHUNK as u32);
    #[cfg(any(target_os = "linux", target_os = "android"))]
    let _ = socket2::SockRef::from(tcp).set_tcp_user_timeout(Some(dead_after));
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    let _ = dead_after;
}

/// Read the head of the request and decide: the target, the key of the
/// upgrade, the bytes after the head, and whether the target is dialed at the
/// first data; else the refusal, or none for a client that left. A head that
/// is too large or malformed has no token to check: its answer tells nothing of
/// the state of the server.
async fn admitted(
    portal: &Portal,
    tcp: &mut TcpStream,
) -> Result<(usize, String, Vec<u8>, bool, Asked), Option<Refusal>> {
    let (head, pending): (Request, Vec<u8>) = match read_request_within(tcp, Vec::new(), HEAD).await {
        Ok(read) => read,
        Err(RequestError::Gone(_)) => return Err(None),
        Err(RequestError::TooLarge) => {
            return Err(Some(Refusal::saying(Code::NotWebsocket, "The head of the request is too large.")));
        }
        Err(RequestError::Malformed { .. }) => {
            return Err(Some(Refusal::saying(Code::NotWebsocket, "This is not a request of HTTP/1.1.")));
        }
    };
    let (target, key) = portal.settings.admit(&head).map_err(Some)?;
    let lazy = portal.settings.max_ahead > 0 && ahead::asked(&head);
    Ok((target, key, pending, lazy, layer::asked(&head)))
}

/// Answer the oldest connection with no whole request, which a newer one cuts.
/// The answer goes to the buffer of the kernel with no wait, so a flood of
/// connections holds nothing here.
fn crowded(portal: &Portal, tcp: &TcpStream, from: SocketAddr) {
    let refusal = Refusal::from(Code::Crowded);
    portal.refused(&refusal, None, from);
    // A socket that closes with unread bytes is reset.
    let mut rest = [0u8; 4096];
    while tcp.try_read(&mut rest).is_ok_and(|bytes| bytes == rest.len()) {}
    let _ = socket2::SockRef::from(tcp).send(&refusal.answer());
}

/// Write the refusal and end the connection. The bytes that the client still
/// sends are read for a short time: a socket that closes with unread bytes is
/// reset, and the client could lose the answer.
async fn refuse(mut tcp: TcpStream, refusal: &Refusal) {
    let answered = async {
        tcp.write_all(&refusal.answer()).await?;
        tcp.shutdown().await?;
        let mut rest = [0u8; 1024];
        let mut read = 0;
        while read < REFUSE_REST {
            match tcp.read(&mut rest).await? {
                0 => break,
                n => read += n,
            }
        }
        std::io::Result::Ok(())
    };
    let _ = tokio::time::timeout(REFUSE, answered).await;
}
