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
//! * [`contract`]: the paths, limits, close codes, versions and token form
//!   of each relay, and the JSON of the facts of the three relays.
//! * [`docs`]: `llms.txt` and `llms-full.txt` of each relay and each host,
//!   from the contract, the facts of the deployment, the `Host` of the
//!   request and the live state of the host.
//! * [`ssh`]: the pure state and decisions of the ssh contract's relay
//!   role: the routes, the target and its policy, the brake, the slots.
//! * [`http2`]: HTTP/2 at a middleware's TLS listener: the settings, what
//!   each stream asks for, and the head of HTTP/1.1 that carries it.
//! * [`stop`]: the words of a planned stop of a middleware on each road,
//!   and its wait.
//!
//! **No I/O, no clock, no randomness.** The caller gives the time (`now_ms`)
//! and each secret. The crate reads no variable of the environment, keeps no
//! global and prints nothing, so that it builds for each native target and
//! for `wasm32-unknown-unknown` (call C1684).
//!
//! The vectors of the index of a net are `vectors/net-index.json`
//! (`docs/relay-nets.md`). The vectors of the middlewares are `vectors/middlewares.json`; the facts
//! of the three relays are `vectors/relay-facts.json`. The
//! vectors of the token are `vectors/tokens.json`: the tests of this
//! crate, the test `wire_vectors` of `pod-relay` and
//! `scripts/check-wire-vectors.py` (Python's `hmac`) read them.
#![forbid(unsafe_code)]

pub mod contract;
pub mod docs;
pub mod http2;
pub mod middleware;
pub mod ssh;
pub mod stop;
pub mod token;
