//! What the road knows of its host's way out to IPv6, so that an IPv6
//! target that this host cannot route gets the road's `502` before the
//! upgrade, with why, not a session that closes with no word.
//!
//! Two sources, each probed at run time. The host's table of IPv6 routes,
//! read as a file where Linux gives one (`/proc/net/ipv6_route`), which
//! opens no socket; its parse is `pod_relay_core::ssh::ipv6`. Where no
//! table can be read, the road's own dials: a dial that met no route holds
//! for a minute, and one that connected says that a route exists. The
//! loopback is this host's own, and an IPv4 address written as IPv6 is
//! IPv4's.

use std::net::{Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use pod_relay_core::ssh::ipv6::{ANY_PUBLIC, Route, carries, out_of_host, routes};
use serde_json::{Value, json};

use super::egress::Egress;

/// The road's words for a target that its host has no route to, which the
/// client of `pod-relay` reads.
pub const NO_IPV6_ROUTE: &str = "this relay's host has no IPv6 route out";

/// The table of routes, on Linux.
const ROUTES: &str = "/proc/net/ipv6_route";
/// How long a reading of the table holds before it is read again: a route
/// that comes up is seen within it.
const ROUTES_HOLD: Duration = Duration::from_secs(30);
/// How long a dial that met no route holds, where no table says otherwise.
const UNROUTED_HOLD: Duration = Duration::from_secs(60);
/// `EAFNOSUPPORT` on Linux: a host with no IPv6 at all.
const EAFNOSUPPORT: i32 = 97;

/// What the road knows of IPv6 out of its host, shared by its sessions.
#[derive(Clone, Default)]
pub struct Ipv6Out(Arc<Known>);

#[derive(Default)]
struct Known {
    /// Given in place of the probes, as a host's table would read.
    given: Option<bool>,
    /// The file of the table, where not Linux's (a test's).
    file: Option<PathBuf>,
    /// The routes as last read, and when; `None` inside where this host has
    /// no table to read.
    table: Mutex<Option<(Instant, Option<Vec<Route>>)>>,
    /// When a dial last met no route.
    unrouted: Mutex<Option<Instant>>,
    /// Whether a dial to an IPv6 address out of this host connected.
    reached: AtomicBool,
}

impl std::fmt::Debug for Ipv6Out {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Ipv6Out").field(&self.0.given).finish()
    }
}

/// Whether `e`, of a dial, says that this host has no route to the
/// address, or no address of its family: not a refusal or a silence of the
/// target.
fn unrouted(e: &std::io::Error) -> bool {
    use std::io::ErrorKind::{AddrNotAvailable, NetworkDown, NetworkUnreachable};
    matches!(e.kind(), NetworkUnreachable | NetworkDown | AddrNotAvailable) || e.raw_os_error() == Some(EAFNOSUPPORT)
}

impl Ipv6Out {
    /// A host with no IPv6 route out, as its table would read, with no
    /// probe.
    pub fn none() -> Ipv6Out {
        Ipv6Out(Arc::new(Known { given: Some(false), ..Known::default() }))
    }

    /// A host with an IPv6 route out, with no probe.
    pub fn routed() -> Ipv6Out {
        Ipv6Out(Arc::new(Known { given: Some(true), ..Known::default() }))
    }

    /// The probes, with the table read from `file`: a test's, or one that
    /// does not exist, for a host with no table.
    pub fn reading(file: PathBuf) -> Ipv6Out {
        Ipv6Out(Arc::new(Known { file: Some(file), ..Known::default() }))
    }

    /// Whether this host routes `ip` out, and by what that is known; `None`
    /// where nothing tells. The table wins over a dial, as a dial meets one
    /// address alone.
    pub fn routes(&self, ip: Ipv6Addr) -> (Option<bool>, &'static str) {
        if ip.is_loopback() || ip.to_ipv4_mapped().is_some() {
            return (Some(true), "the loopback, or IPv4");
        }
        if let Some(given) = self.0.given {
            return (Some(given), "given");
        }
        if let Some(table) = self.table() {
            return (Some(carries(&table, ip)), "the routes of this host");
        }
        let unrouted = *self.0.unrouted.lock().unwrap_or_else(PoisonError::into_inner);
        if unrouted.is_some_and(|at| at.elapsed() < UNROUTED_HOLD) {
            return (Some(false), "a dial that met no route");
        }
        if self.0.reached.load(Ordering::Relaxed) {
            return (Some(true), "a dial that connected");
        }
        (None, "nothing before a dial")
    }

    /// Whether this host routes the public internet out over IPv6, and by
    /// what.
    pub fn out(&self) -> (Option<bool>, &'static str) {
        self.routes(ANY_PUBLIC)
    }

    /// `addresses` without the IPv6 ones that this host dials (`direct`)
    /// and cannot route, so that a name of both families keeps its IPv4
    /// ones; through a proxy, the proxy's way out decides. `Err` holds the
    /// words of the `502` when nothing is left.
    pub fn keep(
        &self,
        addresses: Vec<SocketAddr>,
        direct: impl Fn(&SocketAddr) -> bool,
    ) -> Result<Vec<SocketAddr>, String> {
        let lost = |a: &SocketAddr| out_of_host(a).is_some_and(|ip| direct(a) && self.routes(ip).0 == Some(false));
        let (out, kept): (Vec<SocketAddr>, Vec<SocketAddr>) = addresses.into_iter().partition(lost);
        if kept.is_empty() && !out.is_empty() {
            return Err(NO_IPV6_ROUTE.to_string());
        }
        Ok(kept)
    }

    /// A dial of `address` connected.
    pub fn reached(&self, address: &SocketAddr) {
        if out_of_host(address).is_some() {
            self.0.reached.store(true, Ordering::Relaxed);
        }
    }

    /// The client's words for a dial of `address` that failed with `e`; a
    /// fault that says no route out is kept, and named.
    pub fn missed(&self, address: &SocketAddr, e: &std::io::Error) -> String {
        if out_of_host(address).is_none() || !unrouted(e) {
            return format!("{address}: {e}");
        }
        *self.0.unrouted.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
        format!("{NO_IPV6_ROUTE} ({address}: {e})")
    }

    /// The road's word in a document: whether its host routes IPv6 out,
    /// `null` where nothing tells or where its proxy decides, and by what.
    pub fn doc(&self, egress: &Egress) -> Value {
        if egress.proxy_for(&ANY_PUBLIC.to_string()).is_some() {
            return json!({ "ipv6": null, "known_by": "the proxy of the relay's host decides" });
        }
        let (routed, how) = self.out();
        json!({ "ipv6": routed, "known_by": how })
    }

    /// The table of routes, read again once it is older than its hold.
    fn table(&self) -> Option<Vec<Route>> {
        let mut held = self.0.table.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, table)) = held.as_ref()
            && at.elapsed() < ROUTES_HOLD
        {
            return table.clone();
        }
        let file = self.0.file.as_deref().unwrap_or(std::path::Path::new(ROUTES));
        // A file of no route is no table: a host that hides it says nothing.
        let read = std::fs::read_to_string(file).ok().map(|text| routes(&text)).filter(|r| !r.is_empty());
        *held = Some((Instant::now(), read.clone()));
        read
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> SocketAddr {
        text.parse().unwrap()
    }

    #[test]
    fn a_table_of_a_default_route_routes_out_and_one_of_a_reject_route_does_not() {
        let dir = std::env::temp_dir().join(format!("pod-relay-serve-ipv6-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (up, reject) = (dir.join("up"), dir.join("reject"));
        let line = |flags: &str| {
            format!(
                "00000000000000000000000000000000 00 00000000000000000000000000000000 00 fe800000000000000000000000000001 00000400 00000001 00000000 {flags} eth0\n"
            )
        };
        std::fs::write(&up, line("00000003")).unwrap();
        std::fs::write(&reject, line("00200201")).unwrap();
        assert_eq!(Ipv6Out::reading(up).out(), (Some(true), "the routes of this host"));
        let none = Ipv6Out::reading(reject);
        assert_eq!(none.out().0, Some(false));
        let direct = |_: &SocketAddr| true;
        let kept = none.keep(vec![at("[2001:db8::7]:22"), at("192.0.2.1:22"), at("[::1]:22")], direct).unwrap();
        assert_eq!(kept, vec![at("192.0.2.1:22"), at("[::1]:22")], "IPv4 and the loopback stay");
        assert_eq!(none.keep(vec![at("[2001:db8::7]:22")], direct), Err(NO_IPV6_ROUTE.to_string()));
        let proxied = none.keep(vec![at("[2001:db8::7]:22")], |_: &SocketAddr| false);
        assert_eq!(proxied, Ok(vec![at("[2001:db8::7]:22")]), "the proxy's way out decides");
        assert_eq!(Ipv6Out::reading(dir.join("absent")).out(), (None, "nothing before a dial"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_dial_that_met_no_route_holds_and_names_it() {
        let probes = Ipv6Out::reading(PathBuf::from("/nonexistent/ipv6_route"));
        let e = std::io::Error::from(std::io::ErrorKind::NetworkUnreachable);
        let said = probes.missed(&at("[2001:db8::7]:22"), &e);
        assert!(said.starts_with(NO_IPV6_ROUTE), "{said}");
        assert_eq!(probes.out(), (Some(false), "a dial that met no route"));
        let refused = std::io::Error::from(std::io::ErrorKind::ConnectionRefused);
        assert!(!probes.missed(&at("192.0.2.1:22"), &refused).contains(NO_IPV6_ROUTE));
        assert_eq!(Ipv6Out::routed().out().0, Some(true));
    }
}
