//! The datagrams of a dial with no way out (`quic`, `udp`): a UDP socket of
//! the system, connected to its one peer. The host gives the ICMP errors of
//! the peer (a closed port, no route) only to the calls of a connected
//! socket. The first such error ends the dial at once, not at the limit of
//! its handshake.

use std::future::Future;
use std::io::{self, IoSliceMut};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use pod_core::Target;
use pod_core::datagrams::{Datagrams, RecvMeta, SystemDatagrams, Transmit};
use tokio::io::Interest;
use tokio::net::UdpSocket;
use tokio::sync::Notify;

use crate::carrier::CarrierError;

/// The first error of the peer that a call of the socket gave.
#[derive(Debug, Default)]
struct Fault {
    first: Mutex<Option<(io::ErrorKind, Option<i32>)>>,
    told: Notify,
}

impl Fault {
    fn keep(&self, e: &io::Error) {
        let mut first = self.first.lock().unwrap_or_else(|e| e.into_inner());
        if first.is_none() {
            *first = Some((e.kind(), e.raw_os_error()));
            self.told.notify_waiters();
        }
    }

    fn get(&self) -> Option<io::Error> {
        let first = *self.first.lock().unwrap_or_else(|e| e.into_inner());
        first.map(|(kind, raw)| raw.map_or_else(|| io::Error::from(kind), io::Error::from_raw_os_error))
    }

    /// The first error of the peer that a call of the transport got.
    async fn wait(&self) -> io::Error {
        loop {
            let mut told = pin!(self.told.notified());
            told.as_mut().enable();
            if let Some(e) = self.get() {
                return e;
            }
            told.await;
        }
    }
}

/// An error that tells that the peer cannot be reached: the dial ends.
fn of_the_peer(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::ConnectionRefused | io::ErrorKind::NetworkUnreachable | io::ErrorKind::HostUnreachable
    )
}

/// A connected socket. An error of the peer goes to its [`Fault`], and the
/// datagram is lost: the transport above (KCP, QUIC) does not stop on an
/// error of a send or a receive.
#[derive(Debug)]
pub(crate) struct Reach {
    inner: SystemDatagrams,
    fault: Fault,
}

impl Reach {
    /// The first error of the peer: from a call of the transport, or from
    /// the socket as soon as the host has it. A receive that waits is not
    /// woken by an error, and QUIC sends again only after its probe time.
    async fn refused(&self) -> io::Error {
        let socket = self.inner.socket();
        let pending = socket.async_io(Interest::ERROR, || match socket.take_error() {
            Ok(Some(e)) if of_the_peer(&e) => Ok(e),
            _ => Err(io::ErrorKind::WouldBlock.into()),
        });
        tokio::select! {
            e = self.fault.wait() => e,
            e = pending => {
                let e = e.unwrap_or_else(|e| e);
                self.fault.keep(&e);
                e
            }
        }
    }
}

impl Datagrams for Reach {
    fn poll_writable(&self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.inner.poll_writable(cx)
    }

    fn try_send(&self, transmit: &Transmit<'_>) -> io::Result<()> {
        match self.inner.try_send(transmit) {
            Err(e) if of_the_peer(&e) => {
                self.fault.keep(&e);
                Ok(())
            }
            other => other,
        }
    }

    fn poll_recv(
        &self,
        cx: &mut Context<'_>,
        bufs: &mut [IoSliceMut<'_>],
        meta: &mut [RecvMeta],
    ) -> Poll<io::Result<usize>> {
        // The host clears the error when it gives it: the next call waits
        // for a datagram again.
        loop {
            match self.inner.poll_recv(cx, bufs, meta) {
                Poll::Ready(Err(e)) if of_the_peer(&e) => self.fault.keep(&e),
                other => return other,
            }
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.inner.local_addr()
    }
}

/// A socket of the family of `peer`, connected to it.
pub(crate) async fn connect(peer: SocketAddr) -> io::Result<Arc<Reach>> {
    let any: SocketAddr = match peer {
        SocketAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
        SocketAddr::V6(_) => (Ipv6Addr::UNSPECIFIED, 0).into(),
    };
    let socket = UdpSocket::bind(any).await?;
    socket.connect(peer).await?;
    Ok(Arc::new(Reach { inner: SystemDatagrams::new(socket), fault: Fault::default() }))
}

/// `dial`, ended by the first error of the peer of `reach`: the error of
/// its errno (a refused port is `NotFound`, as on the tcp carrier).
pub(crate) async fn race<T>(
    carrier: &'static str,
    target: &Target,
    reach: Option<&Reach>,
    dial: impl Future<Output = Result<T, CarrierError>>,
) -> Result<T, CarrierError> {
    let Some(reach) = reach else { return dial.await };
    tokio::select! {
        done = dial => done,
        e = reach.refused() => Err(CarrierError::io(carrier, format!("the dial of {target}"), e)),
    }
}
