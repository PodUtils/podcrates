//! What else the TLS listener's port takes: `--sshd ADDR:PORT`, the owner's
//! sshd for a connection whose first four bytes are `SSH-`
//! (`pod_relay_serve::ssh::sshd`), and `--proxy-protocol RANGES`, the
//! owner's TCP balancers, whose PROXY header names the client
//! (`pod_relay_serve::ssh::proxy_header`). With no flag nothing changes.
//! ADDR is an address, never a name, so that each dial reaches the one sshd
//! that the first line named. The first line says that a shell is published
//! on the port, behind that sshd's own authentication, and whether the
//! host's proxy carries the dial.

use std::net::SocketAddr;

use pod_relay_core::ssh::proxy_header::Trusted;
use pod_relay_serve::ssh::Egress;

/// The sshd of `--sshd ADDR:PORT`: none without the flag; an address and a
/// port other than 0, else why not (64).
pub fn sshd_of(word: Option<&str>) -> Result<Option<SocketAddr>, String> {
    let Some(word) = word else { return Ok(None) };
    match word.parse::<SocketAddr>() {
        Ok(at) if at.port() != 0 => Ok(Some(at)),
        _ => Err(format!(
            "--sshd {word:?}: the address and the port of an sshd, such as 127.0.0.1:22 or [::1]:22, not a name"
        )),
    }
}

/// The words of the first line, after a comma: nothing without an sshd.
pub fn sshd_shown(sshd: Option<SocketAddr>, egress: &Egress) -> String {
    let Some(at) = sshd else { return String::new() };
    // The road's way out decides, as for each of its dials.
    let through = match egress.proxy_for(&at.ip().to_string()) {
        Some(_) => " through the host's proxy",
        None => "",
    };
    format!(
        ", SSH on this port to the sshd at {at}{through} (a shell for each client that reaches the port, behind \
         that sshd's own authentication)"
    )
}

/// The balancers of `--proxy-protocol RANGES`: none without the flag.
pub fn balancers_of(word: Option<&str>) -> Result<Trusted, String> {
    match word {
        None => Ok(Trusted::default()),
        Some(text) => Trusted::parse(text).map_err(|why| format!("--proxy-protocol: {why}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sshd_is_an_address_and_a_port_and_the_first_line_names_it() {
        assert_eq!(sshd_of(None), Ok(None));
        assert_eq!(sshd_of(Some("127.0.0.1:22")), Ok(Some(SocketAddr::from(([127, 0, 0, 1], 22)))));
        assert_eq!(sshd_of(Some("[::1]:2222")).map(|at| at.map(|a| a.port())), Ok(Some(2222)));
        for wrong in ["localhost:22", "127.0.0.1", "127.0.0.1:0", "22", "127.0.0.1:ssh", ""] {
            let refused = sshd_of(Some(wrong)).unwrap_err();
            assert!(refused.starts_with("--sshd ") && refused.contains("not a name"), "{refused:?}");
        }
        assert_eq!(sshd_shown(None, &Egress::Direct), "");
        let direct = sshd_shown(Some(SocketAddr::from(([127, 0, 0, 1], 22))), &Egress::Direct);
        assert!(direct.starts_with(", SSH on this port to the sshd at 127.0.0.1:22 (a shell for each"), "{direct}");
        assert!(direct.contains("behind that sshd's own authentication"), "{direct}");
        // Through a proxy that the host names, the loopback stays direct and
        // another address goes through it.
        let proxied = Egress::from_vars(|name| (name == "HTTPS_PROXY").then(|| "http://127.0.0.1:3128".to_string()));
        let proxied = proxied.unwrap();
        assert!(!sshd_shown(Some(SocketAddr::from(([127, 0, 0, 1], 22))), &proxied).contains("proxy"));
        let far = sshd_shown(Some(SocketAddr::from(([10, 0, 0, 5], 22))), &proxied);
        assert!(far.contains("10.0.0.5:22 through the host's proxy"), "{far}");
    }

    #[test]
    fn the_balancers_are_ranges_and_an_empty_flag_is_refused() {
        assert!(balancers_of(None).unwrap().is_empty());
        let trusted = balancers_of(Some("10.0.0.0/8,192.0.2.7")).unwrap();
        assert!(trusted.holds("10.1.2.3".parse().unwrap()) && trusted.holds("192.0.2.7".parse().unwrap()));
        assert!(!trusted.holds("192.0.2.8".parse().unwrap()));
        for wrong in ["", "10.0.0.5/8", "nope"] {
            let why = balancers_of(Some(wrong)).unwrap_err();
            assert!(why.starts_with("--proxy-protocol: "), "{wrong}: {why}");
        }
    }
}
