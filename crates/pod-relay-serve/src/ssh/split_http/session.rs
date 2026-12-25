//! Session table, state, idle reaper, and query/sid helpers for Split-HTTP.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex as StdMutex, PoisonError};
use std::time::Duration;

use pod_relay_core::ssh::said::Of;
use pod_relay_core::ssh::usage::Meter;
use tokio::io::AsyncWriteExt;
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::{Mutex as AsyncMutex, watch};
use tokio::task::AbortHandle;

use super::super::Ssh;
use super::super::http_road::answers::refuse;

/// Maximum payload bytes per `POST` request or `GET` response (256 KiB).
pub const MAX_CHUNK: usize = 256 * 1024;
/// Maximum long-poll wait in milliseconds for `GET` / piggyback `POST`.
pub const MAX_WAIT_MS: u64 = 5_000;
/// Idle timeout for a Split-HTTP session (reset on both TX and RX activity).
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// Maximum concurrent Split-HTTP sessions when daemon total cap is unset.
pub(super) const MAX_SESSIONS: usize = 4096;

/// Live Split-HTTP sessions of one [`Ssh`] road.
#[derive(Default)]
pub struct Sessions {
    table: StdMutex<HashMap<String, Arc<SplitSession>>>,
    pub(super) restarting: AtomicBool,
}

impl Sessions {
    pub(super) fn lock_table(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<SplitSession>>> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Number of currently tracked Split-HTTP sessions.
    pub fn live(&self) -> usize {
        self.lock_table().len()
    }

    pub(super) fn get(&self, sid: &str) -> Option<Arc<SplitSession>> {
        self.lock_table().get(sid).cloned()
    }

    pub(super) fn remove(&self, sid: &str) -> Option<Arc<SplitSession>> {
        self.lock_table().remove(sid)
    }

    /// Planned stop: close every live Split-HTTP session with `1012 relay
    /// restarting`, cancel any in-flight long-polls, and reject new creates.
    pub async fn restart(&self, _limit: Duration) -> bool {
        self.restarting.store(true, Ordering::SeqCst);
        let all: Vec<Arc<SplitSession>> = self.lock_table().drain().map(|(_, s)| s).collect();
        for session in all {
            session.close_with(410, "split: 1012 relay restarting").await;
        }
        true
    }
}

pub(super) struct RxState {
    pub(super) reader: Option<OwnedReadHalf>,
    pub(super) leftover: Vec<u8>,
    pub(super) eof: bool,
}

pub(super) struct SplitSession {
    pub(super) token_hash: [u8; 32],
    pub(super) target_host: String,
    pub(super) target_port: u16,
    pub(super) tx: AsyncMutex<Option<OwnedWriteHalf>>,
    pub(super) rx: AsyncMutex<RxState>,
    pub(super) bytes: AtomicU64,
    pub(super) byte_cap: u64,
    pub(super) last_activity_ms: AtomicU64,
    pub(super) closed: StdMutex<Option<(u16, String)>>,
    pub(super) cancel: watch::Sender<bool>,
    pub(super) reaper: StdMutex<Option<AbortHandle>>,
    pub(super) meter: Meter,
    pub(super) of: Of,
}

impl SplitSession {
    pub(super) fn touch(&self) {
        self.last_activity_ms.store(super::super::now_ms(), Ordering::Relaxed);
    }

    pub(super) fn closed_reason(&self) -> Option<(u16, String)> {
        self.closed.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    pub(super) fn set_closed(&self, status: u16, why: &str) {
        let mut guard = self.closed.lock().unwrap_or_else(PoisonError::into_inner);
        if guard.is_none() {
            *guard = Some((status, why.to_string()));
        }
        let _ = self.cancel.send(true);
        if let Some(handle) = self.reaper.lock().unwrap_or_else(PoisonError::into_inner).take() {
            handle.abort();
        }
    }

    pub(super) async fn close_with(&self, status: u16, why: &str) {
        self.set_closed(status, why);
        if let Some(mut w) = self.tx.lock().await.take() {
            let _ = w.shutdown().await;
        }
        let mut rx = self.rx.lock().await;
        rx.reader = None;
        rx.eof = true;
    }

    pub(super) fn record_bytes(&self, added: usize) -> bool {
        let prev = self.bytes.fetch_add(added as u64, Ordering::Relaxed);
        prev.saturating_add(added as u64) <= self.byte_cap
    }
}

/// Strict `<sid>` check: exactly 32 lowercase hexadecimal characters.
pub fn valid_sid(sid: &str) -> bool {
    sid.len() == 32 && sid.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub(super) fn split_refuse(status: u16, words: &str, extra: &[(&str, String)], keep: bool) -> Vec<u8> {
    let mut headers = extra.to_vec();
    headers.push((pod_ws::client::ANSWER_HEADER, pod_ws::client::ANSWER.to_string()));
    refuse(status, words, &headers, keep)
}

pub(super) fn query_param<'a>(target: &'a str, key: &str) -> Option<&'a str> {
    let (_, query) = target.split_once('?')?;
    query.split('&').find_map(|pair| {
        let (k, v) = pair.split_once('=')?;
        (k == key).then_some(v)
    })
}

pub(super) fn decode_host(raw: &str) -> String {
    raw.replace("%3A", ":").replace("%3a", ":")
}

pub(super) fn parse_max(target: &str) -> usize {
    query_param(target, "max").and_then(|v| v.parse::<usize>().ok()).map(|n| n.clamp(1, MAX_CHUNK)).unwrap_or(MAX_CHUNK)
}

pub(super) fn parse_wait(target: &str, default_ms: u64) -> Duration {
    let ms = query_param(target, "wait")
        .and_then(|v| v.parse::<u64>().ok())
        .map(|n| n.min(MAX_WAIT_MS))
        .unwrap_or(default_ms);
    Duration::from_millis(ms)
}

pub(super) async fn cancelled(rx: &mut watch::Receiver<bool>) {
    let _ = rx.wait_for(|&c| c).await;
}

pub(super) fn spawn_reaper(ssh: Arc<Ssh>, sid: String, session: Arc<SplitSession>, idle: Duration) {
    let mut cancel_rx = session.cancel.subscribe();
    let idle_ms = idle.as_millis().max(1) as u64;
    let tick = idle.min(Duration::from_secs(1)).max(Duration::from_millis(10));
    let weak = Arc::downgrade(&session);
    let (started, longest) = (tokio::time::Instant::now(), ssh.limits.session);
    let handle = tokio::spawn(async move {
        loop {
            tokio::select! {
                biased;
                () = cancelled(&mut cancel_rx) => break,
                () = tokio::time::sleep(tick) => {
                    let Some(sess) = weak.upgrade() else { break };
                    let last = sess.last_activity_ms.load(Ordering::Relaxed);
                    let why = if super::super::now_ms().saturating_sub(last) >= idle_ms {
                        "idle timeout"
                    } else if started.elapsed() >= longest {
                        "session time cap"
                    } else {
                        continue;
                    };
                    ssh.split.remove(&sid);
                    ssh.event_of(&sess.of, &format!("split {why}"));
                    sess.close_with(410, &format!("split: {why}")).await;
                    break;
                }
            }
        }
    })
    .abort_handle();
    *session.reaper.lock().unwrap_or_else(PoisonError::into_inner) = Some(handle);
}
