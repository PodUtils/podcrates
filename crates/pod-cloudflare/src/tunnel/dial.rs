//! A registration race. Each round shares one discovery among its legs.
use super::*;
use crate::race::{Failover, Won};

pub(super) struct EdgeDial {
    pub runtime: Arc<Runtime>,
    pub ingress: Arc<Ingress>,
    pub auth: Arc<rpc::TunnelAuth>,
    pub tunnel_id: Uuid,
    pub node_options: Option<rpc::ConnectionOptions>,
}

pub(super) type Registered = (First, Option<Arc<WarpLink>>);
pub(super) type Failures = Vec<(usize, pod_core::Failure)>;

impl EdgeDial {
    pub async fn race(
        &self,
        plan: &[LegKind],
        failover: Failover,
        index: u8,
        replace: bool,
    ) -> std::result::Result<Won<Registered>, Failures> {
        let runtime = &self.runtime;
        let ingress = &self.ingress;
        let host = runtime.host();
        let tunnel_id = self.tunnel_id;
        type Kept = Option<Arc<WarpLink>>;
        let limited = plan.len() > 1 && failover == crate::race::Failover::Serial;
        let limit = |kind: LegKind| attempt_limit(kind).filter(|_| limited);
        let mut attempts: Vec<Attempt> = Vec::new();
        let discovery = Discovery::default();
        let retry = self.node_options.is_none();
        let finding = tokio::time::Instant::now();
        if !retry && host.settings.edge.as_ref().is_none_or(Vec::is_empty) {
            // All legs start their race after the same discovery.
            let _ = discovery.edges(host, IpVersionFilter::Auto).await;
        }
        let found = finding.elapsed();
        for &kind in plan {
            let mut options = self
                .node_options
                .clone()
                .unwrap_or_else(|| rpc::ConnectionOptions::default_for_quick_tunnel(&host.settings.client_version));
            options.replace_existing = replace;
            let auth = self.auth.clone();
            let runtime = runtime.clone();
            let ingress = ingress.clone();
            let (host, discovery) = (host.clone(), discovery.clone());
            let attempt: Attempt = match kind {
                LegKind::QuicDirect => Box::pin(bounded(limit(kind), async move {
                    let edges = direct_targets(&host, &discovery).await?;
                    leg_waits(&host, kind, &edges, "");
                    if !retry && host.settings.udp == crate::udp::Choice::Probe {
                        let ordered = edge::for_connection(&edges, index);
                        let first = [ordered.iter().find(|e| e.ip.is_ipv4()), ordered.iter().find(|e| e.ip.is_ipv6())];
                        let addrs: Vec<_> = first.into_iter().flatten().map(|e| e.socket()).collect();
                        pod_quic::probe::probe(&addrs, pod_quic::probe::WAIT).await?;
                    }
                    let endpoint = quic_dial::build_endpoint(&host.tls, &host.settings.words.protocol)?;
                    let (conn, control, location) = register(&host.report, retry, || {
                        connect_once(&endpoint, &auth, tunnel_id, index, &edges, &options)
                    })
                    .await?;
                    Ok((First::Quic(edges, endpoint, conn, control, location), None))
                })),
                LegKind::H2Direct | LegKind::H2Relay => Box::pin(bounded(limit(kind), async move {
                    let relay = relay_for(kind, &host)?;
                    let edges = direct_targets(&host, &discovery).await?;
                    let through = relay.as_ref().map(|r| format!(" through the relay {}", r.dial.label()));
                    leg_waits(&host, kind, &edges, through.as_deref().unwrap_or(""));
                    let leg = register(&host.report, retry, || {
                        let (runtime, ingress) = (runtime.clone(), ingress.clone());
                        crate::edge_h2::connect_addresses(
                            &edges,
                            &auth,
                            tunnel_id,
                            index,
                            &options,
                            runtime,
                            ingress,
                            relay.as_ref(),
                            !retry,
                        )
                    })
                    .await?;
                    Ok((First::H2(edges, leg, relay), None))
                })),
                LegKind::QuicWarp => Box::pin(async move {
                    let (edges, link, endpoint) = warp_targets(&host, &discovery).await?;
                    leg_waits(&host, kind, &edges, " through WARP");
                    let (conn, control, location) = register(&host.report, retry, || {
                        connect_once(&endpoint, &auth, tunnel_id, index, &edges, &options)
                    })
                    .await?;
                    let kept = Some(link);
                    Ok((First::Quic(edges, endpoint, conn, control, location), kept))
                }),
            };
            attempts.push(attempt);
        }
        // A loser that also registered: unregister it, then close it.
        let close = |index: usize, (first, _kept): (First, Kept)| -> futures::future::BoxFuture<'static, ()> {
            Box::pin(async move {
                info!(attempt = index, "closing a second registered leg");
                match first {
                    First::Quic(_, _, conn, control, _) => {
                        control.shutdown_graceful(Duration::from_secs(2)).await;
                        conn.close(0u32.into(), b"another leg won");
                    }
                    First::H2(_, leg, _) => {
                        leg.control.shutdown_graceful(Duration::from_secs(2)).await;
                        leg.serve.abort();
                    }
                }
            })
        };
        if retry {
            return crate::race::race(attempts, failover, close).await;
        }
        let began = tokio::time::Instant::now();
        let raced = node_race(attempts).await;
        for (i, loser) in raced.dismissed {
            close(i, loser).await;
        }
        let Some((i, value)) = raced.kept else { return Err(raced.failed) };
        let won = Won { index: i, value, after: began.elapsed(), failures: raced.failed };
        let prefix = if index == 0 { String::new() } else { format!("connection {index}: ") };
        for (i, failure) in &won.failures {
            let line = format!("{prefix}{} gave way: {}", road_name(plan[*i]), failure.chain());
            host.event(Event::info("tunnel.leg_failed", line));
        }
        for silent in raced.silent {
            let line = format!(
                "{prefix}{} gave way: it had not registered when {} did",
                road_name(plan[silent]),
                road_name(plan[i])
            );
            host.event(Event::info("tunnel.leg_failed", line));
        }
        let location = won.value.0.location();
        let leg = road_name(plan[won.index]);
        let line = format!(
            "{prefix}registered at Cloudflare's {location}, over {leg} (its race took {:.1} s, after {:.1} s to find the edge)",
            won.after.as_secs_f64(),
            found.as_secs_f64()
        );
        host.event(Event::info("tunnel.registered", line));
        host.report.decision("leg", &plan[won.index].to_string());
        Ok(won)
    }
}

async fn register<T, F, Fut>(report: &pod_core::Report, retry: bool, mut attempt: F) -> Result<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    if retry { register_retrying_with(report, attempt).await } else { attempt().await }
}

fn road_name(kind: LegKind) -> &'static str {
    match kind {
        LegKind::QuicDirect => "QUIC",
        LegKind::H2Direct => "HTTP/2",
        LegKind::QuicWarp => "QUIC inside WARP's tunnel",
        LegKind::H2Relay => "HTTP/2 through the relay",
    }
}

impl First {
    pub(super) fn location(&self) -> &str {
        match self {
            Self::Quic(_, _, _, _, location) => location,
            Self::H2(_, leg, _) => &leg.location,
        }
    }
}

type Attempt = futures::future::BoxFuture<'static, Result<Registered>>;

async fn node_race(attempts: Vec<Attempt>) -> pod_relay::failover::Raced<Registered, pod_core::Failure> {
    use pod_relay::failover;
    let mut attempts: Vec<_> = attempts.into_iter().map(Some).collect();
    let attempts_count = attempts.len();
    let start = |i: usize| {
        let attempt = attempts[i].take().expect("each leg starts once");
        async move { failover::Attempt { result: attempt.await, notes: Vec::new() } }
    };
    let stops = |err: &pod_core::Failure| crate::fail::find::<rpc::Refused>(err).is_some_and(|r| !r.should_retry);
    failover::race(attempts_count, failover::Mode::Staggered, start, stops, &mut |_| {}).await
}
