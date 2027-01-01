//! The most memory that a server can hold, from the sizes of its buffers,
//! and the settings that keep it under a limit.

use crate::portal::Settings;
use crate::{carry, conn, layer, quiet};

const KIB: u64 = 1024;

/// The program with no connection: its code, its threads and its log. An
/// estimate.
const PROGRAM: u64 = 8 * KIB * KIB;

/// The copies of one message of a client: its buffer, which can grow to two
/// times the message, the message, and the fragments before it.
const COPIES: u64 = 4;

/// One connection that waits, ahead or for a slot: its session, its task and its
/// first bytes.
const WAITS: u64 = 20 * KIB;

/// The settings that keep a server under a limit: each one alone, with the
/// other one as it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fits {
    /// The most memory of the settings as they are, in bytes.
    pub most: u64,
    /// The most connections; none when one connection is too much.
    pub max_connections: Option<usize>,
    /// The largest message, in bytes, a whole count of KiB; none when no
    /// message is small enough.
    pub max_message: Option<usize>,
}

impl Settings {
    /// The parts that no setting of [`Fits`] changes: the program, the
    /// connections that wait ahead or for a slot, the clients that are read while their target takes no bytes, and the
    /// connections with no token.
    fn memory_fixed(&self) -> u64 {
        PROGRAM
            + quiet::MOST as u64
            + (self.max_ahead + self.queue_limit()) as u64 * WAITS
            + self.bounds.waiting as u64 * (conn::HEAD.bytes as u64 + 4 * KIB)
    }

    /// The most memory that the server can hold, in bytes, when each client
    /// sends its largest message at the same time. The buffers of the kernel
    /// come on top.
    pub fn memory_most(&self) -> u64 {
        self.memory_fixed() + self.sessions() * (self.buffers() + COPIES * self.max_message as u64)
    }

    /// The most connections at one time. As many sessions as the limit can be away,
    /// and their clients come back above it.
    fn sessions(&self) -> u64 {
        self.max_connections.max(1) as u64 * self.each()
    }

    /// The connections for each one of the limit.
    fn each(&self) -> u64 {
        if self.resume.is_zero() { 1 } else { 2 }
    }

    /// The buffers of one connection.
    fn buffers(&self) -> u64 {
        BUFFERS + if self.resume.is_zero() { 0 } else { KEPT }
    }

    /// What keeps the server under `limit` bytes, when it can hold more.
    pub fn memory_over(&self, limit: u64) -> Option<Fits> {
        let most = self.memory_most();
        if most <= limit {
            return None;
        }
        let room = limit.saturating_sub(self.memory_fixed());
        let connections = room / self.each() / (self.buffers() + COPIES * self.max_message as u64);
        let message = (room / self.sessions()).saturating_sub(self.buffers()) / COPIES / KIB * KIB;
        // Each value is under the one of the settings, which is a `usize`.
        let given = |value: u64| Some(value as usize).filter(|value| *value > 0);
        Some(Fits { most, max_connections: given(connections), max_message: given(message) })
    }
}

/// What one session keeps for its client with `--resume`: the bytes that the client
/// did not acknowledge, their copy while a resume sends them again, the bytes that the
/// target did not take, and the pipes of its WebSocket.
const KEPT: u64 = 2 * pod_session::replay::DEFAULT_CAPACITY as u64 + layer::HOLD as u64 + 2 * KIB * KIB;

/// The two buffers of one connection.
const BUFFERS: u64 = (carry::CHUNK + conn::READ) as u64;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Form, Target, Token};

    const MIB: u64 = KIB * KIB;

    fn settings() -> Settings {
        let token = Token::new("X-Lease", Form::Text, "a-made-up-token-of-a-test").unwrap();
        Settings::new(token, vec![Target::parse("vm=127.0.0.1:2022", false).unwrap()])
    }

    /// The numbers of the README.
    #[test]
    fn the_defaults_hold_160_mib_at_most() {
        let settings = settings();
        assert_eq!(settings.memory_most(), 138 * MIB + 8 * MIB + 12 * MIB + (64 + 32) * 20 * KIB);
        assert_eq!(settings.memory_over(settings.memory_most()), None);
        let small = Settings { max_message: 256 << 10, ..settings };
        assert_eq!(small.memory_over(64 * MIB), None);
    }

    /// A session that waits for its client keeps its bytes, and its client comes back
    /// to a full server.
    #[test]
    fn a_server_that_keeps_sessions_needs_more() {
        let settings = Settings { resume: std::time::Duration::from_secs(600), ..settings() };
        assert_eq!(settings.memory_most() - self::settings().memory_most(), 2 * 32 * 15 * MIB + 138 * MIB);
        let fits = settings.memory_over(512 * MIB).expect("it is over 512 MiB");
        assert_eq!((fits.max_connections, fits.max_message), (Some(12), None));
        let most = |max_connections| Settings { max_connections, ..settings.clone() }.memory_most();
        assert!(most(12) <= 512 * MIB && most(13) > 512 * MIB);
    }

    /// Each value that is given keeps under the limit, and the next one does
    /// not.
    #[test]
    fn the_values_that_fit_keep_under_the_limit() {
        let settings = settings();
        let fits = settings.memory_over(64 * MIB).expect("the defaults are over 64 MiB");
        assert_eq!((fits.max_connections, fits.max_message), (Some(9), Some(257 << 10)));
        let most = |max_connections: usize, max_message: usize| {
            Settings { max_connections, max_message, ..settings.clone() }.memory_most()
        };
        assert!(most(9, 1 << 20) <= 64 * MIB && most(10, 1 << 20) > 64 * MIB);
        assert!(most(32, 257 << 10) <= 64 * MIB && most(32, 258 << 10) > 64 * MIB);
        let tight = settings.memory_over(8 * MIB).unwrap();
        assert_eq!((tight.max_connections, tight.max_message), (None, None));
    }
}
