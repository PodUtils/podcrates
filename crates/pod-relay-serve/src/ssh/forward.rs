//! `GET /connect/<host>/<port>`: the token, the target and its policy, the
//! dial before the upgrade, then binary frames both ways with the
//! contract's limits and close codes (the module `pump`). The token, the
//! target, its policy and its route come before the `426` of a GET with no
//! upgrade, as the default relay checks them; a bad target by its form is a
//! `400` before any resolver. A client frame past `max_frame_bytes` gets the
//! contract's Close, `1009 frame larger than 262144 bytes`. A client of
//! `?end=frame` or `?taken=frame` gets one hello for both as its first frame,
//! before a lazy dial too, and with `?taken=frame` the window in the head of
//! the `101` (the module `taken`). The token is the
//! credential of each upgrade, so a page of each origin can open one.

use std::net::IpAddr;
use std::sync::Arc;

use pod_proxy::http::request::Request;

use crate::ssh::request::refusal;
use pod_relay_core::contract::ssh::{NO_BYTE_CAP, SESSION_HEADER};
use pod_relay_core::ssh::asked::{self, Asked, asked, oversize, taken::HEADER};
use pod_relay_core::ssh::policy::shown;
use pod_relay_core::ssh::stop;
use pod_relay_core::ssh::target::{TOKEN_HEADER, token_of};
use pod_ws::server::{self, OriginPolicy};
use pod_ws::session::RelaySession;
use pod_ws::{SessionError, frame};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

use super::Ssh;
use super::dial::{cannot_reach, plan, target as dial};
use super::egress::Plan;
use super::pump::{AfterClose, EndFrame, closing, pump};
use super::request::answer;
use super::taken::WINDOW;

/// The largest client frame that the session reads, so that one past the
/// contract's `max_frame_bytes` gets the contract's Close, where the reader
/// of `pod-ws` closes with `1002`: four times the contract's frame.
const OVERSIZE_READ: usize = 4 * frame::FORWARD_MAX_FRAME;
/// One read of `?precheck`.
const PRECHECK_READ: usize = 16 * 1024;

/// Serve one `/connect/` request on `stream`, `pending` the bytes that came
/// after its head, of a client at `from`, whom its lines name.
pub async fn connect<S>(mut stream: S, head: Request, pending: Vec<u8>, ssh: Arc<Ssh>, from: Option<IpAddr>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // A token of one session is spent here, whatever the upgrade's end, so
    // that a hop that read it in cleartext has no second use.
    let token = token_of(head.header(TOKEN_HEADER), &head.target);
    let client = Ssh::client(from);
    let Some(token) = token.filter(|t| ssh.take_token(t)) else {
        return answer(&mut stream, ssh.refused(&client, 403, "forward: missing or wrong token", None)).await;
    };
    // The token's key, and its budget, before anything is dialed.
    let meter = match ssh.usage.meter(&token, ssh.mint.keyed()) {
        Ok(meter) => meter,
        Err(why) => return answer(&mut stream, ssh.refused(&client, 403, &format!("forward: {why}"), None)).await,
    };
    let Some(asked) = asked(&head.target) else {
        let why = format!("{}: the path is /connect/HOST/PORT", path(&head.target));
        return answer(&mut stream, refusal(400, &why, &[])).await;
    };
    let target = shown(&asked.host, asked.port);
    let of = client.to(&target);
    // A bad target by its form, before any name resolves.
    if let Some(why) = ssh.policy.bad_target(&asked.host, asked.port) {
        return answer(&mut stream, ssh.refused(&of, 400, &format!("forward: {why}"), None)).await;
    }
    // A GET with no upgrade asks no resolver, as the default relay: an IPv6
    // address with no route out is its 502, any other its 426.
    if !server::asks_upgrade(&head) {
        let literal = asked.host.parse::<IpAddr>().is_ok() || asked.family == Some(6);
        let planned = plan(&ssh.policy, &ssh.ipv6, &ssh.egress, &asked.host, asked.port, asked.family);
        if literal && let Err(refused) = planned.await {
            let said = ssh.refused(&of, refused.status(), &refused.answer(), refused.logged());
            return answer(&mut stream, said).await;
        }
        if let Err(refused) = server::check_upgrade_with(&head, &OriginPolicy::Any) {
            return answer(&mut stream, refused.answer()).await;
        }
    }
    let planned = match plan(&ssh.policy, &ssh.ipv6, &ssh.egress, &asked.host, asked.port, asked.family).await {
        Ok(planned) => planned,
        Err(refused) => {
            let said = ssh.refused(&of, refused.status(), &refused.answer(), refused.logged());
            return answer(&mut stream, said).await;
        }
    };
    let key = match server::check_upgrade_with(&head, &OriginPolicy::Any) {
        Ok(key) => key,
        Err(refused) => return answer(&mut stream, refused.answer()).await,
    };
    let mut early = Vec::new();
    let dialed = if asked.lazy {
        None
    } else {
        match dial(&asked.host, &planned, &ssh).await {
            Ok(mut tcp) => {
                if !asked.precheck.is_zero() {
                    let mut buf = vec![0u8; PRECHECK_READ];
                    if let Ok(Ok(n)) = tokio::time::timeout(asked.precheck, tcp.read(&mut buf)).await {
                        early.extend_from_slice(&buf[..n]);
                    }
                }
                Some(tcp)
            }
            // A proxy's refusal too: the road's 502, with the proxy's status.
            Err(why) => {
                let why = format!("relay: {}", cannot_reach(&target, &why));
                ssh.event_of(&of, &format!("refused 502 {}", why.trim_start_matches("relay: ")));
                return answer(&mut stream, refusal(502, &why, &[])).await;
            }
        }
    };
    let (window, cap) = (WINDOW.to_string(), session_cap(&ssh));
    let said = [(SESSION_HEADER, cap.as_str()), (HEADER, window.as_str())];
    let switching = server::switching_with(&key, if asked.taken_frame { &said[..] } else { &said[..1] });
    if stream.write_all(&switching).await.is_err() {
        return;
    }
    ssh.event_of(&of, "upgrade");
    // The client's Close is answered once the target's bytes are over.
    let session = Arc::new(server::session(stream, pending, None).holding_close_answer());
    session.set_receive_cap(OVERSIZE_READ);
    if let Some(hello) = asked.hello(WINDOW)
        && session.send_text(&hello).await.is_err()
    {
        return;
    }
    // The bytes that the target took before the pump.
    let mut taken = 0;
    let mut end_frame = if asked.end_frame { EndFrame::Asked } else { EndFrame::Off };
    let tcp = match dialed {
        Some(tcp) => tcp,
        // `?dial=lazy`: the target is dialed once the client's first bytes
        // come, or a planned stop ends the wait.
        None => match lazy(&session, &asked, &planned, &ssh).await {
            Ok((mut tcp, first)) => {
                if tcp.write_all(&first).await.is_err() {
                    let _ = session.send_close(1011, "write failed: the target took no bytes").await;
                    return;
                }
                if first.is_empty() {
                    // The client's side ended before its first byte.
                    let _ = tcp.shutdown().await;
                    end_frame = EndFrame::Came;
                }
                meter.up(first.len());
                taken = first.len() as u64;
                tcp
            }
            Err(Some(why)) => {
                let _ = session.send_close(1011, &format!("connect failed: {why}")).await;
                return;
            }
            Err(None) => return,
        },
    };
    let taken = asked.taken_frame.then_some(taken);
    let after = AfterClose::Drains { idle: ssh.limits.half_closed, end_frame, taken };
    pump(session, tcp.into_split(), early, ssh, after, meter, of).await;
}

/// [`first_then_dial`], or `Err(None)` once a planned stop closed the
/// session with `1012` and its client answered.
async fn lazy<S>(
    session: &RelaySession<S>,
    asked: &Asked,
    planned: &Plan,
    ssh: &Ssh,
) -> Result<(TcpStream, Vec<u8>), Option<String>>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let mut socket = ssh.stop.socket();
    tokio::select! {
        first = first_then_dial(session, asked, planned, ssh) => first,
        () = socket.stopped() => {
            if session.send_close(stop::CODE, stop::REASON).await.is_ok() {
                closing(session).await;
            }
            Err(None)
        }
    }
}

/// `?dial=lazy`: wait for the client's first payload, then dial. The payload
/// is empty when an end frame came first. `Err(None)` when the client went
/// first.
async fn first_then_dial<S>(
    session: &RelaySession<S>,
    asked: &Asked,
    planned: &Plan,
    ssh: &Ssh,
) -> Result<(TcpStream, Vec<u8>), Option<String>>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    loop {
        let f = match session.read_frame().await {
            Ok(f) => f,
            Err(e) => {
                if matches!(e, SessionError::TooLarge(_)) {
                    closing(session).await;
                }
                return Err(None);
            }
        };
        match f.opcode {
            frame::OPCODE_BINARY | frame::OPCODE_CONTINUATION if f.payload.len() > frame::FORWARD_MAX_FRAME => {
                if session.send_close(1009, &oversize()).await.is_ok() {
                    closing(session).await;
                }
                return Err(None);
            }
            frame::OPCODE_BINARY | frame::OPCODE_CONTINUATION if !f.payload.is_empty() => {
                return dial(&asked.host, planned, ssh).await.map(|tcp| (tcp, f.payload)).map_err(Some);
            }
            frame::OPCODE_TEXT if asked.end_frame && asked::end_frame::is_end(&f.payload) => {
                return dial(&asked.host, planned, ssh).await.map(|tcp| (tcp, Vec::new())).map_err(Some);
            }
            frame::OPCODE_CLOSE => {
                let _ = session.send_close(1000, "client closed before the target was dialed").await;
                return Err(None);
            }
            _ => {}
        }
    }
}

/// The path of a target, with no query: a query can hold a token.
fn path(target: &str) -> &str {
    target.split('?').next().unwrap_or_default()
}

/// The value of [`SESSION_HEADER`]: the cap of a session that is in force now.
pub(super) fn session_cap(ssh: &Ssh) -> String {
    ssh.limits.bytes.min(NO_BYTE_CAP).to_string()
}
