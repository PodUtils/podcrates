#![cfg_attr(doctest, doc = include_str!("../README.md"))]

//! The daemon of a middleware of the relays (the ruling "Relays", GitHub
//! #312): one process serves the DERP, iroh and ssh relays of one host
//! for each of its names.
//!
//! * [`Daemon::serve_tls`]: the TLS listener of port 443, with the pair of
//!   each server name (`pod_tls::server::Served`). It reads the head of
//!   each request and routes it by its path ([`route`]): the DERP road
//!   (`/derp`, `/derp/probe`, `/derp/latency-check`, `/generate_204`), the
//!   iroh road (`/relay`, `/ping`), the forward road of the ssh contract
//!   (`/connect/`, the path form of a token, `/v1/mint`; [`ssh`]) with
//!   its resumable layer (`/v1/layer/`; [`ssh::layer`]), its
//!   reverse road (`/v1/pair`, `/v1/node/`, `/v1/connect/` and the others;
//!   [`ssh::reverse`]) and its mailbox (`/v1/mailbox`; [`ssh::mailbox`]),
//!   its documents and probes (`/relays.json`, `/trace`, `/v1/probe/`;
//!   [`ssh::docs`], [`ssh::probe`]), `/health` ([`health`]), and
//!   `/llms.txt` and `/llms-full.txt` of the relay of each name ([`docs`]).
//!   The router returns `404` for an unknown path. A connection
//!   whose first byte begins no TLS handshake takes the cleartext road of
//!   the ssh contract ([`ssh::cleartext`]). A connection whose TLS chose
//!   `h2` by ALPN takes HTTP/2: each stream is one request to the same
//!   router, and an extended CONNECT of a WebSocket (RFC 8441) is the
//!   upgrade of its path (`pod_relay_core::http2`).
//! * [`Daemon::serve_plain`]: the plain listener of port 80:
//!   `/generate_204`, and a redirect to HTTPS for each other path.
//! * [`conform`]: the conformance harness of the three relays against any
//!   host (`podrelay conform`).
//! * [`udp`]: STUN (port 3478) and QUIC address discovery (port 7842) on
//!   the sockets that the caller binds.
//! * [`budget`]: a cap of the open connections in all and one of each
//!   source address, and a memory ceiling that refuses each new session
//!   while the process is over it.
//! * [`Daemon::stop`]: a planned stop, which tells each session of each
//!   road in the words of its road (`pod_relay_core::stop`): the close
//!   `1012 relay restarting` of each WebSocket, DERP's restart frame
//!   first, and the `410` of the HTTP road with the same close.
//!
//! The caller binds each socket, gives the pair of each name, the secrets
//! and the lines' sink. The crate reads no variable of the environment and
//! prints nothing. The binary `podrelay` (feature `cli`) reads its flags
//! and its secret files, and writes the unit of systemd ([`mod@unit`]).

pub mod budget;
pub mod conform;
mod conn;
mod covered;
pub mod docs;
pub mod health;
mod http2;
pub mod plain;
pub mod route;
pub mod ssh;
pub mod udp;
pub mod unit;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::{Event, Events};
use pod_derp::server::{DerpServer, Feed};
use pod_iroh::serve::Relay;
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

pub use budget::{Budget, Limits};

/// The program and its version, as `/health` and the documents name it.
pub const SERVER: &str = concat!("podrelay ", env!("CARGO_PKG_VERSION"));

/// The bound of a TLS handshake, from the accept.
pub const HANDSHAKE: Duration = Duration::from_secs(10);
/// The bound of the head of a request, from the end of the handshake.
pub const HEAD: Duration = Duration::from_secs(10);

/// The kinds of the events of the daemon.
pub mod event {
    /// A connection that the cap refused, said once for each run of
    /// refusals; one that the cap of its address refused, once a minute for
    /// each address.
    pub const CAP: &str = "relay.cap";
    /// A session that the memory ceiling refused.
    pub const MEMORY: &str = "relay.memory";
    /// A listener that failed to accept.
    pub const ACCEPT: &str = "relay.accept";
    /// A request of the iroh road that failed after its upgrade.
    pub const IROH: &str = "relay.iroh";
    /// A planned stop whose sockets did not end within its wait.
    pub const STOP: &str = "relay.stop";
    /// A connection closed for its PROXY header: one from a balancer with
    /// none, or one from another peer with one.
    pub const PROXY: &str = "relay.proxy";
    /// A connection of HTTP/2, said once at its handshake.
    pub const H2: &str = "relay.h2";
}

/// The roads that the daemon serves. A road that is `None` is off: its
/// paths get `404`, and `/health` says it is false.
#[derive(Default, Clone)]
pub struct Roads {
    /// The DERP road.
    pub derp: Option<Arc<DerpServer>>,
    /// The feed of the DERP keys, shared with its task: `/health` names its
    /// state (`derp_list`).
    pub derp_feed: Option<(Arc<Mutex<Feed>>, std::path::PathBuf)>,
    /// The iroh road.
    pub iroh: Option<Relay>,
    /// The forward road of the ssh contract and its mint.
    pub ssh: Option<Arc<ssh::Ssh>>,
    /// The UDP port of STUN, where the caller bound it: the documents name
    /// it.
    pub stun_port: Option<u16>,
    /// The UDP port of QUIC address discovery, where the caller bound it.
    pub qad_port: Option<u16>,
    /// The owner's TCP balancers in front of the TLS listener, whose PROXY
    /// header names the client of each connection (`ssh::proxy_header`):
    /// none by default.
    pub proxy_protocol: pod_relay_core::ssh::proxy_header::Trusted,
}

/// The daemon: its roads, its budget, its TLS and its lines.
pub struct Daemon {
    roads: Roads,
    budget: Arc<Budget>,
    acceptor: TlsAcceptor,
    events: Arc<dyn Events>,
}

impl Daemon {
    /// A daemon of `roads` under `budget`, whose TLS is `acceptor`, which
    /// says its lines to `events`.
    /// The ssh road names the caps of `budget` in `/relays.json`.
    pub fn new(roads: Roads, budget: Arc<Budget>, acceptor: TlsAcceptor, events: Arc<dyn Events>) -> Arc<Daemon> {
        if let Some(ssh) = &roads.ssh {
            let limits = budget.limits();
            ssh.set_caps(pod_relay_core::ssh::slots::Caps {
                per_address: limits.per_address,
                total: limits.connections,
            });
            if let Some(words) = ssh.unnamed() {
                events.event(Event::warn(ssh::EVENT, words.to_string()));
            }
        }
        Arc::new(Daemon { roads, budget, acceptor, events })
    }

    pub fn roads(&self) -> &Roads {
        &self.roads
    }

    pub fn budget(&self) -> &Arc<Budget> {
        &self.budget
    }

    /// The document of `/health` now.
    pub fn health(&self) -> serde_json::Value {
        health::document(&self.roads, &self.budget)
    }

    /// Accept until the future is dropped. Each connection runs in a
    /// separate task. HTTP/2 streams share a connection. Stop all listeners
    /// before you call [`Daemon::stop`] to drain sessions.
    pub async fn serve_tls(self: Arc<Self>, listener: TcpListener) {
        loop {
            let Some((tcp, peer)) = self.accept(&listener).await else { continue };
            let daemon = self.clone();
            // A balancer's connection: its PROXY header names the client,
            // whose place in the caps it takes once read.
            if self.roads.proxy_protocol.holds(peer) {
                tokio::spawn(async move { daemon.balanced(tcp, peer).await });
                continue;
            }
            let Some(ticket) = self.admit(peer) else { continue };
            tokio::spawn(async move {
                let Some((tcp, client)) = daemon.client(tcp, peer).await else { return };
                conn::tls(daemon, tcp, ticket, client).await
            });
        }
    }

    /// A connection of a balancer that the owner named: its PROXY header
    /// first, then a ticket of the client that it names.
    async fn balanced(self: Arc<Self>, tcp: tokio::net::TcpStream, balancer: std::net::IpAddr) {
        let Some((tcp, client)) = self.client(tcp, balancer).await else { return };
        let Some(ticket) = self.admit(client) else { return };
        conn::tls(self, tcp, ticket, client).await
    }

    /// The client of `tcp` from `peer`, by the PROXY header where `peer` is
    /// a balancer of the owner's; none once the connection is to close,
    /// which a line says.
    async fn client(
        &self,
        mut tcp: tokio::net::TcpStream,
        peer: std::net::IpAddr,
    ) -> Option<(tokio::net::TcpStream, std::net::IpAddr)> {
        let trusted = &self.roads.proxy_protocol;
        match ssh::proxy_header::client_of(&mut tcp, peer, trusted, HANDSHAKE).await {
            Ok(client) => Some((tcp, client.to_canonical())),
            Err(why) => {
                self.events.event(Event::warn(event::PROXY, format!("closed a connection: {why}")));
                None
            }
        }
    }

    /// Accept on the owner's control socket until the future is dropped:
    /// each connection is served by each road with no cover, as the
    /// documents and the probes go there under one (`ssh::control`).
    #[cfg(unix)]
    pub async fn serve_local(self: Arc<Self>, listener: tokio::net::UnixListener) {
        loop {
            match listener.accept().await {
                Ok((stream, _)) => {
                    tokio::spawn(conn::local(self.clone(), stream));
                }
                // A failed accept is a descriptor spent: a pause, so that the
                // loop does not take a whole core.
                Err(_) => tokio::time::sleep(budget::ACCEPT_PAUSE).await,
            }
        }
    }

    /// Accept on `listener` (port 80) until the future is dropped: one
    /// request on each connection, under the same caps.
    pub async fn serve_plain(self: Arc<Self>, listener: TcpListener) {
        loop {
            let Some((tcp, peer)) = self.accept(&listener).await else { continue };
            let Some(ticket) = self.admit(peer) else { continue };
            tokio::spawn(async move { plain::serve(tcp, ticket).await });
        }
    }

    /// A planned stop, after the listeners stopped: each session of each
    /// road hears it in the words of its road (`pod_relay_core::stop`),
    /// which its client tells apart from a lost link. Each WebSocket of the
    /// ssh road gets the close `1012 relay restarting`, a reverse socket
    /// after the frames that wait for it; each session of the HTTP road ends
    /// with the same close, which the `410` of its next request tells; each
    /// DERP client gets DERP's restart frame, then the close; each iroh
    /// client gets the close. Whether each session ended at its peer's
    /// answer within `limit`, the whole wait of the roads together.
    pub async fn stop(&self, limit: Duration) -> bool {
        let ssh = async {
            match &self.roads.ssh {
                Some(ssh) => ssh.restart(limit).await,
                None => true,
            }
        };
        let derp = async {
            match &self.roads.derp {
                Some(derp) => derp.stop(limit).await,
                None => true,
            }
        };
        let iroh = async {
            match &self.roads.iroh {
                Some(iroh) => iroh.stop(limit).await,
                None => true,
            }
        };
        let (ssh, derp, iroh) = tokio::join!(ssh, derp, iroh);
        ssh && derp && iroh
    }

    /// The next connection with `TCP_NODELAY`, and its peer's address: a
    /// relay forwards small frames, which Nagle's algorithm holds for an
    /// ACK.
    async fn accept(&self, listener: &TcpListener) -> Option<(tokio::net::TcpStream, std::net::IpAddr)> {
        match listener.accept().await {
            Ok((tcp, peer)) => {
                let _ = tcp.set_nodelay(true);
                Some((tcp, peer.ip()))
            }
            Err(e) => {
                // A full table of files: a short wait lets connections end.
                if let Some(said) = self.budget.accept_failed(&e.to_string()) {
                    self.events.event(said);
                }
                tokio::time::sleep(budget::ACCEPT_PAUSE).await;
                None
            }
        }
    }

    /// A ticket of the caps for a connection from `peer`, or `None` (the
    /// connection drops, unanswered).
    fn admit(&self, peer: std::net::IpAddr) -> Option<budget::Ticket> {
        let ticket = self.budget.admit(Some(peer));
        let said = match &ticket {
            Ok(_) => self.budget.say_refusals(true),
            Err(budget::Refused::Full) => self.budget.say_refusals(false),
            Err(budget::Refused::Address(line)) => line.clone().map(|line| Event::warn(event::CAP, line)),
        };
        if let Some(said) = said {
            self.events.event(said);
        }
        ticket.ok()
    }
}
