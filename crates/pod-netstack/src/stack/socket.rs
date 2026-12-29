use super::*;

// The handles of the app: each talks to the reactor by channels, and kicks
// it after each command.

#[derive(Debug)]
pub(super) enum AppEvent {
    /// The handshake ended (sent once, before or after the first data).
    Connected,
    Data(Vec<u8>),
    Eof,
    Failed(Ended),
}

/// The error that ends a connection for the app: a reset, or the TCP
/// timeout.
#[derive(Clone, Debug)]
pub(super) struct Ended {
    pub(super) kind: io::ErrorKind,
    pub(super) text: String,
}

impl Ended {
    pub(super) fn reset(text: impl Into<String>) -> Self {
        Self { kind: io::ErrorKind::ConnectionReset, text: text.into() }
    }

    pub(super) fn error(self) -> io::Error {
        io::Error::new(self.kind, self.text)
    }
}

/// A TCP connection of the stack, with [`AsyncRead`] and [`AsyncWrite`].
pub struct TcpStream {
    pub(super) id: u32,
    pub(super) local: SocketAddr,
    pub(super) remote: SocketAddr,
    pub(super) read_rx: mpsc::Receiver<AppEvent>,
    pub(super) write_tx: mpsc::Sender<Vec<u8>>,
    pub(super) write_waker: Arc<AtomicWaker>,
    /// What this stream holds and asks for; shared with the reactor.
    pub(super) held: Arc<Held>,
    pub(super) kick: Arc<Notify>,
    pub(super) read_buf: Vec<u8>,
    pub(super) read_pos: usize,
    /// The end that a read found behind its bytes: the next read gives it.
    pub(super) next: Option<AppEvent>,
    pub(super) buffers: Buffers,
    pub(super) eof: bool,
    pub(super) nodelay: bool,
    /// Why the stack ended the connection: a closed channel with a cause is
    /// a reset, not a clean end.
    pub(super) cause: Cause,
    /// How the connection ended ([`TcpStream::closed`]).
    pub(super) ending: Arc<Latch<Closed>>,
}

impl std::fmt::Debug for TcpStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TcpStream")
            .field("id", &self.id)
            .field("local", &self.local)
            .field("remote", &self.remote)
            .field("eof", &self.eof)
            .finish()
    }
}

impl TcpStream {
    /// Wait for the handshake of a connection that this stack opened. A
    /// refusal (a reset, or the end before the handshake) is an error of
    /// kind `ConnectionRefused` or `ConnectionReset`; so is the end of the
    /// connection by the stack ([`NetStack::reset_all`], the stop of the
    /// reactor), with its cause. No answer in [`StackConfig::tcp_timeout`]
    /// is `TimedOut`. Data that comes first stays for the next read.
    pub async fn established(&mut self) -> io::Result<()> {
        if self.eof {
            return Err(io::Error::from(io::ErrorKind::ConnectionRefused));
        }
        if self.read_pos < self.read_buf.len() {
            return Ok(());
        }
        let event = match self.next.take() {
            Some(event) => Some(event),
            None => self.read_rx.recv().await,
        };
        self.made_room();
        match event {
            Some(AppEvent::Connected) => Ok(()),
            Some(AppEvent::Data(data)) => {
                self.read_buf = data;
                self.read_pos = 0;
                Ok(())
            }
            Some(AppEvent::Eof) | None => {
                self.eof = true;
                Err(ended(&self.cause, io::Error::new(io::ErrorKind::ConnectionRefused, "the connection was refused")))
            }
            Some(AppEvent::Failed(ended)) => Err(ended.error()),
        }
    }

    pub fn id(&self) -> u32 {
        self.id
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.local
    }

    pub fn peer_addr(&self) -> SocketAddr {
        self.remote
    }

    /// Set `TCP_NODELAY`: the reactor turns the Nagle algorithm of the
    /// smoltcp socket off (true) or on (false).
    pub fn set_nodelay(&mut self, enabled: bool) {
        self.nodelay = enabled;
        self.held.ask_nodelay(enabled);
        self.kick.notify_one();
    }

    pub fn nodelay(&self) -> bool {
        self.nodelay
    }

    /// Close the write side (a FIN after the queued data). The read side
    /// stays open. A write after it is `BrokenPipe`.
    pub fn shutdown(&self) {
        self.held.shut.store(true, Ordering::Relaxed);
        self.held.ask(ASK_CLOSE);
        self.kick.notify_one();
    }

    /// Close the connection gracefully, with no wait: the stack sends each
    /// queued byte, then the FIN, and frees the socket at the end. The bytes
    /// that come in after it are discarded. A peer that makes no progress
    /// for `StackConfig::linger` gets a RST. The same as a drop.
    pub fn close(self) {}

    /// Abort the connection (a RST). The bytes that wait are lost:
    /// [`TcpStream::reset_when_sent`] sends them first.
    pub fn abort(&self) {
        self.ending.set(Closed::Done);
        self.held.ask(ASK_ABORT);
        self.kick.notify_one();
    }

    /// The app took an event or copied one to its end: when the reactor found
    /// no room, kick it, so that the data kept in the socket moves now and
    /// not at the next tick.
    fn made_room(&self) {
        if self.held.stalled.take() {
            self.kick.notify_one();
        }
    }

    /// Copy the kept bytes into `buf`. True when it copied the last one: the
    /// stream then gives the buffer back, so that an idle stream holds none.
    fn put_kept(&mut self, buf: &mut ReadBuf<'_>) -> bool {
        if self.read_buf.is_empty() {
            return false;
        }
        let n = buf.remaining().min(self.read_buf.len() - self.read_pos);
        buf.put_slice(&self.read_buf[self.read_pos..self.read_pos + n]);
        self.read_pos += n;
        if self.read_pos < self.read_buf.len() {
            return false;
        }
        self.held.release(self.read_buf.len());
        self.buffers.keep(std::mem::take(&mut self.read_buf));
        self.read_pos = 0;
        true
    }
}

impl AsyncRead for TcpStream {
    /// Fill `buf` with the bytes that are there. It waits only when it has no
    /// byte.
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = &mut *self;
        let start = buf.filled().len();
        let mut room = this.put_kept(buf);
        let mut result = Poll::Ready(Ok(()));
        while buf.remaining() > 0 && !this.eof {
            let empty = buf.filled().len() == start;
            let event = match this.next.take() {
                Some(event) => Some(event),
                None if empty => match this.read_rx.poll_recv(cx) {
                    Poll::Ready(event) => event,
                    Poll::Pending => {
                        result = Poll::Pending;
                        break;
                    }
                },
                None => match this.read_rx.try_recv() {
                    Ok(event) => Some(event),
                    Err(_) => break,
                },
            };
            room = true;
            match event {
                Some(AppEvent::Connected) => {}
                Some(AppEvent::Data(data)) => {
                    this.read_buf = data;
                    this.put_kept(buf);
                }
                // The end comes after the bytes: the next read gives it.
                Some(end) if !empty => {
                    this.next = Some(end);
                    break;
                }
                Some(AppEvent::Eof) => this.eof = true,
                Some(AppEvent::Failed(ended)) => {
                    result = Poll::Ready(Err(ended.error()));
                    break;
                }
                // The stack ended the connection with a cause: each read
                // fails with it.
                None if this.cause.get().is_some() => {
                    result = Poll::Ready(Err(ended(&this.cause, io::ErrorKind::ConnectionReset.into())));
                    break;
                }
                None => this.eof = true,
            }
        }
        if room {
            this.made_room();
        }
        result
    }
}

impl AsyncWrite for TcpStream {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        if buf.is_empty() {
            return Poll::Ready(Ok(0));
        }
        // Not left to the reactor: it closes the channel some time later, and
        // the bytes of a write before that would go nowhere.
        if self.held.shut.load(Ordering::Relaxed) {
            let error = io::Error::new(io::ErrorKind::BrokenPipe, "the write side of the TCP connection is closed");
            return Poll::Ready(Err(error));
        }
        let mut sent = self.write_tx.try_send(self.buffers.copy(buf));
        if let Err(mpsc::error::TrySendError::Full(data)) = sent {
            // The reactor empties the channel each time it serves the
            // connection, and wakes this waker: the back pressure of a write.
            // Look again after it: the reactor can empty the channel before
            // the waker is there, and it wakes no write for an empty one.
            #[cfg(test)]
            at_a_full_channel();
            self.write_waker.register(cx.waker());
            sent = self.write_tx.try_send(data);
        }
        match sent {
            Ok(()) => {
                // The reactor can wait for the link; tell it that the app has
                // data to move now, not at the next tick.
                self.kick.notify_one();
                Poll::Ready(Ok(buf.len()))
            }
            Err(mpsc::error::TrySendError::Full(data)) => {
                self.buffers.keep(data);
                Poll::Pending
            }
            Err(mpsc::error::TrySendError::Closed(_)) => Poll::Ready(Err(ended(
                &self.cause,
                io::Error::new(io::ErrorKind::BrokenPipe, "the TCP connection is closed"),
            ))),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.shutdown();
        Poll::Ready(Ok(()))
    }
}

/// A test puts the work of a reactor on another thread here: after a write
/// found the channel full, and before it waits.
#[cfg(test)]
fn at_a_full_channel() {
    if let Some(work) = AT_A_FULL_CHANNEL.take() {
        work();
    }
}

#[cfg(test)]
thread_local! {
    pub(super) static AT_A_FULL_CHANNEL: std::cell::Cell<Option<Box<dyn FnOnce()>>> = const { std::cell::Cell::new(None) };
}

impl Drop for TcpStream {
    fn drop(&mut self) {
        // A drop is a graceful close (`TcpStream::close`). The handle cannot
        // close the socket itself: the reactor holds the bytes that wait in
        // the channel from the app and in the socket. The drop of `read_rx`
        // tells the reactor that the app has gone (`move_to_app`); the
        // ask and the kick make it act now, not at its next tick.
        //
        // No abort: an abort discards the queued bytes, and a program that
        // wrote and dropped with no read loses its last bytes.
        if !self.held.resets.load(Ordering::Relaxed) {
            self.ending.set(Closed::Done);
        }
        self.shutdown();
    }
}

/// The kick of the reactor that a UDP handle holds. Its drop kicks too: the
/// reactor then sends the queued datagrams of the handle and frees its
/// socket and its port.
pub(super) struct DropKick(pub(super) Arc<Notify>);

impl DropKick {
    pub(super) fn notify(&self) {
        self.0.notify_one();
    }
}

impl Drop for DropKick {
    fn drop(&mut self) {
        self.0.notify_one();
    }
}

/// A UDP socket of the stack. Its drop sends the datagrams that it queued,
/// then frees its port.
pub struct UdpSocket {
    pub(super) id: u32,
    pub(super) local: SocketAddr,
    pub(super) recv_rx: mpsc::Receiver<Inbound>,
    pub(super) send_tx: mpsc::Sender<Outbound>,
    /// Set by the reactor when the channel to the app was full.
    pub(super) read_stalled: Arc<Mark>,
    pub(super) stats: Arc<NetStats>,
    pub(super) limits: Limits,
    /// Why the stack ended the socket: a closed channel with a cause is
    /// `ConnectionReset`.
    pub(super) cause: Cause,
    /// The last field: its drop kicks the reactor after the channels closed.
    pub(super) kick: DropKick,
}

impl std::fmt::Debug for UdpSocket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UdpSocket").field("id", &self.id).field("local", &self.local).finish()
    }
}

pub(super) fn udp_closed() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, "the UDP socket is closed")
}

/// The app took a datagram from the channel: when the reactor found the
/// channel full, kick it, so that the backlog of the socket moves now and
/// not at the next tick.
pub(super) fn took_datagram(read_stalled: &Mark, kick: &DropKick) {
    if read_stalled.take() {
        kick.notify();
    }
}

/// Refuse a datagram whose source and destination are of two families:
/// smoltcp makes no such packet, and its reactor would panic. `source` is
/// the address of the socket, or the source of the datagram; the
/// unspecified address of a socket on any address takes both families.
pub(super) fn one_family(source: IpAddr, remote: SocketAddr) -> io::Result<()> {
    if source.is_unspecified() || source.is_ipv4() == remote.is_ipv4() {
        return Ok(());
    }
    Err(io::Error::new(io::ErrorKind::InvalidInput, format!("{remote} is not of the family of {source}")))
}

impl UdpSocket {
    pub fn id(&self) -> u32 {
        self.id
    }

    /// The bound address; `[::]:port` for a socket on any address.
    pub fn local_addr(&self) -> SocketAddr {
        self.local
    }

    /// The largest datagram that this socket sends to `to`
    /// ([`StackConfig::max_datagram`]).
    pub fn max_datagram(&self, to: IpAddr) -> usize {
        self.limits.to(to)
    }

    /// Queue one datagram to `remote`; wait while the queue to the reactor
    /// is full. A `remote` of the other family than the bound address, and a
    /// datagram over [`UdpSocket::max_datagram`], are `InvalidInput`.
    pub async fn send_to(&self, buf: &[u8], remote: impl Into<SocketAddr>) -> io::Result<usize> {
        self.queue(buf, remote.into(), None).await
    }

    /// Queue one datagram to `remote` from `source`, an address that the
    /// stack need not own (a router answers for the destination that the
    /// program sent to). The source port is the port of the socket. A
    /// `source` of the other family than `remote`, and a datagram over
    /// [`UdpSocket::max_datagram`], are `InvalidInput`.
    pub async fn send_to_from(&self, buf: &[u8], remote: impl Into<SocketAddr>, source: IpAddr) -> io::Result<usize> {
        self.queue(buf, remote.into(), Some(source)).await
    }

    async fn queue(&self, buf: &[u8], to: SocketAddr, from: Option<IpAddr>) -> io::Result<usize> {
        one_family(from.unwrap_or(self.local.ip()), to)?;
        self.limits.check(buf.len(), to, &self.stats)?;
        let outbound = Outbound { data: buf.to_vec(), to, from };
        self.send_tx.send(outbound).await.map_err(|_| ended(&self.cause, udp_closed()))?;
        self.kick.notify();
        Ok(buf.len())
    }

    /// Wait for the next datagram. A datagram longer than `buf` is cut.
    pub async fn recv_from(&mut self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        let (n, from, _) = self.recv_from_to(buf).await?;
        Ok((n, from))
    }

    /// Wait for the next datagram, with its source and its destination: on a
    /// socket on any address, the address that the peer sent to. A datagram
    /// longer than `buf` is cut.
    pub async fn recv_from_to(&mut self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr, SocketAddr)> {
        let datagram = self.recv_rx.recv().await;
        took_datagram(&self.read_stalled, &self.kick);
        match datagram {
            Some(Inbound { data, from, to }) => {
                let n = data.len().min(buf.len());
                buf[..n].copy_from_slice(&data[..n]);
                Ok((n, from, to))
            }
            None => Err(ended(&self.cause, udp_closed())),
        }
    }
}

/// The queue of accepted connections of one listener.
///
/// The close or the drop of a listener frees its listen sockets, its port
/// and the address that it made the stack own. The streams that it accepted
/// stay. The streams in its queue, and its connections that the app did not
/// accept, close as dropped streams do.
pub struct TcpListener {
    pub(super) local: SocketAddr,
    pub(super) rx: mpsc::Receiver<TcpStream>,
    /// Set by the reactor when the queue was full: an accept kicks it.
    pub(super) stalled: Arc<Mark>,
    pub(super) kick: Arc<Notify>,
    pub(super) halt: Arc<Halt>,
}

impl std::fmt::Debug for TcpListener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TcpListener").field("local", &self.local).finish()
    }
}

impl TcpListener {
    /// The bound address; `[::]:port` for a listener on any address.
    pub fn local_addr(&self) -> SocketAddr {
        self.local
    }

    pub async fn accept(&mut self) -> io::Result<TcpStream> {
        let stream = self.rx.recv().await;
        // A connection that found the queue full waits in the reactor: it
        // moves now, not at the next tick.
        if self.stalled.take() {
            self.kick.notify_one();
        }
        stream.ok_or_else(|| self.halt.error("the listener is closed"))
    }

    /// Close the listener, with no wait. The same as a drop. A listen on its
    /// port after it works.
    pub fn close(self) {}
}

impl Drop for TcpListener {
    fn drop(&mut self) {
        // The reactor sees the closed queue at its next pass, and before each
        // listen; the kick makes the pass now.
        self.kick.notify_one();
    }
}
