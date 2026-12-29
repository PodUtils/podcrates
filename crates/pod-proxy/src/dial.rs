//! The connection to a target: directly over TCP, with the race of its
//! addresses and Multipath TCP on request, or through an HTTP CONNECT proxy
//! (in cleartext, or inside TLS to an `https://` proxy with the TLS of
//! [`Dialer::with_proxy_tls`]) or a SOCKS5 proxy that the settings choose,
//! on TCP, on a Unix socket or at a command. A [`Dialer`] is made once from its [`Settings`] and the
//! caller's resolver, and implements [`pod_core::Dial`].
//!
//! An HTTP or HTTPS proxy and a `socks5h://` proxy get the target's name, never an
//! address, and this host needs no DNS: the proxy resolves the name. A
//! `socks5://` proxy and the direct path ask the caller's resolver
//! ([`pod_core::Resolve`]) for the addresses. Each choice of a proxy is one
//! decision `egress` of the caller's [`Observer`]. The caller's
//! [`Screen`] ([`Dialer::with_screen`]) checks each address before the
//! connect ([`crate::screen`]).

use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use pod_core::{BoxFuture, BoxedIo, Connected, Dial, Failure, NoObserver, Observer, Resolve, Target};
use tokio::net::TcpStream;
use tokio::time::Instant;

use crate::connect::{Ask, connect_via};
use crate::env::{Decision, Environment, Scheme};
use crate::error::DialError;
use crate::host::{authority, check_name};
use crate::mptcp::Multipath;
use crate::proxy::{Proxy, ProxyKind};
use crate::race::{Leg, connect_race, race};
use crate::screen::Screen;
use crate::screened::Screened;
use crate::stream::Stream;
use crate::tls_hop::ProxyTls;
use crate::write_limit::WriteLimit;

/// How long one address may take to connect before the next is tried as
/// well (RFC 8305's attempt delay): an address that never answers, as an
/// IPv6 address with no route can, does not hold the whole dial.
pub const ATTEMPT_DELAY: Duration = Duration::from_millis(250);

/// How to reach a target.
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::large_enum_variant,
    reason = "a consumer makes one for each dialer; a box would change each consumer's call"
)]
pub enum ProxyChoice {
    /// The proxy that the caller read from its environment
    /// ([`Environment::read`]), for each target that the loopback, the pins
    /// of the resolver and `NO_PROXY` do not exclude.
    FromEnvironment(Environment),
    /// Connect directly.
    Direct,
    /// Use this proxy.
    Via(Proxy),
}

/// The settings of a [`Dialer`], which the consumer fills once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The name of the program in the words of a refusal (`podssh`).
    pub app: String,
    /// The `User-Agent` of a CONNECT request (`podssh/VERSION`); none is
    /// sent with `None`.
    pub user_agent: Option<String>,
    /// How to reach a target.
    pub proxy: ProxyChoice,
    /// Ask for Multipath TCP on a connection with no proxy ([`crate::mptcp`]):
    /// Linux alone makes one, and elsewhere the connection is plain TCP.
    pub multipath: bool,
    /// The bytes that the kernel may hold unsent on each connection
    /// (`TCP_NOTSENT_LOWAT`, [`crate::lowat`]), so that a keystroke does not
    /// wait behind megabytes; `None` keeps the system's buffer.
    pub lowat: Option<u32>,
    /// The limit of a write that makes no progress on a stream of
    /// [`Dial::dial`] ([`WriteLimit`]); `None`: no limit.
    pub write_limit: Option<Duration>,
    /// The attempt delay of the race of addresses.
    pub attempt_delay: Duration,
    /// The plan of the dial by address family ([`crate::family`]); `None`:
    /// the race of RFC 8305 with the families taking turns.
    pub families: Option<crate::FamilyPlan>,
}

impl Settings {
    /// The settings of `app` with `proxy`: no user agent, no Multipath TCP,
    /// [`crate::lowat::LOWAT`] unsent bytes, no write limit, and
    /// [`ATTEMPT_DELAY`], and no plan by family.
    pub fn new(app: impl Into<String>, proxy: ProxyChoice) -> Settings {
        Settings {
            app: app.into(),
            user_agent: None,
            proxy,
            multipath: false,
            lowat: Some(crate::lowat::LOWAT),
            write_limit: None,
            attempt_delay: ATTEMPT_DELAY,
            families: None,
        }
    }
}

/// The dial of a consumer: its [`Settings`], its resolvers and its
/// observer.
pub struct Dialer {
    settings: Settings,
    resolve: Arc<dyn Resolve>,
    /// The resolver of a proxy's own host; `None`: `resolve`.
    proxy_resolve: Option<Arc<dyn Resolve>>,
    /// The TLS of an `https://` proxy; `None`: such a proxy is refused.
    proxy_tls: Option<ProxyTls>,
    observer: Arc<dyn Observer>,
    /// The check of each address of a target; `None`: each is allowed.
    screen: Option<Arc<dyn Screen>>,
}

impl fmt::Debug for Dialer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Dialer")
            .field("settings", &self.settings)
            .field("resolve", &self.resolve.label())
            .field("proxy_resolve", &self.proxy_resolve.as_ref().map(|r| r.label()))
            .field("proxy_tls", &self.proxy_tls)
            .field("screen", &self.screen.is_some())
            .finish()
    }
}

impl Dialer {
    /// A dialer with `settings`, which asks `resolve` for the addresses of
    /// a direct connection and for the pins of a name.
    pub fn new(settings: Settings, resolve: Arc<dyn Resolve>) -> Dialer {
        let observer = Arc::new(NoObserver);
        Dialer { settings, resolve, proxy_resolve: None, proxy_tls: None, observer, screen: None }
    }

    /// The TLS of an `https://` proxy: the caller's context (its provider,
    /// its roots, its words) and the trust of the proxy's certificate, which
    /// is checked for the proxy's host. With none, a dial through an
    /// `https://` proxy fails at the stage `Proxy` and says so; a consumer
    /// that takes the proxy of a user or of an environment gives it.
    pub fn with_proxy_tls(mut self, context: Arc<pod_tls::Context>, trust: pod_tls::Trust) -> Dialer {
        self.proxy_tls = Some(ProxyTls { context, trust });
        self
    }

    /// The resolver of the host of a proxy on TCP. A consumer whose
    /// resolver asks DNS over HTTPS through this dialer gives one that does
    /// not (the pins and the system), so that the proxy's own name does not
    /// need the proxy.
    pub fn with_proxy_resolver(mut self, resolve: Arc<dyn Resolve>) -> Dialer {
        self.proxy_resolve = Some(resolve);
        self
    }

    /// The counter of the decisions: one `egress` decision for each
    /// connection, with the outcome `direct` (the settings choose no
    /// proxy), `via` (the settings choose one proxy), `none` (the
    /// environment names no proxy), `loopback`, `no_proxy`, `unusable`, or
    /// the word of the proxy (`http`, `https`, `socks5`, `unix`, `exec`).
    pub fn with_observer(mut self, observer: Arc<dyn Observer>) -> Dialer {
        self.observer = observer;
        self
    }

    /// The check of each address before the connect: an address that
    /// `screen` denies is not dialed, and when it denies each address of a
    /// target, the dial fails with [`DialError::Denied`] (the class
    /// `policy`, the stage `dns`). The direct path and `socks5://` check each
    /// address that the resolver gives, of each source; an address that the
    /// caller gives as the target is checked on each path. A name that a
    /// proxy resolves (HTTP, HTTPS, `socks5h://`) is not checked: the proxy's
    /// rules hold for it. The proxy's own host is not checked.
    pub fn with_screen(mut self, screen: Arc<dyn Screen>) -> Dialer {
        self.screen = Some(screen);
        self
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn resolver(&self) -> &Arc<dyn Resolve> {
        &self.resolve
    }

    /// The proxy for `host` by the choice of the settings, or none for a
    /// direct connection; why when the proxy of the environment cannot be
    /// used. The environment's proxy is passed over for a name that the
    /// resolver pins to loopback addresses alone ([`Environment::proxy_for`]).
    /// With no port, the port of a `NO_PROXY` entry is passed over.
    pub fn proxy_for(&self, host: &str) -> Result<Option<Proxy>, String> {
        self.decide(Scheme::Https, host, None).0
    }

    /// [`Dialer::proxy_for`] for `host:port` ([`Environment::proxy_at`]).
    pub fn proxy_at(&self, host: &str, port: u16) -> Result<Option<Proxy>, String> {
        self.decide(Scheme::Https, host, Some(port)).0
    }

    /// [`Dialer::proxy_for`] for a connection of `scheme`, with the port
    /// when it is known ([`Environment::proxy_for_scheme`]): for
    /// [`Scheme::Http`], the proxy of `http_proxy`. [`ProxyChoice::Direct`]
    /// and [`ProxyChoice::Via`] hold for each scheme.
    pub fn proxy_for_scheme(&self, scheme: Scheme, host: &str, port: Option<u16>) -> Result<Option<Proxy>, String> {
        self.decide(scheme, host, port).0
    }

    fn decide(&self, scheme: Scheme, host: &str, port: Option<u16>) -> Decision {
        match &self.settings.proxy {
            ProxyChoice::Direct => (Ok(None), "direct"),
            ProxyChoice::Via(proxy) => (Ok(Some(proxy.clone())), "via"),
            ProxyChoice::FromEnvironment(env) => env.decide(scheme, host, port, &self.resolve.pinned(host)),
        }
    }

    /// Open a TCP connection to `host:port`, through the proxy that the
    /// settings select. The whole operation (resolution, connect, and the
    /// exchange with a proxy) is bounded by `timeout`. A proxy on a Unix
    /// socket, at a command or over TLS (`https://`) gives no plain TCP
    /// connection: [`Dialer::stream`] gives each kind.
    pub async fn tcp(&self, host: &str, port: u16, timeout: Duration) -> Result<TcpStream, DialError> {
        self.tcp_multipath(host, port, timeout).await.map(|(stream, _)| stream)
    }

    /// [`Dialer::tcp`], and how Multipath TCP went: only a connection with
    /// no proxy can carry it, only when the settings ask for it, and only
    /// Linux makes it. Else, and where the kernel refuses it, the stream is
    /// plain TCP; the second value says which, and why.
    pub async fn tcp_multipath(
        &self,
        host: &str,
        port: u16,
        timeout: Duration,
    ) -> Result<(TcpStream, Multipath), DialError> {
        let (stream, how) = self.stream(host, port, timeout).await?;
        match stream.into_tcp() {
            Ok(tcp) => Ok((tcp, how)),
            Err(Stream::Tls(_)) => Err(DialError::BadProxy(format!(
                "the proxy for {} is reached over TLS (https://), and this caller takes a plain TCP connection only",
                authority(host, port)
            ))),
            Err(_) => Err(DialError::BadProxy(format!(
                "the proxy for {} is not on TCP, and this caller takes a plain TCP connection only",
                authority(host, port)
            ))),
        }
    }

    /// The stream to `host:port` as [`Dialer::tcp_multipath`] opens it, of
    /// any kind: TCP, TLS to an `https://` proxy, or through a proxy on a
    /// Unix socket or at a command.
    pub async fn stream(&self, host: &str, port: u16, timeout: Duration) -> Result<(Stream, Multipath), DialError> {
        self.open(Scheme::Https, self.screen.as_deref(), host, port, Instant::now() + timeout, timeout).await
    }

    /// [`Dialer::tcp`] with `screen` for this dial alone: it replaces the
    /// screen of the dialer (even a dialer with none), and the same checks
    /// hold ([`Dialer::with_screen`]). Each call has its own policy, so
    /// that a dial of a guest and a dial of a server of a network share
    /// one dialer.
    pub async fn tcp_screened(
        &self,
        host: &str,
        port: u16,
        timeout: Duration,
        screen: &dyn Screen,
    ) -> Result<TcpStream, DialError> {
        let (stream, _) = self.stream_screened(host, port, timeout, screen).await?;
        stream.into_tcp().map_err(|_| {
            DialError::BadProxy(format!(
                "the proxy for {} is not on plain TCP, and this caller takes a plain TCP connection only",
                authority(host, port)
            ))
        })
    }

    /// [`Dialer::stream`] with `screen` for this dial alone
    /// ([`Dialer::tcp_screened`]).
    pub async fn stream_screened(
        &self,
        host: &str,
        port: u16,
        timeout: Duration,
        screen: &dyn Screen,
    ) -> Result<(Stream, Multipath), DialError> {
        self.open(Scheme::Https, Some(screen), host, port, Instant::now() + timeout, timeout).await
    }

    /// A [`Dial`] that checks each target with `screen`, whatever the
    /// screen of this dialer is ([`Screened`]).
    pub fn screened<'a>(&'a self, screen: &'a dyn Screen) -> Screened<'a> {
        Screened { dialer: self, screen }
    }

    fn leg<'a>(&'a self, screen: Option<&'a dyn Screen>, deadline: Instant, budget: Duration) -> Leg<'a> {
        let proxy_resolve = self.proxy_resolve.as_deref().unwrap_or(&*self.resolve);
        Leg {
            resolve: &*self.resolve,
            proxy_resolve,
            attempt_delay: self.settings.attempt_delay,
            families: self.settings.families,
            deadline,
            budget,
            proxy_tls: self.proxy_tls.as_ref(),
            screen,
        }
    }

    fn ask(&self) -> Option<Result<(), String>> {
        self.settings.multipath.then(crate::mptcp::probe)
    }

    async fn open(
        &self,
        scheme: Scheme,
        screen: Option<&dyn Screen>,
        host: &str,
        port: u16,
        deadline: Instant,
        budget: Duration,
    ) -> Result<(Stream, Multipath), DialError> {
        check_name(host)?;
        // An address target reaches the proxy as it is: it is checked here,
        // on each path.
        if let Ok(ip) = host.trim_start_matches('[').trim_end_matches(']').parse::<IpAddr>() {
            crate::screen::allowed(screen, host, vec![SocketAddr::new(ip, port)])?;
        }
        let (proxy, outcome) = self.decide(scheme, host, Some(port));
        self.observer.decision("egress", outcome);
        let proxy = proxy.map_err(DialError::BadProxy)?;
        let leg = self.leg(screen, deadline, budget);
        // Through a proxy, MPTCP could reach the proxy only, never the target.
        let proxied =
            || Multipath::Plain("a proxy carries the connection, and Multipath TCP would reach it only".into());
        let ask = Ask { app: &self.settings.app, user_agent: self.settings.user_agent.as_deref() };
        let (stream, how) = match proxy {
            None => {
                let (tcp, how) = connect_race(leg, host, port, self.ask()).await?;
                (Stream::Tcp(tcp), how)
            }
            Some(p) if matches!(p.kind, ProxyKind::Socks5 { .. }) => {
                (crate::socks5::connect(leg, &self.settings.app, &p, host, port).await?, proxied())
            }
            Some(p) => (connect_via(leg, ask, &p, host, port).await?, proxied()),
        };
        Ok((self.tuned(stream), how))
    }

    pub(crate) async fn dial_scheme(
        &self,
        scheme: Scheme,
        screen: Option<&dyn Screen>,
        target: &Target,
        deadline: Instant,
    ) -> Result<Connected, Failure> {
        let budget = deadline.saturating_duration_since(Instant::now());
        let (stream, how) = self.open(scheme, screen, &target.host(), target.port(), deadline, budget).await?;
        tracing::debug!(%target, %how, "connected");
        Ok(self.connected(stream))
    }

    /// [`Dial::dial_addrs`] with `screen` in place of the one of the dialer.
    pub(crate) async fn addrs_screened(
        &self,
        screen: Option<&dyn Screen>,
        host: &str,
        addrs: &[SocketAddr],
        deadline: Instant,
    ) -> Result<Connected, Failure> {
        let direct = addrs
            .first()
            .map(|a| self.decide(Scheme::Https, host, Some(a.port())))
            .filter(|(p, _)| matches!(p, Ok(None)));
        let Some((_, outcome)) = direct else {
            let mut last = None;
            for addr in addrs {
                match self.dial_scheme(Scheme::Https, screen, &Target::Addr(*addr), deadline).await {
                    Ok(c) => return Ok(c),
                    Err(e) => last = Some(e),
                }
            }
            return Err(last.unwrap_or_else(|| {
                Failure::new(
                    pod_core::Stage::Dns,
                    pod_core::Class::Unavailable,
                    format!("{host} has no address to connect to"),
                )
            }));
        };
        self.observer.decision("egress", outcome);
        let budget = deadline.saturating_duration_since(Instant::now());
        let target = authority(host, addrs[0].port());
        let addrs = crate::screen::allowed(screen, host, addrs.to_vec())?;
        let (stream, how, _) = race(self.leg(screen, deadline, budget), &target, addrs, deadline, &self.ask()).await?;
        tracing::debug!(%target, %how, "connected");
        Ok(self.connected(self.tuned(Stream::Tcp(stream))))
    }

    /// A keystroke and an echo must not wait for Nagle, nor behind the
    /// megabytes that the kernel would hold unsent: a probe, and a system
    /// that refuses the option keeps its buffer. A stream that is not TCP
    /// stays as it is.
    fn tuned(&self, stream: Stream) -> Stream {
        let Some(tcp) = stream.socket() else { return stream };
        let _ = tcp.set_nodelay(true);
        if let Some(bytes) = self.settings.lowat
            && let Err(why) = crate::lowat::set(tcp, bytes)
        {
            tracing::debug!(%why, "TCP_NOTSENT_LOWAT is not set");
        }
        stream
    }

    /// The stream as [`Dial`] gives it: with the write limit of the
    /// settings.
    fn connected(&self, stream: Stream) -> Connected {
        let (peer, local) = (stream.peer_addr(), stream.local_addr());
        let io: BoxedIo = match self.settings.write_limit {
            Some(limit) => Box::new(WriteLimit::new(stream, limit)),
            None => Box::new(stream),
        };
        Connected { peer, local, ..Connected::new(io) }
    }
}

impl Dial for Dialer {
    fn label(&self) -> String {
        match &self.settings.proxy {
            ProxyChoice::Direct => "direct".into(),
            ProxyChoice::Via(proxy) => proxy.label(),
            ProxyChoice::FromEnvironment(env) => match &env.proxy {
                Some(given) => match &given.value {
                    Ok(proxy) => format!("{} of {}", proxy.label(), given.origin),
                    Err(_) => format!("the proxy of {}, which cannot be used", given.origin),
                },
                None => "direct".into(),
            },
        }
    }

    /// The label of the proxy of [`Dialer::proxy_at`] for `target`.
    fn proxy_label(&self, target: &Target) -> Option<String> {
        self.decide(Scheme::Https, &target.host(), Some(target.port())).0.ok().flatten().map(|p| p.label())
    }

    /// The error of the dial is the cause of the failure, so that a caller
    /// reads it back ([`crate::Cut::of_failure`]).
    fn dial<'a>(&'a self, target: &'a Target, deadline: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(self.dial_scheme(Scheme::Https, self.screen.as_deref(), target, deadline))
    }

    /// [`Dial::dial`] through the proxy of [`Scheme::Http`].
    fn dial_http<'a>(&'a self, target: &'a Target, deadline: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(self.dial_scheme(Scheme::Http, self.screen.as_deref(), target, deadline))
    }

    /// A direct connection races the addresses, as a name's; through a
    /// proxy, each address in turn.
    fn dial_addrs<'a>(
        &'a self,
        host: &'a str,
        addrs: &'a [SocketAddr],
        deadline: Instant,
    ) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(self.addrs_screened(self.screen.as_deref(), host, addrs, deadline))
    }

    /// True through an HTTP or HTTPS proxy and a `socks5h://` proxy; a `socks5://`
    /// proxy takes addresses that this host resolves.
    fn names_inside(&self) -> bool {
        let resolves = |p: &Proxy| p.kind != (ProxyKind::Socks5 { remote_dns: false });
        match &self.settings.proxy {
            ProxyChoice::Direct => false,
            ProxyChoice::Via(proxy) => resolves(proxy),
            ProxyChoice::FromEnvironment(env) => {
                env.proxy.as_ref().is_some_and(|given| given.value.as_ref().is_ok_and(resolves))
            }
        }
    }
}
