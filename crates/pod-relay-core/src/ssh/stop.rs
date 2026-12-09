//! The planned stop of the relay role ([`crate::stop`]): each WebSocket of
//! the role gets the Close `1012 relay restarting`. The forward road, the
//! resumable layer, the mailbox and the reverse road close their sockets so;
//! a reverse socket gets the frames that wait for it first, for
//! [`GRACE_MS`].

pub use crate::stop::{CODE, REASON, WAIT_MS};

/// How long a reverse socket's queued frames go out before its Close; past
/// it, the Close goes before them.
pub const GRACE_MS: u64 = 1_000;

// The grace is a part of the wait.
const _: () = assert!(GRACE_MS < WAIT_MS);
