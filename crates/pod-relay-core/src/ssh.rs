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
//! * [`pairs`]: the pairs of the reverse road, their tokens, the kept file,
//!   the tokens of one leg, a key's share of the table, and the pairs of a
//!   label.
//! * [`ids`]: the ids of the sessions of one node's socket.
//! * [`mailbox`]: the nameplates and the mailboxes of the pairing by a code.
//! * `keys` (feature `keys`): the mint for keys: a key's proof of a
//!   challenge, whom a list or a net lets mint, the challenges answered.
//! * `proof` (feature `proof`): the proof of an Ed25519 key for a request,
//!   which the mint for keys and the nets take.
//! * `nets` (feature `nets`): the nets that a public relay keeps: the signed
//!   index, the put, and the table with its limits.
//! * [`once`]: the tokens of one session of the cleartext road and the
//!   challenges of a key.
//! * [`owner`]: the token of an owner of labelled pairs.
//! * [`usage`]: what each key carried, and its budget for a day.
//! * [`said`]: the shape of the role's event lines.
//! * [`sni`]: the name and the ALPN of a ClientHello, before any handshake.
//! * [`proxy_header`]: the PROXY header of a balancer of the owner's.
//! * [`published`]: the names that the owner publishes to the nodes of its
//!   pairs, routed by the ClientHello before the relay's own TLS.
//! * [`ipv6`]: the table of the host's IPv6 routes.
//! * [`layer`]: the room of a new session of the resumable layer within its
//!   budget, the words of a refusal, and the offer of the road.
//! * [`relays`]: `/relays.json` and `/trace` as documents, and the leg of a
//!   trace's dial.
//! * [`http_road`]: the HTTP road's bounds, the id and the key of a
//!   session, and its state beside the window up.
//! * [`probe`]: the probes of a stream: the query of a drip, the parts of a
//!   body, the turns that run, and their limits.
//! * [`stop`]: the Close of each WebSocket at a planned stop, and the grace
//!   of a reverse socket.
//! * [`sshd`]: whether the first bytes of a connection open SSH, for the
//!   owner's sshd on the relay's port.
//!
//! The clock, the randomness, the files and the sockets are the caller's:
//! each function that needs the time takes it, a table that draws takes a
//! [`pairs::Random`], and a table that is kept gives its body to write.

pub mod asked;
pub mod brake;
pub mod http_road;
pub mod ids;
pub mod ipv6;
#[cfg(feature = "keys")]
pub mod keys;
pub mod layer;
pub mod mailbox;
#[cfg(feature = "nets")]
pub mod nets;
pub mod once;
pub mod owner;
pub mod pairs;
pub mod policy;
pub mod probe;
#[cfg(feature = "proof")]
pub mod proof;
pub mod proxy_header;
pub mod published;
pub mod ranges;
pub mod relays;
pub mod routes;
pub mod said;
pub mod slots;
pub mod sni;
pub mod sshd;
pub mod stop;
pub mod target;
pub mod usage;
