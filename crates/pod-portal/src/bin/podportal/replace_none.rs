//! The replacement of a server on a system with no pass of a listener: a new
//! server starts after the old one.

use std::net::{SocketAddr, TcpListener};
use std::path::Path;
use std::sync::Arc;

use pod_core::{Class, Failure, Stage};

/// No server can take the listener.
pub struct Handing;

impl Handing {
    pub fn new(_listener: TcpListener) -> Arc<Handing> {
        Arc::new(Handing)
    }

    pub async fn gone(&self) {
        std::future::pending().await
    }

    pub fn close(&self) {}

    #[cfg(unix)]
    pub fn answer(self: &Arc<Handing>, _params: &serde_json::Value) -> pod_control::Outcome {
        Err(pod_control::Fault::unknown_method())
    }
}

/// The method of the status socket, which refuses each call.
#[cfg(unix)]
pub fn method() -> pod_control::Extra {
    pod_control::Extra::new("hand-over", pod_control::Tier::Operate, "This system does not pass a listener.")
}

/// The old server, which is never there.
pub struct Old;

impl Old {
    pub fn end(self) -> std::io::Result<()> {
        Ok(())
    }
}

pub fn take(_status: &Path, _at: SocketAddr) -> Result<Option<(TcpListener, Old)>, Failure> {
    Err(Failure::new(Stage::Host, Class::Unsupported, "this system does not pass a listener between programs"))
}
