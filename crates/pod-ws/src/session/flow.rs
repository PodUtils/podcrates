//! The messages of a session both ways, with the window of an upload where
//! the relay gives one ([`crate::taken`]).
//!
//! The counts of the relay come behind the bytes of the target, in the one
//! stream that the reader of the session reads. So a sender that waits for
//! its window reads too while nobody else does, and keeps what is not its own
//! for the reader (the module `ahead`), up to [`READ_AHEAD`].

use tokio::io::{AsyncRead, AsyncWrite};

use super::RelaySession;
use crate::close::code;
use crate::error::SessionError;
use crate::frame::{self, Frame};
use crate::taken::{Heard, Offer, READ_AHEAD, Room, Window};

impl<S: AsyncRead + AsyncWrite> RelaySession<S> {
    /// Keep the window of an upload whose upgrade asked with `offer`, and the
    /// byte cap that its answer gave.
    pub fn with_taken(mut self, offer: Offer) -> Self {
        self.session_bytes = offer.session_bytes();
        self.window = Window::of(offer);
        self
    }

    /// The most bytes of this session, both ways together, as the relay said it
    /// in its answer to the upgrade ([`crate::taken::SESSION_HEADER`]).
    pub fn session_bytes(&self) -> Option<u64> {
        self.session_bytes
    }

    /// The bytes of payload that the relay's connection to the target took,
    /// from the start of the session; `None` where the relay does not count.
    /// [`RelaySession::read_frame`] must be running. The number can stay less
    /// than 64 KiB behind at the end, and it says nothing of the program of
    /// the target.
    pub fn taken(&self) -> Option<u64> {
        self.window.as_ref()?.taken()
    }

    /// Read what the peer still sends and drop it, until it lets the
    /// connection go: after a frame that ends the session (`1009`), where
    /// [`RelaySession::read_frame`] gives its error again. A socket that closes
    /// with bytes unread resets the connection, and a peer on Windows then
    /// loses the Close that it did not read yet. The caller bounds the time.
    pub async fn discard(&self) {
        let mut reader = self.reader.lock().await;
        loop {
            reader.pending.clear();
            if self.fill(&mut reader).await.is_err() {
                return;
            }
        }
    }

    /// The next data message (binary or text, reassembled) or the Close.
    /// Pings are answered and Pongs skipped along the way, and so are the
    /// texts of [`crate::taken`].
    pub async fn read_frame(&self) -> Result<Frame, SessionError> {
        let mut reader = self.reader.lock().await;
        loop {
            if let Some(kept) = reader.ahead.message() {
                return kept;
            }
            let read = self.message(&mut reader).await;
            let Some(window) = &self.window else { return read };
            if let Some(given) = self.sorted(window, read).await {
                return given;
            }
        }
    }

    /// Send one binary frame; several messages when the payload is over the
    /// bound of [`RelaySession::with_max_message`], or over half the window
    /// of the relay. With a full window it waits for room. The wait ends with
    /// an error at a Close of either side, at a failure of a read or of a
    /// write, and when [`RelaySession::watch_liveness`] finds the link dead.
    /// A future of [`RelaySession::read_frame`] that is held and not polled
    /// holds the wait: poll it beside the send, or drop it.
    pub async fn send_binary(&self, payload: &[u8]) -> Result<(), SessionError> {
        self.no_data_after_close()?;
        let most = self.max_message.unwrap_or(usize::MAX);
        let Some(window) = self.window.as_ref().filter(|_| !payload.is_empty()) else {
            if payload.len() <= most {
                return self.write(frame::OPCODE_BINARY, payload).await;
            }
            for part in payload.chunks(most) {
                self.write(frame::OPCODE_BINARY, part).await?;
            }
            return Ok(());
        };
        let _turn = window.turn.lock().await;
        let mut rest = payload;
        while !rest.is_empty() {
            let part = self.room(window, rest.len().min(most)).await?;
            self.write(frame::OPCODE_BINARY, &rest[..part]).await?;
            rest = &rest[part..];
        }
        Ok(())
    }

    /// Send one text frame.
    pub async fn send_text(&self, text: &str) -> Result<(), SessionError> {
        self.no_data_after_close()?;
        self.write(frame::OPCODE_TEXT, text.as_bytes()).await
    }

    /// RFC 6455 section 5.5.1: no data frame after this side's Close.
    fn no_data_after_close(&self) -> Result<(), SessionError> {
        if self.close_sent() {
            return Err(SessionError::Io {
                kind: std::io::ErrorKind::BrokenPipe,
                text: "this side sent its Close; no data may follow".into(),
            });
        }
        Ok(())
    }

    /// Until `window` has room: how much of a message of `want` bytes may go.
    async fn room(&self, window: &Window, want: usize) -> Result<usize, SessionError> {
        loop {
            // Listed before the look, so that no count between them is lost.
            let woken = window.room.notified();
            tokio::pin!(woken);
            woken.as_mut().enable();
            self.no_data_after_close()?;
            match window.room_for(want) {
                Room::For(part) => return Ok(part),
                Room::Full => {}
                Room::Ended => {
                    return Err(SessionError::Io {
                        kind: std::io::ErrorKind::BrokenPipe,
                        text: format!("{} ended the session while bytes waited to go", self.peer_name),
                    });
                }
            }
            tokio::select! {
                biased;
                () = &mut woken => {}
                mut reader = self.reader.lock() => {
                    if reader.ahead.room(READ_AHEAD) == 0 {
                        // The caller reads nothing, so no count can come: an
                        // upload with no window is better than none.
                        return Ok(want);
                    }
                    let read = loop {
                        if let Some(read) = self.buffered(&mut reader).await.transpose() {
                            break Some(read);
                        }
                        // The socket can be silent for ever, so the wait for
                        // it hears the end of the session too.
                        let filled = tokio::select! {
                            biased;
                            () = &mut woken => break None,
                            filled = self.fill(&mut reader) => filled,
                        };
                        if let Err(e) = filled {
                            break Some(Err(e));
                        }
                    };
                    if let Some(read) = read
                        && let Some(given) = self.sorted(window, read).await
                    {
                        reader.ahead.keep(given);
                    }
                }
            }
        }
    }

    /// What of `read` is for the caller: `None` for a text of the window.
    async fn sorted(&self, window: &Window, read: Result<Frame, SessionError>) -> Option<Result<Frame, SessionError>> {
        let frame = match read {
            Ok(frame) if frame.opcode != frame::OPCODE_CLOSE => frame,
            ended => {
                window.end();
                return Some(ended);
            }
        };
        match window.heard(&frame) {
            Heard::Data => Some(Ok(frame)),
            Heard::Own => None,
            Heard::Fault(why) => {
                window.end();
                Some(Err(self.fail(code::PROTOCOL, SessionError::Protocol(why)).await))
            }
        }
    }
}
