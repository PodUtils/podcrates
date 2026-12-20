//! The TCP probe configuration of [`super::Live`].

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use pod_core::{Class, Failure, Stage};

/// The TCP probe of the data path (PodUtils/podnet@T-068). A MASQUE session
/// can carry ICMP and UDP but no TCP; the pongs and the UDP replies keep it
/// alive. Each `every`, a task connects to `target` through the session.
/// After `misses` failures in a row, the data path is `tcp-dead`, and a new
/// session takes the new flows (the path of the relay budget).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Probe {
    pub target: SocketAddr,
    pub every: Duration,
    pub limit: Duration,
    pub misses: u32,
}

/// The default probe: TCP to 1.1.1.1:443 (the endpoint `trace` of
/// `cloudflare-dns`) each 30 s, 5 s each, 3 misses.
pub const DEFAULT_PROBE: Probe = Probe {
    target: SocketAddr::new(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), 443),
    every: Duration::from_secs(30),
    limit: Duration::from_secs(5),
    misses: 3,
};

/// The probe of `spec`: `IP:PORT` (the target, with the rest of
/// [`DEFAULT_PROBE`]) or `off` (no probe). Another text is `Usage`.
pub fn parse_probe(spec: &str) -> Result<Option<Probe>, Failure> {
    if spec == "off" {
        return Ok(None);
    }
    match spec.parse() {
        Ok(target) => Ok(Some(Probe { target, ..DEFAULT_PROBE })),
        Err(_) => Err(Failure::new(Stage::Warp, Class::Usage, format!("{spec:?} is no probe: give IP:PORT or off"))),
    }
}
