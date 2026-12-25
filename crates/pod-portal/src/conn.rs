//! One connection of the listener: the head of its request within a time
//! and a size, the decision, the slot, the dial of its target, the upgrade,
//! and the copy of its bytes.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use pod_core::http1::{Bounds, Request, RequestError};
use pod_core::stop::Socket;
use pod_proxy::http::request::read_request_within;
use pod_ws::{Limits, server};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

use crate::carry;
use crate::code::{Code, Refusal};
use crate::note::Note;
use crate::portal::Portal;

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
    let (ticket, mut cut) = portal.waiting.enter();
    tune(&tcp, portal.settings.dead_after);
    let head = tokio::select! {
        biased;
        _ = &mut cut => return,
        () = hurried(&portal, &mut socket) => return,
        head = tokio::time::timeout(portal.settings.bounds.head, admitted(&portal, &mut tcp)) => head,
    };
    let (target, key, pending) = match head {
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
    let slot = match portal.state.take(target) {
        Ok(slot) => slot,
        Err(open) => {
            let refusal = Refusal::busy(open, portal.settings.max_connections);
            portal.refused(&refusal, None, from);
            return refuse(tcp, &refusal).await;
        }
    };
    let up = match portal.settings.targets[target].dial(portal.settings.bounds.dial).await {
        Ok(up) => up,
        Err(code) => {
            drop(slot);
            let refusal = Refusal::from(code);
            portal.refused(&refusal, Some(target), from);
            return refuse(tcp, &refusal).await;
        }
    };
    if tcp.write_all(&server::switching(&key)).await.is_err() {
        return;
    }
    let most = portal.settings.max_message;
    let session = server::session(tcp, pending, Some(portal.settings.dead_after))
        .with_limits(Limits { message: most, frame: most })
        .with_read_chunk(READ)
        .holding_close_answer();
    let session = Arc::new(session);
    let heard = session.clone();
    slot.opened(Arc::new(move || heard.last_heard().elapsed()));
    let name = portal.settings.targets[target].name.as_str();
    let line = |note: Note| note.with("id", slot.id).with("target", name);
    portal.note(line(Note::info("portal.open")).with("from", from.to_string()));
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
    drop(session);
    portal.note(note);
}

/// Until a stop that does not wait for a request with no answer.
async fn hurried(portal: &Portal, socket: &mut Socket) {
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
/// upgrade and the bytes after the head; else the refusal, or none for a
/// client that left. A head that is too large or malformed has no token to
/// check: its answer tells nothing of the state of the server.
async fn admitted(portal: &Portal, tcp: &mut TcpStream) -> Result<(usize, String, Vec<u8>), Option<Refusal>> {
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
    Ok((target, key, pending))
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
