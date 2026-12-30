//! The client and the node fit on a small stack.
#![cfg(feature = "pair")]

use pod_relay::forward_layer::client;
use pod_relay::reverse::{self, TcpHandler, operator};
use pod_testkit::check_future;

#[test]
fn the_relay_futures_are_small() {
    check_future(16 << 10, |(dialer, session)| client::carry(dialer, session, tokio::io::empty(), |_| {}));
    check_future(16 << 10, |(dialer, session)| client::carry_or_road(dialer, session, tokio::io::empty(), |_| {}));
    check_future(16 << 10, |session: reverse::several::Session| session.carry(tokio::io::empty(), |_| {}));
    check_future(16 << 10, |config| operator::start(config, tokio::io::empty()));
    check_future(16 << 10, |config| operator::run(config, tokio::io::empty()));
    check_future(16 << 10, |(config, handler)| reverse::run::<TcpHandler, _>(config, handler, std::future::pending()));
}
