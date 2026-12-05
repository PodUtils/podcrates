//! The authority of the address of a carrier: a host and a port.

/// The host and the port of `HOST[:PORT]` or `[V6][:PORT]`, with
/// `default` when the text gives no port. A V6 address with no brackets,
/// an empty host and a port that is no number give none.
pub(crate) fn host_port(authority: &str, default: u16) -> Option<(String, u16)> {
    if let Some(rest) = authority.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        let port = match tail.strip_prefix(':') {
            Some(p) => p.parse().ok()?,
            None if tail.is_empty() => default,
            None => return None,
        };
        return (!host.is_empty()).then(|| (host.to_string(), port));
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, port.parse().ok()?),
        None => (authority, default),
    };
    (!host.is_empty() && !host.contains(':')).then(|| (host.to_string(), port))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_authority_gives_its_host_and_its_port() {
        let rows: &[(&str, Option<(&str, u16)>)] = &[
            ("h.example", Some(("h.example", 7))),
            ("h.example:9", Some(("h.example", 9))),
            ("127.0.0.1:9", Some(("127.0.0.1", 9))),
            ("[::1]", Some(("::1", 7))),
            ("[::1]:9", Some(("::1", 9))),
            ("::1", None),
            ("[::1]x", None),
            ("[::1", None),
            ("[]:9", None),
            (":9", None),
            ("", None),
            ("h:x", None),
            ("h:70000", None),
        ];
        for (text, want) in rows {
            let got = host_port(text, 7);
            assert_eq!(got.as_ref().map(|(h, p)| (h.as_str(), *p)), *want, "{text:?}");
        }
    }
}
