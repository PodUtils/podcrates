//! The client and the node fit on a small stack.

use pod_iroh as road;
use pod_session::Settings;
use pod_testkit::check_future;
use tokio::io::DuplexStream;

#[test]
fn the_client_futures_are_small() {
    check_future(16 << 10, road::Dialer::link);
    check_future(16 << 10, |dialer| road::carry(dialer, tokio::io::empty(), Settings::default(), |_| {}));
}

#[test]
fn the_node_future_is_small() {
    let open = || async { Err::<DuplexStream, _>(String::new()) };
    check_future(16 << 10, |endpoint| road::far::serve(endpoint, Settings::default(), 0, open, |_| true));
}
