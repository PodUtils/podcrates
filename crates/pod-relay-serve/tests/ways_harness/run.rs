//! The run: the relay goes silent, then DERP, then both, then DERP comes back,
//! then the relay. Two sessions go through it, one of lines and one of bulk.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use pod_core::NoEvents;
use pod_relay::pair::{OperatorPart, Pair};
use pod_session::client::{self, Outcome};
use tokio::io::AsyncWriteExt;
use tokio::runtime::Handle;
use tokio::time::{Instant, sleep, timeout};

use super::load::{BULK, CHUNKS, LINE, Load};
use super::relays_harness::until;
use super::{NodeEnd, Paths, Session, roads};

/// The bound of each step.
const STEP: Duration = Duration::from_secs(180);
/// A road that loses the session sooner than in a minute goes behind the
/// others for five minutes: the whole run stays longer on each.
const STAY: Duration = Duration::from_secs(62);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Relay,
    Derp,
}

impl Way {
    fn kind(self) -> &'static str {
        match self {
            Way::Relay => "relay",
            Way::Derp => "derp",
        }
    }
}

/// Two ends with both ways between them.
pub struct Rig {
    /// Where the node runs, and where the client does.
    pub node: Handle,
    pub client: Handle,
    pub pair: Pair,
    /// For each session, and for the probe of the relay.
    pub parts: [OperatorPart; 3],
    pub paths: Paths,
    /// Silence a way for both ends, or let it carry again.
    pub silent: Arc<dyn Fn(Way, bool) + Send + Sync>,
}

struct Run {
    sessions: [Session; 2],
    load: Load,
    node: NodeEnd,
}

impl Run {
    /// Until both sessions run on `way` and lines came since `since`.
    async fn until_on(&self, way: Way, since: Instant) {
        let there = || self.sessions.iter().all(|s| s.on() == way.kind()) && self.load.since(since) >= 3;
        assert!(
            until(STEP, there).await,
            "both sessions run on {way:?}: {:?}",
            self.sessions.each_ref().map(Session::on)
        );
    }

    /// The sessions go to `way` in the middle of their load after `cut`.
    async fn after(&self, what: &str, cut: impl FnOnce(), way: Way) -> Duration {
        self.load.go_on(CHUNKS / 8).await;
        let on = self.sessions.each_ref().map(Session::on);
        let at = Instant::now();
        cut();
        assert!(self.load.on_its_way(), "the cut meets the bulk in its middle");
        self.until_on(way, at).await;
        let due = *self.load.may.borrow();
        timeout(STEP, self.load.took(due)).await.expect("the bulk goes on");
        let pause = self.load.pause(at);
        println!("{what}: from {on:?} to {way:?}, the longest wait for a line {:.1} s", pause.as_secs_f64());
        pause
    }
}

/// Carry the load through the cuts; `whole` goes on to the loss of both ways
/// and to the return of each.
pub async fn carry(rig: Rig, whole: bool) {
    let Rig { node, client, pair, parts: [first, second, third], paths, silent } = rig;
    let load = Load::default();
    let stay = if whole { STAY } else { Duration::ZERO };
    if whole {
        load.every.send_replace(Duration::from_millis(800));
    }
    let (there, served) = (paths.clone(), load.clone());
    let serve = move |app| served.clone().serve(app);
    let node = node.spawn(async move { NodeEnd::start(pair, there, serve) }).await.expect("the node");
    assert!(until(STEP, || node.stand.providers() == 2).await, "both doors stand: {:?}", node.stand.doors());
    let again = paths.clone();
    let probe = roads(third, &paths, Arc::new(NoEvents)).remove(0);
    let (lines, mut line_app) = client.spawn(Session::start("lines", first, paths)).await.expect("the lines");
    let (bulk, mut bulk_app) = client.spawn(Session::start("bulk", second, again)).await.expect("the bulk");
    line_app.write_u8(LINE).await.expect("the kind goes");
    bulk_app.write_u8(BULK).await.expect("the kind goes");
    let apps = [tokio::spawn(load.clone().lines(line_app, 0)), tokio::spawn(load.clone().bulk(bulk_app, 0))];
    let run = Run { sessions: [lines, bulk], load, node };
    run.until_on(Way::Relay, Instant::now()).await;

    sleep(stay).await;
    let pause = run.after("the relay goes silent", || silent(Way::Relay, true), Way::Derp).await;
    assert!(pause < Duration::from_secs(20), "{pause:?}");
    sleep(stay).await;
    silent(Way::Relay, false);
    let healed = Instant::now();
    // The node can hold a dead socket for 30 s: only a link that greets shows
    // that the relay carries again.
    let carries = async {
        loop {
            let probe = probe.clone();
            let link = async move { client::greeted(probe.link().await.ok()?).await.ok() };
            if let Ok(Ok(Some(_))) = client.spawn(timeout(Duration::from_secs(5), link)).await {
                return;
            }
            sleep(Duration::from_millis(250)).await;
        }
    };
    timeout(STEP, carries).await.expect("the relay carries again");
    println!("the relay carries again {:.1} s after its return", healed.elapsed().as_secs_f64());
    let pause = run.after("DERP goes silent", || silent(Way::Derp, true), Way::Relay).await;
    assert!(pause < Duration::from_secs(20), "{pause:?}");

    if whole {
        sleep(stay).await;
        run.load.go_on(CHUNKS / 8).await;
        silent(Way::Relay, true);
        let dead = Instant::now();
        assert!(run.load.on_its_way(), "the cut meets the bulk in its middle");
        sleep(Duration::from_secs(40)).await;
        assert_eq!(run.load.since(dead + Duration::from_secs(1)), 0, "no way carries a line");
        let back = Instant::now();
        silent(Way::Derp, false);
        run.until_on(Way::Derp, back).await;
        println!("DERP comes back after 40 s of no way: the longest wait {:.1} s", run.load.pause(back).as_secs_f64());
        let healed = Instant::now();
        silent(Way::Relay, false);
        run.load.go_on(CHUNKS / 8).await;
        assert!(until(2 * STEP, || run.sessions.iter().all(|s| s.on() == "relay")).await, "both go back to the relay");
        let (took, pause) = (healed.elapsed().as_secs_f64(), run.load.pause(healed).as_secs_f64());
        println!("the relay comes back: both sessions are on it after {took:.1} s, the longest wait {pause:.1} s");
        run.load.go_on(CHUNKS / 8).await;
    }

    run.load.every.send_replace(Duration::ZERO);
    run.load.may.send_replace(CHUNKS);
    for app in apps {
        timeout(pod_testkit::host::scaled(STEP), app).await.expect("the load ends").expect("each byte came once");
    }
    let opened = run.node.opened.load(Ordering::SeqCst);
    assert_eq!(opened, 2, "one application for each session: the id stayed");
    for session in run.sessions {
        let outcome = timeout(STEP, session.task).await.expect("the session ends").expect("no panic");
        assert!(matches!(&outcome, Outcome::Layer(ended) if !ended.end.resumable()), "{outcome:?}");
    }
    assert!(until(Duration::from_secs(5), || run.node.keeper.kept() == 0).await, "the node keeps no session");
    run.node.stand.stop().await;
}
