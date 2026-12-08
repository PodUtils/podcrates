//! The datagrams of a dial with no way out (`quic`, `udp`): a UDP socket of
//! the system, connected to its one peer. The host gives the ICMP errors of
//! the peer (a closed port, no route) only to the calls of a connected
//! socket. The first such error ends the dial at once, not at the limit of
//! its handshake.
//!
//! A send to the peer uses `send(2)` with no address: a BSD host (macOS)
//! refuses `sendto(2)` with an address on a connected socket (`EISCONN`).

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
    /// Keep `e` when it is an error of the peer; else tell the caller.
    fn keep(&self, e: &io::Error) -> bool {
        let Some(fault) = of_the_peer(e, cfg!(windows)) else { return false };
        let mut first = self.first.lock().unwrap_or_else(|e| e.into_inner());
        if first.is_none() {
            *first = Some(fault);
            self.told.notify_waiters();
        }
        true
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

/// The kind and errno of an error that tells that the peer cannot be
/// reached (the dial ends), or `None`. Windows gives the ICMP port
/// unreachable of a UDP socket as `WSAECONNRESET` on the next call
/// (`SIO_UDP_CONNRESET` is on): that is the refusal of the port.
fn of_the_peer(e: &io::Error, windows: bool) -> Option<(io::ErrorKind, Option<i32>)> {
    match e.kind() {
        io::ErrorKind::ConnectionRefused | io::ErrorKind::NetworkUnreachable | io::ErrorKind::HostUnreachable => {
            Some((e.kind(), e.raw_os_error()))
        }
        io::ErrorKind::ConnectionReset if windows => Some((io::ErrorKind::ConnectionRefused, None)),
        _ => None,
    }
}

/// A connected socket. An error of the peer goes to its [`Fault`], and the
/// datagram is lost: the transport above (KCP, QUIC) does not stop on an
/// error of a send or a receive.
#[derive(Debug)]
pub(crate) struct Reach {
    inner: SystemDatagrams,
    peer: SocketAddr,
    fault: Fault,
}

impl Reach {
    /// The first error of the peer: from a call of the transport, or from
    /// the socket as soon as the host has it. A receive that waits is not
    /// woken by an error, and QUIC sends again only after its probe time.
    async fn refused(&self) -> io::Error {
        let socket = self.inner.socket();
        let pending = socket.async_io(Interest::ERROR, || match socket.take_error() {
            Ok(Some(e)) if self.fault.keep(&e) => Ok(()),
            _ => Err(io::ErrorKind::WouldBlock.into()),
        });
        tokio::select! {
            e = self.fault.wait() => e,
            r = pending => match r {
                Ok(()) => self.fault.wait().await,
                Err(e) => e,
            },
        }
    }
}

impl Reach {
    /// Send to the peer with no address (each segment as one datagram).
    /// A transmit to another address keeps `sendto(2)`.
    fn send(&self, t: &Transmit<'_>) -> io::Result<()> {
        if t.destination != self.peer {
            return self.inner.try_send(t);
        }
        let size = t.segment_size.filter(|s| *s > 0).unwrap_or(t.contents.len().max(1));
        for chunk in t.contents.chunks(size) {
            self.inner.socket().try_send(chunk)?;
        }
        Ok(())
    }
}

impl Datagrams for Reach {
    fn poll_writable(&self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.inner.poll_writable(cx)
    }

    fn try_send(&self, transmit: &Transmit<'_>) -> io::Result<()> {
        match self.send(transmit) {
            Err(e) if self.fault.keep(&e) => Ok(()),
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
                Poll::Ready(Err(e)) if self.fault.keep(&e) => {}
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
    Ok(Arc::new(Reach { inner: SystemDatagrams::new(socket), peer, fault: Fault::default() }))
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

#[cfg(test)]
mod tests {
    use std::future::poll_fn;

    use super::*;

    /// A BSD host refuses `sendto(2)` with an address on a connected
    /// socket: the transmits of KCP and QUIC to the peer must go out.
    #[tokio::test]
    async fn a_connected_socket_sends_the_segments_of_a_transmit_to_its_peer() {
        pod_testkit::need_loopback!();
        let far = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let peer = far.local_addr().unwrap();
        let reach = connect(peer).await.unwrap();
        let t = Transmit { destination: peer, contents: b"aaabbbc", segment_size: Some(3), src_ip: None };
        poll_fn(|cx| reach.poll_writable(cx)).await.unwrap();
        reach.try_send(&t).unwrap();
        assert!(reach.fault.get().is_none(), "the send failed: {:?}", reach.fault.get());
        let mut got = Vec::new();
        for _ in 0..3 {
            let mut buf = [0u8; 16];
            let (n, from) = far.recv_from(&mut buf).await.unwrap();
            assert_eq!(from.port(), reach.local_addr().unwrap().port());
            got.push(buf[..n].to_vec());
        }
        assert_eq!(got, [b"aaa".to_vec(), b"bbb".to_vec(), b"c".to_vec()]);
        let own = SocketAddr::from((Ipv4Addr::LOCALHOST, reach.local_addr().unwrap().port()));
        far.send_to(b"back", own).await.unwrap();
        let (n, from) = pod_core::datagrams::recv_from(&*reach, &mut [0u8; 16]).await.unwrap();
        assert_eq!((n, from), (4, peer));
    }

    /// Windows gives the refusal of a UDP port as a reset: the dial ends
    /// with the refusal of the port there, and only there.
    #[test]
    fn a_reset_of_a_udp_socket_on_windows_is_the_refusal_of_the_port() {
        let reset = io::Error::from(io::ErrorKind::ConnectionReset);
        assert_eq!(of_the_peer(&reset, false), None);
        assert_eq!(of_the_peer(&reset, true), Some((io::ErrorKind::ConnectionRefused, None)));
        let refused = io::Error::from(io::ErrorKind::ConnectionRefused);
        assert_eq!(of_the_peer(&refused, false), Some((io::ErrorKind::ConnectionRefused, None)));
        let fault = Fault::default();
        assert!(!fault.keep(&io::Error::from(io::ErrorKind::TimedOut)));
        assert_eq!(fault.keep(&reset), cfg!(windows));
        *fault.first.lock().unwrap() = of_the_peer(&reset, true);
        let e = CarrierError::io("udp", "the dial of a peer", fault.get().unwrap());
        assert_eq!(e.kind, crate::CarrierErrorKind::NotFound, "{e}");
        assert!(e.to_string().contains("refused"), "{e}");
    }
}
