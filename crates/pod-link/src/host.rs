//! The probe of the host (PodUtils/podnet#950, ask 4): the steps that a
//! carrier needs and that [`Carrier::available`] does not try. `available`
//! makes sockets and binds no address, and it connects to no port: a host
//! that lets a dial through a proxy and no other connect (a rule that names
//! the port of the proxy) is available. A probe step does the call itself
//! and gives its errno, so a filter of system calls or a rule of the host
//! shows before the first dial.
//!
//! A connect step to the loopback is wrong on that host: a caller that
//! dials through a proxy on such a host calls `available` alone.

use std::fmt;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::time::Duration;

use crate::carrier::{Carrier, CarrierError, CarrierErrorKind, HOST_REFUSES};

/// The time limit of the connect step. A closed port on the loopback
/// answers at once.
const CONNECT_LIMIT: Duration = Duration::from_millis(500);

/// A closed port of the loopback is no port that a service holds, in the
/// usual case. A connect that finds a listener there is a pass too.
const CLOSED_PORT: u16 = 1;

/// One call that a carrier needs of the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Step {
    /// A bind of a TCP port 0 on the loopback: the listen of a carrier.
    TcpBind,
    /// A connect to a closed port of the loopback: the dial of a carrier.
    TcpConnect,
    /// A bind of a UDP port 0 on the loopback: the datagrams of a carrier.
    UdpBind,
}

impl Step {
    /// Each step.
    pub const ALL: [Step; 3] = [Step::TcpBind, Step::TcpConnect, Step::UdpBind];

    /// The words of the step, for a line of an error.
    pub fn words(self) -> &'static str {
        match self {
            Step::TcpBind => "a TCP bind on the loopback",
            Step::TcpConnect => "a TCP connect to the loopback",
            Step::UdpBind => "a UDP bind on the loopback",
        }
    }

    /// The call of the step. The error is the error of the system, with its
    /// errno.
    pub fn run(self) -> io::Result<()> {
        match self {
            Step::TcpBind => both(|ip| TcpListener::bind((ip, 0)).map(drop)),
            Step::UdpBind => both(|ip| UdpSocket::bind((ip, 0)).map(drop)),
            Step::TcpConnect => both(|ip| connect((ip, CLOSED_PORT).into())),
        }
    }
}

impl fmt::Display for Step {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.words())
    }
}

/// A connect to `addr`: a refused port and a listener both pass, because the
/// host let the call reach the network.
fn connect(addr: SocketAddr) -> io::Result<()> {
    match TcpStream::connect_timeout(&addr, CONNECT_LIMIT) {
        Err(e) if e.kind() == io::ErrorKind::ConnectionRefused => Ok(()),
        other => other.map(drop),
    }
}

/// `call` on 127.0.0.1, then on ::1. A host that has one family passes. When
/// both fail, the error that is a refusal of the host comes first: a family
/// that the host lacks is no cause.
fn both(mut call: impl FnMut(IpAddr) -> io::Result<()>) -> io::Result<()> {
    let Err(first) = call(Ipv4Addr::LOCALHOST.into()) else { return Ok(()) };
    match call(Ipv6Addr::LOCALHOST.into()) {
        Ok(()) => Ok(()),
        Err(second) if second.kind() == io::ErrorKind::PermissionDenied => Err(second),
        Err(_) => Err(first),
    }
}

/// Each step on this host, with its result. A caller reads the errno of a
/// failed step with [`io::Error::raw_os_error`].
pub fn probe_host() -> Vec<(Step, io::Result<()>)> {
    Step::ALL.into_iter().map(|step| (step, step.run())).collect()
}

/// The steps that a dial of `carrier` needs. The carriers over TCP connect
/// (a dial through a proxy connects to the proxy). The carriers over UDP make
/// the socket in `available` already, and the others make no socket.
pub fn dial_steps(carrier: &str) -> &'static [Step] {
    match carrier {
        "tcp" | "ws" | "h2" | "poll" | "s3" | "smtp" | "imap" | "irc" | "syncthing" => &[Step::TcpConnect],
        _ => &[],
    }
}

/// The error of `step` that failed with `e`: `Unavailable` (69), with the
/// source that keeps the errno. A refusal of the host has its words.
pub(crate) fn failed(carrier: &'static str, step: Step, e: io::Error) -> CarrierError {
    let denied = e.kind() == io::ErrorKind::PermissionDenied;
    let text = if denied { format!("{step}: {HOST_REFUSES}") } else { format!("{step}") };
    CarrierError::with_source(carrier, CarrierErrorKind::Unavailable, text, e)
}

/// `carrier.available()` and each step that its dial needs ([`dial_steps`]).
/// The first failure is the error: a step that the host refuses gives
/// `Unavailable` (69) that names the step and keeps the errno.
pub fn available_with_probe(carrier: &dyn Carrier) -> Result<(), CarrierError> {
    carrier.available()?;
    for &step in dial_steps(carrier.name()) {
        step.run().map_err(|e| failed(carrier.name(), step, e))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_steps_pass_on_a_host_with_a_loopback() {
        for (step, result) in probe_host() {
            if let Err(e) = result {
                // A host with no loopback family or a filter of the host.
                eprintln!("SKIP {step}: {e}");
            }
        }
    }

    #[test]
    fn a_refused_step_is_unavailable_and_keeps_its_errno() {
        for step in Step::ALL {
            let e = failed("tcp", step, io::Error::from_raw_os_error(denied_errno()));
            assert_eq!(e.kind, CarrierErrorKind::Unavailable, "{e}");
            assert_eq!(e.class().exit_code(), 69);
            let line = e.to_string();
            assert!(line.starts_with(&format!("the tcp carrier: {step}: this host refuses the socket: ")), "{line}");
            let source = std::error::Error::source(&e).and_then(|s| s.downcast_ref::<io::Error>());
            assert_eq!(source.and_then(io::Error::raw_os_error), Some(denied_errno()));
        }
    }

    #[test]
    fn a_family_that_the_host_lacks_hides_no_refusal() {
        let lacks = || io::Error::from(io::ErrorKind::AddrNotAvailable);
        let denied = || io::Error::from(io::ErrorKind::PermissionDenied);
        let kind = |first: io::Error, second: Option<io::Error>| {
            let mut calls = vec![Err(first)];
            calls.extend(second.map(Err));
            let mut calls = calls.into_iter();
            both(|_| calls.next().unwrap_or(Ok(()))).err().map(|e| e.kind())
        };
        assert_eq!(kind(lacks(), None), None);
        assert_eq!(kind(lacks(), Some(denied())), Some(io::ErrorKind::PermissionDenied));
        assert_eq!(kind(denied(), Some(lacks())), Some(io::ErrorKind::PermissionDenied));
    }

    #[test]
    fn the_carriers_over_tcp_connect_and_the_others_do_not() {
        assert_eq!(dial_steps("tcp"), &[Step::TcpConnect]);
        assert_eq!(dial_steps("imap"), &[Step::TcpConnect]);
        assert!(dial_steps("memory").is_empty() && dial_steps("udp").is_empty());
    }

    #[cfg(unix)]
    fn denied_errno() -> i32 {
        libc::EACCES
    }
    #[cfg(not(unix))]
    fn denied_errno() -> i32 {
        10013
    }
}
