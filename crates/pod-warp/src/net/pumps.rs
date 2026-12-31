//! The tasks of a WARP session and their shutdown.

use super::{BATCH_BYTES, Closed, NetStack, tracked};
use crate::session::{MasqueRx, MasqueTx};
use pod_core::{Event, Report};
use std::net::IpAddr;
use std::time::Duration;
use tokio::task::JoinHandle;

pub(super) struct Pumps {
    tasks: Vec<JoinHandle<()>>,
    pub(super) closing: tokio::sync::watch::Sender<()>,
    pub(super) endpoint: Option<pod_quic::noq::Endpoint>,
}

impl Pumps {
    pub(super) fn stop(&self) {
        let _ = self.closing.send(());
        for pump in &self.tasks {
            pump.abort();
        }
    }
}

impl Drop for Pumps {
    fn drop(&mut self) {
        self.stop();
    }
}

/// An abort can interrupt a send. The stream then needs a reset.
struct Sender {
    tx: MasqueTx,
    _sending: tokio::sync::watch::Receiver<()>,
}

impl Drop for Sender {
    fn drop(&mut self) {
        let _ = self.tx.close();
    }
}

/// The tasks of a session: the liveness check, the send loop, the receive
/// loop and the watch of the reactor of the stack.
pub(super) fn pumps(
    mut tx: MasqueTx,
    mut rx: MasqueRx,
    stack: &NetStack,
    closed: &Closed,
    report: Report,
    ours: Vec<IpAddr>,
    every: Duration,
) -> Pumps {
    let mut tasks = Vec::new();
    // PodUtils/podnet issue 112: a stack whose reactor stopped, also by a
    // panic, carries nothing: the session is closed.
    let stopped = stack.stopped();
    let stop_closed = closed.clone();
    tasks.push(tokio::spawn(async move {
        let why = stopped.await;
        stop_closed.mark(format!("the stack of the session stopped: {why}"));
    }));
    // PodUtils/podnet issue 104: a session that gives no pong and no data is
    // closed, so that the caller opens a new one.
    if let Some(keepalive) = tx.keepalive(&rx) {
        let closed = closed.clone();
        tasks.push(tokio::spawn(async move {
            if let Err(err) = keepalive.run(every).await {
                closed.mark(format!("no pong: {}", err.chain()));
            }
        }));
    }
    let (receive_done, received) = tokio::sync::oneshot::channel::<()>();
    let outbound = stack.link_out();
    let send_closed = closed.clone();
    // WireGuard has no close message. HTTP/3 closes the connection locally.
    let (closing, sending) = tokio::sync::watch::channel(());
    let endpoint = tx.h3_endpoint();
    let wait = endpoint.is_none() && !tx.is_wg();
    let mut receiving = sending.clone();
    let mut sender = Sender { tx, _sending: sending };
    tasks.push(tokio::spawn(async move {
        let tx = &mut sender.tx;
        // One vector for each batch of the session, not one for each.
        let mut batch: Vec<Vec<u8>> = Vec::new();
        let why = loop {
            batch.clear();
            let first = outbound.recv().await;
            let mut bytes = first.len();
            batch.push(first);
            while bytes < BATCH_BYTES {
                let Some(next) = outbound.pop() else { break };
                bytes += next.len();
                batch.push(next);
            }
            if let Err(err) = tx.send_packets(&batch).await {
                break format!("a send failed: {}", err.chain());
            }
        };
        tracked::cause_of_receive(received).await;
        send_closed.mark(why);
    }));
    let inbound = stack.link_in();
    let recv_closed = closed.clone();
    let receive = async move {
        let why = loop {
            let packet = rx.recv_packet().await;
            // PodUtils/podnet issue 121: the addresses that the front door
            // assigned.
            if let Some(assigned) = rx.take_assigned() {
                note_assigned(&report, &assigned, &ours);
            }
            match packet {
                Ok(Some(packet)) => {
                    inbound.push(packet.to_vec());
                }
                Ok(None) => break "the front door ended the session".to_string(),
                Err(err) => break format!("a receive failed: {}", err.chain()),
            }
        };
        recv_closed.mark(why);
        drop(receive_done);
    };
    // A drop of the HTTP/2 response before the request ends can reset the stream.
    tokio::spawn(async move {
        tokio::pin!(receive);
        tokio::select! {
            () = &mut receive => {}
            _ = receiving.changed() => {
                if wait {
                    let _ = tokio::time::timeout(Duration::from_secs(1), receive).await;
                }
            }
        }
    });
    Pumps { tasks, closing, endpoint }
}

/// An event for an ADDRESS_ASSIGN: a warning when the front door assigned an
/// address that the stack does not have (the stack uses the record's).
fn note_assigned(report: &Report, assigned: &[(IpAddr, u8)], ours: &[IpAddr]) {
    let shown: Vec<String> = assigned.iter().map(|(ip, p)| format!("{ip}/{p}")).collect();
    if assigned.iter().all(|(ip, _)| ours.contains(ip)) {
        tracing::info!(assigned = %shown.join(" "), "the front door assigned the addresses of the stack");
    } else {
        let text = format!("the front door assigned {} and the stack has {ours:?}", shown.join(" "));
        report.event(Event::warn("warp.address", text));
    }
}
