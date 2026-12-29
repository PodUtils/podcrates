//! The bytes of a forward session both ways, with the contract's limits and
//! close codes. Each write waits for the reader on the other side, so no
//! queue grows without a bound: a slow client slows the target's reads, as
//! TCP would. The client's Close shuts the target's writing side, and the
//! target's bytes still go to the client until it closes or is silent for
//! the half-close idle. A client of `?end=frame` says the end of its side in
//! a frame, and its session stays as it is: the limits hold, and the end of
//! the target closes it. A client of `?taken=frame` reads how many bytes the
//! target took (`super::taken`). Each session counts its payload each way for its
//! token's key, which its end charges. A planned stop closes it with `1012
//! relay restarting` (`super::stop`).

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use pod_relay_core::ssh::asked::{end_frame, half_closed, oversize};
use pod_relay_core::ssh::said::Of;
use pod_relay_core::ssh::stop;
use pod_relay_core::ssh::usage::Meter;
use pod_ws::frame;
use pod_ws::session::RelaySession;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::Instant;

use super::taken::Count;
use super::{Limits, Ssh};

/// How often the limits are looked at.
const TICK: Duration = Duration::from_millis(500);
/// The wait for the client's Close after the road's own.
const CLOSE_WAIT: Duration = Duration::from_secs(2);
/// One read of the target: one TLS record, so that a slow link does not
/// wait for a large buffer.
const READ: usize = 16 * 1024;

/// What the client's Close does to the target's way to the client.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AfterClose {
    /// It ends the session, answered by the reader: a link of the layer,
    /// whose session goes on without it.
    Ends,
    /// The target's bytes go on until it closes, or is silent this long
    /// after its last byte or the Close; the session's Close is the answer.
    /// Its session holds the answer
    /// ([`RelaySession::holding_close_answer`]). `end_frame`: the client can
    /// say the end of its side in a frame before that
    /// ([`pod_relay_core::ssh::asked::end_frame`]). `taken`: the bytes that
    /// the target took before the pump, for a client that asked for the
    /// count.
    Drains { idle: Duration, end_frame: EndFrame, taken: Option<u64> },
}

/// The end frame of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum EndFrame {
    /// The client did not ask for it: a text frame is refused.
    Off,
    Asked,
    /// It came before the target was dialed.
    Came,
}

/// How a session ended, and the Close that says so.
enum End {
    /// The client's Close: the target's writing side is shut.
    Client,
    /// Nothing more can be said to the client.
    Gone,
    Restart,
    Close(u16, String),
}

/// Bytes both ways between the client and the target's two halves until one
/// side ends or a limit is met. `early` holds the target's bytes that came
/// before the upgrade; `after`, what the client's Close does; `meter`, the
/// payload of each way for its key, charged at the end; `of`, the client and
/// the target that its lines name.
pub(super) async fn pump<S, R, W>(
    session: Arc<RelaySession<S>>,
    (mut from_target, mut to_target): (R, W),
    early: Vec<u8>,
    ssh: Arc<Ssh>,
    after: AfterClose,
    meter: Meter,
    of: Of,
) where
    S: AsyncRead + AsyncWrite + Send + 'static,
    R: AsyncRead + Unpin + Send,
    W: AsyncWrite + Unpin + Send,
{
    let started = Instant::now();
    // Counted until the end of the closing handshake.
    let mut socket = ssh.stop.socket();
    let moved = Arc::new(AtomicU64::new(0));
    // A session from here: a refusal, or a target out of reach, is none.
    meter.start();
    let meter = Arc::new(meter);
    // The time of the last payload, in ms after the start: keepalives and
    // pings do not count, as on the default relay.
    let heard = Arc::new(AtomicU64::new(0));
    let limits: Limits = ssh.limits.clone();
    let cap = limits.bytes;
    let stamp = |heard: &AtomicU64| heard.store(started.elapsed().as_millis() as u64, Ordering::SeqCst);

    let (count, says) = match after {
        AfterClose::Drains { taken: Some(taken), .. } => (Count::from(taken), true),
        _ => (Count::default(), false),
    };
    let up = {
        let (session, moved, heard, meter, of, ssh, count) =
            (session.clone(), moved.clone(), heard.clone(), meter.clone(), &of, &ssh, &count);
        let asked = match after {
            AfterClose::Drains { end_frame, .. } => end_frame,
            AfterClose::Ends => EndFrame::Off,
        };
        async move {
            let mut ended = asked == EndFrame::Came;
            loop {
                let Ok(f) = session.read_frame().await else { return End::Gone };
                match f.opcode {
                    frame::OPCODE_BINARY | frame::OPCODE_CONTINUATION => {
                        if f.payload.is_empty() {
                            continue;
                        }
                        if ended {
                            return End::Close(1003, end_frame::AFTER_END.into());
                        }
                        if f.payload.len() > frame::FORWARD_MAX_FRAME {
                            return End::Close(1009, oversize());
                        }
                        let take = charge(&moved, f.payload.len(), cap);
                        if let Err(e) = count.write(&mut to_target, &f.payload[..take]).await {
                            return End::Close(1011, format!("write failed: {e}"));
                        }
                        meter.up(take);
                        stamp(&heard);
                        if take < f.payload.len() {
                            return End::Close(1009, "session byte cap".into());
                        }
                    }
                    frame::OPCODE_CLOSE => {
                        ssh.event_of(of, &format!("close {}", close_code(&f.payload)));
                        let _ = to_target.shutdown().await;
                        return End::Client;
                    }
                    frame::OPCODE_TEXT if asked != EndFrame::Off && end_frame::is_end(&f.payload) => {
                        if !ended {
                            ssh.event_of(of, "end frame");
                            // A target that is gone says so on the way down.
                            let _ = to_target.shutdown().await;
                            ended = true;
                        }
                    }
                    _ => return End::Close(1003, "text frames are not accepted".into()),
                }
            }
        }
    };
    let down = {
        let (session, moved, heard, meter) = (session.clone(), moved.clone(), heard.clone(), meter.clone());
        async move {
            if !early.is_empty() {
                let take = charge(&moved, early.len(), cap);
                if session.send_binary(&early[..take]).await.is_err() {
                    return End::Gone;
                }
                meter.down(take);
                stamp(&heard);
                if take < early.len() {
                    return End::Close(1009, "session byte cap".into());
                }
            }
            let mut buf = vec![0u8; READ];
            loop {
                let n = match from_target.read(&mut buf).await {
                    Ok(0) => return End::Close(1000, "target closed".into()),
                    Ok(n) => n,
                    Err(e) => return End::Close(1011, format!("target read failed: {e}")),
                };
                let take = charge(&moved, n, cap);
                if session.send_binary(&buf[..take]).await.is_err() {
                    return End::Gone;
                }
                meter.down(take);
                stamp(&heard);
                if take < n {
                    return End::Close(1009, "session byte cap".into());
                }
            }
        }
    };
    let limit = {
        let (session, moved, heard, limits) = (session.clone(), moved.clone(), heard.clone(), limits.clone());
        async move {
            let mut kept = Instant::now();
            loop {
                tokio::time::sleep(TICK).await;
                let idle = started.elapsed().saturating_sub(Duration::from_millis(heard.load(Ordering::SeqCst)));
                if idle >= limits.idle {
                    return End::Close(1001, "idle timeout".into());
                }
                if started.elapsed() >= limits.session {
                    return End::Close(1001, "session time cap".into());
                }
                if moved.load(Ordering::SeqCst) >= limits.bytes {
                    return End::Close(1009, "session byte cap".into());
                }
                if kept.elapsed() >= limits.keepalive {
                    // An empty binary frame, which the client skips.
                    let _ = session.send_binary(&[]).await;
                    kept = Instant::now();
                }
            }
        }
    };
    let say = async {
        match says {
            true => count.say(&session).await,
            false => std::future::pending().await,
        }
    };
    // The way down, the count and the limits outlive the client's Close.
    tokio::pin!(down, limit, say);
    let end = tokio::select! {
        () = socket.stopped() => End::Restart,
        end = up => end,
        end = &mut down => end,
        end = &mut limit => end,
        never = &mut say => match never {},
    };
    let end = match (end, after) {
        // The target's writing side is shut; its answer still comes.
        (End::Client, AfterClose::Drains { idle, .. }) => {
            let quiet = until_quiet(started, started.elapsed(), &heard, idle);
            tokio::select! {
                () = socket.stopped() => End::Restart,
                end = &mut down => end,
                end = &mut limit => end,
                never = &mut say => match never {},
                end = quiet => end,
            }
        }
        (end, _) => end,
    };
    let words = match &end {
        End::Restart => format!("end close {} {}", stop::CODE, stop::REASON),
        End::Client => "end client".to_string(),
        End::Gone => "end gone: the client went with no Close".to_string(),
        End::Close(code, why) => format!("end close {code} {why}"),
    };
    ssh.event_of(&of, &words);
    if matches!(end, End::Restart) {
        // A partial frame holds the writer. Finish it before the Close.
        let restart = async {
            tokio::select! {
                biased;
                sent = session.send_close(stop::CODE, stop::REASON) => {
                    if sent.is_ok() {
                        closing(&session).await;
                    }
                }
                (_, _, never) = async { tokio::join!(down, limit, say) } => match never {},
            }
        };
        let _ = tokio::time::timeout(Duration::from_millis(stop::WAIT_MS), restart).await;
    } else if let End::Close(code, why) = end
        && session.send_close(code, &why).await.is_ok()
    {
        closing(&session).await;
    }
    // The session's one charge, at its end; a drop of this task charges it
    // too, as the meter's last holder goes.
    meter.settle();
}

/// The closing handshake after the road's Close: what the client still
/// sends is read until it lets the connection go, within [`CLOSE_WAIT`]. A
/// socket closed with bytes unread resets the connection, and a reset can
/// take the Close with it.
pub(super) async fn closing<S: AsyncRead + AsyncWrite + Send + 'static>(session: &RelaySession<S>) {
    let read = async {
        while session.read_frame().await.is_ok() {}
        // A frame over the bound gives its error again: its bytes too.
        session.discard().await;
    };
    let _ = tokio::time::timeout(CLOSE_WAIT, read).await;
}

/// The bytes of `n` that the session's cap still takes, charged at once:
/// each pump stops at the cap itself, as the tick of the limits would let a
/// fast target carry any amount past it.
fn charge(moved: &AtomicU64, n: usize, cap: u64) -> usize {
    let mut now = moved.load(Ordering::SeqCst);
    loop {
        let take = (n as u64).min(cap.saturating_sub(now));
        match moved.compare_exchange(now, now + take, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return take as usize,
            Err(seen) => now = seen,
        }
    }
}

/// Until the target was silent for `idle` since its last byte, or since the
/// client's Close at `closed_at`, each counted from `started`.
async fn until_quiet(started: Instant, closed_at: Duration, heard: &AtomicU64, idle: Duration) -> End {
    loop {
        // After the Close, only the target's bytes move `heard`.
        let last = Duration::from_millis(heard.load(Ordering::SeqCst)).max(closed_at);
        let due = started + last + idle;
        if Instant::now() >= due {
            return End::Close(1000, half_closed(idle));
        }
        tokio::time::sleep_until(due).await;
    }
}

/// The code of a Close's payload, 1005 for none.
fn close_code(payload: &[u8]) -> u16 {
    if payload.len() >= 2 { u16::from_be_bytes([payload[0], payload[1]]) } else { 1005 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(start_paused = true)]
    async fn restart_finishes_a_partial_frame_before_the_close() {
        partial_frame(true).await;
    }

    #[tokio::test(start_paused = true)]
    async fn restart_releases_a_writer_when_the_client_reads_no_more() {
        partial_frame(false).await;
    }

    async fn partial_frame(reads: bool) {
        let ssh = Arc::new(Ssh::new(vec![], Arc::new(pod_core::NoEvents)).unwrap());
        let wait = Duration::from_millis(pod_relay_core::stop::WAIT_MS);
        let (stream, mut peer) = tokio::io::duplex(32);
        let server = RelaySession::new(stream, vec![], None, wait * 10).as_server();
        let (_target, input) = tokio::io::duplex(32);
        let task = tokio::spawn(pump(
            Arc::new(server),
            (input, tokio::io::sink()),
            vec![7; READ],
            ssh.clone(),
            AfterClose::Ends,
            ssh.usage.meter("", false).unwrap(),
            Of::client(None),
        ));
        let first = peer.read_u8().await.unwrap();
        let client = RelaySession::new(peer, vec![first], None, wait);
        if !reads {
            let started = Instant::now();
            ssh.stop.run(wait).await;
            task.await.unwrap();
            assert!(started.elapsed() <= wait);
            return;
        }
        let read = async {
            let data = client.read_frame().await.unwrap();
            assert_eq!(data.payload, vec![7; READ]);
            let close = client.read_frame().await.unwrap();
            assert_eq!(close.opcode, frame::OPCODE_CLOSE);
            assert_eq!(pod_ws::session::close_code_and_reason(&close.payload), (Some(stop::CODE), stop::REASON.into()));
            drop(client);
        };
        let (ended, ()) = tokio::join!(biased; ssh.stop.run(wait), read);
        assert!(ended);
        task.await.unwrap();
    }

    #[test]
    fn the_cap_takes_what_is_left_and_no_more() {
        let moved = AtomicU64::new(0);
        assert_eq!(charge(&moved, 600, 1000), 600);
        assert_eq!(charge(&moved, 600, 1000), 400);
        assert_eq!(charge(&moved, 1, 1000), 0);
        assert_eq!((close_code(&[0x03, 0xe8, b'x']), close_code(&[])), (1000, 1005));
    }
}
