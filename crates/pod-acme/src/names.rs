//! The DNS names of one certificate: one or more, each a name that
//! TLS-ALPN-01 can prove, kept in lower case and in order, so that one set
//! gives one key of the store in each order of the caller.

use std::fmt;

use sha2::Digest as _;

/// The longest key of the store before it is cut to a digest: a file name
/// has 255 bytes at most, and `.pem` follows the key.
const LONGEST_KEY: usize = 200;

/// The names of one certificate: not empty, each a DNS name, no two the
/// same, sorted.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Names(Vec<String>);

impl Names {
    /// The set of `names`. An empty list, a name that is not a DNS name, a
    /// wildcard name and a name given twice are refused, with the name.
    pub fn new<S: AsRef<str>>(names: &[S]) -> Result<Names, String> {
        if names.is_empty() {
            return Err("give one DNS name or more for the certificate".into());
        }
        let mut out: Vec<String> = Vec::with_capacity(names.len());
        for name in names {
            let name = name.as_ref().to_ascii_lowercase();
            dns_name(&name).map_err(|why| format!("{name:?}: {why}"))?;
            if out.contains(&name) {
                return Err(format!("{name:?} is given twice"));
            }
            out.push(name);
        }
        out.sort();
        Ok(Names(out))
    }

    /// The set of one name.
    pub fn one(name: &str) -> Result<Names, String> {
        Names::new(&[name])
    }

    /// The names, sorted.
    pub fn as_slice(&self) -> &[String] {
        &self.0
    }

    /// True when `name` is in the set, in any case.
    pub fn contains(&self, name: &str) -> bool {
        self.0.iter().any(|n| n.eq_ignore_ascii_case(name))
    }

    /// The names of the set that `found` does not hold: the names that a
    /// leaf of these names lacks.
    pub fn missing<'a>(&'a self, found: &[String]) -> Vec<&'a str> {
        self.0.iter().filter(|n| !found.iter().any(|f| f.eq_ignore_ascii_case(n))).map(String::as_str).collect()
    }

    /// The key of the set in the store, safe as a file name: the one name,
    /// or the names joined by `+`; past [`LONGEST_KEY`] bytes, the first
    /// name, the count of the others, and 16 hex digits of the SHA-256 of
    /// the joined names.
    pub fn key(&self) -> String {
        let joined = self.0.join("+");
        if joined.len() <= LONGEST_KEY {
            return joined;
        }
        let digest = sha2::Sha256::digest(joined.as_bytes());
        let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
        format!("{}+{}-{hex}", self.0[0], self.0.len() - 1)
    }
}

impl fmt::Display for Names {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.join(", "))
    }
}

/// A name that TLS-ALPN-01 can prove: DNS labels of letters, digits and
/// hyphens, two or more, no wildcard, not an address.
pub fn dns_name(name: &str) -> Result<(), &'static str> {
    if name.starts_with("*.") {
        return Err("TLS-ALPN-01 cannot prove a wildcard name");
    }
    let labels: Vec<&str> = name.split('.').collect();
    let label_ok = |l: &&str| {
        (1..=63).contains(&l.len())
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && !l.starts_with('-')
            && !l.ends_with('-')
    };
    if name.len() > 253 || labels.len() < 2 || !labels.iter().all(label_ok) {
        return Err("not a DNS name");
    }
    if labels.last().is_some_and(|l| l.bytes().all(|b| b.is_ascii_digit())) {
        return Err("an IP address is not a DNS name");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const THREE: [&str; 3] = ["mw-lax-1.ssh.relay.test", "MW-LAX-1.ts.relay.test", "mw-lax-1.iroh.relay.test"];

    #[test]
    fn a_set_is_sorted_and_lower_case_so_each_order_gives_one_key() {
        let a = Names::new(&THREE).unwrap();
        let b = Names::new(&[THREE[2], THREE[0], THREE[1]]).unwrap();
        assert_eq!(a, b);
        assert_eq!(a.as_slice(), ["mw-lax-1.iroh.relay.test", "mw-lax-1.ssh.relay.test", "mw-lax-1.ts.relay.test"]);
        assert_eq!(a.key(), "mw-lax-1.iroh.relay.test+mw-lax-1.ssh.relay.test+mw-lax-1.ts.relay.test");
        assert_eq!(a.to_string(), "mw-lax-1.iroh.relay.test, mw-lax-1.ssh.relay.test, mw-lax-1.ts.relay.test");
        assert_eq!(Names::one("relay.podssh.test").unwrap().key(), "relay.podssh.test", "one name: its own key");
        assert!(a.contains("MW-LAX-1.SSH.relay.test") && !a.contains("relay.test"));
    }

    #[test]
    fn an_empty_set_a_name_twice_a_wildcard_and_a_bad_name_are_refused_by_name() {
        assert_eq!(Names::new::<&str>(&[]).unwrap_err(), "give one DNS name or more for the certificate");
        let twice = Names::new(&["a.relay.test", "A.relay.test"]).unwrap_err();
        assert_eq!(twice, "\"a.relay.test\" is given twice");
        let wild = Names::new(&["a.relay.test", "*.relay.test"]).unwrap_err();
        assert_eq!(wild, "\"*.relay.test\": TLS-ALPN-01 cannot prove a wildcard name");
        assert_eq!(Names::one("../x").unwrap_err(), "\"../x\": not a DNS name");
        assert_eq!(Names::one("localhost").unwrap_err(), "\"localhost\": not a DNS name");
        assert_eq!(Names::one("10.0.0.1").unwrap_err(), "\"10.0.0.1\": an IP address is not a DNS name");
    }

    #[test]
    fn a_long_set_has_a_short_key_of_its_digest() {
        let names: Vec<String> = (0..20).map(|n| format!("host-{n:02}.relay.test")).collect();
        let key = Names::new(&names).unwrap().key();
        assert!(key.starts_with("host-00.relay.test+19-") && key.len() == "host-00.relay.test+19-".len() + 16, "{key}");
        let fewer = Names::new(&names[1..]).unwrap().key();
        assert_ne!(key, fewer);
    }

    #[test]
    fn the_names_that_a_leaf_lacks_are_said() {
        let set = Names::new(&THREE).unwrap();
        let found = vec!["mw-lax-1.ssh.relay.test".to_string(), "mw-lax-1.iroh.relay.test".to_string()];
        assert_eq!(set.missing(&found), ["mw-lax-1.ts.relay.test"]);
        assert!(set.missing(set.as_slice()).is_empty());
    }
}
