//! A quick node keeps its issued name and races the edge legs after a loss.
use super::dial::{Failures, Registered};
use super::*;
use crate::fail::OrFail;
use crate::quicktunnel::{QuickTunnel, provision_node};
use crate::race::{Failover, LEG_STAGGER};

mod serve;

const FIRST_BOUND: Duration = Duration::from_secs(25);
const FIRST_WAIT: Duration = Duration::from_secs(1);
const MAX_WAIT: Duration = Duration::from_secs(30);

/// Settings for a quick node. Set two connections for podssh.
pub struct QuickConfig {
    pub ingress: Ingress,
    pub connections: u8,
    /// Start the supplied WARP leg first.
    pub warp_first: bool,
    pub service_url: String,
    pub user_agent: String,
    /// Credentials from an earlier run. A handoff keeps the issued public name.
    pub issued: Option<QuickTunnel>,
}

impl QuickConfig {
    pub fn new(ingress: Ingress) -> Self {
        let config = Config::default();
        Self {
            ingress,
            connections: 1,
            warp_first: false,
            service_url: config.service_url,
            user_agent: config.user_agent,
            issued: None,
        }
    }
}

/// State of one edge connection in index order. A node can serve while any connection is online.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickState {
    Connecting { cause: Option<String> },
    Online { leg: LegKind, location: String },
    Ended { cause: String, class: Class },
    Stopped,
}

pub struct QuickHandle {
    issued: QuickTunnel,
    state: watch::Receiver<Vec<QuickState>>,
    stop: watch::Sender<bool>,
    task: Option<JoinHandle<()>>,
}

impl QuickHandle {
    pub fn hostname(&self) -> &str {
        &self.issued.hostname
    }

    /// The public name and credentials for a process handoff.
    pub fn issued(&self) -> &QuickTunnel {
        &self.issued
    }

    pub fn state(&self) -> watch::Receiver<Vec<QuickState>> {
        self.state.clone()
    }

    /// Unregister each connection and wait for its task.
    pub async fn shutdown(mut self) {
        self.stop.send_replace(true);
        if let Some(task) = self.task.take() {
            let _ = task.await;
        }
    }
}

impl Drop for QuickHandle {
    fn drop(&mut self) {
        self.stop.send_replace(true);
    }
}

/// Provision and register before returning the public name. Drop the start future to cancel it.
pub async fn start_quick(host: Arc<Host>, config: QuickConfig) -> Result<QuickHandle> {
    if !(1..=2).contains(&config.connections) {
        bail!(Stage::Host, Class::Config, "a quick node needs one or two edge connections");
    }
    if config.ingress.is_empty() {
        bail!(Stage::Host, Class::Config, "{NO_INGRESS}");
    }
    let metrics = Metrics::with_prefix(&host.settings.words.name);
    let runtime = Arc::new(Runtime::build(host.clone(), &config.ingress, metrics)?);
    let mut plan = leg_plan(Protocol::Auto, Transport::Direct, &host.settings.words)?;
    if host.warp.is_some() {
        if config.warp_first {
            plan.insert(0, LegKind::QuicWarp);
        } else {
            plan.push(LegKind::QuicWarp);
        }
    }
    if host.relay.is_some() {
        plan.push(LegKind::H2Relay);
    }
    let proxy = host.proxy_for(edge_region_name(), crate::services::edge_port());
    let (plan, note) = plan_with_proxy(plan, Protocol::Auto, proxy.as_deref(), &host.settings.words);
    if let Some(note) = note {
        host.event(Event::info("tunnel.plan", note));
    }
    let mut issued = match config.issued {
        Some(tunnel) => tunnel,
        None => Box::pin(provision_node(&host, &config.service_url, &config.user_agent)).await?,
    };
    let url = validate_quick_hostname(&issued.hostname)?;
    issued.hostname = url.trim_start_matches("https://").to_string();
    let tunnel_id =
        Uuid::parse_str(&issued.id).or_fail(Stage::EdgeRegister, Class::Protocol, "quick tunnel id is not a UUID")?;
    if issued.account_tag.is_empty() {
        bail!(Stage::EdgeRegister, Class::Protocol, "the tunnel has no account tag");
    }
    let auth = rpc::TunnelAuth { account_tag: issued.account_tag.clone(), tunnel_secret: issued.secret_bytes()? };
    let (plan, note) = plan_with_udp(plan, host.settings.udp, None, &host.settings.words)?;
    if let Some(note) = note {
        host.event(Event::info("tunnel.plan", note));
    }
    let (states, state) = watch::channel(vec![QuickState::Connecting { cause: None }; usize::from(config.connections)]);
    let node_options = Some(rpc::ConnectionOptions::default_for_quick_tunnel(&host.settings.client_version));
    let node = Node {
        dial: EdgeDial { runtime, ingress: Arc::new(config.ingress), auth, tunnel_id, node_options },
        plan,
        states,
        preferred: std::sync::Mutex::new(None),
    };
    let (stop, rx) = watch::channel(false);
    let mut first = Slot::new(0);
    let winner = Box::pin(node.register(&mut first)).await?;
    node.online(0, &winner);
    let ending = stop.clone();
    let task = tokio::spawn(async move {
        let primary = async {
            node.keep(first, Some(winner), rx.clone()).await;
            ending.send_replace(true);
        };
        let secondary = async {
            if config.connections == 2 {
                node.keep(Slot::new(1), None, rx.clone()).await;
            }
        };
        tokio::join!(primary, secondary);
    });
    Ok(QuickHandle { issued, state, stop, task: Some(task) })
}

type Winner = (LegKind, Registered);

struct Node {
    dial: EdgeDial,
    plan: Vec<LegKind>,
    states: watch::Sender<Vec<QuickState>>,
    preferred: std::sync::Mutex<Option<LegKind>>,
}

struct Slot {
    base: usize,
    index: u8,
    registered: bool,
    wait: Duration,
}

impl Slot {
    fn new(index: u8) -> Self {
        Self { base: usize::from(index), index, registered: false, wait: FIRST_WAIT }
    }
}

impl Node {
    fn state(&self, slot: usize, state: QuickState) {
        self.states.send_modify(|states| states[slot] = state);
    }

    fn online(&self, slot: usize, (leg, (first, _)): &Winner) {
        *self.preferred.lock().unwrap() = Some(*leg);
        let location = match first {
            First::Quic(_, _, _, _, location) => location,
            First::H2(_, conn, _) => &conn.location,
        };
        self.dial.runtime.metrics().connection_opened();
        self.state(slot, QuickState::Online { leg: *leg, location: location.clone() });
        self.dial
            .runtime
            .host()
            .event(Event::info("tunnel.registered", format!("registered at Cloudflare's {location}, over {leg}")));
    }

    async fn register(&self, slot: &mut Slot) -> Result<Winner> {
        let started = tokio::time::Instant::now();
        let mut reached = false;
        loop {
            let mut plan = self.plan.clone();
            if let Some(i) = self.preferred.lock().unwrap().and_then(|kind| plan.iter().position(|k| *k == kind)) {
                plan[..=i].rotate_right(1);
            }
            let failover = Failover::Staggered(LEG_STAGGER);
            let failed = match self.dial.race(&plan, failover, slot.index, slot.registered).await {
                Ok(won) => return Ok((plan[won.index], won.value)),
                Err(failed) => failed,
            };
            reached |= failed.iter().any(|(_, err)| err.stage == Stage::EdgeRegister);
            let refused = refusal(&failed);
            let stop = match refused {
                Some(r) => {
                    slot.wait = r.retry_after.clamp(FIRST_WAIT, MAX_WAIT);
                    !r.should_retry
                }
                None => slot.base == 0 && !slot.registered && (!reached || started.elapsed() >= FIRST_BOUND),
            };
            let permanent = refused.is_some_and(|r| !r.should_retry);
            let mut err = no_leg_worked(&plan, failed);
            if permanent {
                err.class = Class::Refused;
            }
            if stop {
                return Err(err);
            }
            self.pause(slot, err.chain()).await;
        }
    }

    async fn pause(&self, slot: &mut Slot, reason: String) {
        self.state(slot.base, QuickState::Connecting { cause: Some(reason.clone()) });
        let text = format!("{reason}; trying again in {} s", slot.wait.as_secs());
        self.dial.runtime.host().event(Event::warn("tunnel.reconnect", text));
        tokio::time::sleep(slot.wait).await;
        slot.wait = (slot.wait * 2).min(MAX_WAIT);
    }

    async fn keep(&self, mut slot: Slot, mut active: Option<Winner>, mut stop: watch::Receiver<bool>) {
        let mut draining = None;
        loop {
            let winner = match active.take() {
                Some(winner) => winner,
                None => tokio::select! {
                    biased;
                    _ = stopping(&mut stop) => break,
                    result = self.register(&mut slot) => match result {
                        Ok(winner) => {
                            self.online(slot.base, &winner);
                            if slot.registered { self.dial.runtime.metrics().reconnect(); }
                            winner
                        }
                        Err(err) => {
                            let cause = err.chain();
                            self.dial.runtime.host().event(Event::warn("tunnel.leg_stopped", cause.clone()));
                            self.state(slot.base, QuickState::Ended { cause, class: err.class });
                            serve::finish(draining.take()).await;
                            return;
                        }
                    }
                },
            };
            slot.registered = true;
            slot.wait = FIRST_WAIT;
            let Some((reason, old)) = serve::until_loss(&self.dial, winner.1, &mut stop).await else { break };
            if let Some(old) = old {
                self.state(slot.base, QuickState::Connecting { cause: Some(reason) });
                serve::finish(draining.replace(old)).await;
                slot.index ^= 2;
            } else {
                tokio::select! {
                    _ = stopping(&mut stop) => break,
                    () = self.pause(&mut slot, reason) => {}
                }
            }
        }
        serve::finish(draining).await;
        self.state(slot.base, QuickState::Stopped);
    }
}

fn refusal(failed: &Failures) -> Option<&rpc::Refused> {
    failed.iter().filter_map(|(_, e)| crate::fail::find::<rpc::Refused>(e)).min_by_key(|r| r.should_retry)
}

async fn stopping(stop: &mut watch::Receiver<bool>) {
    let _ = stop.wait_for(|end| *end).await;
}
