//! The connections that a dialer keeps from a search that found no node to
//! its next one. A new login at each search locks the address out: a public
//! server closes an address after some tens of logins in a short time.

use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use tokio::time::Instant;

use crate::Conn;
use crate::servers::Server;

/// How long a kept connection waits for the next search. The resumable layer
/// waits 45 s at most between two of them, so two minutes with none means
/// that nobody looks for the node: no login stays at a public server.
pub(super) const IDLE: Duration = Duration::from_secs(120);

/// A connection, and how long its dial and handshake took.
#[derive(Clone)]
pub(super) struct Login {
    pub conn: Conn,
    pub took: Duration,
}

#[derive(Default)]
struct Inner {
    logins: Vec<Login>,
    /// The start of the last search.
    used: Option<Instant>,
    watched: bool,
}

/// One connection for each server at most: a second login under one key can
/// throw the first one out. The connection that carries links is not here.
#[derive(Default)]
pub(super) struct Held(Arc<Mutex<Inner>>);

fn lock(inner: &Mutex<Inner>) -> MutexGuard<'_, Inner> {
    inner.lock().unwrap_or_else(|e| e.into_inner())
}

impl Held {
    /// A search starts.
    pub fn used(&self) {
        lock(&self.0).used = Some(Instant::now());
    }

    /// The live connection to `server`.
    pub fn get(&self, server: &Server) -> Option<Login> {
        lock(&self.0).logins.iter().find(|l| l.conn.server() == server && l.conn.why_ended().is_none()).cloned()
    }

    /// Keep `login`, in the place of an older one to its server.
    pub fn keep(&self, login: Login) {
        let mut inner = lock(&self.0);
        inner.logins.retain(|l| l.conn.server() != login.conn.server());
        inner.logins.push(login);
        if !std::mem::replace(&mut inner.watched, true) {
            tokio::spawn(watch(Arc::downgrade(&self.0)));
        }
    }

    pub fn retain(&self, wanted: impl Fn(&Server) -> bool) {
        lock(&self.0).logins.retain(|l| wanted(l.conn.server()) && l.conn.why_ended().is_none());
    }

    /// Let each connection go. It ends with its last link, whose `RESET`
    /// goes first.
    pub fn clear(&self) {
        lock(&self.0).logins.clear();
    }
}

/// Let the connections go [`IDLE`] after the last search.
async fn watch(held: Weak<Mutex<Inner>>) {
    loop {
        let end = {
            let Some(inner) = held.upgrade() else { return };
            let mut inner = lock(&inner);
            let end = inner.used.map_or_else(Instant::now, |at| at + IDLE);
            if inner.logins.is_empty() || Instant::now() >= end {
                inner.logins.clear();
                inner.watched = false;
                return;
            }
            end
        };
        tokio::time::sleep_until(end).await;
    }
}
