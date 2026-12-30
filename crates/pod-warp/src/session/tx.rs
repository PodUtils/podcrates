//! The write half of a session, over each transport.

use std::time::Duration;

use bytes::{Bytes, BytesMut};
use pod_core::{Class, Failure, Stage};

use super::MasqueRx;
use super::keepalive::Keepalive;
use crate::capsule;
use crate::h3::H3Tx;
use crate::wg::{WgKeepalive, WgTx};

/// The HTTP/2 send capacity that the MASQUE stream asks for: the most
/// packet bytes that wait for the window of the front door.
pub const SEND_RESERVE: usize = 256 * 1024;

/// The longest wait for HTTP/2 send capacity: then the session is dead.
pub const SEND_STALL: Duration = Duration::from_secs(30);

/// The write half of a session, for the task that pumps outbound packets.
pub struct MasqueTx {
    inner: TxInner,
    closed: bool,
    waits: u64,
    /// The longest wait for send capacity with no progress ([`SEND_STALL`]).
    stall: Duration,
    /// The capsule bytes of a batch that did not go out yet (HTTP/2).
    pending: Bytes,
    /// The end of the wait for credit with no progress, while one runs.
    stalled: Option<tokio::time::Instant>,
    /// A send failed: the stream can hold a part of a capsule.
    failed: bool,
    /// [`MasqueTx::close`] ran.
    ended: bool,
}

pub(super) enum TxInner {
    /// HTTP/2: the PING handle (until the keepalive takes it) and the
    /// request body.
    H2 { ping: Option<h2::PingPong>, send: h2::SendStream<Bytes> },
    /// HTTP/3: the datagrams and the request stream.
    H3 { tx: Box<H3Tx>, keepalive_taken: bool },
    /// WireGuard: the messages, and the timers until the keepalive takes
    /// them.
    Wg { tx: Box<WgTx>, keepalive: Option<WgKeepalive> },
}

fn dead(class: Class, text: impl Into<String>) -> Failure {
    Failure::new(Stage::Warp, class, text)
}

impl MasqueTx {
    pub(super) fn new(inner: TxInner) -> MasqueTx {
        MasqueTx {
            inner,
            closed: false,
            waits: 0,
            stall: SEND_STALL,
            pending: Bytes::new(),
            stalled: None,
            failed: false,
            ended: false,
        }
    }

    /// True for a session over HTTP/3.
    pub(super) fn is_h3(&self) -> bool {
        matches!(self.inner, TxInner::H3 { .. })
    }

    /// The endpoint that must send the close before the runtime stops.
    pub(crate) fn h3_endpoint(&self) -> Option<pod_quic::noq::Endpoint> {
        match &self.inner {
            TxInner::H3 { tx, .. } => Some(tx.endpoint.clone()),
            _ => None,
        }
    }

    /// True for a session over WireGuard.
    pub(crate) fn is_wg(&self) -> bool {
        matches!(self.inner, TxInner::Wg { .. })
    }

    /// Send one IP packet through the tunnel.
    ///
    /// Over HTTP/2, the packet waits for the send capacity of the stream,
    /// and h2 holds at most [`SEND_RESERVE`] bytes for the window of the
    /// front door. A packet with no capacity is not dropped
    /// (PodUtils/podnet issue 93): the pure ACKs and the window updates of a
    /// download stall the far sender when they are lost. A full queue in
    /// front of this call drops packets in its place.
    pub async fn send_packet(&mut self, packet: &[u8]) -> Result<(), Failure> {
        self.send_packets(std::slice::from_ref(&packet)).await
    }

    /// Send several packets: over HTTP/2 as one run of capsules (PodUtils/podnet
    /// issue 122), in one DATA frame when the peer gives the credit and else
    /// in parts as it gives credit; over HTTP/3 and WireGuard, one datagram
    /// for each.
    ///
    /// Over HTTP/2, a caller can drop the future. When it drops it while the
    /// rest of an earlier batch waits for credit, none of these packets go;
    /// when it drops it later, the session keeps these packets and the next
    /// call sends them first. Do not send them again. The time with no
    /// credit counts across calls: after [`SEND_STALL`] with no progress,
    /// the session fails, also when credit comes after the time.
    pub async fn send_packets<P: AsRef<[u8]>>(&mut self, packets: &[P]) -> Result<(), Failure> {
        if self.closed {
            return Err(dead(Class::Unavailable, "the MASQUE session is closed"));
        }
        let sent = match &mut self.inner {
            TxInner::H2 { .. } => None,
            TxInner::H3 { tx, .. } => Some(tx.send_packets(packets).await),
            TxInner::Wg { tx, .. } => Some(tx.send_packets(packets).await),
        };
        if let Some(result) = sent {
            self.closed = result.is_err();
            return result;
        }
        self.send_h2(packets).await
    }

    async fn send_h2<P: AsRef<[u8]>>(&mut self, packets: &[P]) -> Result<(), Failure> {
        // A CONNECT-IP capsule can cross DATA frames, so a batch goes out in
        // parts as the peer gives credit. The unsent part stays in
        // `self.pending`, not in this future. The rest of an earlier batch
        // goes first: no new capsule header goes into the value of the last
        // capsule. A call that the caller drops before its batch is encoded
        // sends none of its packets; after that, the next call sends them.
        self.drain().await?;
        let total: usize = packets.iter().map(|p| p.as_ref().len() + 4).sum();
        let mut buf = BytesMut::with_capacity(total);
        for packet in packets {
            capsule::put_capsule(&mut buf, capsule::CAPSULE_DATA, packet.as_ref());
        }
        self.pending = buf.freeze();
        self.drain().await
    }

    /// Send `self.pending` as the peer gives credit. The stall limit counts
    /// from the last progress, also across calls that the caller dropped: a
    /// wakeup with no credit, a small grant or a new call does not start the
    /// time again.
    async fn drain(&mut self) -> Result<(), Failure> {
        let TxInner::H2 { send, .. } = &mut self.inner else {
            unreachable!("drain is for a session over HTTP/2");
        };
        while !self.pending.is_empty() {
            send.reserve_capacity(self.pending.len().min(SEND_RESERVE));
            while send.capacity() == 0 {
                self.waits += 1;
                let deadline = *self.stalled.get_or_insert_with(|| tokio::time::Instant::now() + self.stall);
                let capacity = std::future::poll_fn(|cx| send.poll_capacity(cx));
                let failure = match tokio::time::timeout_at(deadline, capacity).await {
                    Ok(Some(Ok(_))) => None,
                    Err(_) => {
                        let text = format!("the MASQUE session gave no send capacity in {} s", self.stall.as_secs());
                        Some(dead(Class::Timeout, text))
                    }
                    Ok(Some(Err(err))) => {
                        Some(Failure::caused(Stage::Warp, Class::Unavailable, "waiting for MASQUE send capacity", err))
                    }
                    Ok(None) => Some(dead(Class::Unavailable, "the MASQUE stream has no send capacity any more")),
                };
                if let Some(failure) = failure {
                    self.fail();
                    return Err(failure);
                }
                send.reserve_capacity(self.pending.len().min(SEND_RESERVE));
            }
            // A wait with no progress that ended while the caller did not
            // poll: credit that comes later does not undo the timeout.
            if self.stalled.is_some_and(|at| tokio::time::Instant::now() >= at) {
                let text = format!("the MASQUE session gave no send capacity in {} s", self.stall.as_secs());
                self.fail();
                return Err(dead(Class::Timeout, text));
            }
            let take = send.capacity().min(self.pending.len());
            let chunk = self.pending.split_to(take);
            if let Err(err) = send.send_data(chunk, false) {
                self.fail();
                return Err(Failure::caused(Stage::Warp, Class::Unavailable, "writing a CONNECT-IP DATA capsule", err));
            }
            self.stalled = None;
        }
        Ok(())
    }

    /// The end of a session that failed: a part of a capsule can be out,
    /// so the stream cannot carry another one. [`MasqueTx::close`] resets
    /// the stream.
    fn fail(&mut self) {
        self.closed = true;
        self.failed = true;
        self.pending = Bytes::new();
    }

    /// The bytes of a batch that did not go out yet.
    pub fn pending_bytes(&self) -> usize {
        self.pending.len()
    }

    /// How many times a packet waited for HTTP/2 send capacity.
    pub fn waits(&self) -> u64 {
        self.waits
    }

    /// The liveness check of this session, with the progress of `rx`; once,
    /// as the handle of the check moves to it.
    pub fn keepalive(&mut self, rx: &MasqueRx) -> Option<Keepalive> {
        let progress = rx.progress();
        match &mut self.inner {
            TxInner::H2 { ping, .. } => ping.take().map(|ping| Keepalive::h2(ping, progress)),
            TxInner::H3 { tx, keepalive_taken } => {
                let first = !std::mem::replace(keepalive_taken, true);
                first.then(|| Keepalive::h3(tx.connection(), progress))
            }
            TxInner::Wg { keepalive, .. } => keepalive.take().map(|k| Keepalive::wg(k, progress)),
        }
    }

    /// Close the session: the end of the request body (HTTP/2), or a reset
    /// of the stream when a part of a batch did not go out or a send failed;
    /// the close of the stream and of the connection (HTTP/3). WireGuard has
    /// no close message.
    pub fn close(&mut self) -> Result<(), Failure> {
        if self.ended {
            return Ok(());
        }
        self.ended = true;
        let was_closed = std::mem::replace(&mut self.closed, true);
        match &mut self.inner {
            // A part of a capsule went out, or the session failed: a reset,
            // so that the peer does not take a clean end of the body.
            TxInner::H2 { send, .. } if self.failed || !self.pending.is_empty() => {
                self.pending = Bytes::new();
                send.send_reset(h2::Reason::CANCEL);
            }
            TxInner::H2 { send, .. } => send
                .send_data(Bytes::new(), true)
                .map_err(|e| Failure::caused(Stage::Warp, Class::Unavailable, "closing the CONNECT-IP body", e))?,
            TxInner::H3 { tx, .. } if !was_closed => tx.close(),
            TxInner::H3 { .. } | TxInner::Wg { .. } => {}
        }
        Ok(())
    }
}
