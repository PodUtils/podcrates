//! The role's public routes as one table: each path family, its method, and
//! whether it is a document that a cover moves to the local socket. The
//! router reads this table before it matches a handler, so a path that is
//! not in it reaches no handler and gets the site's 404 (or the role's,
//! without a cover). The test below is the allow-list: a route added here,
//! or a handler that the table does not name, changes the list and fails
//! until the list is reviewed. A new handler without an entry is
//! unreachable, which is the fail-closed half of the same rule.
//!
//! The roads that a role serves only when its owner turns them on (DERP,
//! iroh) are a [`Served`] that the caller gives, not a global.

/// The path of each road and document of the role: the contract's
/// (`contract::ssh::path`), and the role's own roads beside it.
pub mod path {
    pub use crate::contract::ssh::path::{HEALTH, LLMS, LLMS_FULL, MINT, PAIR, RELAYS, TRACE};
    /// The probes of a stream: what a path does to it.
    pub const PROBES: [&str; 2] = [crate::ssh::probe::DRIP, crate::ssh::probe::ANYTHING];
    /// The application-layer credential of a cover name.
    pub const DELEGATE: &str = "/v1/delegate";
    /// The forward road as a WebSocket.
    pub const CONNECT: &str = "/connect/";
    /// The Split-HTTP forward transport (`/s/<sid>`).
    pub const SPLIT_HTTP: &str = "/s/";
    /// The HTTP road, and the paths of its sessions that need a token.
    pub const HTTP_ROAD: &str = "/v1/http/";
    pub const HTTP_OPEN: &str = "/v1/http/open/";
    /// The requests of an open session, by its key.
    pub const HTTP_SESSION: &str = "/v1/http/s/";
    pub const HTTP_ONE: &str = "/v1/http/one/";
    pub const HTTP_OPEN_LAYER: &str = "/v1/http/open-layer/";
    pub const HTTP_ONE_LAYER: &str = "/v1/http/one-layer/";
    /// The forward road in the resumable layer.
    pub const LAYER: &str = "/v1/layer/";
    /// The meeting point of the pairing by a short code.
    pub const MAILBOX: &str = "/v1/mailbox";
    /// A leg for a member of a net, by the node's key.
    pub const LEG: &str = "/v1/leg/";
    /// The nets that a public relay keeps: the owner's id, then the ask.
    pub const NET: &str = "/v1/net/";
    /// The token of an owner of labelled pairs, and its requests: the list
    /// of its labels, of the pairs of one, and the end of one.
    pub const OWNER: &str = "/v1/owner";
    pub const LABELS: &str = "/v1/labels";
    /// The reverse road: the prefixes of its sockets and requests.
    pub const REVERSE: [&str; 6] =
        ["/v1/node/", "/v1/connect/", "/v1/status/", "/v1/stop/", "/v1/renew/", "/v1/rotate/"];
    pub const HALTING: [&str; 2] = ["/v1/halt/", "/v1/resume/"];
    /// DERP and its two probes.
    pub use crate::contract::ts::path::DERP;
    pub const DERP_PROBES: [&str; 2] = [crate::contract::ts::path::PROBE, crate::contract::ts::path::LATENCY_CHECK];
    /// iroh's relay, its ping, and the captive-portal probe of iroh and DERP.
    pub use crate::contract::iroh::path::{GENERATE_204 as NO_CONTENT, PING as IROH_PING, RELAY as IROH_RELAY};
}

/// The roads that the owner turned on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Served {
    /// DERP, where its owner named the keys.
    pub derp: bool,
    /// iroh's relay protocol.
    pub iroh: bool,
}

/// Whether `path` is a probe of a stream.
pub fn probe_serves(path: &str) -> bool {
    path::PROBES.contains(&path)
}

/// Whether `target`, its query cut off, is the HTTP road's.
pub fn http_road_serves(target: &str) -> bool {
    target.split('?').next().unwrap_or_default().starts_with(path::HTTP_ROAD)
}

pub fn layer_serves(path: &str) -> bool {
    path.starts_with(path::LAYER)
}

pub fn mailbox_serves(path: &str) -> bool {
    path == path::MAILBOX
}

pub fn leg_serves(path: &str) -> bool {
    path.starts_with(path::LEG)
}

/// Whether `path` is a request of a net.
pub fn net_serves(path: &str) -> bool {
    path.starts_with(path::NET)
}

/// Whether `path` is the reverse road's: the pair, a socket, a request of a
/// pair, a halt.
pub fn reverse_serves(path: &str) -> bool {
    path == path::PAIR || path::REVERSE.iter().chain(&path::HALTING).any(|p| path.starts_with(p))
}

/// Whether `path` is a request of an owner of labelled pairs.
pub fn labels_serves(path: &str) -> bool {
    path == path::OWNER || path.strip_prefix(path::LABELS).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// Whether `path` is DERP's, where the owner turned DERP on.
pub fn derp_serves(path: &str, served: Served) -> bool {
    served.derp && (path == path::DERP || path::DERP_PROBES.contains(&path))
}

/// Whether `path` is DERP's probe of latency.
pub fn derp_probe(path: &str) -> bool {
    path::DERP_PROBES.contains(&path)
}

/// Whether `path` is iroh's relay or ping, or the captive-portal probe of
/// iroh or DERP.
pub fn meet_serves(path: &str, served: Served) -> bool {
    (served.iroh && matches!(path, path::IROH_RELAY | path::IROH_PING))
        || ((served.iroh || served.derp) && path == path::NO_CONTENT)
}

/// How long a probe's kept connection waits for its next request: the idle
/// limit of derper's server, its read timeout of 30 s.
pub const KEPT_PROBE_IDLE_MS: u64 = 30_000;

/// Whether `path` is a probe of latency or of a captive portal: DERP's two
/// probes, `/generate_204` and iroh's `/ping`.
pub fn kept_probe_path(path: &str) -> bool {
    derp_probe(path) || matches!(path, path::NO_CONTENT | path::IROH_PING)
}

/// Whether the connection of a probe at `path` stays for the next request,
/// as derper keeps it: a GET or a HEAD of HTTP/1.1 with no body (`body`)
/// and no `close` in its `Connection` header (`connection`). The fork of
/// tailscale-rs measures DERP's latency with several GETs on one
/// connection, and fails the region at a close.
pub fn keeps_probe(path: &str, method: &str, minor: u8, connection: Option<&str>, body: bool) -> bool {
    let closes = connection.is_some_and(|c| c.split(',').any(|w| w.trim().eq_ignore_ascii_case("close")));
    kept_probe_path(path) && minor == 1 && matches!(method, "GET" | "HEAD") && !closes && !body
}

/// The answer of a probe that keeps its connection: `answer` with no
/// `Connection: close` in its head.
pub fn kept_answer(answer: &[u8]) -> Vec<u8> {
    const CLOSE: &[u8] = b"Connection: close\r\n";
    let head = answer.windows(4).position(|w| w == b"\r\n\r\n").map_or(answer.len(), |at| at + 4);
    let mut out = Vec::with_capacity(answer.len());
    let mut at = 0;
    while at < head {
        if answer[at..head].starts_with(CLOSE) && (at == 0 || answer[at - 1] == b'\n') {
            at += CLOSE.len();
            continue;
        }
        out.push(answer[at]);
        at += 1;
    }
    out.extend_from_slice(&answer[head..]);
    out
}

/// Where a request arrived: the public listener, or the owner's socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Public,
    Local,
}

/// Whether a route stays on the public listener, or moves to the local
/// socket under a cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    /// Served to anyone: the mint is the one such route.
    Open,
    /// Served to a client that proves a token or a key.
    Token,
    /// A document or a probe, which a cover moves to the local socket.
    Local,
}

/// The method a route takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Any,
}

/// What a route is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id {
    Mint,
    Health,
    Relays,
    Trace,
    Spec,
    /// The short `/llms.txt` beside the document.
    Llms,
    Probe,
    Delegate,
    HttpRoad,
    SplitHttp,
    Connect,
    Layer,
    Mailbox,
    Leg,
    Net,
    Labels,
    Reverse,
    Derp,
    Meet,
}

/// How a route recognizes its path.
#[derive(Clone, Copy, Debug)]
pub enum Pattern {
    Exact(&'static str),
    Prefix(&'static str),
    Fn(fn(&str) -> bool),
    /// A road that the owner turns on.
    Served(fn(&str, Served) -> bool),
}

impl Method {
    /// The method as a request line writes it; `Any` writes GET, which each
    /// row of that method always takes.
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Any => "GET",
        }
    }
}

impl Pattern {
    fn holds(self, path: &str, served: Served) -> bool {
        match self {
            Pattern::Exact(text) => path == text,
            Pattern::Prefix(text) => path.starts_with(text),
            Pattern::Fn(check) => check(path),
            Pattern::Served(check) => check(path, served),
        }
    }
}

/// One route of the role.
#[derive(Clone, Copy, Debug)]
pub struct Route {
    pub method: Method,
    pub id: Id,
    pub reach: Reach,
    matches: Pattern,
    /// A path that this row matches, for a test that sends one request to
    /// every row: a new row must state one, and the live test reaches it.
    pub example: &'static str,
}

/// The route of `path`, with no query, for `method`, with the roads of
/// `served`.
pub fn classify(method: &str, path: &str, served: Served) -> Option<&'static Route> {
    ROUTES.iter().find(|route| route.takes(method) && route.matches.holds(path, served))
}

impl Route {
    fn takes(&self, method: &str) -> bool {
        match self.method {
            Method::Get => method == "GET",
            Method::Post => method == "POST",
            Method::Any => true,
        }
    }
}

const fn row(method: Method, id: Id, reach: Reach, matches: Pattern, example: &'static str) -> Route {
    Route { method, id, reach, matches, example }
}

/// Every route of the role, and the reach of each. The test below holds this
/// list to the router: a route that is not here is not served, and a handler
/// added without its row fails the test.
pub const ROUTES: &[Route] = &[
    // The one public endpoint: a token of the forward road. Under a cover it
    // takes a POST with a body alone.
    row(Method::Any, Id::Mint, Reach::Open, Pattern::Exact(path::MINT), path::MINT),
    // The documents and the probes: moved to the local socket.
    row(Method::Get, Id::Health, Reach::Local, Pattern::Exact(path::HEALTH), path::HEALTH),
    row(Method::Get, Id::Relays, Reach::Local, Pattern::Exact(path::RELAYS), path::RELAYS),
    row(Method::Get, Id::Trace, Reach::Local, Pattern::Exact(path::TRACE), path::TRACE),
    row(Method::Get, Id::Spec, Reach::Local, Pattern::Exact(path::LLMS_FULL), path::LLMS_FULL),
    row(Method::Get, Id::Llms, Reach::Local, Pattern::Exact(path::LLMS), path::LLMS),
    row(Method::Any, Id::Probe, Reach::Local, Pattern::Fn(probe_serves), "/v1/probe/drip"),
    // The application-layer credential of a cover name: a token proves the
    // client before it is issued.
    row(Method::Any, Id::Delegate, Reach::Token, Pattern::Exact(path::DELEGATE), path::DELEGATE),
    // The roads of the contract, each with its token, its key or its pair.
    row(Method::Any, Id::HttpRoad, Reach::Token, Pattern::Fn(http_road_serves), "/v1/http/open/host/22"),
    row(
        Method::Any,
        Id::SplitHttp,
        Reach::Token,
        Pattern::Prefix(path::SPLIT_HTTP),
        "/s/0123456789abcdef0123456789abcdef",
    ),
    row(Method::Get, Id::Connect, Reach::Token, Pattern::Prefix(path::CONNECT), "/connect/host/22"),
    row(Method::Get, Id::Layer, Reach::Token, Pattern::Fn(layer_serves), "/v1/layer/host/22"),
    row(Method::Any, Id::Mailbox, Reach::Token, Pattern::Fn(mailbox_serves), path::MAILBOX),
    row(Method::Any, Id::Leg, Reach::Token, Pattern::Fn(leg_serves), "/v1/leg/p-1/0"),
    row(Method::Any, Id::Net, Reach::Token, Pattern::Fn(net_serves), "/v1/net/owner/get"),
    row(Method::Any, Id::Labels, Reach::Token, Pattern::Fn(labels_serves), path::LABELS),
    row(Method::Any, Id::Reverse, Reach::Token, Pattern::Fn(reverse_serves), path::PAIR),
    row(Method::Any, Id::Derp, Reach::Token, Pattern::Served(derp_serves), path::DERP),
    row(Method::Any, Id::Meet, Reach::Token, Pattern::Served(meet_serves), path::IROH_PING),
];

/// Whether `path` is a path of the role at all: a document, the forward
/// road, a path under `/v1/`, or a road of iroh or DERP that is on.
pub fn serves(path: &str, served: Served) -> bool {
    matches!(path, path::HEALTH | path::MINT | path::RELAYS | path::TRACE | path::LLMS_FULL | path::LLMS)
        || path.starts_with(path::CONNECT)
        || path.starts_with(path::SPLIT_HTTP)
        || path.starts_with("/v1/")
        || meet_serves(path, served)
}

#[cfg(test)]
#[path = "routes_tests.rs"]
mod tests;
