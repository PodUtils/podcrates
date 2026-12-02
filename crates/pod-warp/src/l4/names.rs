//! The names of the flows of the L4 door (PodUtils/podnet#804): the door
//! refuses a name as `:authority`, so a name becomes its addresses first.
//! The questions go through the door itself, each to a resolver by its
//! address, so the host resolves no name.

use std::net::{IpAddr, SocketAddr};

use pod_core::{BoxFuture, Class, Connected, Dial, Failure, Stage, Target};
use tokio::io::DuplexStream;
use tokio::time::Instant;

use super::L4;
use crate::proxy::order;

/// The door as the way of the questions: it takes an address only, so a
/// question never needs the answer of another question.
struct Through<'a>(&'a L4);

impl Dial for Through<'_> {
    fn label(&self) -> String {
        format!("the L4 door of WARP {} (its names)", self.0.door)
    }

    fn dial<'a>(&'a self, target: &'a Target, deadline: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(async move {
            let Target::Addr(addr) = *target else {
                let text = format!("a resolver of the L4 door takes an IP address, not {target}");
                return Err(Failure::new(Stage::Dns, Class::Usage, text));
            };
            let pipe = tokio::time::timeout_at(deadline, self.0.open_addr(addr)).await.map_err(|_| {
                let text = format!("CONNECT {addr} through the L4 door {}: no answer in time", self.0.door);
                Failure::new(Stage::Warp, Class::Timeout, text)
            })??;
            Ok(Connected::new(Box::new(pipe)))
        })
    }
}

/// A TCP flow to `host:port`: an IP literal as it is, else the addresses
/// of the name from the names of `door`, IPv4 first; the first that the door
/// takes carries the flow.
pub(super) async fn open_name(door: &L4, host: &str, port: u16) -> Result<DuplexStream, Failure> {
    let bare = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host);
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return door.open_addr(SocketAddr::new(ip, port)).await;
    }
    let Some(names) = &door.names else {
        let text = format!("the L4 door takes an IP address, not the name {host}, and it has no resolver of names");
        return Err(Failure::new(Stage::Warp, Class::Usage, text));
    };
    let addresses = names.resolve_all(&Through(door), host).await?;
    let mut last = None;
    for ip in order(addresses) {
        match door.open_addr(SocketAddr::new(ip, port)).await {
            Ok(pipe) => return Ok(pipe),
            Err(failure) => last = Some(failure),
        }
    }
    Err(last.unwrap_or_else(|| {
        Failure::new(Stage::Dns, Class::NotFound, format!("no address for {host} through the L4 door"))
    }))
}
