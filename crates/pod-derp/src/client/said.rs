//! What a search that found no node says: each server's own reason, and one
//! line with each reason once.

use std::time::Duration;

use pod_core::{Class, Failure, Stage};

use crate::link::OPEN_LIMIT;
use crate::servers::{Misses, Server, without_server};

/// The most reasons in the line of a failure. Each server's own reason is an
/// event ([`super::MISSED`]).
const REASONS: usize = 4;

/// Why a server did not give the node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Why {
    /// The server said that the node is not connected.
    NotHere,
    /// Nothing came for the whole limit of an `OPEN`. A public server says
    /// nothing of a node that it does not hold.
    Silent,
    /// The bound ended the wait for the node.
    Waiting,
    /// The bound ended the dial or the handshake.
    Dialing,
    /// No connection, or the connection or the link ended.
    Failed(String),
}

impl Why {
    /// The reason of `why`, without the name of `server`, so that servers
    /// with one cause make one group.
    pub fn failed(server: &Server, why: &str) -> Why {
        Why::Failed(unnamed(server, &without_server(server, why)))
    }

    pub fn text(&self) -> String {
        match self {
            Why::NotHere => "the node is not connected there (NOT_HERE)".into(),
            Why::Silent => format!("the node did not answer in {}", secs(OPEN_LIMIT)),
            Why::Waiting => "the node did not answer before the bound".into(),
            Why::Dialing => "no connection before the bound".into(),
            Why::Failed(why) => why.clone(),
        }
    }

    /// Whether the server took this client, so that the node is what is missing.
    pub fn asked(&self) -> bool {
        matches!(self, Why::NotHere | Why::Silent | Why::Waiting)
    }
}

/// `why` with "the server" for each name of `server`: its host alone, or with its
/// port. A longer name that holds the host stays, and so does a proxy on the same
/// host, by its other port or by the word before it.
fn unnamed(server: &Server, why: &str) -> String {
    if server.host.is_empty() {
        return why.to_owned();
    }
    let six = server.host.contains(':');
    let name = if six { format!("[{}]", server.host) } else { server.host.clone() };
    let port = format!(":{}", server.port);
    let of_a_name = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_');
    let (mut out, mut from) = (String::new(), 0);
    while let Some(at) = why[from..].find(&name).map(|at| from + at) {
        let (before, after) = (&why[..at], &why[at + name.len()..]);
        let longer = before.ends_with(|c: char| of_a_name(c) || matches!(c, '.' | '@'))
            || after.starts_with(of_a_name)
            || after.strip_prefix('.').is_some_and(|rest| rest.starts_with(of_a_name));
        let digits = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
        let own_port = after.strip_prefix(&port).filter(|rest| !digits(rest));
        let other_port = own_port.is_none() && after.strip_prefix(':').is_some_and(digits);
        let end = why.len() - own_port.unwrap_or(after).len();
        out.push_str(&why[from..at]);
        match longer || other_port || before.ends_with("proxy ") {
            true => out.push_str(&why[at..end]),
            false => out.push_str("the server"),
        }
        from = end;
    }
    out.push_str(&why[from..]);
    out
}

/// A duration for a line: `2 s`, or `0.5 s` when it is not whole.
fn secs(d: Duration) -> String {
    if d.subsec_nanos() == 0 { format!("{} s", d.as_secs()) } else { format!("{:.1} s", d.as_secs_f64()) }
}

/// The failure of a link that waited `bound` for another one of its dialer.
pub(super) fn busy(bound: Duration) -> Failure {
    let text = format!("the search of another link did not end in {}", secs(bound));
    Failure::new(Stage::Relay, Class::Timeout, text)
}

/// The failure of a search from `home` with its `misses`, which `bound` ended
/// or which asked each server. "it may be offline" is said only when a server
/// was there to be asked.
pub(super) fn failure(home: &Server, misses: &[(Server, Why)], bound: Option<Duration>) -> Failure {
    let mut reasons = Misses::default();
    for (server, why) in misses {
        reasons.add(server, why.text().into(), 0);
    }
    let within = bound.map(|d| format!(" in {}", secs(d))).unwrap_or_default();
    let asked = format!("asked {} DERP servers: {}", misses.len(), reasons.grouped_first(REASONS).join("; "));
    let absent = !misses.is_empty() && misses.iter().all(|(_, why)| *why == Why::NotHere);
    let text = if absent {
        format!("the node is not connected to its DERP server {home} or the others: it may be offline ({asked})")
    } else if misses.iter().any(|(_, why)| why.asked()) {
        format!("the node did not answer through {home} or the servers after it{within}: it may be offline ({asked})")
    } else {
        format!("no DERP server took a connection{within} ({asked})")
    };
    let class = match bound {
        Some(_) => Class::Timeout,
        None if absent => Class::NotFound,
        None => Class::Unavailable,
    };
    Failure::new(Stage::Relay, class, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Servers with one cause give one reason. The name of another host, and of a
    /// proxy on the host of the server, stays: it says who failed.
    #[test]
    fn a_reason_loses_the_name_of_its_server_alone() {
        for (server, why, want) in [
            ("d1.test", "d1.test: connection refused", "connection refused"),
            ("d1.test", "no address for d1.test", "no address for the server"),
            ("d1.test", "to d1.test:443: refused, d1.test.", "to the server: refused, the server."),
            ("d1.test", "GET https://d1.test/derp gave 502", "GET https://the server/derp gave 502"),
            ("d1.test", "the certificate is for d1.test.example", "the certificate is for d1.test.example"),
            (
                "d1.test",
                "the certificate is for old-d1.test, a.d1.test",
                "the certificate is for old-d1.test, a.d1.test",
            ),
            ("d1.test", "d1.test:4430 is closed", "d1.test:4430 is closed"),
            (
                "d1.test",
                "the proxy d1.test:3128 refused CONNECT d1.test:443: 403",
                "the proxy d1.test:3128 refused CONNECT the server: 403",
            ),
            ("d1.test", "the proxy http://d1.test:3128 is down", "the proxy http://d1.test:3128 is down"),
            ("d1.test", "the proxy d1.test does not answer", "the proxy d1.test does not answer"),
            ("d1.test:8443", "to d1.test:8443: refused", "to the server: refused"),
            ("127.0.0.1:3340", "to 127.0.0.1:3340 and 127.0.0.10", "to the server and 127.0.0.10"),
            ("d1.test", "é d1.testé d1.test", "é d1.testé the server"),
        ] {
            let server = Server::parse(server).unwrap();
            assert_eq!(Why::failed(&server, why), Why::Failed(want.into()), "{why:?}");
        }
        let six = Server { host: "::1".into(), port: 443 };
        assert_eq!(unnamed(&six, "to [::1]:443, [::1]:80"), "to the server, [::1]:80");
    }
}

#[test]
fn an_empty_host_leaves_the_reason_alone() {
    let server = Server { host: String::new(), port: 443 };
    assert_eq!(unnamed(&server, "no name"), "no name");
}
