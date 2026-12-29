//! The userspace TCP and UDP stack, on smoltcp 0.14.
//!
//! A [`NetStack`] owns a private IPv4 and IPv6 subnet and runs the TCP and
//! UDP state machines for it in a task of tokio. Its link layer is an
//! in-process packet queue ([`device::LinkDevice`]), so the stack makes no
//! `AF_INET` call of the kernel:
//!
//! * [`stack`]: the stack ([`NetStack::loopback`], [`NetStack::over_link`]),
//!   its settings ([`StackConfig`]), its events and counters, and its
//!   sockets: [`TcpStream`] (`AsyncRead` and `AsyncWrite`), [`TcpListener`],
//!   [`UdpSocket`] and [`UdpDatagrams`] (a [`pod_core::Datagrams`]).
//! * [`device`]: the link device of smoltcp over two bounded queues, its
//!   counters, and [`device::RecordingDevice`], which gives each packet to
//!   a [`device::PacketTap`].
//! * [`Subnet`]: the address plan (`10.66.0.0/24` and `fd00:66::/64` by
//!   default) and its gateway.
//! * [`guard`]: a filter of the frames of a guest that drops each packet to
//!   the loopback, the gateway and the addresses of the host on a user-mode
//!   network, and a pump of QEMU's stream frames that applies it.
//! * [`hooks`]: the policy of the consumer: [`Admit`] (may the stack bind
//!   or reach a target) and [`GatewayService`] (a UDP service at the
//!   gateway, such as a resolver).
//!
//! The crate prints nothing, reads no environment variable and keeps no
//! global state. It re-exports [`smoltcp`], so that a consumer names one
//! version of it.
//!
//! **Build setting.** The stack owns more than the two addresses that
//! smoltcp allows by default (its own, the gateways, the address of each
//! listener). Each binary that links the crate sets
//! `SMOLTCP_IFACE_MAX_ADDR_COUNT = "8"` in the `[env]` table of its
//! `.cargo/config.toml`: Cargo does not read the configuration of a
//! dependency. A build with a lower value fails here.
//!
//! **Feature.** `ipv4-fragmentation` turns on the IPv4 fragmentation of
//! smoltcp: a UDP datagram to IPv4 then holds up to 65507 bytes over each
//! MTU ([`IPV4_FRAGMENTATION`], [`StackConfig::max_datagram`]).

pub mod buffers;
pub mod class;
pub mod device;
pub mod guard;
pub mod hooks;
#[cfg(test)]
mod link_rate;
pub mod mss;
pub mod pmtu;
pub mod stack;
mod subnet;

pub use buffers::Buffers;
pub use device::{DeviceStats, DeviceStatsSnapshot, Direction, LinkDevice, PacketQueue, PacketTap, RecordingDevice};
pub use hooks::{Admit, GatewayService};
pub use smoltcp;
pub use stack::{
    Clock, Closed, NetStack, NetStats, NetStatsSnapshot, SocketCount, StackConfig, StackEvent, StackReset, StreamReset,
    TcpListener, TcpStream, UdpDatagrams, UdpSocket, panic_is_caught,
};
pub use subnet::Subnet;

/// True when the build fragments and puts together IPv4 datagrams (the
/// feature `ipv4-fragmentation`): a UDP datagram to IPv4 then holds up to
/// 65507 bytes over each MTU. With no feature, the stack refuses a datagram
/// over the MTU (`StackConfig::max_datagram`).
pub const IPV4_FRAGMENTATION: bool = cfg!(feature = "ipv4-fragmentation");

/// The addresses that the stack can own: its own two, the two gateways and
/// the address of each listener off its own address.
pub const MAX_ADDRESSES: usize = smoltcp::config::IFACE_MAX_ADDR_COUNT;

const _: () = assert!(
    MAX_ADDRESSES >= 8,
    "build with SMOLTCP_IFACE_MAX_ADDR_COUNT = \"8\" in the [env] table of .cargo/config.toml (pod-netstack README)"
);
