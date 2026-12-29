use super::*;

// The end of a connection beside its reads and writes (T-4559).

/// How a TCP connection ended ([`TcpStream::closed`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closed {
    /// The peer reset or refused the connection, or the stack ended it
    /// ([`NetStack::reset_all`], its stop, a fault). A read fails with
    /// `ConnectionReset` or `ConnectionRefused`.
    Reset,
    /// The peer gave no answer in [`StackConfig::tcp_timeout`]. A read fails
    /// with `TimedOut`.
    TimedOut,
    /// Both sides ended it, or our own side dropped, closed or aborted the
    /// stream. After [`TcpStream::reset_when_sent`]: the peer acknowledged each
    /// byte.
    Done,
}

/// A value that comes one time, and a wake of each task that waits for it.
pub(super) struct Latch<T> {
    value: OnceLock<T>,
    notify: Notify,
}

impl<T> Default for Latch<T> {
    fn default() -> Self {
        Self { value: OnceLock::new(), notify: Notify::new() }
    }
}

impl<T: Clone + Send + Sync + 'static> Latch<T> {
    /// Set the value (the first one stays), and wake each waiter.
    pub(super) fn set(&self, value: T) {
        if self.value.set(value).is_ok() {
            self.notify.notify_waiters();
        }
    }

    pub(super) fn get(&self) -> Option<T> {
        self.value.get().cloned()
    }

    /// The value, now or later. The future holds the latch only.
    pub(super) async fn wait(self: Arc<Self>) -> T {
        loop {
            let notified = self.notify.notified();
            tokio::pin!(notified);
            // Register first: a value between the check and the wait is not
            // lost.
            notified.as_mut().enable();
            if let Some(value) = self.get() {
                return value;
            }
            notified.await;
        }
    }
}

impl TcpStream {
    /// Wait for the end of the connection, and tell how it ended.
    ///
    /// After the end of the read side, an app that has nothing to write sees a
    /// reset and a timeout here only. The future borrows nothing, so it can
    /// stand in a `select!` beside a copy that holds the stream:
    ///
    /// ```no_run
    /// # async fn relay(mut stream: pod_netstack::TcpStream, mut near: tokio::io::DuplexStream) {
    /// use pod_netstack::Closed;
    /// let closed = stream.closed();
    /// let failed = async {
    ///     match closed.await {
    ///         // The copy goes on to its end: it can still hold bytes.
    ///         Closed::Done => std::future::pending().await,
    ///         how => how,
    ///     }
    /// };
    /// tokio::select! {
    ///     _ = tokio::io::copy_bidirectional(&mut stream, &mut near) => {}
    ///     _how = failed => {}
    /// }
    /// # }
    /// ```
    ///
    /// Call it and await it as often as you like, also after the end. It tells
    /// the end of the connection, not of its bytes: the stream still gives the
    /// bytes that came before. It ends also when the stream is dropped, and
    /// when the stack stops. With no [`StackConfig::tcp_timeout`], a peer that
    /// went away with no RST is no end.
    pub fn closed(&self) -> impl Future<Output = Closed> + Send + 'static {
        self.ending.clone().wait()
    }
}

impl Conn {
    /// Give the end of a socket that smoltcp closed a cause: the error that the
    /// app reads, and the value of [`TcpStream::closed`]. `timeout`: the TCP
    /// timeout of the stack.
    ///
    /// A RST of the peer closes a synchronized socket at once; a close passes
    /// LAST-ACK, CLOSING or TIME-WAIT. The app reads a reset, not an end. With
    /// no RST and no abort of the stack, the TCP timeout of smoltcp closed it,
    /// also in SYN-SENT: the app reads `TimedOut`, not a refusal.
    ///
    /// `fin`: the peer ended its side before, and the stack has each byte. After a
    /// RST the app then reads them and the end, with no error, as Linux gives it.
    /// A write fails, and [`TcpStream::closed`] tells the reset.
    pub(super) fn note_end(&mut self, timeout: Option<Duration>, fin: bool) {
        let was_open = matches!(
            self.state,
            tcp::State::Established | tcp::State::CloseWait | tcp::State::FinWait1 | tcp::State::FinWait2
        );
        if self.reset.is_none() {
            let opening = self.state == tcp::State::SynSent;
            match timeout {
                Some(limit) if !self.peer_reset && (was_open || opening) => {
                    let text = format!("no answer of the peer in the TCP timeout of {} ms", limit.as_millis());
                    self.reset = Some(Ended { kind: io::ErrorKind::TimedOut, text });
                }
                _ if was_open && !(fin && self.peer_reset) => {
                    self.reset = Some(Ended::reset("connection reset by the peer"));
                }
                _ => {}
            }
        }
        self.ending.set(match &self.reset {
            Some(ended) if ended.kind == io::ErrorKind::TimedOut => Closed::TimedOut,
            Some(_) => Closed::Reset,
            None if self.peer_reset => Closed::Reset,
            None => Closed::Done,
        });
    }
}
