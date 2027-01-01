//! The brake: a sliding minute for each address, its bound, and the paths
//! that it counts, on a clock that the test sets.

use std::sync::atomic::{AtomicU64, Ordering};

use super::*;

/// A clock that the test sets, and the brake's reading of it.
fn set_clock() -> (Arc<AtomicU64>, Clock) {
    let now = Arc::new(AtomicU64::new(0));
    let read = now.clone();
    let clock: Clock = Arc::new(move || read.load(Ordering::SeqCst));
    (now, clock)
}

fn still() -> Clock {
    set_clock().1
}

fn ip(text: &str) -> Who {
    Who::of(Some(text.parse().unwrap()))
}

#[test]
fn the_121st_request_of_an_address_waits_until_its_oldest_is_a_minute_old() {
    let brake = Brake::standard(still());
    let a = ip("192.0.2.1");
    for i in 0..120u64 {
        assert_eq!(brake.take_at(a, i * 100), Ok(()), "request {i}");
    }
    // The oldest, at 0, leaves the minute at 60 000: 48 s after 12 000.
    assert_eq!(brake.take_at(a, 12_000), Err(Braked { wait_s: 48, first: true }));
    assert_eq!(brake.take_at(a, 59_001), Err(Braked { wait_s: 1, first: false }), "not counted, not said again");
    assert_eq!(brake.take_at(ip("198.51.100.7"), 12_000), Ok(()), "another address");
    assert_eq!(brake.take_at(a, 60_000), Ok(()), "the oldest left the minute");
    // A sliding minute, not one that starts again: the next oldest is at 100.
    assert_eq!(brake.take_at(a, 60_000), Err(Braked { wait_s: 1, first: true }));
    assert_eq!(brake.take_at(a, 60_100), Ok(()));
}

#[test]
fn an_ipv6_address_counts_by_its_64_and_a_mapped_ipv4_one_as_its_ipv4() {
    assert_eq!(ip("2001:db8:1:2::1"), ip("2001:db8:1:2:ffff::9"), "one /64");
    assert_ne!(ip("2001:db8:1:2::1"), ip("2001:db8:1:3::1"));
    assert_eq!(ip("::ffff:192.0.2.1"), ip("192.0.2.1"));
    assert_eq!(Who::of(None), Who::Unknown);
    let brake = Brake::new(2, WINDOW_MS, ADDRESSES, still());
    assert!(brake.take_at(ip("2001:db8:1:2::1"), 0).is_ok());
    assert!(brake.take_at(ip("2001:db8:1:2::2"), 0).is_ok());
    assert!(brake.take_at(ip("2001:db8:1:2::3"), 0).is_err(), "a third address of the same /64");
    assert!(brake.take_at(Who::Unknown, 0).is_ok() && brake.take_at(Who::Unknown, 0).is_ok());
    assert!(brake.take_at(Who::Unknown, 0).is_err(), "the requests with no address share one count");
}

#[test]
fn the_counts_keep_so_many_addresses_and_forget_the_least_lately_heard_first() {
    let brake = Brake::new(1, WINDOW_MS, 3, still());
    let (a, b, c, d) = (ip("192.0.2.1"), ip("192.0.2.2"), ip("192.0.2.3"), ip("192.0.2.4"));
    for (who, at) in [(a, 0), (b, 10), (c, 20)] {
        assert!(brake.take_at(who, at).is_ok());
    }
    // A refusal does not count: a was last let through at 0.
    assert!(brake.take_at(a, 30).is_err());
    assert!(brake.take_at(d, 40).is_ok(), "a fourth address takes the place of the least lately heard");
    assert_eq!(brake.len(), 3, "the bound");
    assert!(brake.take_at(a, 50).is_ok(), "a was forgotten, and counts again from nothing, in the place of b");
    assert!(brake.take_at(d, 60).is_err(), "d is still counted");
    assert!(brake.take_at(c, 60).is_err(), "and c");
    // Past the minute of each, the counts that hold nothing go at once.
    assert!(brake.take_at(b, 200_000).is_ok());
    assert_eq!(brake.len(), 1);
}

#[test]
fn the_paths_braked_and_the_visitor_that_the_edge_names() {
    assert!(braked("POST", "/v1/mint") && braked("POST", "/v1/pair") && braked("GET", "/v1/pair"));
    assert!(braked("POST", "/v1/owner") && !braked("GET", "/v1/labels"));
    assert!(braked("GET", "/v1/mailbox") && braked("POST", "/v1/leg/p-1/0"));
    let unbraked = [
        ("GET", "/v1/mint"),
        ("GET", "/health"),
        ("GET", "/relays.json"),
        ("GET", "/connect/github.com/22"),
        ("GET", "/v1/node/p-a"),
        ("GET", "/v1/connect/p-a"),
        ("POST", "/v1/stop/p-a"),
    ];
    for (method, path) in unbraked {
        assert!(!braked(method, path), "{method} {path}");
    }
    assert_eq!(edge_visitor(Some(" 203.0.113.9 ")), Some("203.0.113.9".parse().unwrap()));
    assert_eq!(edge_visitor(Some("2001:db8::1")), Some("2001:db8::1".parse().unwrap()));
    assert_eq!(edge_visitor(Some("203.0.113.9, 10.0.0.1")), None, "one address, never a list");
    assert_eq!(edge_visitor(None), None);
}

#[test]
fn the_upgrades_that_need_a_token() {
    for (method, path) in [
        ("GET", "/connect/github.com/22"),
        ("GET", "/v1/layer/github.com/22"),
        ("POST", "/v1/http/open/github.com/22"),
        ("POST", "/v1/http/one-layer/github.com/22"),
    ] {
        assert!(needs_token(method, path), "{method} {path}");
    }
    for (method, path) in [("POST", "/v1/mint"), ("GET", "/health"), ("POST", "/v1/http/send/k"), ("GET", "/trace")] {
        assert!(!needs_token(method, path), "{method} {path}");
    }
    let brake = Brake::new(2, WINDOW_MS, ADDRESSES, still());
    let a = ip("192.0.2.1");
    brake.strike_at(a, 0);
    assert!(brake.held_at(a, 0).is_ok(), "one strike of two");
    brake.strike_at(a, 1);
    assert_eq!(brake.held_at(a, 2), Err(Braked { wait_s: 60, first: true }));
    assert!(brake.held_at(ip("192.0.2.2"), 2).is_ok());
    assert!(brake.held_at(a, WINDOW_MS).is_ok(), "the first strike left the minute");
}

/// `take`, `held` and `strike` read the caller's clock.
#[test]
fn the_brake_reads_the_callers_clock() {
    let (now, clock) = set_clock();
    let brake = Brake::new(1, WINDOW_MS, ADDRESSES, clock);
    let a = ip("192.0.2.1");
    assert!(brake.take(a).is_ok());
    assert_eq!(brake.take(a), Err(Braked { wait_s: 60, first: true }));
    now.store(WINDOW_MS, Ordering::SeqCst);
    assert!(brake.held(a).is_ok() && brake.take(a).is_ok());
    brake.strike(ip("192.0.2.2"));
    assert!(brake.held(ip("192.0.2.2")).is_err(), "a strike fills a minute of one");
    assert_eq!((brake.limit(), brake.len(), brake.is_empty()), (1, 2, false));
}
