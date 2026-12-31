# pod-iroh

Connect two Ed25519 identities over QUIC with iroh 1.6. Each link
uses one stream. A session can open a new link after a loss. The
endpoint can use a relay or a direct UDP path. The caller decides
which client keys to admit. To publish the node's home relay and
other roads, use `pkarr`. For a client with an old ticket, configure
a finder with `Dialer::finding`.

The base is podssh's `crates/podssh-iroh` (PodUtils/podssh@T-162,
PodUtils/podssh@T-163, PodUtils/podssh@T-350, PodUtils/podssh@T-445,
PodUtils/podssh@T-665 and others), with a copy of `iroh-relay` 1.6.0 and
podssh's patch in `vendor/` (see "The fork of iroh-relay"). iroh builds with `tls-ring`, so no aws-lc is in the tree
(`cargo tree -i aws-lc-sys` finds none); the endpoint takes the caller's
provider all the same. The static probe links it and makes an endpoint with
the pure-Rust provider of `pod-tls`.

## Connect to a node

Run on Tokio. Use `Options::new` with your TLS context and resolver.
It selects the default relays, direct access without a proxy, default
trust, a fresh key and no incoming sessions. The default `Udp::Probe`
checks UDP before use. `Udp::On` only checks that a socket can bind.
Use `Udp::Off` to keep traffic on the relay.
Verify the source of the ticket. Its key
selects the peer. This example owns the endpoint and the connection.

```no_run
use pod_iroh::{Dialer, Options, bind, carry, ticket};
use pod_session::{Settings, client::Outcome};
use tokio::io::DuplexStream;

async fn connect(options: &Options, text: &str, app: DuplexStream) -> Result<Outcome, String> {
    let addr = ticket::parse(text)?;
    let endpoint = bind(options).await.map_err(|e| e.to_string())?;
    let dialer = Dialer::new(endpoint, addr);
    let settings = Settings { require_layer: true, ..Settings::default() };
    let result = carry(&dialer, app, settings, |_| {}).await;
    dialer.close().await;
    dialer.endpoint().close().await;
    result.map_err(|e| e.to_string())
}
```

Match `Failure::Refused` before conversion to text if you need to
report an admission failure separately. A refusal during a resume
stops retries. Check `Outcome::Layer(ended)` for `End::GaveUp`.
For a shared dialer, leave the connection open for the other sessions.
Call `forget_refusal().await` before a fresh attempt after a refusal.
It clears a refused connection and keeps a live one.

For a node, set `Options::accepts` and supply a stable `secret` before
`bind`. Use `far::serve` for the session layer or `far::serve_links`
to pass admitted streams to your own handler. The admission function
checks the peer key. `serve_links` and `serve_kept` also take a
`pod_session::Door`. Give them the door that the nodes of your process
share. Call `Door::changed` when the answers of the admission change.

## API

| Module | What |
| --- | --- |
| `endpoint` | `Options { relays, tls, resolve, proxy, trust, udp, secret, accepts, relay_tls, qad_port, quic, tokens }`, `Options::new(tls, resolve)`; `bind(&options)`, `open(&options)` (the endpoint, the answer of the probe of UDP, the arm of QUIC: `Opened { endpoint, udp, quic, kept }`, `quic_lines`); `Udp` (`Probe`, `On`, `Off`, `from_value`); `BindError` (`Proxy`, `Trust`, `Iroh`); `default_relays()`; `UDP_ENV` |
| `client` | `Dialer::new(endpoint, addr)`, `finding(finder)`, `link`, `link_as(lane)`, `moved`, `path`, `connection_id`, `refused`, `forget_refusal`, `close`; `carry`, `carry_heard`; `Failure` (`Refused`, `Failed`); `CONNECT_LIMIT`, `FIND_AFTER`, `RELAY_ONLY`, `WENT_DIRECT` |
| `far` | `serve_links(endpoint, admit, door, serve)` (`serve` gets the client's key and the stream; a no closes the connection, and the caller ends and expires its sessions), `serve(endpoint, settings, budget, open, admit)`, `serve_kept(.., keeper, door)` (a keeper that another road shares, and that says its budget's lines; the `pod_session::Door` that the nodes of the process share). `admit` is asked for each connection and for each session stream on it, and at each `Door::changed()` for each open connection and for the key that opened each session: a no closes the connection with `allow::REFUSED`, ends each session of that key and shuts its target. A session that a handover brought, and one that another road opened, is not asked here |
| `stream`, `share` | `open_session`, `open_lane`, `accept_session`, `Lane`, `Stream`; `share::lease`, `Lease`: one connection to a node for the sessions of a process |
| `ticket` | `parse` (`iroh:TICKET` or iroh's ticket alone), `format`, `of`, `home_relay`, `follow` |
| `keys` | `load(places, place, entropy)`, `load_in`, `Key`, `identity_key`, `fingerprint`, `name`; the places of `pod_identity::file` |
| `allow` | `Allowlist` (`parse`, `read`, `admits`, `grants`, `reaches_target`, `bad_lines`, `bad_lines_said`), with `pod-identity`'s one parser: each form of `pod_identity::KEY_FORMS`, OpenSSH's public line too (T-1406); `REFUSED`, `REFUSED_REASON` |
| `home_relay` | `say_changes(endpoint, say)`: a line when the connection to a home relay ends and iroh dials it again, one for each new cause of a failed dial, and one when it is back, with the time of the gap (PodUtils/podssh#283, ask 4); `Relays::look`, `Status` |
| `relays` | `default_urls` (the operator's relays of `ajam-iroh-relay` in the order of its Worker, then n0's), `default_urls_with(&Table)`, `own_urls(&Table)`, `n0_urls`, `defaults`, `defaults_with(&Table)`, `n0`, `State`, `Table`, `parse_url`, `parse_list`, `select(flag, variable)`, `Source`; `ping`, `ping_kept`, `home(relays, trust, way)`; `ENV` |
| `pkarr` | `Server`, `Choice`, `choice(value)`, `server_for` (n0's server for each list of the default table, call C2422), `n0_relays`, `table_relays`; `publish`, `lookup`, `lookup_with`, `read`; `keep`, `keep_roads` (a node's record, put again as its roads change); `Finder::new(server, trust, way)`; `record::{Roads, Record, packet, quick_name, pinggy_address, tunnel_name, onion_address, opentunnel_name}`; `ENV` |
| `pinggy` | `Address` (`NAME#SHA256:PIN`), `Pin` (`of_spki`, `parse`), `is_name`: the form of a Pinggy address of a record (call C767) |
| `probe` | `udp()`, `round_trip`, `Answer`, `REPORT_LIMIT` |
| `resolve` | `Chain::new(resolve)`: the caller's `pod_core::Resolve` as iroh's resolver |
| `tuning` | `Tuning` (`IROH`, `TUNED`, `from_value`, `config`, `words`; `Default` is the arm of `DEFAULT`), `Congestion`, `WORDS`, `QUIC_ENV` |
| `version` | `ask`, `ask_with`, `notice(relay, words, remedy)`, `refusal(relays, trust, way, remedy)`, `online(endpoint, limit, trust, way, remedy)`, `is_online`, `Answer`, `Offline`, `IROH` |
| `serve` | feature `server`: the server road of a middleware (GitHub #312). `Relay::new(gate)`, `Relay::with(gate, urls, access)`, `serve(stream, head, pending) -> Outcome` (`Up`, `Refused`, `Failed`) for `/relay` on a stream whose head the caller read, `set_urls` (v3 where the relay holds its URLs, else v2 and v1), `urls_of(names, port)` (the URLs of v3 from the names of the certificate on the TLS port), `clients`, `metrics`, `stop(limit)` (a planned stop: each session closes with `1012 relay restarting`); `ping()` for `/ping`; `Gate` (`tokens(secrets)`, `anyone()`, `check`, `check_head`; also iroh-relay's `AccessControl`): a live `ephm1` token of the scope `iroh` as `Authorization: Bearer` or `?token=`, else 401 before the upgrade; `Shut`, `query_token`, `now_ms`; `qad::spawn(socket, tls, rates)`: iroh-relay's QUIC address discovery on the caller's UDP socket, each attempt under the rate bound of its source (`qad::SourceLimit`, `pod_turn::stun::Rates`) |
| `test_relay`, `test_pkarr` | feature `test-relay`: iroh's relay server and a server of pkarr on the loopback; `tls()`, `resolver()`, `way(choice)`, `direct()`, `options()`: the way out of a test; `self_signed(name)`: a certificate and its P-256 key |
| `lossy` | feature `test-relay`: a UDP forwarder on the loopback that drops a seeded share of datagrams and holds the others (`Forwarder`, `Link`), two endpoints with direct UDP through it (`road`, `Road::far_addr`, `Road::paths_around`), and the time from each key to its echo (`echoes`, `Summary`); Linux alone (the far end is on `127.0.0.2`) |

`ALPN` (`podssh/1`), `ALPN_LANES` (`podssh/2`) and `FEATURES` are at the
root. The dialer offers `ALPN_LANES` first. A peer can select `ALPN`
for a connection without lanes. Use `link_as` to choose a lane or
`link` to use the current task's lane.

## Features

No optional feature is on by default.

| Feature | What |
| --- | --- |
| `server` | the server road (`serve`): iroh-relay's feature `server`, `pod-relay-core` (the token), `pod-turn` with `stun` alone (the rate bound). A middleware turns it on |
| `test-relay` | iroh's relay server (`iroh/test-utils`, `iroh-relay/server`), a server of pkarr, the way out of a test and the lossy link on the loopback, for the tests of this crate and of a consumer. A consumer turns it on in `[dev-dependencies]` only; no binary carries it |

## Settings

The crate reads no variable of the environment. The consumer reads its own
and fills these values.

| Value | What |
| --- | --- |
| `Options::tls` | the TLS context of the binary (`pod_tls::Context`): its provider, for QUIC and for the relay's TLS, and the roots of `trust` |
| `Options::resolve` | the resolver of the relay's name and of the proxy's name (`pod-dns`, or `pod_proxy::resolve::System`) |
| `Options::proxy` | the proxy of the relay's dial (`pod_proxy::ProxyChoice`): iroh dials the relay itself and takes a proxy's URL; a choice of the environment is asked for the first relay. HTTP CONNECT (`http://`) or SOCKS5 on TCP; a proxy on a Unix socket or at a command, and an `https://` proxy (iroh would check its certificate for the proxy's address), are refused |
| `Options::tokens` | Supply a URL and a bearer for each relay that needs one. The default list is empty. |
| `Options::trust`, `relay_tls` | the roots of the relay's certificate; a verifier of an embedder or a test |
| `Options::udp` | `Udp::from_value` of the consumer's `PODSSH_IROH_UDP` (`UDP_ENV`) |
| `Options::quic` | `Tuning::from_value` of the consumer's `PODSSH_IROH_QUIC` (`QUIC_ENV`); `None` is the arm `tuned` |
| `Options::secret`, `accepts`, `qad_port`, `relays` | the key, whether the end takes sessions, a port of QUIC address discovery of a test, the relays |
| `way: &pod_ws::Way` | the way out of each request of the crate: `/ping`, pkarr, the question of the version; its user agent goes in each request |
| `relays::select(flag, variable)` | the consumer's `--iroh-relay` and `PODSSH_IROH_RELAY` (`relays::ENV`) |
| `pkarr::choice(value)` | the consumer's `PODSSH_IROH_PKARR` (`pkarr::ENV`) |
| `remedy` of `version` | the consumer's words of what a user does when a relay refuses this iroh |

The TXT name `_podssh` of the record and the ALPNs `podssh/1` and
`podssh/2` are names of the wire of podssh's nodes, which this crate keeps:
podssh is its consumer (call C767).

## Parity

Each part of the source, as it is here:

- [x] the endpoint: no address lookup, the relays given, the proxy of the
  relay's dial (HTTP CONNECT, with the refusal of credentials that iroh
  would send wrong; SOCKS5 through the patched iroh-relay), the resolver
  and the trust of the caller, UDP after a round trip of QUIC address
  discovery, or after a bind, or never;
- [x] the client: a stream of the connection for each link, a new
  connection after a lost one, the node's record asked when the ticket's
  relay does not reach the node, the refusal of a key, the path that
  carried the session;
- [x] the far end: the sessions of each admitted connection, kept across
  links by one keeper, a refused key closed before any stream;
- [x] the lanes: one connection for the sessions of a process, a copy's
  stream below a terminal's, an end of before;
- [x] the tickets, the keys and the allowlist;
- [x] the relays: the table, the flag before the variable, `/ping` and the
  first relay that answers;
- [x] pkarr: the record of iroh with the other roads beside it, its
  signature checked, the server of n0 for n0's relays, a node that keeps
  its record as its roads change;
- [x] QUIC's settings and the arms of the A/B run;
- [x] the question of a refused version, and its notice.

The differences: the way out of each request is a `pod_ws::Way`, and the
proxy of the relay's dial a `pod_proxy::ProxyChoice` (podssh: a
`ProxyChoice` of podssh-ws that read the environment); the resolver is the
caller's (podssh: podssh-ws's chain); the endpoint takes the provider of
the caller's context (podssh: `presets::Minimal`, aws-lc-rs); iroh builds
with `tls-ring` (podssh: `tls-aws-lc-rs`); `Udp::from_environment`,
`Tuning::from_environment`, `relays::from_environment`,
`pkarr::choice_from_environment` and `pkarr::choose` are gone, and
`BindError::Quic` with them (the consumer parses its variable); `far::serve`
says nothing of the budget (podssh: its `told()`); the notice of a refused
version takes the consumer's words; a request of the version question names
the user agent of the way (podssh: `podssh/VERSION`); the Pinggy address of
a record is `pod_iroh::pinggy::Address` (podssh: `podssh_relay::pinggy`);
`tests/proxy_env.rs` reads an environment of its own, and its planted
defect is an endpoint with no proxy, which iroh's own selection gives of
that environment (podssh: it set the process's variables).

The relay dial follows `pod-proxy`'s rule of the schemes: a `socks5://`
proxy gets an address of the relay, which the caller's resolver gives, and
a `socks5h://` proxy gets the name (T-808; podssh's patch sent the name for
both, PodUtils/podssh@T-280).

## Adoption map

| Consumer | Old path | New path |
| --- | --- | --- |
| podssh | `podssh_iroh::{..}` | `pod_iroh::{..}`, the same names |
| podssh | `Options { proxy: ProxyChoice::FromEnvironment, trust, .. }`, `Options::default()` | `Options::new(podssh_ws::tls::context().clone(), podssh_ws::resolve::resolver())` with `proxy = podssh_ws::dial::settings(&ProxyChoice::FromEnvironment, false).proxy` (a `pod_proxy::ProxyChoice::FromEnvironment` of the process's variables), `udp`, `quic`, then `relays`, `trust`, `secret`, `accepts`: one function of podssh-cli (`iroh_way::options`) |
| podssh | `relays::home(relays, trust, &proxy)`, `relays::ping(.., &proxy, ..)`, `relays::ping_kept(.., &proxy, ..)` | `relays::home(relays, trust, &way)`, `relays::ping(.., &way, ..)`, `relays::ping_kept(.., &way, ..)`; the way is `podssh_ws::client::way(&ProxyChoice::FromEnvironment)` |
| podssh | `pkarr::{publish, lookup, keep, keep_roads}(.., proxy, ..)`, `Finder::new(server, trust, proxy)` | the same with `way` (`pod_ws::Way`) |
| podssh | `version::{refusal, online}(.., &proxy)`, `version::notice(relay, words)` | `(.., &way, REMEDY)`, `notice(relay, words, REMEDY)`: podssh keeps its words ("podssh update brings a newer podssh, or --iroh-relay URL names a relay that serves this one") |
| podssh | `keys::load(place, entropy)` | `keys::load(places, place, entropy)`: `podssh_relay::cache::pod_places()`, also in the tests of podssh-cli |
| podssh | `Udp::from_environment()` | `Udp::from_value(var("PODSSH_IROH_UDP").as_deref())` |
| podssh | `Tuning::from_environment()`, `BindError::Quic` | `Tuning::from_value(var("PODSSH_IROH_QUIC").as_deref())` before `Options::quic`, podssh's own error ("the QUIC settings of the iroh road: ..."); `None` is the default arm, not the variable |
| podssh | `relays::from_environment(flag)` | `relays::select(flag, var("PODSSH_IROH_RELAY"))` |
| podssh | `pkarr::choose(relays)`, `pkarr::choice_from_environment()` | `pkarr::server_for(&pkarr::choice(var("PODSSH_IROH_PKARR").as_deref())?, relays)` |
| podssh | the variables, read in podssh-iroh | read by name in podssh-cli, as the test of the manual's facts finds a variable by its quoted name; a unit test compares each name with `relays::ENV`, `pkarr::ENV`, `endpoint::UDP_ENV`, `tuning::QUIC_ENV`. The scan of the facts reads that file only in a build with the feature `iroh` |
| podssh | `far::serve(..)` with podssh's `budget::told()` | `far::serve_kept(.., Arc::new(Keeper::new(deadline).with_tell(told())), door)`, with the door of the process (`ends::Node::door`). `admit` is asked for each session too, and at each change: say the line of a key that connected outside of it |
| podssh | `record.pinggy: podssh_relay::pinggy::Address` | `pod_iroh::pinggy::Address`: podssh's `Address::parse(&address.to_string())` |
| podssh | `resolve::Podssh` | `resolve::Chain::new(resolver)` |
| podssh | `iroh` with `tls-aws-lc-rs` in podssh-cli's dependencies (the types) | no TLS feature: this crate takes `tls-ring`, and the endpoint takes podssh's provider. podssh-cli takes `pod-ws` too, for the type of the way |
| podssh | `crates/podssh-iroh/tests/`, `vendor/iroh-relay`, `vendor/patches/iroh-relay`, the `[patch.crates-io]` of its root | the tests of this crate; the fork and the `[patch.crates-io]` of podcrates' root. podssh keeps a `[patch.crates-io] iroh-relay` of its own (a `[patch]` of a git dependency does not reach its consumer): `{ git = "https://github.com/PodUtils/podcrates", tag = "vX.Y.Z" }`. Cargo finds the package in `vendor/iroh-relay`, which the workspace of podcrates excludes (measured, T-810). The lock then names that git source: podssh's scan of the patches (`scripts/repo_scans.py`) takes it |
| podssh | its plants `t445-record-no-derp`, `t611-name-not-read`, `t665-quic-unset`, `t666-share-while-made` | the plants of this crate (`scripts/plants/iroh-*`): the files that they change are here |

## The fork of iroh-relay

- **Upstream**: the crate `iroh-relay` 1.6.0 as crates.io publishes it
  (SHA-256
  `4fe759bdaf2395995b4ae7411c8a6cd2e80cf52da9bb346cccc743228593d0f6`, the
  `cksum` of the crates.io index), from n0-computer/iroh at
  `9432590936f1bb9b7ad6d3933d5584c0da1478fd` (its `.cargo_vcs_info.json`). License: MIT OR Apache-2.0, with the
  BSD-3-Clause notice of the code that it took from Tailscale
  (`LICENSE-BSD3`).
- **The tree**: `vendor/iroh-relay` is that crate byte for byte (but
  cargo's marker `.cargo-ok`), with the patches of
  `vendor/patches/iroh-relay/` applied in order. `scripts/check-vendor.py`
  (CI) compares the two.
- **0001-socks5-proxy.patch** (podssh's patch at `0370b0b`, `SOURCES`;
  T-280): the relay dial through a SOCKS5 proxy, and reqwest's feature
  `socks`. It is in the fork because iroh-relay dials a relay through HTTP
  `CONNECT` only. The defect without it:
  `cargo test -p pod-iroh --all-features --test proxy_env socks5` fails (no
  tunnel within 60 s). The patch no longer changes the debug line of the
  proxy URL: iroh-relay 1.5.0 masks the password of that URL itself (T-1103).
- **0002-socks5-resolves-here.patch** (T-808): a `socks5://` proxy gets an
  address of the relay from the client's resolver. The defect without it:
  `cargo test -p pod-iroh --all-features --test proxy_env
  a_socks5_proxy_without_h_gets_the_relay_s_address` fails (plant
  `iroh-socks5-sends-the-name`).
- **0003-ring-provider-deprecated.patch** (T-3232): an `allow(deprecated)`
  on the two calls of `rustls::crypto::ring::default_provider` that the
  library builds (`src/tls.rs`, `src/server/testing.rs`). rustls 0.23.48
  deprecates that function. The defect without it: with rustls 0.23.48,
  `cargo clippy -p pod-iroh --all-targets --all-features -- -D warnings`
  prints two `deprecated` warnings of `iroh-relay` (`src/tls.rs`,
  `src/server/testing.rs`). `-D warnings` does not apply to a crate out
  of the workspace, so the warnings stay in each log of CI.
- **0004-qad-socket-and-admit.patch** (T-3109): iroh-relay's QUIC server of
  address discovery binds its own address and answers each attempt. The
  patch adds `QuicConfig::from_socket` (a socket that the caller bound, as
  `RelayConfig::from_http_listener` is for TCP) and `QuicConfig::admit`, a
  `QuicAdmit` hook that the accept loop asks with the source address of
  each attempt; a refused attempt is ignored (no packet). The defect
  without it: `cargo test -p pod-iroh --all-features --test serve_qad`
  does not build (no `QuicConfig::from_socket`, no `QuicAdmit`), so the
  middleware cannot bind 7842/udp itself or bound a source.
- **What the patches do**: the relay dial (`dial_url_proxy`) spoke HTTP `CONNECT`
  only. A `socks5://` or `socks5h://` proxy gets the exchange of RFC 1928,
  with no TLS of its own: for `socks5h://` the relay's name with the
  address type 3, for `socks5://` an address of the relay from the
  client's resolver (as curl and `pod-proxy` take the schemes), the
  user and password of RFC 1929 from the URL, the reply read to its end,
  and on reply 8 one more connection with an address; 10 s for the
  exchange; port 1080 when the URL names none. reqwest's feature `socks`
  is on, so that iroh's HTTPS probe of the relays goes through the same
  proxy. `tests/proxy_env.rs` proves it.
- **How the workspace uses it**: `[patch.crates-io]` of the root
  `Cargo.toml`; `exclude` keeps it out of the workspace, so its tests and
  their dependencies are not the workspace's. Only `pod-iroh` builds it.
- **To carry it to another version**: download
  `https://static.crates.io/crates/iroh-relay/iroh-relay-VERSION.crate`,
  compare its SHA-256 with the `cksum` of that version in
  `https://index.crates.io/ir/oh/iroh-relay`, and unpack it into
  `vendor/iroh-relay` (remove `.cargo-ok`). Run
  `git apply --directory=vendor/iroh-relay vendor/patches/iroh-relay/*.patch`,
  and write the version and the SHA-256 in `FORKS` of
  `scripts/check-vendor.py`. When a hunk applies with an offset, make that
  patch again from the unpacked crate, so that each patch applies with no
  offset. Run the command of each patch on the crate with no patch: drop a
  patch only when its command passes. Move the
  ranges of `iroh` and `iroh-dns` in this crate, and run
  `cargo update -p iroh -p iroh-relay`. An iroh that asks for another
  iroh-relay leaves the patch unused: cargo says so, and the SOCKS5 test of
  `tests/proxy_env.rs` fails.

## Tests

`cargo test -p pod-iroh --all-features`: 76 tests, each with its name of
the source. The unit tests: the credentials of a proxy, the probe of UDP
against iroh's relay server, the arms of QUIC, the record and its checks,
the choice of a server of pkarr, the notice of a refused version.
`tests/road.rs` (a session through a stand-in CONNECT proxy and the relay,
20 MiB each way), `tests/new_address.rs` (the client's tunnels go silent
in an echo of 8 MiB and its new address has no network for 45 s: the
session resumes whole, and the lines of the home relay come),
`tests/share.rs` (the lanes), `tests/tickets.rs` (iroh's
own ticket and the allowlist), `tests/keys.rs`, `tests/relays.rs` (the
order of the relays, `/ping`, SOCKS5 with a password),
`tests/proxy_env.rs` (`ALL_PROXY` alone, SOCKS5 by name for `socks5h://`, by address for `socks5://`),
`tests/pkarr_lookup.rs` (a node that moved, a forged record, iroh's own
client of pkarr), `tests/record_roads.rs` (a record with each road, a
client with the node's key alone over the stand-in DERP server of
`pod-derp`), `tests/version.rs`. Each runs on the loopback.

## Sources

`SOURCES` lists each file of podssh at `0370b0b` and the file that it
became.
