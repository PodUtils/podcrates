//! Split-HTTP forward transport (`POST`/`GET`/`DELETE /s/<sid>`): carries a
//! full-duplex TCP session over bounded HTTP/1.1 requests with exact
//! `Content-Length` responses (no chunked transfer encoding), matching
//! `pod-relay`'s Split-HTTP wire contract.

mod session;
pub use session::{IDLE_TIMEOUT, MAX_CHUNK, MAX_WAIT_MS, Sessions, valid_sid};

use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use pod_proxy::http::request::{Request, read_request};
use pod_relay_core::ssh::http_road::{digest, same};
use pod_relay_core::ssh::policy::shown;
use pod_relay_core::ssh::routes::path;
use pod_relay_core::ssh::said::Of;
use pod_relay_core::ssh::target::{TOKEN_HEADER, path_token, token_of};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{Mutex as AsyncMutex, watch};

use session::{
    MAX_SESSIONS, RxState, SplitSession, cancelled, decode_host, parse_max, parse_wait, query_param, spawn_reaper,
    split_refuse,
};

use super::Ssh;
use super::dial::{cannot_reach, plan, target as dial};
use super::http_road::answers::{body as read_body, whole, write};
use super::request::{Kept, origin_form, slow_down, strike};

/// Keep-alive idle timeout waiting for the next HTTP/1.1 request on a socket.
const KEEP_IDLE: Duration = Duration::from_secs(60);
/// Header signaling clean upstream TCP EOF to the client.
const EOF_HEADER: &str = "X-Relay-Eof";

/// Serve Split-HTTP requests (`/s/<sid>`) on `stream`, keeping HTTP/1.1
/// connections alive across requests and returning any non-`/s/` request to
/// the caller's router.
pub async fn serve<S>(
    mut stream: S,
    mut head: Request,
    mut pending: Vec<u8>,
    ssh: Arc<Ssh>,
    from: Option<IpAddr>,
) -> Option<Kept<S>>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let mut first = true;
    loop {
        if !first {
            match path_token(&head.target) {
                Ok(Some(read)) => {
                    head.target = read.target;
                    if head.header(TOKEN_HEADER).is_none() {
                        head.headers.push((TOKEN_HEADER.to_string(), read.token));
                    }
                }
                Ok(None) => {}
                Err(why) => {
                    let _ = write(&mut stream, split_refuse(400, why, &[], false), false).await;
                    let _ = stream.shutdown().await;
                    return None;
                }
            }
        }
        let req_path = head.target.split('?').next().unwrap_or_default().to_string();
        if !first && let Err(braked) = strike(&ssh, &head, &req_path, from) {
            slow_down(&mut stream, &head, pending, &req_path, braked, &ssh).await;
            return None;
        }
        first = false;

        let keep = head.minor == 1 && !head.has_token("connection", "close");
        let max_body = if head.method == "POST" { MAX_CHUNK } else { 0 };
        let (body, rest) = match read_body(&mut stream, &head, pending, max_body).await {
            Ok(read) => read,
            Err(Some((413, _))) => {
                let _ = write(&mut stream, split_refuse(413, "split: body too large", &[], false), false).await;
                let _ = stream.shutdown().await;
                return None;
            }
            Err(Some((status, why))) => {
                let _ = write(&mut stream, split_refuse(status, &why, &[], false), false).await;
                let _ = stream.shutdown().await;
                return None;
            }
            Err(None) => return None,
        };

        let reply = handle_one(&head, &req_path, body, &ssh, from, keep).await;
        if write(&mut stream, reply, keep).await != Some(true) {
            let _ = stream.shutdown().await;
            return None;
        }

        let Ok(Ok((mut next, after))) = tokio::time::timeout(KEEP_IDLE, read_request(&mut stream, rest)).await else {
            let _ = stream.shutdown().await;
            return None;
        };
        origin_form(&mut next);
        let next_path = next.target.split('?').next().unwrap_or_default();
        let next_split = next_path.starts_with(path::SPLIT_HTTP)
            || path_token(&next.target)
                .ok()
                .flatten()
                .is_some_and(|r| r.target.split('?').next().unwrap_or_default().starts_with(path::SPLIT_HTTP));
        if !next_split {
            return Some((stream, next, after));
        }
        (head, pending) = (next, after);
    }
}

async fn handle_one(
    head: &Request,
    req_path: &str,
    body: Vec<u8>,
    ssh: &Arc<Ssh>,
    from: Option<IpAddr>,
    keep: bool,
) -> Vec<u8> {
    let sid = req_path.strip_prefix(path::SPLIT_HTTP).unwrap_or("");
    if !valid_sid(sid) {
        return split_refuse(400, "split: bad session id", &[], keep);
    }
    if !matches!(head.method.as_str(), "POST" | "GET" | "DELETE") {
        return split_refuse(405, "split: method not allowed", &[("Allow", "GET, POST, DELETE".into())], keep);
    }

    let client = Ssh::client(from);
    let Some(token) = token_of(head.header(TOKEN_HEADER), &head.target).filter(|t| ssh.token_ok(t)) else {
        ssh.say_refused(&client, 403, "split: missing or wrong token", None);
        return split_refuse(403, "split: missing or wrong token", &[], keep);
    };
    let token_hash = digest(&token);

    match head.method.as_str() {
        "DELETE" => handle_delete(sid, &token_hash, ssh, keep).await,
        "GET" => handle_get(head, sid, &token_hash, ssh, keep).await,
        "POST" => handle_post(head, sid, &token, &token_hash, body, ssh, &client, keep).await,
        _ => unreachable!(),
    }
}

async fn handle_delete(sid: &str, token_hash: &[u8; 32], ssh: &Arc<Ssh>, keep: bool) -> Vec<u8> {
    let Some(session) = ssh.split.get(sid) else {
        return split_refuse(404, "split: no such session", &[], keep);
    };
    if !same(&session.token_hash, token_hash) {
        return split_refuse(403, "split: session token mismatch", &[], keep);
    }
    ssh.split.remove(sid);
    session.close_with(410, "split: client closed").await;
    whole(200, &[], &[], "", keep)
}

async fn handle_get(head: &Request, sid: &str, token_hash: &[u8; 32], ssh: &Arc<Ssh>, keep: bool) -> Vec<u8> {
    let Some(session) = ssh.split.get(sid) else {
        return split_refuse(404, "split: no such session", &[], keep);
    };
    if !same(&session.token_hash, token_hash) {
        return split_refuse(403, "split: session token mismatch", &[], keep);
    }
    if let Err(reply) = check_target_match(head, &session, keep) {
        return reply;
    }
    if let Some((status, why)) = session.closed_reason() {
        ssh.split.remove(sid);
        return split_refuse(status, &why, &[], keep);
    }
    let max = parse_max(&head.target);
    let wait = parse_wait(&head.target, 2_000);
    read_rx(sid, &session, ssh, max, wait, keep).await
}

#[allow(clippy::too_many_arguments)]
async fn handle_post(
    head: &Request,
    sid: &str,
    token: &str,
    token_hash: &[u8; 32],
    body: Vec<u8>,
    ssh: &Arc<Ssh>,
    client: &Of,
    keep: bool,
) -> Vec<u8> {
    let session = match ssh.split.get(sid) {
        Some(existing) => {
            if !same(&existing.token_hash, token_hash) {
                return split_refuse(403, "split: session token mismatch", &[], keep);
            }
            if let Err(reply) = check_target_match(head, &existing, keep) {
                return reply;
            }
            if let Some((status, why)) = existing.closed_reason() {
                ssh.split.remove(sid);
                return split_refuse(status, &why, &[], keep);
            }
            existing
        }
        None => match create_session(head, sid, token, *token_hash, ssh, client, keep).await {
            Ok(created) => created,
            Err(reply) => return reply,
        },
    };

    if !body.is_empty() {
        if !session.record_bytes(body.len()) {
            ssh.split.remove(sid);
            session.close_with(413, "split: session byte cap").await;
            return split_refuse(413, "split: session byte cap", &[], keep);
        }
        let mut tx = session.tx.lock().await;
        if let Some((status, why)) = session.closed_reason() {
            ssh.split.remove(sid);
            return split_refuse(status, &why, &[], keep);
        }
        let Some(writer) = tx.as_mut() else {
            return split_refuse(410, "split: session closed", &[], keep);
        };
        session.touch();
        if writer.write_all(&body).await.is_err() {
            *tx = None;
            drop(tx);
            ssh.split.remove(sid);
            session.close_with(502, "split: target write failed").await;
            return split_refuse(502, "split: target write failed", &[], keep);
        }
        session.meter.up(body.len());
    }

    if query_param(&head.target, "piggyback") == Some("1") {
        let max = parse_max(&head.target);
        let wait = parse_wait(&head.target, 30);
        return read_rx(sid, &session, ssh, max, wait, keep).await;
    }

    let eof = session.rx.lock().await.eof;
    if eof { whole(200, &[(EOF_HEADER, "1".into())], &[], "", keep) } else { whole(200, &[], &[], "", keep) }
}

fn check_target_match(head: &Request, session: &SplitSession, keep: bool) -> Result<(), Vec<u8>> {
    if let Some(raw_host) = query_param(&head.target, "host")
        && !decode_host(raw_host).eq_ignore_ascii_case(&session.target_host)
    {
        return Err(split_refuse(400, "split: session target mismatch", &[], keep));
    }
    if let Some(raw_port) = query_param(&head.target, "port")
        && raw_port.parse::<u16>().ok() != Some(session.target_port)
    {
        return Err(split_refuse(400, "split: session target mismatch", &[], keep));
    }
    Ok(())
}

async fn create_session(
    head: &Request,
    sid: &str,
    token: &str,
    token_hash: [u8; 32],
    ssh: &Arc<Ssh>,
    client: &Of,
    keep: bool,
) -> Result<Arc<SplitSession>, Vec<u8>> {
    if ssh.split.restarting.load(Ordering::SeqCst) {
        return Err(split_refuse(410, "split: 1012 relay restarting", &[], keep));
    }
    let meter = ssh.usage.meter(token, ssh.mint.keyed()).map_err(|why| {
        ssh.say_refused(client, 403, &format!("split: {why}"), None);
        split_refuse(403, &format!("split: {why}"), &[], keep)
    })?;
    let Some(raw_host) = query_param(&head.target, "host") else {
        return Err(split_refuse(400, "split: missing host", &[], keep));
    };
    let host = decode_host(raw_host);
    let Some(port) = query_param(&head.target, "port").and_then(|p| p.parse::<u16>().ok()).filter(|p| *p != 0) else {
        return Err(split_refuse(400, "split: bad port", &[], keep));
    };
    let target = shown(&host, port);
    let of = client.to(&target);
    if let Some(why) = ssh.policy.bad_target(&host, port) {
        ssh.say_refused(&of, 400, &format!("split: {why}"), None);
        return Err(split_refuse(400, &format!("split: {why}"), &[], keep));
    }
    let cap = match ssh.caps().total {
        0 => MAX_SESSIONS,
        n => n,
    };
    if ssh.split.live() >= cap {
        return Err(split_refuse(503, "split: too many sessions", &[], keep));
    }

    let planned = plan(&ssh.policy, &ssh.ipv6, &ssh.egress, &host, port, None).await.map_err(|refused| {
        ssh.say_refused(&of, refused.status(), &refused.answer(), refused.logged());
        split_refuse(refused.status(), &refused.answer(), &[], keep)
    })?;
    let tcp = dial(&host, &planned, ssh).await.map_err(|why| {
        let msg = format!("relay: {}", cannot_reach(&target, &why));
        ssh.event_of(&of, &format!("refused 502 {}", msg.trim_start_matches("relay: ")));
        split_refuse(502, &msg, &[], keep)
    })?;
    let (read_half, write_half) = tcp.into_split();
    let (cancel, _) = watch::channel(false);
    let session = Arc::new(SplitSession {
        token_hash,
        target_host: host,
        target_port: port,
        tx: AsyncMutex::new(Some(write_half)),
        rx: AsyncMutex::new(RxState { reader: Some(read_half), leftover: Vec::new(), eof: false }),
        bytes: AtomicU64::new(0),
        byte_cap: ssh.limits.bytes,
        last_activity_ms: AtomicU64::new(super::now_ms()),
        closed: StdMutex::new(None),
        cancel,
        reaper: StdMutex::new(None),
        meter,
        of: of.clone(),
    });

    {
        let mut table = ssh.split.lock_table();
        if let Some(existing) = table.get(sid).cloned() {
            drop(table);
            if !same(&existing.token_hash, &token_hash) {
                return Err(split_refuse(403, "split: session token mismatch", &[], keep));
            }
            return Ok(existing);
        }
        table.insert(sid.to_string(), session.clone());
    }

    let idle = ssh.limits.idle.min(IDLE_TIMEOUT);
    spawn_reaper(ssh.clone(), sid.to_string(), session.clone(), idle);
    ssh.event_of(&of, "split open");
    Ok(session)
}

async fn read_rx(
    sid: &str,
    session: &Arc<SplitSession>,
    ssh: &Arc<Ssh>,
    max: usize,
    wait: Duration,
    keep: bool,
) -> Vec<u8> {
    let mut rx = session.rx.lock().await;
    if let Some((status, why)) = session.closed_reason() {
        ssh.split.remove(sid);
        return split_refuse(status, &why, &[], keep);
    }
    if !rx.leftover.is_empty() {
        let take = rx.leftover.len().min(max);
        let data: Vec<u8> = rx.leftover.drain(..take).collect();
        let eof = rx.eof && rx.leftover.is_empty();
        drop(rx);
        session.touch();
        if eof {
            ssh.split.remove(sid);
            return whole(200, &[(EOF_HEADER, "1".into())], &data, "application/octet-stream", keep);
        }
        return whole(200, &[], &data, "application/octet-stream", keep);
    }
    if rx.eof {
        drop(rx);
        ssh.split.remove(sid);
        return whole(200, &[(EOF_HEADER, "1".into())], &[], "", keep);
    }
    let Some(reader) = rx.reader.as_mut() else {
        rx.eof = true;
        drop(rx);
        ssh.split.remove(sid);
        return whole(200, &[(EOF_HEADER, "1".into())], &[], "", keep);
    };

    let mut buf = vec![0u8; max.min(MAX_CHUNK)];
    let mut cancel_rx = session.cancel.subscribe();
    let got = tokio::select! {
        biased;
        () = cancelled(&mut cancel_rx) => {
            drop(rx);
            let (status, why) = session.closed_reason().unwrap_or((410, "split: session closed".into()));
            ssh.split.remove(sid);
            return split_refuse(status, &why, &[], keep);
        }
        res = tokio::time::timeout(wait, reader.read(&mut buf)) => res,
    };

    match got {
        Ok(Ok(0)) | Ok(Err(_)) => {
            rx.eof = true;
            rx.reader = None;
            drop(rx);
            ssh.split.remove(sid);
            whole(200, &[(EOF_HEADER, "1".into())], &[], "", keep)
        }
        Ok(Ok(n)) => {
            session.touch();
            session.meter.down(n);
            if !session.record_bytes(n) {
                drop(rx);
                ssh.split.remove(sid);
                session.close_with(413, "split: session byte cap").await;
                return split_refuse(413, "split: session byte cap", &[], keep);
            }
            let take = n.min(max);
            if n > take {
                rx.leftover.extend_from_slice(&buf[take..n]);
            }
            drop(rx);
            whole(200, &[], &buf[..take], "application/octet-stream", keep)
        }
        Err(_timeout) => {
            drop(rx);
            whole(200, &[], &[], "", keep)
        }
    }
}
