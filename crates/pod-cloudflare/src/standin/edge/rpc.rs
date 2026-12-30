//! The control stream of the stand-in edge, the same on each leg: the
//! bootstrap, `registerConnection` and `unregisterConnection`. The HTTP/2
//! leg gives the bodies of its control-stream request; the QUIC leg gives
//! the first stream that the client opens.

use std::sync::atomic::Ordering;
use std::time::Duration;

use crate::cloudflare::capnp::{Builder, Message};
use crate::cloudflare::schema::{METHOD_UNREGISTER_CONNECTION, REGISTRATION_SERVER_ID};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use uuid::Uuid;

use super::{Edge, Leg, Registration, Reply};

// rpc.capnp: the tags of the unions that the RPC uses.
const MSG_CALL: u16 = 2;
const MSG_RETURN: u16 = 3;
const MSG_BOOTSTRAP: u16 = 8;
const CAP_SENDER_HOSTED: u16 = 1;
/// The capability that the edge exports.
const EDGE_EXPORT: u32 = 42;

/// Serve the control stream of one connection of `leg` to its end. The
/// tunnel of the connection leaves the map at the end.
pub(super) async fn control<R, W>(edge: &Edge, read: R, write: W, leg: Leg) -> Result<(), Box<dyn std::error::Error>>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let conn_id = edge.next_conn.fetch_add(1, Ordering::SeqCst);
    let mut hostname = None;
    let result = rpc(edge, read, write, &leg, conn_id, &mut hostname).await;
    if let Some(hostname) = hostname {
        let mut tunnels = edge.tunnels.lock().unwrap();
        if let Some(list) = tunnels.get_mut(&hostname) {
            list.retain(|(id, _)| *id != conn_id);
            if list.is_empty() {
                tunnels.remove(&hostname);
            }
        }
    }
    result
}

/// The RPC of the control stream, on the side of the edge.
async fn rpc<R, W>(
    edge: &Edge,
    mut read: R,
    mut write: W,
    leg: &Leg,
    conn_id: usize,
    hostname: &mut Option<String>,
) -> Result<(), Box<dyn std::error::Error>>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    // The edge asks for the bootstrap of the client (question 7).
    let mut b = Builder::new();
    let root = b.init_root(1, 1);
    b.set_u16(root, 0, MSG_BOOTSTRAP);
    let boot = b.init_struct(root, 0, 1, 1);
    b.set_u32(boot, 0, 7);
    write.write_all(&b.to_bytes()).await?;
    while let Some(message) = Message::read(&mut read).await? {
        let root = message.root()?;
        match root.get_u16(0) {
            MSG_BOOTSTRAP => {
                let question = root.get_struct(0)?.ok_or("empty bootstrap")?.get_u32(0);
                let mut b = Builder::new();
                let r = b.init_root(1, 1);
                b.set_u16(r, 0, MSG_RETURN);
                let ret = b.init_struct(r, 0, 2, 1);
                b.set_u32(ret, 0, question);
                let payload = b.init_struct(ret, 0, 0, 2);
                b.set_capability(payload, 0, 0);
                let table = b.init_struct_list(payload, 1, 1, 1, 1);
                b.set_u16(table[0], 0, CAP_SENDER_HOSTED);
                b.set_u32(table[0], 1, EDGE_EXPORT);
                write.write_all(&b.to_bytes()).await?;
            }
            MSG_CALL => {
                let call = root.get_struct(0)?.ok_or("empty call")?;
                let question = call.get_u32(0);
                if call.get_u64(1) != REGISTRATION_SERVER_ID {
                    continue;
                }
                let reply = if call.get_u16(2) == METHOD_UNREGISTER_CONNECTION {
                    edge.unregistrations.fetch_add(1, Ordering::SeqCst);
                    ReplyBody::Empty
                } else {
                    let params = call.get_struct(1)?.ok_or("no payload")?.get_struct(0)?.ok_or("no parameters")?;
                    register(edge, &params, leg, conn_id, hostname)?
                };
                write.write_all(&return_message(question, &reply)).await?;
            }
            // Return (the answer to the bootstrap), Finish and Release.
            _ => {}
        }
    }
    Ok(())
}

enum ReplyBody {
    Empty,
    Details(String),
    /// The cause and, with a retry, its wait.
    Refused(String, Option<Duration>),
}

fn register(
    edge: &Edge,
    params: &crate::cloudflare::capnp::StructReader<'_>,
    leg: &Leg,
    conn_id: usize,
    hostname: &mut Option<String>,
) -> Result<ReplyBody, Box<dyn std::error::Error>> {
    let auth = params.get_struct(0)?.ok_or("no auth")?;
    let client = params.get_struct(2)?.ok_or("no options")?.get_struct(0)?.ok_or("no client info")?;
    let account_tag = auth.get_text(0)?;
    let secret = auth.get_data(1)?;
    let tunnel_id = params.get_data(1)?;
    let issued = edge.api.issued_by_id(&tunnel_id);
    let valid = issued.as_ref().is_some_and(|t| t.account_tag == account_tag && t.secret == secret);
    let scripted = edge.script.lock().unwrap().pop_front();
    let reply = scripted.unwrap_or_else(|| edge.reply.lock().unwrap().clone());
    let accepted = valid && reply == Reply::Accept;
    edge.registrations.lock().unwrap().push(Registration {
        conn_index: params.get_u8(0),
        account_tag,
        secret,
        tunnel_id: Uuid::from_slice(&tunnel_id).unwrap_or_default(),
        features: client.get_text_list(1)?,
        client_id: client.get_data(0)?,
        accepted,
        leg: leg.name(),
    });
    if let (true, Some(issued)) = (accepted, issued) {
        edge.tunnels.lock().unwrap().entry(issued.hostname.clone()).or_default().push((conn_id, leg.clone()));
        *hostname = Some(issued.hostname);
        return Ok(ReplyBody::Details("standin1".into()));
    }
    Ok(match reply {
        Reply::Refuse(cause) => ReplyBody::Refused(cause, None),
        Reply::RefuseRetry { cause, after } => ReplyBody::Refused(cause, Some(after)),
        Reply::Accept => ReplyBody::Refused("the tunnel or its secret is not known".into(), None),
    })
}

/// A `Return` for `question`: `ConnectionResponse` or an empty result.
fn return_message(question: u32, body: &ReplyBody) -> Vec<u8> {
    let mut b = Builder::new();
    let r = b.init_root(1, 1);
    b.set_u16(r, 0, MSG_RETURN);
    let ret = b.init_struct(r, 0, 2, 1);
    b.set_u32(ret, 0, question);
    let payload = b.init_struct(ret, 0, 0, 2);
    match body {
        ReplyBody::Empty => {
            b.init_struct(payload, 0, 0, 0);
        }
        ReplyBody::Details(location) => {
            let results = b.init_struct(payload, 0, 0, 1);
            let response = b.init_struct(results, 0, 1, 1);
            b.set_u16(response, 0, 1);
            let details = b.init_struct(response, 0, 1, 2);
            b.set_data(details, 0, Uuid::new_v4().as_bytes());
            b.set_text(details, 1, location);
        }
        ReplyBody::Refused(cause, retry) => {
            let results = b.init_struct(payload, 0, 0, 1);
            let response = b.init_struct(results, 0, 1, 1);
            b.set_u16(response, 0, 0);
            // ConnectionError: cause, retryAfter (ns), shouldRetry.
            let error = b.init_struct(response, 0, 2, 1);
            b.set_text(error, 0, cause);
            if let Some(after) = retry {
                b.set_u64(error, 0, u64::try_from(after.as_nanos()).unwrap_or(u64::MAX));
                b.set_bool(error, 64, true);
            }
        }
    }
    b.to_bytes()
}
