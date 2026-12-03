//! The check of each address before the connect ([`crate::Dialer::with_screen`]):
//! a name that resolves to a denied address (the loopback, a private or
//! link-local net, a form of one inside an IPv6 address) must not reach
//! it. The caller gives the rules; this module applies them to each
//! address of each answer, not to the first alone.
//!
//! The direct path and `socks5://` resolve on this host, and each address
//! that they would connect to is checked; an address that the caller gives
//! as the target is checked on each path. A name through an HTTP or HTTPS
//! proxy, or through `socks5h://`, goes to the proxy, which resolves it:
//! this host sees no address, and the proxy's rules hold. The proxy's own
//! host is not checked: a local proxy is the caller's choice.

use std::net::{IpAddr, SocketAddr};

use crate::error::DialError;
use crate::race::group_texts;

/// The caller's rules of the addresses that a dial may connect to.
pub trait Screen: Send + Sync {
    /// The rule that denies `ip` (`fixed:loopback`), or `None` when the dial
    /// may connect to it.
    fn check(&self, ip: IpAddr) -> Option<String>;
}

impl<F: Fn(IpAddr) -> Option<String> + Send + Sync> Screen for F {
    fn check(&self, ip: IpAddr) -> Option<String> {
        self(ip)
    }
}

/// The deny list of `pod-core` is a check: `with_screen(Arc::new(DenyList::fixed()))`.
impl Screen for pod_core::deny::DenyList {
    fn check(&self, ip: IpAddr) -> Option<String> {
        self.check_ip(ip).map(str::to_string)
    }
}

/// The rule that denies `ip`: the address as it is, then the IPv4 address
/// of an IPv4-mapped one, so that rules of IPv4 alone hold for that form.
pub(crate) fn rule(screen: &dyn Screen, ip: IpAddr) -> Option<String> {
    screen.check(ip).or_else(|| match ip.to_canonical() {
        canonical if canonical != ip => screen.check(canonical),
        _ => None,
    })
}

/// The addresses of `addrs` that `screen` allows, in their order; each one
/// that it denies goes to `denied` with its rule. With no screen, each is
/// allowed.
pub(crate) fn keep(
    screen: Option<&dyn Screen>,
    addrs: Vec<SocketAddr>,
    denied: &mut Vec<(IpAddr, String)>,
) -> Vec<SocketAddr> {
    let Some(screen) = screen else { return addrs };
    addrs
        .into_iter()
        .filter(|a| match rule(screen, a.ip()) {
            Some(why) => {
                denied.push((a.ip(), why));
                false
            }
            None => true,
        })
        .collect()
}

/// [`keep`] for one answer: the error of [`denied`] when `addrs` had
/// addresses and each one is denied.
pub(crate) fn allowed(
    screen: Option<&dyn Screen>,
    host: &str,
    addrs: Vec<SocketAddr>,
) -> Result<Vec<SocketAddr>, DialError> {
    let mut refused = Vec::new();
    let kept = keep(screen, addrs, &mut refused);
    if kept.is_empty() && !refused.is_empty() { Err(denied(host, &refused)) } else { Ok(kept) }
}

/// The refusal of `host`: each denied address with its rule.
pub(crate) fn denied(host: &str, refused: &[(IpAddr, String)]) -> DialError {
    DialError::Denied { host: host.to_string(), detail: group_texts(refused, "addresses") }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn loopback(ip: IpAddr) -> Option<String> {
        ip.is_loopback().then(|| "loopback".to_string())
    }

    #[test]
    fn screen_keeps_the_order_and_names_each_denied_address() {
        let a = |s: &str| s.parse::<SocketAddr>().unwrap();
        let mut refused = Vec::new();
        let addrs = vec![a("127.0.0.1:1"), a("192.0.2.1:1"), a("[::1]:1"), a("[::ffff:127.0.0.1]:1"), a("192.0.2.2:1")];
        let kept = keep(Some(&loopback), addrs, &mut refused);
        assert_eq!(kept, [a("192.0.2.1:1"), a("192.0.2.2:1")]);
        assert_eq!(refused.len(), 3);
        let e = allowed(Some(&loopback), "evil.test", vec![a("127.0.0.1:1"), a("[::1]:1")]).unwrap_err();
        assert_eq!(e.to_string(), "each address of evil.test is denied: 2 addresses (127.0.0.1, ::1): loopback");
        assert_eq!(allowed(None, "x", vec![a("127.0.0.1:1")]).unwrap(), [a("127.0.0.1:1")]);
        assert!(allowed(Some(&loopback), "x", Vec::new()).unwrap().is_empty());
    }

    #[test]
    fn screen_the_deny_list_of_pod_core_is_a_check() {
        use pod_core::deny::DenyList;
        let a = |s: &str| s.parse::<SocketAddr>().unwrap();
        let mut list = DenyList::fixed();
        let addrs = || vec![a("127.0.0.1:1"), a("[64:ff9b::808:808]:1"), a("[::ffff:8.8.8.8]:1"), a("8.8.8.8:1")];
        let mut refused = Vec::new();
        assert_eq!(keep(Some(&list), addrs(), &mut refused).len(), 3);
        assert_eq!(refused, [(a("127.0.0.1:1").ip(), "fixed:loopback".to_string())]);
        list.extend(&DenyList::embedded_v4());
        refused.clear();
        assert_eq!(keep(Some(&list), addrs(), &mut refused), [a("8.8.8.8:1")]);
        let rules: Vec<&str> = refused.iter().map(|(_, rule)| rule.as_str()).collect();
        assert_eq!(rules, ["fixed:loopback", "fixed:nat64", "fixed:mapped"]);
    }
}
