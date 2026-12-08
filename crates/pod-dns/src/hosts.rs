//! The addresses of a name in a hosts file (`/etc/hosts`): the source of a
//! [`crate::Resolver`] before the system resolver, so that a host with no
//! working resolver does not wait for the system on a name that the file
//! gives.

use std::io::Read;
use std::net::IpAddr;
use std::path::Path;

use crate::settings::key;

/// The most bytes of a hosts file that a lookup reads: the lines after it
/// are not read.
pub const HOSTS_MAX: u64 = 1024 * 1024;

/// The addresses of `host` in the text of a hosts file, in the order of the
/// file, each once: each line is an address and its names, `#` starts a
/// comment, and a name matches in any case and with no final dot. A line
/// whose first field is not an address is passed over, as libc does.
pub fn in_hosts(text: &str, host: &str) -> Vec<IpAddr> {
    let host = key(host);
    let mut found: Vec<IpAddr> = Vec::new();
    for line in text.lines() {
        let mut fields = line.split('#').next().unwrap_or("").split_whitespace();
        let Some(ip) = fields.next().and_then(|f| f.parse::<IpAddr>().ok()) else { continue };
        if fields.any(|name| key(name) == host) && !found.contains(&ip) {
            found.push(ip);
        }
    }
    found
}

/// The addresses of `host` in the file at `path`, at most [`HOSTS_MAX`]
/// bytes of it; none when the file cannot be read.
pub(crate) fn read(path: &Path, host: &str) -> Vec<IpAddr> {
    let mut bytes = Vec::new();
    let read = std::fs::File::open(path).and_then(|file| file.take(HOSTS_MAX).read_to_end(&mut bytes));
    if let Err(e) = read {
        tracing::debug!(path = %path.display(), error = %e, "the hosts file was not read");
        return Vec::new();
    }
    // A cut line at the bound is not a whole line.
    let text = String::from_utf8_lossy(&bytes);
    let text = match text.rfind('\n') {
        Some(end) if bytes.len() as u64 == HOSTS_MAX => &text[..end],
        _ => &text[..],
    };
    in_hosts(text, host)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ips(list: &[&str]) -> Vec<IpAddr> {
        list.iter().map(|s| s.parse().unwrap()).collect()
    }

    /// The lines of a hosts file: comments, aliases, both families, a name
    /// in other case and with a final dot, a bad line, and an address once.
    #[test]
    fn a_hosts_file_gives_each_address_of_a_name_once() {
        let text = "# the hosts\n127.0.0.1 localhost\n\n192.0.2.7\trelay.example  Relay-Alias # a comment\n\
                    not-an-ip relay.example\n2001:db8::7 RELAY.example.\n192.0.2.7 relay.example\n\
                    # 192.0.2.9 relay.example\n198.51.100.1 other.example relay.example.extra\n";
        assert_eq!(in_hosts(text, "relay.example"), ips(&["192.0.2.7", "2001:db8::7"]));
        assert_eq!(in_hosts(text, "relay-alias."), ips(&["192.0.2.7"]));
        assert_eq!(in_hosts(text, "localhost"), ips(&["127.0.0.1"]));
        assert!(in_hosts(text, "missing.example").is_empty());
        assert!(in_hosts("", "relay.example").is_empty());
    }

    /// A file that is not there gives nothing; a file past the bound gives
    /// the whole lines before it.
    #[test]
    fn a_missing_or_large_hosts_file_gives_what_it_can() {
        let dir = std::env::temp_dir().join(format!("pod-dns-hosts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(read(&dir.join("none"), "relay.example").is_empty());
        let path = dir.join("hosts");
        let mut text = String::from("192.0.2.7 relay.example\n");
        while (text.len() as u64) < HOSTS_MAX {
            text.push_str("192.0.2.8 filler.example\n");
        }
        text.push_str("192.0.2.9 late.example\n");
        std::fs::write(&path, &text).unwrap();
        assert_eq!(read(&path, "relay.example"), ips(&["192.0.2.7"]));
        assert!(read(&path, "late.example").is_empty(), "the lines past the bound are not read");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
