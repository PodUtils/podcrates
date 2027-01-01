# pod-derp

A carrier of the resumable layer (`pod-session`) through DERP servers: the
servers that Tailscale runs for tailcat, which need no account, Tailscale's
main fleet, or a derper of the user's own. DERP runs over a WebSocket at
`wss://HOST/derp` on port 443, through the caller's way out, so it passes
where an HTTPS proxy lets TLS pass. A server forwards packets between
Curve25519 keys. The server in this crate allows 512 frames and
256 KiB in each receiver queue. It drops a new packet that exceeds
either limit. Other servers can use different limits. The adapter
numbers the bytes of each link,
acknowledges them and sends again what was lost, with a window under the
server's queue. A node serves the links that clients open at its home; a
client opens them by the node's ticket (`derp:` and base32), at the home
or at another server of the fleet. The end-to-end channel above the layer
(`pod-e2e`, the caller's) makes the server trusted for availability only.

The source is podssh's `crates/podssh-relay/src/derp/` with its tests
`derp_link.rs`, `derp_live.rs`, `derp_main_live.rs` and the stand-in
`derp_stand_in/`, at `b9c04657` (podssh froze them there for the move:
PodUtils/podssh@T-684, Q101). It is pure Rust: NaCl's `crypto_box` of RustCrypto.

## Connect to a node

Run on Tokio. Parse the node ticket with `Ticket::parse`. Give the
dialer a function that opens the server transport and a list of servers
that you trust. DERP can read the payload. Protect the application
stream end to end and check the identity of the node.

```no_run
use pod_derp::{Dialer, Names, Server, Ticket, carry, dial::Dial};
use pod_session::{Settings, client::Outcome};
use std::sync::Arc;
use tokio::io::DuplexStream;

async fn connect(
    ticket: &Ticket, fleet: &[Server], dial: Dial,
    events: Arc<dyn pod_core::Events>, protected: DuplexStream,
) -> Result<Outcome, String> {
    let dialer = Dialer::new(ticket, fleet, dial, events, Names::podssh("client"))
        .map_err(|e| e.to_string())?;
    let settings = Settings { require_layer: true, ..Settings::default() };
    let result = carry(&dialer, protected, settings, |_| {}).await;
    dialer.close().await;
    result.map_err(|e| e.chain())
}
```

`carry` returns a failure if it cannot open the first link or start the
layer. Check `Outcome::Layer(ended)` for a later failure such as
`End::GaveUp`. After a failed search, `Dialer::node_missing` tells
you if a server took the client but the node did not answer.

## API

| Module | What |
| --- | --- |
| (root) | `FEATURES` (the features of the layer over DERP: `replay.v1`, `heartbeat.v1`); `Names`; re-exports `Dialer`, `carry`, `Conn`, `Node`, `Key`, `Secret`, `Link`, `Server`, `Ticket` |
| `Names` | `app` (the `AppName` of the client's info), `user_agent` (the `User-Agent` of the upgrade), `main` (the setting of the main fleet in a refusal and a line); `Default` (neutral), `Names::podssh(user_agent)` |
| `dial` | `Dial` (`Arc<dyn Fn(&Server) -> Dialing>`: a byte stream to a server before its upgrade; a test gives a pipe), `Dialing`, `BoxIo`, `Io`; `tls(Way, Trust)` (TLS through the caller's `pod_ws::Way`); `request(server, key, user_agent)`, `upgrade(io, server, user_agent)`; `PATH`, `SUBPROTOCOL`, `CONNECT_LIMIT`, `IDLE_LIMIT`, `WRITE_LIMIT`, `RECEIVE_CAP` |
| `servers` | `Server` (`new`, `parse`, `authority`, `in_fleet`, `fleet_name`, `fleet_note(&Names)`), `tailcat`, `tailcat_fleet`, `main_fleet`, `fleet_with(main)`, `main_wanted(value, &Names)`, `chosen(named, main, &Names)`, `operator()` and `operator_with(&Table)` (the operator's DERP relay `ajam-ts-relay` for `podssh ts`, in the order of its Worker), `State`, `Table`, `for_client(home, main)`, `for_client_in(home, list)`; derper's probe with the caller's `pod_proxy::Client`: `probe`, `probe_kept` (with `pod_proxy::Missed`), `answers`, `home`; `probe_path`, `PROBE_LIMIT`, `PORT`, `TAILCAT_FLEET`, `MAIN_FLEET` |
| `ticket` | `Ticket` (`node`: the Ed25519 key of `pod-identity`, `derp`: the node's key on the server, `server`), its `Display` and `parse` (version 2; `parse` refuses a ticket of version 1 and a ticket whose `derp` is not `Key::of_member(node)`, with "print the ticket again on the node", call C2418); `SCHEME` |
| `key` | `Key` (`of_member(&PublicKey)`: a node's key from its Ed25519 key alone, `hex`, `short`), `Secret` (`of_node(&Identity)`: the X25519 form of the Ed25519 key, call C2417, `random(&mut dyn Entropy)`, `from_bytes`, `public`, `seal`, `open`), `client_info_json(app)`, `server_info(json)`, `ServerInfo` |
| `frame` | DERP's frames, sans-IO: `Decoder` (`push`, `decode`, `decode_raw`, `buffered`), `Frame`, `FrameError`, `encode`, `client_info`, `send_packet`, `ping`, `pong`; `kind`, `gone`, `MAGIC`, `HEADER`, `KEY`, `NONCE`, `MAX_PACKET`, `MAX_FRAME`, `VERSION` |
| `packet` | the packets of a link, sans-IO: `Packet` (`encode`, `decode`), `Body`, `Ack`, `PacketError`, `data`, `LinkId`; `MAGIC` (`pdl1`), `ID`, `HEAD`, `DATA_HEAD`, `MAX_RANGES`, `MAX_REASON` |
| `send`, `recv`, `rtt` | the adapter, sans-IO: `Sender`, `Outgoing`, `Receiver`, `Rtt`; `SEGMENT`, `MAX_WINDOW`, `SPAN`, `SEND_BUFFER`, `DEAD_AFTER`, `RECV_BUFFER`, `ACK_DELAY`, `rtt::{INITIAL, MIN, MAX}` |
| `conn` | `Conn` (`start(server, io, Setup)`, `server`, `key`, `server_key`, `info`, `why_ended`, `restarting`, `ended`, `close`, `links`, `open_link`, `accept`), `Restart` (`reconnect`, `try_for`: the values of DERP's restart frame), `Setup` (`secret`, `serves`, `events`, `names`), `HEALTH`; `HANDSHAKE_LIMIT`, `PING_EVERY`, `MAX_LINKS`, `MAX_PER_PEER` |
| `link` | `Link` (`AsyncRead`, `AsyncWrite`; `opened`, `peer`, `round_trip`); `OPEN_LIMIT`, `LINGER` |
| `client` | `Dialer` (`new(ticket, fleet, dial, events, names)`, `with_servers(ticket, servers, dial, events, names)`; with no servers, the ticket's server and, when it is of the operator's DERP relay, the rest of `servers::operator()`, `with_hint`, `with_max_servers`, `with_bound`, `servers`, `key`, `server`, `node_missing`, `link`, `link_within`, `close`), `carry`, `carry_heard`, `LOGIN`, `MISSED` |
| `search` | `search(order, limits, hint, ask)`, `Limits`, `Rank`, `Outcome` |
| `far` | `Node` (`secret`, `server`, `dial`, `events`, `names`), `connect`, `connect_to`, `home(secret, dial, events, names, servers, probe)`, `serve(node, settings, budget, open, tell)`, `serve_kept`, `serve_from`, `serve_roaming`, `Roam` (`servers`, `moved`, `stay`, `reporting`), `Move`, `Moved`; `MOVE_AFTER`, `MAIN_SEARCH`; `tries` (sans-IO: `Tries`, `RESTART_STEP`, `RESTART_MOST`: after DERP's restart frame a node waits the frame's time, then tries its home, and no failed try within the frame's time to try counts toward a move); the kinds of the node's events `ONLINE`, `ENDED`, `UNREACHABLE`, `RETRY`, `MOVED`, `RETURNED` |
| `standin` | (feature `standin`) `StandIn`: a DERP server in memory (`new(drop_percent)`, `server`, `connect`, `dial`, `cut`, `health`, `connected`; the counters `forwarded`, `dropped`, `overflowed`, `logins`; `refuses`) |
| `server` | (feature `server`) the server road: `DerpServer` (`new(secret, admission, events, entropy)`, `public`, `admission`, `ready`, `connected`, `request(stream, head, pending)`, `stop(limit)`: a planned stop, DERP's restart frame then the close `1012 relay restarting`), `Admission` (`Open`, `File`, `Fetched { file, stale }`; `admits`, `ready`, `file`), `serves(path)`, the closes (`REFUSED_CODE`, `REFUSED_REASON`, ..., `RESTART_CODE`, `RESTART_REASON`) and the kinds of its events (`event`); sans-IO `hub` (`Hub`, `server_key_frame`, `client_key`, `server_info_frame`, `restarting_frame`, `asked`), `http` (`asked`, `probe`, `no_content` with the answer to the challenge of Tailscale and of iroh, `switching`, `switching_raw`) and `feed` (`Feed` with `ask`, `answer`, `health`; `Ask`, `Answer`, `Store`, `Step`, `bearer`, `read_bearer`; `EVERY`, `STALE`, `MOST`, `ASK_WAIT`, `RETRY_MOST`); `keys` (`parse_keys`, `read_keys`, `copy_age`, `fresh`, `write_whole`, `touch`); `feed_task` (`FeedTask` with `once`, `spawn`; `Fetch`, the caller's HTTP fetch) |

A roaming node keeps the server of its first ticket. On each move,
`Roam::reporting` gives the new server and a flag for the first home.
While the alternate works, the node connects to its first home.
It tests the new connection for 10 s or until the alternate ends.
It then allows 10 s for a pong before the return.
If the trial fails, the node stays on the alternate. The trial takes
no new links. It serves its existing links until the last one ends
or the connection stops. A new trial uses the same connection if it
is still open. A stop closes both connections.
After a return, the node keeps the alternate for 30 s. If the home
fails in this time, the node uses the alternate at once. After 30 s
the alternate stays until its last link ends.

While no server serves the node, each dial ends after ten seconds, and
the home is tried again after each four servers.

A dialer asks the last winner, a hint and the ticket server together.
The first of the other servers starts 1.5 s later, or at once after a
miss. The next ones follow each 350 ms or on a miss.
The default search limit is 12 servers (`client::DEFAULT_MAX_SERVERS`). Give `with_hint` an async source of
a verified server. The dialer does not wait for the hint alone. The
caller's bound includes the wait for the dialer, dials, handshakes and
link attempts. Only a link that the node answers wins.

Each search asks
the first four of the list after the ticket server, because a node moves
in that order. The rest rotates. Each server gets six seconds for OPEN,
and a slow one delays no other. A public server says nothing of a node
that it does not hold. All 12 fit in a bound of 15 s at a round trip of
1.5 s, through a CONNECT proxy too.

A search that finds no node keeps its connections to the ticket server,
the last winner, the hint and those four. The next search asks on them
with no new login. A kept connection must answer a ping, or a new one
takes its place. The connections end when a server gives the node, with
`close`, or two minutes after the last search. The connection that
carries links stays until another server gives the node. A dialer with
no search holds that one login alone, until `close` or its drop.

`NotFound` means every server asked replied `NOT_HERE`. A deadline
gives `Timeout`. Other search failures give `Unavailable`. The line
names each cause once, four at most. It says "it may be offline" only
when a server took the client's question.

A failure of a connection is a `pod_core::Failure`: a dial keeps the stage
and the class of the caller's dial and TLS; the upgrade is `WebSocket`
(`Timeout` at its limit; a refusal by its status); DERP's handshake is
`Relay` (a close there `Refused`, a wait at its limit `Timeout`, bytes
that are not DERP or a box that does not open `Protocol`, an ended
connection by the class of the session's error); a node that does not
answer is `Relay`, `Unavailable`; `carry` gives the layer's failures of the
stage `Session`. A parse of the user's text (`Server::parse`,
`Ticket::parse`, `chosen`, `main_wanted`) gives its words (call C606).

With `server`, use `server::keys::read_keys` for a regular file of
node keys. The maximum size is 4 MiB. Handle the error before you
replace a working list.

## Features

No optional feature is on by default.

| Feature | What |
| --- | --- |
| `standin` | the stand-in DERP server in memory (`standin`), for the tests of this crate and of a consumer: a consumer turns it on in `[dev-dependencies]` only, and no binary carries it |
| `server` | the server road of DERP (`server`): both upgrade forms (`Upgrade: DERP` and the WebSocket subprotocol `derp` at `/derp`), the probes (`/derp/probe`, `/derp/latency-check`, `/generate_204`), the admission by a list of node keys (or of members' `ssh-ed25519` keys) from a file or from a URL's feed; it takes `pod-relay-core` for the paths and the closes |

## Settings

The crate reads no variable of the environment and keeps no process
state.

| Value | Where |
| --- | --- |
| The way out (the proxy, the TLS context, the trust) | `dial::tls(Way, Trust)` or a `Dial` of the caller's; the client of derper's probe |
| The servers that the user names (podssh `--derp-server`, `PODSSH_DERP_SERVER`) | `servers::chosen(named, ..)`; the consumer gives the flag, else the variable when it is not empty |
| The main fleet after tailcat's (podssh `PODSSH_DERP_MAIN`) | `servers::chosen(.., main, ..)`, `main_wanted`, `fleet_with(main)`, `for_client(home, main)` |
| The program's names on the wire and in the words | `Names` (`Names::podssh`) |
| The lines for the user | `Arc<dyn pod_core::Events>` of `Setup`, `Node`, `Dialer`, `far::home` |
| The lines of the keeper's budget | the `pod_session::budget::Tell` of `far::serve` |
| The layer's settings, the budget of the replay buffers | `pod_session::Settings`, `budget` of `far::serve*` |

## Parity

- [x] DERP's frames, handshake and keys as derper v1.104.4 writes them; the
  client's info with the program's name; a server's rate kept.
- [x] The adapter: numbered segments, acknowledgements with ranges, the
  sends again at a loss and at the timeout, the window under the server's
  queue, a closed window probed.
- [x] The links of a client and of a node, the `OPEN` sent again, the
  limits of links on a connection.
- [x] The client across the servers of the fleet; the node's home, its
  backoff, its move when its home goes away; the main fleet after tailcat's
  for 60 s at most.
- [x] The ticket, its base32 and its version.
- [x] Each unit test, `derp_link`, `derp_live` and `derp_main_live` with
  their names; the plant of podssh T-449.
- [ ] The interop of `derp_link`'s ignored tests against Tailscale's derper
  (`PodUtils/podssh:scripts/interop-derp.sh`, by hand on a host with
  Podman, with `PODCRATES` set to a checkout of podcrates): no workflow of
  podcrates runs it (call C609).

## Adoption map

### podssh

| Old | New |
| --- | --- |
| `podssh-relay/src/derp/` | `src/derp.rs`: `pub use pod_derp::*`, with podssh's `Say` (a callback of text) and the glue: `say_events(Say) -> Arc<dyn Events>`, `names()` (`Names::podssh(podssh_ws::dial::user_agent())`), `dial::tls(trust, proxy)` over `podssh_ws::client::way(&proxy)`, the probes over `podssh_ws::client::getter(&proxy)`, `servers::{ENV, MAIN_ENV, from_environment(flag), fleet(), for_client(home)}` that read the variables |
| `derp::Say` in `Setup`, `Node`, `Dialer::{new, with_servers}`, `far::home` | `events: derp::say_events(say)`, `names: derp::names()` |
| `far::serve(node, settings, budget, open)` | `far::serve(.., session::budget::told())` |
| `servers::probe_kept(server, trust, proxy)` (`doctor/derp.rs`) | the glue of the same name |
| `crate::open::backoff` (the node's retry) | `pod_core::backoff::backoff` |
| a `String` error of `Conn::start`, `Dialer::link`, `far::connect`, `carry` | `pod_core::Failure` (its `Display` is the same words) |
| `tests/derp_stand_in/mod.rs` (`#[path]` of podssh-cli `tests/derp_support` and podssh-iroh `tests/record_roads.rs`) | `pod_derp::standin` (feature `standin` in `[dev-dependencies]`) |
| `tests/derp_link.rs`, `derp_live.rs`, `derp_main_live.rs`; `.github/workflows/derp-main-live.yml` | `tests/` here; the measures `derp-tailcat` and `derp-main` of `live.yml`, by hand |
| the plant `t449-derp-registered-late` | `scripts/plants/derp-t449-registered-late` here |
| `src/serve/derp.rs`, `src/serve/derp_hub.rs` (the relay role's DERP server) | stay; they take `pod_derp::{frame, Key, Secret}` |
| `podssh-relay/Cargo.toml`: the feature `derp = ["dep:crypto_box"]` | `derp = ["dep:pod-derp"]`; `crypto_box` stays for `tox` |

`adoption/podssh/pod-derp.patch` (at podssh `b9c04657`,
`pod-derp.commit`) is the hand-off, with its steps in `pod-derp.run`.

### podnet

podnet takes the crate for its DERP road (`src/derp.rs`: `podnet derp node`,
`podnet derp connect TICKET`, `podnet send --derp`), with its own `Names`
(app `podnet`) and the default fleet of the crate. No file of podnet is
replaced.

## Tests

`cargo test -p pod-derp --all-features` (`derp_link` needs the feature
`standin`). The unit tests of each module, with the two halves of a link
against each other through a server of the test's that drops packets
(`arq_tests`); `tests/derp_link.rs` on the stand-in in memory: 8 MiB each
way with no loss and with 5 % dropped, a session of the layer across a cut
connection, a client that gives up, a node whose home went away and moves,
a server that closes in the handshake, the node's events of each kind
(`a_node_s_lines_are_events_of_their_kinds`), and the stage and the class
of each failure (`a_failure_of_the_road_carries_its_stage_and_class`);
`tests/derp_server.rs` on the server road (feature `server`): a node whose
home stops with DERP's restart frame connects again to that home and does
not move (`a_node_whose_home_restarts_connects_again_to_it_and_does_not_move`). Its
three `through_derper_*` tests are ignored: they need a derper
(`POD_DERP_TEST_SERVER`, `POD_DERP_TEST_CA`; the leaf certificate of a
derper with `-certmode manual` needs `basicConstraints=critical,CA:FALSE`,
as rustls refuses a self-signed certificate with `CA:TRUE`). `derp_live` (tailcat's
fleet) and `derp_main_live` (the first server of each region of the main
fleet) are live and ignored; `live.yml` runs each by hand (its input
`measure`: `derp-tailcat`, `derp-main`).

The plants are `scripts/plants/derp-*` (group `derp`).

## Sources

`SOURCES` lists each imported file with its blob.
