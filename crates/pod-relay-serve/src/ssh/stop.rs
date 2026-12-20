//! The planned stop of the ssh road's WebSockets (`pod_relay_core::stop`):
//! each socket of the forward road, of the resumable layer and of the
//! mailbox holds a [`Socket`] while it lives, which tells it of the stop, so
//! that it closes with `1012 relay restarting` and waits for its peer's
//! answer; the reverse road's sockets get theirs from
//! [`super::reverse::Pairs::restart`]. A socket that upgrades after the stop
//! began gets its `1012` at once. The HTTP road ends each of its sessions
//! with the same code ([`super::http_road::Sessions::restart`]), and
//! Split-HTTP sessions tear down via [`super::split_http::Sessions::restart`].

pub use pod_core::stop::{Socket, Stop};
