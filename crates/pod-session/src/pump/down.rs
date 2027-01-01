//! The peer's records in, until the link or the session ends. The reader
//! never writes to the link: an answer or an acknowledgement waits in the
//! outbox for the writer, so the reader goes on reading while the
//! writer waits for room on the link. It goes on reading while the
//! application is slow too: the peer's acknowledgements free this
//! side's replay buffer, and an application that waits for this side's own
//! bytes (an echo, a shell) would otherwise wait on a reader that waits on
//! it, until the link was taken for dead.
//!
//! The peer's `END` shuts the application's write side once it has
//! each byte before the end, and the reader goes on: the application's own
//! bytes still go, and the peer's acknowledgements of them still come.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::Notify;
use tokio::time::Instant;

use super::super::cause;
use super::super::decode::Decoder;
use super::super::hearing::Hearing;
use super::super::link::{Event, Link};
use super::super::record::Record;
use super::super::replay::MAX_CAPACITY;
use super::outbox::Outbox;
use super::{ACK_DELAY, End, Watch, lock};

/// The most bytes held for a slow application before the link is no longer
/// read, where the settings give no bound ([`crate::Settings::hold`]). An
/// acknowledgement, and the offset of a resume, cover the bytes written, so a peer
/// with a replay buffer sends at most its window past them, and twice the largest
/// window is never met; a peer with no replay buffer meets it, and waits.
const HOLD_MAX: usize = 2 * MAX_CAPACITY + (1 << 20);
/// The bytes of one read of the link while they come, and of the read that waits
/// with none before it.
const READ: usize = 64 * 1024;
const FIRST_READ: usize = 4 * 1024;

/// `n` bytes from the front reached the application.
fn taken(undelivered: &mut VecDeque<u8>, n: usize) {
    undelivered.drain(..n);
    if undelivered.is_empty() && undelivered.capacity() > MAX_CAPACITY {
        *undelivered = VecDeque::new();
    }
}

/// Room for `more` bytes: twice the memory at each growth, and no more than `most`
/// where the bytes fit it.
fn grow(undelivered: &mut VecDeque<u8>, more: usize, most: usize) {
    let after = undelivered.len() + more;
    if after > undelivered.capacity() {
        let to = (2 * undelivered.capacity()).min(most).max(after);
        undelivered.reserve_exact(to - undelivered.len());
    }
}

/// Write the bytes kept for the application in steps that a cancel cannot
/// cut: each byte written leaves the buffer before the next await.
async fn deliver<W: AsyncWrite + Unpin>(
    app: &mut W,
    undelivered: &mut VecDeque<u8>,
    state: &Mutex<Link>,
) -> std::io::Result<()> {
    while !undelivered.is_empty() {
        let n = app.write(undelivered.as_slices().0).await?;
        if n == 0 {
            return Err(std::io::ErrorKind::WriteZero.into());
        }
        taken(undelivered, n);
        lock(state).holding(undelivered.len() as u64);
    }
    app.flush().await
}

/// The end `end`, once the bytes held for the application reached it: the
/// peer's last bytes before a `CLOSE`, and each byte before a broken record.
/// An application that stopped reading has ended the session on its side,
/// and its own end says why.
async fn after_delivery<W: AsyncWrite + Unpin>(
    app: &mut W,
    undelivered: &mut VecDeque<u8>,
    state: &Mutex<Link>,
    end: End,
) -> End {
    match deliver(app, undelivered, state).await {
        Ok(()) => end,
        Err(e) => app_write_failed(state, &e),
    }
}

/// The end of a session whose application stopped taking bytes: the `CLOSE`
/// says why.
fn app_write_failed(state: &Mutex<Link>, e: &std::io::Error) -> End {
    lock(state).app_failed(cause::write_failed(e));
    End::LocalEnd
}

/// What happened while the reader waited.
enum Next {
    Wrote(std::io::Result<usize>),
    Read(std::io::Result<usize>),
    AckDue,
    /// Nothing came for a time ([`pod_ws::body::REST`]).
    Rest,
}

/// Limit the wait for a record. Once CLOSE arrives, only the application can hold delivery.
pub(super) async fn remaining(
    read: impl Future<Output = End>,
    closed: &Notify,
    stop: &Notify,
    limit: std::time::Duration,
) -> Option<End> {
    tokio::pin!(read);
    let until_close = async {
        tokio::select! {
            biased;
            end = &mut read => Some(end),
            () = closed.notified() => Some(read.await),
            () = tokio::time::sleep(limit) => None,
        }
    };
    tokio::select! {
        end = until_close => end,
        _ = stop.notified() => Some(End::Stopped),
    }
}

/// Read the link until it ends, and give the application each new byte.
/// `heard` is when the far end's last bytes came on this link; `hearing`,
/// the same across the session's links, for a notice of silence.
/// `shut`, across the session's links too, is whether the application's
/// write side is shut after the peer's `END`.
#[allow(clippy::too_many_arguments)]
pub(super) async fn run<W, R>(
    app: &mut W,
    link: &mut R,
    mut decoder: Decoder,
    outbox: &Outbox,
    state: &Mutex<Link>,
    (room, waits): (&Notify, &super::stall::Waits),
    undelivered: &mut VecDeque<u8>,
    heard: &Mutex<Instant>,
    hearing: &Hearing,
    watch: &Watch,
    shut: &mut bool,
    closed: &Notify,
) -> End
where
    W: AsyncWrite + Unpin,
    R: AsyncRead + Unpin,
{
    let hold = if watch.held == 0 { HOLD_MAX } else { watch.held };
    let mut buf = vec![0u8; FIRST_READ];
    // When the buffers go, if no byte comes before.
    let mut rest_at: Option<Instant> = None;
    // When the bytes not yet acknowledged must be.
    let mut ack_at: Option<Instant> = None;
    // This link's round trip is its own: the last link's road may not be its
    // road.
    hearing.new_link();
    if decoder.buffered() > 0 {
        lock(state).first_bytes_came_early();
    }
    loop {
        loop {
            let record = match decoder.next() {
                Ok(Some(record)) => record,
                Ok(None) => break,
                Err(e) => {
                    let end = End::Broken(lock(state).fail(e.into()));
                    return after_delivery(app, undelivered, state, end).await;
                }
            };
            let acknowledges = matches!(record, Record::Ack { .. } | Record::Pong { .. });
            if acknowledges {
                for sample in outbox.answered(&record).into_iter().flatten() {
                    hearing.timed(sample);
                }
            }
            let mut pong = None;
            if let Record::Pong { value, .. } = record {
                outbox.ponged(value);
                pong = Some(value);
            }
            // The bytes held are said under the same lock as the record, so
            // that no acknowledgement in between covers bytes not written.
            let event = {
                let mut link = lock(state);
                let event = match record {
                    // A held link acknowledges no new byte, also in a `PONG`
                    // (`super::Hold`).
                    Record::Ping { value } if watch.hold.on() => Ok(Event::Reply(link.pong_held(value))),
                    record => link.on_record(record),
                };
                if let Ok(Event::Deliver(bytes)) = &event {
                    link.holding((undelivered.len() + bytes.len()) as u64);
                }
                event
            };
            match event {
                // Held for the application, which takes it below, while the
                // link is read on.
                Ok(Event::Deliver(bytes)) => {
                    grow(undelivered, bytes.len(), hold);
                    undelivered.extend(&bytes);
                    decoder.recycle(bytes);
                }
                Ok(Event::Reply(record)) => outbox.reply(record),
                Ok(Event::Closed(reason)) => {
                    closed.notify_one();
                    return after_delivery(app, undelivered, state, End::Closed(reason)).await;
                }
                Ok(Event::Retired) => return End::Retired,
                // The peer's bytes ended; after this side's own `END`, its
                // `CLOSE` is due, and the session is closing.
                Ok(Event::Ended { closes }) => {
                    if closes {
                        watch.app_ended.store(true, Ordering::SeqCst);
                        outbox.close_after_end();
                    }
                }
                Ok(Event::Nothing) => {}
                Err(e) => return after_delivery(app, undelivered, state, End::Broken(e)).await,
            }
            if acknowledges {
                watch.acknowledged(state, outbox, pong);
                room.notify_one();
            }
        }
        // The application has each byte before the peer's end: no more come,
        // so its write side is shut, once, on whichever link it happens.
        if !*shut && undelivered.is_empty() && lock(state).peer_ended() {
            *shut = true;
            let _ = app.shutdown().await;
        }
        // 64 KiB or more written, or half the window of the road where that
        // is less (T-1452): acknowledged at the writer's next turn; fewer:
        // after the delay, unless an `ACK` already waits for the writer.
        if lock(state).ack_due_within(watch.window) {
            ack_at = None;
            outbox.ack();
        } else if ack_at.is_none() && !outbox.acking() && lock(state).ack_pending() {
            ack_at = Some(Instant::now() + ACK_DELAY);
        }
        // Bytes that wait for the application start a wait of their own.
        if !undelivered.is_empty() {
            waits.holding();
        }
        let reading = undelivered.len() < hold;
        // The application first: bytes wait here only while it is slow.
        let next = tokio::select! {
            biased;
            wrote = app.write(undelivered.as_slices().0), if !undelivered.is_empty() => Next::Wrote(wrote),
            read = link.read(&mut buf), if reading => Next::Read(read),
            () = sleep_until_some(ack_at) => Next::AckDue,
            () = sleep_until_some(rest_at), if undelivered.is_empty() => Next::Rest,
        };
        match next {
            Next::Wrote(Ok(n)) if n > 0 => {
                taken(undelivered, n);
                waits.took(n, undelivered.len());
                lock(state).holding(undelivered.len() as u64);
                if undelivered.is_empty()
                    && let Err(e) = app.flush().await
                {
                    return app_write_failed(state, &e);
                }
            }
            // An application that stopped reading has ended the session on
            // its side; its own end says why.
            Next::Wrote(Err(e)) => return app_write_failed(state, &e),
            Next::Wrote(Ok(_)) => return app_write_failed(state, &std::io::ErrorKind::WriteZero.into()),
            Next::AckDue => {
                ack_at = None;
                if lock(state).ack_pending() {
                    outbox.ack();
                }
            }
            // An idle session holds no buffer of the bytes that it carried.
            Next::Rest => {
                (rest_at, buf) = (None, vec![0u8; FIRST_READ]);
                decoder.rest();
                *undelivered = VecDeque::new();
                lock(state).rest();
            }
            Next::Read(Ok(0)) => return End::Lost(None),
            Next::Read(Ok(n)) => {
                *lock(heard) = Instant::now();
                hearing.heard();
                watch.count(n as u64);
                decoder.push(&buf[..n]);
                rest_at = Some(Instant::now() + pod_ws::body::REST);
                if n == FIRST_READ {
                    buf.resize(READ, 0);
                }
            }
            Next::Read(Err(e)) => return End::Lost(Some(e)),
        }
    }
}

/// The time `at`, or never.
async fn sleep_until_some(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drained_window_has_room_for_the_next_one() {
        let window = 8 << 20;
        let mut bytes = VecDeque::from(vec![7; window]);
        taken(&mut bytes, window);
        assert!(bytes.is_empty());
        assert_eq!(bytes.capacity(), window);
    }

    #[test]
    fn the_bytes_held_take_no_more_memory_than_their_bound() {
        let (most, mut bytes) = (5 << 20, VecDeque::new());
        while bytes.len() < most {
            grow(&mut bytes, 1 << 16, most);
            bytes.extend(&[7; 1 << 16]);
        }
        assert_eq!(bytes.capacity(), most);
    }
}
