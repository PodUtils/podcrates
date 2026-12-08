//! QUIC address discovery (the ruling "Relays": UDP 7842 on a middleware):
//! iroh-relay's own QUIC server (ALPN `/iroh-qad/0`), by which an endpoint
//! learns its own address and port as the relay sees them, on a socket that
//! the caller bound. Each attempt to connect passes the rate bound of its
//! source first (`pod_turn::stun::Limit`, the bound of the STUN responder);
//! an attempt over it gets no packet, so the server cannot be a reflector.

use std::net::{SocketAddr, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use iroh_relay::server::{QuicAdmit, QuicConfig, Server, ServerConfig};
use pod_turn::stun::{Limit, Rates};

/// The rate bound of each source, as iroh-relay's hook of a QUIC server.
#[derive(Debug)]
pub struct SourceLimit {
    limit: Mutex<Limit>,
    origin: Instant,
}

impl SourceLimit {
    /// A bound of `rates`, which starts full.
    pub fn new(rates: Rates) -> SourceLimit {
        let origin = Instant::now();
        SourceLimit { limit: Mutex::new(Limit::new(rates, origin.elapsed())), origin }
    }
}

impl QuicAdmit for SourceLimit {
    fn admit(&self, remote: SocketAddr) -> bool {
        // A poisoned lock still holds a whole bound: its state is plain
        // numbers.
        let mut limit = self.limit.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        limit.allow(remote.ip(), self.origin.elapsed())
    }
}

/// A running server of QUIC address discovery; it stops when this drops.
#[derive(Debug)]
pub struct Qad {
    server: Server,
    addr: SocketAddr,
}

impl Qad {
    /// The address of the socket.
    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Stop the server and wait for its tasks.
    pub async fn shutdown(self) {
        let _ = self.server.shutdown().await;
    }
}

/// Serve QUIC address discovery on `socket` under `rates`, with `tls`, which
/// must allow TLS 1.3 (QUIC needs it); iroh-relay sets its own ALPN. It must
/// be called in a tokio runtime.
pub async fn spawn(socket: UdpSocket, tls: rustls::ServerConfig, rates: Rates) -> Result<Qad, String> {
    let at = socket.local_addr().map_err(|e| format!("QUIC address discovery: the socket has no address: {e}"))?;
    socket.set_nonblocking(true).map_err(|e| format!("QUIC address discovery at {at}: {e}"))?;
    let mut quic = QuicConfig::from_socket(socket).map_err(|e| format!("QUIC address discovery at {at}: {e}"))?;
    quic.server_config = Some(tls);
    quic.admit = Some(Arc::new(SourceLimit::new(rates)));
    let mut config = ServerConfig::default();
    config.quic = Some(quic);
    let server = Server::spawn(config).await.map_err(|e| format!("QUIC address discovery at {at}: {e}"))?;
    let addr = server.quic_addr().ok_or_else(|| format!("QUIC address discovery at {at}: no socket"))?;
    Ok(Qad { server, addr })
}
