//! The local side of a node of a pair (`pod_relay::reverse`): each session of an
//! operator is one connection to a target of this crate, with the check of its
//! owner. Put it in a `Layered` for sessions that outlive their links.

use std::time::Duration;

use pod_relay::reverse::{Handler, Opening, SessionId};
use tokio::net::TcpStream;

use crate::code::Code;
use crate::target::To;

/// Each session dials `to`, and reads its owner file again.
#[derive(Clone, Debug)]
pub struct Local {
    pub to: To,
    /// The one port that the owner file can name; none for the port that it has.
    pub port: Option<u16>,
    /// The bound on the checks and the dial.
    pub limit: Duration,
}

impl Local {
    /// A connection to the target.
    pub async fn dial(&self) -> Result<TcpStream, Code> {
        let tcp = self.to.dial(self.limit).await?;
        let port = tcp.peer_addr().map_err(|_| Code::Refused)?.port();
        // Another port than the one that the start named is another target.
        if self.port.is_some_and(|wanted| wanted != port) { Err(Code::OwnerChanged) } else { Ok(tcp) }
    }
}

impl Handler for Local {
    type Stream = TcpStream;

    /// The refusal that the operator reads has the code and its sentence, and
    /// names no path of this host.
    fn open(&self, _id: SessionId) -> Opening<TcpStream> {
        let local = self.clone();
        Box::pin(async move { local.dial().await.map_err(|code| format!("{code}: {}", code.sentence())) })
    }
}
