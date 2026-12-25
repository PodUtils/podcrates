//! Cloudflare WARP, spoken directly: anonymous registration, MASQUE
//! CONNECT-IP over HTTP/2 on TCP 443, and a userspace IP stack over it,
//! given to the caller as a network ([`pod_core::Dial`] and
//! [`pod_core::Datagrams`]).
//!
//! * [`register`], [`api`], [`device`], [`hints`]: the two calls of a
//!   registration and the account calls, through the HTTP client of the
//!   caller, at each base of the API in turn.
//! * [`identity`], [`key`], [`der`]: the P-256 key of the device and its
//!   self-signed certificate, in pure Rust; podnet's PEM file form.
//! * [`store`], [`files`]: the identity file of the caller: the lock, the
//!   record of a created device, the check of the owner and of the mode,
//!   and the consent to read a file of another user.
//! * [`door`]: the order of the front doors of the record, or one door
//!   that the caller pins.
//! * [`tls`], [`session`], [`capsule`]: TLS with the key of the front door
//!   pinned, and the CONNECT-IP session over HTTP/2 through the caller's
//!   dial.
//! * [`h3`]: the session over HTTP/3 on `pod-quic`; [`wg`]: the WireGuard
//!   tunnel on `pod-wg`; [`udp`]: the UDP of the caller for both
//!   ([`Way::udp`]); a carried device ([`Settings::carry`],
//!   [`CARRY_MTU`]).
//! * [`Warp`]: a registered device; [`Warp::open_session`] and
//!   [`Warp::connect`].
//! * [`leg`]: the relay leg of the caller, the race of the direct path and
//!   the relay, and the text of the caller's leg file.
//! * [`net`], [`dns`]: [`WarpNet`], the stack of `pod-netstack` over a
//!   session as a dial (names resolved inside the tunnel) and as datagrams;
//!   [`NetSettings`]: its congestion controller, its TCP burst, its counters
//!   of the link and the budget of a relay.
//! * [`check`]: the check that a packet crosses a new session.
//! * [`l4`]: the L4 door, one HTTP/3 CONNECT stream for each TCP flow.
//! * [`resolver`]: the resolvers inside the tunnel, on UDP or over TLS.
//! * [`rules`]: the rules of a WARP proxy, with the lint of the caller.
//! * [`proxy`]: the local SOCKS5 and HTTP proxy into WARP, with its rules,
//!   its names, its UDP and its DNS forwarder; [`forward`]: the local
//!   forwards; [`nc`]: the byte pipe of `warp nc`.
//! * [`service`]: the facts of WARP of `pod-services`.
//! * [`live`]: [`Live`], a session replaced when it closes; [`exit`]: the
//!   exit of a session; `find` (Unix): the socket of a running proxy of the
//!   caller; `tun` (Linux): a TUN over a session; [`route`]: its routes
//!   and its resolver when it takes the host.
//!
//! The crate reads no environment variable and no file that the caller
//! does not name, prints nothing and keeps no global state. A failure is a
//! [`pod_core::Failure`] with the stage `Warp` (or the stage of the dial);
//! a line for the user is a [`pod_core::Event`] of the caller's
//! [`pod_core::Report`].
//!
//! **Build setting.** The stack is `pod-netstack`'s: each binary sets
//! `SMOLTCP_IFACE_MAX_ADDR_COUNT = "8"` in the `[env]` table of its
//! `.cargo/config.toml` (the README of `pod-netstack`).

mod answer;
pub mod api;
pub mod capsule;
mod carry;
pub mod check;
pub mod der;
pub mod device;
pub mod dns;
pub mod door;
pub mod exit;
pub mod files;
#[cfg(unix)]
pub mod find;
pub mod forward;
pub mod h3;
pub mod hints;
pub mod identity;
pub mod key;
pub mod l4;
pub mod leg;
pub mod live;
pub mod nc;
pub mod net;
mod open;
pub mod provider;
pub mod proxy;
pub mod register;
pub mod resolver;
pub mod route;
pub mod rules;
pub mod service;
pub mod session;
pub mod store;
pub mod tls;
#[cfg(target_os = "linux")]
pub mod tun;
pub mod udp;
mod warp;
pub mod wg;

pub use api::Api;
pub use check::DataPathCheck;
pub use device::Device;
pub use door::{Door, Routes};
pub use files::Foreign;
pub use hints::DeviceHints;
pub use identity::Identity;
pub use l4::L4;
pub use leg::{Leg, Relay};
pub use live::{Live, LiveSettings};
pub use net::{NetSettings, WarpNet};
pub use provider::{Cloudflare, EnrolError, Enrolled, Enrolment, PathFailure, Static as StaticEnrolment};
pub use session::{MasqueRx, MasqueSession, MasqueTx, Meter, Way};
pub use store::{IdentityFile, Stored};
pub use udp::{SystemUdp, UdpWay};
pub use warp::{CARRY_MTU, MTU, Settings, Warp};

/// A scratch directory of a test, new and empty.
#[cfg(test)]
pub(crate) fn test_dir(tag: &str) -> std::path::PathBuf {
    // A random part, never a directory that is there: a removal of a name of
    // the pid can take the directory of another run.
    pod_core::files::new_temp_dir(&std::env::temp_dir(), &format!("pod-warp-{tag}")).unwrap()
}

#[cfg(test)]
mod scratch_tests {
    /// Two directories of one tag are two new, empty directories.
    #[test]
    fn two_test_directories_of_one_tag_differ() {
        let (a, b) = (super::test_dir("twice"), super::test_dir("twice"));
        assert_ne!(a, b);
        assert!(std::fs::read_dir(&a).unwrap().next().is_none());
        let _ = (std::fs::remove_dir(&a), std::fs::remove_dir(&b));
    }
}
