//! The DERP servers that a node may call home: Tailscale's fleet for
//! tailcat, which needs no account (`https://tailcat.dev/derpmap.json`: four
//! regions, one server each), then Tailscale's main fleet, which serves
//! Tailscale's own clients and let podssh in when it was tried (podssh's
//! ruling Q74, PodUtils/podssh@T-534) unless the caller keeps to tailcat's;
//! or the servers that the user names, a derper of the user's own. The home
//! is the first of the list whose probe answers through the caller's way
//! out, as the iroh road picks its home relay; a client tries the server of
//! the ticket first, then the others of the fleet, as a node whose home went
//! away calls the next one home.

use std::fmt;
use std::time::Duration;

pub use pod_proxy::Missed;
use pod_proxy::{Client, Cut};
use pod_services::relays::{Relay, in_order_of};
pub use pod_services::relays::{State, Table};
use pod_ws::Trust;
use tokio::time::Instant;

use crate::Names;

/// tailcat's DERP: the service `tailcat-derp` of `pod-services`.
fn tailcat_derp() -> &'static pod_services::Service {
    pod_services::get("tailcat-derp").expect("pod-services holds the service tailcat-derp")
}

/// The servers of tailcat's map, in the order of its regions: New York,
/// San Francisco, Frankfurt and Tokyo (the endpoints of the role `region`).
pub fn tailcat() -> Vec<&'static str> {
    tailcat_derp().endpoints_of("region").map(|e| e.host()).collect()
}

/// Tailscale's main fleet: the service `tailscale-derp` of `pod-services`.
fn main_derp() -> &'static pod_services::Service {
    pod_services::get("tailscale-derp").expect("pod-services holds the service tailscale-derp")
}

/// The servers of Tailscale's main fleet: the first of each region in the
/// order of the regions' ids, then the others in the same order, so that a
/// node in a cage probes one server of a region before the next region.
pub fn main_fleet() -> Vec<Server> {
    let all = main_derp().endpoints();
    let first = |e: &&pod_services::Endpoint| e.name().ends_with("-1");
    let ordered = all.iter().filter(first).chain(all.iter().filter(|e| !first(e)));
    ordered.map(|e| Server { host: e.host().to_ascii_lowercase(), port: e.port() }).collect()
}

/// Whether the main fleet follows tailcat's, by the value of the setting
/// that `names.main` names: unset, empty or yes, it does; no keeps
/// tailcat's four alone.
pub fn main_wanted(value: Option<&str>, names: &Names) -> Result<bool, String> {
    let Some(value) = value else { return Ok(true) };
    match value.trim().to_ascii_lowercase().as_str() {
        "" | "yes" | "on" | "true" | "1" => Ok(true),
        "no" | "off" | "false" | "0" => Ok(false),
        _ => Err(format!("{}={}: yes or no", names.main, pod_core::text::one_line(value))),
    }
}
/// derper's probe of latency (tailscale/tailscale:cmd/derper/derper.go): an
/// empty answer to a GET; the fact `probe-path`.
pub fn probe_path() -> &'static str {
    tailcat_derp().text("probe-path").expect("tailcat-derp of pod-services holds the fact probe-path")
}
/// The bound of each probe, its connection included.
pub const PROBE_LIMIT: Duration = Duration::from_secs(5);
/// The port of a server that names none.
pub const PORT: u16 = 443;

/// A DERP server: the name that its certificate holds, and its HTTPS port.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Server {
    pub host: String,
    pub port: u16,
}

impl Server {
    pub fn new(host: &str, port: u16) -> Result<Server, String> {
        pod_core::names::check_host(host)?;
        if port == 0 {
            return Err("port 0 is not a port".into());
        }
        Ok(Server { host: host.to_ascii_lowercase(), port })
    }

    /// `HOST` or `HOST:PORT`, also after `https://` and with a `/` after.
    pub fn parse(text: &str) -> Result<Server, String> {
        let word = text.trim();
        let word = word.strip_prefix("https://").unwrap_or(word);
        let word = word.strip_suffix('/').unwrap_or(word);
        let (host, port) = match word.rsplit_once(':') {
            Some((host, port)) => match port.parse::<u16>() {
                Ok(port) => (host, port),
                Err(_) => return Err(format!("{text:?}: {port:?} is not a port")),
            },
            None => (word, PORT),
        };
        Server::new(host, port).map_err(|why| format!("{text:?}: {why}"))
    }

    /// `HOST:PORT`, as a `Host` header names it.
    pub fn authority(&self) -> String {
        pod_proxy::authority(&self.host, self.port)
    }

    /// Whether this is a server of tailcat's fleet.
    pub fn in_fleet(&self) -> bool {
        self.port == PORT && tailcat().contains(&self.host.as_str())
    }

    /// The fleet that this server is of, in a line's words; `None` for a
    /// server of the user's own.
    pub fn fleet_name(&self) -> Option<&'static str> {
        if self.in_fleet() {
            Some(TAILCAT_FLEET)
        } else if main_fleet().contains(self) {
            Some(MAIN_FLEET)
        } else {
            None
        }
    }

    /// The words after this server in a line: its fleet, and for the main
    /// fleet what it is and how to keep to tailcat's.
    pub fn fleet_note(&self, names: &Names) -> String {
        match self.fleet_name() {
            Some(MAIN_FLEET) => format!(
                ", of {MAIN_FLEET}, which serves Tailscale's own clients and which {} tries after tailcat's four \
                 ({}=no keeps to those)",
                names.app, names.main
            ),
            Some(fleet) => format!(", of {fleet}"),
            None => String::new(),
        }
    }
}

impl fmt::Display for Server {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.port {
            PORT => f.write_str(&self.host),
            port => write!(f, "{}:{port}", self.host),
        }
    }
}

/// The words of tailcat's fleet in a line.
pub const TAILCAT_FLEET: &str = "Tailscale's tailcat fleet";
/// The words of the main fleet in a line.
pub const MAIN_FLEET: &str = "Tailscale's main fleet";

/// Tailscale's servers for tailcat.
pub fn tailcat_fleet() -> Vec<Server> {
    tailcat().into_iter().map(|host| Server { host: host.to_string(), port: PORT }).collect()
}

/// The fleet of the road: tailcat's four, then the main fleet when `main`.
pub fn fleet_with(main: bool) -> Vec<Server> {
    let mut servers = tailcat_fleet();
    if main {
        servers.extend(main_fleet());
    }
    servers
}

/// The operator's DERP relay for `podssh ts` (`ajam-ts-relay` of
/// `pod-services`): each `preferred` middleware, each `slow` one, then the
/// Worker, by the order of `pod_relay_core::middleware`. A middleware
/// with no state of a fact is out of the list: a stale middleware never
/// goes first.
pub fn operator() -> Vec<Server> {
    operator_with(&Table::default())
}

/// [`operator`], with the records of the caller's probes of the middlewares
/// over the states of the facts.
pub fn operator_with(probed: &Table) -> Vec<Server> {
    let service = pod_services::get("ajam-ts-relay").expect("pod-services holds the service ajam-ts-relay");
    let own = in_order_of(service, Relay::Ts, probed);
    own.iter().map(|e| Server { host: e.host().to_ascii_lowercase(), port: e.port() }).collect()
}

/// The servers that the user named (`HOST[:PORT][,...]`: a flag, else a
/// setting of the consumer that is not empty), else the fleet with the main
/// fleet as `main` says ([`main_wanted`]); and whether the user named them.
/// A value of `main` that is neither yes nor no is refused.
pub fn chosen(named: Option<&str>, main: Option<&str>, names: &Names) -> Result<(Vec<Server>, bool), String> {
    let Some(list) = named else {
        return Ok((fleet_with(main_wanted(main, names)?), false));
    };
    let servers = list.split(',').map(Server::parse).collect::<Result<Vec<_>, _>>()?;
    Ok((servers, true))
}

/// The servers that a client tries for a node whose home is `home`: it
/// first, then the rest of the fleet (with the main fleet when `main`) when
/// it is of the fleet, as the node calls the next one home when its own goes
/// away.
pub fn for_client(home: &Server, main: bool) -> Vec<Server> {
    for_client_in(home, &fleet_with(main))
}

/// [`for_client`] with the client's own list in place of the fleet:
/// `home` first, then the rest of `list` when `home` is of it, in the
/// list's order, which is the order in which a node of that list moves.
pub fn for_client_in(home: &Server, list: &[Server]) -> Vec<Server> {
    let mut servers = vec![home.clone()];
    if list.contains(home) {
        servers.extend(list.iter().filter(|server| *server != home).cloned());
    }
    servers
}

/// derper's probe at `server`, with `client` (the caller's way out, its TLS
/// and its user agent): how long its answer took, or why none came.
pub async fn probe(server: &Server, client: &Client, trust: &Trust) -> Result<Duration, String> {
    probe_kept(server, client, trust).await.map_err(|missed| missed.why)
}

/// [`probe`], with the cut of a failure beside its words (`Missed`), which a
/// doctor of the consumer reads; an answer of another status has none.
pub async fn probe_kept(server: &Server, client: &Client, trust: &Trust) -> Result<Duration, Missed> {
    probe_told(server, client, trust).await.map_err(|(missed, _)| missed)
}

/// [`probe_kept`], and whether the proxy itself failed.
async fn probe_told(server: &Server, client: &Client, trust: &Trust) -> Result<Duration, (Missed, bool)> {
    let started = Instant::now();
    let get = client.https_get(&server.host, server.port, probe_path(), 1024, trust, PROBE_LIMIT);
    let missed = |why: String, cut: Option<Cut>, at_proxy: bool| Err((Missed { why, cut }, at_proxy));
    match tokio::time::timeout(PROBE_LIMIT, get).await {
        Err(_) => missed(
            format!("{server} did not answer {} within {} s", probe_path(), PROBE_LIMIT.as_secs()),
            Some(Cut::TimedOut),
            false,
        ),
        Ok(Ok(answer)) if (200..300).contains(&answer.status) => Ok(started.elapsed()),
        Ok(Ok(answer)) => {
            missed(format!("{server} answered {} with HTTP {}", probe_path(), answer.status), None, false)
        }
        Ok(Err(failure)) => {
            let at_proxy = at_proxy(&failure);
            let e = pod_ws::client::request_error(failure, PROBE_LIMIT, &server.host, server.port);
            missed(format!("{server}: {e}"), e.cut(), at_proxy)
        }
    }
}

/// True when the proxy itself failed in `failure` (its connection, its
/// protocol, its command): each server through it fails the same way.
/// The chain of causes holds the dial: `pod_ws::ConnectError::Dial` gives
/// its `DialError` as its source.
pub fn at_proxy(failure: &pod_core::Failure) -> bool {
    pod_proxy::DialError::of_failure(failure).is_some_and(pod_proxy::DialError::at_proxy)
}

/// Why a server did not answer its probe: the words, and whether the proxy
/// itself failed, so that a search tries no other server through it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unanswered {
    pub why: String,
    pub at_proxy: bool,
}

/// Words alone: a probe that does not tell a failure of the proxy.
impl From<String> for Unanswered {
    fn from(why: String) -> Unanswered {
        Unanswered { why, at_proxy: false }
    }
}

impl fmt::Display for Unanswered {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.why)
    }
}

/// [`probe`] of owned values, for a search that probes one server after
/// another (`far::home`): whether it answered, and whether the proxy failed.
pub async fn answers(server: Server, client: Client, trust: Trust) -> Result<(), Unanswered> {
    probe_told(&server, &client, &trust)
        .await
        .map(|_| ())
        .map_err(|(missed, at_proxy)| Unanswered { why: missed.why, at_proxy })
}

/// The first of `servers` whose probe answers, in their order; and why the
/// ones before it did not, a cause once with its servers
/// ([`Misses::grouped`]). A failure of the proxy itself ends the search.
pub async fn home(servers: &[Server], client: &Client, trust: &Trust) -> (Option<Server>, Vec<String>) {
    let mut misses = Misses::default();
    for (at, server) in servers.iter().enumerate() {
        match answers(server.clone(), client.clone(), trust.clone()).await {
            Ok(()) => return (Some(server.clone()), misses.grouped()),
            Err(why) => {
                if misses.add(server, why, servers.len() - at - 1) {
                    break;
                }
            }
        }
    }
    (None, misses.grouped())
}

/// Why each server of a search was not the home: a cause with no name of
/// its server, and the notes that end a search.
#[derive(Debug, Default)]
pub struct Misses {
    causes: Vec<(Server, String)>,
    notes: Vec<String>,
}

impl Misses {
    /// The miss of `server`, `left` servers after it. True when the proxy
    /// itself failed: the search ends, with a note of the servers that it
    /// did not try.
    pub fn add(&mut self, server: &Server, why: Unanswered, left: usize) -> bool {
        self.causes.push((server.clone(), without_server(server, &why.why)));
        if why.at_proxy && left > 0 {
            self.note(format!("{left} other servers not tried: each one goes through the same proxy"));
        }
        why.at_proxy
    }

    /// A note after the causes.
    pub fn note(&mut self, text: String) {
        self.notes.push(text);
    }

    /// Each cause once, with its servers (`SERVER: CAUSE`, or
    /// `N servers (A, B, ...): CAUSE`), then the notes.
    pub fn grouped(&self) -> Vec<String> {
        let mut out = pod_proxy::grouped_texts(&self.causes, "servers");
        out.extend(self.notes.iter().cloned());
        out
    }

    /// [`Misses::grouped`] of the first `most` causes. The servers of the
    /// other causes are counted alone.
    pub(crate) fn grouped_first(&self, most: usize) -> Vec<String> {
        let mut told: Vec<&str> = Vec::new();
        for (_, why) in &self.causes {
            if !told.contains(&why.as_str()) {
                told.push(why);
            }
        }
        told.truncate(most);
        let (first, rest): (Vec<_>, Vec<_>) =
            self.causes.iter().cloned().partition(|(_, why)| told.contains(&why.as_str()));
        let mut out = pod_proxy::grouped_texts(&first, "servers");
        if !rest.is_empty() {
            out.push(format!("{} more for other reasons", rest.len()));
        }
        out.extend(self.notes.iter().cloned());
        out
    }
}

/// `why` with no leading name of `server`: the group names it.
pub(crate) fn without_server(server: &Server, why: &str) -> String {
    let name = server.to_string();
    match why.strip_prefix(&name) {
        Some(rest) => rest.strip_prefix(": ").or_else(|| rest.strip_prefix(' ')).unwrap_or(why).to_string(),
        None => why.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_is_read_with_or_without_its_port_and_scheme() {
        assert_eq!(Server::parse("tc301a.ipn.dev"), Ok(Server { host: "tc301a.ipn.dev".into(), port: 443 }));
        assert_eq!(Server::parse("https://DERP.example.org:8443/").unwrap().to_string(), "derp.example.org:8443");
        assert_eq!(Server::parse("127.0.0.1:3340").unwrap().authority(), "127.0.0.1:3340");
        assert!(Server::parse("derp.example.org:x").is_err());
        assert!(Server::parse("derp.example.org:0").is_err());
        assert!(Server::parse("bad host").is_err());
        assert!(Server::parse("").is_err());
    }

    #[test]
    fn the_fleet_is_tailcat_s_four_and_a_client_tries_its_ticket_s_server_first() {
        let fleet = tailcat_fleet();
        assert_eq!(fleet.len(), 4);
        assert!(fleet.iter().all(Server::in_fleet));
        assert_eq!(fleet_with(false), fleet, "PODSSH_DERP_MAIN=no keeps tailcat's four alone");
        let tokyo = Server::parse("tc304a.ipn.dev").unwrap();
        let order = for_client_in(&tokyo, &fleet);
        assert_eq!(order[0], tokyo);
        assert_eq!(order.len(), 4);
        let own = Server::parse("derp.example.org").unwrap();
        assert_eq!(for_client(&own, true), vec![own]);
    }

    #[test]
    fn the_main_fleet_follows_tailcat_s_one_server_of_each_region_first() {
        let main = main_fleet();
        let all = fleet_with(true);
        assert_eq!(all[..4], tailcat_fleet()[..], "tailcat's four first (Q74)");
        assert_eq!(all[4..], main[..]);
        assert!(main.len() > 28 && main.iter().all(|s| s.port == PORT && !s.in_fleet()));
        // The first of each region, in the order of the regions, then the rest.
        let regions = main_derp().endpoints().iter().filter(|e| e.name().ends_with("-1")).count();
        assert!(regions >= 20, "{regions} regions");
        let firsts: Vec<&str> = main[..regions].iter().map(|s| s.host.as_str()).collect();
        assert_eq!(firsts[0], main_derp().endpoint("nyc-1").unwrap().host(), "New York's first, region 1");
        let named = |name: &str| main_derp().endpoint(name).map(|e| e.host().to_string());
        assert_eq!(Some(main[regions].host.clone()), named("nyc-2"), "then the second of region 1");
        assert_eq!(main[1].fleet_name(), Some(MAIN_FLEET));
        assert_eq!(all[0].fleet_name(), Some(TAILCAT_FLEET));
        assert_eq!(Server::parse("derp.example.org").unwrap().fleet_name(), None);
        // A client of a home of the main fleet: it, then the rest in order.
        let order = for_client_in(&main[3], &all);
        assert_eq!((order[0].clone(), order[1].clone(), order.len()), (main[3].clone(), all[0].clone(), all.len()));
    }

    #[test]
    fn podssh_derp_main_is_yes_or_no() {
        let names = Names::podssh("podssh/1.0");
        for on in [None, Some(""), Some("yes"), Some("ON"), Some("1")] {
            assert_eq!(main_wanted(on, &names), Ok(true), "{on:?}");
        }
        for off in ["no", "Off", "false", "0"] {
            assert_eq!(main_wanted(Some(off), &names), Ok(false), "{off}");
        }
        assert!(main_wanted(Some("maybe"), &names).unwrap_err().starts_with("PODSSH_DERP_MAIN=maybe"));
    }

    #[test]
    fn a_client_s_own_list_follows_the_ticket_s_server_when_it_holds_that_server() {
        let list: Vec<Server> = ["a.example.org", "b.example.org:8443", "c.example.org"]
            .iter()
            .map(|s| Server::parse(s).unwrap())
            .collect();
        let shown = |servers: Vec<Server>| servers.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(shown(for_client_in(&list[1], &list)), ["b.example.org:8443", "a.example.org", "c.example.org"]);
        let other = Server::parse("d.example.org").unwrap();
        assert_eq!(for_client_in(&other, &list), vec![other], "a home of no list is tried alone");
    }

    #[test]
    fn a_failure_of_the_proxy_under_a_connect_error_of_pod_ws_is_at_the_proxy() {
        use pod_proxy::DialError;
        use pod_ws::ConnectError;
        let proxy = "http://proxy.example:3128".to_string();
        let unreachable = DialError::ProxyUnreachable { proxy: proxy.clone(), detail: "refused".into() };
        assert!(at_proxy(&ConnectError::Dial(unreachable.clone()).into()));
        assert!(at_proxy(&unreachable.into()));
        // A refusal of the target by the proxy is about that target alone.
        let refused = DialError::ProxyRefused {
            proxy,
            target: "derp.example.org:443".into(),
            status: 403,
            reason: "Forbidden".into(),
        };
        assert!(!at_proxy(&ConnectError::Dial(refused).into()));
        let connect =
            DialError::Connect { target: "derp.example.org:443".into(), detail: "reset".into(), cut: None, kind: None };
        assert!(!at_proxy(&ConnectError::Dial(connect).into()));
        assert!(!at_proxy(&pod_core::Failure::new(pod_core::Stage::Connect, pod_core::Class::Unavailable, "no cause")));
    }

    #[test]
    fn the_flag_names_the_servers_in_place_of_the_fleet() {
        let names = Names::default();
        let (servers, named) = chosen(Some("a.example.org,b.example.org:8443"), Some("maybe"), &names).unwrap();
        assert!(named);
        let shown: Vec<String> = servers.iter().map(ToString::to_string).collect();
        assert_eq!(shown, ["a.example.org", "b.example.org:8443"]);
        assert!(chosen(Some("a.example.org,,"), None, &names).is_err());
        // No servers named: the fleet, with or without the main fleet.
        assert_eq!(chosen(None, None, &names), Ok((fleet_with(true), false)));
        assert_eq!(chosen(None, Some("no"), &names), Ok((tailcat_fleet(), false)));
        assert!(chosen(None, Some("maybe"), &names).is_err());
    }
}
