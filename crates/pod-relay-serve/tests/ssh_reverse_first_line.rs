//! The first line of an SSH client goes with the opening of its session at the
//! node ([`Several::start_beside`]), and every other byte stays in order.
mod common;
mod relays_harness;

use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

use pod_derp::server::Admission;
use pod_relay::pair::OperatorPart;
use pod_relay::relay::Relay;
use pod_relay::reverse::several::{Config, NotStarted, Several, node::Node};
use pod_relay::reverse::{Layered, Wire, layered};
use pod_session::Settings;
use pod_session::early::Early;
use relays_harness::reverse_harness::{context, echo};
use relays_harness::{LIMIT, layer};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{mpsc, watch};

const LINE: &[u8] = b"SSH-2.0-a_client\r\n";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_first_line_goes_with_the_opening_and_nothing_else_does() {
    pod_testkit::need_loopback!();
    let running = common::daemon(Admission::Open, 64).await;
    let relay = Relay { host: "127.0.0.1".into(), port: running.at.port() };
    let trust = pod_ws::Trust::caller(Arc::new(running.client_config())).unwrap();
    let node = Node { ctx: context(), trust: trust.clone(), timeout: LIMIT };
    let pairs = running.daemon.roads().ssh.as_ref().unwrap().pairs.clone();
    // The end of the input is not the end of the output: each byte that comes is
    // read.
    let settings = || Settings { half_close: true, ..layer() };
    let target = echo(Arc::new(AtomicUsize::new(0)));
    let handler = Layered::new(target, settings().on_the_pair(), layered::NODE_BUDGET);
    let (stop, stopped) = watch::channel(false);
    let (parts, mut issued) = mpsc::unbounded_channel::<OperatorPart>();
    let serving = tokio::spawn(node.serve(vec![relay], handler, move |_, part| parts.send(part).unwrap(), stopped));
    let test = async {
        let part = issued.recv().await.unwrap();
        let name = part.name.clone();
        let (places, ctx, limits) = (vec![part.into()], context(), Default::default());
        let several = Several::new(Config { places, trust, ctx, timeout: LIMIT, limits, wire: Wire::Tls }).unwrap();
        let ready = || pairs.named(&name).is_some_and(|p| p.lock().sockets.node_outbox().is_some());
        assert!(relays_harness::until(LIMIT, ready).await);
        let whole = [LINE, b"and the rest"].concat();
        let rows =
            [(&whole[..], &b"and the rest"[..]), (b"GET / HTTP/1.1\r\n", b"GET / HTTP/1.1\r\n"), (b"SSH-2", b"SSH-2")];
        for (given, left) in rows {
            let (mut user, app) = tokio::io::duplex(1 << 16);
            user.write_all(given).await.unwrap();
            let mut app = Early::new(app);
            let session = several.start_beside(settings(), &mut app).await.unwrap();
            assert_eq!(app.held(), left, "what did not go with the opening");
            let carrying = tokio::spawn(session.carry(app, |_| {}));
            user.shutdown().await.unwrap();
            let mut back = Vec::new();
            user.read_to_end(&mut back).await.unwrap();
            assert_eq!(back, given, "each byte once and in order");
            carrying.await.unwrap();
        }
        // A start that fails gives each byte back.
        pairs.end(&name, 1001, "operator stopped reverse relay").unwrap();
        let (mut user, app) = tokio::io::duplex(1 << 16);
        user.write_all(&whole).await.unwrap();
        let mut app = Early::new(app);
        let failed = several.start_beside(settings(), &mut app).await;
        assert!(matches!(failed, Err(NotStarted::Missed(_) | NotStarted::Over(_))));
        assert_eq!(app.held(), whole);
        stop.send_replace(true);
    };
    tokio::time::timeout(3 * LIMIT, test).await.expect("in time");
    serving.abort();
}
