//! The way to a server on this host, for `ws://`: the credentials go there in
//! cleartext, so no resolver and no proxy has a word in it.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;

use pod_core::dial::BoxFuture;
use pod_core::{Class, Connected, Dial, Failure, Stage, Target};
use tokio::time::Instant;

/// The dialer of the caller, for the loopback alone.
pub(crate) struct Near(pub(crate) Arc<dyn Dial>);

/// The addresses of a name of the loopback. A resolver can send `x.localhost`,
/// or `localhost` itself, to another host.
const LOOPBACK: [IpAddr; 2] = [IpAddr::V4(Ipv4Addr::LOCALHOST), IpAddr::V6(Ipv6Addr::LOCALHOST)];

impl Near {
    async fn near(&self, target: &Target, deadline: Instant) -> Result<Connected, Failure> {
        let host = target.host();
        let one = host.trim_matches(['[', ']']).parse::<IpAddr>().ok();
        let addrs = one.map_or(LOOPBACK.to_vec(), |ip| vec![ip]);
        let mut last = None;
        for ip in addrs {
            let at = Target::Addr(SocketAddr::new(ip, target.port()));
            if !ip.is_loopback() || self.0.proxy_label(&at).is_some() {
                let words =
                    "ws:// goes to this host alone, with no proxy: exclude the loopback (NO_PROXY), or give wss://";
                return Err(Failure::new(Stage::Proxy, Class::Config, words));
            }
            match self.0.dial(&at, deadline).await {
                Ok(connected) => return Ok(connected),
                // The reason of the first address: the second one is a guess.
                Err(e) => last = last.or(Some(e)),
            }
        }
        Err(last.unwrap_or_else(|| Failure::new(Stage::Connect, Class::Unavailable, "no address of the loopback")))
    }
}

impl Dial for Near {
    fn label(&self) -> String {
        self.0.label()
    }

    fn dial<'a>(&'a self, target: &'a Target, deadline: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(self.near(target, deadline))
    }
}
