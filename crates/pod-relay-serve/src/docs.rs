//! `/llms.txt` and `/llms-full.txt` of each name of the daemon: the text of
//! `pod_relay_core::docs` for the relay of the `Host` asked for, from the
//! facts that `pod-relay-core` holds and the roads that are on now. The
//! daemon writes no text of its own, so a middleware and a Worker say the
//! same for the same facts.

use pod_proxy::http::request::{Request, refusal};
use pod_relay_core::contract::facts;
use pod_relay_core::docs::{self, Files, Live};
use pod_relay_core::middleware::Relay;

use crate::Roads;
use crate::ssh::Mint;

/// The words of `404` where no relay of the daemon is on.
pub const NONE_ON: &str = "this middleware serves no relay";

/// The relays that `roads` serve now, in the order of [`Relay::ALL`].
pub fn on(roads: &Roads) -> Vec<Relay> {
    let derp = roads.derp.is_some();
    let served = [(Relay::Ssh, roads.ssh.is_some()), (Relay::Ts, derp), (Relay::Iroh, roads.iroh.is_some())];
    served.into_iter().filter_map(|(relay, on)| on.then_some(relay)).collect()
}

/// The two documents of the `Host` `asked` with `roads`; `None` where no
/// relay is on.
pub fn files(roads: &Roads, asked: Option<&str>) -> Option<Files> {
    with_site(roads, asked, docs::files)
}

/// `f` of the site of the `Host` `asked` and the live state of `roads`;
/// `None` where no relay is on.
fn with_site<T>(roads: &Roads, asked: Option<&str>, f: impl FnOnce(&docs::Site<'_>, &Live<'_>) -> T) -> Option<T> {
    let deployments = facts::own();
    let site = docs::site_on(&deployments, asked, &on(roads))?;
    let ssh = roads.ssh.as_deref();
    // The ssh road's mint gives the `forward` scope, and the `iroh` scope
    // at a name of the iroh relay where it holds that secret.
    let mints = ssh.is_some_and(|ssh| matches!(ssh.mint, Mint::Anyone));
    let mint = match site.relay {
        Relay::Ssh => mints,
        Relay::Iroh => mints && ssh.is_some_and(|ssh| !ssh.iroh.is_empty()),
        Relay::Ts => false,
    };
    let live = Live {
        plan: None,
        mint,
        reverse: site.relay == Relay::Ssh && ssh.is_some_and(|ssh| ssh.reverse_on()),
        stun_port: roads.stun_port,
        qad_port: roads.qad_port,
        server: Some(crate::SERVER),
        limits: ssh.map(crate::ssh::docs::in_force).unwrap_or_default(),
    };
    Some(f(&site, &live))
}

/// `/relays.json` of the ts or iroh relay of the `Host` of `head`
/// (`docs::relays_json`); `None` where the name is the ssh relay's, whose
/// shape the ssh road answers.
pub fn relays(roads: &Roads, head: &Request) -> Option<Vec<u8>> {
    match with_site(roads, head.header("host"), docs::relays_json) {
        None => Some(refusal(404, NONE_ON, &[])),
        Some(doc) => doc.map(|doc| crate::ssh::docs::json(&doc)),
    }
}

/// The words of `404` of `/derpmap.json` at a name of another relay.
pub const NO_DERP_MAP: &str = "/derpmap.json: the DERP map is the ts relay's, and this name serves another relay";

/// `/derpmap.json`: a `302` to the Worker's map for a name of the ts relay
/// (`docs::derp_map_url`), as the documents of each host link it.
pub fn derp_map(roads: &Roads, head: &Request) -> Vec<u8> {
    match with_site(roads, head.header("host"), |site, _| docs::derp_map_url(site)) {
        None => refusal(404, NONE_ON, &[]),
        Some(None) => refusal(404, NO_DERP_MAP, &[]),
        Some(Some(url)) => format!(
            "HTTP/1.1 302 Found\r\nLocation: {url}\r\nCache-Control: no-store\r\nContent-Length: 0\r\n\
             Connection: close\r\n\r\n"
        )
        .into_bytes(),
    }
}

/// The answer of `/llms.txt` or `/llms-full.txt` of `head`.
pub fn answer(roads: &Roads, head: &Request) -> Vec<u8> {
    let Some(files) = files(roads, head.header("host")) else { return refusal(404, NONE_ON, &[]) };
    let path = head.target.split(['?', '#']).next().unwrap_or_default();
    let body = if path == pod_relay_core::contract::ssh::path::LLMS { files.index } else { files.full };
    crate::ssh::docs::text(&body)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pod_relay_core::contract::ssh::{LIMITS, Limits};

    use super::*;
    use crate::ssh::reverse::queues::QUEUE;

    fn ssh(shape: impl FnOnce(&mut crate::ssh::Ssh)) -> Roads {
        let mut road = crate::ssh::Ssh::new(Vec::new(), Arc::new(pod_core::NoEvents)).unwrap();
        shape(&mut road);
        Roads { ssh: Some(Arc::new(road)), ..Roads::default() }
    }

    /// The text is the model's, for the relay of the name asked for, with
    /// the live state of the daemon.
    #[test]
    fn the_documents_are_the_model_s_for_the_name_asked_for() {
        let roads = ssh(|_| {});
        let got = files(&roads, Some("mw-lax-1.ssh.relay.ajam.dev")).expect("the ssh road is on");
        let all = facts::own();
        let site = docs::site(&all, Some("mw-lax-1.ssh.relay.ajam.dev")).unwrap();
        // The queue of the daemon, not the one of the contract.
        let limits = Limits { reverse_queue_bytes: QUEUE as u64, ..LIMITS };
        let live = Live { mint: true, reverse: true, server: Some(crate::SERVER), limits, ..Live::default() };
        assert_eq!(got, docs::files(&site, &live));
        assert!(got.full.contains(crate::SERVER), "the program that serves the host");
        assert!(got.full.contains("It has no cap of bytes."), "{}", got.full);
        let capped = files(&ssh(|road| road.limits.bytes = 8 << 20), Some("localhost:8443")).unwrap().full;
        assert!(capped.contains("or 8 MiB in the two directions together"), "the cap in force: {capped}");
        let none = ssh(|road| road.mint = Mint::Nobody);
        let quiet = files(&none, Some("localhost:8443")).unwrap();
        assert!(quiet.index.contains("This host mints no token"), "{}", quiet.index);
        assert!(quiet.index.contains("The reverse road is not on this host"), "{}", quiet.index);
    }

    #[test]
    fn with_no_relay_on_the_documents_are_404() {
        let text = |b: Vec<u8>| String::from_utf8(b).unwrap();
        let head = pod_core::http1::parse_request(b"GET /llms.txt HTTP/1.1\r\nHost: a.test\r\n\r\n").unwrap();
        assert!(text(answer(&Roads::default(), &head)).starts_with("HTTP/1.1 404 "));
        let full = text(answer(&ssh(|_| {}), &head));
        assert!(full.starts_with("HTTP/1.1 200 OK\r\n") && full.contains("# a.test documentation index"), "{full}");
    }
}
