//! The cover at the daemon's public listener (podssh #225, T-764 to T-767):
//! with `podrelay serve --cover DIR`, the cover decides each request before
//! any road. A path of no road gets the site (its page, an asset, its own
//! 404); a document or a probe gets the site's 404, as they move to the
//! owner's control socket (`ssh::control`); a road of a token gets the
//! site's 404 unless the upgrade carries a delegated credential that the
//! road's pinned issuer signed for this name and this connection's TLS
//! exporter; `POST /v1/delegate` with a token gives that credential; the
//! mint takes a POST with a body alone. The table of the routes and their
//! reach is `pod_relay_core::ssh::routes`. The cleartext road has no
//! exporter: under a cover each road there gets the site's 404.

use pod_cover::wire;
use pod_proxy::http::request::{Request, refusal};
use pod_relay_core::ssh::routes::{self, Id, Reach, Served};
use pod_relay_core::ssh::target::{TOKEN_HEADER, path_token, token_of};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

use crate::ssh::cover::Cover;
use crate::ssh::mint::BODY_MOST;
use crate::ssh::request::body;
use crate::ssh::{Ssh, docs, now_ms};

/// What the cover decides of one request of the public listener.
pub(crate) enum Gate {
    /// The road serves it.
    Pass,
    /// This answer, and the end of the connection.
    Answer(Vec<u8>),
    /// `POST /v1/delegate` of a client that proved its token.
    Delegate,
}

/// The cover's decision on `head` at the public listener, before any road:
/// `exporter` is the TLS exporter of the connection, none in cleartext.
pub(crate) fn gate(ssh: &Ssh, cover: &Cover, head: &Request, exporter: Option<[u8; 32]>, sni: Option<&str>) -> Gate {
    // The contract's path form of a token names the road's path and its
    // token; a header wins.
    let read = path_token(&head.target).ok().flatten();
    let target = read.as_ref().map_or(head.target.as_str(), |read| read.target.as_str());
    let path = target.split('?').next().unwrap_or_default();
    // DERP and iroh are no roads under a cover: their clients carry no
    // credential, and their paths are the site's.
    let Some(route) = routes::classify(&head.method, path, Served::default()) else {
        return Gate::Answer(cover.respond(sni, head));
    };
    let refused = match route.reach {
        Reach::Local => true,
        // A road of a token takes the cover's credential. The delegate road
        // is the one that issues it, so it takes the token alone.
        Reach::Token if route.id != Id::Delegate => !credential_ok(cover, head, exporter, sni),
        Reach::Token => !token_ok(ssh, head, read.map(|read| read.token)),
        Reach::Open => false,
    };
    if refused {
        return Gate::Answer(cover.not_found(head));
    }
    let length = head.header("content-length").and_then(|l| l.trim().parse::<usize>().ok()).unwrap_or(0);
    match route.id {
        Id::Delegate => Gate::Delegate,
        // A POST with a body alone, and each other method 405.
        Id::Mint if head.method != "POST" => Gate::Answer(refusal(405, "the mint takes a POST", &[("Allow", "POST")])),
        Id::Mint if length == 0 => Gate::Answer(refusal(400, "the mint takes a JSON body", &[])),
        _ => Gate::Pass,
    }
}

/// The cover's answer of a request of the cleartext road: the site's 404
/// for each road and document, the site for each other path.
pub(crate) fn cleartext(cover: &Cover, head: &Request) -> Vec<u8> {
    let path = head.target.split('?').next().unwrap_or_default();
    match routes::classify(&head.method, path, Served::default()) {
        Some(_) => cover.not_found(head),
        None => cover.respond(None, head),
    }
}

/// Whether the upgrade carries a cover credential that the road's pinned
/// issuer signed, for this name, now, and bound to this connection's
/// exporter. One already spent is refused as a replay.
fn credential_ok(cover: &Cover, head: &Request, exporter: Option<[u8; 32]>, sni: Option<&str>) -> bool {
    let Some(exporter) = exporter else { return false };
    let Some(value) = head.header(wire::CREDENTIAL_HEADER) else { return false };
    let Ok(credential) = wire::decode_wire(value) else { return false };
    cover.admit(&credential, &exporter, now_secs(), sni).is_ok()
}

/// Whether the request carries a token that the road minted and that is
/// still good, without spending a token of one session.
fn token_ok(ssh: &Ssh, head: &Request, in_path: Option<String>) -> bool {
    token_of(head.header(TOKEN_HEADER), &head.target).or(in_path).is_some_and(|token| ssh.token_ok(&token))
}

fn now_secs() -> i64 {
    i64::try_from(now_ms() / 1000).unwrap_or(0)
}

/// `POST /v1/delegate`: the credential of this cover name for the subject
/// key in the body, bound to the exporter of this connection. Whether the
/// connection stays open for its upgrade: a client that asks `keep-alive`
/// goes on, on this same TLS connection, whose exporter the credential
/// bound.
pub(crate) async fn delegate<S>(
    stream: &mut S,
    head: &Request,
    pending: Vec<u8>,
    ssh: &Ssh,
    cover: &Cover,
    exporter: Option<[u8; 32]>,
    name: Option<&str>,
) -> bool
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let kept = head.header("connection").is_some_and(|value| value.trim().eq_ignore_ascii_case("keep-alive"));
    if head.method != "POST" {
        return close(stream, refusal(405, "the credential takes a POST", &[("Allow", "POST")])).await;
    }
    let sent = match body(stream, head, pending, BODY_MOST, routes::path::DELEGATE).await {
        Ok(sent) => sent,
        Err(refused) => return close(stream, refused).await,
    };
    let subject = match wire::subject_key(&String::from_utf8_lossy(&sent)) {
        Ok(subject) => subject,
        Err(why) => return close(stream, refusal(400, &why, &[])).await,
    };
    let Some(exporter) = exporter else {
        return close(stream, refusal(503, "the credential needs a TLS connection's exporter", &[])).await;
    };
    match cover.issue(subject, now_secs(), &exporter, name) {
        Ok(credential) => {
            ssh.event(&format!("delegate {}", cover.name));
            let body = wire::encode_with_issuer(&credential, &cover.issuer().pinned());
            let reply = docs::text(&body);
            if !kept {
                return close(stream, reply).await;
            }
            let reply = String::from_utf8_lossy(&reply).replacen("Connection: close\r\n", "", 1);
            stream.write_all(reply.as_bytes()).await.is_ok() && stream.flush().await.is_ok()
        }
        Err(why) => close(stream, refusal(503, &format!("the credential: {why}"), &[])).await,
    }
}

/// Write `reply`, end the connection, and say that it ended.
async fn close<S: AsyncRead + AsyncWrite + Unpin>(stream: &mut S, reply: Vec<u8>) -> bool {
    crate::ssh::request::answer(stream, reply).await;
    false
}
