//! The pure state and the pure decisions of the ssh contract's relay role
//! (T-036, call C1681). The roads on tokio (forward, reverse, cleartext, the
//! HTTP road, HTTP/2) are `pod-relay-serve`'s and call these.
//!
//! * [`routes`]: the table of the role's routes, the path of each road, and
//!   the reach of each route under a cover.
//! * [`target`]: the request-target as the role reads it: the path form of a
//!   token, the token of a request, the absolute form.
//! * [`asked`]: the target and the options of `/connect/...`.
//! * [`policy`]: which targets the role dials, as pure functions of the
//!   addresses that the caller's resolver found.
//! * [`ranges`]: a range of addresses, `ADDR/BITS`.
//! * [`brake`]: the sliding minute of each address for the mint, the pair
//!   and a wrong token.
//! * [`slots`]: the open connections of the listener, by address and in all.
//!
//! The clock is the caller's: each function that needs the time takes it.

pub mod asked;
pub mod brake;
pub mod policy;
pub mod ranges;
pub mod routes;
pub mod slots;
pub mod target;
