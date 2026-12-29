//! The counts of a server, its status and what its log tells.

use pod_ws::Tally as _;

use super::*;

fn state(limit: usize) -> Arc<State> {
    let targets = ["vm=127.0.0.1:2022", "host=@/run/host.json"];
    State::new(limit, 1, 0, &targets.map(|t| Target::parse(t, false).unwrap()))
}

#[test]
fn a_slot_comes_back_at_its_drop() {
    let state = state(2);
    let (first, second) = (state.take(0).unwrap(), state.take(1).unwrap());
    assert_eq!(state.take(0).err(), Some(2));
    drop(first);
    let third = state.take(0).expect("a free slot");
    assert_ne!(third.id, second.id);
}

/// The places ahead have a count of their own: they take no slot.
#[test]
fn a_place_ahead_takes_no_slot() {
    let state = state(1);
    let place = state.ahead().unwrap();
    assert_eq!(state.ahead().err(), Some(1));
    let slot = state.take(0).expect("a free slot");
    assert_ne!(place.id, slot.id);
    let status = state.status();
    assert_eq!((status.open, status.ahead, status.ahead_limit, status.ahead_total), (1, 1, 1, 1));
    drop(place);
    assert_eq!((state.status().ahead, state.ahead().is_ok(), state.status().ahead_total), (0, true, 2));
}

#[test]
fn the_status_has_each_count() {
    let state = state(4);
    state.listens("127.0.0.1:8080".parse().unwrap());
    let slot = state.take(1).unwrap();
    slot.opened(Arc::new(|| Duration::from_secs(3600)));
    slot.counts.add_in(7);
    slot.counts.add_out(9);
    state.refused(Code::Forbidden, None);
    state.refused(Code::NoListener, Some(0));
    state.accept_failed();
    state.drains();
    let status = state.status();
    assert_eq!((status.open, status.limit, status.opened_total), (1, 4, 1));
    assert_eq!((status.listen.as_str(), status.draining), ("127.0.0.1:8080", true));
    assert_eq!((status.refused["forbidden"], status.refused["no_listener"], status.refused["busy"]), (1, 1, 0));
    assert_eq!(status.accepts_failed, 1);
    assert_eq!(status.targets[0].last_error.as_deref(), Some("no_listener"));
    assert_eq!((status.targets[1].last_error.as_deref(), status.targets[1].open), (None, 1));
    let connection = &status.connections[0];
    assert_eq!((connection.target.as_str(), connection.bytes_in, connection.bytes_out), ("host", 7, 9));
    assert!(connection.last_heard < connection.since, "{connection:?}");
    // The names and their order are the contract of a reader.
    let json = serde_json::to_string(&status).unwrap();
    let counts = ["limit", "open", "opened_total", "ahead", "refused", "accepts_failed", "draining"];
    let names = ["version", "pid", "since", "listen"].into_iter().chain(counts);
    let at: Vec<_> = names.map(|n| json.find(&format!("\"{n}\":")).expect(n)).collect();
    assert!(at.is_sorted(), "{json}");
    assert_eq!(serde_json::from_str::<Status>(&json).unwrap(), status);
    // The status of a server that does not have the count is read too.
    let older = json.replace("\"accepts_failed\":1,", "");
    assert_eq!(serde_json::from_str::<Status>(&older).unwrap().accepts_failed, 0);
    state.fault(1, "target_stalled");
    assert_eq!(state.status().targets[1].last_error.as_deref(), Some("target_stalled"));
}

/// A flood of refusals gives one line, with the count in the next one.
#[test]
fn the_log_tells_a_flood_of_refusals_one_time() {
    let state = state(1);
    assert_eq!(state.refused(Code::Forbidden, None), Some(1));
    assert_eq!(state.refused(Code::Forbidden, None), None);
    assert_eq!(state.refused(Code::Busy, None), Some(1), "each code has its own line");
    state.inner().refused.get_mut(&Code::Forbidden).unwrap().told = None;
    assert_eq!(state.refused(Code::Forbidden, None), Some(2));
    assert_eq!((state.accept_failed(), state.accept_failed()), (Some(1), None));
    // The rest comes with no more refusal, once a line is due, or at once.
    assert_eq!(state.untold(false), (vec![], None));
    for _ in 0..499 {
        state.refused(Code::Forbidden, None);
    }
    state.inner().refused.get_mut(&Code::Forbidden).unwrap().told = None;
    assert_eq!(state.untold(false), (vec![(Code::Forbidden, 499)], None));
    assert_eq!(state.untold(true), (vec![], Some(1)));
}
