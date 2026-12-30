//! The test kit of podcrates: a dev-dependency of each crate, never a
//! dependency of a release binary.
//!
//! * [`need_loopback!`], [`need_localhost!`] and [`need_route!`]: a test
//!   that needs TCP or UDP on 127.0.0.1, the name `localhost`, or a route
//!   to an address, skips with a reason on a host that has none.
//! * [`need_userns!`] and [`need_tool!`]: a test that needs a user and a
//!   mount namespace, or a tool of the host, skips with a reason on a host
//!   that has none.
//! * [`alloc`] and [`switches`]: the allocations, and the voluntary
//!   switches of context (a call that blocks), of a scope on one thread.
//! * [`freed`]: a search of each block that a scope frees for a marker, for
//!   the test of a wipe of a secret.
//! * `held` (Unix only): a forked child that holds a copy of a Unix
//!   listener until its exec, as a child of another thread does, for the
//!   test of a probe of a stale socket.
//! * [`listener`]: a server child of a test on a port of the loopback that
//!   it holds itself, with new ports where another process took one.
//! * `nobody` (Linux only): a test as a caller with no capabilities; root
//!   starts the test binary again as uid 65534.
//! * `elf`: a static ELF made in the test (x86_64 and aarch64), and
//!   the check of a dynamic one (Linux only).
//! * `pty` (Unix only): a pty of the host, its master and its slave, for
//!   the test of a payload with a terminal.
//! * `os` (Unix and Windows): the codes and the words of the errors of
//!   the system that a test makes, for each system.
//! * [`echo`] (feature `echo`): the check of a stream to a target that
//!   writes a banner, then echoes.
//! * `fifo` (Unix only): a FIFO with no writer, and a time limit on its
//!   read, for the test of a reader that must not wait on it.
//! * [`watchdog`]: a guard that ends the test binary with a message when a
//!   call that a leaked descriptor blocks does not return in time.
//! * [`tamper`]: one changed bit of a file, for the test of a check that
//!   must refuse it.
//! * [`schema`] (feature `schema`): the file of a JSON Schema of `schemas/`
//!   against the types, and a validator of JSON Schema 2020-12.
//! * [`screen`] (feature `screen`): the terminal oracle, a model of a VT
//!   terminal that tells what a person sees after a stream of bytes.
//! * [`stand`] (feature `stand`): the stand-ins of the services of other
//!   parties on the loopback: HTTP, raw TCP and UDP, TLS from the caller;
//!   `stand::warp`, the API of WARP.
//! * [`masque`] (feature `masque`): the HTTP/2 part of a stand-in of WARP's
//!   MASQUE front door, over a stream of the caller.
//! * [`github`] (feature `github`): a fake GitHub for the CI of a
//!   consumer (an App, JIT runners, their broker, `workflow_job` webhooks),
//!   and its binary `pod-fake-github`.
//! * [`headscale`] (feature `headscale`, Unix): a stand-in tailnet,
//!   headscale with its DERP server and nodes of `tailscaled`, each a child
//!   process on 127.0.0.1.
//! * [`githome`] (feature `githome`): a fake of githome's source of jobs for
//!   the CI of podrunner, and its binary `pod-fake-githome`.
//!
//! A stand-in of this kit speaks bytes and HTTP only, and takes no type of
//! a pod crate, so that each crate can dev-depend on the kit. The one
//! exception is the feature `githome`: it speaks the source wire of
//! `pod_job::source`, so that the fake and podrunner read one form of the
//! wire. `pod-job` has no pod dependency and does not dev-depend on the kit.

pub mod alloc;
#[cfg(feature = "echo")]
pub mod echo;
#[cfg(target_os = "linux")]
pub mod elf;
#[cfg(any(feature = "github", feature = "githome"))]
mod fake;
#[cfg(unix)]
pub mod fifo;
pub mod freed;
#[cfg(feature = "githome")]
pub mod githome;
#[cfg(feature = "github")]
pub mod github;
#[cfg(all(feature = "headscale", unix))]
pub mod headscale;
#[cfg(unix)]
pub mod held;
pub mod host;
pub mod listener;
#[cfg(feature = "masque")]
pub mod masque;
#[cfg(target_os = "linux")]
pub mod nobody;
#[cfg(any(unix, windows))]
pub mod os;
#[cfg(unix)]
pub mod pty;
#[cfg(feature = "refused")]
pub mod refused;
#[cfg(feature = "schema")]
pub mod schema;
pub mod scratch;
#[cfg(feature = "screen")]
pub mod screen;
#[cfg(feature = "stand")]
pub mod stand;
pub mod switches;
pub mod tamper;
pub mod vectors;
pub mod watchdog;

/// Check the future without a server or a runtime. The caller can nest
/// several futures, and a debug build can copy each one many times.
/// The roads allow 16 KiB each, 1/64 of a 1 MiB stack. The session
/// inside a road has a smaller limit of 10 KiB.
#[track_caller]
pub fn check_future<A, F: Future>(limit: usize, _: impl FnOnce(A) -> F) {
    let bytes = size_of::<F>();
    eprintln!("{}: {bytes} bytes", std::any::type_name::<F>());
    assert!(bytes < limit, "{bytes} bytes, limit {limit}");
}
