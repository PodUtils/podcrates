# pod-ws

WebSockets (RFC 6455) for the crates of podcrates and their binaries: the
frames, a session that two tasks use at once, the client of the relay over
TLS, over HTTP/2's extended CONNECT (RFC 8441) and in cleartext, a
WebSocket that a URL names, the server's side of the handshake, and the
bridge of a session and a raw stream.

The base is podssh's `crates/podssh-ws` (its WebSocket parts); podnet's
`src/ws.rs` adds the bridge, its client dial, the close codes and
`close_hint`. The crate replaces tokio-tungstenite in podnet.

## API

| Module | What |
| --- | --- |
| `way` | `Way`: the TLS context of the binary (`Arc<pod_tls::Context>`), its dialer (`Arc<dyn pod_core::Dial>`), the reader of HTTPS records for ECH (feature `ech`, `Way::with_records`) and its user agent. `Way::{tcp, open_tls, tls_over}`; `dial_error`, `connect_error` (a `Failure` as a `DialError` or a `ConnectError`) |
| `frame` | `Frame`, `Role`, `encode`, `decode`, `decode_capped`, `apply_mask`, the opcodes, `FORWARD_MAX_FRAME`, `NODE_MAX_FRAME`, `MAX_RECEIVE_CAP`, `receive_cap`, `FORWARD_SEND_PAYLOAD`, `MAX_CONTROL_PAYLOAD` |
| `handshake` | `generate_key`, `generate_key_from(&mut dyn Entropy)`, `build_request`, `accept_key`, `sha1`, `check_response`, `check_chosen_protocol(head, offered)` (the 101 names the subprotocol offered, or none), `read_response`, `handshake`, `masking_key`, `masking_key_from`, `TOKEN_HEADER`, `PROTO_HEADER`, `REVERSE_PROTO`, `reverse_socket` |
| `session` | `RelaySession<S>`: `new`, `over_tls`, `over_cleartext`, `over_h2`, `with_limits`, `as_server`, `naming`, `with_zero_mask`, `with_max_message`, `holding_close_answer`, `without_pings`, `with_read_chunk`, `with_road`, `set_receive_cap`, `read_frame`, `read_message`, `first_data` (the wait for the first byte of a message, which it does not take; `First`), `send_binary`, `send_body`, `pool`, `send_text`, `send_ping`, `send_pong`, `send_close`, `watch_liveness`, `take_pongs`, `pong_arrived`, `peer`, `road`, `last_heard`, `read_ahead` and `ahead` (`read_ahead(most)`: the bytes that are read with no wait while the caller takes no frame, for a caller whose target takes no bytes; the session keeps `most` at the most, in the one buffer that a sender that waits for its window uses too); `Message`, `ReadAhead`, `RelayStream`, `BoxedIo`, `PONGS_KEPT` |
| `body` | the bytes of a message in a buffer that the session uses again ("The buffers of a session"): `Body` (`prepend`, `skip`, `truncate`, `into_vec`), `Pool` (`take`, `rest`, `kept`), `Reads` (`next`, `next_within`), `ROOM`, `REST` |
| `taken` | the window of an upload through a relay (`docs/wire.md`, section 2, `?taken=frame`): `ask(path, credential)`, `Offer` (`answered`), `HEADER`, `LEAST_WINDOW`, `READ_AHEAD`. `connect` of each road asks by itself; `RelaySession::with_taken(offer)` keeps the window, `send_binary` waits for it, and `RelaySession::taken()` gives the bytes that the relay's connection to the target took |
| `limits` | `Limits { message, frame }`: `RELAY` (the default: 16 MiB and 262144 bytes), `TUNGSTENITE` (64 MiB and 16 MiB); `MAX_MESSAGE` |
| `close` | `close_payload`, `close_code_and_reason`, `code::{NORMAL, GOING_AWAY, PROTOCOL, UNSUPPORTED, TOO_BIG, ERROR, TRY_LATER}`, `close_hint`, `ForwardClose`, `forward_close`, `ForwardClose::what(target, app)` |
| `client` | `WsClientConfig { endpoint, trust, server_name, timeout, idle_timeout, way, limits }`, `Endpoint`, `check_path`, `relay_knobs_only`, `connect`, `open_tls`, `upgrade`, `upgrade_with`, `upgrade_taking`, `https_post_json`, `https_with_token`, `read_frame_over`, `next_event`, `next_event_capped`, `Event`, `doctor`, `is_policy_refusal` (the relay's plain words alone: no markup, its path's word or its allow list, or plain text that names no proxy), `relay_words`, `markup`, `plain_words` (a line's words of a body: never markup, a page's title), `ANSWER_HEADER` and `ANSWER` (the mark of the relay role's own refusal), `request_error`, `ConnectError` (`Refused { status, body, relay }`: `relay` where the answer carries the mark; and `cut`, `stage_and_class`; `Ended(words)`: a stream that ended for good with no relay and no HTTP, shown as its words alone, `(Stage::Session, Class::Unavailable)`, exit code 69, final as `Refused { 404 | 410 }`; `Roots(pod_tls::Error)`: the TLS configuration of the trust does not load, as a roots file that cannot be read, with the typed error of `pod-tls` as its source and its file in its words, `(Stage::Tls, Class::Config)`, exit code 78; `Config(words)` is a fault of the configuration or of the request), the bounds `DEFAULT_TIMEOUT`, `DEFAULT_IDLE_TIMEOUT`, `LIVENESS_EVERY`, `LIVENESS_ALLOWED`, `WRITE_TIMEOUT`, `UPGRADE_HEAD` |
| `h2_road` | `Pool` (`const fn new`), `connect(&pool, &config, token)`, `connect_with(&pool, &config, token, &shape)` (the shape of its HTTP/2), `connect_link(&pool, &links, &config, token)`, `connect_link_with(.., &shape)` and `Links` (a link that replaces another link of its session takes only a connection newer than each that the session rode, T-686), `ANSWER_WAIT` and `PING_WAIT` (a CONNECT with no answer within `ANSWER_WAIT` asks its connection by a PING; with no answer to it, the pool retires the connection and the CONNECT goes once to a new one; a CONNECT that times out retires its connection, T-687), `probe(&way, ..)`, `Road`, `Fallback` (`NotChosen`, `NotOffered`, `Carried`, `Remembered`, `Refused(status)`, `Caller`; a CONNECT answered 4xx takes the upgrade of HTTP/1.1 on a new connection within half a second, and a refusal of the method is remembered), `Offered`, `Stream`, `duplex`, `Shape` (`existing` (the default), `browser` (Chrome's), `firefox`, `padded`, `setting`, `settings_frame`, `window_frame`, `priority_frames`, `pads`, `apply` (the SETTINGS, the window and the order of the request's pseudo-fields), `words`), `Setting`, `Priority`, `Padding`, the windows and bounds |
| `cleartext` | `connect`, `tls_failed`, `probe(&way, host, port, wait)`, `Heard`, `PROBE_PATH`, `PLAIN_TO_TLS` |
| `url` | `WsUrl` (`parse`, `shown`, `host_header`), `request_target`, `request`, `offering`, `asking`, `Asking { protocol, authorization, alpn, limits }`, `Stream`, `Carried`, `dial`, `dial_offering`, `dial_asking`, `dial_hearing` (with some headers of the `101`), `failure` |
| `server` | `check_upgrade`, `check_upgrade_or_raw`, `Upgrade`, `Refused`, `asks_upgrade`, `switching`, `switching_to(key, protocol)`, `switching_with(key, headers)`, `switching_raw`, `session`; the subprotocol: `offers`, `check_protocol` (426 that names it), `is_protocol_name` (visible ASCII with no comma) |
| `serve` | feature `serve`: `serve(listeners, tls, cfg, on)`, the accept loop over the caller's listeners and TLS server configuration; `serve_reporting(listeners, tls, cfg, on, failed)`, the same loop that also gives each failed TLS handshake to `failed` (the address of the peer and the error, with its `rustls::Error`: a client that refused the certificate of the server sends an alert); `Serve { deadlines, caps, lowat, limits, idle, protocol }` (`reserve`, `check`), `Deadlines { tls, head, first, ready }`, `Caps { max_unauth, per_prefix, preauth_bytes, head_bytes, head_lines }`, `Accepted { session, peer, key, request, options, gate }`, `PreAuth::ready` (false when a deadline or an eviction cut the session first), `Options { nodelay, notsent_lowat }`, `ServedStream` |
| `bridge` | `bridge(session, io, &dyn Tally)`, `bridge_with(&session, io, Copying { chunk, linger }, &dyn Tally, on_close)` (a session that the caller keeps, the size of a message, and the bound of one way after the end of the other), `dial(url, &way, &trust, timeout, authorization)`, `connect_bridge`, `Tally`, `NoTally`, `DIAL_TIMEOUT` |
| `wake` | `Wake`, `Reading`, `slept`, `TICK`, `LATE` |
| `plain` | feature `plain-ws`: `connect_loopback` |
| `error` | `WsError`, `SessionError`, `Verdict`; each error is also a `pod_core::Failure` (`From`) at its stage with its class |

## Features

* `ech`: Encrypted Client Hello on each TLS road, with the reader that
  `Way::with_records` gives (`pod-dns` has one, its feature `ech`). It
  turns on the feature `ech` of `pod-tls`.
* `serve`: the accept loop of a server over TLS (GitHub #116, T-439). It
  adds `pod-identity` (the key of a peer) and `socket2` (the options of a
  socket, and the cut of a session in the hands of the caller).
* `plain-ws`: a session over plain TCP to the loopback, for the tests of
  an embedder; podnet's binary turns it on through `pod-relay` for a
  relay on the loopback (call C101).

## Settings

The crate reads no variable of the environment and keeps no process
state.

| Value | Where |
| --- | --- |
| The proxy, `NO_PROXY`, the resolver and its pins | the dialer of the `Way` |
| The roots, `SSL_CERT_FILE`, the bundle next to the binary, the mode of ECH | the `pod_tls::Context` of the `Way` |
| The user agent (`podssh/VERSION`, `podnet/VERSION`) | `Way::user_agent` |
| The frame and the message that a session takes in | `Limits` (`WsClientConfig::limits`, `Asking::limits`, `RelaySession::with_limits`) |
| The HTTP/2 connections of the relay, and what was found of each host | `h2_road::Pool`, a value of the caller |
| The shape of the HTTP/2 client: SETTINGS and their order, the connection's window, the header order, the PRIORITY frames, the padding | `h2_road::Shape` (`Shape::existing` by default; `connect_with` takes another) |
| The name of the client in the words of a Close | `ForwardClose::what(target, app)` |

## The buffers of a session

`read_message` gives a payload in a `Body`, and `send_body` takes one. A
`Body` has 64 bytes of room in front of its payload: a caller puts its own
head there (`prepend`), and the session puts the head of the frame and the
mask in the same buffer. The buffer goes back to the `Pool` of its session
when the caller drops the `Body`. So a stream of large messages asks the
allocator for almost no block. That matters in a static binary, where the
allocator maps each large block with a system call. `Reads` reads an
application into bodies of a pool.

`read_frame` gives a vector of its own for each message, and `send_binary`
copies the payload one time into a buffer of the pool.

| Bound | Value |
| --- | --- |
| The bytes that a pool keeps | 4 MiB, in 128 buffers |
| The largest buffer that it keeps | 128 KiB |
| A payload that has a buffer of its own | 4 KiB or less |
| A buffer that no message needed | goes after one second, at the next message or when nothing comes |

In a Tokio runtime the pool also releases its buffers after a second with
no return, even if no reader waits. `Pool::rest` releases them at once.

## The Pong, the Ping and the line of the writers

The reader of a session answers each Ping, and it never waits for the
writer. A Pong or a Ping with no room now waits in the session. It goes out
while a read waits, while the sender of the Ping waits, or with the next
frame of a writer. Only the newest Ping has its answer when there is no room
for each one (RFC 6455, section 5.5.3). So an end that counts its Pongs can
get fewer than its Pings on a full link. `send_ping` ends when its Ping went.

A caller can hold a read or a Ping and not poll it: it stops no other frame.
Do not hold a send of data or a Close in its middle: poll it, or drop it.

| Bound | What ends |
| --- | --- |
| 60 s for one frame (the bound of a write) | the send, and the session sends no more |
| 60 s with no byte out and no turn of a writer | each frame that waits in the line, and the session sends no more |
| 60 s for a Pong in the same way | the read, after the messages that came before |

When the write of a Pong fails, the read of the session ends once no bytes are
ready. A far end that never stops sending keeps the read alive until the watch
or the next send fails. With `without_pings` and no send, nothing ends it.

## The accept loop

`serve::serve` accepts on the caller's listeners, with the caller's TLS
server configuration (`pod_tls::peer::server_config` for the pin of each
key). A connection is before `ready` from its accept until the caller
calls `PreAuth::ready` (calls C250 to C252):

| Stage | Its deadline | Default |
| --- | --- | --- |
| TLS | `tls`, from the accept | 5 s |
| the head of the upgrade (at most `head_bytes`, `head_lines`) | `head`, from the end of TLS | 3 s (4 KiB, 32 lines) |
| the 101, then the first frame | `first`, from the upgrade | 2 s |
| in the hands of the caller | `ready`, from the accept; it bounds each stage | 10 s |

* At most `per_prefix` (64) connections before `ready` come from one /32
  of IPv4 or /64 of IPv6, the loopback too; an accept over it is closed.
* When `max_unauth` (1,024) connections or `preauth_bytes` (64 MiB) are
  full, an accept evicts the connection of the earliest stage, the oldest
  in it. Each connection holds `Serve::reserve` bytes: the largest of
  `head_bytes`, a frame with its header, and `limits.message`.
* A deadline that passes, an eviction, or a `PreAuth` dropped with no
  `ready` cuts the connection, also in the hands of the caller (a
  shutdown of its socket).
* Each accepted socket gets `TCP_NODELAY`, and `TCP_NOTSENT_LOWAT` of
  `lowat` (16 KiB) on Linux and Android; `Accepted::options` reads both
  back.
* A refused upgrade gets its status (405, 426, 400, 431, 403) and no
  session.
* `protocol` names the one subprotocol of the server (T-506): a request
  that does not offer it gets 426 with the name in
  `Sec-WebSocket-Protocol`, and the 101 names it. The name is compared
  exactly.

## Parity

Against podssh `crates/podssh-ws` at `8cd0f2b`:

| Capability of podssh | Here |
| --- | --- |
| [x] `frame`, `wire`, `handshake`, `session`, `close`, `error`, `server`, `url`, `plain`, `h2_road`, `cleartext`, `wake` | the same modules |
| [x] `ProxyChoice`, `tls::context()`, `resolve::resolver()` of each road | the `Way` of the caller |
| [x] `crypto::random::OsRandom` of the keys | `pod_core::entropy::OsEntropy`; a source that fails is an error |
| [x] `h2_road`'s process static `KEPT` | `h2_road::Pool`, keyed by the label of the way in place of the `ProxyChoice` |
| [x] `url::USER_AGENT` (`podssh/VERSION`), the user agent of the probe and of the CONNECT | `Way::user_agent` |
| [x] `session::MAX_MESSAGE`, the forward cap | `Limits::RELAY`, the default |
| [x] `via::http2::Stream` under `h2_road::Stream` | `h2_road::duplex` (the stream alone) |
| [x] `client::{https_post_json, https_with_token}` | the same, with the `Way` first |
| [x] `client::{getter, https_get, https_get_accepting}` | podssh keeps them over `pod_proxy::Client`; their failure is `client::request_error` |
| [x] `doctor` | the trust store and the handshake; the line of the crypto provider is podssh's |
| [x] `ForwardClose::{what, remedy}` | `what(target, app)`; `remedy` (podssh's flags) stays in podssh |
| [x] The test of the raw form in `server.rs` (podssh's WebTunnel client) | the bytes of its request in the test, and its check of the answer |
| [x] The tests | each test of the imported files with its name; the asserts of `remedy` go with it to podssh |
| [x] The fuzz targets `ws_frame`, `ws_upgrade`, `close_reason` | in `fuzz/` of podcrates |

Against podnet `src/ws.rs` at `76ffb5e`:

| Capability of podnet | Here |
| --- | --- |
| [x] `bridge(ws, io, &metrics)` over tokio-tungstenite | `bridge(session, io, &dyn Tally)`: each message to one write, each read to one binary message, Pings answered, a Close of the far end in `tracing` with `close_hint`, the end of the WebSocket way ends the bridge |
| [x] `dial(url, timeout, authorization)`: the egress of podnet, TLS with ALPN `http/1.1`, `Authorization`, the time of each step at `-v` | `bridge::dial(url, &way, &trust, timeout, authorization)`: the dialer and the context of the `Way`; `connect_ms`, `upgrade_ms` in `tracing` |
| [x] A 401 with podnet's hint | `ConnectError::Refused { status: 401, .. }`; the hint is podnet's |
| [x] The limits of tokio-tungstenite | `Limits::TUNGSTENITE` for the bridge's dial |
| [x] `connect_bridge`, `DIAL_TIMEOUT` | the same, with the `Way`, the trust and a `Tally` |
| [x] `accept_key` (the `sha1` crate) | podssh's `handshake::accept_key` |
| [x] `relay_reverse::close_hint` | `close::close_hint`, with the codes in `close::code` |
| [x] The tests `bridge_moves_bytes_both_ways`, `accept_key_matches_rfc_example`, the measure `throughput` | `tests/bridge.rs` and `bridge.rs`, with their names |
| [ ] `serve_websocket`, `forward_path`, `forward_url`, `DEFAULT_PATH` | `pod-cloudflare` (T-029): they serve the edge |
| [ ] `LocalSpec` | stays in podnet (its command line) |

## Adoption map

| Consumer | Old path | New path |
| --- | --- | --- |
| podssh | `podssh_ws::{frame, handshake, session, close, server, wake}` | `pod_ws::*` (podssh-ws re-exports them) |
| podssh | `podssh_ws::client::WsClientConfig { .., proxy }` | podssh keeps its config, and builds `pod_ws::WsClientConfig { .., way, limits: Limits::RELAY }` with `way` from its `ProxyChoice` (`dial::dialer(proxy)`, `tls::context()`, `ech::Records`, `dial::user_agent()`) |
| podssh | `podssh_ws::{connect, client::{open_tls, open_tls_offering, https_post_json, https_with_token}}` | the same functions of `pod_ws::client`, with the `Way` |
| podssh | `podssh_ws::h2_road::{connect, probe}` | `pod_ws::h2_road::connect(&POOL, ..)`, one `static POOL: Pool = Pool::new()` in podssh; `probe(&way, ..)` |
| podssh | `podssh_ws::cleartext::{connect, probe(host, port, &proxy, wait)}` | `pod_ws::cleartext::{connect, probe(&way, host, port, wait)}` |
| podssh | `podssh_ws::url::{dial, dial_offering}(url, .., &trust, &proxy, ..)`, `url::{request, offering}(url, key, ..)`, `url::USER_AGENT` | `pod_ws::url::{dial, dial_offering}(url, .., &way, &trust, ..)`; `request(url, key, user_agent)`, `offering(url, key, user_agent, protocol)`; podssh keeps `USER_AGENT` |
| podssh | `url::Stream::Plain(TcpStream)` (`wstunnel`, `pt`, `vless/ws`, `upterm`, `chisel`, `podssh-cli` `doctor/stream/http.rs`) | `Stream::Plain(Box::new(tcp))` |
| podssh | `RelaySession::{over_tls, over_cleartext, over_h2}` | the same, with `WRITE_TIMEOUT` as the last argument; `over_cleartext` takes a `pod_core::Connected` |
| podssh | `handshake::{generate_key_from, masking_key_from}(&dyn SecureRandom)` | `(&mut dyn pod_core::entropy::Entropy)` |
| podssh | `ForwardClose::what(target)`, `ForwardClose::remedy(reason)` (`pipe/relay.rs`, `http_road.rs`, `podssh-ssh` `run.rs`) | `what(target, "podssh")`; `remedy` is podssh's trait `close::Remedy` (re-exported by `podssh_ws::session`), with its asserts |
| podssh | `client::{getter, https_get, https_get_accepting}` | podssh keeps them; `get_error` is `pod_ws::client::request_error(failure, limit, host, port)` |
| podssh | `doctor(config)` | podssh's line of the crypto provider, then `pod_ws::doctor(&config.pod())` |
| podssh | the tests `rfc6455`, `control_frames`, `frame_lengths`, `handshake_tail`, `limits`, `session`, `plain_loopback`, `h2_road`, `cleartext_road`, `properties`, `random_source` and the unit tests of the moved files | leave podssh-ws; podcrates runs them with their names. The record cites the old files as `PodUtils/podssh:PATH`, and each entry whose Prove names a moved target gets a Correction |
| podssh | `impl From<pod_tls::Error> for WsError` of `tls.rs` | goes: `pod-ws` has it; `tls::connect_error` and `tls_over` stay podssh's |
| podssh | the fuzz targets `ws_frame`, `ws_upgrade`, `close_reason` | the targets of the same names in `fuzz/` of podcrates; podssh's own still build over the re-exports, and podssh removes them |
| podnet | `ws::dial(url, timeout, authorization)` (`cli/cmd/connect.rs`, `cli/cmd/connect_stdio.rs`), a `WebSocketStream` | `ws::dial` keeps podnet's words and hops over `pod_ws::bridge::dial(url, &ws::way(), &Trust::Default, timeout, authorization)`, a `RelaySession`; `connect` closes it with `send_close(1000, "")` |
| podnet | `ws::connect_bridge(url, io, authorization)` | `pod_ws::bridge::connect_bridge(url, &way, &Trust::Default, io, authorization, &metrics)` |
| podnet | `ws::bridge(socket, io, &metrics)` of `cli/cmd/connect_stdio.rs` (a socket of `ws::dial`) | `ws::bridge_session(session, io, &metrics)`, over `pod_ws::bridge` |
| podnet | `ws::bridge(ws, io, &metrics)` (`ws.rs` `serve_websocket`) | `pod_ws::bridge(pod_ws::server::session(socket, Vec::new(), None).with_limits(Limits::TUNGSTENITE), io, &Counted(metrics))`; `Counted` (podnet's) implements `pod_ws::Tally` over `Metrics` |
| podnet | `ws::bridge` of `ws_relay.rs` (a tungstenite socket of the relay) | `ws::bridge` stays, over tokio-tungstenite, for the relay client alone until `pod-relay` |
| podnet | `ws::accept_key`, `ws::DIAL_TIMEOUT`, the dependency `sha1` | `pod_ws::handshake::accept_key`, `pod_ws::bridge::DIAL_TIMEOUT`; `sha1` leaves |
| podnet | `relay_reverse::close_hint` | `pod_ws::close_hint` (`relay_reverse` re-exports it); the row `ws -> relay_reverse` of `scripts/layers-allow.txt` goes |
| podnet | `trust::context().client_config_with(&[], &[b"http/1.1"])` of `ws::dial` | the `pod_tls::Context` of the `Way`; the bridge's dial offers `http/1.1` |
| podnet | `crate::egress::dial` of `ws::dial` | the dialer of the `Way` (podnet's `Egress`) |
| podssh | `vendor/h2` (h2 0.4.20 with Chrome's order of the pseudo-fields for each request) and its line `h2 = { path = "vendor/h2" }` of `[patch.crates-io]` | both go at the tag that carries T-1095: `pod-ws` sends the order of the shape (`connect_with(.., &Shape::browser())`: `:method`, `:authority`, `:scheme`, `:path`, `:protocol`). A request on `Shape::existing` sends the order of h2 (`:method`, `:scheme`, `:authority`, `:path`, `:protocol`). The relay role's HTTP/2 server of `podssh-relay` gives its streams to `podssh_ws::h2_road::duplex`, so it takes pod-h2 too |
| podssh | `h2::decode_header_block` of its `vendor/h2` (`crates/podssh-relay/tests/h2_fallback.rs`) | `h2::decode_header_block` of `pod-h2` (the dependency `h2` of `podssh-relay`, below), the function of `pod_ws::h2::decode_header_block`. `podssh-relay` has no dependency on `pod-ws` |
| podssh | `h2 = "0.4.19"` of `podssh-ws` and `h2 = { version = "0.4.19", optional = true }` of `podssh-relay` | `h2 = { git = "https://github.com/PodUtils/podcrates", tag = "vX.Y.Z", package = "pod-h2" }` (`optional = true` in `podssh-relay`): the code keeps the name `h2`. The trial `adoption/podssh/pod-h2.patch` has the change |
| each consumer | an h2 type that goes to `pod_ws::h2_road` (`duplex`, `Shape::apply`) | the type of `pod_ws::h2` (`pod-h2`), not of the h2 of crates.io; no `[patch]` |
| podssh | `ConnectError::Refused { status: 410, body }` of `start_again` of a carrier (`serve/reverse/carrier.rs`), whose line names a relay and HTTP | `ConnectError::Ended(body)`; podssh's `is_final` (`layered.rs`) adds `Ended(_)`. Each match of `ConnectError` in podssh and podnet has a wildcard arm, so the variant breaks no build |

The adoption trials are `adoption/podssh/pod-ws.patch` and
`adoption/podnet/pod-ws.patch` with their `.run` files.

## The fork of h2

- **Upstream**: the crate `h2` 0.4.20 as crates.io publishes it (SHA-256
  `7d29020232d6aa3fb1daca64c1127cf662cf97f254ae16c18c05b8ab635fc118`,
  the `cksum` of the crates.io index), from hyperium/h2 at
  `b0e890842ac16d3c76836fd4fcc06421acb15fa7` (its `.cargo_vcs_info.json`).
  License: MIT (`vendor/h2/LICENSE`). h2 0.4.21 has no setting for the
  order.
- **The tree**: `vendor/h2` is that crate byte for byte, with the patches of
  `vendor/patches/h2/` applied in order. `scripts/check-vendor.py` (CI)
  compares the two.
- **0001-pseudo-order.patch**: `client::Builder::pseudo_order(&[PseudoField])`.
  The fields that it names come first, in its order; each other field comes
  after them in the order of h2. The default is the order of h2, so another
  user of the fork sees no change. The setting goes to the codec, which
  encodes each HEADERS frame of a request in that order. The patch also adds
  `decode_header_block` (hidden from the docs): it decodes an HPACK block in
  the order of its fields, for a test that reads the wire.
- **0002-package.patch**: the package is `pod-h2` and its library is
  `pod_h2`, so it is not the h2 of crates.io and needs no `[patch]`. No
  example, bench or doctest is built, and `cargo test` runs no test of h2
  (`test = false`): its fixtures are not in the crate. The dev-dependencies
  that its unit tests compile with stay, as `--all-targets` compiles them.
  The clippy of the workspace does not lint the code of h2 (`[lints.clippy]`),
  and `rustfmt.toml` keeps the style of h2 (the defaults of rustfmt).
- **0003-fuzz-docs.patch**: under `--cfg fuzzing` the module `fuzz_bridge`
  of h2 is allowed `missing_docs` with no feature. h2 allows it only with
  the feature `unstable`. The fuzz build has no `unstable`, and the lints of
  a path crate are not capped, so the build of each fuzz target failed.
- **How the workspace uses it**: a member of the workspace, so that
  `cargo publish --workspace` packs it before `pod-ws`. The workspace
  dependency `h2` is the fork (`h2 = { package = "pod-h2", .. }`), so each
  crate (`pod-egress`, `pod-link`, `pod-dns` and more) has the same h2 types,
  and a stream of h2 goes to `h2_road::duplex` with no conversion.
  `pod_ws::h2` re-exports it.
- **`Shape::apply`**: it calls `pseudo_order` with the pseudo-fields of
  `Shape::headers`, in their order. `:protocol` is in no
  browser's list, so it comes last, as Chrome and Firefox send it.
- **To carry it to another version**: download
  `https://static.crates.io/crates/h2/h2-VERSION.crate`, compare its SHA-256
  with the `cksum` of that version in `https://index.crates.io/2/h2`, and
  unpack it into `vendor/h2`. Run
  `git apply --directory=vendor/h2 vendor/patches/h2/*.patch`, and write
  the version and the SHA-256 in `FORKS` of `scripts/check-vendor.py`. When
  a hunk applies with an offset, make that patch again from the unpacked
  crate. Remove a patch only when a release of h2 carries the same change,
  by the command of the patch (T-1347).

## Tests

`cargo test -p pod-ws --all-features`. The tests run on the loopback
(`need_loopback!`) with TLS on ring and certificates minted in pure Rust
(`pod-tls`'s `tests/common/cert_for_test.rs`). No test reads the network
or sets a variable. The browser's HTTP/2 shape is compared, field by
field, with the recorded frames of the test (`h2_road::shape`). The order of
the request's pseudo-fields of each shape is read from the HPACK block on the
wire (`tests/h2_road.rs`,
`the_request_sends_its_pseudo_fields_in_the_order_of_its_shape`; plant
`ws-h2-pseudo-order-not-applied`); a CONNECT
answered 4xx falls back to the upgrade of HTTP/1.1 inside a second, and
the host is remembered (`tests/h2_road.rs`,
`a_refused_connect_falls_back_to_the_upgrade_and_the_session_completes`,
`a_403_on_the_connect_falls_back_to_the_upgrade_within_a_second`).
`serve_reporting` is proved through the ws carrier
of `pod-link`: its listener gets `KeyRefused` from the alert of a client
that refused its key (`tests/ws.rs`,
`the_dialer_refuses_a_listener_of_another_key_and_names_it`; plant
`ws-serve-tls-failure-unreported`). `ConnectError::Ended` shows its words
alone, with its stage and class (`client/ended_tests.rs`,
`an_ended_stream_is_shown_in_its_own_words`; plant
`ws-ended-shown-as-a-refusal`).

## Sources

`SOURCES` lists each imported file with its blob: podssh
`crates/podssh-ws/src` and its tests at `8cd0f2b`, the fuzz targets, and
podnet `src/ws.rs` and `src/relay_reverse.rs` (`close_hint`) at `76ffb5e`.
