//! The screen of one dial ([`Dialer::tcp_screened`], [`Dialer::screened`]):
//! it replaces the screen of the dialer for that dial alone, so that each
//! guest flow has its own policy and a server of a network keeps the
//! policy of the dialer.
//!
//! The stand-in resolver answers with fixed addresses: no test asks DNS.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use pod_core::{BoxFuture, Class, Dial, Failure, Found, Resolve, Source, Stage, Target};
use pod_proxy::{DialError, Dialer, ProxyChoice, Settings};
use tokio::net::TcpListener;
use tokio::time::Instant;

const LIMIT: Duration = Duration::from_secs(10);

/// A resolver that gives one address for each name.
struct Fixed(SocketAddr);

impl Resolve for Fixed {
    fn label(&self) -> String {
        "the stand-in resolver".into()
    }

    fn resolve_from<'a>(
        &'a self,
        _host: &'a str,
        _port: u16,
        _deadline: Instant,
        _after: Option<Source>,
    ) -> BoxFuture<'a, Result<Found, Failure>> {
        let found = Found { addrs: vec![self.0], source: Source { rank: 3, name: "fixed" }, more: false };
        Box::pin(async move { Ok(found) })
    }
}

fn deny_loopback(ip: IpAddr) -> Option<String> {
    ip.is_loopback().then(|| "guest:loopback".to_string())
}

fn allow_all(_: IpAddr) -> Option<String> {
    None
}

fn deny_all(_: IpAddr) -> Option<String> {
    Some("dialer:all".into())
}

fn dialer(at: SocketAddr) -> Dialer {
    Dialer::new(Settings::new("podnet", ProxyChoice::Direct), Arc::new(Fixed(at)))
}

fn rule_of(e: &DialError) -> &str {
    match e {
        DialError::Denied { detail, .. } => detail,
        other => panic!("not a denial: {other:?}"),
    }
}

/// One dialer, two dials at once, two screens: each dial has its own
/// verdict for the same address.
#[tokio::test]
async fn screen_call_two_dials_with_two_screens_have_two_verdicts() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    let d = dialer(at);
    let (denied, allowed) = tokio::join!(
        d.tcp_screened("a.test", 1, LIMIT, &deny_loopback),
        d.tcp_screened("b.test", 1, LIMIT, &allow_all)
    );
    assert!(rule_of(&denied.unwrap_err()).contains("guest:loopback"));
    assert_eq!(allowed.expect("the second screen allows").peer_addr().unwrap(), at);
}

/// A server of a network keeps the screen of the dialer, and the call of a
/// guest replaces it for that call alone: the screen of the call neither
/// reaches the next dial nor needs the dialer to have one.
#[tokio::test]
async fn screen_call_a_server_keeps_the_screen_of_the_dialer_and_a_guest_has_its_own() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    // The dialer of the process allows the server on a private net.
    let server = dialer(at).with_screen(Arc::new(allow_all));
    server.tcp("relay.test", 1, LIMIT).await.expect("the server is dialed");
    let guest = server.tcp_screened("guest.test", 1, LIMIT, &deny_loopback).await.unwrap_err();
    assert!(rule_of(&guest).contains("guest:loopback"));
    server.tcp("relay.test", 1, LIMIT).await.expect("the screen of the call did not stay");
    // A dialer that denies each address: the call allows its own target.
    let strict = dialer(at).with_screen(Arc::new(deny_all));
    assert!(rule_of(&strict.tcp("relay.test", 1, LIMIT).await.unwrap_err()).contains("dialer:all"));
    strict.tcp_screened("guest.test", 1, LIMIT, &allow_all).await.expect("the call replaces the screen");
}

/// An address target is checked with the screen of the call, on each path.
#[tokio::test]
async fn screen_call_an_address_target_is_checked_with_the_screen_of_the_call() {
    let d = dialer("127.0.0.1:9".parse().unwrap());
    let e = d.tcp_screened("127.0.0.1", 9, LIMIT, &deny_loopback).await.unwrap_err();
    assert!(rule_of(&e).contains("guest:loopback"), "{e}");
}

/// The face of [`Dial`]: a [`pod_proxy::Screened`] checks a name and the
/// addresses of the caller with its screen, and a plain dial of the same
/// dialer has none.
#[tokio::test]
async fn screen_call_a_screened_dial_holds_for_a_name_and_for_addresses() {
    let at: SocketAddr = "127.0.0.1:9".parse().unwrap();
    let d = dialer(at);
    let guest = d.screened(&deny_loopback);
    let deadline = Instant::now() + LIMIT;
    let Err(name) = guest.dial(&Target::new("evil.test", 9), deadline).await else { panic!("a denial") };
    assert_eq!((name.stage, name.class), (Stage::Dns, Class::Policy));
    let Err(given) = guest.dial_addrs("evil.test", &[at], deadline).await else { panic!("a denial") };
    assert_eq!((given.stage, given.class), (Stage::Dns, Class::Policy));
    // The dialer has no screen: its own dial is not denied by the policy.
    let Err(plain) = d.dial(&Target::new("evil.test", 9), deadline).await else { return };
    assert_ne!(plain.class, Class::Policy, "the screen of the guest reached the dialer");
}
