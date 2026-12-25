//! The client's side of a covered relay's credential (podssh-ws
//! `delegated.rs`, `request_and_verify`; feature `cover`): on an
//! authenticated TLS connection to the cover name, `POST /v1/delegate`
//! for a subject key, and the credential of its answer, verified against
//! the issuer key that the answer carries, the name, the time and the
//! exporter of this connection; and [`connect`] (podssh-ws
//! `connect_with_cover`), the upgrade that carries that credential
//! (`pod_cover::wire::CREDENTIAL_HEADER`) on the same connection. The forms
//! and the checks are `pod_cover::delegate`.

use ed25519_dalek::VerifyingKey;
use pod_cover::delegate::{self, DelegatedError};
use pod_cover::{Credential, wire};
use pod_ws::client::{ConnectError, WRITE_TIMEOUT, upgrade_taking};
use pod_ws::headers::{Extra, Header, Zeroizing};
use pod_ws::{RelaySession, WsClientConfig};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::ClientConnection;

/// Why a covered connection did not open: the handshake or the upgrade
/// ([`ConnectError`]), or the credential that the server issued.
#[derive(Debug)]
pub enum CoverError {
    /// The TCP, the TLS, the upgrade or a bound of time failed.
    Connect(ConnectError),
    /// The server gave no credential, or one that did not verify.
    Credential(DelegatedError),
}

impl std::fmt::Display for CoverError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CoverError::Connect(error) => error.fmt(f),
            CoverError::Credential(error) => write!(f, "the cover credential: {error}"),
        }
    }
}

impl std::error::Error for CoverError {}

impl From<ConnectError> for CoverError {
    fn from(error: ConnectError) -> Self {
        CoverError::Connect(error)
    }
}

impl From<DelegatedError> for CoverError {
    fn from(error: DelegatedError) -> Self {
        CoverError::Credential(error)
    }
}

/// `pod_ws::connect` to a covered relay: after the handshake, a credential
/// of `subject` by [`request_and_verify`] on this connection, which must
/// name that key, and then the upgrade on the same connection with the
/// credential in its own header after the caller's. A server that refuses
/// the credential, or whose credential names another issuer, window,
/// exporter or key, opens no session. `config.timeout` bounds the
/// credential and the upgrade each. The token goes in `X-Relay-Token`
/// alone, as in `pod_ws::connect`.
pub async fn connect(config: &WsClientConfig, token: &str, subject: [u8; 32]) -> Result<RelaySession, CoverError> {
    config.validate().map_err(ConnectError::Config)?;
    if token.contains(['\r', '\n']) {
        return Err(ConnectError::Config("the relay token contains a line break".into()).into());
    }
    let at = &config.endpoint;
    let way = &config.way;
    // Checked before anything connects.
    let extra = way.extra(&at.host)?;
    let (mut tls, peer) =
        way.open_tls(&at.host, at.port, &config.server_name, &config.trust, config.timeout, &[]).await?;
    let asked = request_and_verify(&mut tls, token, subject, &config.server_name, crate::pool::now_ms() / 1000);
    let (credential, _) = tokio::time::timeout(config.timeout, asked)
        .await
        .map_err(|_| ConnectError::Timeout { step: "the cover credential", after: config.timeout })??;
    delegate::for_subject(&credential, subject)?;
    let mut carried: Vec<Header> =
        extra.iter().map(|(name, value)| (name, Zeroizing::new(value.to_string()))).collect();
    carried.push((wire::CREDENTIAL_HEADER, Zeroizing::new(wire::encode_wire(&credential))));
    let extra = Extra::checked(carried)?;
    let host_header = pod_proxy::authority(&at.host, at.port);
    let upgraded = upgrade_taking(tls, &host_header, &at.path, token, &extra);
    let (tls, pending, offer) = tokio::time::timeout(config.timeout, upgraded)
        .await
        .map_err(|_| ConnectError::Timeout { step: "the WebSocket upgrade", after: config.timeout })??;
    let session = RelaySession::over_tls(tls, peer, pending, config.idle_timeout, WRITE_TIMEOUT);
    Ok(session.with_limits(config.limits).with_taken(offer))
}

/// The exporter of a client's TLS connection that a credential binds: the
/// same bytes as the server's.
pub fn exporter(connection: &ClientConnection) -> Option<[u8; 32]> {
    connection.export_keying_material([0u8; 32], wire::EXPORTER_LABEL, Some(wire::EXPORTER_CONTEXT)).ok()
}

/// Ask `tls`, an authenticated connection to the cover `name`, for a
/// credential of `subject_key`, and verify it against the issuer key that
/// the answer carries over that connection, the `name`, `now` (seconds of
/// the Unix epoch) and the connection's exporter. The leaf is only required
/// to exist: it authenticates the name, and no key of the credential comes
/// from it. `token` goes in `X-Relay-Token` and nowhere else: no error
/// quotes it. The connection stays open for the upgrade.
pub async fn request_and_verify<S>(
    tls: &mut TlsStream<S>,
    token: &str,
    subject_key: [u8; 32],
    name: &str,
    now: i64,
) -> Result<(Credential, VerifyingKey), DelegatedError>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let exporter = {
        let (_, connection) = tls.get_ref();
        connection.peer_certificates().and_then(|chain| chain.first()).ok_or(DelegatedError::NoLeaf)?;
        exporter(connection).ok_or(DelegatedError::NoExporter)?
    };
    let request = delegate::request(name, token, subject_key)?;
    tls.write_all(request.as_bytes()).await.map_err(DelegatedError::Io)?;
    tls.flush().await.map_err(DelegatedError::Io)?;
    let mut read = Vec::new();
    let mut chunk = [0u8; 4096];
    let (status, body) = loop {
        if let Some(answer) = delegate::answer(&read)? {
            break answer;
        }
        let n = tls.read(&mut chunk).await.map_err(DelegatedError::Io)?;
        if n == 0 {
            return Err(DelegatedError::Http("the answer ended before its body".into()));
        }
        read.extend_from_slice(&chunk[..n]);
    };
    delegate::verified(status, &body, token, name, &exporter, now)
}
