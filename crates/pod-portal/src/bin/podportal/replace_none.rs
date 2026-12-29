//! The replacement of a server on a system with no pass of a listener: a new
//! server starts after the old one.

use std::net::{SocketAddr, TcpListener};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use pod_core::{Class, Failure, Stage};

/// How long an old server can serve again.
pub const STANDBY: Duration = Duration::from_secs(5);

/// The digest over the settings that decide who gets in.
pub type Entry = [u8; 32];

/// No server can take the listener.
pub struct Handing;

impl Handing {
    pub fn new(_listener: TcpListener, _entry: Entry, _old: Old) -> Arc<Handing> {
        Arc::new(Handing)
    }

    pub async fn gone(&self) -> Trial {
        std::future::pending().await
    }

    pub fn serves(&self) -> std::io::Result<()> {
        Ok(())
    }

    pub fn release(&self) {}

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

/// The old servers, which are never there.
#[derive(Default)]
pub struct Old(());

impl Old {
    pub fn is_empty(&self) -> bool {
        true
    }
}

/// A new server, which is never there.
pub struct Trial;

impl Trial {
    pub async fn died(self) -> Option<(TcpListener, Old)> {
        None
    }
}

/// What a status socket of this system gives: no listener comes from it.
#[allow(dead_code)]
pub enum Taken {
    Nobody,
    From(TcpListener, Old),
}

pub fn take(_status: &Path, _at: SocketAddr, _hangs: Option<Duration>) -> Result<Taken, Failure> {
    Err(Failure::new(Stage::Host, Class::Unsupported, "this system does not pass a listener between programs"))
}
