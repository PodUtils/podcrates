//! The screen of a dialer ([`Dialer::with_screen`]): each address that this
//! host resolves for a target, or that the caller gives, goes to the
//! caller's check before the connect. A denied address does not go to the
//! race; when each address is denied, the dial fails with the class
//! `policy`, the stage `dns`, the name and the rule. A name that a proxy
//! resolves is not checked, and neither is the proxy's own host.
//!
//! The stand-in resolvers answer with fixed addresses: no test asks DNS.
//! The allowed address is `127.0.0.2` (each Linux host routes `127.0.0.0/8`
//! to the loopback); a host that cannot bind it skips the tests that need
//! it.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::{BoxFuture, Class, Dial, Failure, Found, Resolve, Source, Stage, Target};
use pod_proxy::{DialError, Dialer, Proxy, ProxyChoice, Screen, Settings};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::time::Instant;

const LIMIT: Duration = Duration::from_secs(10);
const FIRST: Source = Source { rank: 3, name: "first" };
const SECOND: Source = Source { rank: 4, name: "second" };

/// A resolver of sources in order: each gives its addresses for each name,
/// and says that more follow when a source comes after it. An address is
/// its own answer.
struct Sources(Vec<(Source, Vec<SocketAddr>)>);

impl Resolve for Sources {
    fn label(&self) -> String {
        "the stand-in sources".into()
    }

    fn resolve_from<'a>(
        &'a self,
        host: &'a str,
        port: u16,
        _deadline: Instant,
        after: Option<Source>,
    ) -> BoxFuture<'a, Result<Found, Failure>> {
        // The proxy's own address is its own answer.
        if let Ok(ip) = host.parse::<IpAddr>() {
            let found = Found { addrs: vec![SocketAddr::new(ip, port)], source: FIRST, more: false };
            return Box::pin(async move { Ok(found) });
        }
        let at = match after {
            None => 0,
            Some(s) => self.0.iter().position(|(source, _)| *source == s).map_or(self.0.len(), |i| i + 1),
        };
        let found = self.0.get(at).map(|(source, addrs)| Found {
            addrs: addrs.clone(),
            source: *source,
            more: at + 1 < self.0.len(),
        });
        Box::pin(async move { found.ok_or_else(|| Failure::new(Stage::Dns, Class::Unavailable, "no source after")) })
    }
}

/// A check as a consumer gives one: loopback, private and link-local
/// addresses are denied, each with its rule. Each address that it is asked
/// about is kept.
#[derive(Default)]
struct Rules {
    asked: Mutex<Vec<IpAddr>>,
}

impl Screen for Rules {
    fn check(&self, ip: IpAddr) -> Option<String> {
        self.asked.lock().unwrap().push(ip);
        let rule = match ip {
            IpAddr::V4(v4) if v4 == Ipv4Addr::new(127, 0, 0, 1) => "fixed:loopback",
            IpAddr::V4(v4) if v4.is_private() => "fixed:private",
            IpAddr::V4(v4) if v4.is_link_local() => "fixed:link-local",
            IpAddr::V6(v6) if v6.segments()[..6] == [0x64, 0xff9b, 0, 0, 0, 0] => "fixed:nat64",
            IpAddr::V6(v6) if v6.is_loopback() => "fixed:loopback",
            _ => return None,
        };
        Some(rule.into())
    }
}

/// A dialer with no proxy, `resolve` and `rules`.
fn dialer(resolve: impl Resolve + 'static, rules: &Arc<Rules>) -> Dialer {
    let screen: Arc<dyn Screen> = rules.clone();
    Dialer::new(Settings::new("podnet", ProxyChoice::Direct), Arc::new(resolve)).with_screen(screen)
}

/// A listener on `127.0.0.2`, or `None` where the host cannot bind it.
async fn allowed_listener() -> Option<TcpListener> {
    match TcpListener::bind("127.0.0.2:0").await {
        Ok(l) => Some(l),
        Err(e) => {
            eprintln!("skip: 127.0.0.2 cannot be bound here: {e}");
            None
        }
    }
}

fn denied_of(e: &DialError) -> (&str, &str) {
    match e {
        DialError::Denied { host, detail } => (host, detail),
        other => panic!("not a denial: {other:?}"),
    }
}

/// A name that resolves to `127.0.0.1` and to an allowed address connects
/// to the allowed one alone, though `127.0.0.1` comes first and answers.
#[tokio::test]
async fn screen_a_denied_address_does_not_go_to_the_race() {
    pod_testkit::need_loopback!();
    let Some(allowed) = allowed_listener().await else { return };
    let denied = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addrs = vec![denied.local_addr().unwrap(), allowed.local_addr().unwrap()];
    let rules = Arc::new(Rules::default());
    let stream = dialer(Sources(vec![(FIRST, addrs.clone())]), &rules)
        .tcp("evil.test", 1, LIMIT)
        .await
        .expect("the allowed address connects");
    assert_eq!(stream.peer_addr().unwrap(), addrs[1]);
    assert_eq!(*rules.asked.lock().unwrap(), [addrs[0].ip(), addrs[1].ip()]);
}

/// Each address of the answer is checked, not the first alone: with each
/// one denied, the dial fails with the rules and connects to none.
#[tokio::test]
async fn screen_each_address_denied_fails_with_the_rule() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let at = |ip: &str| SocketAddr::new(ip.parse().unwrap(), port);
    let addrs = vec![at("127.0.0.1"), at("10.1.2.3"), at("169.254.169.254"), at("64:ff9b::7f00:1")];
    let rules = Arc::new(Rules::default());
    let e = dialer(Sources(vec![(FIRST, addrs.clone())]), &rules).tcp("evil.test", port, LIMIT).await.unwrap_err();
    let (host, detail) = denied_of(&e);
    assert_eq!(host, "evil.test");
    for rule in ["fixed:loopback", "fixed:private", "fixed:link-local", "fixed:nat64"] {
        assert!(detail.contains(rule), "{detail}");
    }
    assert!(e.to_string().contains("evil.test") && e.to_string().contains("127.0.0.1"), "{e}");
    assert_eq!(e.stage_and_class(), (Stage::Dns, Class::Policy));
    assert_eq!(rules.asked.lock().unwrap().len(), addrs.len());
    let none = tokio::time::timeout(Duration::from_millis(1), listener.accept()).await;
    assert!(none.is_err(), "the dial connected to a denied address");
}

/// An IPv4-mapped address is checked in its IPv4 form too: a check that
/// knows `127.0.0.1` alone denies `::ffff:127.0.0.1`.
#[tokio::test]
async fn screen_an_ipv4_mapped_address_is_checked_as_its_ipv4_address() {
    let mapped: SocketAddr = "[::ffff:127.0.0.1]:9".parse().unwrap();
    let rules = Arc::new(Rules::default());
    let e = dialer(Sources(vec![(FIRST, vec![mapped])]), &rules).tcp("mapped.test", 9, LIMIT).await.unwrap_err();
    assert!(denied_of(&e).1.contains("fixed:loopback"), "{e}");
}

/// A source whose addresses are each denied hands the dial to the next
/// source, when it says that more follow.
#[tokio::test]
async fn screen_a_source_of_denied_addresses_hands_the_dial_to_the_next() {
    pod_testkit::need_loopback!();
    let Some(allowed) = allowed_listener().await else { return };
    let denied = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (bad, good) = (denied.local_addr().unwrap(), allowed.local_addr().unwrap());
    let rules = Arc::new(Rules::default());
    let sources = Sources(vec![(FIRST, vec![bad]), (SECOND, vec![bad, good])]);
    let stream = dialer(sources, &rules).tcp("evil.test", 1, LIMIT).await.expect("the second source connects");
    assert_eq!(stream.peer_addr().unwrap(), good);
    let only_bad = Sources(vec![(FIRST, vec![bad]), (SECOND, vec![bad])]);
    let e = dialer(only_bad, &rules).tcp("evil.test", 1, LIMIT).await.unwrap_err();
    assert!(denied_of(&e).1.contains("fixed:loopback"), "{e}");
}

/// The face of [`Dial`]: a name and the addresses of the caller are
/// checked, and the failure has the class `policy`.
#[tokio::test]
async fn screen_holds_for_the_dial_of_a_name_and_of_addresses() {
    let loopback: SocketAddr = "127.0.0.1:9".parse().unwrap();
    let rules = Arc::new(Rules::default());
    let d = dialer(Sources(vec![(FIRST, vec![loopback])]), &rules);
    let deadline = Instant::now() + LIMIT;
    let Err(name) = d.dial(&Target::new("evil.test", 9), deadline).await else { panic!("a denial") };
    assert_eq!((name.stage, name.class), (Stage::Dns, Class::Policy));
    let Err(given) = d.dial_addrs("evil.test", &[loopback], deadline).await else { panic!("a denial") };
    assert_eq!((given.stage, given.class), (Stage::Dns, Class::Policy));
    assert!(DialError::of_failure(&given).is_some_and(|e| matches!(e, DialError::Denied { .. })), "{given}");
}

/// Through an HTTP proxy, an address target is checked before the proxy is
/// asked; a name is the proxy's to resolve, and the proxy on the loopback
/// is not checked as a target.
#[tokio::test]
async fn screen_an_address_through_a_proxy_is_checked_and_a_name_is_not() {
    let (_held, refused) = pod_testkit::refused::refused();
    let proxy = Proxy::parse(&format!("http://{refused}")).unwrap();
    let rules = Arc::new(Rules::default());
    let settings = Settings::new("podnet", ProxyChoice::Via(proxy));
    let d = Dialer::new(settings, Arc::new(Sources(Vec::new()))).with_screen(rules.clone());
    let e = d.tcp("127.0.0.1", 22, LIMIT).await.unwrap_err();
    assert_eq!(denied_of(&e).0, "127.0.0.1");
    let e = d.tcp("evil.test", 22, LIMIT).await.unwrap_err();
    assert!(matches!(e, DialError::ProxyUnreachable { .. }), "{e:?}");
    assert_eq!(*rules.asked.lock().unwrap(), [IpAddr::from([127, 0, 0, 1])]);
}

/// A stand-in `socks5://` proxy with no authentication: it answers the
/// greeting, keeps the address of each CONNECT, and grants it.
async fn socks5(seen: Arc<Mutex<Vec<IpAddr>>>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut sock, _)) = listener.accept().await {
            let mut greeting = [0u8; 3];
            if sock.read_exact(&mut greeting).await.is_err() || sock.write_all(&[5, 0]).await.is_err() {
                continue;
            }
            let mut head = [0u8; 10];
            if sock.read_exact(&mut head).await.is_err() || head[3] != 1 {
                continue;
            }
            seen.lock().unwrap().push(IpAddr::from([head[4], head[5], head[6], head[7]]));
            let _ = sock.write_all(&[5, 0, 0, 1, 127, 0, 0, 1, 0, 1]).await;
            tokio::spawn(async move {
                let mut rest = [0u8; 1];
                let _ = sock.read(&mut rest).await;
            });
        }
    });
    port
}

/// A `socks5://` proxy takes an address that this host resolves: the
/// CONNECT carries the allowed address, and with each address denied, no
/// CONNECT is sent.
#[tokio::test]
async fn screen_holds_for_the_names_that_socks5_resolves_here() {
    pod_testkit::need_loopback!();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let port = socks5(seen.clone()).await;
    let proxy = || ProxyChoice::Via(Proxy::parse(&format!("socks5://127.0.0.1:{port}")).unwrap());
    let at = |ip: &str| SocketAddr::new(ip.parse().unwrap(), 443);
    let rules = Arc::new(Rules::default());
    let mixed = Sources(vec![(FIRST, vec![at("127.0.0.1"), at("192.0.2.7")])]);
    let d = Dialer::new(Settings::new("podnet", proxy()), Arc::new(mixed)).with_screen(rules.clone());
    d.tcp("evil.test", 443, LIMIT).await.expect("the allowed address goes to the proxy");
    assert_eq!(*seen.lock().unwrap(), [at("192.0.2.7").ip()]);
    let denied = Sources(vec![(FIRST, vec![at("127.0.0.1"), at("10.0.0.1")])]);
    let d = Dialer::new(Settings::new("podnet", proxy()), Arc::new(denied)).with_screen(rules.clone());
    let e = d.tcp("evil.test", 443, LIMIT).await.unwrap_err();
    assert_eq!(denied_of(&e).0, "evil.test");
    assert_eq!(seen.lock().unwrap().len(), 1, "a denied address went to the proxy");
}

/// A closure is a check, and a dialer with no screen dials as before.
#[tokio::test]
async fn screen_a_closure_is_a_check_and_no_screen_allows_each_address() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    let settings = || Settings::new("podnet", ProxyChoice::Direct);
    let open = Dialer::new(settings(), Arc::new(Sources(vec![(FIRST, vec![at])])));
    open.tcp("evil.test", 1, LIMIT).await.expect("no screen: the dial connects");
    let closure = |ip: IpAddr| ip.is_loopback().then(|| "mine:loopback".to_string());
    let closed = Dialer::new(settings(), Arc::new(Sources(vec![(FIRST, vec![at])]))).with_screen(Arc::new(closure));
    let e = closed.tcp("evil.test", 1, LIMIT).await.unwrap_err();
    assert!(denied_of(&e).1.contains("mine:loopback"), "{e}");
}
