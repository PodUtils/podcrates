#![cfg_attr(doctest, doc = include_str!("../README.md"))]

//! pod-derp: a carrier of the resumable layer through DERP servers: the
//! servers that Tailscale runs for tailcat, which need no account, its main
//! fleet, or a derper of the user's own. DERP runs over a WebSocket at
//! `wss://HOST/derp` on port 443, through the caller's way out ([`dial`]),
//! so it passes where an HTTPS proxy lets TLS pass. It is pure Rust.
//!
//! A DERP server forwards packets between Curve25519 keys ([`key`],
//! [`frame`]), and can drop packets. With the server feature, this crate
//! drops an incoming packet if the receiver queue would exceed 512 frames
//! or 256 KiB. The resumable layer ends a link at a gap, so under
//! it an adapter numbers the bytes of each link, acknowledges them, and
//! sends again what was lost ([`send`], [`recv`], [`rtt`]), with a window
//! under the server's queue. A link ([`link`]) is a byte stream between a
//! client and a node, each over one connection to the server ([`conn`]),
//! in packets of this crate's own ([`packet`]). A node serves the links that
//! clients open ([`far`]); a client opens them by the node's ticket
//! ([`ticket`], [`client`]), at the node's home or at another server of
//! the fleet ([`servers`]).
//!
//! Use [`carry`] for the resumable layer. The caller must supply an
//! end-to-end channel above it. Without that channel the server can
//! read the application bytes. With it, the server still sees the keys,
//! sizes and times.
//!
//! The crate reads no environment variable and keeps no global state: the
//! caller gives the way to each server ([`dial::Dial`]), the sink of the
//! lines for the user (`pod_core::Events`), its [`Names`] and the choice of
//! the fleet. A failure of a connection is a `pod_core::Failure` with its
//! stage and its class.

#[cfg(test)]
mod arq_tests;
pub mod client;
pub mod conn;
pub mod dial;
pub mod far;
pub mod frame;
pub mod key;
pub mod link;
mod names;
pub mod packet;
pub mod recv;
pub mod rtt;
pub mod search;
pub mod send;
#[cfg(feature = "server")]
pub mod server;
pub mod servers;
#[cfg(feature = "standin")]
pub mod standin;
pub mod ticket;

pub use client::{Dialer, carry};
pub use conn::Conn;
pub use far::Node;
pub use key::{Key, Secret};
pub use link::Link;
pub use names::Names;
pub use servers::Server;
pub use ticket::Ticket;

/// The features of the resumable layer that each end offers over DERP: those
/// of the iroh road. The relay's limits of a session, which `move.v1`
/// keeps a session within, are not DERP's.
pub const FEATURES: &[&str] = &["replay.v1", "heartbeat.v1"];
