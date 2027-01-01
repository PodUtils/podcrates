//! The application's bytes out, as `DATA` for the writer, within the room of
//! the replay buffer and the window of the link's road.

use std::sync::Mutex;

use std::sync::Arc;

use pod_ws::{Body, Pool, Reads};
use tokio::io::AsyncRead;
use tokio::sync::{Notify, mpsc};

use super::super::cause;
use super::super::link::{HEAD, Link};
use super::super::round_trip::data_end;
use super::outbox::Outbox;
use super::stall::{UpWait, Waits};
use super::{End, Watch, lock};

/// The end of the first record in `records`: a type byte, a 32-bit length,
/// the body.
fn first_record(records: &[u8]) -> usize {
    match records.get(1..5) {
        Some(len) => (5 + u32::from_be_bytes([len[0], len[1], len[2], len[3]]) as usize).min(records.len()),
        None => records.len(),
    }
}

/// Wait until `fits` holds of the session's state: each acknowledgement
/// looks again.
async fn until(state: &Mutex<Link>, room: &Notify, fits: impl Fn(&Link) -> bool) {
    loop {
        // Asked for before the check, so that an `ACK` between the two is
        // not missed.
        let freed = room.notified();
        let fit = fits(&lock(state));
        if fit {
            return;
        }
        freed.await;
    }
}

/// The application's bytes out, as `DATA` for the writer: first the records
/// of a resume (`again`), a record at a time, then the application's new
/// bytes. `None` when the application ended them, which `CLOSE` or `END`
/// then says, else why the session cannot go on. It reads only what
/// the replay buffer has room for, and what the window of `watch` lets the
/// link carry with no acknowledgement, and waits for an acknowledgement when
/// it has none. It reads nothing while the hold of `watch` is on: those
/// bytes go on the new link of the move. A byte read is in the buffer before
/// any await, so a link that ends loses none. An application that `ended`
/// its bytes on an earlier link is not read again: its end goes again after
/// the records of the resume.
pub(super) async fn run<R>(
    app: &mut R,
    again: Vec<u8>,
    data: mpsc::Sender<Body>,
    state: &Mutex<Link>,
    (room, waits, outbox): (&Notify, &Waits, &Outbox),
    watch: &Watch,
    ended: bool,
) -> Option<End>
where
    R: AsyncRead + Unpin,
{
    // The records of a resume are in the replay buffer already: a link that
    // ends before they go out loses none, and the next resume sends them.
    // Each waits for the window: a buffer filled on another road can hold
    // more than this link may carry at once.
    let mut rest = &again[..];
    while !rest.is_empty() {
        let end = first_record(rest);
        let record = &rest[..end];
        waits.up(UpWait::Again);
        until(state, room, |link| link.again_fits(record, watch.window_now())).await;
        if let Some(end) = data_end(record) {
            let size = record.len() - HEAD;
            watch.sending(state, outbox, (end - size as u64, end), size >= watch.chunk());
        }
        waits.up(UpWait::Writer);
        if data.send(record.to_vec().into()).await.is_err() {
            return std::future::pending().await;
        }
        rest = &rest[end..];
    }
    // They can be a whole window, and the link can live for days.
    drop(again);
    // An input that ended may not end twice (a terminal waits again).
    if ended {
        waits.up(UpWait::Done);
        return None;
    }
    // One buffer for a record, from the read to the link: its head goes into
    // the room in front of the bytes, and the writer gives it back.
    let mut reads = Reads::new(Arc::new(Pool::default()), watch.chunk());
    loop {
        let space = loop {
            // Asked for before the check, so that an `ACK` between the two is
            // not missed.
            let freed = room.notified();
            let space = lock(state).room_within(watch.window_now());
            if space > 0 {
                break space;
            }
            waits.up(UpWait::Room);
            freed.await;
        };
        if watch.hold.on() {
            waits.up(UpWait::Hold);
            watch.hold.until(false).await;
            continue;
        }
        waits.up(UpWait::Target);
        // A read is cancel safe: a hold that starts while it waits leaves
        // the bytes in the application's pipe.
        let read = tokio::select! {
            biased;
            () = watch.hold.until(true) => continue,
            read = reads.next_within(app, space) => read,
        };
        let mut bytes = match read {
            Ok(bytes) if bytes.is_empty() => {
                waits.up(UpWait::Done);
                return None;
            }
            // No end of one direction: the application is gone, and the
            // session ends with `CLOSE`.
            Err(e) => {
                lock(state).app_failed(cause::read_failed(&e));
                return None;
            }
            Ok(bytes) => bytes,
        };
        let n = bytes.len();
        let head = match lock(state).head_for(&bytes) {
            Ok(head) => head,
            Err(e) => return Some(End::Broken(e)),
        };
        bytes.prepend(&head);
        let end = lock(state).sent();
        watch.sending(state, outbox, (end - n as u64, end), n == watch.chunk());
        waits.up(UpWait::Writer);
        if data.send(bytes).await.is_err() {
            // The writer is gone, and its own end ends the link.
            return std::future::pending().await;
        }
    }
}
