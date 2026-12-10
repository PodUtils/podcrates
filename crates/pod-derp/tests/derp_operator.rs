//! The operator's DERP relay for `podssh ts` (`ajam-ts-relay` of
//! `pod-services`), in the order of its Worker: a `preferred` middleware
//! before the Worker, a `slow` one after it, one with no state out; and a
//! client with no list of its own tries the rest of the relay after the
//! ticket's server.

use std::sync::Arc;

use pod_core::{Class, Failure, NoEvents, Stage};
use pod_derp::servers::{self, State, Table};
use pod_derp::{Dialer, Key, Names, Server, Ticket};
use pod_identity::PublicKey;

const WORKER: &str = "tcp.ts.relay.ajam.dev:443";
const MIDDLEWARE: &str = "mw-lax-1.ts.relay.ajam.dev:443";

fn authorities(list: &[Server]) -> Vec<String> {
    list.iter().map(Server::authority).collect()
}

fn probed(state: State) -> Table {
    let mut table = Table::default();
    table.records.entry("mw-lax-1".into()).or_default().state = state;
    table
}

#[test]
fn a_middleware_with_no_state_is_out_and_the_worker_is_the_list() {
    assert_eq!(authorities(&servers::operator()), [WORKER]);
}

#[test]
fn a_preferred_middleware_comes_first_and_a_slow_one_last() {
    assert_eq!(authorities(&servers::operator_with(&probed(State::Preferred))), [MIDDLEWARE, WORKER]);
    assert_eq!(authorities(&servers::operator_with(&probed(State::Slow))), [WORKER, MIDDLEWARE]);
    assert_eq!(authorities(&servers::operator_with(&probed(State::Down))), [WORKER]);
}

fn dialer(home: &str, list: Vec<Server>) -> Dialer {
    let ticket = Ticket { node: PublicKey([0; 32]), derp: Key([0; 32]), server: Server::parse(home).unwrap() };
    let dial: pod_derp::dial::Dial = Arc::new(|_: &Server| -> pod_derp::dial::Dialing {
        Box::pin(async { Err(Failure::new(Stage::Connect, Class::Unavailable, "no dial in this test")) })
    });
    Dialer::with_servers(&ticket, list, dial, Arc::new(NoEvents), Names::default()).expect("entropy")
}

#[test]
fn a_caller_s_list_wins_over_the_operator_s() {
    let own = Server::parse("derp.example.org").unwrap();
    assert_eq!(authorities(dialer(WORKER, vec![own.clone()]).servers()), [own.authority()]);
    // With no list, a ticket at the operator's relay takes the rest of the
    // relay after the ticket's server; another server stays alone.
    assert_eq!(authorities(dialer(WORKER, Vec::new()).servers()), [WORKER]);
    assert_eq!(authorities(dialer("derp.example.org", Vec::new()).servers()), ["derp.example.org:443"]);
}
