This file holds the entries of milestone M3: the transit carrier, the WARP
adapter and the Cloudflare adapter. Each crate follows the procedure of
`docs/design.md`, section 8.

# T-027: `pod-transit`: the transit relay carrier

**Source:** `docs/design.md`, section 4 (M3).
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A wormhole needs a direct or relayed stream after its rendezvous.

## Premise

- Read: `PodUtils/podssh:crates/podssh-relay/src/transit/` (1,013,
  without `link.rs`, which goes to `pod-session`); tests `transit` and
  `transit_server/`.

## Approach

The procedure of `docs/design.md`, section 8, with the transit server of
the tests.

## Prove

```sh
cargo test -p pod-transit
sh scripts/agent/check.sh
```

## Start condition

T-020 and T-022 are done.

## Done

2026-11-14. Commits `e3a15c6` (the import of
PodUtils/podssh:crates/podssh-relay/src/transit at `b9c04657`, frozen
there for the move: PodUtils/podssh#248, PodUtils/podssh@T-684),
`0a10589` (the edition), `599a087` (the adaptation), `fc15b29` (the
plants), `229925f` (the README, the workspace, the static probe) and
`d11f159` (the adoption trial); calls C598 to C600.

- `crates/pod-transit`: `Config` (the relay, the caller's `pod_ws::Way`,
  the trust, the bounds, the events), `Dialer`, `carry`, `carry_heard`,
  `far::{Node, dial, serve, serve_kept}`, `meet` with its sans-IO steps
  (`answer`, `peer_nonce`, `take_line`), `token::{Keys, Side, line}`,
  `setting(variable, value)`, `default_url()` of `pod-services`, `Failed`
  with a stage and a class. No variable of the environment, no output, no
  process state.
- Tests: `cargo test -p pod-transit --all-features` with
  magic-wormhole-transit-relay 0.5.0 of `scripts/ci/wormhole-servers.txt`
  and `POD_WORMHOLE_TEST_SERVER=required`: 8 unit tests and the 5 loopback
  tests of podssh passed (1 MiB each way; a session that moves to another
  road when the relay stops; one side never paired; a side that knows the
  token alone refused; two clients never taken for the node); 2 live
  tests ignored (`live.yml`). `scripts/ci/mailbox-tests.sh` runs them on
  each push.
- Plants (group `transit`): `transit-same-side` (podssh's), and
  `transit-proof-any-role`, `transit-hello-own-part`,
  `transit-refusal-echoes`, `transit-answer-unbounded`; each applied by
  hand, failed its test with its EXPECT text, and was removed;
  `sh scripts/plant-each.sh --apply`: 0 stale.
- `cargo clippy -p pod-transit --all-targets --all-features -- -D warnings`,
  `cargo doc` of the crate with `-D warnings`, `cargo clippy -p static-probe`:
  clean.
- The adoption trial: adoption/podssh/pod-transit.patch, `.run` and
  `.commit` (`b9c04657`). On a scratch copy of podssh at `b9c04657` with
  the patch and each podcrates dependency on this tree:
  `cargo check -p podssh-relay --features croc --tests` and
  `cargo check -p podssh-cli --lib --tests` passed with no warning;
  rustfmt and podssh's record check passed; `adoption.yml` runs the whole
  `.run` in CI. podssh must: take the tag of the release (each
  podcrates tag of the patch is `v0.49.0`); make `transit/mod.rs` the glue
  (re-exports, `ENV`, `Say`, `setting`, `config`); pass a `Config` to
  `far::Node`, `Dialer::new` and `far::dial` (`node_transit.rs`,
  `doctor/carriers.rs`); map a link's `Failed` to its words
  (`ssh/roads.rs`); remove `tests/transit.rs`, `tests/transit_server/`, the
  plant `t436-transit-same-side` and `transit-live.yml`; fix the citations
  of its record (PodUtils/podssh:TODO/mesh.md, PodUtils/podssh:TODO/ssh.md).

# T-028: `pod-warp`: the WARP adapter

**Source:** `docs/design.md`, section 4 (M3); podnet's ruling "Shared
crates" of 2026-11-05.
**Category:** feature
**Milestone:** M3
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

podnet's WARP adapter (registration, MASQUE over HTTP/2 and HTTP/3, the
WireGuard leg, TCP and UDP inside, rules, endpoint order and scan, proxy,
forward, nc, TUN) moves to podcrates. podssh's WARP road retires onto it.

## Premise

- Read: podnet `PodUtils/podnet:src/warp/` (14,501 lines, 21 files);
  without `ip.rs`, `wg.rs`, `quic.rs` (M2), `up.rs`, `export.rs`,
  `ssh_config.rs` and the backends of `warp run` (they stay in podnet):
  about 10,000 lines.
- `src/warp/` uses podnet's `exit` (23 times), `decisions` (15), `fetch`
  (14), `state`, `instances` and `hop`: the failures, the observer and
  the HTTP client of `pod-core` and `pod-proxy` take their place.
- Read: podssh `PodUtils/podssh:crates/podssh-warp` (5,469; its stand-in
  edge and API stand-in go to `pod-testkit`).
- podnet holds `src/warp/` to fixes from `7c5f87e`, but `wg.rs` and `wg/`
  (taken as `pod-wg`) and `quic.rs`, `up.rs`, `export.rs` and
  `ssh_config.rs` (they stay in podnet) (PodUtils/podnet#449). podnet
  accepts the cut of `docs/design.md`.

## Approach

The procedure of `docs/design.md`, section 8; the stand-ins give
loopback tests of the registration, the proxy, the forward and nc; the
live checks move to `live.yml`.

The identity of another uid (PodUtils/podnet#413, ask 9;
PodUtils/podnet@T-173): podnet refuses a WARP identity that another uid
owns, with exit 78. The identity loader of the crate reads such an identity
only with the consent of the caller (podnet's variable
`PODNET_FOREIGN_IDENTITY=allow`, given as a setting: the crate reads no
variable) and only at a path that the caller names; it keeps the check of
the mode and the owner. A test for each case.

A pinned front door (PodUtils/podnet#413, ask 10;
PodUtils/podnet@T-169): podnet tries the IPv6 front door first on a host
with no IPv4 default route. The door selection of the crate takes a pinned
`HOST:PORT` from the caller (podnet's `--masque-endpoint` and its variable)
and skips the order, so that an IPv6-only host pays no failed IPv4 connect.
A test of the pinned door and of the order without it.

A WARP session as a network of the caller (PodUtils/podnet#449;
PodUtils/podnet@T-057): the crate gives a session as a `Dial` (TCP streams
and names inside) and as `Datagrams` (UDP), so that podnet's registry,
router, groups and `--egress` take WARP as one more network. About twenty
podnet entries wait for it (among them PodUtils/podnet@T-095,
PodUtils/podnet@T-097 and PodUtils/podnet@T-101). The `Dial` and the
`Datagrams` of `pod-core` are enough: podnet implements its own
`podnet_core::network` traits over the types of the crate
(PodUtils/podnet#452).

The lint of shadowed rules (PodUtils/podnet#449, PodUtils/podnet#433;
PodUtils/podnet@T-242): `warp proxy -r` and `--rules` call the same lint
as podnet's netns rules (`podnet_netns::rules::shadow::check`): a shadowed
`reject` is an error (exit 64) unless the caller allows it. The crate
cannot depend on a podnet crate: the rules of `src/warp/rules.rs` take the
lint as a function of the caller, and podnet passes its
`shadow::check` (PodUtils/podnet#452: the lint stays in podnet).

## Prove

```sh
cargo test -p pod-warp --all-features
sh scripts/agent/check.sh
```

## Start condition

T-019, T-023, T-024 and T-026 are done.

## Done

2026-11-12, partial: the first part. Commits `601571e` (the import of
PodUtils/podnet:src/warp at `e046560` and
PodUtils/podssh:crates/podssh-warp at `562751d`), `39cbdde` (the edition), `133f97a` (the adaptation),
`1f184f3` (the static probe and the fuzz target), `c732690` (the plants);
calls C135 to C142. The rest is T-335 (podnet's stack of `ip.rs`), T-336
(the relay leg), T-337 (HTTP/3, WireGuard, the carry), T-338 (the proxy,
the forward, nc, the L4 door) and T-339 (`Live`, TUN, routes, the live
step of `live.yml`, the adoption trials and the hand-off of the freeze).

- `crates/pod-warp`: the registration through the caller's
  `pod_proxy::Client` (each base in turn, a `POST` final), the account
  calls, the device hints; podssh's pure-Rust P-256 identity in podnet's
  file form; the identity file with its lock, its record `created`, the
  check of the owner and the mode, and the consent of the caller for a
  file of another uid (ask 9); the doors in order on the caller's routes,
  or a pinned `HOST:PORT` (ask 10); MASQUE over HTTP/2 through the
  caller's `Dial` and provider, with the key of the front door pinned and
  the record read again on a new key; `WarpNet`, the stack of
  `pod-netstack` over a session as a `Dial` (names inside the tunnel) and
  as `Datagrams`; the rules of the proxy with the lint as a function of
  the caller. The README has the API, the settings, the parity list with
  podnet and podssh, and the adoption map.
- `pod-testkit`: `stand::warp` (the stand-in API) and the feature `masque`
  (the HTTP/2 and capsule part of the stand-in edge).
- `cargo test -p pod-warp --all-features`: 57 unit tests, 6 of
  `tests/net.rs`, 8 of `tests/register.rs` (as root, with the foreign
  owner of a real `chown`), 1 live test ignored; `net` and `register`
  passed 5 runs in a loop. Each item of the Approach and its test is in
  the table "The tests" of `crates/pod-warp/README.md`.
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`,
  `cargo fmt --all --check`, `python3 -I scripts/check-size.py`,
  `scripts/check-probe.py`, `scripts/check-design-paths.py`: pass. The
  static probe for `x86_64-unknown-linux-musl` builds and
  `scripts/check-static.sh` passes; its line reads "pod-warp: an SPKI of
  124 characters, a packet of 6 bytes, 1 rules, a session unavailable".
- Plants: `warp-pin-unchecked`, `warp-foreign-owner-taken`,
  `warp-pinned-door-ordered`, `warp-post-retried`; each failed its test
  here.
- The fuzz target `warp_capsule` with 4 seeds:
  `cargo test --manifest-path fuzz/Cargo.toml --lib`, 9 passed (each
  target on its seeds and their mutations).
- Not run here: the live test (the egress of this sandbox reaches no WARP
  endpoint; T-339 adds its step), the CI of the push, the adoption trials.
- Before the release: the main session reserves the name `pod-warp` on
  crates.io if it is not reserved.

2026-12-29. Commits `601571e0b`, `133f97a48`, `1f184f3f3`, `c732690e3`. T-335 to T-339 have the other parts. Tests: `a_varint_and_a_capsule_read_back`, `the_api_bases`, `live_register_connect_and_trace`. The `ci` run 51953414186 on `94f32ef08` (v0.98.1) passed. The `live.yml` run 47252651682 passed the live test of `pod-warp`.

# T-029: `pod-cloudflare`: the edge client, the tunnel and the quick tunnels (the base of podnet)

**Source:** `docs/design.md`, section 4 (M3); podnet's ruling "Shared
crates" of 2026-11-05.
**Category:** feature
**Milestone:** M3
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

podnet's Cloudflare tunnel (QUIC, HTTP/2, Cap'n Proto RPC, the legs, the
race, ingress, the quick tunnels) is one adapter of podnet and moves to
podcrates.

## Premise

- Read: podnet `PodUtils/podnet:src/cloudflare/` (3,956),
  `src/tunnel.rs` (1,599), `src/race.rs` (257), `src/edge_h2.rs` (1,736),
  `src/edge_discovery.rs` (314), `src/quicktunnel.rs` (892),
  `src/config.rs` (1,207), `src/proxy.rs` (2,034), the edge side of
  `src/ws.rs`: about 11,700 lines.
- `src/proxy.rs` dispatches the streams of the edge to podnet's
  services: a `ServiceDispatch` trait.
- Read podnet at `a026974` or later (PodUtils/podnet#418): its layer cuts
  made `src/cloudflare/rpc.rs`, `src/config.rs` and `src/quicktunnel.rs`
  re-export items that moved to podnet's own modules (`hop::Refused`,
  `ingress::RULE_KEYS`, `report::Refusal`), and the origin dial of
  `src/proxy.rs` is `origin::dial::dial`.
- A test of `src/cloudflare/http2.rs` reads `tools/header-oracle.txt` of
  podnet; the pin of cloudflared and its watch move with the crate.
- podnet holds `src/cloudflare/`, `src/tunnel.rs`, `src/race.rs`,
  `src/edge_h2.rs`, `src/edge_discovery.rs`, `src/quicktunnel.rs`,
  `src/config.rs`, `src/proxy.rs` and the edge side of `src/ws.rs`
  (`serve_websocket`, `forward_path`) to fixes from `7c5f87e`
  (PodUtils/podnet#449). podnet accepts the cut of `docs/design.md`.
- A fix in the frozen files to port at the import (PodUtils/podnet#460,
  podnet `28da113`): a comment of a test in `mod tests` of
  `src/tunnel.rs`, near the assert of `limit(LegKind::QuicDirect)`, names
  `PodUtils/podnet:docs/tunnels.md` in place of `README.md`.
- podnet's `tunnel --inspect` (PodUtils/podnet#435,
  PodUtils/podnet@T-244) captures each exchange beside the copy helpers of
  `forward_http` in `src/proxy.rs`: a ring, redaction by default, a replay
  over a socket of mode 0600.
- PodUtils/podnet#482 (after podnet's take of `pod-relay`): podnet's
  `ws_relay::meter` takes the limits of the pool document; the edge leg of
  the tunnel (`PodUtils/podnet:src/edge_h2.rs`, frozen for this crate)
  still counts the constants. The import takes the limits of the relay
  (`RelayBudget::meter_for` of `pod-relay`) for the edge leg; podnet sends
  no fix of the frozen file for it.

- podnet's fuzz run 43590953876 found a panic in `Reader::bytes` of
  `src/cloudflare/capnp.rs`: a byte list past its segment, from input of
  the Cloudflare edge (PodUtils/podnet#555, item 2; the crash input is in
  that issue). podnet fixes it in its frozen file and names the commit
  on #156: the import takes that fix, with a bound check of each reader
  of a list and the crash input as a test.
- A fix in the frozen `src/tunnel.rs` to port at the import
  (PodUtils/podnet#603, COORD-097 of podnet, podnet `eb23c379`): the leg
  `quic+warp` reconnects when its WARP session closes
  (`EndpointSource::closed` reads the session each 2 s; the reactor takes a
  closed session as a lost connection). `WarpLink` and `EndpointSource`
  moved to `src/tunnel/warp_targets.rs`: the import reads `src/tunnel.rs`
  and `src/tunnel/warp_targets.rs` at `eb23c379` or later.

## Approach

The procedure of `docs/design.md`, section 8, with podnet's files only.
The copy of `forward_http` gives the caller a hook on each exchange, so
that podnet's `tunnel --inspect` stays podnet's (or the crate takes the
capture, if podnet's code of it is in the cut at the import).

## Prove

```sh
cargo test -p pod-cloudflare --all-features
sh scripts/agent/check.sh
```

## Start condition

T-019, T-026 and T-028 are done.

## Correction

2026-11-17, steps 1 and 2 and the start of step 3 (commits `8ce8965`
to `c8b50fd`): `crates/pod-cloudflare` builds in the workspace, from podnet
at `600509d` (it holds `eb23c379` and `54637d9`); `SOURCES` names 31 files
(`check-sources.py`: 0 changes). Its 184 unit tests pass, each with its
name; clippy of the workspace and `cargo deny` pass (new: `anyhow`,
`uuid`). The seams of `src/host.rs`: `Host` (the TLS context, the dial, the
resolver, the observer, in place of podnet's globals), `ServiceDispatch`
(podnet's own services stay in podnet), `SystemSrv` (the SRV lookup of the
system), `WarpSessions` (the leg `quic+warp`, with its reconnect of
PodUtils/podnet#603), `EdgeRelay` (the leg `http2+relay`, with the budget of
`pod-relay`, PodUtils/podnet#482), `Settings` (in place of `PODNET_EDGE`,
`PODNET_UDP`, `PODNET_VERIFY_STRICT`, `PODNET_READY_TIMEOUT`), and
`proxy::Runtime`. The bound check of `capnp.rs` (PodUtils/podnet#555) is in
with its crash input as a test; the comment of PodUtils/podnet#460 is in;
the header oracle is `tools/header-oracle.txt`. Seven tests stay in podnet
with their code (the shares, the forms, the local specs).

2026-11-17, step 3 (commits `d3d0f95` to `93efcda` on `main`): each
public fallible function gives a `pod_core::Failure` (`src/fail.rs`; no
`anyhow`); a refusal of the edge is a failure at the stage
`EdgeRegister`; the lines for a user are events of `Host.report`; the words
of a consumer are `Settings::words` (`Words`: the defaults name no consumer)
and `Settings::forward_path` (default `/__podnet/ws`, so podnet's wire stays);
`Metrics::with_prefix`; the verifier that accepted each certificate is
gone: `noTLSVerify` takes `Host.origin_no_verify`, a configuration of the
consumer, and with none the dial fails (stage `Tls`, class `Policy`), so
the scan `no_permissive_verifier` of `pod-tls` passes again; `Host.relay`
goes to the leg `http2+relay` alone; the comments hold no issue numbers.
The text of the exception that the client sends the edge for a method that
it does not serve says "by the client" in place of "by podnet". 190 tests;
the clippy of the workspace passes.

Open, in order:

2026-11-17, more (commits `30d8d5d` to `5e11e2b`): the four last lines
for a user are events (`edge.discovery`, `config.quick`, `tunnel.reconnect`,
`tunnel.register`) through the forms `checked_targets_with`,
`load_file_with` and `register_retrying_with`; the nine fuzz targets of
podnet's names are in `fuzz/` (`fuzz/src/targets/cloudflare.rs`), with
their seeds written as files and the crash input of PodUtils/podnet#555;
four plants of the group `cloudflare` are caught (the bound check of a
capnp list, `noTLSVerify` with no configuration, the relay on each leg, the
relay of the host on a direct leg). 192 tests.

2026-11-17, more (commits `600f312` to `dc623e0`): podnet's
`tests/quick_tunnel_standin.rs` and its stand-in (the API of the quick
tunnels, an HTTP/2 edge with `registerConnection`, the front, a test CA, a
CONNECT proxy) drive the library: 12 tests keep their names, an event in
place of a log line, a class in place of an exit code,
`TunnelHandle::shutdown` in place of SIGTERM. The tests of podnet's command
line, flags, API, trust, egress, signals and services stay in podnet.
`crates/pod-cloudflare/README.md`: the API, the settings, the parity list,
the adoption map. `examples/static-probe/src/cloudflare.rs`: a message of
Cap'n Proto and a named tunnel against a closed edge. Two defects of the
split of step 3, found by the moved tests, are fixed: the items of
`edge_h2` that podnet calls are public again, and the HTTP/2 reactor waits
for its aborted connection at a shutdown (a test failed one run in two).
204 tests. Findings: T-842 (the QUIC leg at a shutdown), T-843 (the probe's
`main.rs` at the limit).

- Step 3, the rest, is done: the comments in ASD-STE100 (three commits;
  comments only, a script compared the code with the comments taken out;
  six comments that were wrong are right now; finding T-853). podnet has no
  `tunnel --inspect`, so no hook is needed. The watches that podnet ran are
  T-849.
- Step 6 is done (the README); the adoption map in it: podnet reads its
  `PODNET_RESOLVE` pins into the resolver, hides `Config::secrets` itself,
  adds its counters of decisions to the metrics text, calls the `_with`
  forms of `load_file` and `checked_targets` with its report, sets `Host.relay` for
  `--transport relay`, gives its words (`Words`) and the prefix `podnet` of
  its metrics, and passes its own configuration with no check in
  `Host.origin_no_verify` for `noTLSVerify`.
- Step 7 is done locally (10a97fbb8 to 41095d601): five changes of the API for
  podnet's glue (`Metrics::with_extra` and `TunnelBuilder::metrics`; the
  stand-in as the feature `standin`; `Metrics` is a `pod_ws::Tally`;
  `standin::quic::local_pair`; a reset in the TLS handshake in the words of
  `fail::tls_text`), `scripts/adoption.sh` points each manifest of the
  consumer to the tree, and the trial `adoption/podnet/pod-cloudflare.*`
  (podnet `7fe60e0`, 24 steps) passes: 967 tests, 1 ignored. Its run moves
  podnet's lock to webpki-roots 1.0.12 first. The `adoption` workflow of
  `main` must pass it; then the hand-off of the first tag with the crate
  (podnet moves each podcrates tag to it). Findings: T-849, T-850; to
  podnet at that hand-off: each error line uses `chain_text` (a failure of
  the crate holds the words of its causes); the classes Protocol, Policy
  and Unsupported (76, 79, 80) are not in its manual of exit codes; two
  comments of its `live.yml` name tests that moved. Then T-030 (podssh's
  quick tunnels).
- To podnet at the hand-off: its `src/proxy.rs` has a stray doc comment
  over `a_built_in_body_of_no_known_size_is_streamed` and a dangling comment
  at its end; and its `http2::connect` and `TlsH2Stream` dialled the edge
  over plain TCP, past the proxy, with no caller (not imported).

## Done

2026-11-17: podnet took `pod-cloudflare` with `v0.69.0` at `00b54ff` (its T-423): the crate holds the edge client, the named tunnel and the quick tunnel, and podnet keeps its glue (`crates/pod-cloudflare/README.md`). The trial `adoption/podnet/pod-cloudflare.*` is removed. `crates/pod-cloudflare/SOURCES` takes the block at `00b54ff`; the one change before it (`7eca389`, `dial` and `dial_again` of podnet's `src/ws.rs`, its client side) needs no port, and `check-sources.py` gives 39 files, 0 changes. What stays has its own entry: the pin of cloudflared (T-851), the two `Protocol` types (T-853), podssh's quick tunnels (T-030).

# T-030: `pod-cloudflare`: podssh's quick tunnels onto the edge client

**Source:** `docs/design.md`, section 8, step 5.
**Category:** feature
**Milestone:** M3
**Priority:** P1
**Effort:** M
**Status:** partial

## Problem

podssh makes quick tunnels for the WebSocket visitors of a node with its
own code over HTTP/2 and noq (`PodUtils/podssh:crates/podssh-relay/src/quick/`,
6,180 lines).

## Premise

- Read: `quick/` changed 36 times in the last 50 commits of podssh.
- Tests: 12 files `PodUtils/podssh:crates/podssh-relay/tests/quick_*.rs`
  and `http_road_quick`.

## Approach

Each capability of `quick/` that the base does not have, with its tests;
the parity list; the trials of podssh and podnet.

## Prove

```sh
cargo test -p pod-cloudflare --all-features
sh scripts/agent/check.sh
```

## Start condition

T-029 is done.

## Done

2027-01-01 (partial), commits `0b31ff657` to `29da10b06`, `06f935a92` to `00778ba38` with T-030 in their message. `tunnel::start_quick` is the quick node, proven with a stand-in on the loopback; `crates/pod-cloudflare/PODSSH.md` maps the calls of podssh. What is open: the one live request got HTTP 403 at the provisioning, so no live tunnel is proven, and the take of podssh and podnet.

# T-113: `pod-cloudflare`: the connector of the fleet, part 1: remote config, readiness, drain, revoked token, Access JWT, colos (GitHub #35)

**Source:** GitHub #35 (A-N-02, A-N-03, A-N-06, A-C-01, A-C-02, A-C-07)
**Category:** feature
**Milestone:** M3
**Priority:** P1
**Effort:** L
**Status:** open

## Problem

The clauses of A-N-02, A-N-03, A-N-06, A-C-01, A-C-02 and A-C-07 are in the code that `pod-cloudflare`
holds. The owner, 2026-11-09: they wait until after the first release on crates.io.

## Premise

- Read: PodUtils/podnet `src/edge_h2.rs` acks a push and applies nothing; `src/metrics.rs` counts;
  `--metrics`, `--grace-period` and `--post-quantum` are refused in `src/cli/argv.rs`.
- Not measured: the clauses.

## Approach

Apply a remote config (HTTP/2 push, QUIC `UpdateConfiguration`) and refuse it with a local config. State
for `/ready` and `/metrics` (the listener is T-103). A drain at SIGTERM. A revoked token gives exit class
Revoked (T-101). Honour `originRequest.access` (a JWT against the team keys, else 403). Four connections in
two colos or more on TCP 443, and a lost one replaced.

## Prove

```sh
cargo test -p pod-cloudflare --all-features
```

## Start condition

T-029 is done, and the first release on crates.io is done (the owner, 2026-11-09).

# T-114: `pod-cloudflare`: the connector of the fleet, part 2: several tunnels, pools, a Workers runtime ingress, VPC allow list, rate and meter, post-quantum (GitHub #35)

**Source:** GitHub #35 (A-X-27, A-N-14, A-X-06, A-C-06, A-X-26, A-N-16)
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** L
**Status:** open

## Problem

The clauses of A-X-27, A-N-14, A-X-06, A-C-06, A-X-26 and A-N-16 are in the code that `pod-cloudflare`
holds. The owner, 2026-11-09: they wait until after the first release on crates.io.

## Premise

- Read: PodUtils/podnet `src/cli/argv.rs` refuses `--post-quantum`. rustls gives X25519MLKEM768 through
  aws-lc-rs; aws-lc-sys on i686, arm, loongarch64 and powerpc64le musl is unproven (`docs/design.md`,
  section 7).
- Not measured: the clauses.

## Approach

Several tunnels in one process, each with its own token and metrics, and an upgrade with no downtime. A
pool service in the ingress (several origins, a health check, one retry). The Host header form, the path
rewrite and the Unix origins of a Workers runtime. A Workers VPC allow list of local targets. A rate limit
and a byte meter for each hostname. A hybrid post-quantum group on the edge legs, with a switch: T-2102 (GitHub #294)
gives the group with no wait for this start condition.

## Prove

```sh
cargo test -p pod-cloudflare --all-features
```

## Start condition

T-029 is done, and the first release on crates.io is done (the owner, 2026-11-09).

# T-115: `pod-warp`: the rate of `quic+warp`, team enrolment with a service token, a Mesh node in user space, posture (GitHub #35)

**Source:** GitHub #35 (A-N-10, A-N-08, A-C-03, A-C-05, A-C-11)
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** L
**Status:** open

## Problem

The clauses of A-N-10, A-N-08, A-C-03, A-C-05 and A-C-11 are in the code that `pod-warp` holds. cfb
measured `quic+warp` at 37 % (GET) and 22 % (POST) of direct `quic`.

## Premise

- Read: the asks. PodUtils/podnet@T-003 is blocked: it waits for a captured exchange of the official
  client.
- Not measured: a Mesh node.

## Approach

One MASQUE session for each edge connection and a faster receive path (GET and POST at 50 % or more of
direct `quic`). Enrolment in a Zero Trust team with a service token. A Mesh node in user space with no TUN
and no route change. Device posture results. The live steps wait for test accounts (ruling of 2026-11-09);
each clause keeps its offline test.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Start condition

T-028 is done, and the captured exchange of PodUtils/podnet@T-003 exists.

# T-116: The live and bench workflows of the tunnel with a test account (GitHub #35)

**Source:** GitHub #35 (A-N-01, A-N-09, A-N-15, A-C-12, A-X-23)
**Category:** measurement
**Milestone:** M3
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

cfb accepts the tunnel only from live runs with a test account, and wants a weekly bench of each leg.

## Premise

- Read: the asks. The owner, 2026-11-09: no test account now.
- Not measured: a live run.

## Approach

The steps of A-N-01, A-N-09, A-C-01 and A-C-06 in `live.yml`. A weekly bench of each leg against
`cloudflared`, with `bench.json` holding leg, Mbit/s, CPU percent and date.

## Prove

```sh
gh workflow run live.yml
```

## Start condition

T-029 is done, and the owner gives test accounts as CI secrets (not now, 2026-11-09).

# T-359: `pod-warp`: the stand-ins of each push and one live run each week

**Source:** `docs/live-calls.md` ("The crates of the import and of the
plan"); call C150.
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

`pod-warp` (T-028) talks to WARP's API (api.cloudflareclient.com), to the
MASQUE door (consumer-masque.cloudflareclient.com:443) and to the
WireGuard door (UDP 2408). podnet runs its live WARP checks on each push
and each day (PodUtils/podnet:.github/workflows/live.yml). The tests of
the crate must not reach WARP on each push: a fault of WARP or of the
runner's network makes the gate red.

## Premise

- Read (2026-11-12): podnet's `live.yml` (the job `live` on each push,
  each day and by hand); podnet's `tests/warp_register.rs` (a fake API on
  the loopback) and `src/warp/wg/standin.rs` (the responder of
  `pod-wg`, feature `standin`); `crates/pod-wg/Cargo.toml` (the feature
  `standin`); T-028 (podssh's stand-in edge and API stand-in go to
  `pod-testkit`).
- Not measured: the kernel's WireGuard on a runner (`ip link add type
  wireguard` as root in a network namespace).

## Approach

1. Each push: the API stand-in (registration, the lock, the resume, the
   PATCH), the MASQUE stand-in and the responder of `pod-wg`, all on the
   loopback, in `pod-testkit`.
2. An independent peer: the kernel's WireGuard in a network namespace as
   root, in a step as `scripts/root-netns-tests.sh`, so the handshake of
   `pod-wg` meets code that this repository did not write.
3. `live.yml`, each week and by hand: one registration of a device of the
   run, one MASQUE connect, one GET through it, and the device removed at
   the end. The log masks the device id (as podnet's
   PodUtils/podnet:scripts/live-run.sh). No live call in `ci.yml` (call C150).

## Prove

```sh
cargo test -p pod-warp --all-features
sh scripts/root-netns-tests.sh
gh workflow run live.yml
```

## Start condition

T-028 is done.

# T-360: `pod-cloudflare`: a stand-in edge of each push and one quick tunnel each week

**Source:** `docs/live-calls.md` ("The crates of the import and of the
plan"); call C150.
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

`pod-cloudflare` (T-029) talks to the edge of Cloudflare's tunnels
(region1 and region2.v2.argotunnel.com:7844, QUIC and HTTP/2, Cap'n Proto
RPC) and to api.trycloudflare.com. No server of another party speaks the
edge's side: cloudflared is a client. The tests of the crate must prove
the RPC, the legs and the race on each push with no edge.

## Premise

- Read (2026-11-12): podnet's `live.yml` (a quick tunnel on QUIC and on
  HTTP/2 on each push and each day); `scripts/services/edge-facts.sh` (the
  facts of the edge, each day in `services.yml`);
  `crates/pod-services/services/cloudflare-tunnel-edge.toml`.
- Not measured: whether podnet's tests hold recorded RPC exchanges that a
  stand-in can replay.

## Approach

1. A stand-in edge in `pod-testkit` on the loopback: QUIC (through
   `pod-quic`) and HTTP/2 over TLS with a test root, the registration RPC
   answered from exchanges recorded from the real edge (the schemas of
   cloudflared, Apache-2.0), and the streams of a request to the origin.
2. Each push: the legs, the race, the ingress and the dispatch against
   the stand-in.
3. `live.yml`, each week and by hand: one quick tunnel on each leg, and a
   GET of its URL; the log masks the host. The edge facts stay in
   `services.yml` each day.

## Prove

```sh
cargo test -p pod-cloudflare --all-features
gh workflow run live.yml
```

## Start condition

T-029 is done.

# T-335: `pod-warp`: podnet's stack of `ip.rs` onto `pod-netstack` (congestion control, TCP burst, link counters, the check of the data path)

**Source:** T-028, the first part (`docs/decisions.md`, C138).
**Category:** feature
**Milestone:** M3
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The `WarpNet` of `pod-warp` runs the default stack of `pod-netstack` over a
session. podnet's `src/warp/ip.rs` (1,680 lines) has more: the congestion
control of `--cc` (`parse_cc`, `set_cc`, `check_cc`), the TCP burst of
`PODNET_WARP_TCP_BURST`, the counters of the link (`link_stats`), the
budget of a relay that renews the session (`renew_due`), and the check
that a packet crossed the session (`proxy::check_data_path`, issue 120)
with the door that carried nothing marked bad (issue 133). podnet's
registry needs each of them before it drops its own stack.

## Premise

- Read: `PodUtils/podnet:src/warp/ip.rs` at `e046560`; `pod-netstack` sets
  `CongestionControl::None` on each socket (`crates/pod-netstack/src/stack/reactor.rs`).
- Read: `Warp::mark_door_bad` exists; nothing calls it after a failed check.
- Not measured: the speed of the stack of `pod-netstack` over a session.

## Approach

A setting of `pod-netstack` for the congestion control and the burst of a
stack (a field of `StackConfig`, with a test there); `WarpNet` settings for
them, the counters of the link, and the check of the data path (a DNS
question to 1.1.1.1 through the stack, with its time) that marks the door
bad on a failure. The tests of `ip.rs` that read these values move with
them.

## Prove

```sh
cargo test -p pod-netstack --all-features
cargo test -p pod-warp --all-features
```

## Done

2026-11-12. Commits `1e5d154` (the work) and `7796b38` (the plants);
calls C170 to C174.

- `pod-netstack`: `StackConfig::congestion_control`, `max_burst` and
  `link_stats` (C170). Fix in place: `LinkDevice::with_stats` after
  `LinkDevice::link` moves the count of the inbound drops to the new
  counters (the test failed on the code before: 0 of 6 drops).
- `pod-warp`: `NetSettings` (`Settings::net`; C171): the MTU, the TCP buffer
  of 512 KiB (`WarpNet` had 64 KiB), `congestion_control` (`parse_cc`),
  `tcp_burst` (`parse_tcp_burst`, 1 to 430), `link_stats`, `check`,
  `renew` (C173); `WarpNet::link_stats`, `renew_due`, `check_data_path`,
  `checked`. `Warp::connect` checks the data path and marks a door that
  carried nothing bad (C172). The test edge answers DNS on UDP port 53,
  notes the largest TCP window of the client and drops the questions that a
  test names. The README has the API, the settings, the tests of T-335, the
  parity rows and the adoption rows.
- Sources: `PodUtils/podnet:src/warp/ip.rs`,
  `PodUtils/podnet:src/warp/proxy.rs` (`check_data_path`, `query_at`) and
  `PodUtils/podnet:crates/podnet-core/src/services.rs` at `e046560`; the blobs are the same at podnet's `main` (`27f2b41`), so no
  fix to port. `SOURCES` of both crates names `ip.rs`; no import commit
  (C174).
- `cargo test -p pod-netstack --all-features`: 67 passed (6 new).
  `cargo test -p pod-warp --all-features`: 61 unit tests (4 new), 8 of
  `tests/stack.rs` (new), 6 of `tests/net.rs`, 8 of `tests/register.rs`, 1
  live test ignored; `tests/stack.rs` passed 8 runs in a loop.
- Plants: `netstack-shared-counters-lose-the-drops`,
  `netstack-controller-not-set`, `netstack-burst-not-set`,
  `warp-burst-not-passed`, `warp-check-without-answer`,
  `warp-check-door-kept`: each caught (`sh scripts/plant-each.sh`).
- New entries for the rest of `ip.rs`: T-393 (the TCP timeout, the
  keepalive, no Nagle), T-394 (the streams of a closed session fail; a
  close by the caller), T-395 (UDP to a family that the device lacks). The
  DNS over TLS of the servers of the check is in the Approach of T-338.
- Not run here: the live test (no WARP endpoint from this sandbox), the CI
  of a push, the adoption trial of podnet (T-339).

# T-336: `pod-warp`: the relay leg and the race of the direct path and the relay, with the leg file

**Source:** T-028, the first part (`docs/decisions.md`, C137).
**Category:** feature
**Milestone:** M3
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podnet opens a MASQUE session on the direct path first and, after a delay
(3 s, or 0.5 s when the relay worked last), through its WebSocket relay;
the first that opens wins, and the leg that worked goes into
`warp-leg.json` (issues 76 and 126). A session through the relay has a
budget of bytes and time, and is renewed before the relay ends it.
`pod-warp` takes one dial and has no race.

## Premise

- Read: `PodUtils/podnet:src/warp/mod.rs` (`open_session`, `read_leg`,
  `write_leg`, `relay_first_from`) and `session.rs` (`relay_budget`) at
  `e046560`; the meter of `pod-relay` (podnet 83e0c93).
- Not measured: a live session through the relay.

## Approach

`Settings` takes a second dial (the relay of `pod-relay`) and the delays;
`Warp::open_session` races the two as podnet does; the leg is a value that
the caller reads and writes (`relay_first_from` and the text of a leg file
as pure functions, as `door_from`). The budget of a relay session is given
to `WarpNet` (T-335). Loopback tests with two dials of the test, one slow.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Correction

2026-11-15: `nightly.yml` run 43699451813 at `98017c3`: `a_failure_of_both_legs_names_both_causes` fails on both macOS jobs (15.7 s against 5 s). The cause is the dead port of the tests on macOS (T-621), not the race of the legs. T-680 has the fix.

## Done

2026-11-12. Commit `5358f67` (the work and the plant), and the commit of
this record; calls C193 to C196.

- `Settings::relay: Option<leg::Relay>` (`dial`, `name`, `meter`,
  `delay` 3 s, `delay_known` 0.5 s); `Warp::open_session` races the
  direct path and the relay: the relay starts after its delay, or at once
  when the direct path failed (C194); the first session that opens wins
  and the other try is dropped; a failure of both legs names both causes
  (C196).
- The leg is a value of the caller (C195): `leg::relay_first_from`,
  `leg::leg_text` (podnet's `warp-leg.json`), `Warp::with_relay_first`,
  `Warp::relay_first`, `Warp::leg`, `Warp::take_leg_change`.
- The budget of a relay session (C193): `session::Meter` in `Relay::meter`
  and `Way::meter`, `MasqueSession::relay_budget`; `WarpNet::start` takes
  it before `NetSettings::renew`.
- Tests: `tests/leg.rs` (`the_direct_path_wins_when_it_is_fast`,
  `the_relay_wins_when_the_direct_path_hangs`,
  `the_relay_goes_first_when_the_leg_says_so`,
  `a_failure_of_both_legs_names_both_causes`) and `leg::tests` (the
  text of the leg file reads back). Plant
  `warp-race-relay-waits-for-the-direct-path` (caught by hand: the test
  of a hung direct path fails after 20 s).
- Finding, fixed in the record: HTTP/3 and WireGuard take no relay leg;
  T-337 has it in its Approach.

# T-337: `pod-warp`: MASQUE over HTTP/3, the WireGuard leg and the carried device

**Source:** T-028, the first part.
**Category:** feature
**Milestone:** M3
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

podnet's session has three transports: HTTP/2 (in `pod-warp`), HTTP/3 on
UDP 443 (`src/warp/h3.rs`, 622 lines, issue 157) and WireGuard on UDP
(the driver of `src/warp/wg.rs` over `pod-wg`, issue 152), and a second
WireGuard device carried inside the first session (issues 154 and 155,
`CARRY_MTU`). `pod-warp` has HTTP/2 alone.

## Premise

- Read: `PodUtils/podnet:src/warp/h3.rs`, `session.rs` (`connect_h3`,
  `connect_wg`, `connect_wg_inside`) and `mod.rs` (`connect_carried`) at
  `e046560`; the endpoint of `pod-quic` over any `Datagrams`; the sans-IO
  initiator of `pod-wg`.
- Not measured: none of them here.

## Approach

`MasqueTx` and `MasqueRx` with the three transports as podnet has them;
HTTP/3 on `pod-quic` over the caller's datagrams; the WireGuard driver
(`connect`, `WgTx`, `WgRx`, `WgKeepalive`) on `pod-wg` over a `Datagrams`
(a system socket, or the datagrams of a `WarpNet`, for the carry). HTTP/3
and WireGuard take no relay leg (podnet issues 152 and 157: the relay
carries TCP): `Warp::open_session` skips `Settings::relay` for them. The
tests `a_session_over_http3_carries_datagrams_and_capsules` and
`http3_refuses_a_proxy_and_a_wrong_key` of podnet, and a loopback tunnel
of WireGuard against the stand-in of `pod-wg`.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2026-11-12. Commit `5ca80ca` (the work, the tests and the plants), and the
commit of this record; calls C205 to C209.

- HTTP/3 (`h3.rs`, `h3/wire.rs`: podnet's 622 lines split): the endpoint
  of `pod-quic` over the `Datagrams` of `Way::udp` (`UdpWay`; `SystemUdp`,
  or a `WarpNet`), podnet's transport, the TLS of `tls::client_config` with
  the ALPN `h3`. `Way::h3` selects it in `MasqueSession::connect`. A way
  with no UDP is `Usage` (C205); a door that is a name is `Usage` (C206).
- WireGuard (`wg.rs`): `Peer`, `connect(peer, datagrams)`,
  `connect_inside(peer, &WarpNet)`, `WgTx`, `WgRx`, `WgKeepalive` on the
  sans-IO initiator of `pod-wg`; `MasqueSession::connect_wg`,
  `connect_wg_inside`; `Settings::wireguard` (C207).
- `MasqueTx`, `MasqueRx` and `Keepalive` carry the three transports
  (`Keepalive::h2`, `h3`, `wg`); the capsules of HTTP/2 and HTTP/3 go to
  the decoder with no copy.
- The carried device (`carry.rs`): `Settings::carry`, `CARRY_MTU`; the
  WireGuard socket holds the outer `WarpNet`, and the carried stack takes
  its budget (C208).
- `Warp::open_session` skips `Settings::relay` for HTTP/3 and WireGuard
  (the decision `warp.leg`: `no-relay`, `wireguard`).
- Fixes in place of podnet's code: `response_status` read index 24 twice,
  and `get_string` could overflow on a long length (a test,
  `a_literal_past_the_end_is_refused`).
- Tests: `tests/h3.rs` (3, podnet's names and
  `a_session_over_http3_takes_no_relay`), `tests/wg.rs` (5: a loopback
  tunnel against the stand-in of `pod-wg` with the reserved bytes, a way
  with no UDP, no answer, `Warp::connect` over WireGuard, and
  `a_carried_device_gives_a_network_inside_the_session` over a UDP route of
  the stand-in edge, `Edge::start_with_udp`, C209), `h3::tests` (5).
  `cargo test -p pod-warp --all-features`: 72 unit tests, 3 of
  `tests/h3.rs`, 4 of `tests/leg.rs`, 11 of `tests/net.rs`, 8 of
  `tests/register.rs`, 8 of `tests/stack.rs`, 5 of `tests/wg.rs`, 1 live
  test ignored.
- Plants: `warp-h3-udp-past-the-way` (HTTP/3 takes a system socket on a
  way with no UDP) and `warp-h3-takes-the-relay` (HTTP/3 races the relay):
  both caught (run by hand).
- Found: HTTP/3 on a system socket goes through the `Datagrams` wrapper
  of `pod-quic`, with no GSO and no GRO, where podnet binds noq's own
  socket: T-409.

# T-338: `pod-warp`: the proxy, the forward, nc and the L4 door, with loopback tests

**Source:** T-028, its Approach (the stand-ins give loopback tests of the
proxy, the forward and nc).
**Category:** feature
**Milestone:** M3
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

podnet's `warp proxy` (SOCKS5 and HTTP, the rules, the names, the bound of
DNS: `src/warp/proxy.rs`, `proxy/names.rs`, `proxy/dns_bound.rs`, 2,130
lines), `warp forward` (`forward.rs`), `warp nc` (`nc.rs`) and the L4 door
of `--l4` (`l4.rs`) are not in `pod-warp`. The rules of the proxy are
(`rules.rs`, with the lint of the caller); the reload of a rules file is
the caller's (C141).

## Premise

- Read: those files at `e046560`. They use podnet's `decisions` (the
  observer of `pod-core` takes its place), `net`, `services` and
  `test_host`; the SOCKS5 datagram path is `pod_proxy::udp` (C23).
- Not measured: none of them here.

## Approach

Each module over `WarpNet` (a `Dial`), with the counters of
`rules::Rules`; the loopback tests of podnet's files against the stand-in
edge of `crates/pod-warp/tests/common/edge.rs`. The resolvers of the proxy
(`Resolver`, UDP and DNS over TLS) are also the servers of the check of the
data path: `DataPathCheck` of T-335 takes UDP servers alone, and podnet's
`check_data_path` asks a resolver of `--resolver` over TLS too.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2026-11-12, commit `e114433` (the code) and the commit of the record
after it (calls C200 to C204). The L4 door goes to T-406 (call C204: it
needs the HTTP/3 of T-337).

- `pod-proxy`: `serve` (the server face of a SOCKS5 or HTTP proxy) and
  `udp::unwrap`, from the server half of podnet-netns's `socks.rs`
  (C200); `tests/serve.rs` 10 passed.
- `pod-warp`: `resolver` (UDP and DNS over TLS inside the tunnel), `proxy`
  (`Proxy`, `Tunnel`, `serve_client`, the rules with their counters, the
  names and the pins, the UDP associations, the DNS forwarder with its
  bound, the limit of clients, `health`), `forward`, `nc`, each over a
  `Dial` (C201 to C203). `DataPathCheck` takes resolvers on UDP or over
  TLS, with the TLS client of the caller (C202). The loopback tests of
  podnet's files keep their names; the tests of the bind of a listener
  and of the SSH configuration stay in podnet with that code.
- The Prove: `cargo test -p pod-warp --all-features` passes: the unit
  tests 93 passed (the dispatch, the credentials, the limit, the UDP
  client, the resolvers, the DNS bound, the names and the pins, the
  forward, nc), `tests/proxy.rs` 11 passed (the resolvers against the
  stand-in edge, a lost question sent again, the check over TLS against a
  server of RFC 7858 behind a route of the edge, the DNS forwarder, the
  UDP associations, the rules of the proxy over the session, the forward
  and the UDP pipe of nc), and each other target as before;
  `cargo test -p pod-proxy --all-features` passes. Clippy, fmt and the
  docs with `-D warnings` of both crates: clean.
- Plants: `warp-proxy-rule-not-applied` and `warp-dns-bound-not-held` are
  caught; `warp-check-without-answer` now patches the UDP loop of
  `resolver.rs` and is caught; `sh scripts/plant-each.sh --apply`: 0
  stale.
- T-407: the fuzz targets of the server face.

# T-339: `pod-warp`: the live session as a value, TUN and routes, the live step in `live.yml`, and the adoption trials of podnet and podssh

**Source:** T-028, the first part.
**Category:** feature
**Milestone:** M3
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

podnet's `Live` (a session replaced when it closes, `live.rs`,
`live/instance.rs`), `pod.rs`, `find.rs`, the TUN device and its routes
(`tun.rs`, `tun/`, `route.rs`, `route/resolv.rs`, Linux only) and the map
of `exit.rs` are not in `pod-warp`. The live test
`live_register_connect_and_trace` of `crates/pod-warp/tests/live.rs` is
not a step of `live.yml`. No trial patch of podnet or podssh exists
(`docs/design.md`, section 8, step 7).

## Premise

- Read: those files at `e046560`; `.github/workflows/live.yml`.
- Not measured: the live test (the egress of a session reaches no WARP
  endpoint).

## Approach

The modules behind `cfg(target_os = "linux")` where they need it; a step
of `live.yml` that runs `cargo test -p pod-warp --test live -- --ignored`;
the patch file of the pod-warp trial of podnet and the patch file of the pod-warp trial of podssh
with their runs; then the COORD issue of the freeze to podnet and podssh.

## Prove

```sh
cargo test -p pod-warp --all-features
cargo test -p pod-warp --test live -- --ignored
```

## Done

2026-11-13, partial: the modules, their tests and the live step. Commits
`086d278` (`live`, `exit`, `find`, `tun`), `dfd0c0f` (`route`, the
loopback tests, the live test over HTTPS) and the commit of this record
(`SOURCES`, the README, the step of `live.yml`, row L36 of
`docs/live-calls.md`, the plants `warp-live-drain-closes-at-once` and
`warp-tun-probe-answer-not-taken`, each caught by hand); calls C213 to
C217.

- `live`: `Live` with `LiveSettings`, `Closable` (`WarpNet` is one),
  `Probe`, `parse_probe`, `publish`; a `Live` of a `Dial` is a
  `proxy::Tunnel`; `Warp::connect_live`. `exit`: the trace over HTTPS
  with the caller's TLS client, `egress_v6`. `find` (Unix): the search of
  the socket of a running proxy with the caller's paths. `tun` (Linux):
  `Tun`, `run` with `TunSettings`, the probe and the rp_filter. `route`:
  the parse and the plan on each target; `Routes`, `Tables` and `set_dns`
  on Linux; `route::resolv` with the marker of the caller. `pod.rs` and
  the record of an instance stay in podnet (C213, C215).
- Fixes in place: the live test asked the trace on port 80, where podnet
  found none; it now reads it over HTTPS through a `Live` (C216). podnet's
  test of the mode of `replace_file` set the umask of the process that
  the parallel tests share; the port leaves the umask alone (C214).
- `cargo test -p pod-warp --all-features`: 140 unit tests, and 3
  (`h3`), 4 (`leg`), 3 (`live_session`, 20 runs in a loop passed), 11
  (`net`), 11 (`proxy`), 8 (`register`), 8 (`stack`), 5 (`wg`) passed;
  `tun::tests::creates_an_interface_with_the_address` made its interface
  on this host. The live test is ignored here (the egress of the session
  reaches no WARP endpoint) and runs in `live.yml` (item 3 of T-359).
  `python3 -I scripts/check-sources.py pod-warp` with the clones: podnet
  at `e046560`, 30 files, 0 changes.
- What remains: the adoption trials, T-412 (podnet) and T-413 (podssh),
  then the COORD issue of the freeze to podnet and podssh.

2026-12-29. Commits `086d27824`, `dfd0c0f7d`, `ca4ad46b3`. T-412 and T-413 did the adoption trials. COORD-075 (#135) is the freeze. Tests: `a_closed_session_is_replaced`, `the_lookup_order_of_the_warp_socket`, `live_register_connect_and_trace`. The `ci` run 51953414186 on `94f32ef08` (v0.98.1) passed. The `plants` run 51953414259 caught the plant `warp-live-drain-closes-at-once`. The `live.yml` run 47252651682 passed `live_register_connect_and_trace`.

# T-393: `pod-netstack`: the TCP timeout, the keepalive and no Nagle of each socket as settings, for `WarpNet` (podnet issue 125, podssh)

**Source:** T-335 (the parts of podnet's `ip.rs` that the stack of
`pod-netstack` lacks).
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet's WARP stack (`PodUtils/podnet:src/warp/ip.rs`, `Driver::tcp_socket`)
gives each TCP socket a timeout of 60 s (a connect, data with no ACK, or a
keepalive with no answer aborts it), a keepalive each 20 s (issue 125), and
no Nagle (podssh: a keystroke of SSH goes at once, with no wait for the ACK
of the data before it, one round trip through WARP). The sockets of
`pod-netstack` have no timeout and no keepalive, and Nagle is on until the
app calls `TcpStream::set_nodelay`. `WarpNet` sets none of them: a stream
to a peer that went away waits for ever, and a small write waits for an
ACK.

## Premise

- Read: `crates/pod-netstack/src/stack/reactor.rs` (`new_tcp_socket`
  sets the buffers and the controller only), `crates/pod-warp/src/net.rs`
  (`connect_addr`); podnet's tests `a_tcp_socket_has_a_timeout_and_a_keepalive`
  and `the_tcp_sockets_have_no_nagle` at `e046560`.
- Not measured: what the reactor gives the app when smoltcp aborts a socket
  at its timeout (a reset is the expectation).

## Approach

`StackConfig` fields `tcp_timeout`, `tcp_keepalive` (both `Option<Duration>`,
none by default) and `nodelay` (false by default), set in `new_tcp_socket`
for each connect and each accepted socket. `NetSettings` of `pod-warp` sets
60 s, 20 s and true, as podnet. Tests: the settings on a socket (podnet's two
tests keep their names); a connect to a peer that never answers ends with an
error after a timeout of 1 s; a stream whose peer is gone ends after the
keepalive and the timeout. A plant for the timeout.

## Prove

```sh
cargo test -p pod-netstack --all-features
cargo test -p pod-warp --all-features
```

## Done

2026-11-12. Commit `d32dd06` (the work, the plants) and the commit of
this record; calls C189, C190 and C191.

- `pod-netstack`: `StackConfig::tcp_timeout`, `tcp_keepalive` (each
  `Option<Duration>`, none by default) and `nodelay` (false by default).
  `new_tcp_socket` sets them on each socket, so each connect and each
  listen socket (and so each accepted stream) takes them;
  `TcpStream::nodelay` says the setting (C189). `StackConfig` moves to
  `stack/config.rs` (`stack.rs` had 474 lines).
- Measured (the premise): smoltcp closes a socket at its timeout and sends
  a RST; before, the app read "connection reset by the peer" on an open
  stream and `ConnectionRefused` on a connect. Now it reads `TimedOut`
  ("no answer of the peer in the TCP timeout of N ms"). The reactor reads
  the head of each inbound RST (`Head::Rst`, `Core::note_reset`): a RST of
  the peer that closed the socket stays `ConnectionReset`, or
  `ConnectionRefused` before the handshake (C190).
- `pod-warp`: `NetSettings::tcp_timeout` (`TCP_TIMEOUT`, 60 s),
  `tcp_keepalive` (`TCP_KEEPALIVE`, 20 s), `nodelay` (true), as podnet's
  `ip.rs`. Fix in place: `NetSettings::tcp_linger` (`TCP_LINGER`, 30 s,
  podnet's linger of issue 125); the stack of a session had the default of
  60 s (C191).
- Tests: `pod-netstack` `stack/tests/timeout.rs` (6 new:
  `a_tcp_socket_has_a_timeout_and_a_keepalive` and
  `the_tcp_sockets_have_no_nagle` with podnet's names; a connect with no
  answer ends with `TimedOut` after a timeout of 1 s; a stream whose peer
  is gone ends at each end; the keepalive holds an idle stream to a live
  peer past the timeout; a RST of the peer stays a reset).
  `cargo test -p pod-netstack --all-features`: 77 passed. `pod-warp`
  `net::settings::tests::the_stack_has_the_tcp_timeout_the_keepalive_and_no_nagle_of_podnet`.
- Plants: `netstack-tcp-timeout-not-set` and
  `netstack-peer-reset-read-as-timeout`: each caught (run by hand in the
  tree with the shared target). The patches of
  `netstack-controller-not-set`, `netstack-dropped-stream-never-lingers`
  and `warp-burst-not-passed` are made again on the changed files.

# T-394: `pod-warp`: the streams of a `WarpNet` fail at once when its session closes, and a close by the caller (podnet issues 125, 112, 185)

**Source:** T-335 (the parts of podnet's `ip.rs` that `WarpNet` lacks).
**Category:** feature
**Milestone:** M3
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podnet's driver (`PodUtils/podnet:src/warp/ip.rs`, `Driver::run`) fails
each pending operation and aborts each connection when its session closes
(issue 125: "the operations of a dead session fail now. Before, a read
waited for data that could not come"); its supervisor marks the stack
closed when the driver stops, also by a panic (issue 112); and
`WarpStack::close_session(why)` closes a session on purpose (issue 185:
`--session-max-age`), so that `Live` opens a new one. `WarpNet` marks
itself closed when a pump ends, and refuses a new dial, but its stack runs
on: an open stream reads nothing and waits for ever, and the caller has no
close.

## Premise

- Read: `crates/pod-warp/src/net.rs` (`Closed::mark`, `pumps`), the
  reactor of `pod-netstack` (`run` clears its connections at a shutdown:
  the app reads the end of the stream, not an error); podnet's tests
  `a_dead_session_fails_the_pending_operations` and
  `a_panic_of_the_driver_closes_the_stack` at `e046560`.
- Not measured: a stream of a `WarpNet` after the edge ends its session.

## Approach

A command of `NetStack` that resets each connection and each UDP socket
with a reason (the app reads `ConnectionReset` with it, not a clean end),
called by `WarpNet` when the first cause of the close is marked;
`WarpNet::close(why)`; the stack of a closed session marks the cause of a
stopped reactor. Loopback tests: the edge ends a session, and a read of an
open stream fails with the cause; a close by the caller does the same.

## Prove

```sh
cargo test -p pod-netstack --all-features
cargo test -p pod-warp --all-features
```

## Done

2026-11-12. Commits `428db75` (the work) and the commit of the plants
and of this record (this commit); calls C180 and C181.

- `pod-netstack`: `NetStack::reset_all(reason)` and `resetter() ->
  StackReset` (a handle that a task keeps) end each open stream and each
  UDP socket at once: the app reads its bytes, then `ConnectionReset` with
  the reason; a write, a UDP receive and a UDP send fail the same way. A
  listener stays (C180). The stop of the reactor (a shutdown, a drop, a
  panic) ends each open socket with its cause, not a clean end;
  `stop_reason` and `stopped()` give the cause, and a new command fails
  with it. Module `stack/reset.rs`.
- Fix in place: the drop of a connection did not wake a write that waited
  for room in the channel from the app. After a reap, a shutdown or a
  reset, the write waited for ever (the test failed on the code before).
- `pod-warp`: the first cause of the close of a `WarpNet` resets its stack
  (`the WARP session is closed: CAUSE`); a task watches
  `NetStack::stopped()` (podnet's `supervise`); `WarpNet::close(why)`
  (podnet's `close_session`) stops the tasks of the session; a new UDP
  socket of a closed session fails as a new dial does (C181). The test
  edge has `Edge::end_sessions` (a shutdown of the TCP connection of each
  session).
- Tests: `pod-netstack` `stack/tests/reset.rs` (4 new: a reset of each
  socket, a write that waits, a shutdown, a panic of the reactor through
  a `GatewayService`); `pod-warp` `tests/net.rs` (2 new: the edge ends a
  session, the caller closes it; each with a read of a stream and a UDP
  receive that wait). `cargo test -p pod-netstack --all-features`: 71
  passed. `cargo test -p pod-warp --all-features`: 61 unit tests, 8 of
  `tests/net.rs`, 8 of `tests/stack.rs`, 8 of `tests/register.rs`, 1 live
  test ignored. `cargo test -p pod-hold --all-features` (a consumer of
  the stack): 59 passed.
- Plants: `netstack-reset-wakes-no-write`, `netstack-stop-reads-a-clean-end`
  and `warp-close-resets-nothing`: each caught (run by hand in the tree
  with the shared target). The patches of `netstack-udp-over-the-limit-goes`
  and `netstack-udp-send-loss-not-counted` are made again on the changed
  files; each still catches.

# T-395: `pod-warp`: a UDP datagram of `WarpNet` to a family that the device lacks is refused (podnet issue 112)

**Source:** T-335 (the tests of podnet's `ip.rs` that `WarpNet` lacks).
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet's stack refuses a datagram to IPv6 on a tunnel with IPv4 alone,
and to IPv4 on a tunnel with IPv6 alone ("the tunnel has no IPv6 address";
issue 112). `WarpNet` gives the family that the device lacks a
documentation address (`192.0.2.2`, `2001:db8::2`, C138) and refuses a TCP
dial to it, but `WarpNet::datagrams` binds a UDP socket on each address:
a datagram to the other family leaves into the session with the
documentation address as its source, and no answer comes.

## Premise

- Read: `crates/pod-warp/src/net.rs` (`family_failure` is called by the
  dial only; `datagrams` and `bind_udp`); podnet's tests
  `udp_to_ipv6_on_an_ipv4_tunnel_is_refused`,
  `udp_on_a_dual_stack_tunnel_takes_the_source_of_each_family` and
  `udp_to_ipv4_on_an_ipv6_tunnel_is_refused` at `e046560`.
- Not measured: the packet that leaves (read from the code).

## Approach

The `Datagrams` of `WarpNet` refuse a send to a family that the device
lacks (`InvalidInput`, with podnet's words), and the check of the data path
never asks such a server. podnet's three tests keep their names, over the
stand-in edge.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2026-11-12. Commit `d32dd06` (the work, the plant) and the commit of this
record; call C192.

- `pod-warp`: `WarpNet::datagrams` gives a `WarpDatagrams`
  (`net/datagrams.rs`): a send to a family that the device lacks is
  `InvalidInput`, "the tunnel has no IPv6 address for TO" (podnet's
  words), and no packet leaves. The check of the data path refuses such a
  server before it binds a socket; `DataPathCheck::servers_for` already
  left it out.
- The stand-in edge notes the source and the destination of each UDP
  datagram and the count of the packets of each family (`Watch::udp`,
  `Watch::families`). Fix in place: its DNS answered a UDP datagram that
  holds no question with a panic of its task (an index out of range), and
  so stopped the far end; it now sends an empty answer.
- Tests: `tests/net.rs` (3 new, podnet's names):
  `udp_to_ipv6_on_an_ipv4_tunnel_is_refused` (with a check that names an
  IPv6 server first: no IPv6 packet leaves),
  `udp_on_a_dual_stack_tunnel_takes_the_source_of_each_family`,
  `udp_to_ipv4_on_an_ipv6_tunnel_is_refused`; the unit test
  `net::datagrams::tests::a_family_that_the_device_lacks_is_refused`.
  `cargo test -p pod-warp --all-features`: 63 unit tests, 11 of
  `tests/net.rs`, 8 of `tests/stack.rs`, 8 of `tests/register.rs`, 1 live
  test ignored.
- Plant: `warp-udp-to-a-family-the-device-lacks`: caught (run by hand).

# T-406: `pod-warp`: the L4 door of `--l4` and its proxy, after HTTP/3

**Source:** T-338 (call C204: the L4 door needs the HTTP/3 of T-337).
**Category:** feature
**Milestone:** M3
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podnet's `warp proxy --l4` (issue 140: `src/warp/l4.rs`, 272 lines, and
`proxy::run_l4`) is not in `pod-warp`. Each TCP client of the proxy is one
HTTP/3 CONNECT stream (RFC 9114, section 4.4) to the L4 door of WARP, on
one QUIC connection with the client certificate and the pinned key of the
device; UDP is not carried. The rules apply with no lookup of a name
(`Table::decide_static`). The door needs the QUIC connection and the
frames of `h3.rs`, which come with T-337.

## Premise

- Read: `PodUtils/podnet:src/warp/l4.rs` and `proxy.rs` (`run_l4`) at
  `e046560`; `l4_sni` reads the endpoint `masque-l4` of `pod-services`.
- Not measured: the L4 door of WARP.

## Approach

`l4::L4` (the door, its QUIC connection made again when it closes, `dial`
of a `Target`) over the HTTP/3 of T-337 and the `Datagrams` of the
caller; `connect_headers_form` with podnet's `PODNET_WARP_L4_FORM` as a
setting (`plain`, `extended`, `header`); `L4` as a `pod_core::Dial`, so
that `Proxy` serves it with its `direct` dial, and the rules of
`decide_static` for a proxy with no resolver in the tunnel. The tests
`a_flow_through_an_l4_door_on_the_loopback` and `the_connect_request` of
podnet; the line of `SOURCES`.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Start condition

T-337 is done (the HTTP/3 of `h3.rs` is in `pod-warp`).

## Done

2026-11-13. Commit `3d55f07` (the work, the tests and the plants), and the
commit of this record; calls C210 to C212.

- `l4.rs` (podnet's 272 lines): `L4` on the `UdpWay` of the caller over
  `h3::open`; the QUIC connection opens again when it closes; `open`
  sends one CONNECT in the `Form` of the caller (`connect_headers_form`,
  `authority`) and gives a pipe that a task fills. `L4` is a
  `pod_core::Dial` (C210). `Warp::l4` takes the pinned door or the first
  door of the record, the UDP of the way, the certificate and the pinned
  key. `service::l4_sni` reads `masque-l4` of `pod-services`.
- `Proxy::over_l4` and `Proxy::l4` (podnet's `run_l4`): the rules with
  `Table::decide_static`, the decision `warp.rule` `l4`, no UDP (C211).
- Fixes in place of podnet's code: a value of `PODNET_WARP_L4_FORM` that
  is not a form is `Config`; a DATA frame larger than 1 MiB no longer ends
  a flow (`h3::DataFrames`); the pump stops the receive stream when the
  local end is gone (C212).
- Tests: `l4::tests` (3: podnet's `the_connect_request`, the form, the
  cuts of the DATA frames) and `tests/l4.rs` (4: podnet's
  `a_flow_through_an_l4_door_on_the_loopback`, a new connection after a
  close, the rules of a proxy over the door, `Warp::l4`).
  `cargo test -p pod-warp --all-features`: 101 unit tests, 3 of
  `tests/h3.rs`, 4 of `tests/l4.rs`, 4 of `tests/leg.rs`, 11 of
  `tests/net.rs`, 11 of `tests/proxy.rs`, 8 of `tests/register.rs`, 8 of
  `tests/stack.rs`, 5 of `tests/wg.rs`, 1 live test ignored.
- Plants: `warp-l4-rule-not-applied` (the proxy over the door skips its
  rules) and `warp-l4-closed-connection-kept` (a closed connection is
  kept): both caught (run by hand). The patch of
  `warp-proxy-rule-not-applied` follows the new `proxy/route.rs` (caught
  again by hand).
- Found: the L4 door takes one door and one key; it does not read the
  device record again on a new key of the door, and it does not try the
  other door of the record: T-410.

# T-409: `pod-warp`: HTTP/3 on a socket of the system takes the UDP socket of noq (GSO, GRO)

**Source:** T-337, a finding of the port.
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

podnet's HTTP/3 binds its endpoint with `pod_quic::endpoint::bind`, so noq
sends and receives with its own UDP socket (GSO and GRO where the kernel
has them). `pod-warp` runs each endpoint over the `Datagrams` of
`Way::udp` (`pod_quic::endpoint::over`): `SystemUdp` gives a
`SystemDatagrams`, which sends one datagram for each call and has no GRO.
A download over HTTP/3 makes more system calls than podnet's.

## Premise

- Read: `crates/pod-warp/src/h3.rs` (`open`), `crates/pod-warp/src/udp.rs`,
  `crates/pod-quic/src/endpoint.rs` (`on_socket`, `over`),
  `crates/pod-core/src/datagrams.rs` (`SystemDatagrams`).
- Not measured: the throughput of the two paths.

## Approach

`UdpWay` gets a method that gives a bound `std::net::UdpSocket` when the
way is the socket of the system (`SystemUdp`), and `h3::open` takes
`pod_quic::endpoint::on_socket` for it, else `over`. A loopback test
proves both paths; a measurement of a bulk transfer over each path goes
into the Done section.

## Prove

```sh
cargo test -p pod-warp --all-features --test h3
```

# T-410: `pod-warp`: the L4 door reads the device record again on a new key, and tries the other door

**Source:** T-406, a finding of the port.
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`Warp::l4` gives an `L4` with one door (the pinned door, or the first
door of the device record) and the pinned key of the record at that time.
When the front door shows a new key, or the first door (IPv4) does not
answer, each flow of the proxy fails until the caller builds the door
again. `Warp::open_session` reads the record again on a key mismatch
(`open_after_mismatch`) and tries each door of `door::doors` in turn.
podnet's `l4` has the same limit.

## Premise

- Read: `crates/pod-warp/src/l4.rs` (`L4::connection`, `Warp::l4`),
  `crates/pod-warp/src/open.rs` (`open_on`, `open_after_mismatch`),
  `crates/pod-warp/src/door.rs` (`doors`).
- Not measured: how often the key of the L4 door changes.

## Approach

`L4` takes the doors of `door::doors` and a source of a fresh record (a
function of the caller, or a `Warp` in an `Arc`). `L4::connection` tries
each door in turn; on `tls::is_pin_mismatch` it reads the record again
(`register::get_device`), makes the TLS configuration with the new key,
and tries the door of the record. A key that the API did not give is
never taken. A loopback test: a stand-in door with a new key, and the
stand-in API that serves the new key.

## Prove

```sh
cargo test -p pod-warp --all-features --test l4
```

# T-412: `pod-warp`: the adoption trial of podnet (its src/warp on the crate)

**Source:** T-339 (call C217: the trials of T-339 go to their own entries).
**Category:** feature
**Milestone:** M3
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

No trial patch of `pod-warp` in podnet exists (`docs/design.md`, section
8, step 7). podnet's `src/warp/` must go onto the crate as far as the
crate covers it: the registration, the identity and its file, the doors,
the sessions over HTTP/2 and HTTP/3, WireGuard and the carry, the relay
leg, the stack and its settings, the proxy, the resolvers, the forward,
nc, `Live`, the exit, the search of the socket, the TUN and its routes
(PodUtils/podnet#449). Until the trial passes, the COORD issue of the
freeze of podnet's `src/warp/` cannot name a tag.

## Premise

- Read: podnet's `main` at `fb47f09` (2026-11-13): `src/warp/` has 16 520
  lines in 39 files, with no change after `e046560`; the map of the
  README of `pod-warp` ("The adoption map") and its `SOURCES`.
- Read: the parts that stay in podnet (calls C201, C203, C207, C213,
  C215): `export.rs`, `up.rs` and `up/fish.rs`, `pod.rs`, `ssh_config.rs`,
  the record of an instance, `bind` and `bind_all` of the proxy, nc's
  search and its relay leg, the lint of the rules, and `l4.rs` until
  T-406.
- Not measured: the size of the glue over podnet's network traits
  (PodUtils/podnet#452), and the disk and the time of a build of podnet
  with the patch.

## Approach

the patch file of the pod-warp trial of podnet at `fb47f09` (or podnet's newest `main`,
with `pod-warp.commit`): each `pod-*` dependency of podnet at the next tag
(with `version` beside `git` and `tag`), `src/warp/` reduced to the glue
(podnet's flags and variables into `Settings`, `NetSettings`,
`LiveSettings` and `TunSettings`; its network traits over `WarpNet` and
`Live`; its events into its log), the moved items gone from podnet. The
`.run` file in the form of the other trials of podnet: its record, the
size and the layers of its files, the build, `cargo deny --locked check
bans sources`, a check that no copy of a moved item stays, clippy, the
tests of the library and of `tests/warp_register.rs` and
`tests/warp_routes.rs`, the fuzz lock, rustfmt, the toolchains, and the
musl binary with podnet's static check. Then the COORD issue of the
freeze to podnet with the tag. A gap of the crate that the trial finds is
an entry of its own.

## Prove

```sh
sh scripts/adoption.sh podnet pod-warp
```

## Start condition

T-406 is done (the L4 door is in `pod-warp`).
The text of the COORD issue of the freeze is COORD-075 (#135): post it
when T-412 and T-413 pass and a tag holds `pod-warp`.

## Done

2026-11-13. The patch is at podnet's newest `main`, `9c1fc4b`
(the commit file of the pod-warp trial of podnet (removed after its take); `src/warp/` has no change after
`83e0c93`), and names `v0.35.0` (call C225). Commits `b7afb72` (part 1:
the tags, the capsules, the order of the doors, the door file and the leg
file, the hints, the parse of the route tables, the private file),
`d1f3f04` (parts 2 to 4: the session and the network, the proxy, the
forward, nc, `Live`, the exit, the socket search, the TUN and its routes),
`ceaf019` (part 5: the 23 steps of the `.run`), and the commit of this
section (calls C225 to C229, T-470). podnet's `src/warp/` goes from 16 520
lines in 39 files to 4 406 lines of glue in 30 files; the patch has 15 764
lines (61 files; 11 762 lines removed). The glue keeps podnet's names
(`WarpClient`, `WarpStack` = `WarpNet`, the setters of the flags; C226),
maps the classes of a failure to podnet's exit codes (C227) and the
decisions to podnet's counters (C228); the record of podnet names the
moved lines at `9c1fc4b` (C229). Each of the 23 steps of
`sh scripts/adoption.sh podnet pod-warp` passed: the remap of
`Cargo.lock`, `podnet-todo check` (330 entries), `check-size.py` (8 files
on the allow list, 5 fewer), `check-layers.py` (the edge `warp ->
quicktunnel` goes), `cargo build`, `cargo deny --locked check bans
sources` (bans ok, sources ok), `pod-warp` in the tree, no moved file, no
copy of a moved item (`git grep` of 33 definitions), clippy of the
workspace, the tests of the library (460), `warp_register` (6) and
`warp_routes`, `api_surface`, `rule_words`, `docs` (14) and `commands`
(15), the CLI tests `exit_codes llms log warp` (26), the lock and the check
of the fuzz targets, `cargo fmt --check`, the toolchains (11 pins, 0
below 1.99, 3 notes), and the static check of the x86_64 musl binary (58
695 888 bytes, debug). A run takes 179 s and 0.9 GB more of a warm target
of 2.1 GB (no debug info, no incremental files). Gap: T-470. The COORD
issue of the freeze waits for T-413 (the start condition).

The trial passes on GitHub too: `adoption.yml` run 43347062071 at
`2ed0b5f` (2026-11-13).

# T-413: `pod-warp`: the adoption trial of podssh (crates/podssh-warp retires onto the crate)

**Source:** T-339 (call C217: the trials of T-339 go to their own entries).
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

No trial patch of `pod-warp` in podssh exists (`docs/design.md`, section
4: podssh's `PodUtils/podssh:crates/podssh-warp` retires onto `pod-warp`; section 8, step
7). The COORD issue of the freeze of `PodUtils/podssh:crates/podssh-warp` needs the trial.

## Premise

- Read: podssh's `main` at `79961227` (2026-11-13): `PodUtils/podssh:crates/podssh-warp`
  has 40 files (about 350 KB), with its own HTTP/3 (`h3/`), its road
  (`road.rs`, `road_h3.rs`), its smoltcp stack (`stack.rs`, `phy.rs`)
  and its probe (`probe.rs`); `SOURCES` of `pod-warp` (podssh at
  `562751d`: `key.rs`, `der.rs`, `dns.rs`, `stand_in.rs`, the API test).
- Not measured: which callers of podssh use the road and the stack, and
  the disk and the time of a build of podssh with the patch.

## Approach

the patch file of the pod-warp trial of podssh at `79961227` (or podssh's newest
`main`, with `pod-warp.commit`): `PodUtils/podssh:crates/podssh-warp` becomes glue over
`pod-warp` (its registration with `Api::with_bases` for its routes, its
private file as an `IdentityFile`, its road as `WarpNet` as a `Dial`), or
leaves the workspace where no glue stays; each name of the module that
leaves goes from podssh's scripts/gate.sh, AGENTS.md, docs/ and scripts/
(the ask of podssh in `adoption/README.md`). The `.run` file in the form
of the other trials of podssh, with the musl binary of its release
features and its static check. Then the COORD issue of the freeze to
podssh with the tag. A gap of the crate that the trial finds is an entry
of its own.

## Prove

```sh
sh scripts/adoption.sh podssh pod-warp
```

## Done

2026-11-13. The patch is at podssh's newest `main`, `286e98d3`
(the commit file of the pod-warp trial of podssh (removed after its take)), and names `v0.36.0` (call C236); its
glue takes T-480 (a team's token, the base that answered, commit
`c241af1`), so the hand-off takes the tag after `v0.36.0`. Commits
`c241af1` (T-480), `6587118` (the patch, its commit and its 24 steps) and
the commit of this section (calls C236 to C240, T-480 to T-482).
PodUtils/podssh:crates/podssh-warp goes from 40 files (7 277 lines) to `src/lib.rs` (262
lines) of glue over `pod-warp`: the API through podssh's HTTP client for a
proxy, the way of a session (podssh's dial, its TLS provider, the
system's UDP for HTTP/3), and a stream inside the tunnel with podssh's
resolver after the tunnel's. podssh-cli's
PodUtils/podssh:crates/podssh-cli/src/ssh/cloud/warp/road.rs keeps the record (pod-warp's
identity file, C237), the door file, the exit codes (C238) and the modes
of HTTP/3; a server of the user's own is refused until T-481 (C239).
podssh-relay's edge inside WARP takes a `pod_core::Dial`, and ZeroTier's
member takes `pod-netstack` (C240); the try of a connect that runs out is
aborted (the gap T-482). The patch has 12 671 lines (105 files; 8 382
lines removed, 1 227 added): the tests, the stand-in, the fuzz target
`warp_capsule` and the interop harness PodUtils/podssh:scripts/masque-h3 leave; the
names of the module go from podssh's scripts/gate.sh,
scripts/repo_listeners.py, AGENTS.md, docs/ and workflows; a citation of a file that left
names `286e98d3`; PodUtils/podssh@T-398, PodUtils/podssh@T-560 and
PodUtils/podssh@T-582 get a `## Correction`.
Each of the 24 steps of `sh scripts/adoption.sh podssh pod-warp` passed:
the remap of `Cargo.lock`, `podssh-todo check` (710 entries),
`check-repo.py` (12 checks), no moved file, no copy of a moved item (15
definitions), no `smoltcp`, `podssh-warp/` or `warp-stand-in` in a
manifest, `cargo build`, `cargo deny --locked check bans sources` (bans
ok, sources ok), `pod-warp` in the tree, the library build of the gate,
clippy of the WARP feature and of `podssh-zerotier`, the tests of
`podssh-warp` (3), `quick_edge_warp` (2), `podssh-cli --features warp
--lib` (1 144), `warp_not_built` (4), `podssh-zerotier --lib` (14),
`no_permissive_verifier` (2), rustfmt, the toolchains (7 pins, 0 below
1.99, 6 notes), the test targets of the gate (16), and the static check
of the x86_64 musl binary of `iroh,warp,zerotier` (291 341 992 bytes,
debug). A run takes 633 s on a warm target of 6.7 GB (no incremental
files). Gaps: T-480 (done), T-481, T-482. The COORD issue of the freeze
(COORD-075, #135) goes with the tag that holds T-480.

# T-475: `pod-warp`: the rules `port:N=WAY` and `tcp:HOST:PORT=WAY` in the reader of the rules (PodUtils/podnet#518)

**Source:** PodUtils/podnet#518 (COORD-061; podnet's T-328, ask N-2 of podswarm, #125).
**Category:** feature
**Milestone:** M3
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The reader of the rules of a door and of a pod is `RuleMatch::parse`
(`crates/pod-warp/src/rules.rs` and its matcher). It reads `domain:`,
`cidr:` and `reject`. podswarm asks podnet for rules by port, and the
reader is podcrates' (podnet's file crates/podnet-netns/src/rules.rs is in
the `SOURCES` of `pod-warp`, so podnet takes fixes only): `port:N=WAY`
(one port or a range `N-M`, 1 to 65535, of any host) and
`tcp:HOST:PORT=WAY` (a name, an IPv4 address or a bracketed IPv6
address), also on the loopback.

## Premise

- Read: PodUtils/podnet#518 (2026-11-13); `crates/pod-warp/src/rules.rs`
  (`RuleMatch::parse`, `Table::decide`, `decide_static`).
- Not measured: none here.

## Approach

`RuleMatch::Port(lo, hi)` and `RuleMatch::Tcp(host, port)` with their
parse, their match on a TCP CONNECT (the port of the target, and the host
of the target as a name or an address), and no match for a UDP
association (it goes over `via`, as now). The order of the rules stays
the first match. Tests: with `tcp:127.0.0.1:5432=home`, a CONNECT to
`127.0.0.1:5432` takes `home` and one to another port of the loopback
does not; a range; a bracketed IPv6 address; a bad port is a `Usage`
failure. podnet changes its shadow check (`shadow.rs`, not frozen) when
the variants exist.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2026-11-13, commit 0e3416e. `RuleMatch::Port(lo, hi)` (`port:N`,
`port:N-M`, 1 to 65535) and `RuleMatch::Tcp(TcpHost, port)`
(`tcp:HOST:PORT`: a name, an IPv4 address or `[IPv6]`) in
`crates/pod-warp/src/rules/matcher.rs`; the decisions of `Table` take the
port of the target, `None` for a UDP association (call C247). With
`tcp:127.0.0.1:5432=direct`, a CONNECT to `127.0.0.1:5432` takes the
direct dial and one to `127.0.0.1:5433` gets the built-in refusal
(`tests/proxy.rs`: `the_port_rules_of_the_proxy_take_the_port_of_the_target`).
`cargo test -p pod-warp --all-features`: each target passed (145 unit
tests, 12 in `tests/proxy.rs`). The plants `warp-tcp-rule-port-ignored`
and `warp-route-port-not-passed` fail their tests; the plants
`warp-l4-rule-not-applied` and `warp-proxy-rule-not-applied` follow the
new `route.rs` and still fail theirs. podnet changes its shadow check
(`shadow.rs`) and takes the rules with the next tag.

# T-470: `pod-warp`: a change of the settings of a `Warp` keeps the state of its doors and legs

**Source:** T-412 (the trial of podnet).
**Category:** feature
**Milestone:** M3
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`Warp::settings` is read only. podnet sets its options after it loads a
device (`with_masque`, `with_wireguard`, `with_carry`, `with_proxy`), so
its glue makes a new `Warp` with `Warp::from_parts` and carries the door
that worked and the relay-first flag by hand (`with_won_door`,
`with_relay_first`). The door with no packet (`bad`) and the last leg
(`Legs::last`, `Legs::change`) are lost.

## Premise

- Read: `crates/pod-warp/src/warp.rs` (`Settings`, `Warp`, `from_parts`,
  `with_won_door`, `with_relay_first`); the glue of T-412 (`rebuild` of
  podnet's `src/warp/mod.rs` in the patch file of the pod-warp trial of podnet (removed after its take)).

## Approach

`Warp::with_settings(self, settings) -> Warp`: the same device, identity,
doors and legs with new settings. A unit test: a door marked bad and a
leg change stay after the change. podnet's glue takes it after the next
tag.

## Prove

```sh
cargo test -p pod-warp --lib
```

# T-480: `pod-warp`: the API sends a team's token with a registration and names the base that answered

**Source:** T-413 (the trial of podssh).
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh registers a device of a Cloudflare One organization with the token
of its team (`PODSSH_WARP_TEAM_TOKEN_FILE`): the `POST /reg` carries it as
`CF-Access-Jwt-Assertion`. podssh also keeps the base of the API that
answered, and tries it first in the next run (PodUtils/podssh@T-562).
`pod_warp::Api` had neither: `register::create_device_with_key` sent no
header of a team, and `Api::send` kept no base.

## Premise

- Read: podssh's `main` at `286e98d3`:
  crates/podssh-warp/src/register.rs (`request`, the header of a team on
  the `POST`) and crates/podssh-warp/src/routes.rs (the route that
  answered, kept in the record); `crates/pod-warp/src/api.rs` and
  `crates/pod-warp/src/register.rs` of this tree.

## Approach

`Api::with_team(token)`: the token, in a type whose `Debug` hides it;
`create_device_with_key` adds `CF-Access-Jwt-Assertion` to the `POST` of a
registration alone. `Api::answered()`: the base that gave the last answer
under 500, shared by the clones of the `Api`. A test of each in
`tests/register.rs`.

## Prove

```sh
cargo test -p pod-warp --test register
```

## Done

2026-11-13, commit `c241af1`. `Api::with_team(token)` keeps the token of
a team in a type whose `Debug` shows `Team(..)`; `create_device_with_key`
sends it as `CF-Access-Jwt-Assertion` on the `POST /reg` alone.
`Api::answered()` gives the base that gave the last answer under 500,
shared by the clones of the `Api`. `cargo test -p pod-warp --test register`:
9 passed (the base that answered in
`the_second_api_host_answers_after_a_failure`; the new
`the_token_of_a_team_goes_into_the_post_alone`). podssh's glue of the
trial of T-413 takes both.

# T-481: `pod-warp`: a session to a connect-ip server of the user's own over HTTP/3 (RFC 9484)

**Source:** T-413 (the trial of podssh).
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

podssh opens WARP's tunnel to a connect-ip server that the user runs
(`PODSSH_WARP_SERVER`, `PODSSH_WARP_SERVER_PIN`; PodUtils/podssh@T-582):
HTTP/3 to `https://HOST[:PORT][/PATH]`, an extended CONNECT with
`:protocol connect-ip` (RFC 9484), the server's certificate checked by the
roots of the caller or pinned by the SHA-256 of its DER, no device and no
client certificate, and the addresses inside from the server's
ADDRESS_ASSIGN. `pod-warp` speaks `cf-connect-ip` to WARP's front door
alone: `h3::connect` sends no `:protocol` and no path, `MasqueSession::connect`
needs an `Identity` and the pinned key of a device, and `WarpNet::start`
takes the addresses of the device before the session opens. The trial of
podssh refuses the variables with exit 70 until the crate has it, and its
interop test against connect-ip-go leaves podssh with the code.

## Premise

- Read: podssh's `main` at `286e98d3`: crates/podssh-warp/src/h3/server.rs
  (the URL, the pin, the authority), crates/podssh-warp/src/h3/open.rs (the
  extended CONNECT, the wait for ADDRESS_ASSIGN), crates/podssh-warp/src/road_h3.rs
  (`Warp::open_server`), crates/podssh-warp/tests/connect_ip_h3.rs and
  scripts/masque-h3/interop.sh (connect-ip-go's proxy at `66cba32`, sshd
  behind it); `crates/pod-warp/src/h3.rs` and `crates/pod-warp/src/session.rs`
  of this tree.
- Not measured: the time of a session to connect-ip-go's proxy through
  the crate.

## Approach

1. `h3::Server` (the URL, its authority and path, an optional pin of
   SHA-256) and `h3::connect_server`: the extended CONNECT of RFC 9484
   (`:protocol connect-ip`, the path of the URL), the server's
   certificate by the roots of the caller's TLS configuration or by the
   pin, and the addresses of ADDRESS_ASSIGN within the time limit.
2. `MasqueSession::connect_server(&Server, &Way)` and `WarpNet::start`
   with the assigned addresses; the check of the data path as for WARP.
3. A test against a stand-in server of RFC 9484 in `pod-testkit`; the
   interop with connect-ip-go in a workflow of podcrates that is started
   by hand, from podssh's harness at `286e98d3`.
4. podssh's glue takes it after the next tag: `PODSSH_WARP_SERVER` opens
   the session again.

## Prove

```sh
cargo test -p pod-warp --test h3
```

# T-508: `pod-warp`: QUIC over the datagrams of a session reaches no IPv4 peer: an IPv4-mapped destination leaves as an IPv6 packet (PodUtils/podnet#524)

**Source:** PodUtils/podnet#524 (COORD-066 of podnet, a fix of the frozen `src/warp/`; PodUtils/podnet@T-332).
**Category:** defect
**Milestone:** M3
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

After podnet took `pod-warp` (`v0.37.0`), its live step "Throughput
through WARP" fails: the QUIC handshake of its tunnel leg to the
Cloudflare edge times out at each address. `WarpNet::datagrams` binds
`[::]`, so noq sends to the IPv4-mapped form of an IPv4 peer, and the
stack sends an IPv6 packet to `::ffff:a.b.c.d`, which WARP's network
drops. The family check took the mapped address as IPv6.

## Premise

- Read: PodUtils/podnet#524 (2026-11-13); `crates/pod-warp/src/net.rs`,
  `src/net/datagrams.rs`.
- Measured here: the stand-in edge answers at each address, also at
  `::ffff:198.51.100.20`, so the tests did not see the fault; its
  `Watch::udp` shows the IPv6 packet.

## Approach

`WarpDatagrams` sends an IPv4-mapped destination as IPv4 (and checks
its family as IPv4), and gives the answers of that peer back in the
mapped form; a test of a QUIC handshake over `WarpNet::datagrams()` to
an IPv4 address inside the tunnel, which checks the family of the
packets that the edge saw.

## Prove

```sh
cargo test -p pod-warp --all-features --test l4 --test net
```

## Done

2026-11-13, commit `a07d13c`. `WarpDatagrams::new` keeps the IPv4 peers that
the caller names in the mapped form; `try_send` sends to the IPv4 form
(the source too), and `poll_recv` gives the answers of those peers back
in the mapped form, so noq sees the address that it sent to. A
datagram to a plain IPv4 address is as before. The new test
`a_quic_handshake_through_the_datagrams_of_a_session_reaches_an_ipv4_peer`
(`tests/l4.rs`): a `pod_quic::endpoint::over` endpoint on the datagrams
of a session completes a handshake with the QUIC server of the loopback,
which the stand-in edge carries from `198.51.100.30:4433`, and each
packet that the edge saw goes to that IPv4 address. Before the fix the
test fails: the edge saw `(2606:4700:110:8000::2,
[::ffff:198.51.100.30]:4433)`. The plant `warp-datagrams-mapped-kept`
fails it; the plant `warp-udp-to-a-family-the-device-lacks` moves to
`WarpDatagrams::new`.

The second path (PodUtils/podnet#524, its update): `nc::udp_via_net`
kept an answer only when its source equals the IPv4 target in the same
form, so `warp nc -u 1.1.1.1 53` got no answer live; it compares the
canonical forms now (`same_peer`, the test
`an_answer_in_the_mapped_form_is_the_target`, the plant
`warp-nc-mapped-answer-dropped`).

# T-549: `pod-warp`: name the certificate that the front door showed when its key is not the pinned one (PodUtils/podssh#234)

**Source:** PodUtils/podssh#234 (COORD-057 of podssh; PodUtils/podssh@T-585)
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh's message: in WARP's live runs (`warp-live.yml` run 41563996906;
`quick-tunnel-live.yml` run 41564000406, 2026-11-03), WARP's endpoint
showed a certificate of `O=Let's Encrypt, CN=YE1` in place of WARP's key,
once on a road with no proxy and once through a proxy that passes port
443 and terminates no TLS. Both times WARP's API failed too (500 to the
device's record), and a later try passed. podssh's old road said "a proxy
re-terminates TLS", which sent a user to look for a proxy that was not
there.

At `v0.40.0`, `pod-warp` reads the record again on a mismatch
(`open_after_mismatch`) and ends with "TLS handshake with the MASQUE front
door DOOR: MASQUE peer key does not match the pinned key". That blames no
proxy, but it does not say what the door showed, or what to do. The ask:

1. When the second try fails too, the line names the issuer of the
   certificate that the door showed (`der::issuer_words`). It says that
   WARP's side (with its API failing in the same minutes) or a proxy that
   re-terminates TLS can show one, and that a later try tells them apart:
   WARP's side passes on a later try, and a proxy fails each time. It names
   a proxy only where the road went through one.
2. A test against the stand-in edge with another certificate and no proxy:
   the line names the endpoint and the issuer, and no proxy. A plant with
   the proxy's words on the direct road fails it.

## Premise

- Read: `crates/pod-warp/src/open.rs` (`open_after_mismatch`),
  `crates/pod-warp/src/tls.rs` (`PIN_MISMATCH`, the verifier `PinnedKey`),
  `crates/pod-warp/src/der.rs` (`issuer_words`, used nowhere), and the
  stand-in edge of `crates/pod-warp/tests/common/edge.rs`, which shows
  self-signed certificates with an empty issuer.
- Read: when WARP's API fails, the read of the record fails first, and the
  line said "reading the device record again after a key mismatch" with
  no word of the door's certificate. That is the measured case of the ask.
- Read: `pod_core::Dial` has a `label` and no way to say whether a dial of
  a target goes through a proxy; `pod_proxy::Dialer` decides it for each
  target (`proxy_at`, with `NO_PROXY`).
- The freeze of T-339, T-412 and T-413 holds the consumers' WARP modules
  (podnet's src/warp, podssh's crates/podssh-warp) to fixes, not the
  crate: both consumers took `pod-warp`, and a change of a text of the
  crate is allowed (AGENTS.md, section 1).

## Approach

1. `tls.rs`: the verifier's failure names the issuer of the certificate
   that the door showed (`SHOWN`, `der::issuer_words`).
2. `pod_core::Dial::proxy_label(target)`: the proxy that a dial of a
   target goes through, by its label; none by default. `pod_proxy::Dialer`
   gives it from its decision (C300).
3. `open.rs`: when the key of the record read again does not match either,
   and when the read of the record fails, the line adds why: WARP's side
   shows such a certificate at times while its API fails, and a later try
   passes then; and, only where the way to the door goes through a proxy,
   that the proxy may re-terminate TLS, and then each try fails.
4. `Edge::show_certificate` in the stand-in edge, and a test with a
   certificate of `O=Let's Encrypt, CN=YE1`: no proxy, a proxy, and no API.

## Prove

```sh
cargo test -p pod-warp --all-features --test net
cargo test -p pod-proxy --all-features --test dial
sh scripts/plant-each.sh warp-t549-proxy-on-direct-road warp-t549-issuer-unnamed
```

## Done

2026-11-14, commit 2343c05. A key of the front door that is not the
pinned key now fails with "MASQUE peer key does not match the pinned key;
the door showed a certificate of ISSUER" (`tls::SHOWN`,
`der::issuer_words`). When the key of the record read again does not
match either, the line adds "the key of the device record read again does
not match either. WARP's side shows such a certificate at times, while its
API fails in the same minutes; a later try passes then."; where the way to
the door goes through a proxy, it adds "Or the proxy P re-terminates TLS:
then each try fails". When the read of the record fails, the line names
the door's issuer with the same words. `pod_core::Dial::proxy_label` and
its `pod_proxy::Dialer` implementation say whether a dial goes through a
proxy (C300).

`cargo test -p pod-core -p pod-proxy -p pod-warp --all-features`: 471
passed, none failed. New: `a_door_that_shows_another_certificate_names_its_issuer_and_a_proxy_only_on_its_road`
(the stand-in edge shows a certificate of `O=Let's Encrypt, CN=YE1`: on
the direct road the line names the door and the issuer and no proxy;
through a dial with a proxy it names the proxy; with no API it names the
issuer), and
`the_proxy_of_a_dial_is_named_by_its_label_and_a_direct_dial_has_none`.
Plants, each caught by hand: `warp-t549-proxy-on-direct-road` (the label
of the dial as a proxy on the direct road), `warp-t549-issuer-unnamed`;
`warp-pin-unchecked` was remade on the new code and caught.

# T-842: `pod-cloudflare`: a shutdown of a tunnel on the QUIC leg closes its connection before `shutdown` returns

**Source:** T-029 (found in the move of podnet's tests of the tunnel).
**Category:** defect
**Milestone:** M3
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

At a shutdown, the HTTP/2 reactor aborted its connection task and did not wait for it, so a connection to the edge stayed open after `TunnelHandle::shutdown` returned (fixed in T-029). The QUIC reactor calls `shutdown_graceful` on its control session and returns: whether its connection is closed when `shutdown` returns is not known.

## Premise

- Read: the QUIC reactor of `crates/pod-cloudflare/src/tunnel/`; the fix of the HTTP/2 reactor in the commit of the moved tests of T-029.
- Not measured: the close of the QUIC connection at a shutdown. T-1961 gives the QUIC edge of the stand-in (`Standin::start_quic`).

## Approach

A QUIC edge in the stand-in of `tests/`; a test that the edge sees the close of the connection before `shutdown` returns; the same wait as the HTTP/2 reactor.

## Prove

```sh
cargo test -p pod-cloudflare --all-features
```

# T-843: `static-probe`: its `main.rs` is at the limit of 500 lines

**Source:** T-029 (found when the probe took `pod-cloudflare`).
**Category:** chore
**Milestone:** M0
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`examples/static-probe/src/main.rs` has 500 lines, so the line of the next crate does not fit.

## Premise

- Read: `examples/static-probe/src/main.rs`.

## Approach

The calls of the probe go to a list in a module of their own, so that `main.rs` keeps the run and the report.

## Prove

```sh
cargo build -p static-probe
python3 -I scripts/check-size.py
```

## Done

2026-11-17. The helpers of the crates that are Linux only (`hostprobe`, `supervise`, `guest`, `enter`, `confine`, each with its form for another target) moved to `examples/static-probe/src/host.rs`; `main.rs` keeps the run and the report, 371 lines. `cargo build -p static-probe`, its clippy, `check-probe.py` and `check-size.py` pass; the probe runs and writes 49 lines of crates.

# T-849: `pod-cloudflare`: the watches that podnet ran: the pin of cloudflared, the header oracle, the planted loop of Cap'n Proto

**Source:** T-029, the adoption trial of podnet (finding 1 and 2).
**Category:** chore
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The trial patch removes podnet's `upstream.yml` and `tools/check-upstream.py`, whose inputs moved to the crate, and podnet's fuzz step that plants a loop of Cap'n Proto pointers. podcrates has no workflow that checks the pin of cloudflared against its releases, none that runs `crates/pod-cloudflare/tools/check-header-oracle.sh`, and its fuzz run has no planted loop of Cap'n Proto.

## Premise

- Read: `PodUtils/podnet:tools/check-upstream.py`, `PodUtils/podnet:.github/workflows/upstream.yml`; `crates/pod-cloudflare/tools/`; `.github/workflows/fuzz.yml` and `scripts/fuzz.sh`; `fuzz/fuzz_targets/capnp_message.rs`.

## Approach

1. Move `check-upstream.py` into `crates/pod-cloudflare/tools` with the paths of the crate; a weekly workflow runs it with a planted sum, and runs the header oracle.
2. The fuzz run of podcrates takes the planted loop of Cap'n Proto pointers, as podnet's did, and must fail with it.
3. Each check is listed in the scripts row of `docs/design.md`.

## Prove

```sh
python3 -I crates/pod-cloudflare/tools/check-upstream.py --self-test
sh crates/pod-cloudflare/tools/check-header-oracle.sh
```

## Correction

2026-11-17, items 1 and 3, fcafb3c: `crates/pod-cloudflare/tools/check-upstream.py` (podnet's check, on the paths of the crate; it enters the crate's directory first; listed in `SOURCES`) and the job `cloudflared` of `.github/workflows/upstream.yml`: the pinned files against the pin and against the newest release, a planted sum that must exit 1, and `check-header-oracle.sh`. The oracle needed the example `dump_headers`, which the crate did not have (the cases of the script, sorted pairs, `---`), and built into a second target inside the crate: it now takes the target of the workspace. Run here: the check passes (10 files, 0 faults) and notes cloudflared 2026.11.0 with the same files; the planted sum exits 1; the oracle passes against Go and against the recorded file. The move of the pin is T-851.

Item 2, d34ef23: the input of podnet's step "A planted pointer loop ends" (one segment of two words, a root struct with a pointer to itself) is the seed `fuzz/seeds/capnp_message/pointer_loop`: each fuzz run takes it with `-timeout=10`, and the stable test of `fuzz/` runs it and its mutations (14 tests pass). The unit test `a_pointer_loop_ends_with_an_error` of the crate holds the same rule.

## Done

2026-11-17: items 1, 2 and 3, as the Correction says. The move of the pin is T-851.

# T-850: `pod-core`: one clean text of a peer: the strip of escape sequences and the words of a TLS failure

**Source:** T-029, the adoption trial of podnet (finding 5).
**Category:** chore
**Milestone:** M0
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_cloudflare::text::clean`, podnet's `report::clean` and `pod_core::text::multi_line` are three rules of a clean text of a peer, where `pod-core` says that there is one. Copies of `path_and_query` and `tls_text` stay in `podnet-core`, as podnet uses them out of the tunnel.

## Premise

- Read: `crates/pod-core/src/text.rs`; `crates/pod-cloudflare/src/text.rs` (or its `clean`); `crates/pod-cloudflare/src/fail.rs` (`tls_text`); the adoption patch adoption/podnet/pod-cloudflare.patch (removed at podnet's take).

## Approach

The strip of escape sequences and `tls_text` go into `pod_core::text`; `pod-cloudflare` calls them, and makes `path_and_query` public, so that podnet removes its copies. A test of each rule against the cases of the three copies.

## Prove

```sh
cargo test -p pod-core -p pod-cloudflare --all-features
```

## Done

2026-11-17, 55d990853 and 9ab942b: `pod_core::text::one_line` and `multi_line` first take out each escape sequence of a terminal whole (`without_escapes`): a CSI (ESC `[` or U+009B) up to its final byte, an OSC (ESC `]` or U+009D) up to BEL or ST, and another escape with its intermediates and its final character. Before, only ESC went, and its parameters (`[2J`, `]0;title`) stayed as text. `pod_cloudflare::text::clean` is now `multi_line`; the body of a refused quick tunnel and the destination in a log line take `one_line`; `proxy::path_and_query` is public, and `fail::tls_text` was already, so podnet can drop its copies. Tests: `each_escape_sequence_goes_with_its_parameters` (pod-core), and 13 tests of `pod-core`, `pod-egress`, `pod-incus`, `pod-session`, `pod-ws`, `pod-proxy` and `pod-cloudflare` that held the old leftovers now hold the clean text. The plant `fuzz-one-line-escape` skips the strip too, and is caught. The tests of those seven crates and of `fuzz/` pass.

# T-851: `pod-cloudflare`: the pin of cloudflared moves to 2026.11.0

**Source:** T-849 (the check notes a newer release with the same files).
**Category:** chore
**Milestone:** M3
**Priority:** P3
**Effort:** S
**Status:** partial

## Problem

The pin of cloudflared is 2026.10.7. cloudflared 2026.11.0 (released 2026-11-12, commit `b0297f0`) has the same bytes in each pinned file. The fact `cloudflared-tag` of `pod-services` (the text "NAME speaks cloudflared TAG") and the sources of the facts of the edge and of the quick tunnels cite 2026.10.7, with the files `connection/protocol.go`, `cmd/cloudflared/tunnel/cmd.go` and `edgediscovery/allregions/discovery.go`, which the pin does not follow.

## Premise

- Read: `crates/pod-cloudflare/src/cloudflare/cloudflared-pin.txt`; `crates/pod-services/services/cloudflare-tunnel-edge.toml` and `trycloudflare.toml`; `crates/pod-cloudflare/src/cloudflare/schema.rs`; `crates/pod-cloudflare/src/config/tests.rs`.

## Approach

1. Compare each cited file of cloudflared at the two tags; read each that changed.
2. Move the pin, the fact `cloudflared-tag`, the sources with their dates, and the texts and tests that name the tag, in one commit; the test of `config` takes the tag from `speaks()`.
3. Add the cited files that the pin does not follow to the pin as `source` lines.

## Prove

```sh
python3 -I crates/pod-cloudflare/tools/check-upstream.py
sh scripts/plant-each.sh cloudflare-edge-offers-tls12
cargo test -p pod-cloudflare -p pod-services --all-features
```

## Correction

2026-11-17: each cloudflared file that the facts cite (`connection/protocol.go`, `cmd/cloudflared/tunnel/cmd.go`, `cmd/cloudflared/tunnel/quick_tunnel.go`, `edgediscovery/allregions/discovery.go`, `tlsconfig/cloudflare_ca.go`, `features/features.go`) has the same blob at 2026.10.7 and at 2026.11.0. The fact `cloudflared-tag` is a ruling over the pins of the consumers (podnet's, now the crate's, and podssh's at 2026.10.6), and podssh's words come from it: the move goes with the README table of the two pins and with podssh, by its hand-off.

# T-853: `pod-cloudflare`: two `Protocol` types, one of them with no user in the crate

**Source:** T-029 (found in the edit of the comments of `pod-cloudflare` to ASD-STE100).
**Category:** chore
**Milestone:** M3
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The crate has two public types for the edge protocol. `config::Protocol` (`auto`, `quic`, `http2`) is the type of `Config::protocol`, and `tunnel::plan::leg_plan` reads it. `cloudflare::Protocol` has the same three values, with `parse`, `as_str` and `candidates`; only its own tests use it. `config::Protocol::resolved` has no caller in the crate. Its comment said that HTTP/2 gives an error at start, which is false: the leg plan has the HTTP/2 legs (the comment is corrected).

## Premise

- Read: `crates/pod-cloudflare/src/config.rs`, `src/cloudflare/mod.rs`, `src/tunnel/plan.rs`, and a search of the crate for `cloudflare::Protocol`, `candidates()` and `.resolved()`.
- Not read: the code of podnet and podssh. A consumer can use one of the two types.

## Approach

1. Search podnet and podssh for `pod_cloudflare::cloudflare::Protocol`, `candidates` and `resolved`.
2. Keep one type, `config::Protocol`, with the `as_str` of the other. Remove `cloudflare::Protocol` and `resolved`, or move their users to the kept type.
3. Name the change in the notes of the release, for the consumers.

## Prove

```sh
grep -rn 'cloudflare::Protocol\|fn resolved\|fn candidates' crates/pod-cloudflare/src
cargo clippy -p pod-cloudflare --all-targets --all-features -- -D warnings
cargo test -p pod-cloudflare --all-features
```

## Done

2026-11-17, 2781e1b1f: `config::Protocol` is the one type of the edge protocol, with `parse` and now `as_str` (the name, as cloudflared writes it). `cloudflare::Protocol` (with its `candidates`) and `config::Protocol::resolved` are gone: no caller in the crate, and a search of the code of PodUtils on GitHub found none (podssh's own `resolved` and `candidates` are of other types). The test `config::tests::protocols_parse_the_way_cloudflared_spells_them` replaces the two tests of the removed type, and checks that `parse(as_str())` gives the value back. The Prove grep finds nothing; clippy and the tests of `pod-cloudflare` pass. The notes of the next release name the removal.

# T-931: `pod-cloudflare`: a quick tunnel opens two edge connections; cloudflared opens one

**Source:** T-930 (the read of `cmd/cloudflared/tunnel/quick_tunnel.go` at `2026.11.1`); T-915 (two registrations at the stand-in edge).
**Category:** defect
**Milestone:** M3
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

cloudflared sets `HaConnections` to 1 for a quick tunnel ("Quick tunnels shouldn't be used for production usage, so, use a single connection instead"). `pod-cloudflare`'s `Config::default()` has `ha_connections: 2` for each tunnel, the quick tunnel too. The edge of `trycloudflare.com` gets two registrations for one quick tunnel.

## Premise

- Read: `quick_tunnel.go` at `2026.10.7` and `2026.11.1`; `crates/pod-cloudflare/src/config.rs` (`Config::default`); `src/tunnel.rs` (the HA legs).
- Not read: podnet's reason for two legs of a quick tunnel, if it has one (its `src/` before the move).

## Approach

Ask podnet (a COORD issue) whether two legs of a quick tunnel are its choice. If not: a quick tunnel (`Credentials::Quick`) takes one connection unless the caller sets `ha_connections`; a named tunnel keeps 2.

## Prove

```sh
cargo test -p pod-cloudflare --all-features --test quick_tunnel_standin
```

## Done

2026-11-18: podnet answered (PodUtils/podnet#654, 13:20 UTC): two edge connections for a quick tunnel are its choice, for redundancy; `podnet --ha-connections 1` gives the one connection of cloudflared. No change of behaviour: the doc of `Config::ha_connections` (`crates/pod-cloudflare/src/config.rs`) says the default, its reason, and how to get cloudflared's one connection. The test of the behaviour that stays: `crates/pod-cloudflare/tests/quick_tunnel_standin.rs` (a quick tunnel registers one leg to `ha_connections` legs at the stand-in edge).

# T-985: `pod-cloudflare`: an error line names the request two times with a proxy that does not answer (PodUtils/podnet#658)

**Source:** PodUtils/podnet#658 (COORD-111 of podnet, PodUtils/podnet@T-497), part 1.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet `0.4.0-beta.17` (podcrates `v0.78.1`) with a proxy where nothing listens:

```text
$ podnet tunnel --hello-world --proxy http://127.0.0.1:1
podnet: provisioning quick tunnel: request to the quick-tunnel service failed: POST https://api.trycloudflare.com/tunnel: POST https://api.trycloudflare.com/tunnel: api.trycloudflare.com:443 through the proxy http://127.0.0.1:1: could not reach the proxy 127.0.0.1:1: could not connect to 127.0.0.1:1: Connection refused (os error 111)
```

`pod_proxy::Client::send` names the request (`within` in `crates/pod-proxy/src/client.rs`), and `pod_cloudflare::Host::send` names it again (`sent` and `fail::wrap` in `crates/pod-cloudflare/src/host.rs` and `crates/pod-cloudflare/src/fail.rs`). The class is "an error line names each cause once". The same pattern is in other callers of `pod_proxy::Client::send`: `pod-devtunnel` (`wrap` of `crates/pod-devtunnel/src/failure.rs` after `POST URL` in `crates/pod-devtunnel/src/login.rs`) and `pod-services-watch` (`Net::send` in `crates/pod-services-watch/src/net.rs` puts the URL before the text of the failure).

## Premise

- Read: PodUtils/podnet#658; `crates/pod-proxy/src/client.rs` (`within`); `crates/pod-cloudflare/src/host.rs`, `src/fail.rs`; `crates/pod-core/src/failure.rs` (`Failure::chain` names a cause only when its text is not in the line already, so a text that holds its cause and adds a lead in front repeats the lead).
- Not measured: podnet's line after the fix (podnet measures it with its rows of PodUtils/podnet@T-452).

## Approach

One helper of `pod-core`: `pod_core::failure::lead(LEAD, TEXT)` gives `LEAD: TEXT`, or `TEXT` alone when `TEXT` starts with `LEAD` already. `fail::wrap` of `pod-cloudflare` and `within` of `pod-proxy` use it. `pod-devtunnel`'s `wrap` puts the text of the cause in the text of the failure through the helper. `pod-services-watch` keeps the text of the failure, which names the request. A test sends a request through a proxy that does not answer and counts the request and the proxy in the line.

## Prove

```sh
cargo test -p pod-core --all-features
cargo test -p pod-cloudflare --all-features --lib host::tests
cargo test -p pod-proxy --all-features
cargo test -p pod-devtunnel --all-features
cargo test -p pod-services-watch --all-features
```

## Done

2026-11-20, 993bf43. `pod_core::failure::lead` (call C827) puts words before a text once; `pod-cloudflare`'s `fail::wrap` and `Host::send`, `pod-proxy`'s `within` and `pod-devtunnel`'s `wrap` use it, and `pod_proxy::client::Request::line` gives the words of the request. `pod-services-watch` keeps the words of the failure. A reset of the TLS handshake keeps its cause without the words of the request (`Failure::into_source`). The line now: `POST https://api.example/tunnel: could not reach the proxy 127.0.0.1:P: could not connect to 127.0.0.1:P: Connection refused (os error 111)`. Tests, each failed before the fix with 2 names of the request: `crates/pod-cloudflare/src/host.rs::a_dead_proxy_names_the_request_once`, `a_reset_in_the_tls_handshake_is_named`, `crates/pod-devtunnel/tests/login.rs::a_dead_base_names_the_request_once`, `crates/pod-services-watch/tests/watches/http.rs::a_dead_host_names_the_url_once`; and `failure::tests::a_lead_is_said_once` of `pod-core`. `cargo test` of `pod-core`, `pod-proxy`, `pod-cloudflare`, `pod-warp`, `pod-ws`, `pod-devtunnel` and `pod-services-watch` with `--all-features`: 1028 passed, 0 failed, 5 ignored; clippy of the same crates with `-D warnings`: clean.

# T-986: `pod-warp`: an error of the WARP API names a proxy that does not answer once for each host (PodUtils/podnet#658)

**Source:** PodUtils/podnet#658 (COORD-111 of podnet, PodUtils/podnet@T-497), part 2.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet with a proxy where nothing listens:

```text
$ podnet warp proxy --proxy http://127.0.0.1:1 --listen 127.0.0.1:0
podnet: the WARP API at https://api.devices.cloudflare.com (before: https://api.cloudflareclient.com: POST https://api.cloudflareclient.com/v0a5641/reg: api.cloudflareclient.com:443 through the proxy http://127.0.0.1:1: could not reach the proxy 127.0.0.1:1: could not connect to 127.0.0.1:1: Connection refused (os error 111)): POST https://api.devices.cloudflare.com/v0a5641/reg: api.devices.cloudflare.com:443 through the proxy http://127.0.0.1:1: could not reach the proxy 127.0.0.1:1: ...
```

When each host of the API fails at the same hop (the proxy), the line names the proxy once for each host, and names each host two times (`at BASE` and the URL of the request). The ask: name the proxy once, and the hosts in one list.

## Premise

- Read: PodUtils/podnet#658; `crates/pod-warp/src/api.rs` (`Api::send`); `crates/pod-proxy/src/race.rs` (`group_errors`: one entry for each text, with its addresses); podnet's dialer (PodUtils/podnet:src/egress.rs, `failed`: the `DialError` of `pod-proxy` under the words of podnet).
- Not measured: podnet's line after the fix.

## Approach

`Api::send` finds the hop that each failed host shares: the outer `Failure` or `DialError` of the chain whose text is the same for each host. `group_errors` of `pod-proxy` takes a key of any type and a noun, and folds the hosts with the same text into one entry: `the WARP API: each host failed: 2 hosts (https://api.cloudflareclient.com, https://api.devices.cloudflare.com): could not reach the proxy 127.0.0.1:1: ...`. The cause of the failure is the shared hop, so a caller reads the `DialError` and its cut. With no shared hop, each host has its own entry, which its URL names. A test through a proxy that does not answer counts the proxy in the line.

## Prove

```sh
cargo test -p pod-warp --all-features --test register
cargo test -p pod-proxy --all-features --lib race::tests
```

## Done

2026-11-20, 993bf43. `Api::send` gives `each_failed`: the hop that each failed base shares (the outer `Failure` or `DialError` of each chain with the same text) is one entry of `pod_proxy::group_texts`, and stays the cause of the failure (`EachHost`), so a caller reads its `DialError`. With one base, the line names the request once: `the WARP API: POST https://HOST/...: ...`. The line now: `the WARP API: each host failed: 2 hosts (https://api.one.example, https://api.two.example): could not reach the proxy 127.0.0.1:P: could not connect to 127.0.0.1:P: Connection refused (os error 111)`. Tests: `crates/pod-warp/tests/register.rs::each_api_host_failed_at_the_proxy_names_it_once` (failed before the fix: 2 names of the proxy) and `api::tests::each_base_failed_at_one_hop_names_it_once` (the chain of podnet's dialer, a `DialError` under its own words). `cargo test -p pod-warp --all-features` and `-p pod-proxy`: green (the run of T-985).

# T-1116: `pod-cloudflare`: the edge refuses a new quick tunnel with "Tunnel not found" for more than three tries, and the start exits 69 (PodUtils/podnet#685)

**Source:** PodUtils/podnet#685 (COORD-113 of podnet).
**Category:** defect
**Milestone:** M3
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podnet `live` run 45169011007 (job 137677158556), a quick tunnel with `--protocol quic --transport direct`: the edge answered `Unauthorized: Tunnel not found (retry: yes, after 1 s)` to a quick tunnel made some seconds before. `register_retrying_with` of `crates/pod-cloudflare/src/tunnel/plan.rs` made 3 tries (`REGISTER_TRIES`) in about 2 s, and the start failed with exit 69. The earlier live run 42060806281 showed the same for a named tunnel. The asks:

1. For a refusal with retry: yes, a time budget in place of 3 tries: up to 30 s from the first refusal; each wait is the longer of `retry_after` and `pod_core::backoff(n)`, at most 5 s. The same quick tunnel keeps its name. `leg_budget` and `attempt_limit` include the budget. A refusal with retry: no fails at once.
2. "no edge leg worked" in `crates/pod-cloudflare/src/tunnel.rs` keeps the class and the cause: when each leg failed with a refusal with retry: yes, the class is TempFail (exit 75), not Unavailable; the typed `fail::Refused` stays in the chain, so `fail::find::<Refused>` finds it. A typed refusal gave exit 77 and the joined failure 69.
3. The stand-in of the edge (`crates/pod-cloudflare/src/standin/edge.rs`) gets a refusal with retry and a script of replies, so a test can refuse N times, then accept.

## Premise

- Read: PodUtils/podnet#685; `crates/pod-cloudflare/src/tunnel/plan.rs`, `src/tunnel.rs`, `src/fail.rs` (`From<Refused>` gives TempFail to a refusal with retry: yes), `src/cloudflare/schema.rs` (`ConnectionError`: `retryAfter` in ns at word 0, `shouldRetry` at bit 64), `src/standin/edge.rs`, `crates/pod-core/src/backoff.rs`.
- Read: podnet at its head (a shallow clone): it takes `standin::quic` only, and no code of podnet matches `standin::Reply`; `src/report.rs` and `src/tunnel.rs` of podnet read the joined text and the typed refusal, and the text of "no edge leg worked" stays.
- Not measured: the time in which the real edge knows a new quick tunnel (the live runs show more than 2 s).

## Approach

- `register_retrying_with`: the first refusal with retry: yes sets a deadline of `REGISTER_BUDGET` (30 s); a new try starts while the deadline is not reached; each wait is `register_wait(retry_after, n)` (the longer of the two, from 1 s to 5 s), cut at the deadline. The last refusal comes back with its class and its type.
- `leg_budget(one_try)` is two tries and the budget (the first try, the retries, and a last try that starts at the deadline): 110 s for `quic`, 210 s for `http2` (call C912).
- `no_leg_worked(plan, failed)` in `plan.rs`: the text of each leg, the stage of the last leg and the last failure as the cause; TempFail when each leg failed with a refusal with retry: yes, else Unavailable.
- The stand-in: `Reply::RefuseRetry { cause, after }`, `Edge::script(replies)`, `Standin::start_here` and `Standin::start_tunnel` (the stand-in on the runtime of a test with a paused clock). `Reply` is `#[non_exhaustive]`: no consumer matches it.
- Tests on the paused clock of tokio; the tests of the stand-in step the clock by hand, as the auto-advance fires the timeouts of the handshakes while the loopback delivers.

## Prove

```sh
cargo test -p pod-cloudflare --all-features --lib tunnel::tests
cargo test -p pod-cloudflare --all-features
cargo clippy -p pod-cloudflare --all-targets --all-features -- -D warnings
```

## Done

2026-11-23, bcdbc9a9. `register_retrying_with` tries a registration that the edge refuses with retry: yes again for `REGISTER_BUDGET` (30 s) from the first refusal; each wait is `register_wait` (the longer of the wait of the edge and `pod_core::backoff::backoff`, from 1 s to 5 s), cut at the deadline. `leg_budget` is two tries and the budget: 110 s for `quic`, 210 s for `http2` (T-1117 for the documents of podnet). `no_leg_worked` gives TempFail (exit 75) when each leg failed with a refusal with retry: yes, else Unavailable, and keeps the last failure as its cause, so `fail::find::<Refused>` finds it. The stand-in: `Reply::RefuseRetry`, `Edge::script`, `Standin::start_here`, `Standin::start_tunnel`; `Reply` is `#[non_exhaustive]` (no consumer matches it). Tests, each failed before the fix (3 tries in 8.3 s of the clock, then Unavailable with no typed cause): `tunnel::tests::a_quick_tunnel_that_the_edge_does_not_know_yet_starts_with_one_provision` (5 refusals, then one accept, one provision), `tunnel::tests::a_refusal_with_retry_at_each_try_fails_after_the_budget_as_tempfail`; and `tunnel::tests::the_class_of_no_edge_leg_worked`, `tunnel::tests::the_wait_of_a_retry_is_the_longer_of_the_edge_and_the_backoff`, `tunnel::tests::a_slow_registration_completes_in_the_serial_limit`. `cargo test -p pod-cloudflare --all-features`: 213 passed, 0 failed; the tunnel tests 12 runs of 32 passed; clippy of the crate with `-D warnings`: clean; `plant-each.sh --apply`: 0 stale.

# T-1117: podnet's documents give the serial limits of the legs of `pod-cloudflare` as 130 s and 280 s; T-1116 makes them 110 s and 210 s

**Source:** T-1116 (a finding of its work).
**Category:** docs
**Milestone:** M3
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`PodUtils/podnet:docs/tunnels.md` and `PodUtils/podnet:docs/protocol.md`, section 3.3, give the time limit of a leg attempt with `--leg-failover serial`: 130 s for `quic`, 280 s for `http2` and `http2+relay` (3 tries and 2 waits of 5 s). T-1116 changes `leg_budget` of `crates/pod-cloudflare/src/tunnel/plan.rs` to two tries and the time budget of 30 s: 110 s for `quic`, 210 s for `http2`. With the tag of T-1116, podnet's documents state values that the crate does not use. podcrates does not edit podnet.

## Premise

- Read: the two documents of podnet at its head (a shallow clone), and the test `the_serial_limit_covers_the_budgets_of_each_leg` of `crates/pod-cloudflare/src/tunnel/tests.rs`, which holds the new values.
- Not measured: a serial start against the live edge with the new limits.

## Approach

With the release that carries T-1116, the coordinator gives podnet the new values and their rule on PodUtils/podnet#685 (COORD-113): the serial limit of a leg is two tries and the 30 s budget of the retries. podnet changes its two documents. Close this entry when podnet's documents give 110 s and 210 s.

## Prove

```sh
cargo test -p pod-cloudflare --all-features --lib tunnel::tests::the_serial_limit_covers_the_budgets_of_each_leg
```

## Done

2026-11-24, partial: podnet took `v0.82.1` in `a0b727c` (PodUtils/podnet#708, COORD-116). `PodUtils/podnet:docs/protocol.md`, section 3.3, gives 110 s and 210 s, and `PodUtils/podnet:docs/tunnels.md` gives the budget of 30 s for the new tries. One sentence stays in `PodUtils/podnet:docs/tunnels.md` and in its copy in `PodUtils/podnet:llms-full.txt`: "130 seconds for `quic`, 280 seconds for `http2`". Close this entry when podnet's head has 110 and 210 there.

2026-11-25: podnet took `v0.83.0` in `a6a6ccb` (PodUtils/podnet#710, COORD-118). At that commit, `PodUtils/podnet:docs/tunnels.md` gives "110 seconds for `quic`, 210 seconds for `http2` and `http2+relay`", section 3.3 of `PodUtils/podnet:docs/protocol.md` gives 110 s and 210 s, and `llms-full.txt` has the same two texts (podnet's `4a4361a`). Only the notes of the release `v0.3.0-beta.12` keep 130 s and 280 s, as the text of that release. Check, in a clone of podnet at `a6a6ccb`: `grep -rnE "\b(130|280) ?(s|seconds)\b" docs README.md llms-full.txt src crates`.

# T-1133: `pod-warp`: an enrolment through a dead proxy loses the stage Proxy, and an answer that is not JSON shows no word of its body (PodUtils/podnet#707, ask 9)

**Source:** PodUtils/podnet#707 (COORD-115 of podnet, PodUtils/podnet@T-521, PodUtils/podnet#695), ask 9.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask of podnet: "`crates/pod-warp/src/provider.rs` (two lines of v0.82.0): `EnrolError::Unreachable` keeps the failure (its stage Proxy or Dns) as the source. `register.rs` (two lines): an answer that is not JSON gets one safe line of its body, as `ProvisionError::Decode` does. Tests: an enrolment through a dead proxy gives a chain with the stage Proxy; a 200 answer "pod-lab stand-in" gives that text."

`of_api` keeps only the text of the failure in `EnrolError::Unreachable(String)`, and `EnrolError::failure` is a `Failure` at the stage Warp with no cause. `device_of` and `json_of` say `the WARP API answer does not decode (N bytes)` with no word of the body. Also, `of_api` makes an answer that does not decode (class Protocol) `Unreachable`: "the provider's API did not answer". The body of a refusal 1015 (`registration_error`) goes into the line with no clean of its control characters.

## Premise

- Read: PodUtils/podnet#707; `crates/pod-warp/src/provider.rs`, `src/register.rs`, `src/api.rs`; `crates/pod-cloudflare/src/quicktunnel.rs` (`redact`, the body of `ProvisionError::Decode`); podnet's second path (PodUtils/podnet:crates/podnet-core/src/hop.rs, `of_words`; it builds `EnrolError::Unreachable` from its text in PodUtils/podnet:src/warp/h3.rs).
- Not measured: podnet's line after the fix.

## Approach

A new variant `EnrolError::NoAnswer(PathFailure)` beside `Unreachable(String)` (podnet builds `Unreachable` and matches no variant with no wildcard): `PathFailure` shares the `Failure` of the path, and `EnrolError::failure` gives it as the cause, at its own stage, under the failure at the stage Warp. `of_api` gives `NoAnswer` for a failure with no status, and `Protocol` for an answer that does not decode. `device_of`, `json_of` and `registration_error` give one line of the body through one helper of `pod-core`, `pod_core::text::body_line` (the value of each secret key replaced, safe for a terminal, cut), which `pod-cloudflare`'s `redact` also uses. Tests: an enrolment through a dead proxy, a 200 answer `pod-lab stand-in`.

## Prove

```sh
cargo test -p pod-warp --all-features --lib provider::tests register::tests
cargo test -p pod-core --all-features --lib text::tests
cargo test -p pod-cloudflare --all-features --lib quicktunnel::tests
```

## Done

2026-11-24, 67980e7. `EnrolError::NoAnswer(PathFailure)` keeps the shared `Failure` of the path; `EnrolError::failure` gives a `Failure` at its stage under the failure at the stage Warp. `of_api` gives `Protocol` for an answer that does not decode. `device_of`, `json_of` and `registration_error` use `pod_core::text::body_line` (call C918). Tests: `provider::tests::an_enrolment_through_a_dead_proxy_keeps_the_stage_of_the_proxy` (before the fix the chain had the stage Warp alone) and `register::tests::an_answer_that_is_not_json_names_its_body` (before the fix the text had no word of the body), `text::tests::the_line_of_a_body_hides_its_secrets_and_keeps_its_words` of `pod-core`. `sh scripts/agent/check.sh`: each step 0.

# T-1134: `pod-cloudflare`: the chain of a refused origin says the error of I/O two times (PodUtils/podnet#707, ask 10)

**Source:** PodUtils/podnet#707 (COORD-115 of podnet, PodUtils/podnet@T-522, PodUtils/podnet#696), ask 10.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask of podnet: "`crates/pod-cloudflare/src/origin.rs` (`dial_unix`) and `fail.rs` (`io_fail`): the text holds the I/O error, and the error is also its source, so `{:#}` says the cause twice. Test: `{:#}` of a refused origin says "Connection refused" once."

The rows of PodUtils/podnet#696:

```text
  fail  origin 1      http://127.0.0.1:1: connecting to 127.0.0.1:1: Connection refused (os error 111): Connection refused (os error 111)
  fail  origin 1      http://nowhere.invalid:80: resolving the origin nowhere.invalid: failed to lookup address information: Name does not resolve: failed to lookup address information: Name does not resolve
```

## Premise

- Read: PodUtils/podnet#707 and #696; `crates/pod-cloudflare/src/fail.rs` (`caused`, `IoFail`, `wrap`); `crates/pod-cloudflare/src/origin.rs` (`connect_origin`, `dial_unix`); `crates/pod-core/src/failure.rs` (`Failure::caused`: the text comes before the text of the cause in `chain`).
- Not measured: podnet's rows after the fix.

## Approach

`io_fail` and the failed connect of `connect_origin` give the words of the step as the text and the error of I/O as the cause, as `Failure::caused` of `pod-core` says: `chain` and each text of the chain joined (`{:#}` of anyhow) say the cause once. The `Display` of such a failure is the step alone; `chain` is the whole line. A test refuses an origin on TCP and one through `io_fail`.

## Prove

```sh
cargo test -p pod-cloudflare --all-features --lib origin::tests
```

## Done

2026-11-24, 67980e7. `fail::io_step` gives the step as the text and the error of I/O as the cause; `io_fail` and `connect_origin` use it. A row now: `connecting to 127.0.0.1:P: Connection refused (os error 111)`, once. Test: `crates/pod-cloudflare/src/origin.rs::a_refused_origin_says_its_cause_once` (failed before the fix: 2 times). `sh scripts/agent/check.sh`: each step 0.

# T-1135: `pod-cloudflare`: each failure of `fail::caused`, `or_fail` and `wrap` holds the text of its cause and the cause, so a reader that joins each text of the chain says the cause two times

**Source:** T-1134 (a finding of its work).
**Category:** defect
**Milestone:** M3
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`fail::caused` of `pod-cloudflare` (and `OrFail::or_fail`, which calls it) writes `TEXT: CAUSE` as the text and keeps the cause as the source. `fail::wrap` (`Context::context`) writes `LEAD: CHAIN` and keeps the failure as the source. `Failure::chain` says each cause once, but a consumer that joins each text of the chain (anyhow's `{:#}`, as podnet's rows of PodUtils/podnet#696 do) says each cause two times or more. T-1134 changes `io_fail` and the connect of an origin alone. `Failure::io` and `From<DialError> for Failure` of `pod-proxy` have the same form (text and cause with the same words). About 100 calls in `pod-cloudflare` use `caused` and `or_fail`, and the crate and its tests print a failure with `{}` and expect the cause in it.

## Premise

- Read: `crates/pod-cloudflare/src/fail.rs`; `crates/pod-core/src/failure.rs`; the calls of `caused`, `or_fail` and `context` in `crates/pod-cloudflare/src/`.
- Not measured: the count of lines of `pod-cloudflare` and its consumers that print a failure with `{}` and not with `chain`.

## Approach

One rule for the workspace, in `docs/design.md`, section 1, rule 9: the text of a failure says its own step, and `chain` says the causes; a reader of a line uses `Failure::chain` or a join of each text of the chain. `caused` and `wrap` of `pod-cloudflare` then keep the step alone as the text, and each `{}` of a failure in the crate becomes `chain()`. Read the consumers (podnet's `exit::text`, its rows of `--check`) before the change, and give them the rule by a COORD issue.

## Prove

```sh
cargo test -p pod-cloudflare --all-features
```

## Done

2026-11-25, this commit. The rule is in `docs/design.md`, section 1, rule
9: the text of a failure says its own step, and `Failure::chain` says the
causes. In `pod-cloudflare`: `fail::caused` (and `OrFail::or_fail`) keeps
the step alone as the text; `fail::wrap` (`Context::context`) keeps the
step alone, and gives a failure whose chain starts with the step (the
request that `pod-proxy` names) back as it is; `From<Refused> for
Failure` has the text "the edge refused the registration", and the
`Display` of `Refused` no longer starts with those words. Each line of
the crate that says a `Failure` (the events `tunnel.leg_failed`,
`tunnel.reconnect`, the registration of an edge connection, the stop of
`ReconnectPolicy`, the result of `discover`, of `tunnel::verify` and of
`no_leg_worked`, and the `tracing` fields) uses `chain()`. The test
helper `each_text` (a join of each text of the chain) moves from
`origin.rs` to `testing.rs`, for the tests of `fail.rs` and `origin.rs`.

The test. `crates/pod-cloudflare/src/fail.rs::a_joined_chain_says_each_cause_once`
(`caused`, `or_fail`, `context`, and a context whose step the chain
names already) failed on the code before: `the handshake: no route to
the edge: no route to the edge` (2 times). The tests that read a
failure with `{}` or `{:#}` and expect a cause now read `chain()`
(`config/tests.rs`, `tunnel/tests.rs`, `fail.rs`,
`tests/quick_tunnel_standin.rs`). `cargo test -p pod-cloudflare
--all-features`: 203 unit tests and each integration test pass. `cargo
clippy -p pod-cloudflare --all-targets --all-features -- -D warnings`,
`cargo doc -p pod-cloudflare --no-deps --all-features` with `-D
warnings`, `cargo fmt --all --check` and `cargo check --manifest-path
fuzz/Cargo.toml` pass; `sh scripts/plant-each.sh --apply`: 0 stale.

New entry: T-1351 (the failures whose text holds the words of a typed
cause: `From<ProvisionError>`, `no_leg_worked`, the texts with a hint,
`Failure::io` of `pod-core`, `From<DialError>` of `pod-proxy`).

For the hand-off: podnet sees a change. The `Display` of a failure of
`pod-cloudflare` now gives its step alone (`provisioning quick tunnel`,
`the edge refused the registration`); a line for the user takes
`Failure::chain()` or anyhow's `{:#}`, and each says each cause once.
podnet's `exit::text` and its rows of `--check` must read the chain. The
coordinator gives the rule to the consumers by a COORD issue.

# T-1351: `pod-cloudflare`, `pod-core`, `pod-proxy`: a failure whose text holds the words of its typed cause says them two times to a reader that joins the chain

**Source:** T-1135 (a finding of its work).
**Category:** defect
**Milestone:** M3
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

After T-1135, `fail::caused`, `or_fail`, `wrap` and the refusal of a
registration keep the step alone as the text. Other failures still hold
the words of their cause in their text and keep the cause as the source.
`Failure::chain` says each cause once, but a reader that joins each text
of the chain (anyhow's `{:#}`, podnet's rows of PodUtils/podnet#696) says
the words two times:

- `From<ProvisionError> for Failure` (`crates/pod-cloudflare/src/quicktunnel/error.rs`):
  the text is the text of the `ProvisionError`, and the source is the
  `ProvisionError`; for `Http`, the text also holds the chain of the inner
  failure, which is the source of the source.
- `tunnel::plan::no_leg_worked`: the text names the chain of each leg, and
  the source is the failure of the last leg.
- The texts that quote their cause and add what to do: the TLS of an edge
  leg of HTTP/2 (`edge_h2/leg.rs`, `tls_text` of the error of I/O, which is
  the source), `host::sent` (a reset during the TLS handshake), and the
  UDP socket of QUIC (`cloudflare/quic.rs`, `build_endpoint`).
- `Failure::io` of `pod-core` (the text is the text of the error of I/O)
  and `From<DialError> for Failure` of `pod-proxy`.
- `pod-warp`: `tls::handshake_failure` (the text holds the error of I/O,
  which is the source) and the fold of the failed doors in `open.rs` (the
  text holds the text of the failure that is the source). T-1366 makes
  `after_mismatch` of `open.rs` follow the rule; these two stay here.

## Premise

- Read: `crates/pod-cloudflare/src/quicktunnel/error.rs`,
  `crates/pod-cloudflare/src/tunnel/plan.rs`,
  `crates/pod-cloudflare/src/edge_h2/leg.rs`,
  `crates/pod-cloudflare/src/host.rs`,
  `crates/pod-cloudflare/src/cloudflare/quic.rs`,
  `crates/pod-core/src/failure.rs`.
- Not measured: the count of the callers of `Failure::io` and of
  `From<DialError>` in the workspace, and which of them a consumer prints
  with a join of the chain.

## Approach

Apply the rule of `docs/design.md`, section 1, rule 9: the text of a
failure says its own step. A typed cause whose `Display` is the whole line
(`ProvisionError`) gets a `Display` of its detail, and the failure the
step ("provisioning the quick tunnel"); the context of `tunnel::plan` then
does not repeat it. `no_leg_worked` keeps the text of each leg and no
source with the same words, or keeps the typed refusal alone as the cause.
A text with a hint keeps its hint and drops the words of the cause.
`Failure::io` takes a step. Each change gets a test with the join of the
chain (`crate::testing::each_text` of `pod-cloudflare`).

## Prove

```sh
cargo test -p pod-cloudflare --all-features
cargo test -p pod-core --all-features
cargo test -p pod-proxy --all-features
```

## Done

2026-11-25, this commit. `pod-core`: `Failure::io(stage, step, e)` takes a step: the text is the step, and the error of I/O is the cause; each of the 43 callers names its step (for example "reading PATH", "writing to the relay", "system resolver"), and `fail::io_step` of `pod-cloudflare` calls it. `Failure::into_root` gives the text of a chain with no innermost typed cause, and that cause; `failure::joined` joins each text of a chain with no check (`testing::each_text` of `pod-cloudflare` calls it). `pod-cloudflare`: the failure of a `ProvisionError` is the step "provisioning quick tunnel" (`quicktunnel::PROVISIONING`) with the error as its cause, and `tunnel::plan` adds no context with the same words; the warning of a retry says the chain of the error. `no_leg_worked` names each leg, and keeps the typed cause of the last leg (a refusal of the registration, an error of I/O) as its cause, with no word of it in its text. `fail::tls_text` gives the words that a TLS failure adds to its error ("the peer sent a TLS alert", "the connection was reset during the TLS handshake", "the connection was closed during the TLS handshake", or none), and `fail::tls_step` puts them after the step; the leg of HTTP/2 and `host::sent` use them, and `sent` keeps the root of the chain as the cause. `build_endpoint`: "could not open a local UDP socket (QUIC needs UDP; where it is blocked, use PROTOCOL http2)", with the failure of the socket as the cause. `pod-quic`: `no_socket` and `no_endpoint` take `Failure::io` (the same defect). `pod-warp`: `tls::handshake_failure` is the step "TLS handshake with the MASQUE front door DOOR"; the failed doors join in `each_door_failed` (the text of each door, the typed cause of the last door as the cause); the join of the direct path and the relay keeps the root of the relay as the cause; the two failures of `open_after_mismatch` with no device record or no door hold no word of their source.

Left: `From<DialError> for Failure` of `pod-proxy`. A step as its text drops the words of the dial for each reader of `Display` or `Failure::text` of a dial failure, and the compiler does not find them: in the trial, `pod-dns` (the reasons of `doh_names`), `pod-tor`, `pod-egress` and the request failures of `pod-proxy` (`within`, a redirect) lost the cause, and the consumers can read the same way. T-1377 moves the readers to `Failure::chain` first, then makes the change.

Tests (each joins the chain and counts the words of the cause once): `failure::tests::an_io_failure_says_its_cause_once_on_a_join`, `failure::tests::the_root_of_a_chain_comes_out_with_the_steps_as_text` (`pod-core`, tests moved to `failure_tests.rs`); `quicktunnel::tests::a_joined_provision_failure_says_each_cause_once`, `tunnel::tests::the_class_of_no_edge_leg_worked`, `fail::tests::a_joined_tls_failure_says_its_cause_once`, `host::tests::a_reset_in_the_tls_handshake_is_named`, `cloudflare::quic::tests::a_joined_udp_refusal_says_its_cause_once` (`pod-cloudflare`); `open::tests::each_failed_door_says_its_cause_once`, `open::tests::a_joined_handshake_failure_says_its_cause_once` (`pod-warp`). `Failure::chain` leaves out the cause of the last leg or door when an earlier one said the same words; the join says it. New plant `warp-handshake-cause-twice`. It failed its test on its patch (run by hand); `sh scripts/plant-each.sh --apply`: 0 stale. `cargo clippy --workspace --all-targets --all-features -- -D warnings`: clean. `cargo test --workspace --all-features` with the trial of `pod-proxy`: 6539 passed, 8 failed (each of the trial, which this commit does not keep); after its revert, `cargo test -p pod-core -p pod-cloudflare -p pod-warp -p pod-proxy -p pod-dns -p pod-egress -p pod-tor --all-features`: 1180 passed, 0 failed, 10 ignored. No consumer text in `docs/HANDOFF.md` or a README matches a changed text; the code search of the mirror does not index podnet, so podnet is not searched. podssh calls `Failure::io(stage, e)` in two tests (`vless_coalesce` of its crate `podssh-ws`, `quick_edge_warp` of its crate `podssh-relay`).

# T-1365: `pod-warp`: a client of the proxy with no WARP session gets a reset, not a SOCKS5 or HTTP failure reply (PodUtils/podnet#712)

**Source:** PodUtils/podnet#712 (COORD-120 of podnet, PodUtils/podnet@T-546); the author is a COLLABORATOR.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask of podnet: "`pod_warp::proxy::Proxy::client` (podcrates `v0.83.0`, `crates/pod-warp/src/proxy.rs`, the `match proxy.tunnel.session().await`) logs `WARP proxy client refused: no session` and returns. The task drops the stream with the greeting of the client unread in the socket buffer. Linux then sends a TCP reset. The client gets no reply of its protocol."

The evidence of podnet: in its `live` run 45518282050 (podnet `1bf4161`, step "WARP proxy"), three of four `podnet warp proxy` runs gave `curl: (97) Recv failure: Connection reset by peer` in the SOCKS5 handshake. The run before showed the cause class: both MASQUE doors gave a certificate that is not the pinned key.

The asks: (1) when `session()` fails, answer the client in its protocol before the close: the SOCKS5 reply 1 (or 3), the HTTP status `503 Service Unavailable` with one line of the cause; then close with no reset. (2) A test that a client of a proxy with no session reads the failure reply, not a reset. (3) The same for `forward.rs` when it has the same path.

## Premise

- Read: PodUtils/podnet#712; `crates/pod-warp/src/proxy.rs` (`Proxy::client`), `src/proxy/client.rs` (`serve_client`), `src/forward.rs` (`Forward::connection`), `crates/pod-proxy/src/serve.rs` (`socks5_reply`, `reply_for`), `crates/pod-core/src/http1/write.rs` (`refusal`). Each fact of the issue agrees with `v0.83.0`: `Proxy::client` and `Forward::connection` return on the error of `session()` and drop the stream.
- Measured: a TCP client that sends its request before the proxy has the answer of `session()` reads `Connection reset by peer` on the code before the fix (the SOCKS5, the HTTP and the forward test below).
- Not measured: podnet's `live` step after the fix.

## Approach

`Proxy::client` gives the stream and the failure to a new `refuse_client`. It reads the request with the code of `serve_client` (the credentials too), makes no dial, and sends the failure answer: the SOCKS5 reply 1 (`REPLY_GENERAL_FAILURE`) for each command, also `UDP ASSOCIATE` and 0x83 (not 7); the HTTP status 503 with `no WARP session: CAUSE` (`refusal`) for `CONNECT` and an `http://` URL. Then `close_clean`: shut the write half, and read the bytes of the client until it closes, for 2 s at most. A forward has no protocol: `Forward::connection` calls `close_clean`. One helper `answer_failure` writes each failure answer of a dial, so the 403 and 502 answers keep one place.

## Prove

```sh
cargo test -p pod-warp --all-features --lib -- with_no_session
sh scripts/plant-each.sh warp-proxy-no-session-reset warp-forward-no-session-reset
```

## Done

2026-11-25, this commit. `Proxy::client` gives a client with no session to `refuse_client`: the SOCKS5 reply 1 for each command (also `UDP ASSOCIATE` and 0x83), the HTTP status 503 `no WARP session: CAUSE` for `CONNECT` and an `http://` URL, then `close_clean` (the write half shut, the bytes of the client read until it closes, 2 s at most). `Forward::connection` with no session calls `close_clean`. `answer_failure` writes each failure answer of a dial (403, 502, 503, the SOCKS5 replies). Tests over TCP: `proxy::tests::a_socks5_client_with_no_session_gets_the_reply_1`, `proxy::tests::an_http_client_with_no_session_gets_the_status_503`, `proxy::tests::a_forward_with_no_session_closes_with_no_reset`; before the fix each client read `Connection reset by peer`. Plants `warp-proxy-no-session-reset` and `warp-forward-no-session-reset` (each test failed on its patch, run by hand; `sh scripts/plant-each.sh --apply`: 0 stale). `cargo test -p pod-warp --all-features`: 237 passed, 1 ignored. `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo fmt --all --check`, `scripts/check-history.py`, `scripts/codegraph.py dups` and `new`: clean.

# T-1366: `pod-warp`: a pin mismatch names the cause by the issuer of the door certificate, and says each cause once (PodUtils/podnet#726)

**Source:** PodUtils/podnet#726 (COORD-121 of podnet, PodUtils/podnet@T-550, PodUtils/podnet#715); the author is a COLLABORATOR.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask of podnet: "`pod_warp::open` (podcrates `v0.83.0`, `open.rs`, `why_shown` and the text after "the device record was read again") gives this line on a host whose TCP 443 goes through a middlebox that terminates TLS:"

```text
TLS handshake with the MASQUE front door 162.159.198.2:443: unexpected error: MASQUE peer key does not match the pinned key; the door showed a certificate of O=Anthropic, CN=Egress Gateway SDS Issuing CA (production); the device record was read again, and each of its doors failed: TLS handshake with the MASQUE front door 162.159.198.2:443: unexpected error: MASQUE peer key does not match the pinned key; the door showed a certificate of O=Anthropic, CN=Egress Gateway SDS Issuing CA (production). The key of the device record read again does not match either. WARP's side shows such a certificate at times, while its API fails in the same minutes; a later try passes then.
```

"1. The line blames WARP for a certificate of another issuer. A retry does not help there. 2. The cause comes two times (the first failure, and the same failure of the door read again)."

The classes of the issue: WARP's own door shows `O=Cloudflare, Inc., CN=2024-02-27 Self-Signed Root`; WARP's side showed `O=Let's Encrypt, CN=YE1` at times, and a later try passed; a middlebox shows its own issuer. The asks: (1) in `why_shown`, name the class by the issuer: Let's Encrypt, "WARP's side shows a certificate of Let's Encrypt at times in place of its key; a later try passes"; another issuer that is not Cloudflare, "a middlebox on the way terminates TLS; the key is pinned, so no root helps: go around it"; a proxy on the way keeps its sentence. (2) After "each of its doors failed", give the cause of a door read again only when it differs from the first cause. (3) A table-driven test over the three issuers.

## Premise

- Read: PodUtils/podnet#726; `crates/pod-warp/src/open.rs` (`open_after_mismatch`, `after_mismatch`, `why_shown`), `src/tls.rs` (`PIN_MISMATCH`, `SHOWN`, `handshake_failure`, `is_pin_mismatch`), `src/der.rs` (`issuer_words`: `CN` and `O` in the order of the certificate), `crates/pod-core/src/failure.rs` (`chain_of` names a cause once when its text is in the chain already), `docs/design.md` section 1 rule 9, T-1135 and T-1351. Each fact of the issue agrees with `v0.83.0`: `why_shown` has one sentence for each issuer, and `after_mismatch` puts the text of the first failure and the chain of each door in its text.
- Not measured: the line of podnet behind a middlebox after the fix.

## Approach

`why_shown` takes the failure of the door and reads the issuer after `tls::SHOWN`. `Issuer::of` gives the class: `O=Let's Encrypt` is `LetsEncrypt`; `O=Cloudflare`, no issuer or an unnamed issuer is `Warp` (the sentence of `v0.83.0`); another issuer is `Middlebox`, with no "a later try passes". A proxy on the way keeps its sentence. `after_mismatch` follows rule 9: the source is the failure of the door that shows another key (else of the first door), and the text holds no word of it. The text names the first failure only when its cause (with no address of the door) is not the cause of the source, and the cause of another door only when it is not the first cause. T-1351 does not list `pod-warp`; it now holds the two other places of `pod-warp` that break rule 9 (`tls::handshake_failure` and the fold of the failed doors), which this entry does not change.

## Prove

```sh
cargo test -p pod-warp --all-features --lib -- open::tests
cargo test -p pod-warp --all-features --test net
sh scripts/plant-each.sh warp-door-issuer-unclassed warp-door-cause-twice warp-t549-proxy-on-direct-road warp-fresh-record-mismatch-unnamed
```

## Done

2026-11-25, this commit. `why_shown` reads the issuer after `tls::SHOWN` in the failure of the door; `Issuer::of` gives `LetsEncrypt` ("WARP's side shows a certificate of Let's Encrypt at times in place of its key; a later try passes then"), `Warp` (Cloudflare, an unnamed issuer or none: the sentence of `v0.83.0`) or `Middlebox` ("A middlebox on the way terminates TLS; the key is pinned, so no root helps: go around it"; with a proxy, "The proxy PROXY, or a middlebox on the way, terminates TLS"). The other classes keep the sentence of a proxy. `after_mismatch` keeps the failure of the door that shows another key as the source and holds no word of it in its text; it names the first failure and the cause of another door only when the cause (with no address of the door) differs. Tests: `open::tests::the_cause_of_another_key_is_named_by_the_issuer_of_the_certificate` (the table of four issuers, each with and with no proxy), `open::tests::a_door_read_again_with_the_first_cause_says_it_once`, `open::tests::a_door_read_again_with_another_cause_is_named`; `tests/net.rs` 13 of 13. New plants `warp-door-issuer-unclassed` and `warp-door-cause-twice`; the plants `warp-t549-proxy-on-direct-road` and `warp-fresh-record-mismatch-unnamed` take the new code. Each of the four failed its test on its patch (run by hand); `sh scripts/plant-each.sh --apply`: 0 stale. `cargo test -p pod-warp --all-features`: 240 passed, 1 ignored. `cargo fmt --all --check`, `scripts/check-history.py`, `scripts/codegraph.py dups` and `new`: clean. T-1351 holds `tls::handshake_failure` and the fold of the failed doors of `open.rs`.

# T-1377: `pod-proxy`: the failure of a dial and of a request holds the words of its `DialError` or its cause, so a reader that joins the chain says them two times

**Source:** T-1351 (a finding of its work).
**Category:** defect
**Milestone:** M3
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`From<DialError> for Failure` keeps the text of the `DialError` as its text and the `DialError` as its cause. `client::within` puts the text of its cause after the request line and keeps the cause, and a redirect (`client/redirect.rs`) does the same. A reader that joins each text of the chain says the words two or three times (`docs/design.md`, section 1, rule 9). A step as the text drops the words for each reader of `Display` or `Failure::text` of these failures: in the trial of T-1351, the reasons of `pod-dns` (`tests/doh_names.rs`), `pod-tor` (`tests/proxied_tcp.rs`), `pod-egress` (`tests/via.rs`), `pod-warp` (`provider::of_api` reads `text`) and the tests of `pod-proxy` (`fetch`, `keep_alive`, `redirect`, `streamed`) lost the cause.

## Premise

- Read: `crates/pod-proxy/src/error.rs` (`From<DialError>`), `src/client.rs` (`within`), `src/client/redirect.rs`; the failed tests of the trial of T-1351.
- Not measured: the readers of `Display` of these failures in the consumers.

## Approach

Move each reader of `Display` or `text` of a dial or request failure in the workspace to `Failure::chain`. Then make the text of the three failures their step (the request line, "redirected to URL", a step of the dial), and keep the cause. Tell the consumers in the hand-off: a reader of `Display` reads the step alone.

## Prove

```sh
cargo test --workspace --all-features
```

## Done

2026-12-02, commit d0f0bf3: the request half. The text of a failed
request of `Client::send` and `Client::send_streamed` is its request line
(`within`); a failure that starts with the request line stays as it is;
the text of a failed redirect is "redirected to URL". The failure of the
step is the cause. The tests of `pod-proxy` read `Failure::chain`
(`fetch`, `keep_alive`, `redirect`, `streamed`). A trial of the dial
half, `pod-proxy`, `pod-dns`, `pod-tor`, `pod-egress`, `pod-ws`,
`pod-derp`, `pod-warp`, `pod-cloudflare`: only the request half's readers
of `pod-proxy` failed. Plant `proxy-request-says-its-cause` is caught (run
by hand).

Left: the dial half, `From<DialError> for Failure` with the step "opening
the connection" as its text. Its trial failed
`pod-egress` `tests/via.rs`
(`the_client_is_a_dialer_and_a_refusal_is_a_typed_failure` reads
`failure.text()`), and in `pod-proxy`
`error::tests::each_error_has_its_stage_and_class_and_stays_the_cause` and
`tests/https_proxy.rs` (`a_wrong_certificate_is_refused_with_the_words_of_pod_tls`).
The other 20 dependents of `pod-proxy` and the consumers are not tried.
It needs a worker that may change `pod-egress` and the readers of the
whole workspace.

2026-12-02, commit 5008540: the dial half. The text of `Failure::from(DialError)` is "opening the connection", and the `DialError` is its cause (C1062). A failed request through a dial has the text of its request line, and its chain is "GET URL: opening the connection: WORDS OF THE DIAL". The three tests of the trial read `Failure::chain`: `error::tests::each_error_has_its_stage_and_class_and_stays_the_cause`, `tests/https_proxy.rs` (`a_wrong_certificate_is_refused_with_the_words_of_pod_tls`), `tests/fetch.rs` (`a_request_takes_its_own_way_out_and_its_own_user_agent`) and `pod-egress` `tests/via.rs`. The tests of `pod-dns`, `pod-tor`, `pod-warp`, `pod-derp` and `pod-ws` pass with no change. Plant `proxy-dial-says-its-cause`. Not tried: the other dependents of `pod-proxy` and the consumers.

# T-1378: `pod-warp`: the failure of an enrolment with no answer says the text of the path three times to a reader that joins the chain

**Source:** T-1351 (a finding of its work).
**Category:** defect
**Milestone:** M3
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`PathFailure::cause` (`crates/pod-warp/src/provider.rs`) makes a failure with the text of the path and the path as its cause. `EnrolError::failure` for `NoAnswer` puts the text of the path in its text and keeps that failure as its cause. A reader that joins each text of the chain says the text of the path three times. `of_api` keeps `Failure::text` as the detail, so a failure of the API whose text is its step loses its cause.

## Premise

- Read: `crates/pod-warp/src/provider.rs` (`PathFailure::cause`, `EnrolError::text`, `EnrolError::failure`, `of_api`).
- Not measured: a joined chain of a real enrolment with no answer.

## Approach

Give the failure of `NoAnswer` the text "the provider's API did not answer" alone, and make `PathFailure::cause` a failure that does not repeat the text of the path (a cause that reads the sources of the shared failure). `of_api` takes `Failure::chain`. A test joins the chain and counts the text of the path once.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2026-12-02, commit 562f0df. `EnrolError::failure` of `NoAnswer` has the
text `provider::NO_ANSWER` ("the provider's API did not answer") alone;
`PathFailure::cause` is a failure with the stage and the text of the path
whose cause reads the causes of the shared failure (`Below`), so a
reader that joins the chain says the text of the path once.
`EnrolError::into_failure` (new; `Warp::enrol` calls it) keeps the
failure of the path whole, with its typed cause (a `DialError`).
`EnrolError::text` says the chain of the path. `of_api` takes
`Failure::chain` as the detail. Test
`provider::tests::a_joined_enrolment_with_no_answer_says_the_path_once`;
plant `warp-no-answer-path-twice` is caught (run by hand).
`cargo test -p pod-warp --all-features`: each target passed.

# T-1394: `pod-cloudflare`: the DNS over HTTPS of the edge discovery waits about 35 s behind a proxy with no line, and with no cause at `-v` (PodUtils/podnet#755)

**Source:** PodUtils/podnet#755 (COORD-125 of podnet, PodUtils/podnet@T-579; author COLLABORATOR).
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask of podnet: "Behind an HTTPS proxy whose host has no SRV answer for the edge, `podnet tunnel` (podcrates `v0.84.0`) waits about 35 s before the first leg, with no line at the default level and no cause at `-v`." At `-v`, the wait holds about 30 lines `pod_proxy::dial: connected` (to 1.1.1.1, 1.0.0.1, 8.8.8.8, 8.8.4.4 and cloudflare-dns.com) and no failure line. "`query` gives each query a limit of `STEP_TIMEOUT * (1 + 2 * resolvers)` (5 s each), and `discover_doh` asks the SRV record, then A and AAAA for each target, one after the other. An address lookup that fails goes to the log at debug only; the failure of the SRV query goes into `failures` and is said only when each source fails."

The asks: (1) one event (`edge.discovery`, level info or warn) when a source of the discovery takes more than a short time (for example 3 s), with its cause when it ends; (2) a limit for the whole discovery that is shorter than the start of the legs (the run then takes the system resolver or the static list), and a shorter limit for a DoH step whose connections succeed and give no answer; (3) at `-v`, the failure of each DoH query (the resolver and the cause), not only "connected"; (4) a test with a stand-in DoH resolver that accepts the connection and never answers: the discovery ends in the limit and says the cause in one event.

## Premise

- Read: PodUtils/podnet#755; `crates/pod-cloudflare/src/edge_discovery.rs` (`discover`, `discover_doh`, `query`, `STEP_TIMEOUT`); `src/tunnel.rs` and `src/tunnel/plan.rs`, `src/tunnel/warp_targets.rs` (each leg calls `discover` itself); `crates/pod-dns/src/question.rs` (`first`: each host of each resolver in turn, each within `Settings::each`, 5 s, and the deadline), `src/settings.rs` (`EACH`, `CONNECT`). Each fact of the issue agrees with the code: with four resolvers, one query has a limit of 45 s, and the queries run one after the other.
- A leg of the staggered race starts 2 s after the leg before it, and each leg starts its own discovery: two or three discoveries run at the same time, and the `connected` lines repeat.
- Not measured: the time of podnet behind the proxy of the issue after the fix.

## Approach

`discover` gets one limit for the whole discovery and a limit for the source DoH in it; the system resolver takes the rest, then the static list follows. One question to one resolver host takes a shorter limit than `pod-dns` `EACH` (a copy of the settings of the way, in `pod-cloudflare`; `pod-dns` does not change). The A and AAAA questions of the targets run at the same time. A source that takes more than 3 s gives one event `edge.discovery` when it ends: its time, the way (the proxy) and its result or its cause. Each failed DoH query goes to `tracing` at debug, with each resolver and its cause. The legs of one start share one discovery. A test with a stand-in resolver that accepts TCP and never answers proves the limit and the event; a plant removes the limit.

## Prove

```sh
cargo test -p pod-cloudflare --all-features
cargo clippy -p pod-cloudflare --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh cloudflare-discovery-with-no-limit
```

## Done

2026-11-25. Commit: see `git log` for T-1394. `edge_discovery::discover` has `DISCOVERY_LIMIT` (12 s) for DNS over HTTPS and the system resolver; DoH has `DOH_LIMIT` (8 s) in it, and the system resolver takes the rest; then the static list follows. One DoH question to one resolver host has `DOH_EACH` (3 s, a copy of the settings of the way; `pod_dns::EACH` is 5 s), so a connection that succeeds and gives no answer costs 3 s; the old limit of a query, `STEP_TIMEOUT * (1 + 2 * resolvers)`, is gone. The A and AAAA questions of the targets run at the same time (`edge_discovery/doh.rs`). A source that takes more than `SLOW_SOURCE` (3 s) gives one event `edge.discovery` when it ends: "the DNS of the edge took T s on WAY" (info), or "the DNS of the edge waited T s (the limit of N s) on DNS over HTTPS through the proxy P; CAUSE; the client takes NEXT" (warn). The line of the static list then says "DoH: the line before gives the cause" and does not repeat the cause. Each failed DoH query goes to `tracing` at debug ("a DoH query failed", with the name, the type and each resolver with its cause). When no address comes and an address query failed, the failures are the error of DoH. The legs of one start share one discovery (`tunnel::Discovery`, a `OnceCell`): a staggered leg that starts while another discovers waits for its result, so the questions and the events come once. Tests: `edge_discovery::tests::a_doh_resolver_that_never_answers_ends_in_the_limit_with_one_event` (a stand-in resolver that accepts TCP and never answers, `testing::silent_doh_host`, paused time: the discovery ends at 8 s with the static list and one event with the limit and the cause), `edge_discovery::tests::a_slow_source_that_answers_is_an_info_event`, `tunnel::tests::the_legs_of_one_start_share_one_discovery`. New plant `cloudflare-discovery-with-no-limit` (the DoH source with a limit of 45 s): the test failed on its patch (run by hand); `sh scripts/plant-each.sh --apply`: 0 stale. `cargo test -p pod-cloudflare --all-features`: 209 + 13 passed, 0 failed. `cargo clippy -p pod-cloudflare --all-targets --all-features -- -D warnings` and `cargo fmt --all --check`: clean. Not measured: the time of podnet behind the proxy of the issue.

# T-1400: `pod-warp`: the failure of each door keeps the stage of the first door, so a refusal at a proxy of the second door alone is not seen by a reader that looks for the stage `Proxy` (PodUtils/podssh#360)

**Source:** PodUtils/podssh#360 (COORD-150 of podssh), ask 2; author COLLABORATOR
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The text of the ask: "`pod-warp` `open::each_door_failed` keeps the first door's stage. `podssh_warp::at_proxy` looks through the cause chain for `Stage::Proxy`, and now finds only the root of the last door. So a refusal at a proxy of the second door alone is no longer seen. Ask: the stage `Proxy` when any door failed at a proxy, or a way to ask the joined failure whether any door did."

## Premise

- Read: `crates/pod-warp/src/open.rs` (`each_door_failed` keeps the text of each door, the typed root of the last door as the cause, and the stage and the class of the first door); `PodUtils/podssh:crates/podssh-warp/src/lib.rs` (`at_proxy` walks the chain from the failure itself and is true at the first `Failure` of the stage `Proxy`; `worth_h3` uses it).
- The form: the stage `Proxy` on the joined failure. podssh's `at_proxy` reads the stage of the failure itself first, so it needs no change, and no new public API is necessary. The class stays the one of the first door.
- Not measured: a real proxy on the way to a door.

## Approach

1. `open::at_proxy`: true when the chain of a failure holds a `Failure` of the stage `Proxy`.
2. `each_door_failed`: the stage `Proxy` when `at_proxy` is true for any door; else the stage of the first door.
3. Test: `a_proxy_that_failed_at_any_door_gives_the_stage_proxy`. A plant takes the stage of the first door again.

## Prove

```sh
cargo test -p pod-warp --all-features
cargo clippy -p pod-warp --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh --apply
```

## Done

2026-11-25. Commit: see `git log` for T-1400.

- The form: the stage `Proxy` on the joined failure. `open::each_door_failed` gives the stage `Proxy` when the chain of any door holds a `Failure` of the stage `Proxy` (`open::at_proxy`, private); else the stage of the first door. The class stays the one of the first door. podssh's `at_proxy` reads the stage of the failure itself first, so podssh takes it with no change. No new public API.
- Test: `open::tests::a_proxy_that_failed_at_any_door_gives_the_stage_proxy` (the proxy of the second door alone, of the first door alone, and no proxy).
- Plant `warp-t1400-door-stage-of-first` (looks at the first door alone): caught (applied by hand).
- `cargo test -p pod-warp --all-features` with the other crates of T-1399: 1730 passed, 0 failed. `cargo clippy -p pod-warp --all-targets --all-features -- -D warnings`: clean. `sh scripts/plant-each.sh --apply`: 0 stale. Not measured: a real proxy on the way to a door.

# T-1404: `pod-cloudflare`: a capture sink of the HTTP exchanges of a tunnel, for `podnet tunnel --inspect` (PodUtils/podnet#758)

**Source:** PodUtils/podnet#758 (COORD-128 of podnet, PodUtils/podnet@T-244; author COLLABORATOR).
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The ask of podnet: "podnet plans `podnet tunnel --inspect`: a ring in memory of the last N HTTP exchanges of a tunnel (heads and bodies up to a cap, redacted by default), shown and replayed over a private unix socket. Each exchange goes through `proxy::forward::forward_http` and the copy helpers of `proxy/copy.rs` (`copy_chunked_to_futures`) and `proxy_bidi` of `pod-cloudflare` `v0.85.0`. podnet has no place to see the bytes: the code is in the crate."

The asks: (1) "A capture sink that the consumer gives in `Config` (or in the `Host`), `None` by default: a trait with `head(direction, &head)` and `body(direction, &[u8])` for each exchange, and the end with the status and the time." (2) "The helpers call the sink after the write to the peer, so a slow or full sink holds no byte back. A sink that fails is dropped for that exchange, and the copy goes on." (3) "A chunked body gives the decoded payload that `copy_chunked_to_futures` writes, never the size lines. `proxy_bidi` (WebSocket) gives the head and the 101 status, then no body." (4) "A request that the credential of the tunnel refuses is not given to the sink." (5) "A test with a stand-in origin: the sink sees each head and body of a plain, a chunked and a WebSocket exchange, and a sink that fails does not change the bytes of the visitor." podnet keeps the ring, the redaction, the socket and the replay.

## Premise

- Read: PodUtils/podnet#758; `crates/pod-cloudflare/src/proxy.rs` (`Runtime::build`, `serve_request_inner`: the credential of the tunnel answers 401 before `forward_http` and removes `Authorization` from the request), `src/proxy/forward.rs` (`forward_http`, `proxy_bidi`), `src/proxy/copy.rs`, `src/proxy/head.rs` (`build_request_head` adds `Host`, `Upgrade` and `Connection` only, no credential), `src/host.rs` (`Host`, `Host::new`), `src/origin.rs` (`Origins`, which `forward_http` takes).
- `python3 -I scripts/codegraph.py similar capture sink hook copy`: no capture of a byte stream exists to reuse.
- `proxy_bidi` also carries a request with a chunked body that is not an upgrade. Its answer goes to the edge as raw bytes: a chunked answer then gives its size lines to the visitor, while `forward_http` sends only the payload of the chunks.

## Approach

A new public module `capture`: the trait `Capture` (`head`, `body`, `end`), `Direction`, `Head`, `End` and `Refused`. `Host::capture` (`Option<Arc<dyn Capture>>`, `None` in `Host::new`) goes to `Origins::with_capture` in `Runtime::build`; `forward_http` takes it from `Origins`, so its signature stays. One exchange gets an id from a counter of `Origins`; a `Tap` of the crate joins the head, the body parts and the end. The sink is a non-blocking call (not a bounded hand-off of the crate): each method returns at once, and the crate calls it after the write to the peer; an `Err` drops the sink for that exchange, and the copy goes on. The request head is the head that went to the origin; a chunked request body is decoded for the sink only (the origin gets it as it is). An upgrade gives its heads and no body. The answer of `proxy_bidi` that is not an upgrade takes the same framing as `forward_http` (the chunks decoded). Tests use a stand-in origin; a plant calls the sink before the write, and a plant sends the answer to a chunked request with no framing.

## Prove

```sh
cargo test -p pod-cloudflare --all-features
cargo clippy -p pod-cloudflare --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh cloudflare-capture-before-the-write cloudflare-chunked-request-answer-unframed
```

## Done

2026-11-25. Commit: see `git log` for T-1404. New public module `capture`: the trait `Capture` (`head(exchange, &Head)`, `body(exchange, Direction, &[u8])`, `end(exchange, &End)`), `Direction` (`Request`, `Response`), `Head` (`line`, `headers`; `direction()`, `header(name)`), `Line` (`Request { method, target }`, `Response { status }`), `End` (`status`, `started`, `elapsed`, `complete`) and `Refused`. `Host::capture: Option<Arc<dyn Capture>>` (`None` in `Host::new`) goes to `Origins::with_capture` in `Runtime::build`; `forward_http` keeps its signature. The sink is a non-blocking call with no queue in the crate: each method returns at once (a ring under a short lock, a `try_send`), and the crate calls it after the write (and the flush) to the peer. `Refused` drops the sink for that exchange: no other call and no end; the copy goes on with the same bytes. `Origins` gives each exchange an id from a counter; the crate-side `capture::Tap` joins the heads, the body parts and the end, and gives the end in its drop, once, after each other call. The request head is the head that went to the origin (`Head::of_request` of `build_request_head`): a request that the credential in front of the tunnel refuses (401) reaches no sink, and its `Authorization` is removed before; the headers of the visitor stay, and the doc of `capture` says that the consumer redacts. A chunked answer gives its decoded payload; a chunked request body is decoded for the sink only (`capture::Dechunk`, which takes the bytes in parts; a bad framing stops the capture, not the copy). An upgrade gives its two heads (101) and no body. Fixed in the same work: the answer to a chunked request (`proxy_bidi` with no upgrade) went to the visitor as raw bytes, so a chunked answer gave its size lines to the visitor; `forward_http` and `proxy_bidi` now share `answer`, which frames the answer the same way in both. Tests: `proxy::capture_tests::the_sink_sees_each_exchange` (a stand-in origin: a plain exchange with a request body, a chunked answer, a chunked request with a chunked answer, a WebSocket; each head, each payload, one end with the status, an id for each exchange), `a_sink_that_refuses_does_not_change_the_bytes`, `the_credential_of_the_tunnel_never_reaches_the_sink`, `the_sink_gets_a_part_after_the_visitor`; `capture::dechunk::tests` (3). New plants `cloudflare-capture-before-the-write` (the sink before the write of an answer part) and `cloudflare-chunked-request-answer-unframed` (the old raw answer to a chunked request): each test failed on its patch with the EXPECT line (run by hand in the worktree). `cargo test -p pod-cloudflare --all-features`: 216 + 13 passed, 0 failed. `cargo clippy -p pod-cloudflare --all-targets --all-features -- -D warnings` and `cargo fmt --all --check`: clean. Not verified: the capture behind the real edge, and podnet's ring on the sink.

# T-1507: `pod-cloudflare`: the capture names the ingress rule that matched and the hostname of the visitor (PodUtils/podnet#781)

**Source:** PodUtils/podnet#781 (COORD-136 of podnet), ask 1; PodUtils/podnet@T-244; author MEMBER.
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask of podnet: "The head of the capture is the head that went to the origin. It names no ingress rule and no hostname of the visitor. With `httpHostHeader`, `Host` is the value of the rule. A replay must find the rule again by the path and `Host`; a file with two rules of the same `httpHostHeader` and the same path can replay to the wrong one. Ask: the capture gives the index (or the name) of the ingress rule that matched, and the hostname of the visitor, beside the head."

## Premise

- Read: PodUtils/podnet#781; T-1404; `crates/pod-cloudflare/src/capture.rs`, `src/proxy.rs` (`serve_request_inner` resolves the rule by `resolve_index`), `src/proxy/forward.rs`; podnet at a shallow clone (`src/tunnel/inspect.rs`, `inspect/tests.rs`, `inspect/replay.rs`).
- podnet implements `Capture` (`head`, `body`, `end`) and builds `Head` and `End` in its tests. It calls `forward_http` in its replay. A new required method, a new field of `Head` or `End`, or a new argument of `forward_http` breaks podnet.
- `IngressRule` has no name field, only `hostname`. The index is the key.

## Approach

A new method of `Capture` with a default body that does nothing: `route(&self, exchange, &Route) -> Result<(), Refused>`. `Route` is built by the crate only (`#[non_exhaustive]`): `rule` (the index in `Ingress::rules`), `hostname` (of the rule) and `host` (the `Host` of the visitor, as `serve_request_inner` resolved it, before `httpHostHeader`). The crate calls `route` once, before the request head, for a request that a rule took. `forward_http` keeps its signature (no route: no call); `serve_request_inner` calls a crate-private `forward_ruled`. podnet changes nothing to build; it implements `route` to put the index and the host in its record, and replays by the index.

## Prove

```sh
cargo test -p pod-cloudflare --all-features
cargo clippy -p pod-cloudflare --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh cloudflare-capture-no-route
```

## Done

2026-11-26. Commit: see `git log` for T-1507. New in `pod_cloudflare::capture`: `Capture::route(&self, exchange, &Route) -> Result<(), Refused>` (a default body that does nothing) and `Route` (`#[non_exhaustive]`; `rule`, `hostname`, `host`). `serve_request_inner` gives the index of the matched rule, its `hostname` and the `Host` of the visitor (before `httpHostHeader`) through the crate-private `forward::forward_ruled`; the crate calls `route` once, before the request head. `forward_http` keeps its signature and gives no route. podnet must change nothing to build; it implements `route` to record the index and the host, and replays by the index. Tests: `proxy::capture_route_tests::the_sink_gets_the_rule_and_the_visitor` (two rules with one `httpHostHeader`, a catch-all, the route before the head, the `Host` that the origin got). Plant: `cloudflare-capture-no-route` (the test fails on it). `cargo test -p pod-cloudflare --all-features`, clippy and fmt: clean. Not verified: podnet's use of `route`; the capture behind the real edge.

# T-1508: `pod-cloudflare`: an exchange that the capture started always ends, also when the chunk decoder refuses the request body (PodUtils/podnet#781)

**Source:** PodUtils/podnet#781 (COORD-136 of podnet), ask 2; PodUtils/podnet@T-244; author MEMBER.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask of podnet: "When the chunk decoder of the crate refuses a chunked request body, the crate drops the sink of that exchange and calls no `end`. The record stays `open` until the start of the tunnel ends. Ask: the crate calls `end` (with the error) for each exchange that it started, also when the decoder refuses the body. A test: a request with the chunk size line `ffffffffffffffff` gives one `end` with an error, and no panic."

## Premise

- Read: PodUtils/podnet#781; T-1404 ("a refused sink is dropped for that exchange"); `capture.rs` (`Tap::body` gave a decoder failure to `Tap::take` as a `Refused`, which dropped the sink and so the end) and `capture/dechunk.rs`.
- A failure of the crate decoder is not a refusal of the sink. A sink that refused stays dropped: no other call and no end.
- `Dechunk` took the size `ffffffffffffffff` as a valid chunk of 2^64 - 1 bytes and waited for its data, so no error came. A size above 2^63 - 1 is not a real chunk.
- A new field of `End` breaks the podnet code that builds `End` (its tests).

## Approach

`Dechunk` refuses a chunk size above `i64::MAX`. A failure of the decoder sets a fault in `Tap` and stops the capture of the request body only; the sink stays live, gets the rest of the exchange and its `end`. A new method of `Capture` with a default body that does nothing: `fault(&self, exchange, Fault)`, called at most once, just before `end`; `Fault` (`#[non_exhaustive]`, the crate builds it) has the variant `RequestChunking`. `End` stays as it is. podnet changes nothing to build; it implements `fault` to mark the record with the error.

## Prove

```sh
cargo test -p pod-cloudflare --all-features
cargo clippy -p pod-cloudflare --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh cloudflare-capture-decoder-refusal-drops-end
```

## Done

2026-11-26. Commit: see `git log` for T-1508. A failure of the chunk decoder is no more a refusal of the sink: `Tap` keeps a `Fault`, stops the capture of the request body, and the sink stays live, gets the rest of the exchange, then `Capture::fault(&self, exchange, Fault)` (a default body that does nothing; `Fault` is `#[non_exhaustive]` with `RequestChunking`) and its `end`, once, last. A sink that returned `Refused` stays dropped (no call, no end). `Dechunk` refuses a chunk size above `i64::MAX`, so the size line `ffffffffffffffff` is a fault (it was a chunk of 2^64 - 1 bytes). `End` is not changed. podnet must change nothing to build; it implements `fault` to mark its record with the error. Tests: `proxy::capture_route_tests::a_refused_chunk_body_still_gets_its_end` (the sizes `ffffffffffffffff` at the start and after a good chunk, and `zz`: one fault, one end as the last call, no body byte after the fault, the visitor's bytes equal to the run with no sink, no panic); `capture::dechunk::tests::a_bad_framing_is_an_error` has the two new sizes. Plant: `cloudflare-capture-decoder-refusal-drops-end` (the test fails on it).

# T-1683: `pod-warp`: `files::check_private_as` gives `Class::Config` (exit 78) for a loose mode or a foreign owner of an identity file (PodUtils/podnet#800, ask 4)

**Source:** PodUtils/podnet#800 (COORD-142 of podnet, PodUtils/podnet@T-630 and PodUtils/podnet#796), ask 4.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`files::check_private_as` gives `Class::Config` (exit 78) for a loose file
mode or a foreign owner of a WARP identity file. The ask: give an OS
error class (exit 71), as `man exit-status` and `pod-identity` do.

## Premise

- Read: the body of PodUtils/podnet#800.
- Not read: `crates/pod-warp/src/files.rs`; the class of `pod-identity`
  for the same fault.

## Approach

Give the class of `pod-identity` for the same fault, with a test. Answer
PodUtils/podnet#800 with the tag.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2026-12-02, commit d90a0fc. `files::check_private_as` gives
`Class::Permission` (exit 71) for a foreign owner with no consent and for
a mode that lets other users in: the class of a local mode check of
`pod-core` ("A file or a directory has the wrong permissions or the wrong
owner", 71, the row of `pod-harness` "identity file permissions are
wrong"). Call C1043 changes call C139. Tests:
`files::tests::a_foreign_owner_is_a_permission_error`,
`files::tests::a_foreign_owner_reads_with_the_consent_of_the_caller`;
`crates/pod-warp/tests/register.rs`:
`a_loose_identity_leads_to_no_registration` (exit 71). Plant
`warp-loose-identity-config` is caught (run by hand); plant
`warp-foreign-owner-taken` names the new test. podnet maps
`Class::Permission` to its exit 71 (`warp::failed`) and can drop
`foreign::is_os_file_fault`.

# T-1684: `pod-warp`: a reset of an idle MASQUE TCP connection is seen only when a client sends a packet (PodUtils/podnet#802, ask 1)

**Source:** PodUtils/podnet#802 (COORD-144 of podnet, PodUtils/podnet@T-414), ask 1.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podnet measured, against Cloudflare MASQUE (`162.159.198.2:443`) through a
local CONNECT proxy that sent a TCP RST (`SO_LINGER=1,0`) after 8 s of
idle: for 20 s `pod_warp::session` logged nothing and opened no session.
When a client request came, the client failed (`curl` exit 97, SOCKS5
error 4), and only then the session logged "the MASQUE HTTP/2 connection
closed err=connection reset" and a new session opened. It agrees with
the failure of podnet's `live` 44007046520. The ask: the HTTP/2 driver of
MASQUE polls the read side of the transport while idle (and/or sends
HTTP/2 PING frames), so that a RST or a half-open drop closes the session
and starts a new one before a client fails.

## Premise

- Read: the body of PodUtils/podnet#802.
- Not read: the driver of the HTTP/2 connection of `pod-warp`.

## Approach

A test with a stand-in that resets an idle connection: the session ends
and opens again with no packet of a client. Fix the driver (a task that
reads while idle, and PING frames with a time limit). Answer
PodUtils/podnet#802 with the tag.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2026-12-02, commit d90a0fc. The connection task of h2 reads the
transport each time already: the measurement of podnet is a half-open
connection (the proxy ended its far side and kept the side of the
client), which only a write finds. The HTTP/2 PING of the liveness check
is that write: `NetSettings::keepalive` (new; default `net::KEEPALIVE`, now
5 s, was 15 s; `tun::KEEPALIVE` is the same value) is the interval, and an
idle session sends a PING after 5 to 10 s with no data. The write meets
the reset of the proxy, the session closes, and `Live` opens a new one
with no packet of a client; with no pong in 3 intervals the session is
dead (15 to 20 s). Call C1044. Test
`an_idle_session_that_a_proxy_cut_comes_back_with_no_packet_of_a_client`
(`crates/pod-warp/tests/live_session.rs`, a TCP proxy that ends its far
side and resets the client at its next byte): with the old interval of
15 s it failed at its limit of 10 s; plant `warp-idle-session-not-pinged`
is caught (run by hand). Not measured: Cloudflare's front door with a PING
each 5 s of idle.

# T-1685: `pod-cloudflare`: one connection of a quick tunnel by default, as cloudflared, against the 530 answers that podnet saw with two (PodUtils/podnet#802, ask 2)

**Source:** PodUtils/podnet#802 (COORD-144 of podnet, PodUtils/podnet@T-488), ask 2.
**Category:** measurement
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

cloudflared sets `ha-connections` to 1 for a quick tunnel; a named tunnel
gets 4; `pod-cloudflare` gives 2 to each. podnet measured with
`v0.4.0-beta.21`: no HTTP 530 with 1 or 2 connections over HTTP/2 and
QUIC; over WARP with 1, no 530. In podnet's `live` runs (44286677011,
44444118882, 44712072334, 45186065944), each quick-tunnel 530 came with
`ha_connections = 2`. The question: a quick tunnel gets 1 by default and a
named tunnel keeps 2, or both keep 2? On 2026-11-18 podnet said that two
connections were its choice (PodUtils/podnet#654).

## Premise

- Read: the body of PodUtils/podnet#802; the entry of 2026-11-18 in
  `TODO/adapters.md` (the answer of PodUtils/podnet#654, the doc of
  `Config::ha_connections` in `crates/pod-cloudflare/src/config.rs`).

## Approach

podnet's new data asks for the default of cloudflared. Make the default
of a quick tunnel 1 (a caller that sets it keeps its value), keep 2 for a
named tunnel, and change the doc and the test of the stand-in. Answer
PodUtils/podnet#802 with the tag.

## Prove

```sh
cargo test -p pod-cloudflare --all-features
```

## Done

2026-12-02, commit 553eec5. `Config::ha_connections` is an
`Option<u8>`: None takes the default of the credentials,
`Config::connections()`: `QUICK_CONNECTIONS` (1, as cloudflared) for a
quick tunnel and `NAMED_CONNECTIONS` (2) for a named tunnel. A value of
the caller (`TunnelBuilder::ha_connections`, the file's
`ha-connections`) stays. podnet sets `Some(n)` from its flag and prints
`config.connections()` in its plan. Tests:
`config::tests::the_edge_connections_follow_the_kind_of_the_tunnel`;
`crates/pod-cloudflare/tests/quick_tunnel_standin.rs` registers one leg.
Plant `cloudflare-quick-tunnel-two-connections` is caught (run by hand).
`cargo test -p pod-cloudflare --all-features`: each target passed.

# T-1688: `pod-warp`: the L4 door opens a `cf-connect-ip` session on stream 0 first, and each flow takes an IP literal (PodUtils/podnet#804, ask 1)

**Source:** PodUtils/podnet#804 (COORD-146 of podnet, a capture of `cloudflare-warp` 2026.8.2115.0; PodUtils/podnet#140), ask 1.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`consumer-masque-proxy.cloudflareclient.com` refuses a `CONNECT` of each
flow with HTTP 403 unless stream 0 first opens an extended `CONNECT` and
keeps it open for the life of the QUIC connection: `:method: CONNECT`,
`:protocol: cf-connect-ip`, `:scheme: http`, `:authority:
cloudflareaccess.com` (the host of `pod_warp::service::connect_uri()`),
`:path: /`, `pq-enabled: false` (or `true`), `cf-client-version:
VERSION`. The next streams send a plain RFC 9114 `CONNECT` with an IP
literal as `:authority`; a host name is refused. podnet resolves a name
by DoH to an IP literal through the door. podnet verified it live (`warp=on`,
a download of 20 MB) and keeps the fix in its `src/warp/l4.rs`.

## Premise

- Read: the body of PodUtils/podnet#804.
- Not read: `crates/pod-warp/src/l4.rs`; podnet's capture report.

## Approach

Port podnet's change of `l4.rs` with a test against the stand-in of the
edge (stream 0 first; a host name refused). Answer PodUtils/podnet#804
with the tag.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2026-12-02, commit 461b9e0. `L4` opens the CONNECT-IP session of stream 0
on each new connection (`bootstrap_headers`, `bootstrap_authority`,
`with_bootstrap`) and keeps its send half for the life of the connection;
a refused session closes the connection, and the end of the session by
the door closes it too. Each flow takes an IP literal. A name becomes its
addresses by `L4::with_names` (`proxy::Names`: the pins, then the
resolvers over TLS, each asked by its address through the door), IPv4
first; with no names, a name is `Usage`. The Approach said "port podnet's
change": the code shows that podnet's DNS over HTTPS through
`pod_dns::Resolver` asks the resolver of the system first
(`Settings::system = None` is the deadline of the lookup, not off), and
`pod-warp` does not take `pod-tls` (call C1035). The answer to
PodUtils/podnet#804 says so. The stand-in door
(`crates/pod-warp/tests/common/l4door.rs`) refuses a flow with no session
or with a name with 403. Tests: `l4::tests::the_session_request_of_stream_0`;
`tests/l4.rs`: `a_flow_through_an_l4_door_on_the_loopback`,
`a_door_with_no_session_refuses_each_flow`,
`a_refused_session_closes_its_connection`,
`a_name_becomes_an_address_through_the_door` (8 passed). Plants
`warp-l4-no-session` and `warp-l4-name-on-the-host` are caught.
`cargo test -p pod-warp --all-features`: each target passed (174 in the
library).

# T-1689: `pod-warp`: `identity::warp_plus_label` follows the closed set of account types of `warp-svc` (PodUtils/podnet#804, ask 2)

**Source:** PodUtils/podnet#804 (COORD-146 of podnet; PodUtils/podnet#407), ask 2.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`warp-svc` has a closed `WarpAccount` of four kinds: `free`, `limited`
(paid only with `premium_data > 0`), `unlimited` and `team`. The ask:
`warp_plus_label` says paid for `"unlimited" | "team" | "premium"` or
`premium_data > 0`, and `"no"` for `free`, `limited` with no
`premium_data`, an empty type and an unknown type.

## Premise

- Read: the body of PodUtils/podnet#804.
- Not read: `crates/pod-warp/src/identity.rs`.

## Approach

A table test of the types; port podnet's `src/warp/identity.rs` change.
Answer PodUtils/podnet#804 with the tag.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2026-12-02, commit 461b9e0. `warp_plus_label` is `yes` for `unlimited`,
`team`, `premium` or `premium_data` above 0, else `no`. Test:
`identity::tests::warp_plus_is_a_paid_type_or_premium_data` (a table of 14
accounts). `tests/register.rs` now expects `no` for the `limited` account
of the stand-in, which has no premium data. Plant
`warp-plus-limited-paid` is caught.

# T-1690: `pod-warp`: `device::Account` keeps `managed` and `organization` of a team account (PodUtils/podnet#804, note 3)

**Source:** PodUtils/podnet#804 (COORD-146 of podnet; PodUtils/podnet#149), note 3.
**Category:** feature
**Milestone:** M3
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`WarpAccount::Team` of `warp-svc` carries `managed: bool` and
`organization: String` beside `id`. The note: add them to
`pod_warp::device::Account` with `#[serde(default)]`, so that podnet can
wire `--team-token` when a Zero Trust token is there for a live test.

## Premise

- Read: the body of PodUtils/podnet#804.
- Not read: `crates/pod-warp/src/device.rs`.

## Approach

Add the two fields with a test of a team account and of an account with
no such fields. Answer PodUtils/podnet#804 with the tag.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2026-12-02, commit 461b9e0. `Account` has `managed: bool` and
`organization: String`, each `#[serde(default)]`, and `Debug` shows them.
Test: `device::tests::a_team_account_keeps_managed_and_organization` (a
team account, the round trip, and an account with no such fields).

# T-1870: `pod-warp`: the test of an idle session that a proxy cut reads the count of the reconnects before `Live` writes it

**Source:** the full check of `main` at `1e6ea7a` (2026-12-03): `live_session::an_idle_session_that_a_proxy_cut_comes_back_with_no_packet_of_a_client` failed once (`(reconnects, tunnels)` was not `(1, 2)`), then once in six runs ("no new session").
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The test (T-1684) read `live.reconnects()` once, right after the report of
the change. `Live` reports the new session before it counts the
reconnect, so the count was 0 now and then. A busy host can also miss one
PING more and open one session more, so `(1, 2)` was too strict.

## Premise

- Measured: 1 failure in 6 runs before the fix; 10 runs after it passed.

## Approach

Wait for the count within the limit of the test; assert at least one
reconnect and one tunnel of the edge for each session.

## Prove

```sh
cargo test -p pod-warp --all-features --test live_session
```

## Done

2026-12-03. `crates/pod-warp/tests/live_session.rs`: the test waits for
`reconnects() >= 1` and asserts `edge.tunnels() == reconnects + 1`; 10
runs passed. The plant of `egress-vless-refusal-unsaid` is rebuilt for the
code of T-1528 (caught).

# T-1961: `pod-cloudflare`: the QUIC leg of the stand-in edge (PodUtils/podnet#825)

**Source:** PodUtils/podnet#825 (COORD-157 of podnet, a collaborator);
T-360; T-842.
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The stand-in of `pod-cloudflare` (feature `standin`) has the HTTP/2 leg of
the edge only (`src/standin.rs`: "It has no QUIC leg"). `src/standin/quic.rs`
gives a QUIC pair in memory, but no edge that answers `registerConnection`.
A consumer cannot test its QUIC leg end to end with no network, and T-842
(the close of a QUIC connection at a shutdown) has no QUIC edge to test
against.

podnet asks (PodUtils/podnet#825): take the QUIC leg of its tests
(`tests/standin/quic.rs` at podnet `6f94db7`, PodUtils/podnet@T-316) into
the crate, beside `src/standin/edge.rs`:

- a QUIC server on the UDP port of the TCP edge, ALPN `argotunnel`, the
  name `quic.cftunnel.com`, a leaf of the CA of the stand-in;
- the first client stream is the control stream: the bootstrap,
  `registerConnection` and `unregisterConnection`, with the check of the
  account tag and the secret against the stand-in API, and `Reply`;
- one server stream for each visitor request (`ConnectRequest` with
  `HttpMethod`, `HttpHost`, `HttpHeader:*`; then `ConnectResponse` and the
  body), and the front maps `Host` to the QUIC tunnel (530, error 1033,
  for a tunnel that is not connected);
- the tests `quick_tunnel_standin_serves_a_visitor_over_quic` and
  `quick_tunnel_standin_quic_refusal_gives_one_line`.

Their design: one RPC side for the two legs, one map of the tunnels for
the two legs, the UDP socket on the port of the TCP edge, and a new
comment in `src/standin.rs`.

## Premise

- Read: the body of PodUtils/podnet#825; `src/standin.rs`,
  `src/standin/edge.rs`, `src/standin/ca.rs`, `src/standin/quic.rs`;
  the QUIC client of the crate (`src/cloudflare/quic.rs`,
  `src/cloudflare/rpc.rs`, `src/cloudflare/stream.rs`, `src/proxy.rs`,
  `src/tunnel/reactor.rs`); `tests/quick_tunnel_standin.rs`.
- Not read: `tests/standin/quic.rs` of podnet. The commit `6f94db7` is not
  on a branch of PodUtils/podnet (main at `525693d` and the three `wip/`
  branches), so the code is written again from the client of the crate.
- Measured: `quick_tunnel_standin_falls_back_to_http2_when_quic_has_no_listener`
  and `quick_tunnel_standin_falls_back_to_http2_when_udp_is_dropped` need
  an edge with no QUIC listener on its port.

## Approach

1. `src/standin/edge/rpc.rs`: the RPC side of the control stream, generic
   over the reader and the writer, for the two legs. The connection leaves
   the map of the tunnels at the end of its control stream.
2. `Edge` keeps one map of the tunnels for the two legs (`Leg::H2` with
   the HTTP/2 sender, `Leg::Quic` with the QUIC connection).
   `Edge::visit`, `Edge::wait_registered`, the front and the scripts of
   `Reply` work on each leg. `Registration::leg` names the leg.
3. `src/standin/edge/quic.rs`: the QUIC server (`serve_quic`,
   `quic_server_config`) and the visit on a stream that the edge opens.
   `Ca::server_config_alpn` gives the leaf with the ALPN `argotunnel`.
4. `Standin::start_quic`: the UDP socket binds first, then the TCP edge
   takes its port; a refused port pair goes again on a new port.
5. The two tests of podnet in `tests/quick_tunnel_standin.rs`, the client
   through the crate's own QUIC leg; a plant that drops the control
   stream of the QUIC leg.

## Decision

The QUIC leg is opt-in (`Standin::start_quic`), not in `Standin::start_at`
as podnet proposed: two tests of the race of the legs need an edge with no
QUIC listener on the port of the edge, and a consumer test that takes the
protocol `auto` keeps the leg `http2` that it has now.

## Prove

```sh
cargo test -p pod-cloudflare --all-features --test quick_tunnel_standin
sh scripts/plant-each.sh cloudflare-standin-quic-control-dropped
```

## Done

2026-12-03, commit 91ab4d77. The stand-in has the QUIC leg of the edge:
`Standin::start_quic` serves QUIC (ALPN `argotunnel`, a leaf for
`quic.cftunnel.com` of the CA of the stand-in) on the UDP port of the TCP
edge, with one RPC side (`src/standin/edge/rpc.rs`) and one map of the
tunnels for the two legs; `Registration::leg` names the leg. Tests:
`crates/pod-cloudflare/tests/quick_tunnel_standin.rs`,
`quick_tunnel_standin_serves_a_visitor_over_quic` and
`quick_tunnel_standin_quic_refusal_gives_one_line` (15 tests of the target
pass; 30 runs passed). The plant `cloudflare-standin-quic-control-dropped`
(the QUIC edge drops the control stream) is caught. No adoption patch
changes: `adoption/podnet/` has no `pod-cloudflare.patch` (podnet took the
crate), and podnet main has no `tests/standin/quic.rs`; podnet moves its
own two tests onto `Standin::start_quic`.

# T-1970: `pod-warp`: retry an HTTP 5xx of an idempotent WARP API call one time on the same host (PodUtils/podnet#830)

**Source:** PodUtils/podnet#830 (COORD-162 of podnet, podnet@T-694; author COLLABORATOR).
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Api::send` sends a WARP API call that answers HTTP 5xx to the next host. With one host (`PODNET_WARP_API`), or on the last host, it gives the 5xx back with no second try. podnet's `live` run 47042325786 failed on `PATCH /reg/{id}`: HTTP 500 through `api.devices.cloudflare.com` only.

## Premise

- Read: the ask.
- Not read: `api.rs` on `main`.

## Approach

1. Retry a 5xx, and a failed connection, of `PATCH`, `GET` and `DELETE` one time on the same host, after 2 s or the `Retry-After` of the answer (bounded).
2. Never retry `POST /reg`: a second `POST` can make a second device.
3. A test against a stand-in API that answers 500 then 200; a test that `POST /reg` is sent once; a plant.

## Prove

```sh
cargo test -p pod-warp --all-features api
```

## Done

2026-12-03, commit 897b434. `Api::send` tries the last base one time more
for an idempotent call (`GET`, `HEAD`, `PUT`, `PATCH`, `DELETE`) that gets
a 5xx or no answer, after `RETRY_WAIT` (2 s) or the `Retry-After` of the
answer, at most `RETRY_WAIT_MAX` (10 s). A base with a next base passes to
the next base, as before. A `POST` is sent once (call C1110). Tests in
`crates/pod-warp/tests/register.rs`:
`the_last_api_host_is_tried_again_after_a_5xx_of_an_idempotent_call`
(failed on the code before the change) and
`a_5xx_of_the_api_post_is_not_tried_again`; in `crates/pod-warp/src/api.rs`:
`the_api_retry_wait_reads_retry_after_within_its_bound`. Plant: a second
try of each method fails the `POST` test. `cargo test -p pod-warp
--all-features api`: 9 passed. `cargo test -p pod-warp --all-features`: 254
passed, 1 ignored. Clippy with `-D warnings`: clean.

# T-2275: `pod-services`: cloudflared 2026.12.0 changed `features/features.go` (services 47257270945)

**Source:** the scheduled run 47257270945 of `services.yml` at `2f93a0a`: one `MOVED` line.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`MOVED cloudflare-tunnel-edge github-files`: `features/features.go` of the fact `cloudflared-files` is `098fb887...` at the pin `2026.11.1`; the service gives `1083060f...` at `2026.12.0`. The other 260 watches hold.

## Premise

- Read: the log of the job `watch`; `crates/pod-services/services/cloudflare-tunnel-edge.toml` (the facts `cloudflared-tag` = `2026.11.1` and `cloudflared-files`); `crates/pod-cloudflare/src/cloudflare/cloudflared-pin.txt` is the pin of the crate.
- Not read: `features/features.go` at both tags; the other cited files at `2026.12.0`.

## Approach

1. Read `features/features.go` at `2026.11.1` and at `2026.12.0` through the mirror of the forge. When a feature that `pod-cloudflare` sends or reads changed, change the crate, with a test.
2. Move the pin of `pod-cloudflare` and the fact `cloudflared-tag` to `2026.12.0`, and set the sum of each cited file that changed, with the read date (the way of T-930).
3. The hand-off names the new pin for podnet and podssh.

## Prove

```sh
cargo test -p pod-services --all-features
cargo test -p pod-cloudflare --all-features
```

## Done

2026-12-04, 42b73205: read through the mirror of the forge (`fetch.` of the raw files, the compare `2026.11.1...2026.12.0`, 16 commits, with 2026.11.2 between). Of the 11 files of `cloudflared-files`, only `features/features.go` changed (`1083060f...`, the sum of the watch): it adds the feature `support_regionalization` and `FeatureSnapshot::SupportsRegionalization`. `features/selector.go` sends it only when the user asks for it (`--features`), and only then `supervisor/tunnel.go` restarts the group when the edge closes a connection with the QUIC code 10002. `pod-cloudflare` does not send it and does not read the code 10002, as cloudflared by default: no change of the features; the comment of `FEATURES` says why. Two changes outside the cited files touch the crate: `connection/errors.go` makes the cause `RateLimitExceeded` final, also with a retry from the edge (`rpc::refusal`, `rpc::RATE_LIMIT_EXCEEDED`; the reason of the stop tells the operator to stop a connector or use fewer connections), and `tunnelrpc/quic/protocol.go` reads the two bytes of the version in full (the crate used `read_exact` already; a test now reads each preamble one byte at a time). The pin and the facts `cloudflared-tag`, `cloudflared-commit` (`735442ba`), `cloudflared-released` (2026-12-03) and `cloudflared-files` move to `2026.12.0` (read 2026-12-04); the pin and the fact add `features/selector.go`, `connection/errors.go` and `tunnelrpc/quic/protocol.go` (call C1215). The other cited files (`cmd/cloudflared/tunnel/cmd.go`, `edgediscovery/allregions/discovery.go`, `connection/protocol.go`) have the same sum at both tags. The text of a failed write of a `ConnectResponse` named the request; it names the response now. `python3 -I crates/pod-cloudflare/tools/check-upstream.py`: 13 files, 0 faults. `cargo test -p pod-services -p pod-cloudflare --all-features` passes; the tests `a_tunnel_at_its_limit_of_connections_is_not_retried` and `the_preamble_is_read_from_a_stream_that_gives_one_byte_at_a_time`, and `crates/pod-services/tests/api.rs::a_fact_is_read_by_its_type` (the date 2026-12-03). The README table "Where the consumers differed" keeps the pins of the import; it has no row of the current pin. The hand-off of the next release names the pin 2026.12.0 for podnet and podssh.

# T-2343: `pod-cloudflare`: an Info event at the start of each step of `TunnelBuilder::start` (PodUtils/podnet#887)

**Source:** PodUtils/podnet#887 (COORD-174 of podnet, podnet@T-739, PodUtils/podnet#879; author COLLABORATOR).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`TunnelBuilder::start` sends no event at the start of a step: the request of a quick tunnel, the discovery of the edge, each attempt of a leg and its target. podnet can name the steps of its own relay dial and SRV resolver alone; for the rest it shows the plan and the last event.

## Premise

- Read: the ask; `crates/pod-cloudflare/src/tunnel.rs` (`pub async fn start(self) -> Result<TunnelHandle>`).
- Not read: the event type of the crate and its kinds.

## Approach

1. An Info event (kind `tunnel.wait`, with the step and its target) at the start of each step.
2. A test with the stand-in edge that reads the events of a start in order.

## Prove

```sh
cargo test -p pod-cloudflare --all-features events
```

## Done

2026-12-04, commits 8ae6e23c, 89b9349c and 50d09d3d (branch `w-p3b`).

- `TunnelBuilder::start` sends an Info event of the kind `tunnel.wait` at
  the start of each step, with its target:
  `the start waits for a quick tunnel from SERVICE_URL` (before the
  provision), `the start waits for the discovery of the edge addresses
  (SRV NAME)` (once for each start, in the shared `Discovery`), `the edge
  leg quic+warp waits for a WARP session to ADDR` (before the open of the
  session), and `the edge leg KIND waits for the registration at ADDR`
  for each leg, with ` (and N more addresses)` when the list has more,
  ` through the relay LABEL` for `http2+relay` and ` through WARP` for
  `quic+warp`. The helpers are `tunnel::plan::wait` and `leg_waits`. The
  README names the events.
- Tests: `a_start_names_each_step_in_its_events`
  (`tests/quick_tunnel_standin.rs`: the two events of a start against the
  stand-in, in order, Info, the leg event before `tunnel.registered`) and
  `tunnel::tests::the_discovery_of_a_start_says_its_wait_in_the_events`
  (one event for two legs of one discovery, first, with the SRV name).
  `cargo test -p pod-cloudflare --all-features events`: passes (2 tests).
  `cargo test -p pod-cloudflare --all-features` and `cargo clippy -p
  pod-cloudflare --all-targets --all-features -- -D warnings`: pass.
- Plants `cloudflare-start-leg-no-wait` and
  `cloudflare-start-discovery-no-wait`: 2 caught, 0 missed or stale. `sh
  scripts/plant-each.sh --apply`: 0 stale.
- For podnet: read the events of the kind `tunnel.wait` (Info) during a
  start to say what a slow start waits for (the provision, the
  discovery, the WARP session, each leg and its edge address); podnet can
  drop its own text that shows the start plan and the last event for
  these steps. No call changes.

# T-3059: `pod-cloudflare`: `config::parse_token` gives the text of the parser for a bad tunnel token, not the part that is wrong (PodUtils/podnet#952)

**Source:** PodUtils/podnet#952 (COORD-183 of podnet, podnet@T-777, PodUtils/podnet#932; author COLLABORATOR).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

"`config::parse_token`: a bad tunnel token gives the text of the parser (base64, JSON). Give a typed error that names the part of the token that is wrong (not base64, not JSON, a missing field `a`, `t` or `s`)." podnet now names the source of the token and the step, and keeps the text of the parser as the cause.

## Premise

- Read: the ask; `crates/pod-cloudflare/src/config.rs` (`parse_token`: "token is not valid base64" by `context`, the JSON error of serde as "the token payload", then `decode_b64` of `s` with no context, and "token tunnel id is not a UUID").
- Not read: the error types of the crate past `config.rs`.

## Approach

1. `TokenError` (enum): `NotBase64`, `NotJson`, `MissingField(&'static str)` (`a`, `t` or `s`), `SecretNotBase64`, `TunnelIdNotUuid`. `parse_token` gives it as the source of its `Failure` (the class `Config`), with one line for each.
2. Tests: one bad token for each variant.

## Prove

```sh
cargo test -p pod-cloudflare --all-features parse_token
```

## Done

2026-12-08, commit 6495a745 (branch `w-cftoken`).

- `config::TokenError` (`NotBase64`, `NotJson`, `MissingField`, `SecretNotBase64`,
  `TunnelIdNotUuid`) is the cause of the `Config` failure of `parse_token`.
  Each text names one part. The text of the base64 and JSON parsers is not
  kept: it can hold a byte of the token.
- Tests: `crates/pod-cloudflare/src/config/token.rs::parse_token_names_each_bad_part`,
  `parse_token_errors_hold_no_part_of_the_token`, `parse_token_accepts_a_good_token`.
  `cargo test -p pod-cloudflare --all-features`, clippy `-D warnings` and fmt pass.

# T-4503: `pod-warp`: a dropped MASQUE send can cut a capsule, and each name of a dial costs a TCP question for each family

**Source:** PodUtils/podnet (T-860, T-862): the speed of a User-Mode Linux guest through `podnet route` and WARP.
**Category:** defect
**Milestone:** M2
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

1. `MasqueTx::send_packets` over HTTP/2 waited for credit for the whole batch: a batch larger than the window of the
   peer waited until `SEND_STALL`. A send in parts that keeps the rest in the future loses it when the caller drops
   the future, and the next capsule header goes into the value of the last capsule.
2. `WarpNet::dial` of a name asked A and then AAAA, each over a new TCP connection inside the tunnel, with no cache:
   five to seven round trips before the SYN of each flow.
3. A relay of a pool with a preferred middleware or a proven host that is slow from this host stays first.

## Premise

- Measured by podnet T-860: the in-tunnel lookup took about 80 % of the time to connect of a guest flow.
- `pod-dns::wire::addrs` keeps its contract; the cache reads `wire::addrs_with_ttl`.

## Approach

1. `MasqueTx` keeps the rest of a batch (`pending`), sends it first, and keeps the time with no credit across calls;
   a failure clears it and `close` resets the stream when a part of a capsule went out.
2. `pod-warp::dns`: A and AAAA at the same time, each over UDP first with a random ID, over TCP after
   `UDP_TIMEOUT`, a truncated answer or no random bytes; each resolver its share of the time; a `DnsCache` of the
   session (`NetSettings::dns_cache` for the sessions of one view) keeps each answer for its TTL (the SOA negative TTL
   for no address), at most 300 s, and answers only when it knows each family of the device.
3. `pod-relay`: `Settings::adaptive_order` (off by default).

## Prove

```sh
cargo test -p pod-warp --all-features --lib
cargo test -p pod-warp --all-features --test dns
cargo test -p pod-dns --lib wire
cargo test -p pod-relay --lib rank_list
```

## Done

2026-12-22, this commit; the `ci` run of the commit of the tag `v0.95.0`. Release `v0.95.0` (`docs/releases/v0.95.0.md`).

- Send: `MasqueTx` keeps the rest of a batch (`pending`) and sends it first. `SEND_STALL` counts across calls, and
  late credit after it does not undo it. A failed send clears the rest. `close` resets the stream when a part of a
  capsule went out (`pending_bytes`).
- Names: `pod-warp::dns` asks A and AAAA at the same time, over UDP first with a random ID, and over TCP after
  `dns::UDP_TIMEOUT`, a truncated answer or no random bytes. Each resolver has its share of the time. `DnsCache`
  (`NetSettings::dns_cache`) keeps each answer for its TTL, at most `dns::MAX_TTL`, and an answer with no address for
  the negative TTL of its SOA. It answers only when it knows each family of the device. `pod-dns`
  `wire::addrs_with_ttl` follows the CNAME chain; `wire::addrs` keeps its contract.
- Item 3 (`Settings::adaptive_order`) is in T-4504.
- Tests: `a_dropped_send_keeps_the_capsules_whole`, `a_close_with_a_part_of_a_capsule_out_resets_the_stream`,
  `the_stall_limit_holds_across_dropped_sends`, `credit_after_the_stall_limit_does_not_undo_it`
  (`crates/pod-warp/src/session/tests.rs`); `the_cache_takes_each_answer_when_it_comes`,
  `a_fast_family_does_not_cut_the_other` (`crates/pod-warp/src/dns/tests.rs`);
  `a_name_goes_over_udp_and_the_session_keeps_it`, `a_lost_udp_answer_goes_over_tcp` (`crates/pod-warp/tests/dns.rs`);
  `crates/pod-dns/src/wire/ttl/tests.rs`.
- Results on lease-1: the lib tests of `pod-warp`: 197 passed. The tests of each changed crate: 121 test binaries
  pass; `doh_json` of `pod-dns` fails on that host only (its system resolver gives fake addresses). Clippy with
  `-D warnings` of `pod-relay`, `pod-warp`, `pod-core` and `pod-hold`, and the docs of the workspace with
  `RUSTDOCFLAGS='-D warnings'`: clean.
- Leases (PodUtils/podnet@T-860, A/B of 10 blocks): the connect phase of a new HTTPS request of a guest through WARP
  takes 12 ms against 99 ms with `v0.94.0` (lease-3). The time to the first byte is 119 ms against 201 ms.
- Control: with `v0.94.0`, each name cost a TCP question in the tunnel for each family: the connect phase took 669 ms
  against 118 to 132 ms of the fix on a far relay host (lease-3, A/B r1). `a_dropped_send_keeps_the_capsules_whole`
  pins the fault of Problem 1 for a send in parts that does not keep its rest: a dropped send lost the rest of a
  capsule, and the next capsule header went into its value.

# T-4521: `pod-warp`: a team account has a word in `managed`, and a field of an unknown form costs the device (PodUtils/podnet#1075)

**Source:** PodUtils/podnet#1075; items C1 and C2 of the needs of dot-bridge (Azathothas/ToolKit).
**Category:** defect
**Milestone:** M3
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

1. `podnet warp register --team-token` fails with a real organization. `POST /reg` makes the device, and its answer has
   a string in `account.managed`. `Account::managed` is a `bool`, so the answer does not decode (exit 69).
2. The caller keeps no id, no token and no key. Each try leaves a device in the organization that no one can use.
3. The error does not name the field.

## Premise

- Read: `device_of` in `crates/pod-warp/src/register.rs` decodes the whole answer or nothing, and each road uses it
  (the `POST`, the `PATCH`, the `GET`). `register_or_load` writes the record after the decode.
- Read: `crates/pod-warp/src/provider.rs` (`Cloudflare::enrol`) keeps no file. An enrolment that fails there loses the
  record of the device.
- Measured by the author of the issue: with that one field changed to a boolean on the way, the registration and the
  session work. The issue gives the names and the types of a real answer, with no value.
- Measured by a tester of the consumer: the word of a member of a team is `not_api_managed`. The other words are not
  known.

## Approach

1. `Account::managed` is a `String`, the word of the service. A boolean of an older record reads as the word `true` or
   as no word. The record omits an empty word, so that an older version reads the record of an anonymous device.
2. `crates/pod-warp/src/answer.rs` reads an answer and leaves out each field that does not fit, with a warning that has
   the path and the JSON type of the field and never its value. Only `id` has no default.
3. An answer to the `PATCH` with no front door that reads keeps the record in the state `created`. The next run enrols
   the same device. After a `GET` or a new key, each field that the answer lost comes from the record before it.
4. `Cloudflare::enrol` keeps no record, so it removes the device when the enrolment failed, with a time limit.
5. `stand::warp::Api::serve_team` of `pod-testkit` gives the form of a real answer.

## Prove

```sh
cargo test -p pod-warp --all-features
cargo test -p pod-testkit --all-features
sh scripts/plant-each.sh warp-odd-field-costs-the-device
```

## Done


2026-12-29. Commit `10b8fc235`. Tests: `a_field_of_an_unknown_form_is_left_out_alone`, `a_team_device_registers_with_the_form_of_a_real_answer`. The `ci` run 51953414186 on `94f32ef08` (v0.98.1) passed. The `plants` run 51953414259 caught the plant `warp-odd-field-costs-the-device`.

# T-4524: `pod-warp`: a new TUN session sends TCP at once, and the caller filters its packets (PodUtils/podnet#1075)

**Source:** PodUtils/podnet#1075, the last section; the ask of podnet for item N5 of the needs of dot-bridge (Azathothas/ToolKit).
**Category:** defect
**Milestone:** M3
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

1. The other devices of a team reach a new session of `warp tun` only after the session sent TCP. The first packet of an
   idle host is the SYN of the probe, 30 s after the start.
2. The packets of the other devices reach each port of the host, also a port that Docker publishes. The caller has no
   place where it can refuse one.

## Premise

- Measured by the author of the issue: about 31 s to the first answer with the probe alone, 0.5 s after one TCP
  connection.
- Read: `run` in `crates/pod-warp/src/tun.rs` starts the interval of the probe at `now + every`.
- Not measured: the time with this change against the real service.

## Approach

1. `TunProbe::early` gives a SYN until the first answer. `run` sends one at the start and then each `EARLY_EVERY`
   (1 s), until the probe itself starts. No miss of it counts.
2. `TunSettings::filter` takes a `PacketFilter`. `run` asks it for each packet of the two ways. The packets of the probe
   do not go through it. The rules and the state of the flows are the caller's (podnet).

## Prove

```sh
cargo test -p pod-warp --lib -- tun::
sh scripts/plant-each.sh warp-tun-first-syn-late
```

## Done


2026-12-29. Commits `10b8fc235`, `0ad65643d`. Tests: `a_new_session_sends_a_syn_at_once_and_until_an_answer`, `the_filter_decides_on_each_packet_of_the_two_ways`. The `ci` run 51953414186 on `94f32ef08` (v0.98.1) passed. The `plants` run 51953414259 caught the plant `warp-tun-first-syn-late`.

# T-4531: `pod-cloudflare`: cloudflared 2026.12.2: the edge gets TLS 1.3 alone, and the pin moves

**Source:** the scheduled run of `upstream.yml` of 2026-12-24 on `main`, the job `cloudflared`.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The newest release of cloudflared is 2026.12.2 and the pin of `pod-cloudflare` is 2026.12.0. Five files of the pin have another sum: `connection/http2.go`, `connection/control.go`, `connection/quic_connection.go`, `features/features.go` and `features/selector.go`. `connection/protocol.go` of the fact `cloudflared-files` changed too.

## Premise

Read, in the compare `2026.12.0...2026.12.2` (24 commits) through the mirror of the forge:

- The three files of `connection/` give the key exchange and the signature algorithm of the edge's TLS to the log, the event and the metrics. No byte on the wire changes. `connection/protocol.go` changes the pre-flight probe alone.
- `features/` has `support_tunnel_bootstrap` in place of `support_regionalization`. cloudflared sends it when the user asks for it, with `--post-quantum`, or for a share of the accounts that the key `support_tunnel_bootstrap` of the TXT record `cfd-features.argotunnel.com` gives. A connector that sends it takes the TLS settings and the roots of the edge from an API before its first connection.
- The TXT record has no such key on 2026-12-25 (a DoH query), so the share is 0.
- Outside the files of the pin: an edge connection needs TLS 1.3 (`CHANGES.md`, a breaking change), and `P256Kyber768Draft00` is not offered. `pod-cloudflare` offered TLS 1.2 on the HTTP/2 leg. It never offered that group.
- The schemas and the roots are the same.
- Measured, 2026-12-25: `openssl s_client -tls1_3` with the name `h2.cftunnel.com` completes at port 7844 of `region1.v2.argotunnel.com` and of `region2.v2.argotunnel.com`, with a valid certificate. The tests of `pod-cloudflare`, `pod-tls` and `pod-services` pass, and the plant is caught.
- Not measured: a live tunnel with the change.

## Approach

1. `pod_tls::Context::client_config_tls13` offers TLS 1.3 alone, and `edge_tls_config` takes it for the two legs. The TLS of an origin keeps TLS 1.2.
2. `FEATURES` stays. Its comment names `support_tunnel_bootstrap`.
3. The pin, the facts `cloudflared-tag`, `cloudflared-commit`, `cloudflared-released` and `cloudflared-files` move to 2026.12.2.

## Decision

`pod-cloudflare` does not send `support_tunnel_bootstrap`: the edge takes a connector without it as before. The bootstrap API is a larger build. It becomes necessary when the edge refuses a connector that does not send the feature; the watch of `features/selector.go` shows a change of the rule.

## Prove

```sh
cargo test -p pod-tls --all-features --test roots
cargo test -p pod-cloudflare -p pod-services --all-features
python3 -I crates/pod-cloudflare/tools/check-upstream.py
sh scripts/plant-each.sh cloudflare-edge-offers-tls12
```

## Done

2026-12-25, `edb06205`, on Linux x86_64: the tests of `pod-cloudflare`, `pod-tls` and `pod-services` pass, and the test `the_edge_gets_an_offer_of_tls_1_3_alone` catches the plant `cloudflare-edge-offers-tls12`. The edge completes a handshake of TLS 1.3 at port 7844 of its two regions, with a valid certificate for `h2.cftunnel.com`.

# T-4540: `pod-warp`: a session that a relay cuts can lose the cause of its end

**Source:** the nightly run 51759701831 at `4cc78b26`, `capped_relay_close_propagates_reason_and_counts_cut_flows` in the job `cross (aarch64)`.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The end of the connection ends the send loop and the receive loop of a session. Only the receive has the cause (`1009
session byte cap`). When the send is first, the session says "the MASQUE stream has no send capacity any more", and the
warning `warp.live.overflow` does not name the cap. The test is right.

## Premise

- Read: `pumps` in `net.rs`, `Closed::mark` (the first cause stays), and the panic of the job.
- Measured under qemu for aarch64 after the change: `overflow` passes 10 runs of 10.

## Approach

The send loop waits for the end of the receive loop, at most 500 ms, before it marks the session.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2026-12-26, `a87e895a`. `a_failed_send_leaves_the_cause_to_the_receive` (`crates/pod-warp/src/net/tracked.rs`) fails with the
send of before. `overflow` passes 10 runs of 10 under qemu for aarch64.
