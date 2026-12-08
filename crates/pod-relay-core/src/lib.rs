//! The sans-IO core of the three relays of PodUtils (the ruling "Relays",
//! calls C1681 and C1682): the code that the daemon `pod-relay-serve`, each
//! middleware and each Worker share.
//!
//! * [`token`]: the `ephm1` token of each deployment and middleware: mint,
//!   verify with a list of secrets for each scope, and the refusals;
//!   [`token::plain`] gives the same token in the form of a Worker.
//! * [`middleware`]: the `MIDDLEWARES` list of a deployment, the health
//!   judgement of a probe, the state of each middleware, the order, and the
//!   shapes of `/relays.json`, `/health` and the DERP map.
//!
//! **No I/O, no clock, no randomness.** The caller gives the time (`now_ms`)
//! and each secret. The crate reads no variable of the environment, keeps no
//! global and prints nothing, so that it builds for each native target and
//! for `wasm32-unknown-unknown` (call C1684).
//!
//! The vectors of the middlewares are `vectors/middlewares.json`. The
//! vectors of the token are `vectors/tokens.json`: the tests of this
//! crate, the test `wire_vectors` of `pod-relay` and
//! `scripts/check-wire-vectors.py` (Python's `hmac`) read them.
#![forbid(unsafe_code)]

pub mod middleware;
pub mod token;
