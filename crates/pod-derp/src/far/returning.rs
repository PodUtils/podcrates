//! Serve links while a second connection proves that the first home is up.
use std::time::Duration;

use rand::RngExt;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::{Conn, Node, Server, UNREACHABLE, connect_to};
use pod_core::{Class, Event, Failure, Stage};

/// A line of a round trip of 1.5 s with a lost packet still gives its pong.
const PONG_LIMIT: Duration = Duration::from_secs(10);

/// The bound of a dial and its handshake while no server serves the node: one
/// that hangs must not hold it, and seven round trips of 1.4 s fit.
const DIAL_LIMIT: Duration = Duration::from_secs(10);
/// The failed alternates between two tries of the home, due or not. A list
/// of servers that hang would else keep the node from its home for minutes.
const HOME_EVERY: usize = 4;

/// Bound a connection and its handshake, including a server that accepts and stays silent.
pub async fn dial(node: &Node, server: &Server) -> Result<Conn, Failure> {
    let limit = || {
        let text = format!("{server}: no connection in {} s", DIAL_LIMIT.as_secs());
        Failure::new(Stage::Relay, Class::Timeout, text)
    };
    tokio::time::timeout(DIAL_LIMIT, connect_to(node, server)).await.unwrap_or_else(|_| Err(limit()))
}

/// The caller owns the accept task, also during a probe or a drain.
pub(super) struct Serving {
    pub conn: Conn,
    drain: watch::Sender<bool>,
    task: JoinHandle<()>,
}

impl Drop for Serving {
    fn drop(&mut self) {
        self.conn.close();
        self.task.abort();
    }
}

impl Serving {
    pub fn start(conn: Conn, accept: impl Fn(crate::Link) + Send + 'static) -> Self {
        let (drain, mut mode) = watch::channel(false);
        let serving = conn.clone();
        let task = tokio::spawn(async move {
            loop {
                let draining = *mode.borrow_and_update();
                let link = tokio::select! {
                    biased;
                    _ = mode.changed() => continue,
                    _ = serving.idle(), if draining => {
                        if *mode.borrow() && serving.close_if_idle() {
                            return;
                        }
                        continue;
                    }
                    link = serving.accept() => link,
                };
                let Some(link) = link else { return };
                accept(link);
            }
        });
        Self { conn, drain, task }
    }

    pub fn draining(&self, value: bool) {
        self.drain.send_replace(value);
    }
}

pub(super) struct Returns {
    pub home: Server,
    pub due: Instant,
    trial: Option<Serving>,
    failures: u32,
    short_returns: u32,
    returned: Option<Instant>,
}

impl Returns {
    pub fn new(home: Server) -> Self {
        Self { home, trial: None, due: Instant::now(), failures: 0, short_returns: 0, returned: None }
    }

    pub fn schedule(&mut self) {
        let step = self.failures.saturating_add(self.short_returns.saturating_sub(1)).min(4);
        let max_ms = (30_000u64 << step).min(300_000);
        let delay = rand::rng().random_range(max_ms / 2..=max_ms);
        self.due = Instant::now() + Duration::from_millis(delay);
    }

    pub fn lost(&mut self) {
        if let Some(at) = self.returned.take() {
            if at.elapsed() < Duration::from_secs(60) {
                self.short_returns = self.short_returns.saturating_add(1).min(5);
            } else {
                self.short_returns = self.short_returns.saturating_sub(1);
            }
        }
    }

    pub(super) async fn probe(
        &mut self,
        node: &Node,
        serve: &impl Fn(Conn) -> Serving,
        alternate: Option<&Conn>,
    ) -> Option<Serving> {
        let pending = self.trial.take().filter(|s| s.conn.why_ended().is_none());
        let candidate = if let Some(serving) = pending {
            Some(serving)
        } else {
            let result = if let Some(old) = alternate {
                tokio::select! {
                    biased;
                    result = dial(node, &self.home) => result,
                    _ = old.ended() => return None,
                }
            } else {
                dial(node, &self.home).await
            };
            result.ok().map(serve)
        };
        if let Some(serving) = candidate {
            let trial = async {
                if let Some(old) = alternate {
                    tokio::select! {
                        _=old.ended()=>{},
                        _=tokio::time::sleep(Duration::from_secs(10))=>{},
                    }
                }
                serving.conn.confirm(PONG_LIMIT).await
            };
            let good = tokio::select! {
                biased;
                _=serving.conn.ended()=>false,
                good=trial=>good,
            };
            if good {
                serving.draining(false);
                if serving.conn.why_ended().is_none() {
                    serving.conn.accepting(true);
                    self.failures = 0;
                    self.returned = Some(Instant::now());
                    return Some(serving);
                }
            }
            // Keep queued and active links. A second login would cut them.
            serving.conn.accepting(false);
            if serving.conn.why_ended().is_none() && serving.conn.links() > 0 {
                serving.draining(true);
                self.trial = Some(serving);
            }
        }
        self.failures = self.failures.saturating_add(1);
        self.schedule();
        None
    }

    pub async fn reconnect(&mut self, node: &Node, serve: &impl Fn(Conn) -> Serving) -> Result<Serving, Failure> {
        // A search can try home between alternates even before the first move.
        if node.server == self.home && self.trial.is_some() {
            return self
                .stranded(node, self.failures, serve)
                .await
                .ok_or_else(|| Failure::new(Stage::Relay, Class::Unavailable, "the home server did not confirm"));
        }
        dial(node, &node.server).await.map(serve)
    }

    pub async fn replacement(
        &mut self,
        node: &Node,
        servers: &[Server],
        drains: &mut Vec<Serving>,
        serve: &impl Fn(Conn) -> Serving,
    ) -> Option<Serving> {
        drains.retain(|s| s.conn.why_ended().is_none());
        // One pass is one failure of the home for its pauses, however often it is tried.
        let failures = self.failures;
        let mut missed = 0;
        let mut tried = false;
        for server in servers.iter().filter(|s| **s != node.server) {
            let due = *server == self.home && Instant::now() >= self.due;
            if due || missed == HOME_EVERY {
                missed = 0;
                if let Some(home) = self.stranded(node, failures, serve).await {
                    return Some(home);
                }
                tried = true;
            }
            if *server == self.home {
                continue;
            }
            // A second login under the node's key could cut a session on the old connection.
            if let Some(i) = drains.iter().position(|s| s.conn.server() == server) {
                let old = drains.swap_remove(i);
                old.draining(false);
                if old.conn.why_ended().is_none() {
                    return Some(old);
                }
            }
            match dial(node, server).await {
                Ok(conn) => return Some(serve(conn)),
                Err(why) => {
                    missed += 1;
                    node.say(Event::warn(UNREACHABLE, format!("no connection to the DERP server {server}: {why}")))
                }
            }
        }
        // No working alternate remains. The probe schedule no longer applies.
        // The caller tries the home of a node that never left it.
        if node.server != self.home && (!tried || missed > 0) {
            return self.stranded(node, failures, serve).await;
        }
        None
    }

    /// Try the home for a node that no server serves.
    async fn stranded(&mut self, node: &Node, failures: u32, serve: &impl Fn(Conn) -> Serving) -> Option<Serving> {
        self.failures = failures;
        let home = self.probe(node, serve, None).await;
        // A node that never left is no return: no pause grows by it.
        if node.server == self.home {
            self.failures = failures;
            self.returned = None;
        }
        home
    }

    pub async fn until_home(&mut self, node: &Node, serve: &impl Fn(Conn) -> Serving, old: &Conn) -> Option<Serving> {
        loop {
            tokio::select! {
                _=old.ended()=>return None,
                _=tokio::time::sleep_until(self.due)=>{},
            }
            if let Some(home) = self.probe(node, serve, Some(old)).await {
                return Some(home);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test(start_paused = true)]
    async fn one_long_return_removes_one_step_and_pauses_spread() {
        let mut state = Returns::new(Server::parse("a.test").unwrap());
        state.short_returns = 4;
        state.returned = Some(Instant::now());
        tokio::time::advance(Duration::from_secs(65)).await;
        state.lost();
        assert_eq!(state.short_returns, 3);
        let mut low = false;
        for _ in 0..100 {
            state.schedule();
            let pause = state.due - Instant::now();
            assert!((Duration::from_secs(60)..=Duration::from_secs(120)).contains(&pause));
            low |= pause < Duration::from_secs(90);
        }
        assert!(low);
    }
}
