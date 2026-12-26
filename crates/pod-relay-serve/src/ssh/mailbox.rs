//! The mailbox of the pairing by a short code: magic-wormhole's mailbox
//! protocol of version 1, at `/v1/mailbox`, so that a user's own relay is
//! the meeting point of its node and its operators, with no third party. A
//! client of magic-wormhole's Python library with podssh's AppID speaks it
//! too. The road learns no code: the ends run SPAKE2 over it
//! (`pod_relay::code`), and it stores and forwards their messages
//! (`pod_relay_core::ssh::mailbox`). Each connection counts in the brake, as
//! each is an attempt; the road pings each client, and ends one that says
//! nothing for 5 minutes, or that has lived 20. A planned stop closes each
//! client with `1012 relay restarting` (`super::stop`).

use std::sync::Arc;
use std::time::Duration;

use pod_proxy::http::request::Request;
use pod_relay_core::ssh::mailbox::{self as table, stamped};
use pod_relay_core::ssh::stop;
use pod_ws::{Limits, SessionError, frame, server};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::pump::closing;
use super::request::answer;
use super::{Ssh, now_ms};

/// Where the road serves the mailbox.
pub const PATH: &str = pod_relay_core::ssh::routes::path::MAILBOX;
/// podssh's AppID, the one that `pod_relay::code` binds with: the mailbox
/// serves no other application.
pub const APPID: &str = table::APPID;
/// A client that says nothing for this long is ended.
const IDLE: Duration = Duration::from_secs(300);
/// A connection lives this long at most: a code lives 10 minutes.
const LIFE: Duration = Duration::from_secs(20 * 60);
/// The road pings each client this often, so that a path that ends a quiet
/// connection keeps it.
const PING_EVERY: Duration = Duration::from_secs(30);

/// Serve one client of the mailbox of `ssh` on `stream`, from its
/// upgrade.
pub async fn request<S>(mut stream: S, head: Request, pending: Vec<u8>, ssh: Arc<Ssh>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let key = match server::check_upgrade(&head) {
        Ok(key) => key,
        Err(refused) => return answer(&mut stream, refused.answer()).await,
    };
    if stream.write_all(&server::switching(&key)).await.is_err() {
        return;
    }
    let limits = Limits { message: table::MESSAGE_MOST, frame: table::MESSAGE_MOST };
    let session = Arc::new(server::session(stream, pending, None).with_limits(limits));
    // Counted until the end of the closing handshake.
    let mut socket = ssh.stop.socket();
    let (outbox, mut queued) = mpsc::channel::<String>(table::OUTBOX);
    // One writer, so that a message to this client from another one's
    // command never interleaves with its own answers; its Close is the
    // connection's last frame.
    let writer = {
        let session = session.clone();
        let mut stopped = ssh.stop.socket();
        tokio::spawn(async move {
            let mut ping = tokio::time::interval(PING_EVERY);
            ping.tick().await;
            loop {
                tokio::select! {
                    next = queued.recv() => {
                        let Some(text) = next else { break };
                        if session.send_text(&text).await.is_err() {
                            break;
                        }
                    }
                    _ = ping.tick() => {
                        if session.send_ping(b"podssh").await.is_err() {
                            break;
                        }
                    }
                    () = stopped.stopped() => break,
                }
            }
            match stopped.stopping() {
                true => session.send_close(stop::CODE, stop::REASON).await.is_ok(),
                false => session.send_close(1000, "").await.is_ok(),
            }
        })
    };
    let table = &ssh.pairs.mailbox;
    // Another client's message to this one waits for no room: a full writer
    // loses it, as the table's bounds say.
    let theirs = outbox.clone();
    let mut conn = table.connection(Arc::new(move |text| theirs.try_send(text).is_ok()));
    let deadline = Instant::now() + LIFE;
    let welcome = json!({ "type": "welcome", "welcome": {} });
    let mut said = outbox.send(stamped(welcome, now_ms())).await.is_ok();
    // A message over the bound ended the session with `1009`.
    let mut cut = false;
    while said {
        let left = deadline.saturating_duration_since(Instant::now()).min(IDLE);
        let read = tokio::select! {
            read = tokio::time::timeout(left, session.read_frame()) => read,
            () = socket.stopped() => break,
        };
        let message = match read {
            Ok(Ok(f)) if matches!(f.opcode, frame::OPCODE_TEXT | frame::OPCODE_BINARY) => f.payload,
            Ok(Err(SessionError::TooLarge(_))) => {
                cut = true;
                break;
            }
            // A Close, which the session answered; an error; the end of its
            // life or of its patience.
            _ => break,
        };
        let answers = match serde_json::from_slice::<Value>(&message) {
            Ok(command) if command.is_object() => table.handle(&mut conn, &command, now_ms()),
            _ => vec![json!({ "type": "error", "error": "a message is one JSON object", "orig": Value::Null })],
        };
        for reply in answers {
            said = outbox.send(stamped(reply, now_ms())).await.is_ok();
            if !said {
                break;
            }
        }
    }
    table.gone(&conn);
    // The writer ends once no sender is left: this one, and the table's.
    drop(conn);
    drop(outbox);
    // At a planned stop, the client's answer to the `1012` ends the
    // connection, so that no reset loses the Close on its way; after a
    // `1009` the rest of the message is read for the same reason.
    if writer.await.unwrap_or(false) && (cut || socket.stopping()) {
        closing(&session).await;
    }
}

#[cfg(test)]
mod tests {
    use pod_relay_core::ssh::{brake, routes};

    use super::*;

    #[test]
    fn the_mailbox_has_its_path_and_podssh_s_appid() {
        assert!(routes::mailbox_serves(PATH) && !routes::mailbox_serves("/v1/mailbox/x"));
        assert!(brake::braked("GET", PATH), "each connection is an attempt");
        assert!(IDLE < LIFE && LIFE.as_millis() as u64 <= table::LIFE_MS, "a client outlives no nameplate of its own");
        assert_eq!(APPID, "github.com/PodUtils/podssh/pair", "the AppID of pod_relay::code");
    }
}
