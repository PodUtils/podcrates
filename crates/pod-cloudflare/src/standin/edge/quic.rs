//! The QUIC leg of the stand-in edge: a QUIC server on the UDP port of the
//! TCP edge, with the ALPN `argotunnel` and a leaf for `quic.cftunnel.com`
//! of the CA of the stand-in. The first stream that the client opens is the
//! control stream. The edge opens one stream for each visitor request: the
//! data-stream preamble and a `ConnectRequest`, then the body; the client
//! answers with a `ConnectResponse` and the body of the origin.

use std::sync::Arc;

use futures::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio_util::compat::{TokioAsyncReadCompatExt as _, TokioAsyncWriteCompatExt as _};

use crate::cloudflare::stream::{HTTP_HEADER_KEY, HTTP_STATUS_KEY, read_connect_response, write_connect_request};
use crate::edge_h2::{StreamType, connect_request};

use super::{Edge, Leg, Visit, rpc};

/// Accept the QUIC connections of the client on `endpoint`, a server
/// endpoint with the configuration of [`server_config`].
pub fn serve(edge: Arc<Edge>, endpoint: noq::Endpoint) {
    tokio::spawn(async move {
        while let Some(incoming) = endpoint.accept().await {
            let edge = edge.clone();
            tokio::spawn(async move {
                let Ok(conn) = incoming.await else { return };
                // The first stream of the client is the control stream.
                let Ok((send, recv)) = conn.accept_bi().await else { return };
                let _ = rpc::control(&edge, recv, send, Leg::Quic(conn.clone())).await;
                conn.close(0u32.into(), b"the control stream ended");
            });
        }
    });
}

/// The QUIC server configuration of the edge: `tls` with the ALPN of the
/// QUIC leg.
pub fn server_config(tls: Arc<rustls::ServerConfig>) -> noq::ServerConfig {
    let crypto = noq::crypto::rustls::QuicServerConfig::try_from(tls).expect("a QUIC server configuration");
    pod_quic::endpoint::server_config(Arc::new(crypto)).expect("a QUIC server configuration")
}

/// A visitor request on a new stream of `conn`, as the edge sends it.
pub(super) async fn visit(conn: &noq::Connection, request: http::Request<()>, body: Vec<u8>) -> Result<Visit, String> {
    let (parts, ()) = request.into_parts();
    let connect = connect_request(&parts, StreamType::Http);
    let (send, recv) = conn.open_bi().await.map_err(|e| e.to_string())?;
    let mut writer = send.compat_write();
    let mut reader = recv.compat();
    write_connect_request(&mut writer, &connect).await.map_err(|e| e.chain())?;
    writer.write_all(&body).await.map_err(|e| e.to_string())?;
    writer.close().await.map_err(|e| e.to_string())?;
    let (error, meta) = read_connect_response(&mut reader).await.map_err(|e| e.chain())?;
    if !error.is_empty() {
        return Err(error);
    }
    let prefix = format!("{HTTP_HEADER_KEY}:");
    let mut status = 0;
    let mut headers = Vec::new();
    for (key, value) in meta {
        match key.strip_prefix(&prefix) {
            Some(name) => headers.push((name.to_string(), value)),
            None if key == HTTP_STATUS_KEY => status = value.parse().map_err(|_| format!("the status {value}"))?,
            None => {}
        }
    }
    let mut body = Vec::new();
    reader.read_to_end(&mut body).await.map_err(|e| e.to_string())?;
    Ok(Visit { status, headers, body })
}
