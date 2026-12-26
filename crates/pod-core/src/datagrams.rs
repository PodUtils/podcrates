//! Datagrams through a way out: the system socket, WARP, UDP in a stream of
//! the relay. The shape is that of the `AsyncUdpSocket` of quinn and noq
//! (several transmits for each send, several buffers for each receive, the
//! source and the destination of each datagram), so that `pod-quic` can run
//! QUIC over any implementation.

use std::fmt;
use std::future::poll_fn;
use std::io::{self, IoSliceMut};
use std::net::{IpAddr, SocketAddr};
use std::task::{Context, Poll};

use tokio::io::ReadBuf;
use tokio::net::UdpSocket;

/// One datagram to send, or several of `segment_size` bytes each.
#[derive(Clone, Copy, Debug)]
pub struct Transmit<'a> {
    pub destination: SocketAddr,
    pub contents: &'a [u8],
    /// With `Some(n)`, `contents` is several datagrams of `n` bytes each
    /// (the last can be shorter).
    pub segment_size: Option<usize>,
    /// The source address, when the way has more than one.
    pub src_ip: Option<IpAddr>,
}

/// What [`Datagrams::poll_recv`] wrote into one buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RecvMeta {
    /// The sender.
    pub addr: SocketAddr,
    /// The bytes written into the buffer.
    pub len: usize,
    /// The size of each datagram in the buffer (`len` for one datagram).
    pub stride: usize,
    /// The local address that the datagram came to, when known.
    pub dst_ip: Option<IpAddr>,
}

/// A source and a sink of datagrams.
pub trait Datagrams: Send + Sync + fmt::Debug {
    /// Ready when [`Datagrams::try_send`] can take a transmit.
    fn poll_writable(&self, cx: &mut Context<'_>) -> Poll<io::Result<()>>;

    /// Send one transmit, or fail with `WouldBlock`.
    fn try_send(&self, transmit: &Transmit<'_>) -> io::Result<()>;

    /// Receive into `bufs`, one datagram (or one batch) for each buffer;
    /// the count of buffers written.
    fn poll_recv(
        &self,
        cx: &mut Context<'_>,
        bufs: &mut [IoSliceMut<'_>],
        meta: &mut [RecvMeta],
    ) -> Poll<io::Result<usize>>;

    fn local_addr(&self) -> io::Result<SocketAddr>;

    /// The most segments of one transmit (1 with no GSO).
    fn max_transmit_segments(&self) -> usize {
        1
    }

    /// The most datagrams of one receive buffer (1 with no GRO).
    fn max_receive_segments(&self) -> usize {
        1
    }

    /// True when a datagram can be fragmented on its way.
    fn may_fragment(&self) -> bool {
        true
    }
}

/// Send `buf` to `to`, and wait while the way is full.
pub async fn send_to(d: &dyn Datagrams, buf: &[u8], to: SocketAddr) -> io::Result<()> {
    let t = Transmit { destination: to, contents: buf, segment_size: None, src_ip: None };
    loop {
        poll_fn(|cx| d.poll_writable(cx)).await?;
        match d.try_send(&t) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
            other => return other,
        }
    }
}

/// Receive one datagram into `buf`: its length and its sender.
pub async fn recv_from(d: &dyn Datagrams, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
    let blank = RecvMeta { addr: SocketAddr::from(([0, 0, 0, 0], 0)), len: 0, stride: 0, dst_ip: None };
    let mut meta = [blank];
    poll_fn(|cx| {
        let mut bufs = [IoSliceMut::new(&mut buf[..])];
        d.poll_recv(cx, &mut bufs, &mut meta)
    })
    .await?;
    Ok((meta[0].len, meta[0].addr))
}

/// Receive one datagram of a socket of the system into `buf`: its length and
/// its sender. For a server with many peers: the error that one peer caused
/// ([`of_one_datagram`]) does not end its loop.
pub async fn recv_from_socket(socket: &UdpSocket, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
    loop {
        match socket.recv_from(buf).await {
            Err(e) if of_one_datagram(&e, || socket.peer_addr().is_ok()) => {}
            other => return other,
        }
    }
}

/// True for an error of a receive that tells of one datagram, not of the
/// socket: the next receive gives the next datagram. Only Windows gives them:
///
/// * `WSAECONNRESET`: a datagram that this socket sent before came to a
///   closed port. A connected socket keeps the error: its caller learns by
///   it that its one peer refuses, as by `ECONNREFUSED` on a Unix system.
/// * `WSAENETRESET`: the time to live of a datagram sent before ended.
/// * `WSAEMSGSIZE`: the datagram is larger than the buffer. A Unix system
///   gives its first bytes.
///
/// `SIO_UDP_CONNRESET` stops only the first one, and only on a socket that
/// this crate binds, so each receive asks here.
pub fn of_one_datagram(e: &io::Error, connected: impl FnOnce() -> bool) -> bool {
    of_one_datagram_on(e, connected, cfg!(windows))
}

/// [`of_one_datagram`] on Windows (`windows`) or on another system.
fn of_one_datagram_on(e: &io::Error, connected: impl FnOnce() -> bool, windows: bool) -> bool {
    const WSAEMSGSIZE: i32 = 10040;
    const WSAENETRESET: i32 = 10052;
    windows
        && (matches!(e.raw_os_error(), Some(WSAEMSGSIZE | WSAENETRESET))
            || (e.kind() == io::ErrorKind::ConnectionReset && !connected()))
}

/// The UDP socket of the system.
#[derive(Debug)]
pub struct SystemDatagrams {
    socket: UdpSocket,
}

impl SystemDatagrams {
    pub fn new(socket: UdpSocket) -> SystemDatagrams {
        SystemDatagrams { socket }
    }

    /// A socket bound to `addr` (`0.0.0.0:0` for any port), with the carrier
    /// mark of the process ([`crate::sockmark`]).
    pub async fn bind(addr: SocketAddr) -> io::Result<SystemDatagrams> {
        let socket = UdpSocket::bind(addr).await?;
        crate::sockmark::apply(&socket)?;
        Ok(SystemDatagrams { socket })
    }

    pub fn socket(&self) -> &UdpSocket {
        &self.socket
    }
}

impl Datagrams for SystemDatagrams {
    fn poll_writable(&self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.socket.poll_send_ready(cx)
    }

    fn try_send(&self, t: &Transmit<'_>) -> io::Result<()> {
        let size = t.segment_size.filter(|s| *s > 0).unwrap_or(t.contents.len().max(1));
        for chunk in t.contents.chunks(size) {
            self.socket.try_send_to(chunk, t.destination)?;
        }
        Ok(())
    }

    fn poll_recv(
        &self,
        cx: &mut Context<'_>,
        bufs: &mut [IoSliceMut<'_>],
        meta: &mut [RecvMeta],
    ) -> Poll<io::Result<usize>> {
        let (Some(buf), Some(m)) = (bufs.first_mut(), meta.first_mut()) else {
            return Poll::Ready(Ok(0));
        };
        loop {
            let mut read = ReadBuf::new(buf);
            match self.socket.poll_recv_from(cx, &mut read) {
                Poll::Ready(Ok(addr)) => {
                    let len = read.filled().len();
                    *m = RecvMeta { addr, len, stride: len, dst_ip: None };
                    return Poll::Ready(Ok(1));
                }
                Poll::Ready(Err(e)) if of_one_datagram(&e, || self.socket.peer_addr().is_ok()) => {}
                Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                Poll::Pending => return Poll::Pending,
            }
        }
    }

    fn local_addr(&self) -> io::Result<SocketAddr> {
        self.socket.local_addr()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_system_socket_carries_a_datagram_and_its_sender() {
        pod_testkit::need_loopback!();
        let a = SystemDatagrams::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
        let b = SystemDatagrams::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
        send_to(&a, b"one", b.local_addr().unwrap()).await.unwrap();
        let mut buf = [0u8; 16];
        let (n, from) = recv_from(&b, &mut buf).await.unwrap();
        assert_eq!(&buf[..n], b"one");
        assert_eq!(from, a.local_addr().unwrap());
    }

    /// A server that answers a peer whose port is closed, or that gets a
    /// datagram larger than its buffer, still gives the next datagram.
    /// Windows fails one receive for each of them.
    #[tokio::test]
    async fn a_closed_port_or_a_large_datagram_does_not_end_the_receives() {
        pod_testkit::need_loopback!();
        let limit = std::time::Duration::from_secs(10);
        let any: SocketAddr = "127.0.0.1:0".parse().unwrap();
        let server = SystemDatagrams::bind(any).await.unwrap();
        let at = server.local_addr().unwrap();
        let peer = UdpSocket::bind(any).await.unwrap();
        for through_the_trait in [true, false] {
            let gone = UdpSocket::bind(any).await.unwrap().local_addr().unwrap();
            server.socket().send_to(b"answer", gone).await.unwrap();
            peer.send_to(&[7; 64], at).await.unwrap();
            peer.send_to(b"next", at).await.unwrap();
            let mut buf = [0u8; 16];
            loop {
                let got = async {
                    match through_the_trait {
                        true => recv_from(&server, &mut buf).await,
                        false => recv_from_socket(server.socket(), &mut buf).await,
                    }
                };
                let (n, from) = tokio::time::timeout(limit, got).await.expect("a datagram").expect("no error");
                assert_eq!(from, peer.local_addr().unwrap());
                // A Unix system gives the first bytes of the large one.
                if &buf[..n] == b"next" {
                    break;
                }
                assert_eq!(&buf[..n], [7; 16]);
            }
        }
    }

    /// The caller of a connected socket learns that its peer refuses.
    #[test]
    fn a_reset_of_a_connected_socket_stays_an_error() {
        let reset = io::Error::from(io::ErrorKind::ConnectionReset);
        assert!(!of_one_datagram_on(&reset, || true, true));
        assert!(of_one_datagram_on(&reset, || false, true));
        assert!(!of_one_datagram_on(&reset, || false, false), "another system keeps the error");
        for lost in [10040, 10052] {
            assert!(of_one_datagram_on(&io::Error::from_raw_os_error(lost), || true, true), "{lost}");
        }
        // WSAENOTSOCK and WSAENETDOWN: the socket is dead, and its loop ends.
        for dead in [10038, 10050] {
            assert!(!of_one_datagram_on(&io::Error::from_raw_os_error(dead), || false, true), "{dead}");
        }
    }

    #[tokio::test]
    async fn a_transmit_of_segments_arrives_as_several_datagrams() {
        pod_testkit::need_loopback!();
        let a = SystemDatagrams::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
        let b = SystemDatagrams::bind("127.0.0.1:0".parse().unwrap()).await.unwrap();
        let t = Transmit {
            destination: b.local_addr().unwrap(),
            contents: b"aaabbbc",
            segment_size: Some(3),
            src_ip: None,
        };
        poll_fn(|cx| a.poll_writable(cx)).await.unwrap();
        a.try_send(&t).unwrap();
        let mut got = Vec::new();
        for _ in 0..3 {
            let mut buf = [0u8; 16];
            let (n, _) = recv_from(&b, &mut buf).await.unwrap();
            got.push(buf[..n].to_vec());
        }
        assert_eq!(got, [b"aaa".to_vec(), b"bbb".to_vec(), b"c".to_vec()]);
    }
}
