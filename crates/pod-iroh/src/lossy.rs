//! A lossy link on the loopback between two iroh endpoints with direct UDP,
//! and the time from each key to its echo over it (PodUtils/podssh#387,
//! podssh@T-304), for the tests of this crate and of a consumer (feature
//! `test-relay`; never in a release).
//!
//! The [`Forwarder`] stands between the two ends: it takes each datagram of
//! the near end on its own port, drops a share of them from a seed, holds
//! the others for a set delay, and sends them to the far end; the far end's
//! answers go back the same way. The near end dials the far end at the
//! forwarder's address alone ([`Road::far_addr`]).
//!
//! iroh's hole punching opens a path to each address that the far end
//! announces, and such a path does not pass the forwarder. So the far end
//! binds [`FAR_IP`], and the near end binds `127.0.0.1` with the subnet
//! `127.0.0.1/32` and no default route ([`endpoint`]): iroh sends a datagram
//! of a new path only on a socket whose subnet holds its address, so the
//! near end has no socket for the far end's own address, and each datagram
//! passes the forwarder. [`Road::paths_around`] shows a path that did not.
//! Linux has each address of `127.0.0.0/8` on its loopback; another system
//! needs [`FAR_IP`] there first.

use std::io;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use iroh::endpoint::{BindOpts, presets};
use iroh::{Endpoint, EndpointAddr, RelayMode, TransportAddr};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::UdpSocket;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::endpoint::BindError;
use crate::tuning::Tuning;

/// The faults of the link, the same in each direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Link {
    /// The share of datagrams dropped, from 0 to 1, in each direction.
    pub loss: f64,
    /// The time that each datagram that passes is held, in each direction:
    /// a round trip is two of it.
    pub delay: Duration,
    /// The seed of the drops: the same seed drops the same datagrams by
    /// their order in each direction.
    pub seed: u64,
}

/// What the forwarder did, in the two directions together.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub passed: u64,
    pub dropped: u64,
}

#[derive(Default)]
struct Tally {
    passed: AtomicU64,
    dropped: AtomicU64,
}

/// A UDP forwarder on the loopback with the faults of a [`Link`]. Its tasks
/// stop when it is dropped.
pub struct Forwarder {
    addr: SocketAddr,
    tally: Arc<Tally>,
    tasks: Vec<JoinHandle<()>>,
}

impl Forwarder {
    /// A forwarder to `far`, on a port of its own on `127.0.0.1`. The first
    /// address that sends to that port is the near end; the far end's
    /// datagrams go to the near end's latest address.
    pub async fn start(far: SocketAddr, link: Link) -> io::Result<Forwarder> {
        let front = Arc::new(UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?);
        let back = Arc::new(UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await?);
        back.connect(far).await?;
        let addr = front.local_addr()?;
        let tally = Arc::new(Tally::default());
        let near = Arc::new(Mutex::new(None::<SocketAddr>));
        let (up_tx, up_rx) = mpsc::unbounded_channel();
        let (down_tx, down_rx) = mpsc::unbounded_channel();
        let tasks = vec![
            tokio::spawn(up(front.clone(), near.clone(), link, tally.clone(), up_tx)),
            tokio::spawn(down(back.clone(), link, tally.clone(), down_tx)),
            tokio::spawn(deliver(up_rx, Out::Far(back))),
            tokio::spawn(deliver(down_rx, Out::Near(front, near))),
        ];
        Ok(Forwarder { addr, tally, tasks })
    }

    /// The address that the near end sends to.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    pub fn counts(&self) -> Counts {
        Counts {
            passed: self.tally.passed.load(Ordering::Relaxed),
            dropped: self.tally.dropped.load(Ordering::Relaxed),
        }
    }
}

impl Drop for Forwarder {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

/// A datagram that passed, and the time to send it.
type Held = (Instant, Vec<u8>);

/// Whether the datagram number `n` of `direction` is dropped: a hash of the
/// seed, the direction and the number, so the drops do not depend on the
/// order in which the two directions run.
fn dropped(link: &Link, direction: u8, n: u64) -> bool {
    if link.loss <= 0.0 {
        return false;
    }
    let mut hash = Sha256::new();
    hash.update(link.seed.to_le_bytes());
    hash.update([direction]);
    hash.update(n.to_le_bytes());
    let digest = hash.finalize();
    let mut word = [0u8; 8];
    word.copy_from_slice(&digest[..8]);
    // 53 bits give a uniform value in [0, 1).
    ((u64::from_le_bytes(word) >> 11) as f64 / (1u64 << 53) as f64) < link.loss
}

/// Count one datagram, and hold it for the link's delay when it passes.
fn pass(link: &Link, tally: &Tally, direction: u8, n: u64, datagram: &[u8], out: &mpsc::UnboundedSender<Held>) {
    if dropped(link, direction, n) {
        tally.dropped.fetch_add(1, Ordering::Relaxed);
        return;
    }
    tally.passed.fetch_add(1, Ordering::Relaxed);
    let _ = out.send((Instant::now() + link.delay, datagram.to_vec()));
}

/// The largest datagram that the forwarder reads.
const MAX_DATAGRAM: usize = 64 * 1024;

async fn up(
    front: Arc<UdpSocket>,
    near: Arc<Mutex<Option<SocketAddr>>>,
    link: Link,
    tally: Arc<Tally>,
    out: mpsc::UnboundedSender<Held>,
) {
    let mut buf = vec![0u8; MAX_DATAGRAM];
    for n in 0..u64::MAX {
        let Ok((len, from)) = front.recv_from(&mut buf).await else { return };
        *near.lock().unwrap_or_else(PoisonError::into_inner) = Some(from);
        pass(&link, &tally, 0, n, &buf[..len], &out);
    }
}

async fn down(back: Arc<UdpSocket>, link: Link, tally: Arc<Tally>, out: mpsc::UnboundedSender<Held>) {
    let mut buf = vec![0u8; MAX_DATAGRAM];
    for n in 0..u64::MAX {
        // A refused send of before comes back as an error of a read: the
        // next datagram still comes.
        let Ok(len) = back.recv(&mut buf).await else { continue };
        pass(&link, &tally, 1, n, &buf[..len], &out);
    }
}

/// Where a direction's datagrams go.
enum Out {
    Far(Arc<UdpSocket>),
    Near(Arc<UdpSocket>, Arc<Mutex<Option<SocketAddr>>>),
}

/// Send each held datagram at its time: one delay for all keeps the order.
async fn deliver(mut held: mpsc::UnboundedReceiver<Held>, out: Out) {
    while let Some((at, datagram)) = held.recv().await {
        tokio::time::sleep_until(at).await;
        let _ = match &out {
            Out::Far(back) => back.send(&datagram).await,
            Out::Near(front, near) => {
                let to = *near.lock().unwrap_or_else(PoisonError::into_inner);
                match to {
                    Some(to) => front.send_to(&datagram, to).await,
                    None => continue,
                }
            }
        };
    }
}

/// An endpoint with direct UDP on one address of the loopback, no relay, no address
/// lookup, QUIC's settings of [`crate::tuning::DEFAULT`], and the ALPNs of
/// the sessions when it takes them: as [`crate::bind`] makes one, but with
/// no relay to reach. Its socket is on `ip`, whose subnet is `ip/32` with no
/// default route: it sends a datagram of a new path to `ip` alone.
pub async fn endpoint(accepts: bool, ip: Ipv4Addr) -> Result<Endpoint, BindError> {
    let (quic, _) = Tuning::default().config();
    let opts = BindOpts::default().set_prefix_len(32).set_is_default_route(false);
    let mut builder = Endpoint::builder(presets::Empty)
        .crypto_provider(crate::test_relay::tls().provider().clone())
        .clear_address_lookup()
        .relay_mode(RelayMode::Disabled)
        .transport_config(quic)
        .clear_ip_transports()
        .bind_addr_with_opts((ip, 0), opts)
        .map_err(|e| BindError::Iroh(e.to_string()))?;
    if accepts {
        builder = builder.alpns(vec![crate::ALPN_LANES.to_vec(), crate::ALPN.to_vec()]);
    }
    builder.bind().await.map_err(|e| BindError::Iroh(e.to_string()))
}

/// The address of the far end: another address of the loopback, outside
/// the near end's subnet.
pub const FAR_IP: Ipv4Addr = Ipv4Addr::new(127, 0, 0, 2);

/// Two endpoints and the forwarder between them.
pub struct Road {
    /// The end that dials: the client.
    pub near: Endpoint,
    /// The end that takes the sessions.
    pub far: Endpoint,
    pub forwarder: Forwarder,
}

/// Two endpoints of [`endpoint`] with a [`Forwarder`] of `link` between
/// them.
pub async fn road(link: Link) -> Result<Road, BindError> {
    let far = endpoint(true, FAR_IP).await?;
    let at = far.bound_sockets().into_iter().find(SocketAddr::is_ipv4);
    let at = at.ok_or_else(|| BindError::Iroh("the far end has no UDP socket on 127.0.0.1".into()))?;
    let forwarder = Forwarder::start(at, link).await.map_err(|e| BindError::Iroh(e.to_string()))?;
    let near = endpoint(false, Ipv4Addr::LOCALHOST).await?;
    Ok(Road { near, far, forwarder })
}

impl Road {
    /// The far end's key at the forwarder's address alone.
    pub fn far_addr(&self) -> EndpointAddr {
        EndpointAddr::new(self.far.id()).with_ip_addr(self.forwarder.addr())
    }

    /// The paths of `connection` (of the near end) whose far address is
    /// not the forwarder's: a path that went around the losses.
    pub fn paths_around(&self, connection: &iroh::endpoint::Connection) -> Vec<SocketAddr> {
        let paths = connection.paths();
        let around = paths.iter().filter_map(|path| match path.remote_addr() {
            TransportAddr::Ip(addr) if *addr != self.forwarder.addr() => Some(*addr),
            _ => None,
        });
        around.collect()
    }

    pub async fn close(self) {
        self.near.close().await;
        self.far.close().await;
    }
}

/// Send `keys` keys of one byte each to `app`, one each `every`, and read
/// their echoes: the time from each key to its echo, in the keys' order.
/// The keys go at their times whether the echoes came or not, as a user
/// types; the echoes come in order on one stream, so a lost datagram holds
/// each key behind it.
pub async fn echoes<S>(app: S, keys: usize, every: Duration) -> io::Result<Vec<Duration>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let (mut read, mut write) = tokio::io::split(app);
    let sent = Mutex::new(Vec::with_capacity(keys));
    let start = Instant::now();
    let typing = async {
        for i in 0..keys {
            tokio::time::sleep_until(start + every * i as u32).await;
            sent.lock().unwrap_or_else(PoisonError::into_inner).push(Instant::now());
            write.write_all(&[key(i)]).await?;
            write.flush().await?;
        }
        Ok::<_, io::Error>(())
    };
    let reading = async {
        let mut took = Vec::with_capacity(keys);
        let mut buf = [0u8; 256];
        while took.len() < keys {
            let n = read.read(&mut buf).await?;
            if n == 0 {
                return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the echoes ended early"));
            }
            let now = Instant::now();
            let sent = sent.lock().unwrap_or_else(PoisonError::into_inner);
            for &byte in &buf[..n] {
                let i = took.len();
                if byte != key(i) || i >= sent.len() {
                    return Err(io::Error::new(io::ErrorKind::InvalidData, format!("echo {i} is not its key")));
                }
                took.push(now - sent[i]);
            }
        }
        Ok(took)
    };
    let (typed, took) = tokio::join!(typing, reading);
    typed?;
    let took = took?;
    write.shutdown().await?;
    Ok(took)
}

/// The byte of key `i`: a letter, so a key out of its place shows.
fn key(i: usize) -> u8 {
    b'a' + (i % 26) as u8
}

/// The percentiles of the times from keys to echoes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub keys: usize,
    pub p50: Duration,
    pub p95: Duration,
    pub p99: Duration,
    pub max: Duration,
}

impl Summary {
    /// The nearest-rank percentiles of `took`; `None` for no key.
    pub fn of(took: &[Duration]) -> Option<Summary> {
        let mut sorted = took.to_vec();
        sorted.sort();
        let rank = |percent: usize| sorted[(percent * sorted.len()).div_ceil(100).clamp(1, sorted.len()) - 1];
        let max = *sorted.last()?;
        Some(Summary { keys: sorted.len(), p50: rank(50), p95: rank(95), p99: rank(99), max })
    }
}

impl std::fmt::Display for Summary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        write!(
            f,
            "{} keys: p50 {:.1} ms, p95 {:.1} ms, p99 {:.1} ms, max {:.1} ms",
            self.keys,
            ms(self.p50),
            ms(self.p95),
            ms(self.p99),
            ms(self.max)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_seed_drops_its_share_and_the_same_datagrams_each_time() {
        let link = Link { loss: 0.10, delay: Duration::ZERO, seed: 387 };
        let drops: Vec<bool> = (0..20_000).map(|n| dropped(&link, 0, n)).collect();
        let share = drops.iter().filter(|d| **d).count() as f64 / drops.len() as f64;
        assert!((0.09..0.11).contains(&share), "{share}");
        assert_eq!(drops, (0..20_000).map(|n| dropped(&link, 0, n)).collect::<Vec<_>>());
        let other = (0..20_000).map(|n| dropped(&link, 1, n)).collect::<Vec<_>>();
        assert_ne!(drops, other, "the two directions drop the same datagrams");
        let none = Link { loss: 0.0, ..link };
        assert!((0..1000).all(|n| !dropped(&none, 0, n)));
    }

    #[test]
    fn the_percentiles_are_of_the_nearest_rank() {
        let took: Vec<Duration> = (1..=100).rev().map(Duration::from_millis).collect();
        let summary = Summary::of(&took).expect("a summary");
        assert_eq!(summary.keys, 100);
        assert_eq!(summary.p50, Duration::from_millis(50));
        assert_eq!(summary.p95, Duration::from_millis(95));
        assert_eq!(summary.p99, Duration::from_millis(99));
        assert_eq!(summary.max, Duration::from_millis(100));
        assert_eq!(Summary::of(&[]), None);
        let one = Summary::of(&[Duration::from_millis(7)]).expect("a summary");
        assert_eq!(
            (one.p50, one.p95, one.max),
            (Duration::from_millis(7), Duration::from_millis(7), Duration::from_millis(7))
        );
    }
}
