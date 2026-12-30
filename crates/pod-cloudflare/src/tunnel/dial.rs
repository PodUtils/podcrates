//! A registration race. Each round shares one discovery among its legs.
use super::*;
use crate::race::{Failover, Won};

pub(super) struct EdgeDial {
    pub runtime: Arc<Runtime>,
    pub ingress: Arc<Ingress>,
    pub auth: rpc::TunnelAuth,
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
        let mut attempts: Vec<futures::future::BoxFuture<'_, Result<(First, Kept)>>> = Vec::new();
        let discovery = Discovery::default();
        let retry = self.node_options.is_none();
        for kind in plan {
            let mut options = self
                .node_options
                .clone()
                .unwrap_or_else(|| rpc::ConnectionOptions::default_for_quick_tunnel(&host.settings.client_version));
            options.replace_existing = replace;
            let auth = &self.auth;
            let runtime = runtime.clone();
            let ingress = ingress.clone();
            let (host, discovery) = (host.clone(), discovery.clone());
            let attempt: futures::future::BoxFuture<'_, Result<(First, Kept)>> = match kind {
                LegKind::QuicDirect => Box::pin(bounded(limit(*kind), async move {
                    let edges = direct_targets(&host, &discovery).await?;
                    leg_waits(&host, *kind, &edges, "");
                    if !retry && host.settings.udp == crate::udp::Choice::Probe {
                        let ordered = edge::for_connection(&edges, index);
                        let first = [ordered.iter().find(|e| e.ip.is_ipv4()), ordered.iter().find(|e| e.ip.is_ipv6())];
                        let addrs: Vec<_> = first.into_iter().flatten().map(|e| e.socket()).collect();
                        pod_quic::probe::probe(&addrs, pod_quic::probe::WAIT).await?;
                    }
                    let endpoint = quic_dial::build_endpoint(&host.tls, &host.settings.words.protocol)?;
                    let (conn, control, location) = register(&host.report, retry, || {
                        connect_once(&endpoint, auth, tunnel_id, index, &edges, &options)
                    })
                    .await?;
                    Ok((First::Quic(edges, endpoint, conn, control, location), None))
                })),
                LegKind::H2Direct | LegKind::H2Relay => Box::pin(bounded(limit(*kind), async move {
                    let relay = relay_for(*kind, &host)?;
                    let edges = direct_targets(&host, &discovery).await?;
                    let through = relay.as_ref().map(|r| format!(" through the relay {}", r.dial.label()));
                    leg_waits(&host, *kind, &edges, through.as_deref().unwrap_or(""));
                    let leg = register(&host.report, retry, || {
                        let (runtime, ingress) = (runtime.clone(), ingress.clone());
                        crate::edge_h2::connect(
                            &edges,
                            auth,
                            tunnel_id,
                            index,
                            &options,
                            runtime,
                            ingress,
                            relay.as_ref(),
                        )
                    })
                    .await?;
                    Ok((First::H2(edges, leg, relay), None))
                })),
                LegKind::QuicWarp => Box::pin(async move {
                    let (edges, link, endpoint) = warp_targets(&host, &discovery).await?;
                    leg_waits(&host, *kind, &edges, " through WARP");
                    let (conn, control, location) = register(&host.report, retry, || {
                        connect_once(&endpoint, auth, tunnel_id, index, &edges, &options)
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
        crate::race::race(attempts, failover, close).await
    }
}

async fn register<T, F, Fut>(report: &pod_core::Report, retry: bool, mut attempt: F) -> Result<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    if retry { register_retrying_with(report, attempt).await } else { attempt().await }
}
