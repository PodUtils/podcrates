//! A dialer of `AF_VSOCK` streams (feature `vsock`): a port of a guest, of
//! the host or of this machine, as `vsock://CID:PORT` names it. The socket
//! of the kernel is non-blocking under the `AsyncFd` of tokio; the stream
//! reads, writes and closes its write half alone (`shutdown`), and splits
//! into two owned halves that share the descriptor.
//!
//! Linux alone has `AF_VSOCK`. On another target [`probe`] and [`connect`]
//! give a failure of the class `Unsupported`, and [`VsockStream`] has no
//! value. Each error is a [`Failure`] of the stage `Connect`.

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use pod_core::{Class, Failure, Stage};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(target_os = "linux"))]
mod other;

#[cfg(target_os = "linux")]
use linux as imp;
#[cfg(not(target_os = "linux"))]
use other as imp;

pub use imp::VsockStream;
#[cfg(target_os = "linux")]
pub use linux::{ReadHalf, WriteHalf};

/// The scheme of an address.
pub const SCHEME: &str = "vsock://";
/// The CID of the hypervisor.
pub const HYPERVISOR_CID: u32 = 0;
/// The CID of this machine, through the loopback transport
/// (`vsock_loopback`).
pub const LOCAL_CID: u32 = 1;
/// The CID of the host of a guest.
pub const HOST_CID: u32 = 2;
/// `VMADDR_CID_ANY` and `VMADDR_PORT_ANY`: a bind takes them, a connect
/// does not.
pub const ANY: u32 = u32::MAX;

/// The address of a vsock stream: a context id and a port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VsockAddr {
    pub cid: u32,
    pub port: u32,
}

impl VsockAddr {
    /// The address of `port` of `cid`.
    pub const fn new(cid: u32, port: u32) -> VsockAddr {
        VsockAddr { cid, port }
    }
}

impl fmt::Display for VsockAddr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{SCHEME}{}:{}", self.cid, self.port)
    }
}

fn usage(text: &str, why: &str) -> Failure {
    Failure::new(Stage::Connect, Class::Usage, format!("the vsock address {text:?}: {why}"))
}

/// A decimal number of the words: digits alone, no sign.
fn number(word: &str) -> Option<u32> {
    (!word.is_empty() && word.bytes().all(|b| b.is_ascii_digit())).then(|| word.parse().ok())?
}

impl FromStr for VsockAddr {
    type Err = Failure;

    /// `vsock://CID:PORT`, each a decimal number. `ANY` is refused for
    /// either: a connect needs one peer and one port.
    fn from_str(text: &str) -> Result<VsockAddr, Failure> {
        let rest = text.strip_prefix(SCHEME).ok_or_else(|| usage(text, "give vsock://CID:PORT"))?;
        let (cid, port) = rest.split_once(':').ok_or_else(|| usage(text, "give vsock://CID:PORT"))?;
        let cid = number(cid).ok_or_else(|| usage(text, "the CID is not a decimal number of 32 bits"))?;
        let port = number(port).ok_or_else(|| usage(text, "the port is not a decimal number of 32 bits"))?;
        if cid == ANY || port == ANY {
            return Err(usage(text, "4294967295 is the wildcard of a bind, not a peer"));
        }
        Ok(VsockAddr { cid, port })
    }
}

/// Whether this host can open a vsock socket: one socket made and closed.
/// The failure says why not: a kernel with no vsock, or a sandbox that
/// refuses the family, gives `Unsupported`.
pub fn probe() -> Result<(), Failure> {
    imp::probe()
}

/// A stream to `addr`, within `limit`. A connect that no peer answers ends
/// at `limit` with the class `Timeout`; the kernel can end it before, by
/// its own limit (2 s by default), also with `Timeout`. A port with no
/// listener gives `Unavailable`.
pub async fn connect(addr: VsockAddr, limit: Duration) -> Result<VsockStream, Failure> {
    imp::connect(addr, limit).await
}

#[cfg(test)]
mod tests;
