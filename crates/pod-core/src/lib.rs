//! The bottom crate of podcrates. Each crate of the workspace shares these
//! parts, and no part here depends on another pod crate:
//!
//! * [`dial`]: the [`Target`], the [`Dial`] and [`Resolve`] traits and the
//!   boxed stream ([`BoxedIo`]);
//! * [`datagrams`]: the [`Datagrams`] trait, in the shape of the UDP socket
//!   of quinn and noq, and the system socket;
//! * [`failure`]: a [`Failure`] with its [`Stage`] and its [`Class`];
//! * [`event`]: [`Event`]s for the user and an [`Observer`] of decisions, in
//!   place of output of a crate's own;
//! * [`deny`]: the deny list of addresses, names and ports of a way out,
//!   with the strict read of a host;
//! * [`files`]: the private files of a program and of a user, in the
//!   places of its [`files::App`];
//! * [`entropy`]: the random source, which a test can plant;
//! * [`http1`]: the head of an HTTP/1.1 message: its bounds, its parse and
//!   its write, with no I/O, for each reader of a crate;
//! * [`listen`]: the [`Listen`] address of a local server (TCP or Unix)
//!   and its one parser;
//! * [`lock`]: an advisory lock of a file for the life of a value, on each
//!   system;
//! * [`process`]: one run of a program within a time limit, with its output;
//! * [`proc_stat`]: the fields of a text of `/proc/PID/stat`;
//! * [`prefixed`]: a stream that gives back the bytes that a reader took
//!   to decide, before its own;
//! * [`profile`]: the [`Profile`] of a link that the user selects, from
//!   which each timeout of a link and of a session comes;
//! * [`provision`]: a guard that removes the resources of a provision on
//!   an error, a drop or a signal, until its commit;
//! * [`stop`]: the planned stop of a server's sessions, which tells each
//!   session and waits for each end within a limit;
//! * [`url`]: the URL that a guest prints for its loopback, put onto an
//!   external base URL with its path and query;
//! * [`abort`], [`metered`], [`quota`], [`pick`], [`backoff`], [`clock`], [`text`],
//!   [`names`], [`sockopt`]: the small helpers.
//!
//! The feature `async` (on by default) gives [`dial`], [`datagrams`],
//! [`metered`], [`prefixed`], [`abort`] and [`stop`], which are on tokio.
//! With no default feature, the other parts build with no tokio, for a
//! synchronous consumer.

#[cfg(feature = "async")]
pub mod abort;
pub mod backoff;
pub mod clock;
#[cfg(feature = "async")]
pub mod datagrams;
pub mod deny;
#[cfg(feature = "async")]
pub mod dial;
pub mod entropy;
pub mod event;
pub mod failure;
pub mod files;
#[cfg(all(feature = "async", any(unix, windows)))]
pub mod held_stdin;
pub mod http1;
pub mod listen;
pub mod lock;
#[cfg(feature = "async")]
pub mod metered;
pub mod names;
pub mod number;
pub mod pick;
#[cfg(feature = "async")]
pub mod prefixed;
pub mod proc_stat;
pub mod process;
pub mod profile;
pub mod provision;
pub mod quota;
pub mod sockmark;
pub mod sockopt;
#[cfg(feature = "async")]
pub mod stop;
pub mod text;
pub mod url;

#[cfg(feature = "async")]
pub use datagrams::{Datagrams, RecvMeta, SystemDatagrams, Transmit};
#[cfg(feature = "async")]
pub use dial::{
    BoxFuture, BoxedIo, Connected, Dial, Found, Io, ResetWhenSent, Resolve, SOURCE_WAIT, Source, Target, UdpFlow,
};
pub use event::{Event, Events, Level, NoEvents, NoObserver, Observer, Report};
pub use failure::{Class, Failure, Stage};
pub use listen::Listen;
pub use profile::Profile;

/// The version of `schemas/log.v1.schema.json`: the constant of the field
/// `schema`, the first key of each JSON log line.
pub const LOG_SCHEMA: u32 = 1;

/// The values of the field `level` of a JSON log line
/// (`schemas/log.v1.schema.json`), the most urgent first.
pub const LOG_LEVELS: [&str; 5] = ["error", "warn", "info", "debug", "trace"];
#[cfg(feature = "async")]
pub use metered::Metered;
#[cfg(feature = "async")]
pub use prefixed::Prefixed;
