//! The search of a node's home (`far::home`, `servers::home`): a failure
//! of the proxy itself ends the search after one server, as each other
//! server goes through the same proxy; a cause that comes again is said
//! once, with its servers (PodUtils/podnet#800, ask 2).

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use pod_core::entropy::OsEntropy;
use pod_core::{Class, Event, Events, Failure, Stage};
use pod_derp::servers::{self, Unanswered};
use pod_derp::{Names, Secret, Server, dial, far};
use pod_proxy::{Proxy, ProxyChoice};
use pod_ws::Trust;

fn say() -> Arc<dyn Events> {
    Arc::new(|event: Event| eprintln!("{event}"))
}

fn list(hosts: &[&str]) -> Vec<Server> {
    hosts.iter().map(|host| Server::new(host, 443).unwrap()).collect()
}

/// A port where each connect is refused, and a proxy there. A bound socket
/// that does not listen is refused on Linux alone: macOS drops the SYN, so
/// the dial waits for its timeout (T-936).
fn closed_proxy() -> (pod_testkit::refused::Refused, ProxyChoice) {
    let (held, addr) = pod_testkit::refused::refused();
    (held, ProxyChoice::Via(Proxy::parse(&format!("http://{addr}")).unwrap()))
}

/// The probe through a proxy that refuses: one probe, its cause, and a note
/// of the servers that the search did not try.
#[tokio::test]
async fn a_proxy_that_refuses_ends_the_search_after_one_probe() {
    pod_testkit::need_loopback!();
    let (_held, proxy) = closed_proxy();
    let (way, client) = common::way_of(proxy);
    let servers = list(&["a.test", "b.test", "c.test", "d.test"]);
    let probes = Arc::new(AtomicUsize::new(0));
    let probe = |server: &Server| {
        probes.fetch_add(1, Ordering::SeqCst);
        servers::answers(server.clone(), client.clone(), Trust::Default)
    };
    let secret = Arc::new(Secret::random(&mut OsEntropy).unwrap());
    let dial = dial::tls(way, Trust::Default);
    let (home, missed) = far::home(&secret, &dial, &say(), &Names::default(), &servers, probe).await;
    assert!(home.is_none());
    assert_eq!(probes.load(Ordering::SeqCst), 1, "{missed:?}");
    assert_eq!(missed.len(), 2, "{missed:?}");
    assert!(missed[0].starts_with("a.test: could not reach the proxy 127.0.0.1:"), "{missed:?}");
    assert_eq!(missed[1], "3 other servers not tried: each one goes through the same proxy");
    let (home, missed) = servers::home(&servers, &client, &Trust::Default).await;
    assert!(home.is_none() && missed.len() == 2, "{missed:?}");
}

/// A probe that answers, then a dial through a proxy that refuses: one
/// dial, one cause.
#[tokio::test]
async fn a_proxy_that_refuses_the_handshake_ends_the_search() {
    pod_testkit::need_loopback!();
    let (_held, proxy) = closed_proxy();
    let (way, _) = common::way_of(proxy);
    let inner = dial::tls(way, Trust::Default);
    let dials = Arc::new(AtomicUsize::new(0));
    let counted = dials.clone();
    let dial: dial::Dial = Arc::new(move |server: &Server| {
        counted.fetch_add(1, Ordering::SeqCst);
        inner(server)
    });
    let servers = list(&["a.test", "b.test", "c.test"]);
    let answers = |_: &Server| async { Ok::<(), String>(()) };
    let secret = Arc::new(Secret::random(&mut OsEntropy).unwrap());
    let (home, missed) = far::home(&secret, &dial, &say(), &Names::default(), &servers, answers).await;
    assert!(home.is_none());
    assert_eq!(dials.load(Ordering::SeqCst), 1, "{missed:?}");
    assert_eq!(missed.len(), 2, "{missed:?}");
    let first = "a.test: answered its probe, then its handshake failed: could not reach the proxy 127.0.0.1:";
    assert!(missed[0].starts_with(first), "{missed:?}");
    assert_eq!(missed[1], "2 other servers not tried: each one goes through the same proxy");
}

/// The same cause of four servers is said once, with the count and the
/// first two servers; another cause stays apart. A failure that is not of
/// the proxy goes on to the next server.
#[tokio::test]
async fn a_cause_that_comes_again_is_said_once_with_its_servers() {
    let servers = list(&["a.test", "b.test", "c.test", "d.test", "e.test"]);
    let probe = |server: &Server| {
        let why = match server.host.as_str() {
            "c.test" => format!("{server}: the relay refused the session: HTTP 403"),
            _ => format!("{server} did not answer /derp/probe within 5 s"),
        };
        async move { Err::<(), Unanswered>(why.into()) }
    };
    let dial: dial::Dial = Arc::new(|_: &Server| -> dial::Dialing { unreachable!("no probe answers") });
    let secret = Arc::new(Secret::random(&mut OsEntropy).unwrap());
    let (home, missed) = far::home(&secret, &dial, &say(), &Names::default(), &servers, probe).await;
    assert!(home.is_none());
    assert_eq!(
        missed,
        [
            "4 servers (a.test, b.test, ...): did not answer /derp/probe within 5 s",
            "c.test: the relay refused the session: HTTP 403",
        ]
    );
}

/// A probe that answers, then a dial whose failure has the step as its text
/// and a refused connection as its cause: the miss names the cause, not the
/// step alone (PodUtils/podnet#883, ask 2).
#[tokio::test]
async fn a_miss_names_the_cause_of_its_failed_handshake() {
    let dial: dial::Dial = Arc::new(|_: &Server| -> dial::Dialing {
        Box::pin(async {
            let refused = std::io::Error::from(std::io::ErrorKind::ConnectionRefused);
            Err(Failure::caused(Stage::Connect, Class::Unavailable, "opening the connection", refused))
        })
    });
    let servers = list(&["a.test"]);
    let answers = |_: &Server| async { Ok::<(), String>(()) };
    let secret = Arc::new(Secret::random(&mut OsEntropy).unwrap());
    let (home, missed) = far::home(&secret, &dial, &say(), &Names::default(), &servers, answers).await;
    assert!(home.is_none());
    assert_eq!(missed.len(), 1, "{missed:?}");
    assert!(missed[0].contains("opening the connection"), "{missed:?}");
    assert!(missed[0].to_ascii_lowercase().contains("refused"), "{missed:?}");
}
