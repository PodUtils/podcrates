//! A port where nothing listens, held for the whole test: a connection to
//! it is refused, and no other test can take the port in the meantime, as
//! it could after a listener that was bound and dropped.

use std::net::SocketAddr;

/// The guard that holds the port, and the port's address. Keep the guard
/// until the test ends. `pod_testkit::refused` gives a port that refuses on
/// each platform, macOS too (T-936).
pub fn port() -> (pod_testkit::refused::Refused, SocketAddr) {
    pod_testkit::refused::refused()
}
