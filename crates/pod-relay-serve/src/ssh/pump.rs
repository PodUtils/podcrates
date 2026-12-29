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
    let restart = || End::Close(stop::CODE, stop::REASON.into());
    // The way down, the count and the limits outlive the client's Close.
    tokio::pin!(down, limit, say);
    // Whether the way down and the limits came to their end.
    let (mut down_over, mut limit_over) = (false, false);
    let end = tokio::select! {
        () = socket.stopped() => restart(),
        end = up => end,
        end = &mut down => { down_over = true; end }
        end = &mut limit => { limit_over = true; end }
        never = &mut say => match never {},
    };
    let end = match (end, after) {
        // The target's writing side is shut; its answer still comes.
        (End::Client, AfterClose::Drains { idle, .. }) => {
            let quiet = until_quiet(started, started.elapsed(), &heard, idle);
            tokio::select! {
                () = socket.stopped() => restart(),
                end = &mut down => { down_over = true; end }
                end = &mut limit => { limit_over = true; end }
                never = &mut say => match never {},
                end = quiet => end,
            }
        }
        (end, _) => end,
    };
    let words = match &end {
        End::Client => "end client".to_string(),
        End::Gone => "end gone: the client went with no Close".to_string(),
        End::Close(code, why) => format!("end close {code} {why}"),
    };
    ssh.event_of(&of, &words);
    if let End::Close(code, why) = end {
        // A frame that went in part holds the way out: its sender goes on, so
        // that the Close can go after it.
        let senders = async {
            let down = async {
                if !down_over {
                    down.await;
                }
            };
            let limit = async {
                if !limit_over {
                    limit.await;
                }
            };
            tokio::join!(down, limit, say).2
        };
        let told = async {
            let sent = tokio::select! {
                biased;
                sent = session.send_close(code, &why) => sent,
                never = senders => match never {},
            };
            if sent.is_ok() {
                closing(&session).await;
            }
        };
        // A planned stop waits no longer than its own bound, also for a Close
        // of another cause.
        let stopped = async {
            socket.stopped().await;
            tokio::time::sleep(Duration::from_millis(stop::WAIT_MS)).await;
        };
        tokio::select! {
            () = told => {}
            () = stopped => {}
        }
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
    use tokio::io::DuplexStream;
    use tokio::task::JoinHandle;

    use super::*;

    /// The write bound of the sessions of these tests: more than a planned
    /// stop has.
    const WRITE: Duration = Duration::from_millis(10 * stop::WAIT_MS);

    /// A pump whose first frame went in part: its client, which read one byte
    /// of the frame, and its task. The target says nothing more.
    async fn part_of_a_frame(ssh: &Arc<Ssh>) -> (RelaySession<DuplexStream>, JoinHandle<()>) {
        let (stream, mut peer) = tokio::io::duplex(32);
        let server = RelaySession::new(stream, vec![], None, WRITE).as_server();
        let (meter, ssh) = (ssh.usage.meter("", false).unwrap(), ssh.clone());
        let task = tokio::spawn(async move {
            let (_target, input) = tokio::io::duplex(32);
            let halves = (input, tokio::io::sink());
            pump(Arc::new(server), halves, vec![7; READ], ssh, AfterClose::Ends, meter, Of::client(None)).await;
        });
        let first = peer.read_u8().await.unwrap();
        (RelaySession::new(peer, vec![first], None, WRITE), task)
    }

    /// The whole frame, then the Close with `code` and `reason`.
    async fn hears(client: RelaySession<DuplexStream>, code: u16, reason: &str) {
        assert_eq!(client.read_frame().await.unwrap().payload, vec![7; READ]);
        let close = client.read_frame().await.unwrap();
        assert_eq!(close.opcode, frame::OPCODE_CLOSE);
        assert_eq!(pod_ws::session::close_code_and_reason(&close.payload), (Some(code), reason.into()));
    }

    fn ssh() -> Ssh {
        Ssh::new(vec![], Arc::new(pod_core::NoEvents)).unwrap()
    }

    #[tokio::test(start_paused = true)]
    async fn restart_finishes_a_partial_frame_before_the_close() {
        let ssh = Arc::new(ssh());
        let (client, task) = part_of_a_frame(&ssh).await;
        let wait = Duration::from_millis(stop::WAIT_MS);
        let (ended, ()) = tokio::join!(biased; ssh.stop.run(wait), hears(client, stop::CODE, stop::REASON));
        assert!(ended);
        task.await.unwrap();
    }

    /// Each session waits for itself: many of them take the time of one.
    #[tokio::test(start_paused = true)]
    async fn restart_waits_no_longer_for_many_clients_that_read_no_more() {
        let ssh = Arc::new(ssh());
        let mut held = Vec::new();
        for _ in 0..200 {
            held.push(part_of_a_frame(&ssh).await);
        }
        let (started, wait) = (Instant::now(), Duration::from_millis(stop::WAIT_MS));
        ssh.stop.run(wait).await;
        for (_client, task) in held {
            task.await.unwrap();
        }
        assert!(started.elapsed() <= wait + Duration::from_millis(10), "{:?}", started.elapsed());
    }

    /// The Close of a limit goes after the frame that went in part, too.
    #[tokio::test(start_paused = true)]
    async fn the_time_cap_finishes_a_partial_frame_before_the_close() {
        let mut ssh = ssh();
        ssh.limits.session = Duration::from_secs(1);
        let (client, task) = part_of_a_frame(&Arc::new(ssh)).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        hears(client, 1001, "session time cap").await;
        task.await.unwrap();
    }

    /// A stop that comes while the Close of another cause waits for a client
    /// that reads no more ends the session within the stop's bound.
    #[tokio::test(start_paused = true)]
    async fn a_stop_bounds_the_close_of_another_cause() {
        let mut ssh = ssh();
        ssh.limits.session = Duration::from_secs(1);
        let ssh = Arc::new(ssh);
        let (_client, task) = part_of_a_frame(&ssh).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let (started, wait) = (Instant::now(), Duration::from_millis(stop::WAIT_MS));
        ssh.stop.run(wait).await;
        task.await.unwrap();
        assert!(started.elapsed() <= wait + Duration::from_millis(10), "{:?}", started.elapsed());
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
