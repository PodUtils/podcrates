//! The policy of the targets with the host's resolver, its IPv6 route and
//! its proxy, and the dial of a target. A name is resolved on this host, and
//! each of its addresses is checked (`pod_relay_core::ssh::policy`), so that
//! a name that resolves into a private network is refused as its address
//! would be. The addresses that pass are dialed in order, directly or
//! through the host's proxy ([`super::egress`]), within the dial's limit in
//! all, and each socket sends at once (`TCP_NODELAY`): the road's writes
//! are frames that a reader waits for. Its unsent bytes are bounded, so that
//! a slow target ties no more of the host's memory than its share.

use std::net::{IpAddr, Ipv4Addr};

use pod_relay_core::ssh::policy::{Policy, Refused, shown};
use tokio::net::TcpStream;

use super::egress::{self, Egress, Missed, Plan};
use super::ipv6::NO_IPV6_ROUTE;
use super::{Ipv6Out, Ssh};

/// The bytes that a socket of the road may hold not yet sent.
pub const UNSENT: u32 = 128 * 1024;

/// What to dial for `host:port`, of `family` (4 or 6) where one is asked:
/// each address that the policy allows, less the IPv6 ones that this host
/// dials and cannot route; or the name as it came, for the proxy to
/// resolve, where nothing is checked ([`by_name`]). A name is resolved on
/// this host.
pub async fn plan(
    policy: &Policy,
    ipv6: &Ipv6Out,
    egress: &Egress,
    host: &str,
    port: u16,
    family: Option<u8>,
) -> Result<Plan, Refused> {
    if by_name(policy, host, family, egress) {
        policy.port_allowed(host, port)?;
        return Ok(Plan::Name(host.to_string(), port));
    }
    let unreachable = |why: &str| Refused::Unreachable(format!("cannot reach {}: {why}", shown(host, port)));
    // An IPv4 address with `?family=6`, on a host of no IPv6 route out: the
    // contract's 502, as the default relay answers it. Through a proxy, the
    // proxy's way out decides.
    let v4_literal = host.parse::<Ipv4Addr>().is_ok();
    if family == Some(6) && v4_literal && egress.proxy_for(host).is_none() && ipv6.out().0 == Some(false) {
        return Err(unreachable(NO_IPV6_ROUTE));
    }
    policy.port_allowed(host, port)?;
    let found = match Policy::literal(host, port) {
        Some(at) => Some(vec![at]),
        // The resolver's own words name its library, not the fault.
        None => tokio::net::lookup_host((host, port)).await.ok().map(Iterator::collect),
    };
    let checked = policy.checked(host, port, family, found)?;
    ipv6.keep(checked, |at| egress.direct(host, at)).map(Plan::Addresses).map_err(|why| unreachable(&why))
}

/// Whether the name goes to the proxy as it came: nothing of it is to
/// check, and a proxy can give no family.
pub fn by_name(policy: &Policy, host: &str, family: Option<u8>, egress: &Egress) -> bool {
    policy.private && family.is_none() && host.parse::<IpAddr>().is_err() && egress.proxy_for(host).is_some()
}

/// The target `host` by `plan`, within the dial's limit in all; `Err` holds
/// the client's words. The owner hears a proxy's fault, with where the
/// proxy is, on the road's line.
pub async fn target(host: &str, plan: &Plan, ssh: &Ssh) -> Result<TcpStream, String> {
    match egress::dial(host, plan, &ssh.egress, &ssh.ipv6, ssh.limits.connect).await {
        Ok((tcp, _)) => {
            bound(&tcp);
            Ok(tcp)
        }
        Err(Missed { said, line }) => {
            if let Some(line) = line {
                ssh.event(&format!("proxy: {line}"));
            }
            Err(said)
        }
    }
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
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn a_dialed_target_sends_at_once_and_a_closed_port_is_said_once() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        let addresses = Plan::Addresses(vec![at]);
        let limit = Duration::from_secs(5);
        let (tcp, leg) =
            egress::dial("127.0.0.1", &addresses, &Egress::Direct, &Ipv6Out::default(), limit).await.unwrap();
        bound(&tcp);
        assert!(tcp.nodelay().unwrap(), "TCP_NODELAY on the dialed target");
        assert_eq!((leg.dialed.as_str(), leg.family, leg.proxy), ("127.0.0.1", Some(4), None));
        drop(listener);
        let why = egress::dial("127.0.0.1", &addresses, &Egress::Direct, &Ipv6Out::default(), limit).await.unwrap_err();
        let target = at.to_string();
        assert_eq!(cannot_reach(&target, &why.said).matches(&target).count(), 1, "{why:?}");
    }

    /// The target once: a literal address's own words name it, and a name's
    /// dialed address is kept beside it.
    #[test]
    fn cannot_reach_names_the_target_once() {
        let said = "127.0.0.1:1: Connection refused (os error 111)";
        assert_eq!(cannot_reach("127.0.0.1:1", said), format!("cannot reach {said}"));
        let named = cannot_reach("a.example:22", "192.0.2.1:22: Connection refused");
        assert_eq!(named, "cannot reach a.example:22: 192.0.2.1:22: Connection refused");
        assert_eq!(cannot_reach("a.example:22", "no address"), "cannot reach a.example:22: no address");
    }

    #[tokio::test]
    async fn the_plan_checks_each_address_and_the_ipv6_route() {
        let private = Policy { private: true, ..Policy::default() };
        let (none, direct) = (Ipv6Out::none(), Egress::Direct);
        let at = plan(&private, &none, &direct, "127.0.0.1", 22, None).await.unwrap();
        assert_eq!(at, Plan::Addresses(vec!["127.0.0.1:22".parse().unwrap()]));
        let refused = plan(&Policy::default(), &none, &direct, "127.0.0.1", 22, None).await.unwrap_err();
        assert_eq!(refused.status(), 403);
        let six = plan(&private, &none, &direct, "192.0.2.1", 22, Some(6)).await.unwrap_err();
        assert_eq!((six.status(), six.answer().contains(NO_IPV6_ROUTE)), (502, true));
        let unrouted = plan(&private, &none, &direct, "2001:db8::7", 22, None).await.unwrap_err();
        assert_eq!(unrouted.answer(), format!("relay: cannot reach [2001:db8::7]:22: {NO_IPV6_ROUTE}"));
        let name = plan(&Policy::default(), &none, &direct, "no-such-name.invalid", 22, None).await.unwrap_err();
        assert!(name.logged().is_some_and(|line| line.contains("does not resolve")), "{name:?}");
    }
}
