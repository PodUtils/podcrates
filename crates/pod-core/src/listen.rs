//! The address where a local server listens: a TCP address or a Unix
//! socket. A forward, a proxy and a bridge of a consumer read it from a
//! flag with one parser.

use std::net::SocketAddr;
use std::path::PathBuf;

use crate::failure::{Class, Failure, Stage};

/// Where a forward or a proxy listens: a TCP address, or a Unix socket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Listen {
    Tcp(SocketAddr),
    Unix(PathBuf),
}

fn usage(text: String) -> Failure {
    Failure::new(Stage::Host, Class::Usage, text)
}

impl Listen {
    /// `unix:PATH` (`unix:///tmp/x` is `/tmp/x`), `tcp://ADDR:PORT`,
    /// `tcp:ADDR:PORT` or `ADDR:PORT`. A bad form is `Usage`.
    pub fn parse(value: &str) -> Result<Listen, Failure> {
        if let Some(path) = value.strip_prefix("unix://").or_else(|| value.strip_prefix("unix:")) {
            if path.is_empty() {
                return Err(usage("unix: listen address has no path".into()));
            }
            let path = match path.starts_with('/') {
                true => format!("/{}", path.trim_start_matches('/')),
                false => path.to_string(),
            };
            return Ok(Listen::Unix(PathBuf::from(path)));
        }
        let rest = value.strip_prefix("tcp://").or_else(|| value.strip_prefix("tcp:")).unwrap_or(value);
        rest.parse()
            .map(Listen::Tcp)
            .map_err(|_| usage(format!("listen address {value:?} is not unix:/path or tcp://host:port")))
    }
}

impl std::fmt::Display for Listen {
    /// `unix:PATH` or `tcp://ADDR:PORT`, the form that [`Listen::parse`]
    /// reads.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Listen::Unix(path) => write!(f, "unix:{}", path.display()),
            Listen::Tcp(addr) => write!(f, "tcp://{addr}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_forms_of_a_listen_address() {
        assert_eq!(Listen::parse("unix:///tmp/x").unwrap(), Listen::Unix("/tmp/x".into()));
        assert_eq!(Listen::parse("unix:/run/x.sock").unwrap(), Listen::Unix("/run/x.sock".into()));
        assert_eq!(Listen::parse("unix:rel.sock").unwrap(), Listen::Unix("rel.sock".into()));
        assert_eq!(Listen::parse("tcp:127.0.0.1:1080").unwrap().to_string(), "tcp://127.0.0.1:1080");
        assert_eq!(Listen::parse("tcp://0.0.0.0:8080").unwrap(), Listen::Tcp("0.0.0.0:8080".parse().unwrap()));
        assert_eq!(Listen::parse("[::1]:9").unwrap(), Listen::Tcp("[::1]:9".parse().unwrap()));
        let unix = Listen::parse("unix:/run/x.sock").unwrap();
        assert_eq!(Listen::parse(&unix.to_string()).unwrap(), unix);
        for bad in ["unix:", "unix://", "5432", "tcp://host:1", "nothing", ""] {
            let e = Listen::parse(bad).unwrap_err();
            assert_eq!((e.stage, e.class), (Stage::Host, Class::Usage), "{bad}");
        }
    }
}
