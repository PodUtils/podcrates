//! The record of a shell session that a reboot keeps.
//!
//! A reboot ends each process, so the record holds what starts the shell
//! again: its name, its working directory, the allowed variables of its
//! environment, the size of its pty, the last bytes that it wrote (the
//! replay), the last exit status, and the path of its agent socket. The
//! consumer starts a new shell in the directory with the variables and the
//! size, shows the replay to the next client, and makes the agent socket
//! again at the path. The old process does not come back.
//!
//! The record is a JSON object with a `version` first. [`Record::decode`]
//! refuses a file of another version, a file that is cut short, a file with
//! a field past its bound, and ([`Store`]) a file that others can open.
//! [`Store`] keeps one file for each name in a directory of the caller, under
//! a lock that ends with its process.

mod hex;
mod parse;
mod store;

use std::fmt;
use std::path::PathBuf;

pub use parse::MAX_FILE;
pub use store::{Adopted, Restored, Store};

/// The version of the file that this build writes and reads.
pub const VERSION: u64 = 1;
/// The most bytes of a name. A name is the file's name too.
pub const MAX_NAME: usize = 64;
/// The most bytes of a working directory or of an agent socket path.
pub const MAX_PATH: usize = 4096;
/// The most bytes of the path of an agent socket (`sun_path`).
pub const MAX_SOCKET: usize = 107;
/// The most variables of the environment.
pub const MAX_ENV: usize = 64;
/// The most bytes of the name of a variable.
pub const MAX_VAR_NAME: usize = 128;
/// The most bytes of the value of a variable.
pub const MAX_VAR_VALUE: usize = 4096;
/// The most bytes of the replay.
pub const MAX_REPLAY: usize = 256 * 1024;
/// The most records that a store lists.
pub const MAX_RECORDS: usize = 256;

/// How a shell ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// The shell called exit with this status.
    Code(i32),
    /// A signal ended the shell.
    Signal(i32),
}

/// A shell session, as the reboot keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    /// The name of the session: 1 to [`MAX_NAME`] bytes of `A-Za-z0-9._-`,
    /// not starting with a dot.
    pub name: String,
    /// The working directory: an absolute path.
    pub cwd: PathBuf,
    /// The allowed variables with their values, in order.
    pub env: Vec<(String, String)>,
    /// The rows of the pty, 1 or more.
    pub rows: u16,
    /// The columns of the pty, 1 or more.
    pub cols: u16,
    /// The last bytes that the shell wrote, [`MAX_REPLAY`] at most.
    pub replay: Vec<u8>,
    /// How the last shell ended; none while it runs.
    pub exit: Option<Exit>,
    /// The path of the agent socket of the session, made again at the
    /// start.
    pub agent_socket: Option<PathBuf>,
}

/// Why a record or a file is refused. Each case reads as one line.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The file has another version.
    Version(u64),
    /// The file ends before its record does.
    CutShort,
    /// The file is not a record.
    Damaged(&'static str),
    /// A field is past its bound or has a bad form.
    Bound(&'static str),
    /// The file or the store cannot be read or written, or is open to
    /// others; the text says why.
    File(String),
    /// Another process holds the lock of the store.
    Locked,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Version(v) => write!(f, "session record of version {v}; this build reads version {VERSION}"),
            Refused::CutShort => f.write_str("session record is cut short"),
            Refused::Damaged(why) => write!(f, "session record is damaged: {why}"),
            Refused::Bound(field) => write!(f, "session record field {field} is out of its bound"),
            Refused::File(text) => f.write_str(text),
            Refused::Locked => f.write_str("another process holds the session store"),
        }
    }
}

impl std::error::Error for Refused {}

impl Record {
    /// A record for a new shell: no environment, no replay, no exit.
    pub fn new(name: &str, cwd: impl Into<PathBuf>, rows: u16, cols: u16) -> Result<Record, Refused> {
        let record = Record {
            name: name.to_owned(),
            cwd: cwd.into(),
            env: Vec::new(),
            rows,
            cols,
            replay: Vec::new(),
            exit: None,
            agent_socket: None,
        };
        record.check()?;
        Ok(record)
    }

    /// Keep from `vars` the variables whose names `allow` lists, once each,
    /// in the order of `vars`. A variable past a bound is an error.
    pub fn allow_env<I>(&mut self, allow: &[&str], vars: I) -> Result<(), Refused>
    where
        I: IntoIterator<Item = (String, String)>,
    {
        let mut kept: Vec<(String, String)> = Vec::new();
        for (name, value) in vars {
            if allow.contains(&name.as_str()) && !kept.iter().any(|(k, _)| *k == name) {
                kept.push((name, value));
            }
        }
        let before = std::mem::replace(&mut self.env, kept);
        self.check().inspect_err(|_| self.env = before)
    }

    /// Add `bytes` to the replay. The replay keeps the last [`MAX_REPLAY`]
    /// bytes: the oldest go first.
    pub fn push_replay(&mut self, bytes: &[u8]) {
        let tail = &bytes[bytes.len().saturating_sub(MAX_REPLAY)..];
        let over = (self.replay.len() + tail.len()).saturating_sub(MAX_REPLAY);
        self.replay.drain(..over);
        self.replay.extend_from_slice(tail);
    }

    /// Check each bound of the record.
    pub fn check(&self) -> Result<(), Refused> {
        parse::check(self)
    }

    /// The bytes of the file. The record must pass [`Record::check`].
    pub fn encode(&self) -> Result<Vec<u8>, Refused> {
        self.check()?;
        Ok(parse::encode(self))
    }

    /// The record of the bytes of a file, whole and within its bounds.
    pub fn decode(bytes: &[u8]) -> Result<Record, Refused> {
        parse::decode(bytes)
    }
}
