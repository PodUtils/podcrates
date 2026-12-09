//! One session of the irc carrier over a connected stream: the
//! registration and the join, then a task that carries the bytes of the
//! link in frames of `PRIVMSG` and answers each `PING`.
//!
//! The bytes of the peer come only from frames of the channel and the
//! stream id of the session, from another nick. Each data frame has the
//! next sequence number: a gap (a line that the server dropped) ends the
//! session with an error, not with a byte stream that has a hole.

use std::sync::Arc;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, WriteHalf};
use tokio::time::{Instant, sleep_until, timeout};

use super::lines::Lines;
use super::wire::{self, CHUNK, Frame, READ_MAX, is_refusal};
use super::{NAME, err};
use crate::carrier::{BoxIo, CarrierError, CarrierErrorKind};
use crate::pipes::{Ends, Far, pipes, spawn_task};

/// The ring of the byte stream between the link and the task.
const PIPE: usize = 64 * 1024;

/// The settings of one session.
#[derive(Clone, Debug)]
pub struct Session {
    /// The nick of this end.
    pub nick: String,
    /// The channel that both ends join.
    pub channel: String,
    /// The stream id of the frames: both ends use the same one.
    pub stream: u32,
    /// The shortest time between two data lines (zero: no pause). A server
    /// ends a client that sends too fast.
    pub pace: Duration,
    /// The time limit of the registration and the join.
    pub register_timeout: Duration,
}

fn io_err(what: &str, e: std::io::Error) -> CarrierError {
    CarrierError::io(NAME, what.to_string(), e)
}

fn wire_err(e: wire::WireError) -> CarrierError {
    err(CarrierErrorKind::Usage, e.to_string())
}

/// Register, join the channel, and start the task of the session on `io`.
pub async fn open<S>(io: S, session: &Session) -> Result<BoxIo, CarrierError>
where
    S: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    let hello = wire::registration(&session.nick, &session.channel).map_err(wire_err)?;
    let (read, mut write) = tokio::io::split(io);
    let mut lines = Lines::new(read, READ_MAX);
    write.write_all(hello.as_bytes()).await.map_err(|e| io_err("the registration", e))?;
    write.flush().await.map_err(|e| io_err("the registration", e))?;
    let joined = join(&mut lines, &mut write, session);
    timeout(session.register_timeout, joined).await.map_err(|_| {
        err(
            CarrierErrorKind::Io(std::io::ErrorKind::TimedOut),
            format!("no join of {} within {:?}", session.channel, session.register_timeout),
        )
    })??;
    let ends = Ends::new();
    let (stream, far) = pipes(PIPE, ends.clone());
    let session = Arc::new(session.clone());
    spawn_task(ends, far, move |far| Box::pin(run(lines, write, far, session)));
    Ok(Box::new(stream))
}

/// Read the lines of the server up to the echo of the join (or the end of
/// the names of the channel). A `PING` gets its `PONG`; an `ERROR` or a
/// numeric error refuses.
async fn join<R, W>(lines: &mut Lines<R>, write: &mut W, session: &Session) -> Result<(), CarrierError>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    loop {
        let text = lines.next().await.map_err(|e| io_err("the registration", e))?;
        let text = text.ok_or_else(|| err(CarrierErrorKind::Refused, "the server closed before the join"))?;
        let Some(line) = wire::parse(&text) else { continue };
        let joined_us = line.command == "JOIN" && line.nick() == Some(session.nick.as_str());
        match line.command.as_str() {
            "PING" => pong(write, &line).await?,
            "ERROR" => return Err(err(CarrierErrorKind::Refused, format!("the server ended the session: {text}"))),
            "366" => return Ok(()),
            _ if joined_us => return Ok(()),
            code if is_refusal(code) => {
                return Err(err(CarrierErrorKind::Refused, format!("the server refused: {text}")));
            }
            _ => {}
        }
    }
}

async fn pong<W: AsyncWrite + Unpin>(write: &mut W, line: &wire::Line) -> Result<(), CarrierError> {
    let token = line.params.last().map_or("", String::as_str);
    let answer = wire::pong(token).map_err(wire_err)?;
    write.write_all(answer.as_bytes()).await.map_err(|e| io_err("a PONG", e))?;
    write.flush().await.map_err(|e| io_err("a PONG", e))
}

/// The task of a session: the lines of the server to the link, the bytes
/// of the link to the server, until both directions ended.
async fn run<R, S>(
    mut lines: Lines<R>,
    mut write: WriteHalf<S>,
    far: &mut Far,
    session: Arc<Session>,
) -> Result<(), CarrierError>
where
    R: AsyncRead + Unpin,
    S: AsyncRead + AsyncWrite + Send + Unpin,
{
    let (mut seq_out, mut seq_in) = (0u32, 0u32);
    let (mut up_done, mut down_done) = (false, false);
    let mut next_line = Instant::now();
    let mut buf = vec![0u8; CHUNK * 8];
    while !(up_done && down_done) {
        tokio::select! {
            text = lines.next() => {
                let text = text.map_err(|e| io_err("a line of the server", e))?;
                let Some(text) = text else {
                    if down_done {
                        return Ok(());
                    }
                    return Err(err(CarrierErrorKind::Io(std::io::ErrorKind::UnexpectedEof), "the server closed the session"));
                };
                let Some(line) = wire::parse(&text) else { continue };
                match line.command.as_str() {
                    "PING" => pong(&mut write, &line).await?,
                    "ERROR" => return Err(err(CarrierErrorKind::Refused, format!("the server ended the session: {text}"))),
                    _ => {}
                }
                if down_done {
                    continue;
                }
                match wire::frame(&line).map_err(wire_err)? {
                    Some(Frame::Data { sender, channel, stream, seq, payload })
                        if ours(&session, sender.as_deref(), &channel, stream) =>
                    {
                        if seq != seq_in {
                            let why = format!("a gap in the stream: the sequence number {seq}, not {seq_in}");
                            return Err(err(CarrierErrorKind::Io(std::io::ErrorKind::InvalidData), why));
                        }
                        seq_in = seq_in.wrapping_add(1);
                        far.from_peer.write_all(&payload).await.map_err(|e| io_err("the bytes to the link", e))?;
                    }
                    Some(Frame::Eof { sender, channel, stream }) if ours(&session, sender.as_deref(), &channel, stream) => {
                        let _ = far.from_peer.shutdown().await;
                        down_done = true;
                    }
                    _ => {}
                }
            }
            read = far.to_peer.read(&mut buf), if !up_done => {
                let n = read.map_err(|e| io_err("the bytes of the link", e))?;
                if n == 0 {
                    let line = wire::eof(&session.channel, session.stream).map_err(wire_err)?;
                    write.write_all(line.as_bytes()).await.map_err(|e| io_err("the end of the stream", e))?;
                    up_done = true;
                } else {
                    for chunk in buf[..n].chunks(CHUNK) {
                        // A sleep to a time that is past still waits for the next tick
                        // of the timer (15 ms on Windows): no wait with no pace.
                        if !session.pace.is_zero() {
                            sleep_until(next_line).await;
                        }
                        next_line = Instant::now() + session.pace;
                        let line = wire::data(&session.channel, session.stream, seq_out, chunk).map_err(wire_err)?;
                        seq_out = seq_out.wrapping_add(1);
                        write.write_all(line.as_bytes()).await.map_err(|e| io_err("a data line", e))?;
                    }
                }
                write.flush().await.map_err(|e| io_err("a data line", e))?;
            }
        }
    }
    let _ = write.write_all(b"QUIT :done\r\n").await;
    let _ = write.shutdown().await;
    Ok(())
}

/// A frame of the channel and the stream of the session, from the peer.
fn ours(session: &Session, sender: Option<&str>, channel: &str, stream: u32) -> bool {
    channel.eq_ignore_ascii_case(&session.channel) && stream == session.stream && sender != Some(session.nick.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_of_another_channel_stream_or_of_this_nick_is_not_ours() {
        let session = Session {
            nick: "alice".into(),
            channel: "#Road".into(),
            stream: 7,
            pace: Duration::ZERO,
            register_timeout: Duration::from_secs(1),
        };
        assert!(ours(&session, Some("bob"), "#road", 7), "a channel name in another case");
        assert!(ours(&session, None, "#road", 7));
        assert!(!ours(&session, Some("alice"), "#road", 7), "an echo of this end");
        assert!(!ours(&session, Some("bob"), "#other", 7));
        assert!(!ours(&session, Some("bob"), "#road", 8));
    }
}
