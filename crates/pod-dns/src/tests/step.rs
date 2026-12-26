//! The hosts file before the network, and one bound for the whole step of
//! DNS over HTTPS (PodUtils/podssh#403, ask 1): resolvers on the loopback
//! that take each connection and never answer, as a network that drops
//! DNS over HTTPS does.

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pod_proxy::{Dialer, ProxyChoice};
use pod_tls::{Context, Words};
use tokio::net::TcpListener;
use tokio::time::Instant;

use crate::{Doh, Kind, Resolver, STAGGER, STEP, Settings, Source};

/// The hosts file of the tests.
fn hosts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/hosts")
}

/// A resolver on the loopback that takes each connection and holds it with
/// nothing sent; its port, and the count of its connections.
async fn silent() -> (u16, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let count = Arc::new(AtomicUsize::new(0));
    let accepted = count.clone();
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((stream, _)) = listener.accept().await {
            accepted.fetch_add(1, Ordering::SeqCst);
            held.push(stream);
        }
    });
    (port, count)
}

/// Six silent resolvers of three operators, two each, in the order of the
/// operators; and the count of the connections of each.
async fn six_silent() -> (Vec<Doh>, Vec<Arc<AtomicUsize>>) {
    let (mut resolvers, mut counts) = (Vec::new(), Vec::new());
    for operator in ["one", "one", "two", "two", "three", "three"] {
        let (port, count) = silent().await;
        let ip = IpAddr::from([127, 0, 0, 1]);
        resolvers.push(Doh::new(ip, "doh.test").operator(operator).json("/dns-query").port(port));
        counts.push(count);
    }
    (resolvers, counts)
}

/// A resolver of `settings` that asks DNS over HTTPS straight at each
/// address.
fn with_doh(settings: Settings) -> Resolver {
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let context = Arc::new(Context::new(provider, pod_tls::Settings::new(Words::new("podssh"))));
    let dial = Dialer::new(
        pod_proxy::Settings::new("podssh", ProxyChoice::Direct),
        Arc::new(pod_proxy::resolve::System::new()),
    );
    Resolver::new(settings).with_doh(context, Arc::new(dial))
}

fn ips(list: &[&str]) -> Vec<IpAddr> {
    list.iter().map(|s| s.parse().unwrap()).collect()
}

/// A name of the hosts file resolves with no network: no resolver of DNS
/// over HTTPS is asked, and the file wins over it. A pin wins over the file;
/// a name that is not in the file goes on to the network.
#[tokio::test]
async fn a_name_in_the_hosts_file_resolves_before_the_network() {
    pod_testkit::need_loopback!();
    let (resolvers, counts) = six_silent().await;
    let settings = Settings { resolvers, hosts: Some(hosts()), memory: false, ..Settings::default() };
    let resolver = with_doh(settings);
    let deadline = Instant::now() + Duration::from_secs(10);
    let found = resolver.lookup("Relay.Example.", 22, deadline, None).await.unwrap();
    assert_eq!(found.source, Source::Hosts);
    assert!(!found.more, "the hosts file ends the order");
    let addrs: Vec<IpAddr> = found.addrs.iter().map(|a| a.ip()).collect();
    assert_eq!(addrs, ips(&["192.0.2.44", "2001:db8::44"]));
    assert!(found.addrs.iter().all(|a| a.port() == 22));
    // The file wins over DNS over HTTPS, also after the system resolver.
    let found = resolver.lookup("relay-alias", 22, deadline, None).await.unwrap();
    assert_eq!((found.source, found.addrs[0].ip()), (Source::Hosts, ips(&["192.0.2.44"])[0]));
    assert_eq!(counts.iter().map(|c| c.load(Ordering::SeqCst)).sum::<usize>(), 0, "no resolver was asked");
    // A pin comes first, and the file is not read for it.
    resolver.set_pins(vec![("relay.example".into(), ips(&["192.0.2.9"])[0])]);
    assert_eq!(resolver.ips("relay.example", deadline).await.unwrap(), ips(&["192.0.2.9"]));
    let found = resolver.lookup("relay.example", 22, deadline, None).await.unwrap();
    assert_eq!(found.source, Source::Pin);
    // With no file in the settings, the file gives nothing.
    let plain = Resolver::new(Settings { system: Some(Duration::from_secs(2)), ..Settings::default() });
    let unresolved = plain.lookup("relay-alias", 22, deadline, None).await.unwrap_err();
    assert!(unresolved.cause(Source::Hosts).is_none(), "{unresolved}");
}

/// Six resolvers that a network drops: the step of DNS over HTTPS ends in
/// its one bound, not in a bound for each resolver; the second operator
/// starts after the head start of the first ([`STAGGER`]), inside the bound,
/// and the error names each cause once.
#[tokio::test]
async fn a_step_of_silent_resolvers_ends_in_its_one_bound() {
    pod_testkit::need_loopback!();
    assert_eq!(Settings::default().step, Some(STEP));
    let (resolvers, counts) = six_silent().await;
    // The time after the head start is for a connection on a busy host.
    let step = STAGGER + Duration::from_secs(1);
    assert!(Settings::default().stagger == STAGGER && STAGGER < step, "the second operator starts in the bound");
    let settings = Settings { resolvers, step: Some(step), memory: false, ..Settings::default() };
    let resolver = with_doh(settings);
    let start = Instant::now();
    // After the system resolver: DNS over HTTPS is the next source.
    let deadline = start + Duration::from_secs(20);
    let unresolved = resolver.lookup("blackholed.example", 443, deadline, Some(Source::System)).await.unwrap_err();
    let took = start.elapsed();
    assert!(took >= step && took < step + Duration::from_millis(600), "{took:?}: {unresolved}");
    let asked: Vec<usize> = counts.iter().map(|c| c.load(Ordering::SeqCst)).collect();
    assert_eq!(asked, [1, 0, 1, 0, 0, 0], "the first two operators race, once each, after the head start");
    assert_eq!(unresolved.causes.len(), 1, "{unresolved}");
    let doh = unresolved.cause(Source::Doh).expect("DNS over HTTPS was asked");
    assert_eq!(doh.kind, Kind::Timeout, "{unresolved}");
    assert_eq!(doh.words, "2 resolvers failed: 2 with timed out; out of time", "each cause once");
    assert_eq!(unresolved.line().matches("timed out").count(), 1, "{unresolved}");
}
