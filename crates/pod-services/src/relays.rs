//! The hosts of an own relay in the order of its Worker (feature `relays`):
//! the `preferred` middlewares, then the own hosts, then the `slow`
//! middlewares (at the DERP relay the own hosts last), by `pod_relay_core::middleware::plan`. A `down` or
//! `unknown` middleware is out of the order.
//!
//! A middleware of a service is an endpoint with the facts `NAME-colo` and
//! `NAME-region`. Its state comes from the fact `NAME-state` (a word of
//! [`State::as_str`]), and a record of the caller's probes replaces it. A
//! middleware with no state is `unknown`: a stale middleware stays out of
//! the order until a fact or a probe makes it `preferred` or `slow`. An own
//! host is each other endpoint of the role `relay` or of no role.

pub use pod_relay_core::middleware::{Middleware, Relay, State, Table};
use pod_relay_core::middleware::{in_order, plan};

use crate::{Endpoint, Service};

/// The middlewares of `service` for the road of `relay`, in the order of the
/// file.
pub fn middlewares(service: &Service, relay: Relay) -> Vec<Middleware> {
    let place = |name: &str, what: &str| service.text(&format!("{name}-{what}")).map(str::to_string);
    service
        .endpoints()
        .iter()
        .filter_map(|e| {
            let colo = place(e.name(), "colo")?;
            Some(Middleware {
                name: e.name().to_string(),
                host: e.host().to_string(),
                region: place(e.name(), "region"),
                colo: Some(colo),
                roads: vec![relay.road().to_string()],
                ipv4: None,
                ipv6: None,
            })
        })
        .collect()
}

/// The state of each middleware of `service` that has a fact `NAME-state`
/// with a word of a state.
pub fn states(service: &Service) -> Table {
    let mut table = Table::default();
    for e in service.endpoints() {
        if let Some(state) = service.text(&format!("{}-state", e.name())).and_then(State::parse) {
            table.records.entry(e.name().to_string()).or_default().state = state;
        }
    }
    table
}

/// The endpoints of `service` in the order of its Worker, with the states of
/// the facts and, over them, the records of `probed` (the caller's probes;
/// an empty table keeps the facts).
pub fn in_order_of<'s>(service: &'s Service, relay: Relay, probed: &Table) -> Vec<&'s Endpoint> {
    let list = middlewares(service, relay);
    let mut table = states(service);
    table.records.extend(probed.records.iter().map(|(name, record)| (name.clone(), record.clone())));
    let plan = plan(&list, &table, relay, 0);
    let is_middleware = |e: &Endpoint| list.iter().any(|m| m.name == e.name());
    let own = service.endpoints().iter().filter(|e| !is_middleware(e) && matches!(e.role(), None | Some("relay")));
    let named = |name: &str| service.endpoint(name).expect("each middleware is an endpoint of its service");
    in_order(&plan, own, |p| named(&p.middleware.name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_middleware_with_no_state_is_out_of_the_order() {
        let ts = crate::get("ajam-ts-relay").unwrap();
        let hosts: Vec<&str> = in_order_of(ts, Relay::Ts, &Table::default()).iter().map(|e| e.host()).collect();
        assert_eq!(hosts, ["tcp.ts.relay.ajam.dev"], "mw-lax-1 has no fact of its state");
    }

    #[test]
    fn each_state_fact_is_a_word_of_a_state() {
        for service in crate::all() {
            for fact in service.facts().iter().filter(|f| f.name().ends_with("-state")) {
                let word = service.text(fact.name()).unwrap_or_default();
                assert!(State::parse(word).is_some(), "{}: {} = {word:?} is no state", service.id(), fact.name());
            }
        }
    }
}
