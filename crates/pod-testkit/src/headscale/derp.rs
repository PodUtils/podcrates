//! Where the nodes of a stand-in tailnet find DERP: headscale's embedded
//! server, or one region of an outside DERP server alone, as a test bed of
//! a relay needs (T-3111). A node that a test starts with
//! [`ALWAYS_DERP`] sends each packet through its home region, so that the
//! region alone carries the pair.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};

/// The knob of `tailscaled` that keeps each packet on DERP: no direct path
/// is tried (`wgengine/magicsock/debugknobs.go` of Tailscale).
pub const ALWAYS_DERP: (&str, &str) = ("TS_DEBUG_ALWAYS_USE_DERP", "true");

/// The file of the DERP map in the directory of the run.
pub const MAP: &str = "derp.yaml";

/// Where the nodes find DERP.
#[derive(Clone, Debug, Default)]
pub enum Derp {
    /// headscale's embedded DERP server with its STUN server, region 999.
    #[default]
    Embedded,
    /// One region of an outside DERP server, and no other region.
    Region(Region),
}

/// One region of one DERP server.
#[derive(Clone, Debug)]
pub struct Region {
    /// The region id, as 900 of the operator's relay.
    pub id: u16,
    /// The short code that `tailscale ping` names: `via DERP(CODE)`.
    pub code: String,
    /// The name of the server, for TLS and for DNS.
    pub host: String,
    /// The address that the node dials in place of a DNS answer.
    pub ipv4: Option<Ipv4Addr>,
    /// The port of DERP over TLS.
    pub port: u16,
    /// The STUN port; `None` is no STUN (`-1`).
    pub stun: Option<u16>,
    /// PEM files that the nodes trust beside the CA of the run: the
    /// certificate of a server on the loopback, or the roots of the system
    /// for a server on the Internet.
    pub roots: Vec<PathBuf>,
}

/// The `derp:` block of headscale's configuration in `dir`: the embedded
/// server on `stun`, or the map of [`MAP`] alone.
pub fn block(dir: &Path, derp: &Derp, stun: u16, quoted: impl Fn(&Path) -> String) -> String {
    match derp {
        Derp::Embedded => format!(
            "derp:
  server:
    enabled: true
    region_id: 999
    region_code: pod
    region_name: pod-testkit stand-in
    verify_clients: true
    stun_listen_addr: 127.0.0.1:{stun}
    private_key_path: {key}
    automatically_add_embedded_derp_region: true
  urls: []
  paths: []
  auto_update_enabled: false
  update_frequency: 24h
",
            key = quoted(&dir.join("derp_server_private.key")),
        ),
        Derp::Region(_) => format!(
            "derp:
  server:
    enabled: false
  urls: []
  paths:
    - {map}
  auto_update_enabled: false
  update_frequency: 24h
",
            map = quoted(&dir.join(MAP)),
        ),
    }
}

/// The DERP map of `region` alone, in the YAML of `tailcfg.DERPMap` that
/// headscale reads (lower-case field names).
pub fn map(region: &Region) -> String {
    let Region { id, code, host, ipv4, port, stun, .. } = region;
    let ipv4 = ipv4.map(|a| format!("        ipv4: \"{a}\"\n")).unwrap_or_default();
    let stun = stun.map_or(-1, i32::from);
    format!(
        "regions:
  {id}:
    regionid: {id}
    regioncode: \"{code}\"
    regionname: \"{code} test bed\"
    nodes:
      - name: \"{id}a\"
        regionid: {id}
        hostname: \"{host}\"
{ipv4}        stunport: {stun}
        stunonly: false
        derpport: {port}
"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_has_the_one_region_with_its_pin_and_no_stun() {
        let region = Region {
            id: 900,
            code: "pod".into(),
            host: "derp.ts.test".into(),
            ipv4: Some(Ipv4Addr::LOCALHOST),
            port: 4443,
            stun: None,
            roots: Vec::new(),
        };
        let text = map(&region);
        for want in [
            "  900:\n",
            "    regioncode: \"pod\"\n",
            "        hostname: \"derp.ts.test\"\n",
            "        ipv4: \"127.0.0.1\"\n",
            "        stunport: -1\n",
            "        derpport: 4443\n",
        ] {
            assert!(text.contains(want), "{want:?} not in the map:\n{text}");
        }
        let open = Region { ipv4: None, stun: Some(3478), ..region };
        let text = map(&open);
        assert!(!text.contains("ipv4"), "{text}");
        assert!(text.contains("        stunport: 3478\n"), "{text}");
    }

    #[test]
    fn a_region_turns_off_the_embedded_server() {
        let quoted = |p: &Path| format!("'{}'", p.display());
        let region = Region {
            id: 900,
            code: "pod".into(),
            host: "a.test".into(),
            ipv4: None,
            port: 443,
            stun: None,
            roots: Vec::new(),
        };
        let text = block(Path::new("/run"), &Derp::Region(region), 1, quoted);
        assert!(text.contains("    enabled: false\n") && text.contains("    - '/run/derp.yaml'\n"), "{text}");
        let text = block(Path::new("/run"), &Derp::Embedded, 7, quoted);
        assert!(text.contains("stun_listen_addr: 127.0.0.1:7\n") && text.contains("region_id: 999"), "{text}");
    }
}
