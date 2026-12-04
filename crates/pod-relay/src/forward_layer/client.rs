//! The links of one session of the forward road with the layer (podssh T-173): each
//! a WebSocket to `/v1/layer/HOST/PORT` of the one relay host that holds the
//! session, with a token that the user gave, the cache's or a mint, as each
//! forward session gets one (`crate::open`), and the session across them.
//!
//! A resume must reach the process that holds the target's connection, so
//! no other host of a list is tried: a host that cannot be reached is tried
//! again with the layer's backoff, until the far end's deadline. A refusal
//! that a new link would only get again (the token, the policy, a host that
//! no longer serves the path) ends the session with its words. Where the
//! host's offer names the process that answered, each link goes to that
//! name, the first too ([`super::offer`]).
//!
//! A host with no room for a new session refuses it in the first link's
//! handshake, before any byte of the session went ([`no_room`]): its client
//! takes the contract's road then.
//!
//! Where the way refuses the upgrade of a link (`crate::way_refusal`), that
//! link and each later one of the session go on the HTTP road, a new session
//! of the road each (`OPEN_LAYER`, PodUtils/podssh#287), with the token as
//! the WebSocket road gets one.

use std::sync::atomic::{AtomicBool, Ordering};

use pod_core::entropy::OsEntropy;
use pod_session::client::{Client, ClientError, Outcome};
use pod_session::resume::{self, Next, Note};
use pod_session::ws_link;
use pod_session::{Ended, HandshakeError, RefuseCode};
use pod_ws::{ConnectError, Trust};
use tokio::io::{AsyncRead, AsyncWrite};
use zeroize::Zeroizing;

pub use super::link::Link;
use super::offer::Offer;
use crate::context::Context;
use crate::failover::Mode;
use crate::http_road::client::{self as road, Road, Target};
use crate::http_road::{Form, Tuning};
use crate::open::{self, Failure, OpenError, Request};
use crate::relay::{Relay, RelayList};
use crate::token::{self, MintContext, Origin};

/// Who a link's failure names.
const WHO: &str = "the relay";

/// How the links of a session reach their host.
enum Way {
    /// TLS, through the way of the context, by the forward opener; the
    /// context is the session's own, so that a new link takes no HTTP/2
    /// connection that a link of the session rode.
    Tls(Box<Context>, Trust),
    /// Plain `ws://` to a relay role on the loopback, with this token, for
    /// tests: a token over plain TCP never leaves the host
    /// (`pod_ws::plain`). The binary never enables it.
    #[cfg(feature = "plain-ws")]
    PlainLoopback(String),
    /// Each link on this road with this token: a road that a caller built
    /// (a stand-in of the tests, or an embedder's own).
    Road(Box<Road>, Zeroizing<String>),
}

/// The links of one session to one host. A dialer serves one session: its
/// context records the connections of HTTP/2 that the session's links rode.
pub struct Dialer {
    /// The one host, as a list that the user named: the opener tries it
    /// alone.
    relays: RelayList,
    path: String,
    /// `host:port`, for messages.
    target: String,
    way: Way,
    /// The target and its family, for the open of the HTTP road.
    host: String,
    port: u16,
    family: Option<u8>,
    /// Set once the way refused the upgrade of a link: each later link goes
    /// on the HTTP road.
    by_road: AtomicBool,
    /// The form of each link on the HTTP road; none: the road's own order.
    road_form: Option<Form>,
}

/// Why a link did not open.
#[derive(Debug)]
pub enum Missed {
    /// The forward opener's failure, with each attempt.
    Open(Failure),
    /// The plain upgrade's failure, on the loopback.
    #[cfg(feature = "plain-ws")]
    Plain(ConnectError),
    /// The failure of the open of a link on the HTTP road.
    Road(ConnectError),
}

/// A refusal, or an end of the stream, that a new link of the same host
/// gets again.
fn refused_for_good(e: &ConnectError) -> bool {
    matches!(e, ConnectError::Refused { status: 401 | 403 | 404 | 410, .. } | ConnectError::Ended(_))
}

/// The words of a host that had no room for a new session: its `REFUSE`
/// (busy) in the first link's handshake, which came before this side sent a
/// byte of the session, so the session can go on the contract's road.
pub fn no_room(e: &ClientError) -> Option<&str> {
    match e {
        ClientError::Handshake(HandshakeError::Refused { code: RefuseCode::BUSY, reason }) => Some(reason),
        _ => None,
    }
}

impl Missed {
    /// Whether a new link would only get the same: a refusal of the token,
    /// of the policy, or of the path, and each failure that the opener
    /// would not try at another host either (`OFFLINE`, a bad proxy).
    pub fn is_final(&self) -> bool {
        match self {
            Missed::Open(failure) => match failure.last() {
                OpenError::Connect { error, .. } if refused_for_good(error) => true,
                other => !other.another_host_may_help(),
            },
            #[cfg(feature = "plain-ws")]
            Missed::Plain(e) => refused_for_good(e),
            Missed::Road(e) => refused_for_good(e),
        }
    }

    /// Whether the host answered 404 for the layer's path: a host that no
    /// longer serves it, which a kept offer may still name.
    pub fn not_served(&self) -> bool {
        let not_found = |e: &ConnectError| matches!(e, ConnectError::Refused { status: 404, .. });
        match self {
            Missed::Open(failure) => matches!(failure.last(), OpenError::Connect { error, .. } if not_found(error)),
            #[cfg(feature = "plain-ws")]
            Missed::Plain(e) => not_found(e),
            Missed::Road(e) => not_found(e),
        }
    }

    /// What to print, one line each, with no `podssh:` prefix.
    pub fn lines(&self, target: &str) -> Vec<String> {
        match self {
            Missed::Open(failure) => failure.lines(target),
            #[cfg(feature = "plain-ws")]
            Missed::Plain(e) => vec![e.to_string()],
            Missed::Road(e) => vec![format!("the HTTP road to {target}: {e}")],
        }
    }

    /// The opener's failure, for the exit code of a command.
    pub fn failure(&self) -> Option<&Failure> {
        match self {
            Missed::Open(failure) => Some(failure),
            #[cfg(feature = "plain-ws")]
            Missed::Plain(_) => None,
            Missed::Road(_) => None,
        }
    }
}

/// Whether the way, not the relay, refused the upgrade at an attempt of
/// `failure`.
fn way_refused(failure: &Failure) -> bool {
    failure
        .attempts
        .iter()
        .any(|t| matches!(&t.error, OpenError::Connect { error, .. } if crate::way_refusal::upgrade_refused(error)))
}

impl Dialer {
    /// The links of a session to `host:port` through `relay`, over TLS with
    /// `trust`; `Err` for a target that no path can name.
    pub fn new(ctx: &Context, relay: Relay, host: &str, port: u16, trust: Trust) -> Result<Dialer, String> {
        Dialer::with(relay, host, port, Way::Tls(Box::new(ctx.clone().for_one_session()), trust))
    }

    /// The links of a session to `host:port` at the host that holds them,
    /// as `offer`, the `/relays.json` of `asked`, names it: the process that
    /// answered, where it named itself, else `asked`.
    pub fn for_offer(
        ctx: &Context,
        asked: &Relay,
        offer: &Offer,
        host: &str,
        port: u16,
        trust: Trust,
    ) -> Result<Dialer, String> {
        Dialer::new(ctx, offer.holder(asked), host, port, trust)
    }

    /// The same over plain `ws://` to a role on the loopback, with `token`.
    #[cfg(feature = "plain-ws")]
    pub fn on_loopback(relay: Relay, host: &str, port: u16, token: &str) -> Result<Dialer, String> {
        Dialer::with(relay, host, port, Way::PlainLoopback(token.to_string()))
    }

    /// [`Dialer::for_offer`] over plain `ws://` on the loopback.
    #[cfg(feature = "plain-ws")]
    pub fn on_loopback_for(asked: &Relay, offer: &Offer, host: &str, port: u16, token: &str) -> Result<Dialer, String> {
        Dialer::on_loopback(offer.holder(asked), host, port, token)
    }

    /// The links of a session to `host:port`, each on `road` with `token`
    /// from the first: a road that the caller built, as a stand-in of a
    /// test, for `relay`.
    pub fn over_road(relay: Relay, road: Road, token: &str, host: &str, port: u16) -> Result<Dialer, String> {
        let dialer = Dialer::with(relay, host, port, Way::Road(Box::new(road), Zeroizing::new(token.to_string())))?;
        dialer.by_road.store(true, Ordering::Relaxed);
        Ok(dialer)
    }

    fn with(relay: Relay, host: &str, port: u16, way: Way) -> Result<Dialer, String> {
        let path = super::path(host, port)?;
        let target = pod_proxy::host::authority(host, port);
        let relays = RelayList { hosts: vec![relay], explicit: true };
        let (host, family, by_road) = (host.to_string(), None, AtomicBool::new(false));
        Ok(Dialer { relays, path, target, way, host, port, family, by_road, road_form: None })
    }

    /// Each link asks for the addresses of `family` alone (4 or 6), as the
    /// forward path's `?family` does for `-4` and `-6`.
    pub fn with_family(mut self, family: Option<u8>) -> Dialer {
        if let Some(family) = family {
            self.path.push_str(&format!("?family={family}"));
        }
        self.family = family;
        self
    }

    /// Each link on the HTTP road in `form` alone (`PODSSH_HTTP_ROAD`
    /// names one); none: the road's own order.
    pub fn with_road_form(mut self, form: Option<Form>) -> Dialer {
        self.road_form = form;
        self
    }

    /// Whether the links go on the HTTP road.
    pub fn by_road(&self) -> bool {
        self.by_road.load(Ordering::Relaxed)
    }

    /// The host that holds the session.
    pub fn relay(&self) -> &Relay {
        self.relays.primary()
    }

    /// The path of each link.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// `host:port` of the target.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// A new link to the host, nothing read from it yet; `notes` hears what
    /// the opener says on the way (a token that could not be cached).
    ///
    /// The upgrade alone: [`Dialer::link_or_road`] takes the HTTP road where
    /// the way refused it.
    pub async fn link(&self, notes: &mut (dyn FnMut(&str) + Send)) -> Result<ws_link::Link, Missed> {
        self.ws_link(notes).await
    }

    /// [`Dialer::link`], or a link on the HTTP road once the way refused the
    /// upgrade of a link of this session (PodUtils/podssh#287): that link
    /// and each later one; `notes` hears the change once.
    pub async fn link_or_road(&self, notes: &mut (dyn FnMut(&str) + Send)) -> Result<Link, Missed> {
        if self.by_road() {
            return self.road_link().await;
        }
        match self.ws_link(notes).await {
            Ok(link) => Ok(Link::Ws(link)),
            Err(Missed::Open(failure)) if way_refused(&failure) => {
                self.by_road.store(true, Ordering::Relaxed);
                notes(&format!(
                    "{}: the way refused the WebSocket upgrade of the layer's link; each link goes on the HTTP road",
                    self.relay().name()
                ));
                self.road_link().await
            }
            Err(missed) => Err(missed),
        }
    }

    /// A link on the HTTP road: a new session of the road to the layer.
    async fn road_link(&self) -> Result<Link, Missed> {
        let target = Target { host: &self.host, port: self.port, family: self.family };
        let opened = match &self.way {
            Way::Road(road, token) => road::open_layer(road, &target, token, self.road_form, Tuning::default()).await,
            Way::Tls(ctx, trust) => self.road_tls(ctx, trust, &target).await,
            #[cfg(feature = "plain-ws")]
            Way::PlainLoopback(_) => Err(ConnectError::Config("the loopback has no HTTP road".into())),
        };
        let opened = opened.map_err(Missed::Road)?;
        Ok(Link::Road { stream: opened.stream, ended: opened.ended })
    }

    /// The open on the HTTP road over TLS, with a token as the WebSocket
    /// road gets one; a cached token that the role no longer takes is
    /// minted once more, never for a refusal by policy.
    async fn road_tls(&self, ctx: &Context, trust: &Trust, target: &Target<'_>) -> Result<road::Opened, ConnectError> {
        let relay = self.relays.primary();
        let limit = open::CONNECT_TIMEOUT;
        let mint = MintContext { ctx, relay, trust, timeout: limit };
        let forms = crate::pool::cached_limits(&ctx.cache, &relay.host).http_forms;
        let road = Road::tls(&ctx.way, relay, trust, limit).in_run(ctx).with_forms(forms);
        let words = |e: token::TokenError| ConnectError::Http(format!("a token for the HTTP road: {e}"));
        let token = token::obtain(&mint, false).await.map_err(words)?;
        let opened = road::open_layer(&road, target, token.secret(), self.road_form, Tuning::default()).await;
        let stale =
            matches!(&opened, Err(ConnectError::Refused { status: 403, body }) if !open::is_policy_refusal(body));
        if !(stale && token.origin == Origin::Cache) {
            return opened;
        }
        token::forget(ctx, &token::token_key(relay));
        let token = token::obtain(&mint, true).await.map_err(words)?;
        road::open_layer(&road, target, token.secret(), self.road_form, Tuning::default()).await
    }

    /// A link by the WebSocket upgrade.
    async fn ws_link(&self, notes: &mut (dyn FnMut(&str) + Send)) -> Result<ws_link::Link, Missed> {
        match &self.way {
            Way::Tls(ctx, trust) => {
                let request = Request {
                    ctx,
                    relays: &self.relays,
                    path: &self.path,
                    trust,
                    target: &self.target,
                    rounds: 1,
                    failover: Mode::default(),
                };
                let opened = open::open(&request, notes).await.map_err(Missed::Open)?;
                Ok(ws_link::Link::start_by(opened.session, Vec::new(), WHO))
            }
            #[cfg(feature = "plain-ws")]
            Way::PlainLoopback(token) => {
                let relay = self.relays.primary();
                let idle = Some(pod_ws::DEFAULT_IDLE_TIMEOUT);
                let limit = open::CONNECT_TIMEOUT;
                let session = pod_ws::plain::connect_loopback(&relay.host, relay.port, &self.path, token, limit, idle)
                    .await
                    .map_err(Missed::Plain)?;
                Ok(ws_link::Link::start_by(session, Vec::new(), WHO))
            }
            Way::Road(..) => Err(Missed::Road(ConnectError::Config("a road of the caller takes no upgrade".into()))),
        }
    }
}

/// Carry `app` in `client`'s session, whose first link `dialer` opened, and
/// on a new link of `dialer` after each lost one, until the session ends.
/// `note` hears each loss, attempt and resume. A host that greeted with no
/// layer gets the bytes as they are, on the first link alone.
pub async fn carry<A, N>(dialer: &Dialer, client: Client<ws_link::Link>, app: A, note: N) -> Outcome
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
    N: FnMut(Note),
{
    let connect = |_: &Ended| async move {
        let mut quiet = |_: &str| {};
        match dialer.link(&mut quiet).await {
            Ok(link) => Next::Link(link),
            Err(missed) if missed.is_final() => Next::Stop(missed.lines(dialer.target()).join("; ")),
            Err(missed) => Next::Retry(missed.lines(dialer.target()).join("; ")),
        }
    };
    // On the heap: the layer's future is larger than a small thread's stack
    // in a debug build.
    Box::pin(resume::run(client, app, connect, note, &mut OsEntropy)).await
}

/// [`carry`] with each link of [`Dialer::link_or_road`]: a session whose
/// first link went on the HTTP road, or whose way refuses the upgrade of a
/// later link, goes on with links of the road.
pub async fn carry_or_road<A, N>(dialer: &Dialer, client: Client<Link>, app: A, note: N) -> Outcome
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
    N: FnMut(Note),
{
    let connect = |_: &Ended| async move {
        let mut quiet = |_: &str| {};
        match dialer.link_or_road(&mut quiet).await {
            Ok(link) => Next::Link(link),
            Err(missed) if missed.is_final() => Next::Stop(missed.lines(dialer.target()).join("; ")),
            Err(missed) => Next::Retry(missed.lines(dialer.target()).join("; ")),
        }
    };
    Box::pin(resume::run(client, app, connect, note, &mut OsEntropy)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open::Tried;
    use crate::token::Origin;

    fn failed(error: ConnectError) -> Missed {
        let attempt = Tried::unnoted("relay.example", OpenError::Connect { error, origin: Origin::Minted });
        Missed::Open(Failure { attempts: vec![attempt] })
    }

    fn refused(status: u16, body: &str) -> Missed {
        failed(ConnectError::Refused { status, body: body.into() })
    }

    #[test]
    fn a_refusal_that_a_new_link_gets_again_ends_the_session() {
        assert!(refused(403, "layer: missing or wrong token").is_final());
        assert!(refused(403, "forward: 10.0.0.1:22 not in the ALLOW list").is_final());
        assert!(refused(404, "/v1/layer/h/22: not found").is_final(), "a host that no longer serves the path");
        assert!(refused(401, "a key's signature").is_final());
        let offline = Missed::Open(Failure { attempts: vec![Tried::unnoted("r", OpenError::Offline)] });
        assert!(offline.is_final());
        let ended = || ConnectError::Ended("the carrier ended".into());
        assert!(failed(ended()).is_final() && Missed::Road(ended()).is_final(), "a stream that ended for good");
    }

    /// The way's refusal of the upgrade sends the links to the HTTP road;
    /// the relay's own refusal and a host that is down do not.
    #[test]
    fn only_the_way_s_refusal_of_the_upgrade_takes_the_road() {
        let proxy = ConnectError::Refused { status: 403, body: "Forbidden: WebSocket upgrades are not allowed".into() };
        let at = |error| Failure {
            attempts: vec![Tried::unnoted("r", OpenError::Connect { error, origin: Origin::Minted })],
        };
        assert!(way_refused(&at(proxy)));
        assert!(way_refused(&at(ConnectError::Refused { status: 426, body: String::new() })));
        assert!(!way_refused(&at(ConnectError::Refused { status: 403, body: "layer: missing or wrong token".into() })));
        assert!(!way_refused(&at(ConnectError::Refused { status: 502, body: "bad gateway".into() })));
        assert!(!way_refused(&Failure { attempts: vec![Tried::unnoted("r", OpenError::Offline)] }));
    }

    #[test]
    fn a_host_that_is_down_or_slow_is_tried_again() {
        assert!(!refused(502, "relay: cannot reach h:22: connect failed").is_final());
        assert!(!refused(503, "relay: stopping").is_final());
        assert!(!refused(429, "slow down").is_final());
        let timeout =
            ConnectError::Timeout { step: "the WebSocket upgrade", after: std::time::Duration::from_secs(20) };
        assert!(!failed(timeout).is_final());
        let deadline = Missed::Open(Failure { attempts: vec![Tried::unnoted("r", OpenError::Deadline)] });
        assert!(!deadline.is_final());
    }

    #[test]
    fn a_dialer_names_the_one_host_and_the_path_of_its_target() {
        let ctx = crate::testing::context();
        let new = |relay: Relay, host: &str, port: u16, trust: Trust| Dialer::new(&ctx, relay, host, port, trust);
        let relay = Relay { host: "relay.example".into(), port: 8443 };
        let dialer = new(relay.clone(), "2001:db8::1", 22, Trust::Default).unwrap();
        assert_eq!((dialer.relay(), dialer.path()), (&relay, "/v1/layer/2001:db8::1/22"));
        assert_eq!(dialer.target(), "[2001:db8::1]:22");
        assert!(dialer.relays.explicit, "the opener tries this host alone");
        assert!(new(relay.clone(), "a/b", 22, Trust::Default).is_err());
        let six = new(relay.clone(), "github.com", 22, Trust::Default).unwrap().with_family(Some(6));
        assert_eq!(six.path(), "/v1/layer/github.com/22?family=6");
        let any = new(relay, "github.com", 22, Trust::Default).unwrap().with_family(None);
        assert_eq!(any.path(), "/v1/layer/github.com/22");
    }

    /// Each link goes to the process that the offer names, the first too.
    #[test]
    fn a_dialer_for_an_offer_goes_to_the_host_that_it_names() {
        let asked = Relay { host: "relay.example.org".into(), port: 443 };
        let at = Relay { host: "relay-2.relay.example.org".into(), port: 443 };
        let ctx = crate::testing::context();
        let offer = Offer { layer: true, at: Some(at.clone()), ..Offer::default() };
        let dialer = Dialer::for_offer(&ctx, &asked, &offer, "github.com", 22, Trust::Default).unwrap();
        assert_eq!(dialer.relay(), &at);
        let unnamed = Offer { layer: true, ..Offer::default() };
        let named = Dialer::for_offer(&ctx, &asked, &unnamed, "github.com", 22, Trust::Default).unwrap();
        assert_eq!(named.relay(), &asked);
    }

    /// Only the far end's `REFUSE` of a new session for its room is one
    /// that the contract's road may carry instead.
    #[test]
    fn only_a_busy_refusal_in_the_handshake_is_no_room() {
        let refused = |code| ClientError::Handshake(HandshakeError::Refused { code, reason: "256 MiB".into() });
        assert_eq!(no_room(&refused(RefuseCode::BUSY)), Some("256 MiB"));
        for code in [RefuseCode::UNKNOWN_SESSION, RefuseCode::BAD_PROOF, RefuseCode::OTHER, RefuseCode::PROTOCOL] {
            assert_eq!(no_room(&refused(code)), None, "{code}");
        }
        assert_eq!(no_room(&ClientError::Handshake(HandshakeError::Closed("busy".into()))), None);
        assert_eq!(no_room(&ClientError::Timeout), None);
    }
}
