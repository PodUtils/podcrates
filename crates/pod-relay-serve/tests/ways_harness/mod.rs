//! A node with a door at a relay and one at a DERP server, and the sessions
//! of a client over both roads of `pod-ways`, sealed end to end: numbered
//! lines and bulk bytes both ways, while a test silences one way or the other.

// Each test binary uses a part of it.
#![allow(dead_code)]

#[path = "../relays_harness/mod.rs"]
pub mod relays_harness;

pub mod load;
#[cfg(target_os = "linux")]
pub mod net;
pub mod run;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::{Class, Event, Events, Failure, Stage};
use pod_derp::dial::{BoxIo, Dial, Dialing};
use pod_derp::far::{Node, Roam};
use pod_derp::standin::StandIn;
use pod_derp::{Dialer, Names, Secret, Server, Ticket};
use pod_e2e::ends;
use pod_identity::Identity;
use pod_relay::pair::{OperatorPart, Pair};
use pod_relay::reverse::several::leg::With;
use pod_relay::reverse::{self, OperatorLimits, Wire};
use pod_session::client::{self, Outcome};
use pod_session::keep::Keeper;
use pod_session::resume::Note;
use pod_session::{Ask, OsEntropy, Settings};
use pod_ways::derp::{self, DerpDoor, DerpRoad};
use pod_ways::relay::{self, NodeWith, RelayDoor, RelayRoad};
use pod_ways::{Door, Road, Shared, Stand, Ways};
use pod_ws::Trust;
use relays_harness::reverse_harness::context;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio::time::Instant;

pub const LIMIT: Duration = Duration::from_secs(20);
const PIPE: usize = 256 * 1024;

/// The events of one end, with their times, also on the test's output.
#[derive(Clone, Default)]
pub struct Said(Arc<Mutex<Vec<Event>>>);

impl Said {
    pub fn sink(&self, who: &'static str) -> Arc<dyn Events> {
        let (said, start) = (self.0.clone(), Instant::now());
        Arc::new(move |event: Event| {
            eprintln!("{:8.3} {who}: {event}", start.elapsed().as_secs_f64());
            said.lock().unwrap().push(event);
        })
    }
    pub fn count(&self, kind: &str) -> usize {
        self.0.lock().unwrap().iter().filter(|event| event.kind == kind).count()
    }
}

/// How both ends reach the relay and the DERP server.
#[derive(Clone)]
pub struct Paths {
    pub node: NodeWith,
    pub legs: With,
    pub dial: Dial,
    pub home: Server,
}

/// Plain `ws://` to a relay on the loopback.
pub fn plain(dial: Dial) -> Paths {
    at(Wire::PlainLoopback, Trust::Default, dial)
}

pub fn at(wire: Wire, trust: Trust, dial: Dial) -> Paths {
    let settings = reverse::Settings::default();
    let node = NodeWith { trust: trust.clone(), ctx: context(), timeout: LIMIT, settings, label: None, wire };
    let legs = With { trust, ctx: context(), timeout: LIMIT, limits: OperatorLimits::default(), wire };
    Paths { node, legs, dial, home: StandIn::server() }
}

/// The stand-in DERP server behind a listener.
pub async fn serve_derp(listener: TcpListener, server: Arc<StandIn>) {
    while let Ok((mut tcp, _)) = listener.accept().await {
        let _ = tcp.set_nodelay(true);
        let mut pipe = server.connect();
        tokio::spawn(async move { tokio::io::copy_bidirectional(&mut tcp, &mut pipe).await });
    }
}

/// TCP to `to`, whatever the server's name.
pub fn tcp(to: String) -> Dial {
    Arc::new(move |server: &Server| -> Dialing {
        let (to, server) = (to.clone(), server.clone());
        Box::pin(async move {
            let failed = |e| Failure::caused(Stage::Connect, Class::Unavailable, format!("{server}: no connection"), e);
            let tcp = TcpStream::connect(to).await.map_err(failed)?;
            let _ = tcp.set_nodelay(true);
            Ok(Box::new(tcp) as BoxIo)
        })
    })
}

/// The seeds of the two ends.
pub fn node_identity() -> Arc<Identity> {
    Arc::new(Identity::from_seed(&[21; 32]))
}
fn client_identity() -> Arc<Identity> {
    Arc::new(Identity::from_seed(&[22; 32]))
}

/// A node with both doors on one keeper.
pub struct NodeEnd {
    pub stand: Stand,
    pub relay: Arc<RelayDoor>,
    pub keeper: Arc<Keeper<DuplexStream>>,
    /// The applications of the sessions, one for each session that opened.
    pub opened: Arc<AtomicUsize>,
    pub said: Said,
}

/// The sessions of a node whose application `serve` is behind the channel.
pub fn shared<F>(opened: Arc<AtomicUsize>, serve: impl Fn(DuplexStream) -> F + Send + Sync + 'static) -> Shared
where
    F: Future<Output = ()> + Send + 'static,
{
    let settings = Settings::default();
    let node = ends::Node::open_to_all(node_identity(), Arc::new(pod_core::NoEvents));
    let serve = Arc::new(serve);
    Shared {
        keeper: Arc::new(Keeper::new(settings.resume_deadline)),
        settings,
        budget: reverse::layered::NODE_BUDGET,
        open: Arc::new(move |admit| {
            let (ours, theirs) = tokio::io::duplex(PIPE);
            let (node, opened, serve) = (node.clone(), opened.clone(), serve.clone());
            tokio::spawn(async move {
                let target = || async move {
                    if !admit() {
                        return Err("no room".to_string());
                    }
                    opened.fetch_add(1, Ordering::SeqCst);
                    let (app, target) = tokio::io::duplex(PIPE);
                    tokio::spawn(serve(target));
                    Ok(app)
                };
                ends::serve_node(theirs, &node, target).await;
            });
            Box::pin(async move { Ok(ours) })
        }),
    }
}

impl NodeEnd {
    pub fn start<F>(pair: Pair, paths: Paths, serve: impl Fn(DuplexStream) -> F + Send + Sync + 'static) -> NodeEnd
    where
        F: Future<Output = ()> + Send + 'static,
    {
        let (said, opened) = (Said::default(), Arc::new(AtomicUsize::new(0)));
        let shared = shared(opened.clone(), serve);
        let keeper = shared.keeper.clone();
        let relay = Arc::new(RelayDoor::new(relay::facts(&pair.relay), pair, paths.node));
        let secret = Arc::new(Secret::of_node(&node_identity()));
        let (dial, names) = (paths.dial, Names::default());
        let home = Node { secret, server: paths.home.clone(), dial, events: said.sink("node's DERP"), names };
        let derp = DerpDoor::new(derp::facts(&paths.home), home, Roam::stay());
        let doors: Vec<Arc<dyn Door>> = vec![relay.clone(), Arc::new(derp)];
        let stand = Stand::start(doors, shared, said.sink("node"));
        NodeEnd { stand, relay, keeper, opened, said }
    }

    /// Whether the door of `kind` is up.
    pub fn up(&self, kind: &str) -> bool {
        self.stand.doors().iter().any(|door| door.facts.kind == kind && door.state == pod_ways::State::Up)
    }
}

/// The roads of a client: the relay, then DERP.
pub fn roads(part: OperatorPart, paths: &Paths, events: Arc<dyn Events>) -> Vec<Arc<dyn Road>> {
    let facts = relay::facts(&part.relay);
    let relay = RelayRoad::new(facts, part, paths.legs.clone()).expect("a pair of more than one use");
    let node = node_identity().public();
    let derp = pod_derp::Key::of_member(&node).expect("a key of DERP");
    let ticket = Ticket { node, derp, server: paths.home.clone() };
    let servers = vec![paths.home.clone()];
    let dialer = Dialer::with_servers(&ticket, servers, paths.dial.clone(), events, Names::default());
    let derp = DerpRoad::new(derp::facts(&paths.home), dialer.expect("random bytes"));
    vec![Arc::new(relay), Arc::new(derp)]
}

/// One session of a client.
pub struct Session {
    pub ways: Arc<Ways>,
    pub notes: Arc<Mutex<Vec<(Instant, Note)>>>,
    pub task: JoinHandle<Outcome>,
}

impl Session {
    /// A session that carries the application at the other end of the pipe.
    pub async fn start(who: &'static str, part: OperatorPart, paths: Paths) -> (Session, DuplexStream) {
        let events = Said::default().sink(who);
        let ways = Arc::new(Ways::new(roads(part, &paths, events.clone()), &[], events).sealed());
        let settings = ways.settings(Settings { spare_links: true, ..Settings::default() });
        let link = tokio::time::timeout(LIMIT, ways.link()).await.expect("in time").expect("a road");
        let client = client::start(link, Ask::New, settings, &mut OsEntropy).await.expect("a session");
        let (app, plain) = tokio::io::duplex(PIPE);
        let node = node_identity().public();
        let check = move |key: &_| if *key == node { Ok(()) } else { Err("another node".to_string()) };
        let (sealed, channel) = ends::operator(plain, client_identity(), check);
        tokio::spawn(channel);
        let notes: Arc<Mutex<Vec<(Instant, Note)>>> = Arc::default();
        let (carrier, heard, start) = (ways.clone(), notes.clone(), Instant::now());
        let task = tokio::spawn(async move {
            let note = move |note: Note| {
                eprintln!("{:8.3} {who}: {note:?}", start.elapsed().as_secs_f64());
                heard.lock().unwrap().push((Instant::now(), note));
            };
            carrier.carry(client, sealed, note, &mut OsEntropy).await
        });
        (Session { ways, notes, task }, app)
    }

    /// The kind of the road that carries the session.
    pub fn on(&self) -> String {
        self.ways.current().map(|facts| facts.kind.clone()).unwrap_or_default()
    }
}

/// An application that gives back each byte.
pub async fn echo(mut app: DuplexStream) {
    let mut buf = vec![0; 16 * 1024];
    while let Ok(n) = app.read(&mut buf).await {
        if n == 0 || app.write_all(&buf[..n]).await.is_err() {
            break;
        }
    }
    let _ = app.shutdown().await;
}
