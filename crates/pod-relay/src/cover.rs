//! The client's side of a covered relay's credential (podssh-ws
//! `delegated.rs`, `request_and_verify`; feature `cover`): on an
//! authenticated TLS connection to the cover name, `POST /v1/delegate`
//! for a subject key, and the credential of its answer, verified against
//! the issuer key that the answer carries, the name, the time and the
//! exporter of this connection. The upgrade that carries the credential
//! (`pod_cover::wire::CREDENTIAL_HEADER`) must follow on the same
//! connection. The forms and the checks are `pod_cover::delegate`.

use ed25519_dalek::VerifyingKey;
use pod_cover::delegate::{self, DelegatedError};
use pod_cover::{Credential, wire};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::ClientConnection;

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
