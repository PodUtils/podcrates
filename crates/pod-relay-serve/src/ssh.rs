//! The forward road of the ssh contract (T-036, phase 3): the request of a
//! path of the contract, its token, the brake, the mint and `/connect/`.
//! The pure state and the decisions are `pod_relay_core::ssh`'s; this module
//! holds the sockets, the resolver, the clock and the randomness.
//!
//! * [`request`]: one request: the path form of a token, the strike and the
//!   brake, then its route.
//! * [`mint`]: `POST /v1/mint`: an `ephm1` token of the scope of the name
//!   asked for, or a token of one session (`?once=1`).
//! * [`keys`]: the mint for keys: the proof of a key at the mint and the
//!   pair, the list of keys of a file or of a URL.
//! * [`forward`]: `/connect/<host>/<port>`: the token, the target and its
//!   policy before the `426`, the dial, then the frames both ways.
//! * [`dial`]: the policy with the host's resolver, its IPv6 route and its
//!   proxy, and the dial of a target with `TCP_NODELAY`.
//! * [`egress`]: the host's proxy for the targets (`HTTPS_PROXY` as the
//!   caller read it), and the dial through it.
//! * [`layer`]: `/v1/layer/<host>/<port>`, the forward road with the
//!   resumable layer at the road: the sessions outlive their links.
//! * [`reverse`]: the reverse road (T-036, phase 4): `/v1/pair`, the node's
//!   and the operators' sockets, the status, the stop, the renewal, the
//!   rotation, the halt and the spares.
//! * [`labels`]: the labelled pairs: the token of their owner, the lists, and
//!   the end of a label.
//! * [`mailbox`]: `/v1/mailbox`, the meeting point of the pairing by a code.
//! * [`meet`]: whom iroh's relay at the road's host admits where the road
//!   mints for keys: the hook of access by an endpoint's proven key.
//! * [`leg`]: `POST /v1/leg/<KEY>`, a token of one leg for a member of a
//!   net to the pair that the node's key made, where the road mints for
//!   keys.
//! * [`nets`]: the nets of a public relay: the signed list of each owner,
//!   the pairs of its members and the legs between them.
//! * [`state`]: the directory of the pairs and the nets, which a restart
//!   reads.
//! * [`cleartext`]: the cleartext road at the TLS listener, by the first
//!   byte of a connection: the mint of a token of one session, and
//!   `/connect/` with it.
//! * [`docs`]: `/relays.json` and `/trace`, with the dial of a trace.
//! * [`published`]: a name that the owner publishes to a pair's node,
//!   routed by its ClientHello before the listener's TLS, and carried to the
//!   node as an operator's leg.
//! * [`probe`]: the probes of a stream, `/v1/probe/drip` and
//!   `/v1/probe/anything`.
//! * [`http_road`]: the HTTP road, `/v1/http/`: a forward session, or a
//!   link of the layer, over plain requests of HTTP/1.1.
//! * [`stop`]: the planned stop: `1012` to each WebSocket of the road
//!   ([`Ssh::restart`]).
//! * [`sshd`]: the owner's sshd on the TLS listener's port, for a
//!   connection whose first bytes are `SSH-`.
//! * [`proxy_header`]: the PROXY header of the owner's TCP balancers, which
//!   names the client of a connection.
//! * [`cover`]: the static cover site of the relay's names, and the
//!   delegated credential of its client.
//! * [`control`]: the owner's control socket of a covered relay, where the
//!   documents and the probes go.
//!
//! HTTP/2 streams use the same router as HTTP/1.1 requests.

pub mod cleartext;
pub mod control;
pub mod cover;
pub mod dial;
pub mod docs;
pub mod egress;
pub mod forward;
pub mod http_road;
pub mod ipv6;
pub mod keys;
pub mod labels;
pub mod layer;
pub mod leg;
pub mod mailbox;
pub mod meet;
pub mod mint;
pub mod nets;
pub mod probe;
pub mod proxy_header;
pub mod published;
mod pump;
pub mod request;
pub mod reverse;
pub mod split_http;
pub mod sshd;
pub mod state;
pub mod stop;
mod taken;

use std::net::IpAddr;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use pod_core::{Event, Events};
use pod_relay_core::contract::ssh::{LIMITS, flow};
use pod_relay_core::ssh::brake::{Brake, Clock};
use pod_relay_core::ssh::once::Once;
use pod_relay_core::ssh::policy::Policy;
use pod_relay_core::ssh::said::Of;
use pod_relay_core::ssh::slots::Caps;
use pod_relay_core::ssh::usage::Usage;
use pod_relay_core::token::{self, Scope, Secret};
use request::refusal;

pub use egress::Egress;
pub use ipv6::Ipv6Out;
pub use layer::Resumes;
/// Milliseconds since the epoch: the clock of the tokens, as the iroh road
/// reads it.
pub use pod_iroh::serve::now_ms;

/// The kind of each line of the road.
pub const EVENT: &str = "relay.ssh";

/// The life of a token of the forward road that `/v1/mint` gives.
pub const TOKEN_LIFE_MS: u64 = 72 * 3600 * 1000;

/// The limits of a forward session (the contract's "Limits").
#[derive(Debug, Clone)]
pub struct Limits {
    /// The dial of a target, before the upgrade.
    pub connect: Duration,
    /// No payload either way for this long ends a session.
    pub idle: Duration,
    pub session: Duration,
    /// Payload bytes, both ways together; the contract's `NO_BYTE_CAP` or
    /// more is no cap. The cap of the reverse road is of its pairs
    /// (`reverse::Pairs::with_session_bytes`).
    pub bytes: u64,
    /// An empty binary frame to the client this often.
    pub keepalive: Duration,
    /// After the client's Close, the target's bytes go on until it is
    /// silent this long.
    pub half_closed: Duration,
}

impl Default for Limits {
    /// The contract's limits.
    fn default() -> Self {
        Limits {
            connect: Duration::from_millis(LIMITS.connect_timeout_ms),
            idle: Duration::from_millis(LIMITS.idle_timeout_ms),
            session: Duration::from_millis(LIMITS.max_session_ms),
            bytes: LIMITS.max_session_bytes,
            keepalive: Duration::from_millis(flow::KEEPALIVE_MS),
            half_closed: Duration::from_millis(flow::HALF_CLOSE_IDLE_MS),
        }
    }
}

/// Who may mint a token, and make a pair.
#[derive(Clone)]
pub enum Mint {
    /// Anyone, as the default relay mints.
    Anyone,
    /// No one: `503`, which a client reads as "do not retry"; the owner
    /// gives the tokens.
    Nobody,
    /// The keys of this list, each by its signature of a challenge: a file,
    /// or the copy of a URL's ([`keys`]).
    Keys(keys::List),
    /// The members of the net that the caller reads, each by the same
    /// signature, and the keys of a list beside them when one is named.
    Net(Arc<dyn keys::Members>, Option<keys::List>),
}

impl Mint {
    /// Its word in `/health`.
    pub fn word(&self) -> &'static str {
        match self {
            Mint::Anyone => "anyone",
            Mint::Nobody => "nobody",
            Mint::Keys(_) => "keys",
            Mint::Net(_, None) => "net",
            Mint::Net(_, Some(_)) => "net,keys",
        }
    }

    /// Whether it asks the key of each mint and pair.
    pub fn keyed(&self) -> bool {
        keys::whom(self).is_some()
    }
}

impl std::fmt::Debug for Mint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Mint::Anyone => f.write_str("Anyone"),
            Mint::Nobody => f.write_str("Nobody"),
            Mint::Keys(list) => f.debug_tuple("Keys").field(list).finish(),
            // The net is the caller's, and has no words of its own here.
            Mint::Net(_, list) => f.debug_tuple("Net").field(list).finish(),
        }
    }
}

/// The road of the ssh contract: its secrets, its policy and its counts.
pub struct Ssh {
    /// The secrets of the `forward` scope, the current one first.
    pub forward: Vec<Secret>,
    /// The secrets of the `iroh` scope: a mint at a name with the label
    /// `iroh` gives that scope where this is not empty.
    pub iroh: Vec<Secret>,
    /// The tokens of one session and the challenges of this run.
    pub once: Once,
    pub mint: Mint,
    /// The challenges that a key answered.
    pub answered: keys::Answered,
    /// Whether the TLS listener serves the cleartext road beside TLS, by
    /// the first byte of a connection.
    pub cleartext: bool,
    /// The owner's sshd, for a connection of the TLS listener whose first
    /// bytes are `SSH-`: none by default.
    pub sshd: Option<std::net::SocketAddr>,
    /// The cover of the public listener: its site, and the issuer of its
    /// credentials; none by default.
    pub cover: Option<Arc<cover::Cover>>,
    pub policy: Policy,
    /// What the host's way out to IPv6 is known to be.
    pub ipv6: Ipv6Out,
    /// How the road reaches its targets: directly, or through the host's
    /// proxy.
    pub egress: Egress,
    /// The sessions of the resumable layer, kept across their links.
    pub resumes: Resumes,
    pub limits: Limits,
    /// The counts of the mints and of the wrong tokens of each address.
    pub brake: Brake,
    /// What each key carried.
    pub usage: Usage,
    /// The pairs of the reverse road, their sockets, and the mailbox.
    pub pairs: Arc<reverse::Pairs>,
    /// The names of this relay, with no port: a proof of a key names one of
    /// them, for a mint and for a net. With none, a mint compares the `Host`
    /// with the name of the TLS alone, and no net takes a proof.
    pub names: Vec<String>,
    /// The nets that the relay keeps, whose pairs are in `pairs`: none by
    /// default.
    pub nets: Option<Arc<nets::Nets>>,
    /// The sessions of the HTTP road.
    pub http: Arc<http_road::Sessions>,
    /// The sessions of the Split-HTTP transport (`/s/<sid>`).
    pub split: Arc<split_http::Sessions>,
    /// The meeting points of the host that `/relays.json` names.
    pub meet: Meet,
    /// The list of deployments that the road signs in each `/relays.json`:
    /// none by default.
    pub signed: Option<Arc<pod_relay::pool::signed::Signer>>,
    /// The names that the owner publishes to the nodes of its pairs: none
    /// by default.
    pub published: Arc<pod_relay_core::ssh::published::Published>,
    /// The caps of the open connections of the daemon's budget, in all and
    /// of one address, that `/relays.json` names: set once by
    /// [`crate::Daemon::new`]; none with no daemon.
    caps: OnceLock<Caps>,
    /// The planned stop of the road's WebSockets.
    pub stop: stop::Stop,
    events: Arc<dyn Events>,
}

/// The meeting points of a member of a net on the host of the road: iroh's
/// relay where it is on, and DERP while its list admits.
#[derive(Clone, Default)]
pub struct Meet {
    pub iroh: bool,
    pub derp: Option<Arc<pod_derp::server::DerpServer>>,
}

impl Meet {
    /// The meeting points that serve now.
    pub fn now(&self) -> pod_relay_core::ssh::relays::Meet {
        let derp = self.derp.as_ref().is_some_and(|d| d.ready());
        pod_relay_core::ssh::relays::Meet { iroh: self.iroh, derp }
    }
}

impl Ssh {
    /// The road with the secrets of `forward`, minting for anyone, the
    /// default policy and the contract's limits; the secret of the tokens of
    /// one session is drawn from the system. `None` where the system gives
    /// no random bytes.
    pub fn new(forward: Vec<Secret>, events: Arc<dyn Events>) -> Option<Ssh> {
        let mut secret = [0u8; 32];
        pod_core::entropy::Entropy::fill(&mut pod_core::entropy::OsEntropy, &mut secret).ok()?;
        let started = Instant::now();
        let monotonic: Clock = Arc::new(move || started.elapsed().as_millis() as u64);
        Some(Ssh {
            forward,
            iroh: Vec::new(),
            once: Once::new(secret),
            mint: Mint::Anyone,
            answered: keys::Answered::default(),
            cleartext: true,
            sshd: None,
            cover: None,
            policy: Policy::default(),
            ipv6: Ipv6Out::default(),
            egress: Egress::Direct,
            resumes: Resumes::default().told(events.clone()),
            limits: Limits::default(),
            brake: Brake::standard(monotonic),
            usage: Usage::in_memory(Arc::new(now_ms)),
            pairs: Arc::new(reverse::Pairs::in_memory()),
            names: Vec::new(),
            nets: None,
            http: Arc::default(),
            split: Arc::default(),
            meet: Meet::default(),
            signed: None,
            published: Arc::default(),
            caps: OnceLock::new(),
            stop: stop::Stop::default(),
            events,
        })
    }

    /// Whether the reverse road makes a pair at `/v1/pair`: `/health` says
    /// so, so that a node goes to a host that serves it.
    pub fn reverse_on(&self) -> bool {
        !matches!(self.mint, Mint::Nobody)
    }

    /// What the owner must hear at the start: the road mints for keys, and
    /// does not know its own names.
    pub fn unnamed(&self) -> Option<&'static str> {
        (self.mint.keyed() && self.names.is_empty()).then_some(
            "the mint for keys does not know the names of this relay: a relay in the middle could use the proof of \
             a key here",
        )
    }

    /// The caps of the daemon's budget, which `/relays.json` names; the
    /// first call alone sets them.
    pub fn set_caps(&self, caps: Caps) {
        let _ = self.caps.set(caps);
    }

    /// The caps that `/relays.json` names: 0 for no cap.
    pub fn caps(&self) -> Caps {
        self.caps.get().copied().unwrap_or_default()
    }

    /// A planned stop: each WebSocket of the road gets `1012 relay
    /// restarting` (`pod_relay_core::stop`); a reverse socket gets the
    /// frames that wait for it first; each session of the HTTP road ends
    /// with the same code, which the `410` of its next request tells.
    /// Whether each socket ended at its peer's answer, and each client of
    /// the HTTP road was told, within `limit`, the whole wait.
    pub async fn restart(&self, limit: Duration) -> bool {
        let (sockets, pairs, http, split) = tokio::join!(
            self.stop.run(limit),
            self.pairs.restart(limit),
            self.http.restart(limit),
            self.split.restart(limit),
        );
        sockets && pairs && http && split
    }

    /// Whether `token` is good for the forward road now, without spending a
    /// token of one session.
    pub fn token_ok(&self, token: &str) -> bool {
        let now = now_ms();
        token::verify(&self.forward, Scope::Forward, token, now).is_ok() || self.once.is_once(token, now)
    }

    /// Whether `token` is a token of the `forward` scope, good now: a link
    /// of the resumable layer takes no token of one session.
    pub fn forward_ok(&self, token: &str) -> bool {
        token::verify(&self.forward, Scope::Forward, token, now_ms()).is_ok()
    }

    /// Take `token` for one upgrade: a token of one session is spent here,
    /// whatever the end of the upgrade.
    pub fn take_token(&self, token: &str) -> bool {
        let now = now_ms();
        token::verify(&self.forward, Scope::Forward, token, now).is_ok() || self.once.take(token, now)
    }

    /// A line of the road.
    pub fn event(&self, line: &str) {
        self.events.event(Event::info(EVENT, line.to_string()));
    }

    /// A line of `words` for the connection `of`: its client, and its
    /// target where it has one.
    pub fn event_of(&self, of: &Of, words: &str) {
        self.event(&of.line(words));
    }

    /// The answer of a refusal of `of`'s request, and its line, `refused
    /// STATUS WHY client=... target=...`. `logged`, where the road keeps a
    /// cause that the client does not get, is said in place of the words.
    pub fn refused(&self, of: &Of, status: u16, why: &str, logged: Option<String>) -> Vec<u8> {
        self.refused_with(of, status, why, logged, &[])
    }

    /// [`Ssh::refused`] with the answer's own headers.
    pub fn refused_with(
        &self,
        of: &Of,
        status: u16,
        why: &str,
        logged: Option<String>,
        headers: &[(&str, &str)],
    ) -> Vec<u8> {
        self.say_refused(of, status, why, logged);
        refusal(status, why, headers)
    }

    /// The line of a refusal of `of`'s request, `refused STATUS WHY`, or
    /// `logged` where the road keeps a cause that the client does not get.
    pub fn say_refused(&self, of: &Of, status: u16, why: &str, logged: Option<String>) {
        match logged {
            Some(line) => self.event_of(of, &line),
            None => self.event_of(of, &format!("refused {status} {why}")),
        }
    }

    /// The client of a request from `from`, for its lines.
    pub fn client(from: Option<IpAddr>) -> Of {
        Of::client(from)
    }
}
