//! A client whose target takes no bytes, with the clock paused: stopped,
//! stopped with full buffers, slow, and one that sends with no end.

use std::future::pending;
use std::sync::Arc;

use pod_core::Class;
use pod_ws::frame::{OPCODE_BINARY, Role, encode_slice};
use pod_ws::{NoTally, server};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

use super::*;
use crate::carry::{Ended, Times, carry};

const DEAD: Duration = Duration::from_secs(60);
const PING: Duration = Duration::from_secs(20);

/// A connection whose target has room for 16 bytes: the raw stream of the
/// client, the far side of the target, and the task.
fn stands_still(room: usize, stall: Duration) -> (DuplexStream, DuplexStream, JoinHandle<Ended>) {
    shares(&Arc::new(Room::new(room)), stall)
}

/// [`stands_still`] with a room that other connections use too.
fn shares(room: &Arc<Room>, stall: Duration) -> (DuplexStream, DuplexStream, JoinHandle<Ended>) {
    let room = room.clone();
    let (near, far) = tokio::io::duplex(64 << 10);
    let (up, target) = tokio::io::duplex(16);
    let secs = Duration::from_secs;
    let times = Times { ping: PING, dead: DEAD, stall, linger: secs(5), drain: secs(0), close: secs(2) };
    let task = tokio::spawn(async move {
        let session = server::session(near, Vec::new(), None).holding_close_answer();
        carry(&session, up, &NoTally, times, &room, pending()).await
    });
    (far, target, task)
}

fn client(far: DuplexStream) -> RelaySession<DuplexStream> {
    RelaySession::new(far, Vec::new(), None, DEAD)
}

fn message() -> Vec<u8> {
    encode_slice(true, OPCODE_BINARY, &[7; 1000], Role::Client, [1, 2, 3, 4])
}

/// The connection of a stopped client ends long before its target is given
/// up, also when the buffers of the kernels hold a part of what it sent.
#[tokio::test(start_paused = true)]
async fn a_stopped_client_of_a_target_that_stands_still_is_dead() {
    for messages in [1, 500] {
        let start = Instant::now();
        let (far, _target, task) = stands_still(1 << 20, DEAD * 15);
        let (_unread, mut writes) = tokio::io::split(far);
        // The task stands for the send buffer of the stopped client.
        let kernel = tokio::spawn(async move {
            let _ = writes.write_all(&message().repeat(messages)).await;
            writes
        });
        let ended = task.await.unwrap();
        assert_eq!((ended.why, ended.failure.unwrap().class), ("client_dead", Class::Timeout), "{messages}");
        let took = start.elapsed();
        assert!(took >= DEAD && took <= DEAD * 5 / 2, "{messages}: {took:?}");
        drop(kernel.await);
    }
}

/// A stopped client that sent `messages`: the reading half of its stream, and
/// the task that stands for the send buffer of its kernel.
fn stopped(far: DuplexStream, messages: usize) -> (impl Sized, JoinHandle<impl Sized>) {
    let (unread, mut writes) = tokio::io::split(far);
    let kernel = tokio::spawn(async move {
        let _ = writes.write_all(&message().repeat(messages)).await;
        writes
    });
    (unread, kernel)
}

/// Stopped clients that sent more together than the room holds, and less than
/// it each: every one is judged by itself, and gives its share to the next.
#[tokio::test(start_paused = true)]
async fn stopped_clients_that_fill_the_room_together_are_all_dead() {
    for clients in [3, 5] {
        // 500 messages are 504000 bytes: the room holds two of them.
        let (start, room) = (Instant::now(), Arc::new(Room::new(1_200_000)));
        let mut held = Vec::new();
        let mut tasks = Vec::new();
        for _ in 0..clients {
            let (far, target, task) = shares(&room, DEAD * 15);
            held.push((stopped(far, 500), target));
            tasks.push(task);
        }
        for task in tasks {
            assert_eq!(task.await.unwrap().why, "client_dead", "{clients} clients");
        }
        assert!(start.elapsed() <= DEAD * 5, "{clients}: {:?}", start.elapsed());
        assert_eq!(room.free.load(Ordering::SeqCst), 1_200_000);
    }
}

/// With memory for all of them, stopped clients are read at one time, and each
/// one is dead soon after its time, however much it sent.
#[tokio::test(start_paused = true)]
async fn stopped_clients_are_all_dead_in_their_time_where_memory_is_free() {
    let (start, room) = (Instant::now(), Arc::new(Room::new(MOST + 8 * 504_000 + READ * 8)));
    let mut held = Vec::new();
    let mut tasks = Vec::new();
    for _ in 0..8 {
        let (far, target, task) = shares(&room, DEAD * 15);
        held.push((stopped(far, 500), target));
        tasks.push(task);
    }
    for task in tasks {
        assert_eq!(task.await.unwrap().why, "client_dead");
    }
    assert!(start.elapsed() >= DEAD && start.elapsed() <= DEAD * 3 / 2, "{:?}", start.elapsed());
}

/// Past the part that is always there, the clients have a quarter of the free
/// memory of the host at most, and the client with the turn has no more.
#[test]
fn the_room_grows_with_the_free_memory_of_the_host() {
    let room = Room::new(MOST + MORE);
    let left = |mib: u64| move || mib << 20;
    assert!(room.spares(MOST, left(0)));
    assert!(!room.spares(MOST + 1, left(0)));
    for (mib, more, fits) in [(40, 10 << 20, true), (40, 11 << 20, false), (4096, MORE, true)] {
        *room.host.lock().unwrap() = None;
        assert_eq!(room.spares(MOST + more, left(mib)), fits, "{mib} MiB free, {more} bytes more");
    }
    let mut share = Share { room: &room, bytes: 0 };
    assert!(share.hold(MOST + MORE));
    let mut other = Share { room: &room, bytes: 0 };
    assert!(!other.hold_to_read(1, true));
    share.hold(MORE);
    assert!(!other.hold_past(1, MOST) && other.hold(1), "the last part is for the turn");
}

/// While one client fills the room with no end, a stopped client that sent
/// little is dead after its time, and a quiet one that answers the pings lives.
#[tokio::test(start_paused = true)]
async fn a_full_room_does_not_hide_a_client_with_nothing_left() {
    let room = Arc::new(Room::new(128 << 10));
    let (far, _first, flooded) = shares(&room, DEAD * 10);
    let flood = RelaySession::new(far, Vec::new(), None, DEAD * 20);
    let load = tokio::spawn(async move {
        while flood.send_binary(&[7; 10_000]).await.is_ok() {
            sleep(Duration::from_millis(10)).await;
        }
    });
    // The room is full from here on.
    sleep(DEAD * 2).await;
    assert!(room.free.load(Ordering::SeqCst) < READ);
    let start = Instant::now();
    let (far, _second, dead) = shares(&room, DEAD * 15);
    let _quiet = stopped(far, 1);
    let (far, _third, lives) = shares(&room, DEAD * 15);
    let client = client(far);
    client.send_binary(&[7; 1000]).await.unwrap();
    let reads = tokio::spawn(async move { client.read_frame().await.map(drop) });
    assert_eq!(dead.await.unwrap().why, "client_dead");
    assert!(start.elapsed() <= DEAD * 5 / 2, "{:?}", start.elapsed());
    assert!(!lives.is_finished() && !flooded.is_finished());
    sleep(DEAD * 4).await;
    assert!(!lives.is_finished() && !reads.is_finished());
    assert_eq!(flooded.await.unwrap().why, "target_stalled");
    load.await.unwrap();
}

/// A client that stands still for less than its time, again and again, keeps
/// its connection, and its bytes reach the target in the end.
#[tokio::test(start_paused = true)]
async fn a_client_that_stands_still_for_less_than_its_time_lives() {
    let (far, mut target, task) = stands_still(1 << 20, DEAD * 15);
    let client = client(far);
    client.send_binary(&[7; 1000]).await.unwrap();
    for _ in 0..12 {
        sleep(DEAD - Duration::from_secs(10)).await;
        // The read answers each ping that waits.
        assert!(timeout(Duration::from_secs(1), client.read_frame()).await.is_err());
        assert!(!task.is_finished());
    }
    let mut got = [0; 1000];
    target.read_exact(&mut got).await.unwrap();
    assert_eq!(got, [7; 1000]);
    client.send_close(1000, "").await.unwrap();
    // The Close comes to the target before the target ends its side: else
    // both ends are ready at one time.
    assert_eq!(target.read_to_end(&mut Vec::new()).await.unwrap(), 0);
    drop(target);
    assert_eq!(task.await.unwrap().why, "client_closed");
}

/// The pings of the server go on while the target stands still, so that a
/// client that counts each byte as life waits for it. The ping of the client
/// has its pong once the target goes on.
#[tokio::test(start_paused = true)]
async fn the_pings_go_on_while_the_target_stands_still() {
    let (far, mut target, _task) = stands_still(1 << 20, DEAD * 15);
    let client = client(far);
    client.send_binary(&[7; 1000]).await.unwrap();
    client.send_ping(b"there?").await.unwrap();
    for n in 1..=30 {
        assert!(timeout(PING, client.read_frame()).await.is_err());
        assert!(client.last_heard().elapsed() <= PING + Duration::from_secs(1), "no ping in the time {n}");
    }
    assert!(client.frames_received() >= 28, "{}", client.frames_received());
    assert_eq!(client.pongs_received(), 0);
    target.read_exact(&mut [0; 1000]).await.unwrap();
    assert!(timeout(PING, client.read_frame()).await.is_err());
    assert_eq!(client.pongs_received(), 1);
}

/// A client that sent more than the memory for it holds is not judged: it
/// keeps its connection until the target is given up.
#[tokio::test(start_paused = true)]
async fn a_client_that_cannot_be_read_to_its_end_is_not_judged() {
    let start = Instant::now();
    let (far, _target, task) = stands_still(128 << 10, DEAD * 6);
    // Its write waits for longer than the test: a client that gives up a write
    // and leaves is lost.
    let client = RelaySession::new(far, Vec::new(), None, DEAD * 20);
    let load = tokio::spawn(async move {
        while client.send_binary(&[7; 10_000]).await.is_ok() {
            // The paused clock moves only while each task waits.
            sleep(Duration::from_millis(10)).await;
        }
    });
    assert_eq!(task.await.unwrap().why, "target_stalled");
    assert!(start.elapsed() >= DEAD * 6);
    load.await.unwrap();
}

/// Two connections share the room, and each gives back what it held.
#[test]
fn a_share_of_the_room_comes_back() {
    let room = Room::new(10);
    let (mut one, mut two) = (Share { room: &room, bytes: 0 }, Share { room: &room, bytes: 0 });
    assert!(one.hold(6) && !two.hold(5) && two.hold(4));
    assert!(one.hold(5) && two.hold(5) && !one.hold(6));
    drop(one);
    assert!(two.hold(10));
    drop(two);
    assert_eq!(room.free.load(Ordering::SeqCst), 10);
}
