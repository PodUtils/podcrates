//! The check that the host gives TCP sockets, for the carriers that
//! `available` answers for (`tcp`, `ws`, `h2`, `poll`, `s3`, `imap`,
//! `smtp`).

use std::io;

use tokio::net::TcpSocket;

use crate::carrier::{CarrierError, CarrierErrorKind};

/// The code of "address family not supported" of the host.
#[cfg(unix)]
const NO_FAMILY: i32 = libc::EAFNOSUPPORT;
#[cfg(not(unix))]
const NO_FAMILY: i32 = 10047;

/// The host gives a TCP socket: IPv4 first, then IPv6. The probe binds no
/// address: a dial needs no bind, and a listen that cannot bind names its
/// own address ([`CarrierError::bind`], PodUtils/podnet#866). The error
/// names each family that failed.
pub(crate) fn tcp_available(carrier: &'static str) -> Result<(), CarrierError> {
    let Err(v4) = TcpSocket::new_v4() else { return Ok(()) };
    let Err(v6) = TcpSocket::new_v6() else { return Ok(()) };
    Err(CarrierError::new(
        carrier,
        CarrierErrorKind::Unavailable,
        format!("TCP sockets of the host: {}", both(&v4, &v6)),
    ))
}

/// The words of two failed sockets. A family that the host lacks is no
/// cause: the words say it is absent, so the error of the other family
/// stays.
fn both(v4: &io::Error, v6: &io::Error) -> String {
    format!("IPv4: {}; IPv6: {}", side(v4, "IPv4"), side(v6, "IPv6"))
}

fn side(e: &io::Error, family: &str) -> String {
    let absent = matches!(e.kind(), io::ErrorKind::Unsupported | io::ErrorKind::AddrNotAvailable)
        || e.raw_os_error() == Some(NO_FAMILY);
    if absent { format!("no {family} on this host") } else { pod_core::text::io_words(e) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn denied() -> io::Error {
        io::Error::from(io::ErrorKind::PermissionDenied)
    }

    fn no_family() -> io::Error {
        io::Error::from_raw_os_error(NO_FAMILY)
    }

    #[test]
    fn a_missing_family_never_hides_the_cause_of_the_other_bind() {
        let d = denied().to_string();
        let rows = [
            (denied(), no_family(), format!("IPv4: {d}; IPv6: no IPv6 on this host")),
            (no_family(), denied(), format!("IPv4: no IPv4 on this host; IPv6: {d}")),
            (denied(), denied(), format!("IPv4: {d}; IPv6: {d}")),
        ];
        for (v4, v6, want) in rows {
            assert_eq!(both(&v4, &v6), want);
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_words_of_the_system_show_no_code() {
        let v4 = io::Error::from_raw_os_error(libc::EACCES);
        let line = both(&v4, &no_family());
        assert!(!line.contains("os error"), "{line}");
        assert!(line.starts_with("IPv4: "), "{line}");
        assert!(line.ends_with("; IPv6: no IPv6 on this host"), "{line}");
    }

    /// The probe names no address: the address of a listen is the error
    /// of that listen (PodUtils/podnet#866).
    #[test]
    fn the_probe_of_a_listen_family_names_no_address() {
        if let Err(e) = tcp_available("test") {
            let line = e.to_string();
            assert!(line.contains("TCP sockets of the host: IPv4: "), "{line}");
            assert!(!line.contains("127.0.0.1") && !line.contains("::1"), "{line}");
        }
    }
}
