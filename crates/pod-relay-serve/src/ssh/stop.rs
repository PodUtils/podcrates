//! The planned stop of the ssh road's WebSockets (`pod_relay_core::ssh::stop`):
//! each socket of the forward road, of the resumable layer and of the
//! mailbox holds a [`Socket`] while it lives, which tells it of the stop, so
//! that it closes with `1012 relay restarting` and waits for its peer's
//! answer; the reverse road's sockets get theirs from
//! [`super::reverse::Pairs::restart`]. A socket that upgrades after the stop
//! began gets its `1012` at once. The HTTP road holds no WebSocket: its
//! sessions end with the process.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::watch;

use super::reverse::outbox::{Counted, Writers};

/// The planned stop of the sockets of the road.
pub struct Stop {
    begun: watch::Sender<bool>,
    live: Arc<Writers>,
}

impl Default for Stop {
    fn default() -> Stop {
        Stop { begun: watch::channel(false).0, live: Arc::default() }
    }
}

/// One socket of the road, counted while it lives.
pub struct Socket {
    begun: watch::Receiver<bool>,
    _counted: Counted,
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
    /// A socket that a planned stop closes and waits for.
    pub fn socket(&self) -> Socket {
        Socket { begun: self.begun.subscribe(), _counted: self.live.counted() }
    }

    /// The sockets that live now.
    pub fn live(&self) -> usize {
        self.live.running()
    }

    /// Tell each socket of the stop, then wait until each ended, or
    /// `limit`: whether each ended.
    pub async fn run(&self, limit: Duration) -> bool {
        self.begun.send_replace(true);
        self.live.settled(limit).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_stop_tells_each_socket_and_waits_for_its_end() {
        let stop = Stop::default();
        let mut socket = stop.socket();
        assert!(!socket.stopping() && stop.live() == 1);
        let ends = async move {
            socket.stopped().await;
            drop(socket);
        };
        let (ended, ()) = tokio::join!(stop.run(Duration::from_secs(5)), ends);
        assert!(ended && stop.live() == 0, "the socket ended within the wait");
        let mut late = stop.socket();
        assert!(late.stopping(), "a socket after the stop began hears it at once");
        tokio::time::timeout(Duration::from_secs(1), late.stopped()).await.expect("at once");
        assert!(!stop.run(Duration::from_millis(50)).await, "a socket that lives past the wait");
    }
}
