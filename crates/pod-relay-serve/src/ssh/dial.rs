//! The policy of the targets with the host's resolver and its IPv6 route,
//! and the dial of a target. A name is resolved on this host, and each of
//! its addresses is checked (`pod_relay_core::ssh::policy`), so that a name
//! that resolves into a private network is refused as its address would be.
//! The addresses that pass are dialed in order, within the dial's limit in
//! all, and each socket sends at once (`TCP_NODELAY`): the road's writes are
//! frames that a reader waits for. Its unsent bytes are bounded, so that a
//! slow target ties no more of the host's memory than its share.

use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use pod_relay_core::ssh::policy::{Policy, Refused, shown};
use tokio::net::TcpStream;
use tokio::time::Instant;

use super::Ipv6Out;
use super::ipv6::NO_IPV6_ROUTE;

/// The bytes that a socket of the road may hold not yet sent.
pub const UNSENT: u32 = 128 * 1024;

/// The addresses to dial for `host:port`, of `family` (4 or 6) where one is
/// asked: each that the policy allows, less the IPv6 ones that this host
/// cannot route. A name is resolved on this host.
pub async fn plan(
    policy: &Policy,
    ipv6: &Ipv6Out,
    host: &str,
    port: u16,
    family: Option<u8>,
) -> Result<Vec<SocketAddr>, Refused> {
    let unreachable = |why: &str| Refused::Unreachable(format!("cannot reach {}: {why}", shown(host, port)));
    // An IPv4 address with `?family=6`, on a host of no IPv6 route out: the
    // contract's 502, as the default relay answers it.
    if family == Some(6) && host.parse::<Ipv4Addr>().is_ok() && ipv6.out().0 == Some(false) {
        return Err(unreachable(NO_IPV6_ROUTE));
    }
    policy.port_allowed(host, port)?;
    let found = match Policy::literal(host, port) {
        Some(at) => Some(vec![at]),
        // The resolver's own words name its library, not the fault.
        None => tokio::net::lookup_host((host, port)).await.ok().map(Iterator::collect),
    };
    let checked = policy.checked(host, port, family, found)?;
    ipv6.keep(checked).map_err(|why| unreachable(&why))
}

/// The first of `addresses` that answers, in order, within `limit` in all;
/// `Err` holds the client's words.
pub async fn dial(addresses: &[SocketAddr], ipv6: &Ipv6Out, limit: Duration) -> Result<TcpStream, String> {
    let deadline = Instant::now() + limit;
    let attempt = async {
        let mut missed = "no address".to_string();
        for address in addresses {
            match TcpStream::connect(address).await {
                Ok(tcp) => {
                    ipv6.reached(address);
                    bound(&tcp);
                    return Ok(tcp);
                }
                Err(e) => missed = ipv6.missed(address, &e),
            }
        }
        Err(missed)
    };
    let late = format!("no answer within {}s", limit.as_secs());
    tokio::time::timeout_at(deadline, attempt).await.unwrap_or(Err(late))
}

/// Each frame at once, and the unsent bytes bounded; a system that refuses
/// either keeps its own rule.
pub fn bound(tcp: &TcpStream) {
    let _ = tcp.set_nodelay(true);
    let _ = pod_proxy::lowat::set(tcp, UNSENT);
}

/// `cannot reach TARGET: SAID`, with the target once: the words of a dial
/// of a literal address name it already.
pub fn cannot_reach(target: &str, said: &str) -> String {
    match said.strip_prefix(target).and_then(|rest| rest.strip_prefix(": ")) {
        Some(_) => format!("cannot reach {said}"),
        None => format!("cannot reach {target}: {said}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_dialed_target_sends_at_once_and_a_closed_port_is_said_once() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        let tcp = dial(&[at], &Ipv6Out::default(), Duration::from_secs(5)).await.unwrap();
        assert!(tcp.nodelay().unwrap(), "TCP_NODELAY on the dialed target");
        drop(listener);
        let why = dial(&[at], &Ipv6Out::default(), Duration::from_secs(5)).await.unwrap_err();
        let target = at.to_string();
        assert_eq!(cannot_reach(&target, &why).matches(&target).count(), 1, "{why}");
    }

    #[tokio::test]
    async fn the_plan_checks_each_address_and_the_ipv6_route() {
        let private = Policy { private: true, ..Policy::default() };
        let at = plan(&private, &Ipv6Out::none(), "127.0.0.1", 22, None).await.unwrap();
        assert_eq!(at, vec!["127.0.0.1:22".parse().unwrap()]);
        let refused = plan(&Policy::default(), &Ipv6Out::none(), "127.0.0.1", 22, None).await.unwrap_err();
        assert_eq!(refused.status(), 403);
        let six = plan(&private, &Ipv6Out::none(), "192.0.2.1", 22, Some(6)).await.unwrap_err();
        assert_eq!((six.status(), six.answer().contains(NO_IPV6_ROUTE)), (502, true));
        let unrouted = plan(&private, &Ipv6Out::none(), "2001:db8::7", 22, None).await.unwrap_err();
        assert_eq!(unrouted.answer(), format!("relay: cannot reach [2001:db8::7]:22: {NO_IPV6_ROUTE}"));
        let name = plan(&Policy::default(), &Ipv6Out::none(), "no-such-name.invalid", 22, None).await.unwrap_err();
        assert!(name.logged().is_some_and(|line| line.contains("does not resolve")), "{name:?}");
    }
}
