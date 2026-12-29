//! Serve links while a second connection proves that the first home is up.
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use pod_session::Settings;
use pod_session::far;
use pod_session::keep::Keeper;
use pod_session::record::Role;
use rand::RngExt;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::{Conn, Node, Server, UNREACHABLE, connect_to};
use pod_core::Event;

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
    pub fn start<A, O, F>(conn: Conn, settings: Settings, budget: usize, open: O, keeper: Arc<Keeper<A>>) -> Self
    where
        A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
        O: Fn() -> F + Clone + Send + Sync + 'static,
        F: Future<Output = Result<A, String>> + Send + 'static,
    {
        let (drain, mut mode) = watch::channel(false);
        let serving = conn.clone();
        let task = tokio::spawn(async move {
            loop {
                let idle_check = {
                    let draining = mode.borrow_and_update();
                    if *draining && serving.links() == 0 {
                        serving.close();
                        return;
                    }
                    *draining
                };
                let link = tokio::select! {
                    link = serving.accept() => link,
                    _ = mode.changed() => continue,
                    _ = tokio::time::sleep(Duration::from_secs(1)), if idle_check => continue,
                };
                let Some(link) = link else { return };
                let (open, keeper) = (open.clone(), keeper.clone());
                tokio::spawn(async move { far::serve(link, Role::NODE, settings, &keeper, budget, open).await });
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
    failures: u32,
    short_returns: u32,
    returned: Option<Instant>,
}

impl Returns {
    pub fn new(home: Server) -> Self {
        Self { home, due: Instant::now(), failures: 0, short_returns: 0, returned: None }
    }

    pub fn schedule(&mut self) {
        let step = self.failures.saturating_add(self.short_returns.saturating_sub(1)).min(4);
        let max_ms = (30_000u64 << step).min(300_000);
        let delay = rand::rng().random_range(max_ms * 95 / 100..=max_ms);
        self.due = Instant::now() + Duration::from_millis(delay);
    }

    pub fn lost(&mut self) {
        if let Some(at) = self.returned.take() {
            if at.elapsed() < Duration::from_secs(60) {
                self.short_returns = self.short_returns.saturating_add(1);
            } else {
                self.short_returns = 0;
            }
        }
    }

    pub async fn probe(&mut self, node: &Node, serve: &impl Fn(Conn) -> Serving) -> Option<Serving> {
        let candidate = match connect_to(node, &self.home).await {
            Ok(conn) => {
                let serving = serve(conn);
                tokio::select! {
                    biased;
                    _ = serving.conn.ended() => None,
                    _ = tokio::time::sleep(Duration::from_secs(10)) => Some(serving),
                }
            }
            Err(_) => None,
        };
        if candidate.is_some() {
            self.failures = 0;
            self.returned = Some(Instant::now());
        } else {
            self.failures = self.failures.saturating_add(1);
            self.schedule();
        }
        candidate
    }

    pub async fn replacement(
        &mut self,
        node: &Node,
        servers: &[Server],
        drains: &mut Vec<Serving>,
        serve: &impl Fn(Conn) -> Serving,
    ) -> Option<Serving> {
        drains.retain(|s| s.conn.why_ended().is_none());
        for server in servers.iter().filter(|s| **s != node.server) {
            if *server == self.home {
                if Instant::now() >= self.due
                    && let Some(home) = self.probe(node, serve).await
                {
                    return Some(home);
                }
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
            match connect_to(node, server).await {
                Ok(conn) => return Some(serve(conn)),
                Err(why) => {
                    node.say(Event::warn(UNREACHABLE, format!("no connection to the DERP server {server}: {why}")))
                }
            }
        }
        // A caller may give only the alternatives in its list.
        if node.server != self.home && !servers.contains(&self.home) && Instant::now() >= self.due {
            return self.probe(node, serve).await;
        }
        None
    }

    pub async fn until_home(&mut self, node: &Node, serve: &impl Fn(Conn) -> Serving) -> Serving {
        loop {
            tokio::time::sleep_until(self.due).await;
            if let Some(conn) = self.probe(node, serve).await {
                return conn;
            }
        }
    }
}
