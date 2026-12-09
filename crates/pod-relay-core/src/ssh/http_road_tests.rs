use serde_json::json;

use super::*;

const WIRE: Wire = Wire { batch_max: 256 * 1024, down_max: 1 << 20, wait_max_ms: 25_000 };
const BOUNDS: Bounds = Bounds { idle_ms: 180_000, session_ms: 43_200_000, bytes: 10 };

#[test]
fn a_copy_takes_both_halves_of_the_ring() {
    let mut down: VecDeque<u8> = VecDeque::with_capacity(8);
    down.extend(b"xxxxabcd");
    down.drain(..4);
    down.extend(b"efgh");
    assert_eq!(copy_out(&down, 0, 100), b"abcdefgh");
    assert_eq!(copy_out(&down, 2, 4), b"cdef");
    assert_eq!(copy_out(&down, 6, 1), b"g");
    assert_eq!(copy_out(&down, 3, 0), b"");
}

#[test]
fn a_key_is_held_to_its_digest_alone() {
    let key = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJ-_01234";
    assert!(same(&digest(key), &digest(key)));
    assert!(!same(&digest(key), &digest("abcdefghijklmnopqrstuvwxyzABCDEFGHIJ-_01235")));
    let (id, key) = drawn(&[7u8; DRAWN]);
    assert_eq!((id.len(), key.len()), (32, 43));
    assert!(id.bytes().all(|b| b.is_ascii_hexdigit()));
    assert!(key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'), "{key}");
}

/// The limits that `/relays.json` names are the ones that the role holds,
/// so that a client that reads them meets no other.
#[test]
fn the_limits_are_the_ones_the_role_holds() {
    let l = limits(&WIRE);
    assert_eq!(l["paths"], json!(["/v1/http/open/", "/v1/http/s/", "/v1/http/one/"]));
    assert_eq!(l["forms"], json!(["split", "serial", "one"]));
    assert_eq!(l["layer_paths"], json!(["/v1/http/open-layer/", "/v1/http/one-layer/"]));
    assert_eq!(l["batch_max_bytes"], json!(256 * 1024), "no node in front of the role");
    assert_eq!((&l["window_batches"], &l["hold_ms"]), (&json!(8), &json!(10_000)));
    assert_eq!((&l["down_window_bytes"], &l["down_max_bytes"]), (&json!(2 << 20), &json!(1 << 20)));
    assert_eq!((&l["wait_max_ms"], &l["absent_ms"]), (&json!(25_000), &json!(60_000)));
    assert_eq!((&l["kept_ended_ms"], &l["sessions_max"]), (&json!(60_000), &json!(256)));
    let open = opened("ab", "cd", &WIRE);
    assert_eq!(
        open,
        json!({"session": "ab", "key": "cd", "batch_max": 262144, "wait_max_ms": 25000,
                            "down_max": 1048576, "forms": ["split", "serial"]})
    );
}

#[test]
fn the_offsets_down_forget_what_came_and_refuse_what_did_not() {
    let mut flow = Flow::new(0);
    assert_eq!(flow.charge(5, u64::MAX, 1), 5);
    flow.push_down(b"hello");
    assert_eq!(flow.ready(0, None), Some(Ready::Bytes));
    assert_eq!(flow.take_from(1, 3), b"ell");
    assert_eq!(flow.ack(2), Ok(()));
    assert_eq!(flow.take_from(2, 100), b"llo");
    assert_eq!(flow.take_from(1, 100), b"", "an offset that was acknowledged");
    assert_eq!(flow.ack(1), Err("http: the offset 1 is before 2, which came".into()));
    assert_eq!(flow.ack(6), Err("http: the offset 6 is past 5, the bytes sent".into()));
    assert_eq!(flow.ready(5, None), None, "nothing yet: the answer waits");
    flow.target_ended = true;
    assert_eq!(flow.ready(5, None), Some(Ready::Done));
    assert_eq!(flow.ready(4, None), Some(Ready::Bytes), "the bytes due go before the end");
    let older = flow.newest();
    flow.newest();
    assert_eq!(flow.ready(0, Some(older)), Some(Ready::Nothing), "a newer answer took over");
    assert!(flow.end(1000, "target closed".into(), 9));
    assert!(!flow.end(1011, "later".into(), 10), "a session ends once");
    assert_eq!(flow.ended(), Some(&(1000, "target closed".to_string())));
    assert_eq!((flow.ready(5, None), flow.down_total()), (Some(Ready::Ended), 5));
    assert_eq!(flow.room(), None);
}

#[test]
fn the_cap_and_the_limits_end_a_session_and_the_table_forgets_it() {
    let mut flow = Flow::new(0);
    assert_eq!(flow.charge(8, BOUNDS.bytes, 1), 8);
    assert_eq!(flow.charge(8, BOUNDS.bytes, 2), 2, "the cap's bytes and not one more");
    assert_eq!(flow.watch(3, 0, &BOUNDS), Watch::End(1009, "session byte cap"));
    let wide = Bounds { bytes: u64::MAX, ..BOUNDS };
    assert_eq!(flow.watch(ABSENT_MS + 1, 0, &wide), Watch::End(1001, "client gone"));
    flow.asked(ABSENT_MS);
    assert_eq!(flow.watch(ABSENT_MS + 1, 0, &wide), Watch::Go);
    assert_eq!(flow.watch(wide.idle_ms + 2, 0, &wide), Watch::End(1001, "idle timeout"));
    let short = Bounds { session_ms: 5, ..wide };
    assert_eq!(flow.watch(5, 0, &short), Watch::End(1001, "session time cap"));
    flow.end(1001, "idle timeout".into(), 100);
    assert_eq!(flow.watch(100 + KEPT_ENDED_MS - 1, 0, &wide), Watch::Go, "an end still answers");
    assert_eq!(flow.watch(100 + KEPT_ENDED_MS, 0, &wide), Watch::Forget);
}

#[test]
fn a_last_batch_takes_its_total_and_a_chunk_its_size() {
    assert_eq!(total_of(false, Some(3)), Ok(None));
    assert_eq!(total_of(true, Some(3)), Ok(Some(3)));
    assert_eq!(total_of(true, None), Err("http: a last batch takes total=BYTES"));
    assert_eq!(chunk(b"hello"), b"5\r\nhello\r\n");
    assert_eq!(chunk_size("1a;ext=1"), Ok(26));
    assert_eq!(chunk_size("zz"), Err("a chunk's size \"zz\"".into()));
}

/// A planned stop waits until an answer told the client of the end; an
/// answer before the end tells nothing.
#[test]
fn an_end_is_told_only_by_an_answer_after_it() {
    let mut flow = Flow::new(0);
    flow.tell();
    assert!(!flow.told(), "no end yet");
    assert!(flow.end(1012, "relay restarting".into(), 5));
    assert!(!flow.told());
    flow.tell();
    assert!(flow.told() && flow.ended() == Some(&(1012, "relay restarting".to_string())));
}
