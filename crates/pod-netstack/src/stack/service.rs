use super::*;

impl Core {
    /// Move data between smoltcp and the app, take the inbound connections,
    /// and remove the closed sockets.
    pub(super) fn service(&mut self) {
        self.accept_inbound();
        self.service_conns();
        self.service_udp();
        self.service_gateway();
    }

    pub(super) fn service_conns(&mut self) {
        self.part();
        let now = self.clock.now();
        let no_room = self.device.no_room();
        let linger = smol_duration(self.config.linger);
        let timeout = self.config.tcp_timeout;
        let mut ids = std::mem::take(&mut self.conn_ids);
        let mut reap = std::mem::take(&mut self.reap_ids);
        ids.clear();
        reap.clear();
        ids.extend(self.conns.keys().copied());
        for &id in &ids {
            let Some(conn) = self.conns.get_mut(&id) else {
                continue;
            };
            service_asks(conn, &mut self.sockets);
            let wrote = move_to_socket(conn, &mut self.sockets, &self.buffers);
            move_to_app(conn, &mut self.sockets, now, &self.buffers);
            if close_and_check(conn, &mut self.sockets, timeout, no_room) {
                reap.push(id);
            } else {
                linger_orphan(conn, &mut self.sockets, now, linger);
            }
            if wrote {
                // The app had data on a full channel; it can write again.
                conn.write_waker.wake();
            }
        }
        let mut reaped = false;
        for &id in &reap {
            let Some(conn) = self.conns.get(&id) else {
                continue;
            };
            let event = match &conn.reset {
                Some(ended) => AppEvent::Failed(ended.clone()),
                // The stack discarded what came in: not a clean end.
                None if conn.resets => AppEvent::Failed(Ended::reset("connection aborted")),
                None => AppEvent::Eof,
            };
            // The bytes that wait in the socket come before the end.
            let waiting = self.sockets.get::<tcp::Socket>(conn.handle).can_recv();
            if waiting && !conn.to_app.is_closed() {
                continue;
            }
            // The end waits for a place after the data: with none, the app
            // would read a reset as a clean end. The next read kicks the
            // reactor.
            if !tell_app(conn, event) && !conn.to_app.is_closed() {
                continue;
            }
            if let Some(conn) = self.conns.remove(&id) {
                // Free the smoltcp socket: with no `remove`, each closed
                // connection keeps its two buffers for the life of the
                // process.
                if rst_waits(self.sockets.get::<tcp::Socket>(conn.handle)) {
                    self.parting.push(conn.handle);
                } else {
                    self.drop_socket(conn.handle);
                }
                self.emit(StackEvent::Closed { id });
                self.stats.closed.fetch_add(1, Ordering::Relaxed);
                reaped = true;
            }
        }
        self.conn_ids = ids;
        self.reap_ids = reap;
        if reaped && !self.owned.is_empty() {
            self.release_addresses();
        }
    }

    /// Free each socket whose RST found room after its app had the end.
    fn part(&mut self) {
        let sockets = &self.sockets;
        let gone = self.parting.extract_if(.., |own| !rst_waits(sockets.get::<tcp::Socket>(*own)));
        let gone = gone.collect::<Vec<_>>();
        let any = !gone.is_empty();
        gone.into_iter().for_each(|handle| self.drop_socket(handle));
        if any && !self.owned.is_empty() {
            self.release_addresses();
        }
    }
}

/// True for an aborted socket whose RST did not leave: smoltcp forgets the
/// peer with it.
fn rst_waits(socket: &tcp::Socket) -> bool {
    socket.state() == tcp::State::Closed && socket.remote_endpoint().is_some()
}

/// Do what the app of `conn` asked for.
fn service_asks(conn: &mut Conn, sockets: &mut SocketSet<'static>) {
    let asks = conn.held.asks();
    if asks == 0 {
        return;
    }
    // A close marks the connection for its end. The socket closes after the
    // queues are empty (see `close_and_check`): a handle dropped while a reply
    // is on its way must not cut the exchange. A shutdown asks for it; a drop
    // asks for it too, and the reactor also sees the closed channel to the app
    // (`move_to_app`).
    conn.closing |= asks & ASK_CLOSE != 0;
    conn.resets |= asks & ASK_RESET != 0;
    let socket = sockets.get_mut::<tcp::Socket>(conn.handle);
    if let Some(enabled) = asked_nodelay(asks) {
        socket.set_nagle_enabled(!enabled);
    }
    if asks & ASK_ABORT != 0 {
        // The socket stays until smoltcp sent its RST (`close_and_check`).
        socket.abort();
        conn.reset = Some(Ended::reset("connection aborted"));
    }
}

/// Move the bytes of the app into the socket. True when the socket took
/// some.
fn move_to_socket(conn: &mut Conn, sockets: &mut SocketSet<'static>, buffers: &Buffers) -> bool {
    let mut wrote = false;
    let socket = sockets.get_mut::<tcp::Socket>(conn.handle);
    while socket.may_send() {
        if conn.pending.is_empty() {
            match conn.from_app.try_recv() {
                Ok(data) => conn.pending = data,
                Err(_) => break,
            }
        }
        match socket.send_slice(&conn.pending) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                conn.pending.drain(..n);
                if conn.pending.is_empty() {
                    buffers.keep(std::mem::take(&mut conn.pending));
                }
                wrote = true;
            }
        }
    }
    wrote
}

/// Send `event` to the app. False when the channel is full (the app kicks
/// the reactor at its next read) or closed.
fn tell_app(conn: &Conn, event: AppEvent) -> bool {
    match conn.to_app.try_send(event) {
        Ok(()) => true,
        Err(mpsc::error::TrySendError::Full(event)) => {
            conn.held.stalled.set_and(|| conn.to_app.try_send(event).is_ok())
        }
        Err(mpsc::error::TrySendError::Closed(_)) => false,
    }
}

/// Move the bytes of the socket to the app, while it holds less than
/// [`APP_BYTES`].
fn move_to_app(conn: &mut Conn, sockets: &mut SocketSet<'static>, now: SmolInstant, buffers: &Buffers) {
    let socket = sockets.get_mut::<tcp::Socket>(conn.handle);
    // The app dropped its stream. The socket does not close at once: its
    // close would stop `move_to_socket`, and the bytes that wait in the
    // channel from the app would be lost. It closes after them
    // (`close_and_check`). The bytes that come in have no reader: discard
    // them, so that the window of the peer stays open. The same for a stream
    // that ends with a RST: a peer that cannot send does not always read.
    if conn.to_app.is_closed() || conn.resets {
        while socket.recv(|data| (data.len(), data.len())).is_ok_and(|n| n > 0) {}
        conn.closing = true;
        if conn.orphan.is_none() {
            let seen = (socket.state(), socket.send_queue(), conn.pending.len() + conn.from_app.len());
            conn.orphan = Some(Orphan { since: now, seen });
        }
        return;
    }
    while socket.can_recv() {
        // Take a place in the channel first: bytes taken from the socket with
        // no place are lost, and the stream has a hole.
        let permit = match conn.to_app.try_reserve() {
            Ok(permit) => permit,
            Err(mpsc::error::TrySendError::Full(())) => {
                if conn.held.stalled.set_and(|| conn.to_app.capacity() > 0) {
                    continue;
                }
                break;
            }
            // The reader went: the next pass discards the bytes.
            Err(mpsc::error::TrySendError::Closed(())) => break,
        };
        // Then room for the bytes: the bound of a slow reader.
        let mut room = conn.held.room();
        if room == 0 {
            room = conn.held.stalled.set_and(|| conn.held.room());
            if room == 0 {
                break;
            }
        }
        // One copy, from the socket to the event, of at most APP_CHUNK bytes.
        match socket.recv(|data| {
            let take = data.len().min(APP_CHUNK).min(room);
            let chunk = if take > 0 { buffers.copy(&data[..take]) } else { Vec::new() };
            (take, chunk)
        }) {
            Ok(chunk) if chunk.is_empty() => break,
            Ok(chunk) => {
                conn.held.add(chunk.len());
                permit.send(AppEvent::Data(chunk));
            }
            Err(_) => break,
        }
    }
}

/// Abort a dropped stream that made no progress for `linger`: a dead peer,
/// or a peer that never sends its FIN, must not hold the socket for ever.
fn linger_orphan(conn: &mut Conn, sockets: &mut SocketSet<'static>, now: SmolInstant, linger: SmolDuration) {
    let Some(orphan) = conn.orphan.as_mut() else {
        return;
    };
    let socket = sockets.get_mut::<tcp::Socket>(conn.handle);
    let seen = (socket.state(), socket.send_queue(), conn.pending.len() + conn.from_app.len());
    if seen != orphan.seen {
        *orphan = Orphan { since: now, seen };
    } else if now >= orphan.since + linger && conn.reset.is_none() {
        socket.abort();
        conn.reset = Some(Ended::reset("the peer made no progress for the linger of the stack"));
    }
}

/// Tell the app about the handshake and the end of the receive side, close
/// the socket when the close of the app can go, and return true when the
/// connection is finished. `timeout`: the TCP timeout of the stack. `no_room`:
/// the link takes no packet now.
fn close_and_check(
    conn: &mut Conn,
    sockets: &mut SocketSet<'static>,
    timeout: Option<Duration>,
    no_room: bool,
) -> bool {
    let socket = sockets.get_mut::<tcp::Socket>(conn.handle);
    let (state, send_queue, recv_queue, open) =
        (socket.state(), socket.send_queue(), socket.recv_queue(), socket.is_open());
    if !conn.announced
        && matches!(
            state,
            tcp::State::Established | tcp::State::CloseWait | tcp::State::FinWait1 | tcp::State::FinWait2
        )
    {
        conn.announced = tell_app(conn, AppEvent::Connected);
    }
    // The remote half-closed: tell the app once, and keep the write side
    // open until the app closes it. A full channel tells it at a later pass.
    if state == tcp::State::CloseWait && recv_queue == 0 && !conn.recv_eof_sent && !conn.resets {
        conn.recv_eof_sent = tell_app(conn, AppEvent::Eof);
    }
    // A close request (a shutdown, a close or a drop) closes the socket only
    // when no byte waits to go: after `close`, smoltcp takes no byte to send,
    // so a byte in the channel from the app or in `pending` would be lost.
    // `TcpStream::drop` cannot make this decision: it does not know what the
    // reactor still holds. The stream takes no write after its own shutdown.
    // The bytes that wait for the app do not hold the FIN: a peer can wait for
    // it before it ends, and the app reads them also after the end.
    //
    // The flag stays from poll to poll: a close that comes while the send
    // queue holds the reply waits, and the check runs again at the next
    // pass. A flag of one poll forgets the request, no FIN goes, and a peer
    // that reads to the end waits forever.
    //
    // Before the handshake ends, a close waits too: smoltcp closes a socket
    // in SYN-SENT at once, which resets the connection and loses the data
    // that the app wrote first.
    let handshake_done = !matches!(state, tcp::State::SynSent | tcp::State::SynReceived | tcp::State::Listen);
    let sent = send_queue == 0 && conn.pending.is_empty() && conn.from_app.is_empty();
    if conn.resets {
        conn.reset_after(socket, sent);
    } else if conn.closing && handshake_done && sent {
        socket.close();
    }
    if state == tcp::State::Closed {
        conn.note_end(timeout, socket.fin_received());
        // The bytes of a write go nowhere now. The connection can stay for the
        // bytes that the app did not read, so a write that waits must not.
        conn.from_app.close();
        conn.write_waker.wake();
        // An aborted socket stays until smoltcp sent its RST: it forgets the
        // peer then. The app does not wait for a link with no room.
        if rst_waits(socket) {
            return no_room;
        }
    }
    conn.state = socket.state();
    // A socket in TIME-WAIT is finished for this stack: it holds no data,
    // and smoltcp does not move it again, as the peer (the last to close)
    // sends the segment that ends a TIME-WAIT. A socket kept there leaves a
    // corpse for each short connection, and a load of many grows with no
    // limit. So `TimeWait` and `Closing` count as closed here.
    let finished = !open || state == tcp::State::Closing;
    if finished {
        conn.ending.set(Closed::Done);
    }
    finished
}
