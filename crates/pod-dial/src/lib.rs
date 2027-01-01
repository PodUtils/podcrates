//! The client of `podportal` (the crate `pod-portal`) as a library: a target
//! behind the server is a byte stream for its caller.
//!
//! * [`Config`]: a private file with the URL of the server, the `Origin`, a CA
//!   file, and the source of each secret header: a private file, or a command
//!   as a list of words with no shell.
//! * [`Target`]: one target of a server. [`Target::open`] gives a [`Stream`].
//!   [`Target::hold`] keeps one connection open ahead of the next
//!   [`Target::open`], and renews it.
//! * [`Route`]: what the caller brings: its way out with its TLS, its trust,
//!   the sink of its events, and the reader of its environment.
//! * [`Error`]: a stable word, one line, the class with its exit code (64, 69,
//!   75, 77 or 78), whether a byte of the caller reached the target ([`Sent`]),
//!   and whether another way to the target can work.
//!
//! **A connection ahead.** The server dials the target at the first byte
//! (`?dial=lazy`), so a connection that waits costs the target nothing. When it
//! ends before the target sent a byte, the stream dials one time again and sends
//! the first bytes again: at most [`KEPT`] bytes. The caller sees nothing of it.
//!
//! **The secrets.** They are read for each dial, and wiped after the upgrade: a
//! connection that waits holds none. No error, no event and no `Debug` has one.
//!
//! The crate has no global state, prints nothing, and starts no process but the
//! command of the config. Its tasks run on the runtime of the caller, and each
//! one ends with its [`Stream`] or its [`Held`].

mod account;
mod command;
mod config;
mod error;
mod guard;
mod hold;
#[cfg(windows)]
mod job;
mod near;
mod runs;
mod secret;
mod session;
mod stream;
mod target;
mod watch;

pub use config::Config;
pub use error::{Error, Sent};
pub use hold::{Ahead, Held};
pub use stream::{Away, End, KEPT, Stream};
pub use target::{Route, Target, Variables, event};

#[cfg(all(test, unix))]
mod ssh_tests;
#[cfg(test)]
mod testing;
