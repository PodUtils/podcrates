//! WireGuard for the WARP tunnel (PodUtils/podnet issue 152). The Noise
//! IKpsk2 handshake, the cookie, the transport messages and the timers are
//! `pod-wg`, sans I/O. This module keeps the peer of a WARP device
//! ([`Peer`]), the datagrams and the tasks of a tunnel.
//!
//! The device is a WireGuard device of the WARP service (podnet's `warp
//! export` gives it): its X25519 key, the key of the peer, and the three
//! `reserved` bytes of `client_id`, which WARP reads in bytes 1 to 3 of each
//! message. The datagrams are the caller's ([`crate::UdpWay`]): a socket of
//! the system, or the datagrams of another session for a tunnel in a tunnel
//! (PodUtils/podnet issues 154 and 155).

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use bytes::Bytes;
use pod_core::{Class, Datagrams, Failure, Stage};
pub use pod_wg::{Cookie, Keys, MSG_COOKIE, MSG_RESPONSE, REKEY_TIMEOUT, Received, Stamps, Tunnel};

use crate::net::WarpNet;

/// The handshakes of a connect, [`REKEY_TIMEOUT`] apart.
pub const HANDSHAKE_TRIES: u32 = 3;
/// The starts of the handshakes of [`connect_over`], each from a port of its own. A way
/// can drop each datagram of one port and carry those of the next one.
pub const PORTS: [Duration; 4] =
    [Duration::ZERO, Duration::from_secs(1), Duration::from_secs(3), Duration::from_secs(7)];
/// The largest message of WireGuard that the tunnel reads.
const MESSAGE: usize = 2048;

/// A WireGuard peer of the WARP service: the keys, the front door and the
/// addresses of the device.
#[derive(Clone)]
pub struct Peer {
    pub keys: Keys,
    pub endpoint: SocketAddr,
    pub v4: Option<Ipv4Addr>,
    pub v6: Option<Ipv6Addr>,
}

impl std::fmt::Debug for Peer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The keys are not shown.
        f.debug_struct("Peer").field("endpoint", &self.endpoint).field("v4", &self.v4).field("v6", &self.v6).finish()
    }
}

/// The datagrams of a tunnel and its front door. Only a datagram from the
/// front door is read. `keep` holds the session that carries a tunnel in a
/// tunnel for as long as the tunnel lives.
#[derive(Clone)]
struct Sock {
    datagrams: Arc<dyn Datagrams>,
    door: SocketAddr,
    _keep: Option<WarpNet>,
}

impl Sock {
    async fn send(&self, message: &[u8]) -> Result<(), Failure> {
        pod_core::datagrams::send_to(&*self.datagrams, message, self.door).await.map_err(|e| {
            let text = format!("UDP to the WireGuard front door {}: {e}", self.door);
            Failure::caused(Stage::Warp, Class::of_io(e.kind()), text, e)
        })
    }

    async fn recv(&self, buf: &mut [u8]) -> Result<usize, Failure> {
        loop {
            let (n, from) = pod_core::datagrams::recv_from(&*self.datagrams, buf).await.map_err(|e| {
                let text = format!("UDP from the WireGuard front door {}: {e}", self.door);
                Failure::caused(Stage::Warp, Class::of_io(e.kind()), text, e)
            })?;
            if from == self.door {
                return Ok(n);
            }
        }
    }
}

/// The write half of a WireGuard transport.
pub struct WgTx {
    sock: Sock,
    state: Arc<Mutex<Tunnel>>,
}

/// The read half of a WireGuard transport.
pub struct WgRx {
    sock: Sock,
    state: Arc<Mutex<Tunnel>>,
    buf: Vec<u8>,
}

/// The liveness check: the keepalives, the rekey, and a dead path.
pub struct WgKeepalive {
    sock: Sock,
    state: Arc<Mutex<Tunnel>>,
}

fn lock(state: &Mutex<Tunnel>) -> std::sync::MutexGuard<'_, Tunnel> {
    state.lock().unwrap_or_else(|e| e.into_inner())
}

/// The handshake with `peer` over the UDP of `udp`: when one port gets no answer, the next
/// of [`PORTS`] tries beside it, and the first answer wins. A port that fails gives its turn
/// to the next one at once.
pub async fn connect_over(peer: &Peer, udp: &dyn crate::UdpWay) -> Result<(WgTx, WgRx, WgKeepalive), Failure> {
    let start = tokio::time::Instant::now();
    let stamps = Arc::new(Mutex::new(Stamps::new(SystemTime::now(), Instant::now())));
    let mut tries = tokio::task::JoinSet::new();
    let (mut ports, mut early) = (PORTS.iter().peekable(), false);
    let mut last = None;
    while ports.peek().is_some() || !tries.is_empty() {
        let next = ports.peek().map(|after| if early { start } else { start + **after });
        tokio::select! {
            biased;
            Some(done) = tries.join_next() => match done {
                Ok(Ok(tunnel)) => return Ok(tunnel),
                Ok(Err(err)) => (last, early) = (Some(err), true),
                Err(err) => std::panic::resume_unwind(err.into_panic()),
            },
            () = tokio::time::sleep_until(next.unwrap_or(start)), if next.is_some() => {
                (_, early) = (ports.next(), false);
                match udp.datagrams(peer.endpoint).await {
                    Ok(datagrams) => {
                        let sock = Sock { datagrams, door: peer.endpoint, _keep: None };
                        let (peer, stamps) = (peer.clone(), stamps.clone());
                        tries.spawn(async move { handshakes(&peer, sock, &stamps, start).await });
                    }
                    Err(err) if tries.is_empty() => return Err(err),
                    Err(err) => last = Some(err),
                }
            }
        }
    }
    Err(last.unwrap_or_else(|| no_answer(peer)))
}

/// The handshake with `peer` over `datagrams`.
pub async fn connect(peer: &Peer, datagrams: Arc<dyn Datagrams>) -> Result<(WgTx, WgRx, WgKeepalive), Failure> {
    connect_on(peer, Sock { datagrams, door: peer.endpoint, _keep: None }).await
}

/// The handshake with `peer` over a UDP socket of `outer`: a tunnel in a
/// tunnel. The tunnel holds `outer` for as long as it lives.
pub async fn connect_inside(peer: &Peer, outer: &WarpNet) -> Result<(WgTx, WgRx, WgKeepalive), Failure> {
    let datagrams = pod_core::Dial::datagrams(outer)
        .await
        .map_err(|e| Failure::caused(e.stage, e.class, "a UDP socket in the outer session", e))?;
    connect_on(peer, Sock { datagrams, door: peer.endpoint, _keep: Some(outer.clone()) }).await
}

async fn connect_on(peer: &Peer, sock: Sock) -> Result<(WgTx, WgRx, WgKeepalive), Failure> {
    let stamps = Mutex::new(Stamps::new(SystemTime::now(), Instant::now()));
    handshakes(peer, sock, &stamps, tokio::time::Instant::now()).await
}

fn no_answer(peer: &Peer) -> Failure {
    let secs = u64::from(HANDSHAKE_TRIES) * REKEY_TIMEOUT.as_secs();
    let text = format!("no WireGuard handshake answer from {} (UDP) in {secs} s", peer.endpoint);
    Failure::new(Stage::Warp, Class::Timeout, text)
}

/// The handshakes with `peer` on `sock`, [`REKEY_TIMEOUT`] apart, to the time of
/// [`HANDSHAKE_TRIES`] of them after `start`. A cookie reply of a front door under load
/// gives its mac2 to the next one of this socket: the cookie holds for its port only.
async fn handshakes(
    peer: &Peer,
    sock: Sock,
    stamps: &Mutex<Stamps>,
    start: tokio::time::Instant,
) -> Result<(WgTx, WgRx, WgKeepalive), Failure> {
    let end = start + REKEY_TIMEOUT * HANDSHAKE_TRIES;
    let mut buf = vec![0u8; MESSAGE];
    let mut last: Option<Failure> = None;
    let mut cookie: Option<Cookie> = None;
    while tokio::time::Instant::now() < end {
        let stamp = stamps.lock().unwrap_or_else(|e| e.into_inner()).next(Instant::now());
        let mut init = pod_wg::initiate_from(&peer.keys, &mut pod_core::entropy::OsEntropy, stamp)?;
        if let Some(cookie) = &cookie {
            init.add_mac2(cookie, Instant::now());
        }
        sock.send(&init.message).await?;
        let deadline = end.min(tokio::time::Instant::now() + REKEY_TIMEOUT);
        while let Ok(read) = tokio::time::timeout_at(deadline, sock.recv(&mut buf)).await {
            let n = read?;
            // An empty datagram has no type byte.
            match buf[..n].first() {
                Some(&MSG_RESPONSE) => match init.finish(&peer.keys, &buf[..n], Instant::now()) {
                    Ok(session) => {
                        let stamps = stamps.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        let state =
                            Arc::new(Mutex::new(Tunnel::new(peer.keys.clone(), session, stamps, Instant::now())));
                        tracing::debug!(endpoint = %peer.endpoint, "the WireGuard handshake is done");
                        let tx = WgTx { sock: sock.clone(), state: state.clone() };
                        let rx = WgRx { sock: sock.clone(), state: state.clone(), buf: vec![0u8; MESSAGE] };
                        return Ok((tx, rx, WgKeepalive { sock, state }));
                    }
                    Err(err) => last = Some(err.into()),
                },
                Some(&MSG_COOKIE) => match Cookie::open(&peer.keys, &init, &buf[..n], Instant::now()) {
                    Ok(fresh) => {
                        cookie = Some(fresh);
                        let text = "the WireGuard front door is under load (a cookie reply)";
                        last = Some(Failure::new(Stage::Warp, Class::TempFail, text));
                    }
                    Err(err) => last = Some(err.into()),
                },
                _ => {}
            }
        }
    }
    Err(last.unwrap_or_else(|| no_answer(peer)))
}

impl WgTx {
    /// Seal and send each packet.
    pub async fn send_packets<P: AsRef<[u8]>>(&mut self, packets: &[P]) -> Result<(), Failure> {
        let out = lock(&self.state).send(packets, Instant::now())?;
        if let Some(m) = out.handshake {
            self.sock.send(&m).await?;
        }
        for m in out.messages {
            self.sock.send(&m).await?;
        }
        Ok(())
    }
}

impl WgRx {
    /// The next IP packet. A handshake response, a cookie reply, a
    /// keepalive and a message that does not authenticate are taken and not
    /// given.
    pub async fn recv_packet(&mut self) -> Result<Option<Bytes>, Failure> {
        loop {
            let n = self.sock.recv(&mut self.buf).await?;
            let received = lock(&self.state).receive(&self.buf[..n], Instant::now());
            match received {
                Received::Packet(packet) => return Ok(Some(packet.into())),
                Received::Rekeyed => tracing::debug!("a new WireGuard session (rekey)"),
                Received::Cookie => tracing::debug!("a WireGuard cookie reply: the next try of the rekey has its mac2"),
                Received::Dropped(err) => tracing::debug!(error = %err, "a WireGuard message is dropped"),
                Received::NoSession => {
                    tracing::debug!("the WireGuard peer does not have the session");
                    let handshake = lock(&self.state).rekey(Instant::now())?;
                    if let Some(m) = handshake {
                        self.sock.send(&m).await?;
                    }
                }
                Received::Keepalive | Received::Ignored => {}
            }
        }
    }
}

impl WgKeepalive {
    /// Ready with a failure when the path is dead: a handshake had no
    /// answer in [`pod_wg::HANDSHAKE_DEAD`]. It sends a keepalive when
    /// nothing went out for [`pod_wg::KEEPALIVE`], and the handshake of the
    /// rekey.
    pub async fn run(self) -> Result<(), Failure> {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tick.tick().await;
            let messages = lock(&self.state).tick(Instant::now())?;
            for m in &messages {
                let _ = self.sock.send(m).await;
            }
        }
    }
}
