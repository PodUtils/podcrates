//! Full-duplex background pump (`POST` TX + `GET` bounded RX + `DELETE` close)
//! for the Split-HTTP relay transport.

use std::time::Duration;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{oneshot, watch};

use crate::context::Context;
use crate::http_road::conn::{Conn, Dial, request};
use crate::relay::Relay;
use crate::stream::{CloseSlot, Ended};
use pod_ws::Trust;

use super::{CLOSE_TIMEOUT, EOF_HEADER, GET_WAIT_MS, MAX_CHUNK, POST_WAIT_MS, REQUEST_TIMEOUT, auth_headers};

pub(super) struct PumpConfig {
    pub(super) tx_conn: Conn,
    pub(super) dial: Dial,
    pub(super) user_agent: String,
    pub(super) authority: String,
    pub(super) sid: String,
    pub(super) query: String,
    pub(super) token: String,
    pub(super) extra: Vec<(String, String)>,
    pub(super) first_rx: Vec<u8>,
    pub(super) first_eof: bool,
    pub(super) close: CloseSlot,
    pub(super) drop_rx: oneshot::Receiver<()>,
    pub(super) ctx: Context,
    pub(super) relay: Relay,
    pub(super) trust: Trust,
    pub(super) plain_loopback: bool,
}

pub(super) fn is_cap_hit(status: u16, reason: &str, body: &str) -> bool {
    if !matches!(status, 409 | 410 | 413 | 507) {
        return false;
    }
    let text = format!("{reason} {body}").to_ascii_lowercase();
    text.contains("byte cap") || text.contains("session cap") || text.contains("session_bytes") || text.contains("1009")
}

fn note_err(slot: &CloseSlot, msg: String) {
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = Some(Ended::Failed(msg));
    }
}

async fn stopped(rx: &mut watch::Receiver<bool>) {
    let _ = rx.wait_for(|&done| done).await;
}

pub(super) async fn pump(io: tokio::io::DuplexStream, cfg: PumpConfig) {
    let (mut io_r, mut io_w) = tokio::io::split(io);
    let (stop_tx, stop_rx) = watch::channel(false);
    let headers = auth_headers(&cfg.token, &cfg.extra);

    // Cancel both directions immediately when the caller drops the RelayStream.
    let drop_stop = stop_tx.clone();
    let drop_watch = tokio::spawn(async move {
        let _ = cfg.drop_rx.await;
        let _ = drop_stop.send(true);
    });

    let mut rx_stop = stop_rx.clone();
    let rx_stop_tx = stop_tx.clone();
    let rx_task = async {
        if !cfg.first_rx.is_empty() && io_w.write_all(&cfg.first_rx).await.is_err() {
            let _ = rx_stop_tx.send(true);
            return;
        }
        if cfg.first_eof {
            let _ = io_w.shutdown().await;
            let _ = rx_stop_tx.send(true);
            return;
        }
        let mut rx_conn = Conn::new(cfg.dial.clone());
        let get_path = format!("/s/{}?{}&max={MAX_CHUNK}&wait={GET_WAIT_MS}", cfg.sid, cfg.query);
        let req_bytes = request("GET", &cfg.user_agent, &cfg.authority, &get_path, &headers, None);
        loop {
            let head = tokio::select! {
                biased;
                () = stopped(&mut rx_stop) => break,
                res = rx_conn.ask(&req_bytes, &[], REQUEST_TIMEOUT) => res,
            };
            let head = match head {
                Ok(h) => h,
                Err(e) => {
                    note_err(&cfg.close, format!("Split-HTTP GET failed: {e}"));
                    break;
                }
            };
            if !(200..300).contains(&head.status) {
                let body = rx_conn.drop_body(&head, Duration::from_secs(2)).await;
                if is_cap_hit(head.status, &head.reason, &body) {
                    crate::relay::evict_and_refresh_cap(
                        cfg.ctx.clone(),
                        cfg.relay.clone(),
                        cfg.trust.clone(),
                        cfg.plain_loopback,
                    );
                }
                let msg = format!(
                    "Split-HTTP relay closed ({} {})",
                    head.status,
                    if body.is_empty() { head.reason } else { body }
                );
                note_err(&cfg.close, msg);
                break;
            }
            let eof = head.header(EOF_HEADER).is_some_and(|v| v.trim() == "1");
            let body = tokio::select! {
                biased;
                () = stopped(&mut rx_stop) => break,
                res = rx_conn.whole(&head, MAX_CHUNK, REQUEST_TIMEOUT) => res,
            };
            let body = match body {
                Ok(b) => b,
                Err(e) => {
                    note_err(&cfg.close, format!("Split-HTTP GET body failed: {e}"));
                    break;
                }
            };
            if !body.is_empty() && io_w.write_all(&body).await.is_err() {
                break;
            }
            if eof {
                break;
            }
        }
        let _ = io_w.shutdown().await;
        let _ = rx_stop_tx.send(true);
    };

    let mut tx_conn = cfg.tx_conn;
    let mut tx_stop = stop_rx;
    let tx_stop_tx = stop_tx.clone();
    let tx_task = async {
        let mut buf = vec![0u8; MAX_CHUNK];
        let post_path = format!("/s/{}?{}&piggyback=0&max={MAX_CHUNK}&wait={POST_WAIT_MS}", cfg.sid, cfg.query);
        loop {
            let n = tokio::select! {
                biased;
                () = stopped(&mut tx_stop) => break,
                res = io_r.read(&mut buf) => match res {
                    // Caller half-closed writes (e.g. w.shutdown()): keep RX
                    // running until server EOF or caller drops the stream.
                    Ok(0) => break,
                    Err(_) => {
                        let _ = tx_stop_tx.send(true);
                        break;
                    }
                    Ok(n) => n,
                },
            };
            let head_bytes = request("POST", &cfg.user_agent, &cfg.authority, &post_path, &headers, Some(n));
            let head = tokio::select! {
                biased;
                () = stopped(&mut tx_stop) => break,
                res = tx_conn.ask(&head_bytes, &buf[..n], REQUEST_TIMEOUT) => res,
            };
            let head = match head {
                Ok(h) => h,
                Err(e) => {
                    note_err(&cfg.close, format!("Split-HTTP POST failed: {e}"));
                    let _ = tx_stop_tx.send(true);
                    break;
                }
            };
            if !(200..300).contains(&head.status) {
                let body = tx_conn.drop_body(&head, Duration::from_secs(2)).await;
                if is_cap_hit(head.status, &head.reason, &body) {
                    crate::relay::evict_and_refresh_cap(
                        cfg.ctx.clone(),
                        cfg.relay.clone(),
                        cfg.trust.clone(),
                        cfg.plain_loopback,
                    );
                }
                let msg = format!(
                    "Split-HTTP relay refused POST ({} {})",
                    head.status,
                    if body.is_empty() { head.reason } else { body }
                );
                note_err(&cfg.close, msg);
                let _ = tx_stop_tx.send(true);
                break;
            }
            let _ = tx_conn.drop_body(&head, REQUEST_TIMEOUT).await;
        }
    };

    tokio::join!(rx_task, tx_task);
    drop_watch.abort();

    // Best-effort DELETE /s/<sid> after both RX and TX finish so the DO TCP
    // socket closes cleanly without racing an active response.
    let del_path = format!("/s/{}", cfg.sid);
    let del_bytes = request("DELETE", &cfg.user_agent, &cfg.authority, &del_path, &headers, None);
    if let Ok(head) = tx_conn.ask(&del_bytes, &[], CLOSE_TIMEOUT).await {
        let _ = tx_conn.drop_body(&head, CLOSE_TIMEOUT).await;
    }
}
