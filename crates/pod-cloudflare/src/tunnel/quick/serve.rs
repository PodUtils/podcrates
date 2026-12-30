//! Serve one registration. Keep a draining HTTP/2 connection until its deadline.
use super::*;

pub(super) struct Drain {
    stop: tokio::sync::oneshot::Sender<()>,
    task: JoinHandle<()>,
}

pub(super) async fn finish(old: Option<Drain>) {
    if let Some(old) = old {
        let _ = old.stop.send(());
        let _ = old.task.await;
    }
}

pub(super) async fn until_loss(
    dial: &EdgeDial,
    (first, warp): Registered,
    stop: &mut watch::Receiver<bool>,
) -> Option<(String, Option<Drain>)> {
    match first {
        First::Quic(_, endpoint, conn, mut control, _) => {
            let source = warp.map_or(EndpointSource::Fixed(endpoint), EndpointSource::Warp);
            loop {
                tokio::select! {
                    biased;
                    _ = stopping(stop) => {
                        control.shutdown_graceful(SHUTDOWN_GRACE).await;
                        let _ = tokio::time::timeout(Duration::from_secs(2), conn.closed()).await;
                        conn.close(0u32.into(), b"shutdown");
                        return None;
                    }
                    _ = control.closed() => {
                        let reason = conn.close_reason().map_or_else(|| "the QUIC registration stream closed".into(), |err| err.to_string());
                        conn.close(0u32.into(), b"registration closed");
                        return Some((reason, None));
                    }
                    _ = source.closed() => {
                        conn.close(0u32.into(), b"session closed");
                        return Some(("the WARP session closed".into(), None));
                    }
                    accepted = conn.accept_bi() => match accepted {
                        Ok((send, recv)) => {
                            tokio::spawn(proxy::serve_quic_stream(dial.runtime.clone(), dial.ingress.clone(), send, recv, true));
                        }
                        Err(err) => return Some((format!("the QUIC edge connection closed: {err}"), None)),
                    }
                }
            }
        }
        First::H2(_, mut leg, _) => {
            let reason = tokio::select! {
                biased;
                _ = stopping(stop) => {
                    close_h2(leg).await;
                    return None;
                }
                _ = leg.control.closed() => {
                    leg.serve.abort();
                    let _ = leg.serve.await;
                    return Some(("the HTTP/2 registration stream closed".into(), None));
                }
                reason = &mut leg.draining => reason.unwrap_or_else(|_| "the HTTP/2 connection closed".into()),
            };
            if leg.serve.is_finished() {
                return Some((reason, None));
            }
            let (stop, done) = tokio::sync::oneshot::channel();
            let task = tokio::spawn(async move {
                tokio::select! {
                    _ = &mut leg.serve => return,
                    _ = done => {}
                    _ = tokio::time::sleep(crate::edge_h2::DRAIN_LIMIT) => {}
                }
                close_h2(leg).await;
            });
            Some((reason, Some(Drain { stop, task })))
        }
    }
}

async fn close_h2(mut leg: crate::edge_h2::H2Leg) {
    leg.control.shutdown_graceful(SHUTDOWN_GRACE).await;
    if tokio::time::timeout(Duration::from_secs(2), &mut leg.serve).await.is_err() {
        leg.serve.abort();
        let _ = leg.serve.await;
    }
}
