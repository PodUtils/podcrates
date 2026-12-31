#![cfg(feature = "iroh")]

#[path = "support/carrier.rs"]
mod carrier;
#[path = "support/stops.rs"]
mod stops;
mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use carrier::{Carrier, PIPE};
use pod_core::NoEvents;
use pod_iroh::{Dialer, Options, Udp, keys, test_relay, ticket};
use pod_session::pipe::{self, Pipe};
use pod_session::{Ask, OsEntropy, Settings, client, keep::Keeper, resume::Note};
use pod_ways::iroh::{IrohDoor, IrohRoad, facts};
use pod_ways::{Cause, Miss, Road, Shared, Stand, State, Ways};
use stops::Stops;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;
use tokio::time::timeout;

fn shared() -> (Shared, mpsc::UnboundedReceiver<Pipe>) {
    let (tx, rx) = mpsc::unbounded_channel();
    let settings = Settings::default();
    let shared = Shared {
        keeper: Arc::new(Keeper::new(settings.resume_deadline)),
        settings,
        budget: settings.replay_capacity,
        open: Arc::new(move |admit| {
            assert!(admit());
            let (app, target) = pipe::pair(PIPE);
            tx.send(target).unwrap();
            Box::pin(async move { Ok(app) })
        }),
    };
    (shared, rx)
}

fn node(mut options: Options) -> Options {
    let key = keys::load_in(&[], &keys::Place::Ephemeral, &mut pod_core::entropy::OsEntropy).unwrap();
    options.secret = Some(key.secret);
    options
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_uses_one_keeper_from_a_fake_road_to_iroh_and_back() {
    pod_testkit::need_loopback!();
    pod_testkit::need_localhost!();
    let dir = pod_core::files::new_temp_dir(&std::env::temp_dir(), "ways").unwrap();
    let done = timeout(Duration::from_secs(45), transfer(&dir)).await;
    std::fs::remove_dir_all(&dir).unwrap();
    done.unwrap();
}

async fn transfer(dir: &std::path::Path) {
    let relay = test_relay::spawn(dir).await.unwrap();
    let options = Options {
        udp: Udp::Off,
        relays: vec![relay.url.clone()],
        trust: pod_tls::Trust::File(relay.cert.clone()),
        ..test_relay::options()
    };
    let endpoint = pod_iroh::bind(&options).await.unwrap();
    let allowed = endpoint.id();
    let listed = Arc::new(AtomicBool::new(false));
    let list = listed.clone();
    let changes = pod_session::Door::new();
    let door = IrohDoor::new(
        facts("local"),
        node(options),
        move |key| *key == allowed && list.load(Ordering::Acquire),
        changes.clone(),
    )
    .unwrap();
    let mut tickets = door.ticket();
    let fake = Carrier::new("fake", 1, false);
    let (shared, mut targets) = shared();
    let settings = shared.settings;
    let pair = Stops::new("pair");
    let stand = Stand::start(vec![fake.clone(), Arc::new(door), pair.clone()], shared, Arc::new(NoEvents));
    assert!(stand.ready().await);
    let text = tickets.wait_for(Option::is_some).await.unwrap().clone().unwrap();
    let addr = ticket::parse(&text).unwrap();
    let dialer = Arc::new(Dialer::new(endpoint.clone(), addr));
    let iroh = Arc::new(IrohRoad::new(facts("local"), dialer));
    assert!(matches!(iroh.link().await, Err(Miss::Over(Cause::Refused, _))));
    listed.store(true, Ordering::Release);
    let _live = iroh.link().await.expect("the node now admits this client");
    listed.store(false, Ordering::Release);
    let more = iroh.link().await;
    assert!(matches!(more, Err(Miss::Over(Cause::Refused, _))), "a removed key opened a link on its connection");
    listed.store(true, Ordering::Release);
    let mut open = iroh.link().await.expect("the node admits this client again");
    listed.store(false, Ordering::Release);
    assert!(changes.changed() > 0, "a connection hears the change");
    // The change closes the connection that is open, long before the limit of
    // a handshake would.
    let closed = async { while open.read(&mut [0; 64]).await.is_ok_and(|n| n > 0) {} };
    timeout(Duration::from_secs(5), closed).await.expect("the change closes the connection");
    listed.store(true, Ordering::Release);
    let ways = Arc::new(Ways::new(vec![fake.clone(), iroh], &[], Arc::new(NoEvents)));
    let client =
        client::start(ways.link().await.unwrap(), Ask::New, ways.settings(settings), &mut OsEntropy).await.unwrap();
    let (mut app, driver) = pipe::pair(PIPE);
    let (tx, mut resumed) = mpsc::unbounded_channel();
    let runner = ways.clone();
    let task = tokio::spawn(async move {
        runner
            .carry(
                client,
                driver,
                |step| {
                    if matches!(step, Note::Resumed { .. }) {
                        tx.send(()).unwrap();
                    }
                },
                &mut OsEntropy,
            )
            .await
    });
    let mut target = targets.recv().await.unwrap();
    for (n, id) in ["fake", "iroh", "fake"].into_iter().enumerate() {
        if n == 1 {
            fake.cut().await;
        }
        if n == 2 {
            fake.up.send_replace(true);
            endpoint.close().await;
        }
        if n != 0 {
            resumed.recv().await.unwrap();
        }
        assert_eq!(ways.current().unwrap().id, id);
        app.write_u8(n as u8).await.unwrap();
        assert_eq!(target.read_u8().await.unwrap(), n as u8);
        target.write_u8(17).await.unwrap();
        assert_eq!(app.read_u8().await.unwrap(), 17);
    }
    assert!(targets.try_recv().is_err());
    app.shutdown().await.unwrap();
    assert_eq!(target.read(&mut [0]).await.unwrap(), 0);
    target.shutdown().await.unwrap();
    assert!(matches!(task.await.unwrap(),client::Outcome::Layer(end) if !end.end.resumable()));
    // The owner stops the pair of another door: the endpoint closes too.
    pair.stop.notify_one();
    timeout(Duration::from_secs(20), tickets.wait_for(Option::is_none)).await.expect("in time").unwrap();
    timeout(Duration::from_secs(5), stand.stopped()).await.expect("each door closed");
}

#[tokio::test]
async fn a_silent_relay_does_not_hold_the_other_door() {
    pod_testkit::need_loopback!();
    let silent = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let url = format!("https://{}", silent.local_addr().unwrap()).parse().unwrap();
    let options = Options { relays: vec![url], udp: Udp::Off, ..test_relay::options() };
    let door = IrohDoor::new(facts("silent"), node(options), |_| false, pod_session::Door::new()).unwrap();
    let fake = Carrier::new("fake", 1, false);
    let (shared, _) = shared();
    let (tx, mut down) = mpsc::unbounded_channel();
    let stand = Stand::start(
        vec![Arc::new(door), fake.clone()],
        shared,
        Arc::new(move |e: pod_core::Event| {
            if e.kind == "way.down" {
                let _ = tx.send(());
            }
        }),
    );
    let early = Duration::from_secs(4);
    assert!(timeout(early, stand.ready()).await.unwrap());
    let first = timeout(early, silent.accept()).await.unwrap().unwrap();
    assert_eq!(stand.providers(), 1);
    timeout(Duration::from_secs(26), down.recv()).await.unwrap().unwrap();
    assert_eq!(stand.doors()[0].state, State::Down);
    assert!(stand.doors()[0].next_try.is_some());
    drop(first);
    timeout(early, silent.accept()).await.unwrap().unwrap();
    assert_eq!(stand.providers(), 1);
    let ways = Ways::new(vec![fake], &[], Arc::new(NoEvents));
    assert!(timeout(early, ways.link()).await.unwrap().is_ok());
    stand.stop().await;
}
