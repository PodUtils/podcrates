//! `podrelay docs HOST`: the documents of the relay of a host, as
//! `pod_relay_core::docs` makes them for the daemon's `/llms.txt` and
//! `/llms-full.txt`.

use pod_relay_core::contract::facts;
use pod_relay_core::docs::{self, Live};
use pod_relay_core::middleware::Relay;

/// The index of `host`, or its whole document when `full`. A name of the
/// facts gets its own relay; a name that is not there gets the relay that
/// one of its labels names, else the ssh relay. The live state is the one
/// that the contract gives to a host of that kind.
pub fn text(host: &str, full: bool) -> Result<String, String> {
    let deployments = facts::own();
    let asked = Some(host);
    let site = docs::site(&deployments, asked)
        .or_else(|| docs::site_on(&deployments, asked, &Relay::ALL))
        .ok_or_else(|| "the facts of this program hold no relay".to_string())?;
    let live = Live { server: Some(pod_relay_serve::SERVER), ..Live::of(site.kind, site.relay) };
    let files = docs::files(&site, &live);
    Ok(if full { files.full } else { files.index })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text is the model's for the host, with the live state of its
    /// kind, in both forms.
    #[test]
    fn the_text_equals_the_documents_of_the_model() {
        for host in ["mw-lax-1.ssh.relay.ajam.dev", "mw-1.iroh.example", "localhost:8443"] {
            let deployments = facts::own();
            let site = docs::site(&deployments, Some(host))
                .or_else(|| docs::site_on(&deployments, Some(host), &Relay::ALL))
                .unwrap();
            let live = Live { server: Some(pod_relay_serve::SERVER), ..Live::of(site.kind, site.relay) };
            let want = docs::files(&site, &live);
            assert_eq!(text(host, false).unwrap(), want.index, "{host}");
            assert_eq!(text(host, true).unwrap(), want.full, "{host}");
            assert!(want.index.contains(&host.to_ascii_lowercase()), "{host}");
        }
    }

    #[test]
    fn the_relay_of_a_name_follows_the_name() {
        let iroh = text("mw-1.iroh.example", false).unwrap();
        let ssh = text("mw-1.ssh.example", false).unwrap();
        assert_ne!(iroh, ssh);
    }
}
