use super::*;

// The reset of a connection after its bytes (T-4594).

/// A handle that ends one [`TcpStream`] with a reset after its bytes
/// ([`TcpStream::reset_when_sent`]). It is for a task that gave the stream to a
/// copy or put it in a box. It holds no part of the connection.
#[derive(Clone)]
pub struct StreamReset {
    held: Arc<Held>,
    kick: Arc<Notify>,
}

impl std::fmt::Debug for StreamReset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StreamReset").finish_non_exhaustive()
    }
}

impl StreamReset {
    /// [`TcpStream::reset_when_sent`]. Call it before the drop of the stream: a
    /// drop with no call before it is a clean end. After the end of the
    /// connection it does nothing.
    pub fn reset_when_sent(&self) {
        self.held.resets.store(true, Ordering::Relaxed);
        self.held.shut.store(true, Ordering::Relaxed);
        self.held.ask(ASK_RESET);
        self.kick.notify_one();
    }
}

impl TcpStream {
    /// End the connection with a RST after its bytes: the peer gets each byte
    /// that was written before the call, and then a reset, not a clean end. It
    /// does not wait.
    ///
    /// The stack sends what waits, and sends it again when it is lost. It sends
    /// the RST when the peer acknowledged the last byte, or at once when nothing
    /// waits. No FIN goes before it, also after a [`TcpStream::shutdown`] whose
    /// FIN did not go yet. The stream can be dropped at once.
    ///
    /// Both sides end for the app: a write is `BrokenPipe`, and the bytes that
    /// come in are discarded. A read gives the bytes that the stack gave before,
    /// then `ConnectionReset`.
    ///
    /// The wait has the limits of a dropped stream: a peer that makes no
    /// progress for [`StackConfig::linger`], or gives no answer in
    /// [`StackConfig::tcp_timeout`], gets the RST with bytes missing.
    /// [`TcpStream::closed`], called before the drop, tells it: `Done` when the
    /// peer acknowledged each byte, else `Reset` or `TimedOut`. An
    /// [`TcpStream::abort`] after this call drops the bytes that wait.
    ///
    /// The acknowledgement comes from the TCP of the peer, not from its
    /// program. TCP does not send a lost RST again: the peer then gets one at
    /// its next packet.
    pub fn reset_when_sent(&self) {
        self.reset_handle().reset_when_sent();
    }

    /// A handle for [`TcpStream::reset_when_sent`] that does not borrow the
    /// stream.
    pub fn reset_handle(&self) -> StreamReset {
        StreamReset { held: self.held.clone(), kick: self.kick.clone() }
    }
}

impl Conn {
    /// Send the RST that the app asked for, when the peer acknowledged each byte.
    /// `sent`: no byte of the app waits.
    ///
    /// After the FIN of each side, there is no connection to reset.
    pub(super) fn reset_after(&mut self, socket: &mut tcp::Socket<'static>, sent: bool) {
        if sent && socket.is_open() && socket.state() != tcp::State::Closing {
            // A write in another task can have seen the stream open, and put its
            // bytes here after this look: `Done` would then be untrue. It has its
            // place in the channel until then, and it kicks the reactor.
            self.from_app.close();
            if self.from_app.capacity() < self.from_app.max_capacity() {
                return;
            }
            self.ending.set(Closed::Done);
            self.reset = Some(Ended::reset("connection aborted"));
            socket.abort();
        }
    }
}
