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

/// A line of a round trip of 1.5 s with a lost packet still gives its pong.
const PONG_LIMIT: Duration = Duration::from_secs(10);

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
                let draining = *mode.borrow_and_update();
                let link = tokio::select! {
                    biased;
                    _ = mode.changed() => continue,
                    _ = serving.idle(), if draining => {
                        if *mode.borrow() && serving.links()==0 {
                            serving.close();
                            return;
                        }
                        continue;
                    }
                    link = serving.accept() => link,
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

    async fn probe(
        &mut self,
        node: &Node,
        serve: &impl Fn(Conn) -> Serving,
        alternate: Option<&Conn>,
    ) -> Option<Serving> {
        let connect = connect_to(node, &self.home);
        let result = if let Some(old) = alternate {
            tokio::select! {
                biased;
                result=connect=>result,
                _=old.ended()=>return None,
            }
        } else {
            connect.await
        };
        let candidate = if let Ok(conn) = result {
            let serving = serve(conn);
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
            good.then_some(serving)
        } else {
            None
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
        let mut tried = false;
        drains.retain(|s| s.conn.why_ended().is_none());
        for server in servers.iter().filter(|s| **s != node.server) {
            if *server == self.home {
                if Instant::now() >= self.due {
                    tried = true;
                    if let Some(home) = self.probe(node, serve, None).await {
                        return Some(home);
                    }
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
        // No working alternate remains. The probe schedule no longer applies.
        if node.server != self.home && !tried {
            return self.probe(node, serve, None).await;
        }
        None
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
