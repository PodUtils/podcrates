//! The server half of the NTP carrier's listener: a UDP socket on port 123
//! (or the port of the caller) that answers each request of a client with
//! the bytes that the listener end wrote, and gives the bytes of the request
//! to that end. Each source address is one peer.

use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::carrier::{BoxIo, CarrierError, CarrierErrorKind, Listener, Pending};

use super::NAME;
use super::peers::{self, Peers};
use super::session::MAX_PAYLOAD;
use super::wire::{self, Timestamp, Types};

/// The accept side of the NTP carrier: one peer for each source address
/// that sends a request of the carrier after the bind, within the bounds of
/// `peers`.
pub struct NtpListener {
    /// The address of the socket.
    pub local_addr: SocketAddr,
    accept: mpsc::Receiver<tokio::io::DuplexStream>,
}

impl NtpListener {
    pub(super) fn new(local_addr: SocketAddr, accept: mpsc::Receiver<tokio::io::DuplexStream>) -> NtpListener {
        NtpListener { local_addr, accept }
    }
}

impl Listener for NtpListener {
    fn address(&self) -> String {
        self.local_addr.to_string()
    }

    fn accept(&mut self) -> Pending<'_, BoxIo> {
        Box::pin(async move {
            match self.accept.recv().await {
                Some(io) => Ok(Box::new(io) as BoxIo),
                None => Err(CarrierError::new(NAME, CarrierErrorKind::Unavailable, "the listener is closed")),
            }
        })
    }
}

/// The time between two looks for the peers that went silent.
const SWEEP: Duration = Duration::from_secs(30);

/// Answer each request of each peer until the socket fails, or until the
/// listener and each peer are gone. A datagram that is no request, and one
/// of a plain NTP client, makes no peer.
pub(super) async fn run(socket: Arc<UdpSocket>, accept: mpsc::Sender<tokio::io::DuplexStream>, ring: usize) {
    let mut peers = Peers::default();
    let mut types = Types::new(seed());
    let mut buffer = vec![0u8; 2048];
    let mut sweep = tokio::time::interval(SWEEP);
    sweep.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let (bytes, from) = tokio::select! {
            read = pod_core::datagrams::recv_from_socket(&socket, &mut buffer) => match read {
                Ok(pair) => pair,
                Err(e) => {
                    tracing::warn!(error = %pod_core::text::io_words(&e), "the ntp listener ended: its socket failed");
                    return;
                }
            },
            _ = sweep.tick() => {
                peers.sweep(Instant::now());
                if accept.is_closed() && peers.len() == 0 {
                    return;
                }
                continue;
            }
        };
        let Ok(request) = wire::parse(&buffer[..bytes]) else { continue };
        if request.mode != wire::MODE_CLIENT || request.version != wire::VERSION {
            continue;
        }
        let mut peer = None;
        if peers::of_this_carrier(&request) {
            peer = match peers.take(from, &request, Instant::now(), ring, &accept) {
                Ok(Some(peer)) => Some(peer),
                // No reply: the client gives the same bytes at its next poll.
                Ok(None) => continue,
                Err(peers::Closed) => return,
            };
        }
        let mut down = Vec::new();
        if let Some(peer) = peer.as_deref_mut()
            && let Some(end) = &mut peer.end
        {
            // The bytes up go to the listener end. A full pipe takes no
            // reply, so the client gives the same bytes again at its next
            // poll.
            let taken = give(end, &request.payload());
            if let Err(e) = &taken
                && e.kind() != io::ErrorKind::BrokenPipe
            {
                continue;
            }
            let mut value = vec![0u8; MAX_PAYLOAD.min(1024)];
            let read = now_read(end, &mut value);
            if taken.is_err() && !matches!(read, Ok(n) if n > 0) {
                // The listener dropped its end, and each byte of it went out.
                peer.end = None;
            }
            down = value[..read.unwrap_or(0)].to_vec();
        }
        let at = Timestamp::now();
        let kind = types.take();
        let answered = wire::reply(&request, at, at, at, 2, kind, down);
        if let Ok(bytes) = answered.encode() {
            let _ = socket.send_to(&bytes, from).await;
        }
        if let Some(peer) = peer {
            peer.answered = Some(at);
        }
    }
}

/// Give `bytes` to `end` with no wait: `WouldBlock` when its pipe is full,
/// `BrokenPipe` when its other end is gone, also for no bytes.
fn give<W: AsyncWrite + Unpin>(end: &mut W, bytes: &[u8]) -> io::Result<()> {
    let mut rest = bytes;
    loop {
        let taken = match now_write(end, rest) {
            // A full pipe takes no byte, which no byte does not need.
            Err(e) if e.kind() == io::ErrorKind::WouldBlock && rest.is_empty() => 0,
            taken => taken?,
        };
        rest = &rest[taken..];
        if rest.is_empty() {
            return Ok(());
        }
        if taken == 0 {
            return Err(io::ErrorKind::WouldBlock.into());
        }
    }
}

/// One write that the peer takes now, without a wait: `WouldBlock` when its
/// pipe is full.
fn now_write<W: AsyncWrite + Unpin>(io: &mut W, bytes: &[u8]) -> io::Result<usize> {
    let mut context = Context::from_waker(Waker::noop());
    match Pin::new(io).poll_write(&mut context, bytes) {
        Poll::Ready(result) => result,
        Poll::Pending => Err(io::ErrorKind::WouldBlock.into()),
    }
}

/// One read that the peer gives now, without a wait: an empty value when its
/// pipe is empty.
fn now_read<R: AsyncRead + Unpin>(io: &mut R, out: &mut [u8]) -> io::Result<usize> {
    let mut context = Context::from_waker(Waker::noop());
    let mut buffer = ReadBuf::new(out);
    match Pin::new(io).poll_read(&mut context, &mut buffer) {
        Poll::Ready(Ok(())) => Ok(buffer.filled().len()),
        Poll::Ready(Err(e)) => Err(e),
        Poll::Pending => Err(io::ErrorKind::WouldBlock.into()),
    }
}

/// A seed for the types of the server.
fn seed() -> u16 {
    use pod_core::entropy::{Entropy, OsEntropy};
    let mut bytes = [0u8; 2];
    OsEntropy.fill(&mut bytes).map(|()| u16::from_be_bytes(bytes)).unwrap_or(0x5a5a)
}
