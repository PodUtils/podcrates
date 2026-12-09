//! A planned stop of a server's sessions: the server tells each session of
//! the stop, each session says so to its peer in its own words and ends,
//! and the server waits for each end within a limit. Each session holds a
//! [`Socket`] while it lives; a session that starts after the stop began
//! hears it at once.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::{Notify, watch};

/// The planned stop of the sessions of one server.
pub struct Stop {
    begun: watch::Sender<bool>,
    live: Arc<Live>,
}

/// The sessions that live, and a wake at the end of the last one.
#[derive(Default)]
struct Live {
    count: AtomicUsize,
    idle: Notify,
}

impl std::fmt::Debug for Stop {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stop").field("begun", &*self.begun.borrow()).field("live", &self.live()).finish()
    }
}

impl Default for Stop {
    fn default() -> Stop {
        Stop { begun: watch::channel(false).0, live: Arc::default() }
    }
}

/// One session of a [`Stop`], counted while it lives.
pub struct Socket {
    begun: watch::Receiver<bool>,
    live: Arc<Live>,
}

impl Drop for Socket {
    fn drop(&mut self) {
        if self.live.count.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.live.idle.notify_waiters();
        }
    }
}

impl Socket {
    /// Until a planned stop begins: at once, when it began before.
    pub async fn stopped(&mut self) {
        if self.begun.wait_for(|begun| *begun).await.is_err() {
            // No stop can begin once its sender is gone.
            std::future::pending::<()>().await;
        }
    }

    /// Whether a planned stop began.
    pub fn stopping(&self) -> bool {
        *self.begun.borrow()
    }
}

impl Stop {
    /// A session that a planned stop tells and waits for.
    pub fn socket(&self) -> Socket {
        self.live.count.fetch_add(1, Ordering::SeqCst);
        Socket { begun: self.begun.subscribe(), live: self.live.clone() }
    }

    /// The sessions that live now.
    pub fn live(&self) -> usize {
        self.live.count.load(Ordering::SeqCst)
    }

    /// Whether a planned stop began.
    pub fn stopping(&self) -> bool {
        *self.begun.borrow()
    }

    /// Tell each session of the stop, then wait until each ended, or
    /// `limit`: whether each ended.
    pub async fn run(&self, limit: Duration) -> bool {
        self.begun.send_replace(true);
        let settled = async {
            loop {
                let idle = self.live.idle.notified();
                if self.live() == 0 {
                    return;
                }
                idle.await;
            }
        };
        tokio::time::timeout(limit, settled).await.is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_stop_tells_each_socket_and_waits_for_its_end() {
        let stop = Stop::default();
        let mut socket = stop.socket();
        assert!(!socket.stopping() && !stop.stopping() && stop.live() == 1);
        let ends = async move {
            socket.stopped().await;
            drop(socket);
        };
        let (ended, ()) = tokio::join!(stop.run(Duration::from_secs(5)), ends);
        assert!(ended && stop.live() == 0, "the socket ended within the wait");
        let mut late = stop.socket();
        assert!(late.stopping() && stop.stopping(), "a socket after the stop began hears it at once");
        tokio::time::timeout(Duration::from_secs(1), late.stopped()).await.expect("at once");
        assert!(!stop.run(Duration::from_millis(50)).await, "a socket that lives past the wait");
    }
}
