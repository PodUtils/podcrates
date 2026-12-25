//! The dialer's side of the DNS carrier: a [`crate::datagram::Datagrams`]
//! that sends each datagram up in the labels of a query name and takes each
//! datagram down from the TXT records of the answer. A driver task starts a
//! query for each datagram, at the rate and the count in flight of
//! [`DnsSettings`]; when the ARQ has nothing to send, it polls, so the
//! listener can send its bytes down. With [`DnsSettings::hold`], the
//! listener holds a poll until it has bytes down, and the wait for the next
//! poll starts at the answer of the last poll. Over UDP, a reader task
//! matches each answer to its query by the DNS ID; over DNS over HTTPS
//! (`dns::doh`), each GET gives the answer of its query.

use std::collections::HashMap;
use std::io;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pod_core::Datagrams as AddressedDatagrams;
use pod_dns::txt;
use tokio::sync::{Mutex as AsyncMutex, mpsc, oneshot};
use tokio::time::{Instant, sleep, sleep_until, timeout};

use super::doh::Https;
use super::settings::DnsSettings;
use super::wire;
use crate::datagram::{DatagramFuture, Datagrams};

/// The largest answer that the reader takes.
const MAX_ANSWER: usize = 1 << 16;

/// The waiters for an answer, by DNS ID.
type Pending = Arc<Mutex<HashMap<u16, oneshot::Sender<Vec<u8>>>>>;

/// The dialer's datagram carrier over DNS.
pub(super) struct DnsClient {
    mtu: usize,
    up: mpsc::Sender<Vec<u8>>,
    down: AsyncMutex<mpsc::Receiver<Vec<u8>>>,
    /// Its drop ends the reader task.
    _stop: oneshot::Sender<()>,
}

/// Where the queries of a dialer go.
pub(super) enum Path {
    /// The UDP socket, toward the server.
    Udp(Arc<dyn AddressedDatagrams>, SocketAddr),
    /// DNS over HTTPS.
    Https(Box<Https>),
}

/// Where the queries go, with the waiters of the answers over UDP.
enum Route {
    Udp { socket: Arc<dyn AddressedDatagrams>, server: SocketAddr, pending: Pending },
    Https(Box<Https>),
}

impl DnsClient {
    /// Start the carrier over `path`, under `zone`, with the session id
    /// `session`.
    pub(super) fn new(path: Path, zone: String, session: u32, settings: DnsSettings) -> Result<DnsClient, String> {
        let mtu = wire::payload_mtu(&zone)?;
        let (up_tx, up_rx) = mpsc::channel(settings.depth);
        let (down_tx, down_rx) = mpsc::channel(settings.depth);
        let (stop_tx, stop_rx) = oneshot::channel();
        let route = match path {
            Path::Udp(socket, server) => {
                let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
                tokio::spawn(read(socket.clone(), pending.clone(), stop_rx));
                Route::Udp { socket, server, pending }
            }
            Path::Https(https) => Route::Https(https),
        };
        tokio::spawn(drive(Driver { route, zone, session, settings }, up_rx, down_tx));
        Ok(DnsClient { mtu, up: up_tx, down: AsyncMutex::new(down_rx), _stop: stop_tx })
    }
}

impl Datagrams for DnsClient {
    fn mtu(&self) -> usize {
        self.mtu
    }

    fn send<'a>(&'a self, datagram: &'a [u8]) -> DatagramFuture<'a, ()> {
        Box::pin(async move {
            // A full queue loses the datagram, as a lossy carrier does.
            let _ = self.up.try_send(datagram.to_vec());
            Ok(())
        })
    }

    fn recv(&self) -> DatagramFuture<'_, Vec<u8>> {
        Box::pin(async move {
            let mut down = self.down.lock().await;
            match down.recv().await {
                Some(datagram) => Ok(datagram),
                // The driver ended: no datagram comes again.
                None => std::future::pending().await,
            }
        })
    }
}

impl std::fmt::Debug for DnsClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DnsClient").field("mtu", &self.mtu).finish_non_exhaustive()
    }
}

/// What the driver and its queries share.
struct Driver {
    route: Route,
    zone: String,
    session: u32,
    settings: DnsSettings,
}

/// Read the socket and give each answer to the query that waits for its ID.
async fn read(socket: Arc<dyn AddressedDatagrams>, pending: Pending, mut stop: oneshot::Receiver<()>) {
    let mut buf = vec![0u8; MAX_ANSWER];
    loop {
        tokio::select! {
            _ = &mut stop => return,
            got = pod_core::datagrams::recv_from(&*socket, &mut buf) => {
                let n = match got {
                    Ok((n, _)) => n,
                    Err(e) => {
                        tracing::warn!(error = %pod_core::text::io_words(&e), "a dns link gets no more answers: its socket failed");
                        return;
                    }
                };
                if n < 2 {
                    continue;
                }
                let id = u16::from_be_bytes([buf[0], buf[1]]);
                let waiter = pending.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
                if let Some(waiter) = waiter {
                    let _ = waiter.send(buf[..n].to_vec());
                }
            }
        }
    }
}

/// Wait for the answer of the last poll `last`, when one is out, then for
/// `idle`.
async fn idle_wait(last: &mut Option<oneshot::Receiver<()>>, idle: Duration) {
    if let Some(answered) = last.as_mut() {
        let _ = answered.await;
        *last = None;
    }
    sleep(idle).await;
}

/// Start a query for each datagram up, or a poll when none waits.
async fn drive(driver: Driver, mut up: mpsc::Receiver<Vec<u8>>, down: mpsc::Sender<Vec<u8>>) {
    let limit = Arc::new(tokio::sync::Semaphore::new(driver.settings.in_flight));
    let period = driver.settings.period();
    let held = !driver.settings.hold.is_zero();
    let driver = Arc::new(driver);
    let mut next_at = Instant::now();
    let mut counter = 0u32;
    let mut idle = driver.settings.poll_min;
    // The answer of the last poll, when the listener can hold it.
    let mut last = None;
    loop {
        sleep_until(next_at).await;
        let Ok(permit) = limit.clone().acquire_owned().await else { return };
        // A resolver of DNS over HTTPS that asked for fewer queries: after the
        // permit, so that the answer of the query before it counts.
        if let Route::Https(https) = &driver.route {
            https.paused().await;
        }
        next_at = Instant::now() + period;
        let payload = tokio::select! {
            d = up.recv() => match d {
                Some(d) => {
                    idle = driver.settings.poll_min;
                    d
                }
                None => return,
            },
            () = idle_wait(&mut last, idle) => {
                idle = (idle * 2).min(driver.settings.poll_max);
                Vec::new()
            }
        };
        // Its drop at the end of the query tells the driver that the poll
        // has its answer.
        let answered = (held && payload.is_empty()).then(|| {
            let (tx, rx) = oneshot::channel::<()>();
            last = Some(rx);
            tx
        });
        counter = counter.wrapping_add(1);
        let (driver, down) = (driver.clone(), down.clone());
        tokio::spawn(async move {
            let (_permit, _answered) = (permit, answered);
            if let Ok(datagrams) = query(&driver, counter, &payload).await {
                for d in datagrams {
                    if down.send(d).await.is_err() {
                        return;
                    }
                }
            }
        });
    }
}

/// One query of `payload`, and the datagrams of its answer. A failure or a
/// time out is no datagram: the ARQ sends the frame again.
async fn query(driver: &Driver, counter: u32, payload: &[u8]) -> io::Result<Vec<Vec<u8>>> {
    // The ID 0 over HTTPS (RFC 8484, section 4.1): each GET has its own
    // answer.
    let id = if matches!(driver.route, Route::Https(_)) { 0 } else { counter as u16 };
    let name = wire::encode_query(&driver.zone, driver.session, counter, payload)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let message = txt::query(id, &name, txt::TXT, Some(driver.settings.answer))
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    let wait = driver.settings.query_timeout;
    let answer = match &driver.route {
        Route::Udp { socket, server, pending } => ask_udp(socket, *server, pending, id, &message, wait).await,
        Route::Https(https) => timeout(wait, https.ask(&message)).await.ok().flatten(),
    };
    let Some(message) = answer else { return Ok(Vec::new()) };
    Ok(datagrams(&message, id, &name))
}

/// The answer of the query `message` of the ID `id` over UDP, within `wait`.
async fn ask_udp(
    socket: &Arc<dyn AddressedDatagrams>,
    server: SocketAddr,
    pending: &Pending,
    id: u16,
    message: &[u8],
    wait: Duration,
) -> Option<Vec<u8>> {
    let (tx, rx) = oneshot::channel();
    pending.lock().unwrap_or_else(PoisonError::into_inner).insert(id, tx);
    let answer = async {
        pod_core::datagrams::send_to(&**socket, message, server).await?;
        rx.await.map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))
    };
    let result = timeout(wait, answer).await;
    // Remove a waiter that timed out or failed.
    pending.lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
    result.ok()?.ok()
}

/// The datagrams down in the answer `message` to the query `id` for `name`.
/// A cut answer (the TC bit) gives the whole records before the cut, and no
/// query goes again: the ARQ sends the lost datagrams again (call C292). A
/// foreign or bad answer gives none.
fn datagrams(message: &[u8], id: u16, name: &str) -> Vec<Vec<u8>> {
    txt::read(message, id, name, txt::TXT).map(|answer| answer.txt()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cut answer gives each whole record before the cut; a cut answer
    /// with no record gives none.
    #[test]
    fn a_cut_answer_gives_its_whole_records() {
        let name = "abc.l.test";
        let records: &[&[u8]] = &[b"one", b"two", &[7u8; 100]];
        let mut msg = txt::answer(9, name, txt::TXT, records, None).unwrap();
        assert_eq!(datagrams(&msg, 9, name).len(), 3);
        // The TC bit, and the last record cut in its data.
        msg[2] |= 0x02;
        msg.truncate(msg.len() - 50);
        assert_eq!(datagrams(&msg, 9, name), vec![b"one".to_vec(), b"two".to_vec()]);
        let mut empty = txt::answer(9, name, txt::TXT, &[], None).unwrap();
        empty[2] |= 0x02;
        assert!(datagrams(&empty, 9, name).is_empty());
        assert!(datagrams(&msg, 8, name).is_empty(), "another ID");
    }
}
