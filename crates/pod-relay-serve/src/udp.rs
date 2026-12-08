//! The two UDP ports of a middleware, each on a socket that the caller
//! bound: STUN (3478, `pod_turn::stun::serve`) and QUIC address discovery
//! of iroh (7842, `pod_iroh::serve::qad`). One rate bound of each source
//! serves both (`pod_turn::stun::Rates`), so that neither is a reflector.

use std::sync::Arc;

use pod_iroh::serve::qad::{self, Qad};
use pod_tls::server::Served;
use pod_turn::stun::Rates;
use rustls::crypto::CryptoProvider;
use tokio::task::JoinHandle;

/// Answer STUN on `socket` under `rates` until the handle is aborted. It
/// must be called in a tokio runtime.
pub fn stun(socket: std::net::UdpSocket, rates: Rates) -> Result<JoinHandle<()>, String> {
    let at = socket.local_addr().map(|a| a.to_string()).unwrap_or_default();
    socket.set_nonblocking(true).map_err(|e| format!("STUN at {at}: {e}"))?;
    let socket = tokio::net::UdpSocket::from_std(socket).map_err(|e| format!("STUN at {at}: {e}"))?;
    Ok(tokio::spawn(async move {
        let _ = pod_turn::stun::serve(socket, rates).await;
    }))
}

/// Serve QUIC address discovery on `socket` under `rates`, with the pair of
/// each name that `served` holds, on `provider`.
pub async fn quic(
    socket: std::net::UdpSocket,
    served: Arc<Served>,
    provider: Arc<CryptoProvider>,
    rates: Rates,
) -> Result<Qad, String> {
    let tls = pod_tls::server::server_config_for(provider, served, &[])
        .map_err(|e| format!("QUIC address discovery: the TLS configuration: {e}"))?;
    qad::spawn(socket, (*tls).clone(), rates).await
}
