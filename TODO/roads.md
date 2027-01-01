This file holds the entries of milestone M4: the other roads of podssh.
Each entry starts with a study (the API, the C on each target, the fork),
then follows the procedure of `docs/design.md`, section 8.

# T-031: `pod-derp`: the DERP client and the DERP carrier of a node

**Source:** `docs/design.md`, section 4 (M4).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh links two keys through the public DERP servers of Tailscale.

## Premise

- Read: `PodUtils/podssh:crates/podssh-relay/src/derp/` (3,543); tests
  `derp_link`, `derp_live` (ignored), `derp_stand_in/`.

## Approach

The study, then the procedure of `docs/design.md`, section 8.

## Decision

The calls C606 to C609 (`docs/decisions.md`): a connection fails with a
`pod_core::Failure`, a parse of the user's text with its words; the
stand-in DERP server is the feature `standin`; the consumer's names are
`Names`, its lines `pod_core::Events`, and the label of a node's key and
the magic of a link stay; podssh keeps glue in `src/derp.rs`.

## Prove

```sh
cargo test -p pod-derp --all-features
sh scripts/plant-each.sh --group derp
sh scripts/agent/check.sh
```

## Start condition

T-020 is done.

## Done

2026-11-14. The move of podssh's DERP road (PodUtils/podssh@T-684, Q101;
PodUtils/podssh#248), from podssh `b9c04657`:

- `75d6251`: the import of `PodUtils/podssh:crates/podssh-relay/src/derp/` and its tests
  with no change, with `crates/pod-derp/SOURCES` (19 files). The source is
  in edition 2024: no edition commit; the review of section 8, step 2, is
  in the next commit.
- `2757b4f`: the adaptation: the caller's `pod_ws::Way` and
  `pod_proxy::Client` in place of podssh's `ProxyChoice`; no variable
  read (`servers::chosen`, `fleet_with`, `for_client(home, main)`);
  `Names`; events in place of `Say` (`conn::HEALTH`, `far::{ONLINE,
  ENDED, UNREACHABLE, RETRY, MOVED}`); the keeper's `Tell` given to
  `far::serve`; typed failures; `pod_core::backoff`; conn.rs split; the
  stand-in as `pod_derp::standin`. Two new tests:
  `a_node_s_lines_are_events_of_their_kinds`,
  `a_failure_of_the_road_carries_its_stage_and_class`.
- `48317ed`: 9 plants (group `derp`), each proven by hand: caught
  (`derp-t449-registered-late` of podssh, `derp-no-resend`,
  `derp-for-client-alone`, `derp-home-stops-at-refusal`,
  `derp-user-agent-fixed`, `derp-app-name-raw`,
  `derp-chosen-main-ignored`, `derp-health-unsaid`,
  `derp-failure-untyped`); `plant-each.sh --apply`: 0 stale. `live.yml`
  runs `derp_live` and `derp_main_live` by hand (the measures
  `derp-tailcat`, `derp-main`).
- `7f8e93b`: the README, the static probe, the trial patch of podssh and
  the calls.

`cargo test -p pod-derp --all-features`: 32 unit tests, 8 of `derp_link`
(3 ignored: the interop against derper), 1 of `derp_main_live` (1 live,
ignored), `derp_live` (1 live, ignored); clippy with `-D warnings`,
rustdoc with `-D warnings`, rustfmt: clean.

The trial (adoption/podssh/pod-derp.patch, `.commit`, `.run`) was
checked on a scratch copy of podssh at `b9c04657`: cargo check of the
changed crates, clippy, rustfmt, `podssh-todo check` and `check-repo.py`
pass; `adoption.yml` runs its tests. What podssh must do: apply the patch
at its take of the tag that holds pod-derp (`v0.49.0`): delete
`PodUtils/podssh:crates/podssh-relay/src/derp/`, its tests and stand-in,
`derp-main-live.yml` and the plant `t449-derp-registered-late`; keep the
glue `src/derp.rs`; take the stand-in through the feature `standin` in
podssh-cli and podssh-iroh; run `PodUtils/podssh:scripts/interop-derp.sh` with
`PODCRATES` set to a checkout of podcrates; and then leave the lines of
`crates/pod-derp/SOURCES` to its take (a `taken` line).

# T-032: `pod-piping`: the Piping Server carrier

**Source:** `docs/design.md`, section 4 (M4).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh carries a node's sessions through a Piping Server.

## Premise

- Read: `PodUtils/podssh:crates/podssh-relay/src/piping/` (2,439); tests
  `piping`, `piping_live` (ignored), `piping_harness/`.

## Approach

The study, then the procedure of `docs/design.md`, section 8.

## Prove

```sh
cargo test -p pod-piping
sh scripts/ci/piping-tests.sh
sh scripts/agent/check.sh
```

## Start condition

T-026 is done.

## Done

2026-11-14, commits `585197f` (the import of podssh `b9c04657`, its
SOURCES), `b2f7293` (the adaptation), `641e834` (the tests, the plants,
the fuzz targets, CI), `d74f7b3` (README, the static probe, the tables),
`4192a6c` (the adoption trial, call C602). The source is in edition 2024
already: no edition commit. The dial and the probe take the caller's
`pod_ws::Way` (`dial::tls(way, trust)`, `probe::upgrade(relay, name, way,
trust, limit)`); the user agent is the caller's
(`Http::new(server, dial, user_agent)`); the lines stay a `Say` callback
(call C60, T-212); the wire keeps its labels. Tests: `cargo test -p
pod-piping --all-features`: 23 unit tests and 8 of the HTTP/1.1 answers
pass; `tests/piping.rs`, 8 passed in 64 s against piping-server 1.12.9
and piping-server-rust 0.18.0 on the loopback (`scripts/ci/piping-tests.sh`
installs both in `ci.yml`, and fails on "did not run");
`tests/piping_live.rs` (2, ignored) runs in `live.yml`. The plants, each
proved by hand: `piping-t437-paths-swapped` (the test of the ends' paths
fails, and a session through piping-server-rust fails) and
`piping-t575-third-before-second` (the test of the order of the public
servers fails). The fuzz targets `piping_hello` and `piping_answer` passed
their seeds and 20,000 mutations of each seed in a scratch crate.

The trial, in a scratch copy of podssh at `b9c04657` with the crates of
this tree: cargo check of `podssh-relay` (features `piping`, `smee`,
`filehost`, with its tests) and of `podssh-cli` (with its tests) passes;
the lib tests of smee and filehost (53) and `tests/http_road.rs` (10) pass;
podssh-todo check agrees after the remap of `Cargo.lock`; check-repo.py
passes. `adoption.yml` runs adoption/podssh/pod-piping.run in CI.

What podssh must do (PodUtils/podssh@T-684): apply
adoption/podssh/pod-piping.patch at the release that holds the crate
(the patch names the tag `v0.49.0`): `podssh_relay::piping` becomes
`pub use pod_piping as piping`; `piping_road::http` gives
`dial::tls(Arc::new(podssh_ws::client::way(&ProxyChoice::FromEnvironment)), trust)`
and `podssh_ws::dial::user_agent()` to `Http::new`; `node_piping::unasked`
gives the same way to `probe::upgrade`; the road's tests, harness, plants
and `piping-rate.yml` leave podssh; then the lines of src/piping/ leave
`crates/pod-piping/SOURCES` here.

# T-033: `pod-opentunnel`: the OpenTunnel carrier

**Source:** `docs/design.md`, section 4 (M4).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh carries a node's sessions through OpenTunnel.

## Premise

- Read: `PodUtils/podssh:crates/podssh-relay/src/opentunnel/` (2,563); it
  uses the generic cache files of `cache.rs` (`pod-core`).

## Approach

The study, then the procedure of `docs/design.md`, section 8.

## Prove

```sh
cargo test -p pod-opentunnel
sh scripts/agent/check.sh
```

## Start condition

T-020 is done.

## Done

2026-11-14, commits `90d6b8a` (the import of podssh `b9c04657`, its
SOURCES), `51d849b` (the adaptation and two fixes), `b7478b0` (the tests,
the plants, the fuzz targets, the interop and the live run in CI),
`d58b815` (README, the static probe, the tables, call C603), `97b451a` (the
adoption trial). The source is in edition 2024 already: no edition commit.
The dials take the caller's `pod_ws::Way`, the node's TLS the caller's
provider, the API the caller's user agent, the record the caller's places,
and `setting` the name of the caller's variable (call C603). The new fuzz
target `opentunnel_answer` found two defects, fixed in place: an IPv6
service on port 443 lost its brackets, and a service's host was not
checked. Tests: `cargo test -p pod-opentunnel --all-features`: 25 unit
tests and 1 of the fuzzing module pass; `tests/opentunnel_link.rs`, 7
passed against the stand-in; `tests/opentunnel_interop.rs` runs in
`opentunnel-interop.yml` against OpenTunnel's own server (it skips with no
server here); `tests/opentunnel_live.rs` (ignored) runs in `live.yml`. The
plants, each proved by hand: `opentunnel-t530-tunnel-not-kept` (the test
of a second start fails), `opentunnel-ipv6-service-unbracketed` and
`opentunnel-service-host-unchecked` (the tests of the two fixes fail). The
fuzz targets `opentunnel_message` and `opentunnel_answer` passed their
seeds and 20,000 mutations of each seed in a scratch crate.

The trial, in a scratch copy of podssh at `b9c04657` after the patch of
`pod-piping`, with the crates of this tree: cargo check of `podssh-relay`
(all features, with its tests), `podssh-cli` and `podssh-iroh` (with their
tests) passes; the lib tests of pinggy, localtunnel, hostc, bore and
opentunnel (59) pass; podssh-cli `tests/opentunnel_road.rs` (4) and
`tests/funnel_opentunnel.rs` (4) pass; podssh-todo check agrees after the
remap of `Cargo.lock`. `adoption.yml` runs
adoption/podssh/pod-opentunnel.run in CI.

What podssh must do (PodUtils/podssh@T-684): apply
adoption/podssh/pod-opentunnel.patch after the patch of `pod-piping`, at
the release that holds the crate (the tag `v0.49.0`):
`podssh_relay::opentunnel` becomes `pub use pod_opentunnel::*` with
podssh's `ENV`; the calls of the CLI take podssh's way, user agent,
provider and places (the adoption map of `crates/pod-opentunnel/README.md`);
the road's tests, the plant t530 and the two workflows leave podssh; then
the lines of src/opentunnel/ leave `crates/pod-opentunnel/SOURCES` here.

# T-034: `pod-acme`: the ACME client

**Source:** `docs/design.md`, section 4 (M4).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A public listener of podssh or podnet needs a certificate.

## Premise

- Read: `PodUtils/podssh:crates/podssh-cli/src/acme/` (1,372: TLS-ALPN-01,
  the keys on aws-lc-rs); its interop test runs against Pebble.

## Approach

The study, then the procedure of `docs/design.md`, section 8; the keys
through the provider of the caller.

## Prove

```sh
cargo test -p pod-acme
sh scripts/agent/check.sh
```

## Start condition

T-014 is done.

## Done

2026-11-14. Commits `ac2b861` (the import of
PodUtils/podssh:crates/podssh-cli/src/acme at `b9c04657`, frozen there for
the move: PodUtils/podssh#248, PodUtils/podssh@T-684), `f966b57` (the
edition), `be3c395` (the adaptation), `e6679fd` (the plants), `399833c`
(the README, the crate table, the static probe) and `8e92954` (the
adoption trial); call C601.

- The study: the source signs with aws-lc-rs (C); the pure provider of
  `pod-tls`, which podssh's binary takes, loads no private key, so "keys
  through the given provider" cannot sign there. The keys are P-256 keys of
  `p256` (pure Rust), as the server of `pod-tls` signs (C601). rcgen with
  no crypto feature and x509-parser are pure Rust; `cargo deny check
  licenses bans sources` passed.
- `crates/pod-acme`: `Acme` (`new`, `held`, `obtain`), `keep`,
  `renew_at`, `next_retry`, `about`, `lets_encrypt()` of `pod-services`;
  `key::Key`, `jws::Account`, `certs`, `client::{Http, Client,
  Directory}` over the caller's `pod_proxy::Client`, `order`, `store`
  under the caller's cache directories, `url::Url`; `Failed` with a stage
  and a class. No variable of the environment, no output, no process
  state; the lines are events `acme.*`.
- Tests: `cargo test -p pod-acme`: 26 passed (the 21 of the source with
  their names, and the key in both forms of its signature, a key that ring
  wrote, a key of another curve, the stage and the class of each
  failure). `cargo clippy -p pod-acme --all-targets --all-features -- -D
  warnings`, `cargo doc` with `-D warnings` and `cargo clippy -p
  static-probe`: clean.
- Plants (group `acme`): `acme-csr-subject`, `acme-challenge-not-critical`,
  `acme-jws-kid-and-jwk`, `acme-nonce-any-shape`, `acme-renew-too-early`,
  `acme-jws-signature-swapped`, `acme-store-not-private`; each applied by
  hand, failed its test with its EXPECT text, and was removed;
  `sh scripts/plant-each.sh --apply`: 0 stale.
- Fixed in place: the static probe's `src/main.rs` had 502 lines after the
  line of `pod-transit`; its `wormhole()` went to its own file.
- The adoption trial: adoption/podssh/pod-acme.patch, `.run`, `.commit`
  (`b9c04657`) and `.needs` (`pod-transit`). On a scratch copy of podssh
  with both patches and each podcrates dependency on this tree,
  `cargo check -p podssh-cli --lib --tests` passed with no warning;
  rustfmt and podssh's record check passed; `adoption.yml` runs the whole
  `.run` in CI, with podssh's Pebble interop of the binary. podssh must:
  take the tag of the release (`v0.49.0` in the patches); make
  `acme/mod.rs` the glue (re-exports, `new`, `keep`, `Say`); call
  `acme::new` in `relay_serve/certs.rs` and `node_publish_end.rs`; remove
  the files and tests of the module; move `rcgen` to the
  dev-dependencies of podssh-cli; keep PodUtils/podssh:scripts/interop-acme.sh and
  `acme-interop.yml`; fix the citations of its record.
- Not here: a test of a whole order against Pebble in podcrates. podssh's
  interop runs it through the binary (the `.run` of the trial); a loopback
  test of the crate alone is a finding for the parent.

# T-035: `pod-egress`: the other roads out (via, VLESS, wstunnel, Wisp, Shadowsocks and more)

**Source:** `docs/design.md`, section 4 (M4).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

podssh has roads out that podnet does not have: an HTTPS proxy, VLESS,
wstunnel, Wisp, Shadowsocks, forwarders, meek, WebTunnel, EICE, IAP and
the Access client of Cloudflare.

## Premise

- Read: podssh-ws `via/`, `vless/`, `wstunnel/`, `wisp/`, `shadowsocks/`,
  `forwarder/`, `meek.rs`, `meek/`, `webtunnel.rs`, `pt.rs`, `eice/`,
  `iap/`, `cloudflare.rs` (about 10,000 lines), and podssh's interop
  workflows of `via`, `vless` and `wstunnel`.
- podssh's take of `v0.29.0` (PodUtils/podssh#211): podssh-ws has
  `vmess/` too (PodUtils/podssh@T-739, VMess's AEAD form, `e475a63`;
  `vmess-interop.yml` run 43178390705 passed against Xray-core
  v26.10.21). The import takes `vmess/` with `vless/` and `trojan/`.

## Approach

The study, then the procedure of `docs/design.md`, section 8; each road
is a `Dial`.

## Prove

```sh
cargo test -p pod-egress --all-features
sh scripts/agent/check.sh
```

## Start condition

T-016 is done.

## Done

2026-11-15, partial: part 1, the crate and seven roads. Commits `3e69fb4`
(the import of PodUtils/podssh:crates/podssh-ws/src at `2ffb7cd7`: via/,
forwarder/, wstunnel/, wisp/, meek.rs, meek/, webtunnel.rs, pt.rs,
cloudflare.rs, with their tests), `e6cdb2e` (the edition), `dd2b2c0` (the
adaptation), `640b76e` (the tests, the plants, the fuzz target), `3092df8`
(the README, the static probe, `forwarder-live.yml`, the tables), `4f9f6bd`
(the adoption trial); calls C616 to C620.

- `crates/pod-egress`: a feature for each road (`via`, `forwarder`,
  `wisp`, `wstunnel`, `meek`, `webtunnel`, `cloudflare`); the shared parts
  with no feature (`carry`, `end`, `Note`, `Duplex`); each road dials
  through the caller's `pod_ws::Way`; `via::Client`,
  `forwarder::Forwarder`, `wisp::Road` and `wstunnel::Tunnel` are
  `pod_core::Dial`, and their errors a `pod_core::Failure` with a stage and
  a class (C616); a peer's words go to `pod_core::Events`; the README says
  how a new road joins the crate.
- `cargo test -p pod-egress --all-features`: 59 unit tests; via 6,
  forwarder 7, wisp 10, wstunnel 6, meek 6, webtunnel 6, cloudflare_access
  6; live_forwarder 4 ignored (`forwarder-live.yml`).
- The plants (group `egress`), each caught by hand: `egress-wisp-credit`,
  `egress-via-no-credential`, `egress-wstunnel-wrong-secret` (podssh's
  t438, t439, t441), `egress-via-dial-untyped`,
  `egress-forwarder-close-untyped`, `egress-wstunnel-refusal-untyped`,
  `egress-wisp-blocked-untyped`. The fuzz target `wisp_packet`.
- The trial adoption/podssh/pod-egress.patch (`.run`, `.commit`), on a
  scratch copy of podssh at `2ffb7cd7` with this tree: `podssh-todo check`
  (but the lines of `Cargo.lock`, which the run remaps first),
  `check-repo.py`, clippy and the tests of podssh-ws (all features: 166
  unit tests and each test target), clippy of podssh-cli and podssh-tor,
  the CLI's unit tests of the roads (36), `forwarder_cli` (4),
  `forwarder_public` (16), `cloudflare_cli` (1), rustfmt, the two consumer
  checks. The tests of podssh-tor run in `adoption.yml`.

What podssh must do: take adoption/podssh/pod-egress.patch with the tag
that carries the crate (the patch names `v0.51.0`), and drop its own copies
of the moved tests, plants and `forwarder-live.yml`.

2026-11-15, partial: part 2, four roads more. Commits `70cfa91` (the
import of PodUtils/podssh:crates/podssh-ws/src at `2ffb7cd7`: vless/,
vmess/, trojan/, shadowsocks/, with their tests), `196eba4` (the edition),
`1dcd1fe` (the adaptation), `f407c2a` (the plants, `vmess-interop.yml`),
`8d71a4c` (the README, the tables, the calls), and the trial; calls C621
to C625; finding T-652.

- `crates/pod-egress`: the features `vless`, `vmess`, `trojan`,
  `shadowsocks`; each `Dial` holds the caller's way and trust;
  `vless::Road`, `vmess::Road`, `trojan::Road`, `shadowsocks::Road` are
  `pod_core::Dial`, and each error a `pod_core::Failure` (C621, C622); the
  user agent and the proxy of a silence are the way's (C623); md5 and
  blake3 (pure) join the workspace (C624).
- `cargo test -p pod-egress --all-features`: 112 unit tests; vless 9,
  trojan 5, shadowsocks 10, shadowsocks_2022 5, vmess 3 (against Xray-core
  v26.10.21 here, by `POD_EGRESS_XRAY_TEST_BIN`; `vmess-interop.yml` runs
  it each day); the tests of part 1 as before.
- The plants (group `egress`), each caught by hand:
  `egress-vless-refusal-unsaid` (podssh's t440), `egress-vless-dial-untyped`,
  `egress-trojan-dial-untyped`, `egress-shadowsocks-dial-untyped`.
- The trial adoption/podssh/pod-egress-part2.patch (`.run`, `.commit`,
  `.needs`: after `pod-egress.patch`), on a scratch copy of podssh at
  `2ffb7cd7` with this tree: `podssh-todo check` (the moved Prove targets
  named in a `## Correction` of PodUtils/podssh@T-440, PodUtils/podssh@T-456,
  PodUtils/podssh@T-491, PodUtils/podssh@T-492 and PodUtils/podssh@T-739; each
  citation of a moved file names PodUtils/podcrates), `check-repo.py`,
  clippy and the tests of podssh-ws (all features: 114 unit tests and each
  test target), clippy of podssh-cli, the CLI's unit tests of the roads
  (127), `one_road` (3), `shadowsocks_cli` (2), `proxy_lists` (9), rustfmt,
  the two consumer checks.

What podssh must do: take adoption/podssh/pod-egress-part2.patch after
`pod-egress.patch` with the tag that carries part 2 (the patch names
`v0.52.0`), and drop its own copies of the moved tests, the plant t440 and
`vmess-interop.yml`.

Left (part 3): `eice/` and `iap/`, by the procedure of `docs/design.md`,
section 8, onto the shared parts; their trial in podssh; then the entry is

2026-11-15, partial: part 3, EICE and IAP. Commits `f434e83` (the import
of PodUtils/podssh:crates/podssh-ws/src/eice and iap at `2ffb7cd7`, with
their tests), `61d4665` (the edition), `b9b9e2e` (the adaptation),
`880a0de` (the stand-in of IAP), `873db38` (the plants, the fuzz target),
`90e0548` (the README, the static probe, the tables), `8786cc4` (the
adoption trial); calls C631 to C634.

- `crates/pod-egress`: the features `eice` and `iap`; each road dials
  through the caller's `pod_ws::Way` and sends its user agent; neither is
  a `pod_core::Dial` (C632). The IAP carrier says its steps as events of
  the caller's `Note` (`iap.lost`, `iap.resumed`, `iap.step`; C631), and
  its `NotOpen` and `Ended` give a `pod_core::Failure` with the stage and
  the class of each Close (`close::stage_and_class`).
- `cargo test -p pod-egress --all-features`: 93 unit tests (34 of part 3);
  `eice` 3 and `iap` 2 against stand-ins on the loopback, through a way
  whose dialer takes port 443 to the stand-in (C633).
- The plants (group `egress`), each caught by hand:
  `egress-eice-refusal-shows-credential`,
  `egress-eice-credential-unchecked`, `egress-iap-refusal-untyped`,
  `egress-iap-refusal-shows-token`. The fuzz target `iap_message`.
- The trial adoption/podssh/pod-egress-part3.patch (`.run`, `.commit`,
  `.needs`: after `pod-egress.patch`), on a scratch copy of podssh at
  `2ffb7cd7` with this tree, each step passed: `podssh-todo check` (the
  citations of the moved files name PodUtils/podcrates), `check-repo.py`,
  clippy and the tests of podssh-ws (all features: 133 unit tests and each
  test target), clippy of podssh-cli, the CLI's unit tests `ssh::cloud`
  and `cp::link` (29), `iap_cli` (6) and `eice_cli` (5) through the
  stand-in proxy, rustfmt, the two consumer checks.

What podssh must do for part 3: take adoption/podssh/pod-egress-part3.patch
with the tag that carries it (the patch names `v0.52.0`).

Left (part 2): `vless/`, `vmess/`, `trojan/` and `shadowsocks/` (with
podssh's `vless` interop), by the procedure of `docs/design.md`, section
8, onto the shared parts of part 1; its trial in podssh; then the entry is
done.

2026-11-15, done: podssh took the crate. Part 1 at `3f6a9fe` with `v0.51.0` (PodUtils/podssh#260), parts 2 and 3 at `94ee6ac` with `v0.52.0` (PodUtils/podssh#263): each step of the three `.run` files passed there, and `cargo test --workspace` of podssh passed (3837 tests). `crates/pod-egress/SOURCES` has the `taken` lines; the trials left `adoption/podssh/`. The tag `v0.52.0` (`7998b72`, ci 43711409358, adoption 43711411992) carries the whole crate.

# T-036: `pod-relay-serve`: the relay role and its mailbox

**Source:** `docs/design.md`, section 4 (M4).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** L
**Status:** partial

## Problem

podssh serves the relay contract itself (the relay role), with a mailbox
server.

## Premise

- Read: `PodUtils/podssh:crates/podssh-relay/src/serve/` (13,192 with
  `serve/mailbox/`); `serve/` is the most changed module of podssh (100
  file changes in 50 commits).

- PodUtils/podnet#604 (COORD-098, ask 1): the relay of the pool held the
  socket of a node for minutes after a reset, and answered `409` to each
  new connect of the node; the role must drop the socket of a node at once
  after a reset or a failed write, and say why a node does not open (a
  second run of podnet failed at the relay with 1013, a node open timeout,
  at 18:15 UTC). The import takes the fix, or makes it (T-805 is the node's
  side).
- A fix of the relay role to take at the import (PodUtils/podssh#296,
  podssh T-801, podssh `d8e54f0`): a failed write to a node lets its name
  go at once, and a node socket silent for three pings of 10 s is let go
  in 30 to 40 s, under `pod-relay`'s `lost_hold` of 60 s; the line
  `reverse node lost: WHY`; the test
  `PodUtils/podssh:crates/podssh-relay/tests/relay_serve_lost.rs` (a real RST on the
  loopback). The import reads podssh at `d8e54f0` or later.
- Two ideas of the dig study that podssh took into the role
  (PodUtils/podssh#299, answer to COORD-127): an upgrade with a missing or
  wrong token counts against its address in the brake (podssh T-806,
  `2c4df79`), and `podssh relay serve --proxy-protocol RANGES` reads the
  PROXY header (v1, v2) of the owner's balancer for the brake, the slots and
  the log, tested on haproxy 2.8.30's own bytes (podssh T-807, `2c6323e`).
  The import reads podssh at `2c6323e` or later. The two speeds of the role
  are the multi-thread runtime's placement of tasks, not the role
  (`PodUtils/podssh:crates/podssh-relay/tests/relay_serve_rate.rs`): podssh keeps
  the runtime.

## Approach

The study, then the procedure of `docs/design.md`, section 8. podssh's tests
that run the role and that `pod-relay` left (T-025) come with it:
`tests/session_relay_resume.rs`, `relay_serve_*.rs`, `reverse_carrier.rs`,
`reverse_restart.rs`, `http_road.rs`, `pair_code.rs` with its
`mailbox_harness/` (the pairing by code at the role's mailbox; `pod-relay`
runs the same tests at `pod-wormhole`'s stand-in), and the plants
`t173-resume-to-the-shared-name`, `t255-backoff-back` and
`t326-cleartext-first`, which the trial of `pod-relay` removes from podssh,
as their patches change code of `pod-relay`. The role gives `pod-relay`'s
`reverse::wire::Door` for its carrier (podssh's trial implements it for
its `serve::reverse::carrier::Door`). The live run of the drops through the
role on a runner (podssh's `reverse-drops.yml` with `relay: role`, which
the trial removes) comes with it.

## Prove

```sh
cargo test -p pod-relay-serve
sh scripts/agent/check.sh
```

## Start condition

T-026 and T-030 are done.

## Correction

2026-12-08, the ruling "Relays" (GitHub #312, `docs/decisions.md`; calls C1681 to C1687). podcrates owns the relay role and the middleware daemon. The priority
is P1. The pure state of the ssh contract (pairs, mailbox table, brake,
slots) goes into `pod-relay-core` (T-3100, call C1681), so that a Worker
runs it; this crate keeps the I/O. The source is podssh's `main` at the
commit of the hand-over (T-3114, call C1686), with the work in flight;
podssh's `serve/` imports `podssh_ws`, so the import ports it to `pod-ws`.
The tokens are T-3100's, not the role's key of each run. The daemon of a
middleware is T-3106; its DERP road is T-3107, its iroh road T-3109, its
STUN T-3108. The Start condition holds for `behind` (the quick tunnel of
`pod-cloudflare`) alone: the other parts start without T-030.

Source of the move, answered by podssh (PodUtils/podssh#405): the
commits `a6343493` and `f88aedc9` (the test-only `6ae2524d` goes with
them). The fixes after them, each to port:

- `8030ab69` (PodUtils/podssh@T-1136): a forward token in `?token=`; the header
  wins. One reader serves the forward road, the resumable layer, the
  brake's strike, the cover's gate and the usage meter. The cleartext road
  keeps its header check of a token of one session.
- `1b257772` (PodUtils/podssh@T-1137): over HTTP/2 each request but the HTTP road's
  and the probes' gets a whole answer; the path form `/t/<token>/...` (a
  broken encoding is 400); the token, the target, its policy and its route
  come before the 426 of the upgrade; digits and dots that are no IPv4
  address of four parts are a bad target (400); `?family=6` of an IPv4
  address on a host with no IPv6 route gets 502; `/relays.json` has `auth`;
  a refused DERP key is said once in ten minutes with the count between;
  a client frame past 262144 bytes gets `1009 frame larger than 262144
  bytes` (T-3300 is the `pod-ws` side).
- `b5355506` (PodUtils/podssh@T-1138): `TCP_NODELAY` on each socket that the role
  accepts and on each target that it dials.
- `d5721294` (PodUtils/podssh@T-1139): the 200 of an extended CONNECT that carries
  `Sec-WebSocket-Key` carries its `Sec-WebSocket-Accept` (undici before
  8.12.0 checks it over HTTP/2), and a client that does not end its side
  within 2 s of the END_STREAM of the role gets RST_STREAM(NO_ERROR).
- `f97f1eb3` (PodUtils/podssh@T-1140): a bad target by its form is 400 before any
  resolver, with the words of the default relay (an address not public and
  in no range of the owner's, a name of an internal suffix where no range
  is listed, port 25); what a resolver found keeps one 403; a plain GET of
  `/connect/` asks no resolver (426); `[v6]:PORT` and `HOST:PORT` in one
  segment; `GET /v1/mint` is 405; `POST /v1/pair` with `{}` or nothing
  where anyone mints; a `close {id}` of a node comes back to it.
- `4bef762a` (PodUtils/podssh@T-1142): the release profile (T-3302).

What the port keeps, measured by podssh:

1. Tokens. A verifier takes 5 minutes past 72 h (`SKEW_MS`) and reads the
   hex MAC in either case; T-2992 is done. `/v1/mint` mints `iroh` at a
   name with the label `iroh` only where the role holds an `iroh` secret.
2. The DERP feed rules of `f88aedc9` (T-3107): an empty 200 is the list
   (deny each node, a warning); a 304 to the ETag keeps the copy fresh; a
   503 or another answer keeps the copy; `Retry-After` delays the next
   ask; `/health` names `derp_list` (state, keys, age). The mtime of the
   copy is the time of the last good answer (a 304 sets it); the 30 days
   count from it. The role fails closed until the first answer and reads
   the bearer again for each ask.
3. `podrelay print-unit` keeps each secret file as a credential, and a
   secret flag (`--token-secret`, `--derp-keys-token`) is not in
   `ExecStart` (`pod-unit` refuses it). T-3301 is the path of a credential.
4. The role reads `$CREDENTIALS_DIRECTORY/<name>` where no flag and no
   variable names a secret.
5. The test bed (a Go program with Tailscale's `derphttp` and `stun`
   packages and fixed node keys, n0's `ClientBuilder::auth_token`,
   iroh-relay's `QuicClient`, a stub of the allowlist, and the unit run by
   the host's systemd on the real ports) is T-3111.

2026-12-08, the phase plan (call C1766). Source: podssh `main` at
`3a7306b9`. Five fixes after `4bef762a` touch the role and are ported in
their phase: `f0a968fb` (PodUtils/podssh@T-1143: a refused h2 upgrade reset for undici
8.9, IPv6 literals and `0x` hosts 400, the pair's 413, iroh's drop counts
in `/health`), `3156670c` (PodUtils/podssh@T-1145: the documents of DERP's and iroh's
names, `--fallback ROAD=URL`), `31d76a94` (PodUtils/podssh@T-1146: the absolute form of a
request-target), `78629a0a` (PodUtils/podssh@T-1147: DERP's probes keep their
connection), `3a7306b9` (PodUtils/podssh@T-1148: port 80's `/generate_204` keeps its
connection). The modules, with their lines at `3a7306b9`
(`PodUtils/podssh:crates/podssh-relay/src/serve/`, then `PodUtils/podssh:crates/podssh-cli/src/`):

| Phase | Into | Modules (lines) |
| --- | --- | --- |
| 1, T-3365 | `pod_relay_core::ssh` | `surface.rs` (324), `brake.rs` (259) with `brake_tests.rs` (230), `slots.rs` (183), `ranges.rs` (163), `policy.rs` (412, the pure part) with `policy_ranges_tests.rs` (73), `forward_asked.rs` (76) with `forward_tests.rs` (62), `absolute.rs` (71), the path form of `routes.rs` (401), `token_of` of `mod.rs` (452), the `serves` of each road |
| 2, T-3367 | `pod_relay_core::ssh` | `mailbox/table.rs` (352) with its tests (144), `reverse/pairs.rs` (496) with its tests (397), `reverse/spares.rs` (346), `reverse/outbox.rs` (307), `reverse/halt.rs` (239), `reverse/legs.rs` (219), `reverse/lost.rs` (54), `reverse/share.rs` (76), `reverse/draw.rs` (45), `reverse/stop.rs` (75), `reverse/proto.rs` (62), `tokens.rs` (302, `once1` and `c1`; the forward token is `token`) with its tests (166), `usage.rs` (434), `usage_keyed.rs` (85), `said.rs` (151), `proxy_header.rs` (185), `sni.rs` (200), `ipv6.rs` (237, the parse of the route table), `spec_doc.rs` (363) and `spec_doc_roads.rs` (204) against `pod_relay_core::docs`, the server half of `http_road/sessions.rs` (443) |
| 3, T-3368 | `pod-relay-serve` | `listener.rs` (133), `sockets.rs` (86, `TCP_NODELAY`), `routes.rs` (the router, `kept_probe`), `mod.rs` (`Config`, the answers), `forward.rs` (464), `cleartext.rs` (130), `layer.rs` (419), `egress.rs` (208), the I/O of `policy.rs` and `ipv6.rs`, `http_road/` (1,577), `http2/` (630, with `d5721294` and `f0a968fb`), `docs.rs` (408), `probe.rs` (421), `minting.rs` (89), `cover.rs` (358), `behind.rs` (124), `published.rs` (204), `control.rs` (236), `keys.rs` (426) and `keys/list.rs` (249) |
| 4, T-3369 | `pod-relay-serve` | `reverse/mod.rs` (446), `reverse/node.rs` (433), `reverse/operator.rs` (271), `reverse/carrier.rs` (260), `reverse/publish.rs` (174), `reverse/member_leg.rs` (84), `mailbox/mod.rs` (133), `leg.rs` (84), `meet.rs` (141), `meet_iroh.rs` (368), `meet_iroh_urls.rs` (159), `derp.rs` (301) and `derp_hub.rs` (325) over `pod-derp`'s server, `quic.rs` (108), `qad.rs` (55), `stun.rs` (104), `sshd.rs` (171) |
| 5, T-3370 | `podrelay` (feature `cli`) | `relay_serve.rs` (485) and `relay_serve/` (3,842: args, certs, cover, derp, derp_keys, egress, fallback, files, keys_url, limits, list, mint, plain, publish, quic, quota, resumes, roads, secrets, sshd, stopped, udp, unit); the tests `relay_serve_*.rs` (21 files), `http_road*.rs`, `relay_meet*.rs`, `reverse_carrier.rs`, `reverse_restart.rs`, `session_relay_resume.rs`, `pair_code.rs`; the plants `t173-resume-to-the-shared-name`, `t255-backoff-back`, `t326-cleartext-first` |

Each phase ports `podssh_ws` to `pod-ws`, records its files in the
`SOURCES` of its crate, and runs the tests of its files. T-3018 (the
takeover of a held slot) and T-2048, T-2049 (the state file, the renewal)
go on the pure state of phase 2. T-3366 is the kept connection of the
probes in the daemon of T-3106.

# T-037: `pod-iroh`: the iroh road

**Source:** `docs/design.md`, section 4 (M4).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh carries sessions over QUIC between keys with iroh, through a relay
when UDP is refused.

## Premise

- Read: `PodUtils/podssh:crates/podssh-iroh` (3,640); iroh 1.4 with
  `tls-aws-lc-rs`; the patched iroh-relay of `PodUtils/podssh:vendor/iroh-relay`.
- aws-lc-sys is not proven on i686, arm, loongarch64 and powerpc64le musl
  (`docs/design.md`, section 7).
- Read (2026-11-16, podssh at `0370b0b`): the crate podssh-iroh is 5,854
  lines with its tests. It takes from `podssh-relay` the session of the
  layer (`session::{client, keep::Keeper, Settings, resume, race, record,
  budget}`: `pod-session` here), `derp` (`pod-derp`), `identity`
  (`pod-identity`) and parts of `pinggy` (`Pin::of_spki`, which is
  `pod_tls::mutual::Pin` here; `Address::parse`, `urls::is_name`, which
  podcrates does not have); from `podssh-ws` the dial, the TLS, the names
  and the resolver (`pod-proxy`, `pod-tls`, `pod-ws`, `pod-dns`).
- Read: podssh builds iroh 1.4.1 with its own copy of `iroh-relay` 1.4.1
  (its directory vendor/iroh-relay, `[patch.crates-io]` of its root `Cargo.toml`): a
  patch that dials a relay through a `socks5://` or `socks5h://` proxy, which
  iroh-relay does not do; `tests/proxy_env.rs` of the crate proves it. Here
  the fork goes to vendor/iroh-relay with its own licence, and the
  `[patch.crates-io]` of the root applies to the whole workspace.
- Read (`cargo info iroh@1.4.1`): iroh has the feature `tls-ring` (`noq/ring`,
  `iroh-relay/tls-ring`, `iroh-dns/tls-ring`; in its default features) beside
  `tls-aws-lc-rs`: the crate takes `tls-ring`, so no aws-lc is in its tree
  and the question of aws-lc-sys on the four targets above does not come up.
- Read: the pinggy client stays in podssh (its `podssh-relay`, 1,223 lines;
  no entry of podcrates takes it). The crate uses it only in the pkarr
  record of a node (`pkarr_record.rs`: a road at Pinggy as `NAME#PIN`, and
  `urls::is_name`): the adaptation either keeps the road of the record as
  its text, which podssh's glue reads with its own pinggy, or moves that
  small parse with the crate; a call decides it.

## Approach

The study (the static link on each target, ring where iroh allows it),
then the procedure of `docs/design.md`, section 8, with the fork in
vendor/.

## Prove

```sh
cargo test -p pod-iroh
sh scripts/agent/check.sh
```

## Start condition

T-031 is done.

## Done

2026-11-16, the commits from the import (`0c47ad6`) to `94c7975`. The
import: the crate podssh-iroh of podssh at `0370b0b` whole, and podssh's
copy of iroh-relay 1.4.1 with its patch (`vendor/iroh-relay`,
`vendor/patches/iroh-relay`; `SOURCES`); its edition was 2024 already. The
adaptation (`9b81c39`, call C767): iroh builds with `tls-ring` (`cargo tree
-i aws-lc-sys` finds none in the workspace); the fork comes in by
`[patch.crates-io]` of the root, and `exclude` keeps it out of the
workspace. The endpoint takes the caller's `pod_tls::Context` (its
provider, with `presets::Empty`), its resolver (`resolve::Chain` over a
`pod_core::Resolve`) and its `pod_proxy::ProxyChoice` for the relay's dial;
pkarr, `/ping` and the question of the version go through the caller's
`pod_ws::Way`. The crate reads no variable: the `from_environment`
functions and `pkarr::choose` are gone, the names of the variables stay as
constants, and the words of what a user does after a refused version are a
parameter. podssh's parts are `pod-session`, `pod-identity`, `pod-derp` and
`pod-opentunnel`; the Pinggy address of a record is checked for its form by
`pod_iroh::pinggy`, in podssh's wire form. `_podssh` and the ALPNs
`podssh/1`, `podssh/2` stay. podssh's ids in the comments are
`PodUtils/podssh@T-NNN`. Tests: 69, each with its name of the source (36
unit tests and 33 in `tests/`), pass with `cargo test -p pod-iroh
--all-features`; `tests/proxy_env.rs` reads an environment of its own, and
sets no variable of the process. The static probe (`be1af67`,
`examples/static-probe/src/iroh.rs`) parses iroh's ticket and signs and
reads a record; its musl binary built with zig passes `check-static.sh`,
and makes an endpoint with the pure-Rust provider of `pod-tls`.
`cargo deny` (advisories, licenses, bans, sources; licenses and sources
with all features) passes with no change of `deny.toml`. The README
(`f6cd810`) has the API, the settings, the parity list, the adoption map
and the fork. `sh scripts/agent/check.sh notest`: fmt, clippy, lint,
record, size, paths and static pass; doc passes after `125c5c0`, which
repairs a link of `pod-tor` to its private module. The adoption trial of
podssh is the main session's.

2026-11-16: `ci.yml` run 43925109993 at `c5fa726` failed the step "The
probe is static" on `aarch64-apple-darwin` and `x86_64-apple-darwin`: the
probe names `Foundation.framework`, which iroh links on macOS and which
`check-static.sh` did not list. Foundation is a framework of the system;
the check takes it (call C768).

# T-038: `pod-tor`: the Tor road through arti

**Source:** `docs/design.md`, section 4 (M4).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh carries a stream through Tor with arti.

## Premise

- Read: `PodUtils/podssh:crates/podssh-tor` (938); arti with a bundled
  SQLite (C).

## Approach

The study (SQLite static on each target), then the procedure of
`docs/design.md`, section 8.

## Prove

```sh
cargo test -p pod-tor
sh scripts/agent/check.sh
```

## Start condition

T-035 is done.

## Done

2026-11-16, the commits from the import (`63204a7`) to the trial. The
study: podssh builds arti 0.48 with `static-sqlite`, so SQLite's C is
built in; the static probe (`examples/static-probe/src/tor.rs`) links
arti and its SQLite for x86_64 musl with zig, and its binary passes
`check-static.sh` (34.8 MB); CI builds it on each target. The import:
the crate podssh-tor of podssh at `0370b0b` whole, and `scripts/tor-net.sh`
(`SOURCES`); its edition was 2024 already. The adaptation: the way out is
a `pod_ws::Way` (the relays through its `pod_core::Dial`, the transports
through `pod_egress::pt::Reach`, meek_lite and WebTunnel of `pod-egress`),
the trust is `pod_tls::Trust`; a stream of a dial is wrapped in
`sync_wrapper::SyncWrapper`, as Arti asks for a `Sync` stream; podssh's
ids in the comments are `PodUtils/podssh@T-NNN`; the variables of the
tests are `POD_TEST_TOR_NETWORK`, `POD_TEST_TOR_BRIDGES` and
`POD_TEST_TOR_ONION_LIVE`. `deny.toml` takes the crates of arti that it
needs, each named, and ignores two advisories that only `pod-tor` brings
(call C766). Tests: 11 unit tests, `tests/proxied_tcp.rs` (3),
`tests/transports.rs` (4: Arti's own client of a transport against the
sentinels), and `tests/private_network.rs` and `tests/onion_service.rs`,
which say that no network is there and pass here; `tor.yml` (new) starts
chutney's private network on the runner and runs them, and runs the live
onion service by hand (rows L55, L56 of `docs/live-calls.md`). The
README has the API, the settings, the parity list and the adoption map.
The trial adoption/podssh/pod-tor.patch (removed at the take of podssh, PodUtils/podssh#289): the crate podssh-tor leaves
podssh, podssh-cli takes `pod-tor` with its feature `tor` and gives it
`podssh_ws::client::way`; its build, clippy, library tests and
`tor_private` pass here. Release notes: `pod-tor` (new): the road through
Tor with Arti, each first hop and each transport of a bridge through the
caller's way out, and an onion service.

2026-11-16: `ci.yml` run 43914083793 at `3c2bcd5` failed in the step "Docs"
of the job `lint`: the module document of `pod-tor` linked the private
module `socks` (`rustdoc::private-intra-doc-links`); the checks of this
entry ran `cargo doc` before the crate existed. The document names the
file now (`125c5c0`), and `cargo doc` with `-D warnings` runs in the checks
before each push.

# T-039: `pod-ts`: a Tailscale node in the process

**Source:** `docs/design.md`, section 4 (M4); `docs/decisions.md`, call
C12.
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** L
**Status:** open

## Problem

podssh runs a tailnet node in its process on a fork of tailscale-rs with
29 patches (DERP over WebSocket, proxies, reconnect).

## Premise

- Read: `PodUtils/podssh:crates/podssh-ts` (895);
  `PodUtils/podssh:vendor/tailscale-rs` (70,135 lines, 40 manifests) and
  its patches; `tailscale` 0.6.1 on crates.io; the headscale harness of
  podssh.

## Approach

The study (the fork against upstream, the static link, aws-lc on each
target), then the procedure of `docs/design.md`, section 8, with the fork
in vendor/.

## Prove

```sh
cargo test -p pod-ts
sh scripts/agent/check.sh
```

## Start condition

T-014 is done.

# T-086: Import `pod-gsr` and `hackerschoice-gsr.toml` (GitHub #24)

**Source:** GitHub #24
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

Issue #24: no crate on `main` speaks the GSRN relay of gsocket. A
measured prototype exists outside the tree. The issue asks for the crate
`pod-gsr` (modules `identity`, `settings`, `wire`, `session`, `srp`,
`stream`) and the data file hackerschoice-gsr.toml of `pod-services` (12
facts with sources). The upstream protocol source is
`hackerschoice/gsocket` (C). Changes first: a shard count above 26 is
`Class::Config`; a fuzz target `gsr_message` for `wire::Reader`; the TLS
1.2 version cap on the OpenSSL that SRP needs. A static OpenSSL for SRP
is allowed by call C11 when the static probe proves it (the issue
reports 5,830,416 bytes and no `NEEDED`); no new ruling is needed.
The name `pod-gsr` is not in `docs/design.md`, section 4. It needs a
row there and a reservation on crates.io (T-043). Issues #23 and #24 name
two commits of `hackerschoice/gsocket`; the import takes the commit that
holds the four files.

## Premise

- Read: no clone of podssh, podnet, podvm or podcrates holds the
  prototype, and code search of PodUtils gives 0 hits. The prototype is
  in a place that no session here can read.
- Not measured: the prototype, its size, its tests.

## Approach

Import the crate and the data file by the procedure of `docs/design.md`.
Add the `pod-gsr` row to section 4 (M4, beside `pod-piping`) and reserve
the name. Add the fuzz target. Add the crate to the static probe. T-087
and T-088 follow.

## Prove

```sh
cargo test -p pod-gsr --all-features
cargo test -p pod-services
python3 -I scripts/check-crates-io-names.py
sh scripts/check-static.sh
cargo todo check
```

## Start condition

The owner deferred this entry on 2026-11-09 (`docs/decisions.md`). It
starts when the owner gives the source of the prototype (a branch, a gist
or a patch on issue #24) and the commit of `hackerschoice/gsocket`
(`ad546b2e` in #23, `5950647f` in #24). T-085 must be done before the
import.

The owner attached the prototype to #24 on 2026-11-09 (`pod-gsr.zip`). A
session cannot read an attachment of an issue (GitHub answers 403 with no
signed-in session): the import needs a copy that a session can fetch (a
gist, a release asset or a commit).

The condition is met: on 2026-11-09 the owner gave `pod-gsr.zip` to the
session of the import, and the ruling "Priority" of 2026-11-09 puts
`pod-gsr` in the work order now.

## Correction

2026-11-09: the prototype is `pod-gsr` 0.3.0 (`pod-gsr.zip`: 8 source
files, 3 test files, its data file and a `build.rs`; 2,310 lines with the
documents). Its data file names `hackerschoice/gsocket` at `5950647f`
(the head of `master` on 2026-10-19). `include/gsocket/gsocket.h`,
`lib/gsocket-engine.c`, `lib/gsocket-ssl.c` and `lib/gsocket-util.c` have
the same blobs at `5950647f` and at `ad546b2e` (the tag `v1.4.43`), read
in a clone. The import takes `5950647f`.

## Done

2026-11-09, `79116e3`. `crates/pod-gsr` from the prototype (`identity`,
`settings`, `wire`, `session`, `srp`, `stream`; each test with its name),
and `crates/pod-services/services/hackerschoice-gsr.toml` (14 facts and the
endpoint `default`, each with its source; watches of four files of gsocket
and of `thc.org`). The three changes of #24: a shard count outside 1 to 26
is `Class::Config` (and the letter holds to `a` to `z`); the fuzz target
`gsr_message` with seeds and the plant `gsr-reader-forgets-bytes`; both
sides cap TLS 1.2 on OpenSSL 3.6.3, and a cap on the server alone and no
cap pair too (call C34). `SOURCES` names `hackerschoice/gsocket` at
`5950647f`; the README names the prototype as the source.

- `cargo test -p pod-gsr --all-features`: 25 unit, 4 loopback, 7 over
  `AF_UNIX`, 1 live ignored.
- `cargo test -p pod-services --all-features`: 42 passed.
- `cargo test --workspace --all-features`: 1012 passed, 13 ignored.
- `cargo check -p pod-gsr --no-default-features`: no tokio in the tree.
- `cargo test --manifest-path fuzz/Cargo.toml --lib`: 2 passed;
  `sh scripts/plant-each.sh gsr-reader-forgets-bytes`: caught.
- `python3 -I scripts/check-sources.py pod-gsr`: 4 files, 0 changes.
- `python3 -I scripts/check-crates-io-names.py`: `pod-gsr` is on
  crates.io (the one fault is `pod-unit`, T-102).
- `cargo zigbuild --release -p static-probe` and `sh scripts/check-static.sh`
  for `x86_64`, `aarch64`, `armv7`, `arm`, `riscv64gc`, `i686`,
  `loongarch64` and `powerpc64le` musl: static (x86_64: 7,177,568 bytes,
  `pod-gsr: o.gs.thc.org, OpenSSL 3.6.3`). i686 needed
  `__atomic_is_lock_free` (`crates/pod-gsr/src/atomic.rs`). macOS and
  Windows: CI (`scripts/openssl-perl.sh` gives Windows a perl for the
  Configure of OpenSSL).

# T-087: `pod_gsr::Stream` records how it ended (GitHub #25)

**Source:** GitHub #25
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Issue #25: `Stream` maps `UnexpectedEof`, reason 294 and `ZERO_RETURN` to
a clean end (the file stream.rs of the prototype). A cut in a
record looks like a completed transfer. The issue measured no data-loss
case.

## Premise

- Read: the issue text only. The crate is not in the tree (T-086).
- Not measured: any behaviour of `Stream`.

## Approach

An enum `End { Clean, Cut }`, an accessor `Stream::end()`, and `is_end`
split into `is_clean` and `is_cut`. `AsyncRead` keeps its results.

## Prove

```sh
cargo test -p pod-gsr --test loopback the_end_of_the_peer_ends_the_stream
cargo test -p pod-gsr --test loopback
```

Two new tests: `End::Cut` after a drop, `End::Clean` after
`poll_shutdown`.

## Start condition

T-086 is done.

## Done

2026-11-09, `509e59d`. `pod_gsr::End { Clean, Cut }` and `Stream::end()`;
OpenSSL's shutdown state (`SSL_RECEIVED_SHUTDOWN`) decides the record, and
`is_end` is split into `is_clean` and `is_cut`. `AsyncRead` gives the same
results. `poll_shutdown` sends the close_notify at once and holds the
transport open until the peer's end was read (call C35): with the shutdown
of the prototype, two peers of this crate could only end with a cut.

- `cargo test -p pod-gsr --test loopback`: 6 passed (the new
  `a_drop_of_the_peer_ends_the_stream_as_a_cut` and
  `a_shutdown_of_the_peer_ends_the_stream_as_clean`;
  `the_end_of_the_peer_ends_the_stream` passes unchanged).
- `cargo test -p pod-gsr --test unix_loopback`: 9 passed, with the same
  two tests.
- 30 runs of both test files: no failure.
- The clean test on the shutdown of the prototype: fails at its time
  limit of 10 s (the listener gets no end).

# T-088: `pod-gsr`: the synchronous face (GitHub #26)

**Source:** GitHub #26
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Issue #26: `open` is async only (`tokio::time::Instant`). A consumer with
no tokio runtime cannot use the crate. The pattern exists in
`crates/pod-proxy/src/blocking.rs`. The `End` accessor is shared with
T-087.

## Premise

- Read: the issue text and `crates/pod-proxy/src/blocking.rs`. The crate
  is not in the tree (T-086).
- Not measured: the size of the core with no tokio.

## Approach

A feature `blocking` over a private current-thread runtime, as in
`pod-proxy`. The core builds with no tokio. A call inside a runtime fails
with `Class::Usage`. The static probe calls it.

## Prove

```sh
cargo test -p pod-gsr --features blocking
cargo check -p pod-gsr --no-default-features
cargo check -p pod-gsr --no-default-features --features blocking
```

## Start condition

T-086 is done.

## Done

2026-11-09, `cd8d049`. `pod_gsr::blocking::{open, Stream}` (feature
`blocking`) on a private current-thread runtime with the background
shutdown of `pod_proxy::blocking`; the deadline is a `std::time::Instant`;
`Stream` is `Read` and `Write` with `end()`, `peer_finished()`,
`shutdown()` and `set_timeout()`. A call inside a tokio task is
`Class::Usage`; a read or a write there is `io::ErrorKind::Unsupported`.
With `blocking` and no `async`, `open` and `Stream` are not public. The
static probe calls `blocking::open`.

- `cargo test -p pod-gsr --features blocking`: 25 unit, 6 loopback, 9
  over `AF_UNIX`, 5 blocking, 1 live ignored; 30 runs of
  `tests/blocking.rs` with no failure.
- `cargo check -p pod-gsr --no-default-features`: no warning, no tokio in
  `cargo tree -e normal`.
- `cargo check -p pod-gsr --no-default-features --features blocking`: no
  warning; clippy of the same: no warning.
- `sh scripts/agent/check.sh`: each step 0; the workspace 1045 passed, 13
  ignored; the static probe of x86_64 musl with the blocking face:
  7,354,736 bytes, static.

# T-117: `pod-egress`: the Access TCP client as a local listener (GitHub #35)

**Source:** GitHub #35 (A-N-07, A-C-04, A-X-12)
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A-N-07 asks an Access TCP client. The Access client of podssh-ws `cloudflare.rs` goes to `pod-egress`.
podssh serves the operator command on Windows and macOS (ruling of 2026-11-09).

## Premise

- Read: the asks and `docs/design.md`, section 4.
- Not measured: the listener.

## Approach

A local listener API with a service token from a file. Exit classes 77 and 78. The command line stays in
podssh.

## Prove

```sh
cargo test -p pod-egress --all-features
```

## Start condition

T-035 is done.

## Done

2026-12-04, commit of this entry on the branch `w-access`. `pod_egress::cloudflare` (feature `cloudflare`) has the
local listener of `cloudflared access tcp`: `Tunnel::new(host, access, way, trust, at)` checks the host and each
credential before any dial (`Config`, exit 78); `serve(listener, tunnel)` opens one WebSocket session for each
accepted connection and returns only the failure that ends it: a refusal of Access (401, 403 or a redirect to its
login page) is `Refused`, exit 77 (`failure(host, e)`); another failure closes the one local connection. The
service token comes from two files: `Access::service_token_files(id, secret)` (`pod_core::files::read_secret`,
8 KiB at most, one value; each refusal `Config`, exit 78, with the path and never the value). The stand-in
`pod_egress::standin::access` (features `standin` and `cloudflare`) is the edge and the origin with a policy of
one service token; it takes the pump of the wstunnel stand-in. Calls C1630 and C1631. Tests: `tests/cloudflare_listen.rs`
(two local connections at once with the token of the files, the end with exit 77 by 403 and by the login page, a far
end that does not answer, the files that cannot be used), unit tests of `cloudflare::listen`. Plants
`egress-access-refusal-keeps-listening`, `egress-access-any-failure-ends-listening`,
`egress-access-token-file-unchecked`. Not verified: a live Access application; the Windows ACL check of the files
runs in CI only. Hand-off line for podssh (draft): "pod-egress: `cloudflare::Tunnel` and `cloudflare::serve` are the
listener of the Access TCP client, with `Access::service_token_files`; the command binds the local port, gives its
`Way` and `Trust`, and exits with `failure.class.exit_code()` (77 or 78)."

# T-129: `pod-gsr`: the tests over `AF_UNIX` do not build on Windows

**Source:** the nightly run 42676423140 at `9414191` (jobs `test (windows-2025)` and `test (windows-11-arm)`).
**Category:** defect
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`cargo test --workspace --all-features` failed on Windows with exit code
101. The test targets `unix_loopback` and `blocking` of `pod-gsr` use
`tokio::net::UnixListener` and `UnixStream`, which tokio does not have on
Windows (`error[E0432]: unresolved imports`). The LNK4099 messages of the
vendored OpenSSL are warnings and do not fail the build.

## Premise

- Read: the log of job 129358892561. The only error is the E0432 of
  `unix_loopback`.

## Approach

Both test files get `#![cfg(unix)]`. `tests/loopback.rs` (TCP) and the
unit tests still run on Windows.

## Prove

```sh
cargo test -p pod-gsr --all-features
```

## Done

2026-11-09. The two files carry `#![cfg(unix)]`. The nightly dispatched
after the landing is the proof for the Windows jobs.

2026-11-09, second pass. The Windows jobs then failed in the unit test
`a_shard_count_that_no_letter_names_is_a_configuration_failure`: Windows
checks out the data file with CRLF, and the test searches it for LF. The
test now replaces CRLF with LF, and `.gitattributes` sets `eol=lf` for
each text file. The nightly dispatched after the landing is the proof.

# T-131: `pod-gsr`: the handshake tests crash on Windows ARM64

**Source:** the nightly run 42685319279 at `ceb5a74` (job `test (windows-11-arm)`).
**Category:** defect
**Milestone:** M4
**Priority:** P1
**Effort:** M
**Status:** partial

## Problem

`cargo test -p pod-gsr --test loopback` ends with `0xc0000005,
STATUS_ACCESS_VIOLATION` on `aarch64-pc-windows-msvc`, after the test
`a_connector_with_no_listener_is_unavailable` passed. The 25 unit tests, and
each test on `x86_64-pc-windows-msvc`, pass. The tests that crash are those
that run a TLS handshake with SRP in the vendored OpenSSL. The runner has no
NASM, so `openssl-src` builds OpenSSL with `no-asm` there.

## Premise

- Read: the log of job 129390452858. The harness hides the output of the
  crashed test; the name of the test is not known.
- Not measured: which test and which call crash.

## Approach

`nightly.yml` runs `pod-gsr` alone on Windows ARM64 with `--nocapture
--test-threads=1` and `continue-on-error`, and leaves it out of the main
test step. Name the call from that output, and then fix the code or the
OpenSSL build options. Remove the exclusion with the fix.

## Prove

```sh
cargo test -p pod-gsr --all-features   # on windows-11-arm
```

## Done

2026-11-20, partial (a measurement, no fix): the step "Test pod-gsr (Windows ARM64, open defect)" of the nightly run 44696810225 at `68fbc96` (job 136155413649, runner image win11-vs2026-arm64 20261115.219) passes each test of `pod-gsr` with `--test-threads=1`: 25 unit tests and 6 of `tests/loopback.rs`, with the SRP handshake (`one_megabyte_crosses_the_relay`, `different_secrets_fail_the_handshake`). The same step in the run 43467939399 at `1335e9a` (job 132031980992, image 20261101.203, the same `openssl-src` 300.6.1+3.6.3 and Rust 1.99) ended with `STATUS_ACCESS_VIOLATION` after `a_connector_with_no_listener_is_unavailable`. The runs between them skipped the step. No change of `pod-gsr` between the two commits changes its code. One green run does not prove a fix: the crash can depend on the image of the runner or be intermittent. Next: keep the step; when it passes in three runs more, run `pod-gsr` in the main step on Windows ARM64 (with its default threads) and read the result before the exclusion goes.

# T-217: Research: the base of `pod-git`, a git server in Rust with no installed git (PodUtils/podnet#453)

**Source:** PodUtils/podnet#453 (COORD-035 of podnet; the owner's ruling of 2026-11-11 in podnet: no native git server in podnet, a crate `pod-git` of our own)
**Category:** research
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** blocked

## Problem

`podnet git serve` (smart HTTP through a quick tunnel, SSH, the relay
road) runs the host's `git upload-pack` and `git receive-pack`, and a
host of podnet can have no `git`. podnet asks for `pod-git`, a server over
byte streams with the contract and the acceptance of PodUtils/podnet#453.
No crate holds a server today: gix has none upstream (its maintainer
closed the server pull requests); grit-lib 0.5.33 (MIT) has an
`UploadPack` and a `ReceivePack` with delta compression, but it is weeks
old, has about 150 crates, and breaks its API before 0.6.

## Premise

- Read: PodUtils/podnet#453 (the contract: `upload_pack`,
  `receive_pack`, `advertise`, `rpc`, `init_bare`, `refs`, `head`,
  `is_repository`; a hook trait before the ref update; a policy value;
  no process, no shell, no environment read; protocol v0, v1 and v2 for
  upload-pack, v0 and v1 for receive-pack with their capabilities; the
  on-disk format of git; SHA-1; pure Rust, no ring or aws-lc; at most 3 MB
  in podnet's binary and 60 new packages; 64 MiB RSS for the reference
  clone and a blob of 100 MiB).
- Read (crates.io, 2026-11-11): `pod-git` is free; grit-lib 0.5.33
  (2026-11-09), gix-protocol 0.68.0 and gix-pack 0.77.0 (2026-10-22).
- Not read: the code of grit-lib's server; the server parts that gix has
  (the pack writer, the delta search); the size and the package count of
  each base in a musl binary.

## Approach

Measure each base against the contract: own code over the gix data layer
(`gix-pack`, `gix-odb`, `gix-ref`, `gix-protocol`'s pkt-line), a fork of
grit-lib's server parts, or grit-lib as a dependency. For each: the
packages and the size in a musl binary of a small server, the RSS of a
clone of a repository of about 100,000 objects, the time against `git
upload-pack`, the licence of each package, and the clone and push smoke
test with git 2.39 and the newest git. Record the choice as a call, and
amend T-218 to T-220 and the row of `docs/design.md`.

## Prove

```sh
cargo todo check
```

## Blocker

The owner, 2026-11-11 and 2026-11-12 (`docs/decisions.md`, the rulings
"pod-git" and "Renames"): the work goes to `PodUtils/podforge`, the home
of git hosts and alternatives such as Radicle behind one interface, and
it is deferred. The owner unblocks it; this entry then moves to the
record of `PodUtils/podforge`.

# T-218: `pod-git`: upload-pack (v0, v1, v2) and the pack writer (PodUtils/podnet#453)

**Source:** PodUtils/podnet#453
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** L
**Status:** blocked

## Problem

The fetch half of the contract of PodUtils/podnet#453: `upload_pack`
over a reader and a writer, protocol v0, v1 and v2 (`ls-refs`, `fetch`),
`side-band-64k`, `ofs-delta`, `multi_ack_detailed`, `no-done`, `shallow`
and `deepen` (depth, since, not), `filter` (`blob:none` at least),
`include-tag`, `thin-pack`, `allow-tip-sha1-in-want` off by default; a
pack with delta compression, as a stream.

## Premise

- Read: PodUtils/podnet#453.
- The base comes from T-217.

## Approach

On the base of T-217. Tests with the `git` client (2.39 and the newest):
clone over v0, v1 and v2, `--depth 1`, `--filter=blob:none`, an
incremental fetch; the pack of the reference repository at most 1.5 times
the size of `git upload-pack`'s; 64 MiB RSS. Fuzz targets of the
pkt-line reader and of the request parser.

## Prove

```sh
cargo test -p pod-git --all-features
```

## Blocker

The owner, 2026-11-11 and 2026-11-12 (`docs/decisions.md`, the rulings
"pod-git" and "Renames"): the work goes to `PodUtils/podforge`, the home
of git hosts and alternatives such as Radicle behind one interface, and
it is deferred. The owner unblocks it; this entry then moves to the
record of `PodUtils/podforge`.

## Start condition

T-217 is done.

# T-219: `pod-git`: receive-pack, the policy and the hook (PodUtils/podnet#453)

**Source:** PodUtils/podnet#453
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** L
**Status:** blocked

## Problem

The push half of the contract of PodUtils/podnet#453: `receive_pack`
over a reader and a writer, v0 and v1, `report-status` and
`report-status-v2`, `delete-refs`, `atomic`, `push-options`,
`side-band-64k`, `quiet`, `ofs-delta`, thin packs completed from the
repository; the index of the pack, the connectivity check, the check of
each new object (as `receive.fsckObjects`), the ref update under its
lock; a policy value (deny a non-fast-forward, a delete, the update of
the checked-out branch, an atomic push, the largest pack); a hook trait
`check(&[RefUpdate]) -> Result<(), Refusal>` whose text reaches the
client.

## Premise

- Read: PodUtils/podnet#453.
- The base comes from T-217.

## Approach

Tests with the `git` client: a new branch, a fast-forward, a
non-fast-forward refused and allowed, a delete refused and allowed, an
atomic push of two refs where one fails, push options to the hook, a thin
pack, the text of a refusal printed by the client, `git fsck --strict`
after each push, pushes at the same time with no corrupt ref, a blob of
100 MiB under 64 MiB RSS. A fuzz target of the pack and index reader.

## Prove

```sh
cargo test -p pod-git --all-features
```

## Blocker

The owner, 2026-11-11 and 2026-11-12 (`docs/decisions.md`, the rulings
"pod-git" and "Renames"): the work goes to `PodUtils/podforge`, the home
of git hosts and alternatives such as Radicle behind one interface, and
it is deferred. The owner unblocks it; this entry then moves to the
record of `PodUtils/podforge`.

## Start condition

T-218 is done.

# T-220: `pod-git`: stateless smart HTTP, the repository calls, the budgets and podnet's trial (PodUtils/podnet#453)

**Source:** PodUtils/podnet#453
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** blocked

## Problem

The rest of the contract of PodUtils/podnet#453: `advertise(service,
version)` and `rpc(service, version, body, writer)` for stateless smart
HTTP (the caller gives the gzip and the chunks), `init_bare`, `refs`,
`head`, `is_repository`; the acceptance: a repository that `git` wrote
serves through `pod-git` and the reverse; the reference repository
(about 100,000 objects, pinned) in at most 2 times the time of `git
upload-pack`; at most 3 MB and 60 packages in a musl binary; the trial of
podnet (a patch `pod-git.patch` of `adoption/podnet/`: a backend trait in front of
`PodUtils/podnet:crates/podnet-serve/src/git*`, `git serve --git-backend git|native|auto`).

## Premise

- Read: PodUtils/podnet#453.

## Approach

The HTTP calls over the halves of T-218 and T-219; a test of each with
the `git` client over a loopback HTTP server of the test; the budgets as
a check of CI on a musl build of a small binary; the patch of podnet and
its live steps ("Git over HTTPS through a quick tunnel", "Git over SSH
through the reverse relay") with `--git-backend native`.

## Prove

```sh
cargo test -p pod-git --all-features
```

## Blocker

The owner, 2026-11-11 and 2026-11-12 (`docs/decisions.md`, the rulings
"pod-git" and "Renames"): the work goes to `PodUtils/podforge`, the home
of git hosts and alternatives such as Radicle behind one interface, and
it is deferred. The owner unblocks it; this entry then moves to the
record of `PodUtils/podforge`.

## Start condition

T-219 is done.

# T-302: `pod-egress`: the accept side of the SIP004 (Shadowsocks AEAD) and Trojan codecs (PodUtils/podnet#479)

**Source:** PodUtils/podnet#479 (COORD-048 of podnet, ask A4, for PodUtils/podnet@T-294 and PodUtils/podnet@T-295)
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

podnet's link serves Shadowsocks AEAD (SIP004) and Trojan at a peer, so it needs the accept side of both codecs, tested with the published test vectors of SIP004.

## Premise

- Read: PodUtils/podnet#479 and its ruling "The link workstream" (podnet's
  `docs/decisions.md`, 2026-11-12); the workstream is P3 in podnet.
- Not measured: podnet's use of it; podnet writes no code for it now.
- `pod-egress` (T-035) is not written: the client side comes first.

## Approach

With T-035: the server side of each codec (the salt and the key of SIP004 with HKDF-SHA1, the chunks; the Trojan header with the SHA-224 of the password); the test vectors of SIP004; a test of a client of the crate against its server.

## Prove

```sh
cargo test -p pod-egress --all-features
```

## Start condition

T-035 is done, and podnet starts its PodUtils/podnet@T-294.

# T-357: `pod-gsr`: gs-netcat as the other end, through the stand-in of the relay

**Source:** `docs/live-calls.md` (row L10).
**Category:** feature
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

Both ends of each offline test of `pod-gsr` are `pod-gsr`
(`crates/pod-gsr/tests/loopback.rs`, `crates/pod-gsr/tests/blocking.rs`).
A defect that both ends share passes. Only the live test
(`crates/pod-gsr/tests/live.rs`, by hand, in no workflow) meets the relay
of THC, and there the other end is `pod-gsr` too. No test meets the
client of gsocket itself (the SRP and TLS of the ends, the address of a
secret).

## Premise

- Read (2026-11-12): https://github.com/hackerschoice/gsocket (BSD-2-Clause;
  release v1.4.43 with the static `gs-netcat_linux-x86_64`;
  `lib/gsocket-engine.c` reads `GSOCKET_IP`, `GSOCKET_PORT` and
  `GSOCKET_HOST`, so the client takes a relay on the loopback).
- Measured: the SHA-256 of `gs-netcat_linux-x86_64` of v1.4.43,
  `55d141bb2f62c527c3fea3413b8429fed7d52633d0b123b5e611bfa42165229f`
  (2,846,128 bytes, static-pie), downloaded through fetch.web.pkgforge.dev
  on 2026-11-12. The release publishes no checksum.
- Read (2026-11-12): https://github.com/hackerschoice/gsocket-relay: its
  LICENSE gives no permission to use the code. The relay of THC cannot
  run in a job; the stand-in of `loopback.rs` stays the relay.
- Not measured: gs-netcat against the stand-in (the stand-in may lack a
  message that the real client sends).

## Approach

scripts/ci/gsocket-tests.sh: gs-netcat of v1.4.43 from its release,
checked by the SHA-256 above. A test of `pod-gsr` starts the stand-in
relay, then gs-netcat with `GSOCKET_IP=127.0.0.1` and the port of the
stand-in, in each role (`-l` and the connect), and `pod-gsr` in the other
role with the same secret; 1 MiB crosses in each direction. A message
that the stand-in does not speak is added to the stand-in, with the
source of its form. With no gs-netcat the test skips, unless
`POD_GSR_TEST_GSNETCAT=required`.

## Prove

```sh
sh scripts/ci/gsocket-tests.sh
cargo test -p pod-gsr --all-features
```

# T-361: `pod-relay`: its end-to-end tests against the self-hosted relay of `pod-relay-serve`, then against workerd

**Source:** `docs/live-calls.md` (row L9).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

The client of `pod-relay` is proven offline against the stand-ins of
`crates/pod-relay/tests/stand_in` and `crates/pod-relay/tests/e2e_harness`,
which replay the frames of the live relay. The live relay is reached only
by hand (the job `relay` of `live.yml`), and a run on a runner meets the
network of the runner (T-327). The relay role of T-036 is a real server
of the contract: on the loopback it proves the client on each push. The
relay Worker (`podrelay-worker`, the ruling of Q-A7) can run in workerd
on the loopback.

## Premise

- Read: T-036 (the relay role and its mailbox, open); the ruling "The
  relay Worker (Q-A7)" of `docs/decisions.md`.
- Read (2026-11-12): https://github.com/cloudflare/workerd/releases
  (v1.20261112.1, Apache-2.0; `workerd-linux-64.gz`).
- Not measured: the start of the role and of workerd in a job.

## Approach

1. After T-036: the end-to-end tests of `pod-relay` (mint, pair, reverse,
   idle, drops, grants) run on each push against the role on 127.0.0.1,
   with the same cases as the `*_live.rs` tests.
2. After the first release of `podrelay-worker`: the same cases against
   its Worker in workerd on 127.0.0.1, workerd from its release checked by
   its SHA-256 (call C151).
3. The live tests stay by hand: their purpose is the owner's relay.

## Prove

```sh
cargo test -p pod-relay --all-features --test e2e_layered
```

## Start condition

T-036 is done.

## Correction

2026-12-08, the ruling "Relays" (GitHub #312, `docs/decisions.md`; calls C1681 to C1687). The role of step 1 is the daemon of T-3106, and the cases are those of
`podrelay conform` (T-3110). Step 2 runs the Worker cores of T-3112 in
workerd, not a release of `podrelay-worker` alone.

# T-636: `pod-derp`: the tests of the DERP link against Tailscale's derper on the loopback in CI

**Source:** T-031 (a finding of its work).
**Category:** chore
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

Three tests of `crates/pod-derp/tests/derp_link.rs` run against a real derper and are ignored with no server. podssh runs them from a script by hand with Podman; no workflow of podcrates runs them, so a line of the parity list of the crate stays open.

## Premise

- Read: the Done section of T-031 and calls C606 to C609; `crates/pod-derp/tests/derp_link.rs` (`PODSSH_DERP_TEST_SERVER`, `PODSSH_DERP_TEST_CA`); podssh's images/derper at b9c04657 (derper v1.104.4 built from its tag in a pinned Go image).

## Approach

A new script scripts/ci/derper-tests.sh: build derper v1.104.4 from its tag with a pinned Go toolchain (checked by its SHA-256), serve it on the loopback with its own certificate, and run the three tests with the server and the CA set; a skip with the server required fails. A step of `ci.yml`, or of a weekly workflow when the build is long. A plant for each test, and a row of `docs/live-calls.md`.

## Prove

```sh
cargo test -p pod-derp --all-features --test derp_link -- --ignored
```

# T-637: `pod-acme`: a whole order against Pebble on the loopback in CI

**Source:** T-034 (a finding of its work).
**Category:** chore
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

The tests of `pod-acme` check the parts of an order (the JWS, the nonce, the CSR, the challenge, the renewal, the store), but no test of podcrates runs a whole order: `Client::post` with a bad nonce, `authorize`, `poll` and the finalize. Only podssh's interop with Pebble, through its binary, covers it.

## Premise

- Read: the Done section of T-034 and call C601; `crates/pod-acme`; the `.run` file of adoption/podssh/pod-acme.run (podssh's Pebble interop); the other scripts of `scripts/ci/` that fetch a pinned release (`fetch-tool.sh`).

## Approach

A new script scripts/ci/acme-tests.sh: fetch pinned releases of Pebble and pebble-challtestsrv (checked by their SHA-256), start them on the loopback with Pebble's test root, and run an ignored test of `pod-acme` that drives `Acme::obtain` and serves TLS-ALPN-01 through `pod_tls::server::Served`. A step of `ci.yml`, a plant that breaks the order, and a row of `docs/live-calls.md`.

## Prove

```sh
cargo test -p pod-acme --all-features -- --ignored
```

# T-638: `pod-opentunnel`: the stand-in of OpenTunnel behind the feature `standin`

**Source:** T-033 (a finding of its work).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

The tests of podssh's command line (`funnel_opentunnel`, `opentunnel_road`, `pinggy_stand_in`, `ssh_tunnel_http`) include the stand-in of OpenTunnel of podssh-relay by its path, so the adoption patch of `pod-opentunnel` keeps a copy of the stand-in in podssh. The stand-in of `pod-opentunnel` is private to its tests.

## Premise

- Read: the Done section of T-033 and calls C602, C603; `crates/pod-opentunnel/tests`; adoption/podssh/pod-opentunnel.patch; the feature `standin` of `crates/pod-wormhole/Cargo.toml` and `crates/pod-derp/Cargo.toml`.

## Approach

A module `standin` of `pod-opentunnel` behind the feature `standin` (its dependencies, such as rcgen and p256, optional), with the API that podssh's tests use; the tests of the crate take it from the crate. The README names the feature and says that no binary turns it on; `scripts/check-probe.py` lists it. The adoption patch of podssh then drops its copy.

## Prove

```sh
cargo test -p pod-opentunnel --all-features
```

# T-642: `pod-egress`: the Python packages of `forwarder-live.yml` by a hashed lock

**Source:** T-035 (a finding of its work, part 1).
**Category:** chore
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`forwarder-live.yml` installs wisp-server-python 0.9.0 and the packages it needs (asyncudp, python-socks, uvloop) by version alone, as podssh did. The other Python installs of CI (`scripts/ci/wormhole-servers.txt`) check each package by its hash.

## Premise

- Read: `.github/workflows/forwarder-live.yml`; `scripts/ci/wormhole-servers.txt` and `scripts/ci/mailbox-tests.sh` (the form of a hashed install).

## Approach

A requirements file with the hash of each package (`uv pip compile --generate-hashes`, or `pip-compile --generate-hashes`), installed with `pip install --require-hashes`; `scripts/check-workflows.py` refuses a `pip install` with no `--require-hashes` in a workflow.

## Prove

```sh
python3 scripts/check-workflows.py
```

# T-652: `pod-egress`: the stage of a failed TLS or upgrade on the roads of VLESS, VMess and Trojan

**Source:** T-035 (a finding of its work, part 2; call C622).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`VlessError::Carry`, `VmessError::Carry` and `TrojanError::Carry` hold one text for a failed TLS handshake, a failed WebSocket upgrade and a failed stream of HTTP/2, as podssh had them. Their class is `WebSocket`/`Unavailable` for each: a certificate that is not trusted (`Tls`/`Refused`), a clock that is wrong and a cut of the network have the class of a server that went away. `ws::failed` reads the `pod_ws::ConnectError` and drops its stage and class.

## Premise

- Read: `crates/pod-egress/src/vless/ws.rs` (`failed`), `crates/pod-egress/src/trojan/ws.rs`, `crates/pod-egress/src/vmess/ws.rs`, `crates/pod-egress/src/vless/xhttp.rs` (`tls`); `pod_ws::ConnectError::stage_and_class`; call C622.

## Approach

A variant `Connect(pod_ws::ConnectError)` in each of the three errors for a failure of TCP, TLS or the upgrade, with the stage and the class of the `ConnectError`, and the same words in `line`; XHTTP's own TLS gives a `ConnectError::Tls` with the kind of the cut. `Carry` stays for the failures of HTTP/2 and of the pump. A test of each road: a server whose certificate is not trusted fails with `Tls`.

## Prove

```sh
cargo test -p pod-egress --all-features --test vless --test trojan
```

# T-673: `pod-egress`: the features `vless`, `vmess`, `trojan` and `shadowsocks` are in no static probe

**Source:** T-670 (a finding of its work: `python3 -I scripts/check-probe.py` on the branch `integ` at `f6c4fbde`).
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`scripts/check-probe.py` reports four faults after the merge of T-035, part 2: `pod-egress: feature vless is in no static probe, and not in ALLOWED`, and the same for `vmess`, `trojan` and `shadowsocks`. `sh scripts/agent/check.sh` runs that check, so its step `paths` is red, and the static link of the four roads is not proved (`docs/design.md`, section 7).

## Premise

- Measured: `python3 -I scripts/check-probe.py` gives `48 crates, 4 faults` with and without the change of T-670.
- Read: `scripts/check-probe.py` (`ALLOWED`), `examples/static-probe*/Cargo.toml`.

## Approach

Turn the four features of `pod-egress` on in `examples/static-probe` (the probe that takes tokio), with a call of each road in the probe so that the linker keeps it; then `sh scripts/check-static.sh` on x86_64 musl. None goes into `ALLOWED`: each one is a feature of a consumer binary (podssh).

## Prove

```sh
python3 -I scripts/check-probe.py
```

## Done

2026-11-15, the commit of the change. `examples/static-probe` turns on `vless`, `vmess`, `trojan` and `shadowsocks` of `pod-egress`, and `egress::part2` makes a dialer of each with a made-up server, as for the roads of part 1. `python3 scripts/check-probe.py`: 48 crates, 0 faults. The probe built with `cargo zigbuild --release --target x86_64-unknown-linux-musl -p static-probe`; `sh scripts/check-static.sh` says static (24,065,704 bytes); its line names `VLESS vless://vless.example:443/ timeout, VMess vmess://vmess.example:443/ timeout, Trojan trojan://trojan.example:443/ timeout, Shadowsocks ss://192.0.2.1:8888 timeout`.

# T-808: `pod-iroh`: the fork of iroh-relay sends the name of the relay to a `socks5://` proxy (T-037)

**Source:** T-037 (a finding of the adaptation).
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The patch of the fork (`vendor/iroh-relay/src/client/socks5.rs`,
`vendor/patches/iroh-relay/0001-socks5-proxy.patch`) sends the relay's name
with the address type 3 for both `socks5://` and `socks5h://`. The rule of
podcrates (`pod-proxy`, as curl does) is: `socks5://` resolves the name
locally and sends the address; `socks5h://` sends the name
(`docs/design.md`, section 8, the known differences).

## Premise

- Read: the patch and its unit tests (`client::socks5`); the tests of
  `crates/pod-iroh/tests/proxy_env.rs`.
- Not measured: a relay dial through a `socks5://` proxy that cannot
  resolve names.

## Approach

For `socks5://`, resolve the relay's name with the resolver of the
endpoint and send its address (address type 1 or 4); `socks5h://` keeps
the name. Make the patch again from the changed fork, and add a case of
`socks5://` to `tests/proxy_env.rs` (the stand-in proxy sees an address,
not a name).

## Prove

```sh
cargo test -p pod-iroh --all-features --test proxy_env
```

## Done

2026-11-16, the commit of the fix. `socks5::resolves_here` of the fork
(`vendor/iroh-relay/src/client/socks5.rs`): a `socks5://` proxy gets an
address of the relay from the dial's resolver (the caller's, through
`pod-iroh`), with the address type 1 or 4; `socks5h://` keeps the name,
with its fall back to an address on reply 8 (`dial_socks5` in
`client/tls.rs`). The change is
`vendor/patches/iroh-relay/0002-socks5-resolves-here.patch`, which applies
after `0001-socks5-proxy.patch` (it applies in reverse to the tree). Test:
`a_socks5_proxy_without_h_gets_the_relay_s_address` of
`crates/pod-iroh/tests/proxy_env.rs`: the relay's name pinned to
`192.0.2.7` (not the loopback, which the dialer sends through no proxy),
the stand-in proxy forwards that address to the relay, and each tunnel is
of type 1. With the defect planted it fails: the relay dial comes by name
(type 3). Plant `iroh-socks5-sends-the-name`. Release notes: `pod-iroh`: a
`socks5://` proxy gets the relay's address, as `pod-proxy` takes the
scheme.

# T-809: `pod-iroh`: the relay dial of iroh takes a proxy URL, not the caller's dialer (T-037)

**Source:** T-037 (a finding of the adaptation).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

iroh dials its relay itself, with a proxy URL alone (`Options::proxy`, a
`pod_proxy::ProxyChoice`), not through a `pod_core::Dial` of the caller.
So a way out that is not a proxy URL (WARP, a road of `pod-egress`, a
proxy over a Unix socket or a command) cannot carry the relay, and the
caller must keep `Options::proxy` the same as its `Way` (design rule: the
caller gives the way out).

## Premise

- Read: `crates/pod-iroh/src/endpoint.rs`; iroh 1.4's feature
  `unstable-custom-transports`.
- Not measured: whether a custom transport of iroh 1.4 can carry the
  relay's connection.

## Approach

Either a custom transport of iroh (`unstable-custom-transports`) over the
caller's `Dial`, or a SOCKS5 bridge in the process: a listener on the
loopback whose each connection goes through `Way::dial`, given to iroh as
its proxy. Take the first where iroh's API carries a relay; a test with a
`Dial` that is not a proxy.

## Prove

```sh
cargo test -p pod-iroh --all-features
```

# T-810: `pod-iroh`: the adoption trial of podssh (T-037)

**Source:** T-037 (`docs/design.md`, section 8, step 7).
**Category:** chore
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

T-037 made `pod-iroh`; no trial of podssh shows that podssh's feature
`iroh` builds and passes its tests on it. `crates/pod-iroh/README.md` has
the adoption map.

## Premise

- Read: the adoption map of `crates/pod-iroh/README.md`;
  adoption/podssh/pod-tor.patch and `.run` (the form of a trial of the
  move).
- Read: a `[patch.crates-io]` of podcrates does not reach a consumer:
  podssh keeps its own `[patch.crates-io] iroh-relay`, pointed at the
  fork of podcrates' tag.

## Approach

The patch, the commit and the run of the trial of podssh (`adoption/podssh/`), as the trial of
`pod-tor`: crates/podssh-iroh and podssh's copy of iroh-relay leave
podssh; podssh-cli takes `pod-iroh` with its feature `iroh` and gives it
its TLS provider, its resolver, its proxy and its way out; podssh's root
`[patch.crates-io] iroh-relay` names the fork of podcrates' tag. The run:
the build, clippy and the tests of the CLI with the feature
(`iroh-test`, the road on a relay of the loopback).

## Prove

```sh
sh scripts/adoption.sh podssh pod-iroh
```

## Done

2026-11-16, `2c9cc64`. adoption/podssh/pod-iroh.patch (removed at the take of podssh)
(podssh at `0370b0b`, `pod-iroh.commit`): crates/podssh-iroh leaves
podssh, with its tests, its four plants and podssh's copy of iroh-relay
(`vendor/iroh-relay`, `vendor/patches/iroh-relay`, its section of
`PodUtils/podssh:vendor/README.md`, its watch in `check-vendored.py`). podssh-cli takes
`pod-iroh` with its feature `iroh` (`iroh-test` takes `test-relay`),
`pod-ws` for the type of the way, and `iroh` with no TLS feature. The new
`src/iroh_way.rs` of podssh-cli gives the crate podssh's TLS context
(`podssh_ws::tls::context`), its resolver (`podssh_ws::resolve::resolver`),
the proxy of the environment (`podssh_ws::dial::settings`) and the way out
(`podssh_ws::client::way`), and reads `PODSSH_IROH_RELAY`, `_PKARR`, `_UDP`
and `_QUIC` by name; a unit test compares the names with pod-iroh's
constants, and the test of the manual's facts reads that file only with the
feature. The words of a refused version stay podssh's (`REMEDY`). The
Pinggy address of a record goes to podssh's own parser. Each podcrates tag
moves to `v0.65.0`. The root `[patch.crates-io]` names
`iroh-relay = { git = "https://github.com/PodUtils/podcrates", tag =
"v0.65.0" }`; `scripts/repo_scans.py` of podssh takes the lock's git
source of that patch (with a plant and a control in `check-repo.py`). The
gate, the listeners' allowance, AGENTS.md and the docs that named the crate
name `pod-iroh`.

Measured: cargo takes a package from a git repository whose workspace
excludes it: a project with `[patch.crates-io] iroh-relay = { git =
"https://github.com/PodUtils/podcrates", rev = "6a965ef" }` locked
`iroh-relay 1.4.1` from `git+https://github.com/PodUtils/podcrates?rev=6a965ef`
(the fork in `vendor/iroh-relay`), with no warning. `scripts/adoption.sh`
now points each other `NAME = { git = podcrates, tag }` of a manifest to
the directory of NAME under `vendor/`, as it points each crate to its directory under `crates/`.

The run, each step passed (`sh scripts/adoption.sh podssh pod-iroh`):
`check-repo.py`; no `PodUtils/podssh:crates/podssh-iroh` and no copy of iroh-relay; no
manifest names podssh-iroh; the patch of iroh-relay is the path of this
tree; the build with `iroh`; pod-iroh and the fork of this tree in its
tree; clippy with `iroh` and with `iroh-test`; the library's tests with
`iroh` (1,173 passed, 1 ignored); with `iroh-test`, `iroh_road` (4, 1
ignored: live), `iroh_cli` (6), `chat_iroh` (1), `pipe_iroh` (2),
`pipe_iroh_record` (2), `pinggy_road` (8), `opentunnel_road` (5),
`man_page` (11); the format of podssh-cli; the toolchains and the test
targets of podssh's gate; the musl binary with `iroh` by zig, which
`check-static.sh` passes. The four plants of podssh's crate are pod-iroh's
now (`scripts/plants/iroh-record-no-derp.plant`, and `iroh-record-name-not-read`,
`iroh-quic-unset`, `iroh-share-while-made` beside it), each caught by its run
here. The README's
adoption map names each change above.

# T-871: `pod-ws`: a shared HTTP/2 connection dies with the runtime that opened it (PodUtils/podssh#310)

**Source:** PodUtils/podssh#310 (COORD-113 of podssh, PodUtils/podssh@T-811).
**Category:** defect
**Milestone:** M2
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`pod_ws::h2_road::pool::drive` drives each pooled HTTP/2 connection with `tokio::spawn`, on the runtime that opened it. The pool is shared by the process (`pod_relay::Context`'s `Shared::h2`). A consumer that runs sessions on more than one runtime shares a connection whose task ends when the opener's runtime drops: each other session's stream on it breaks. podssh's `each` against its relay role lost the links of two hosts of three, also inside the handshake of the layer.

## Premise

- Read: PodUtils/podssh#310; `crates/pod-ws/src/h2_road/pool.rs` (`drive`, `Conn`, `Pool::place`).

## Approach

Each connection keeps the id of the runtime that drives it (`tokio::runtime::Handle::id`); a session takes a kept connection only of its own runtime, and a connection whose task ended (also with its runtime) counts as retired. What the pool knows of a host (it takes HTTP/1.1) stays shared. A test: a session on runtime A, one on runtime B gets a connection of its own, A drops, and B's session carries bytes.

## Prove

```sh
cargo test -p pod-ws --all-features --test h2_road
```

## Done

2026-11-17, 4473c58f0, 0f7c155f8: each `Conn` of the pool keeps the id of the runtime that drives it (`tokio::runtime::Handle::id`, stable); `Pool::place` gives a session a kept connection only of the caller's runtime, and a connection whose task ended (also with its runtime) counts as retired, so it leaves the pool. What the pool knows of a host (it takes HTTP/1.1) stays shared by each runtime. Test `a_session_takes_only_a_connection_of_its_own_runtime` (`crates/pod-ws/tests/h2_road/runtimes.rs`): a stand-in on a third runtime; a session of runtime A and one of runtime B each open a TLS connection; A drops; B's session carries 64 KiB each way, and a second session of B shares B's connection (two TLS connections in all). The tests of `h2_road` pass. Plant `ws-h2-pool-across-runtimes` (a session takes a connection of any runtime), caught.

# T-901: `pod-ws`: a request of the upgrade with no token header, for a probe (PodUtils/podnet#652)

**Source:** PodUtils/podnet#652 (COORD-105 of podnet; ask 3 of #221).
**Category:** feature
**Milestone:** M3
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podnet's doctor (PodUtils/podnet:src/doctor/lane_probes.rs) builds its own WebSocket upgrade: `build_request*` of `pod-ws` always writes the token header.

## Premise

- Read: PodUtils/podnet#652.

## Approach

A form of `build_request` with no token (an `Option` of the token), for a probe; a test that the request has no `X-Relay-Token`. podnet drops its builder.

## Prove

```sh
cargo test -p pod-ws --all-features handshake
```

## Done

2026-11-17, 424690190, f4150e03b: `pod_ws::handshake::build_probe_request(host, path, key, extra)`: the upgrade with no `X-Relay-Token` line, and each other line as `build_request_with` writes it (one writer of the request, with the token as an option). Test `a_probe_request_holds_no_token` (no token header; the request of a session less its token line is the probe's). Plant `ws-probe-sends-a-token`, caught.

# T-903: `pod-dns`: one line of 1000 characters, where each resolver of DNS over HTTPS failed alike (PodUtils/podssh#313)

**Source:** PodUtils/podssh#313 (COORD-116 of podssh, item 1).
**Category:** defect
**Milestone:** M2
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A name that does not resolve, on a host whose way intercepts DNS over HTTPS by address, gives one line that names each resolver with the same TLS failure (six times, 1032 characters).

## Premise

- Read: PodUtils/podssh#313; `crates/pod-dns/src/lookup.rs`, `src/ask.rs`, `src/order.rs`.

## Approach

Fold the failures of the resolvers: a failure that each had in the same words (with the address of each taken out) is said once with the count; a resolver is named alone only where its failure differs. A test holds the length for six resolvers that fail alike.

## Prove

```sh
cargo test -p pod-dns --all-features --lib lookup
```

## Done

2026-11-17, b4d5cbb3b, 3eb3182d3: `lookup::fold` gives `each of N resolvers failed: CAUSE` where each resolver failed in the same words, with the address of each resolver in its own words taken out ("the address of the resolver"); else one part for each failure, `N resolvers (A, B): CAUSE` for a shared one and `A: CAUSE` for one alone, and a reason of no resolver (`out of time`) as it is. Test `the_failures_that_read_alike_are_said_once` (six alike: under 200 characters and no address; five alike and two others). The tests of `pod-dns` pass. Plant `dns-each-resolver-said-alone`, caught.

# T-911: `pod-proxy`: the same address twice in a race and in its error line (PodUtils/podssh#315, ask 1)

**Source:** PodUtils/podssh#315 (COORD-118 of podssh, PodUtils/podssh@T-828), ask 1.
**Category:** defect
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A resolver answer can hold an address twice (a pin and the system resolver). The race dials both, and the error line counts both: `2 addresses (127.0.0.1:9443, 127.0.0.1:9443): Connection refused`.

## Premise

- Read: PodUtils/podssh#315; `crates/pod-proxy/src/race.rs` (`dial`, `race`, `group_errors`).

## Approach

`race` takes each address once, in its first place; `group_errors` counts each address once. A test of each.

## Prove

```sh
cargo test -p pod-proxy --all-features
```

## Done

2026-11-18, bb9c73d71. `race::distinct`: `race` takes each address once, in its first place (so `dial` and `dial_addrs` too); `group_errors` counts each address once. Tests `race::tests::an_address_twice_is_dialed_once_and_said_once` and `a_dial_of_one_refused_address_twice_names_it_once` (with `pod_testkit::refused`). Plant `proxy-race-address-twice`, caught.

# T-987: `pod-ws`: the dial error of a dialer of the caller names its target two times (PodUtils/podnet#658)

**Source:** PodUtils/podnet#658 (COORD-111 of podnet, PodUtils/podnet@T-497), part 3.
**Category:** defect
**Milestone:** M2
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

```text
$ podnet connect -L tcp://127.0.0.1:0 wss://127.0.0.1:1/__podnet/ws
podnet: the remote wss://127.0.0.1:1/__podnet/ws does not answer (--no-check starts without this check): TCP to 127.0.0.1: could not connect to 127.0.0.1:1: connecting to 127.0.0.1:1: Connection refused (os error 111)
$ podnet connect -L tcp://127.0.0.1:0 wss://nowhere.invalid/__podnet/ws
podnet: ...: TCP to nowhere.invalid: could not resolve nowhere.invalid: connecting to nowhere.invalid:443: could not resolve nowhere.invalid: system resolver: ...
```

`pod_ws::way::dial_error` (`crates/pod-ws/src/way.rs`) puts the text of the dialer's `Failure` into `DialError::Connect { target, detail }` or `DialError::Resolve { host, detail }`, and the `Display` of `DialError` (`crates/pod-proxy/src/error.rs`) puts `could not connect to TARGET: ` or `could not resolve HOST: ` in front. podnet's dialer says `connecting to HOST:PORT: ...` and `could not resolve HOST: ...` already.

## Premise

- Read: PodUtils/podnet#658 (part 3); `crates/pod-ws/src/way.rs` (`dial_error`); `crates/pod-proxy/src/error.rs`; podnet's dialer (PodUtils/podnet:src/egress.rs, `failed`).
- Not measured: podnet's line after the fix.

## Approach

`dial_error` removes a leading `connecting to TARGET: ` or `could not connect to TARGET: ` from the detail, and `could not resolve HOST: ` from the detail of a failure of the name. The helper of T-985 (`pod_core::failure::lead`) puts the words of `DialError` in front once. A test gives `dial_error` the texts of podnet's dialer.

## Prove

```sh
cargo test -p pod-ws --all-features --lib way::tests
cargo test -p pod-proxy --all-features
```

## Done

2026-11-20, 993bf43. `dial_error` removes a leading `connecting to TARGET: ` and `could not connect to TARGET: ` from the detail (`pod_core::failure::strip_lead`), and the `Display` of `DialError::Connect` and `DialError::Resolve` says its words once (`pod_core::failure::lead`). The lines now: `could not connect to 127.0.0.1:1: Connection refused (os error 111)` and `could not resolve nowhere.invalid: system resolver: ...`. Tests: `crates/pod-ws/src/way.rs::a_dial_error_names_its_target_once` (failed before the fix: `could not connect to 127.0.0.1:1: connecting to 127.0.0.1:1: connection refused`) and `error::tests::the_words_of_a_dial_error_are_said_once` of `pod-proxy`. `cargo test -p pod-ws --all-features` and `-p pod-proxy`: green (the run of T-985).

# T-1102: `pod-iroh`: the fork of iroh-relay at 1.4.2, so that iroh 1.4.2 builds it (PodUtils/podssh#341)

**Source:** PodUtils/podssh#341 (COORD-134 of podssh, author COLLABORATOR).
**Category:** chore
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podssh names the fork of podcrates (`vendor/iroh-relay`, iroh-relay 1.4.1
with the SOCKS5 patch) in its `[patch.crates-io]` at tag `v0.82.0`.
Dependabot moves podssh to `iroh` 1.4.2, `iroh-base` 1.5.0, `iroh-dns`
1.4.2 and `noq` 1.5.0. iroh 1.4.2 asks for `iroh-relay ^1.4.2`, so cargo
does not use the 1.4.1 fork (`[[patch.unused]]`): the relay dial loses
SOCKS5. The ask: carry `vendor/iroh-relay` to 1.4.2 with the patch, in a
tag, and move `pod-iroh` to iroh 1.4.2.

## Premise

- Read: the crates.io index of `iroh`, `iroh-relay`, `iroh-dns` and
  `noq`; the crate `iroh-relay` 1.4.2 and its diff against 1.4.1 (the
  relay protocol streams, the server, the client connection); the
  procedure of `crates/pod-iroh/README.md`, "The fork of iroh-relay".
- Measured: the tree of `vendor/iroh-relay` is the crate 1.4.1 with the two
  patches, byte for byte.
- Not measured: a relay dial through a real SOCKS5 proxy on the internet.

## Approach

Download the crate 1.4.2, compare its SHA-256 with the `cksum` of the
index, unpack it into `vendor/iroh-relay` and apply the patches of
`vendor/patches/iroh-relay/`. Make a patch that applies with an offset
again from the crate. Move the ranges of `iroh` and `iroh-dns` of
`pod-iroh` to `>=1.4.2, <1.5`, update `Cargo.lock`, and set
`version::IROH` to the version that the lock builds. The next tag of
podcrates carries it.

## Prove

```sh
cargo tree -p pod-iroh -i iroh-relay -e normal
cargo test -p pod-iroh --all-features
cargo clippy -p pod-iroh --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh iroh-socks5-sends-the-name
```

## Done

2026-11-23, the commit of this change. `vendor/iroh-relay` is the crate
`iroh-relay` 1.4.2 (SHA-256 `ffa03fd9...2c79`, the `cksum` of the
crates.io index; n0-computer/iroh `2131f266`) with the two patches of
`vendor/patches/iroh-relay/`. `0001-socks5-proxy.patch` applied with line
offsets alone (1 to 3 lines; no fuzz, no changed hunk) and is made again
from the crate; `0002-socks5-resolves-here.patch` applies with no offset
and stays as it was. The tree is the crate and the patches, byte for byte.
`pod-iroh` takes `iroh` and `iroh-dns` `>=1.4.2, <1.5`; the lock builds
iroh 1.4.2, iroh-base 1.5.0, iroh-dns 1.4.2, iroh-relay 1.4.2 (the path
crate), noq, noq-proto and noq-udp 1.5.0, netwatch 0.20.2 and netdev
0.47.0. `cargo tree -p pod-iroh -i iroh-relay -e normal` shows
`vendor/iroh-relay`; `Cargo.lock` has no `[[patch.unused]]`.
`version::IROH` is `1.4.2`. The relay names and the pkarr URL of iroh
1.4.2, the source of iroh-dns 1.4.2 and the QUIC defaults of noq-proto
1.5.0 are the same as the readings of 1.4.1 and 1.4.0. `cargo test -p
pod-iroh --all-features`: 72 passed (the relay, the SOCKS5 and CONNECT
proxies and pkarr on the loopback). `cargo clippy -p pod-iroh` is clean;
the plant `iroh-socks5-sends-the-name` still applies and is caught.
`cargo deny` is not installed in the session; `deny.yml` runs it in CI.
Release notes: `pod-iroh`: iroh 1.4.2, with the fork of iroh-relay 1.4.2
(PodUtils/podssh#341).

# T-1103: `pod-iroh`: iroh 1.5 and iroh-relay 1.5, past the range of the crate (T-1102)

**Source:** T-1102 (a finding of the carry of the fork).
**Category:** chore
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

crates.io has `iroh` 1.5.0, `iroh-relay` 1.5.0, `iroh-dns` 1.5.0,
`iroh-base` 1.5.0 and `noq` 1.5.0. `pod-iroh` keeps `iroh` and `iroh-dns`
in `>=1.4.2, <1.5`, because iroh keeps the API of `unstable-net-report`
out of its semver (call C905). iroh 1.5.0 asks for `iroh-relay ^1.4.2`, so
a consumer that moves to iroh 1.5.0 can resolve `iroh-relay` 1.5.0 from
crates.io past the fork, or build the fork 1.4.2 under iroh 1.5.0, a pair
that no test of podcrates runs.

## Premise

- Read: the dependencies of `iroh` 1.5.0 and `iroh-relay` 1.5.0 in the
  crates.io index.
- Not measured: the changes of the API of `unstable-net-report` and of the
  relay dial between 1.4.2 and 1.5.0; the patch against iroh-relay 1.5.0.

## Approach

Read the changes of iroh 1.5.0 (the net report, the endpoint builder, the
relay client). Carry `vendor/iroh-relay` to 1.5.0 by the procedure of
`crates/pod-iroh/README.md`, "The fork of iroh-relay"; move the ranges of
`iroh` and `iroh-dns` to `>=1.5.0, <1.6`; read again the values of
`src/tuning.rs` in the noq-proto that iroh 1.5.0 builds. Tell the
consumers in the COORD issue of the next tag.

## Prove

```sh
cargo tree -p pod-iroh -i iroh-relay -e normal
cargo test -p pod-iroh --all-features
sh scripts/plant-each.sh iroh-socks5-sends-the-name
```

## Done

2026-12-03, d625db4. `pod-iroh` builds iroh 1.6.0, iroh-dns 1.6.0, iroh-base
1.6.0, noq and noq-proto 1.6.0 and simple-dns 0.13.1 (call C1081: 1.6.0
is on crates.io, so the range is `>=1.6.0, <1.7`, not 1.5).
`vendor/iroh-relay` is iroh-relay 1.6.0 (SHA-256 `4fe759bd...`, the
`cksum` of the index) with patches 0001 and 0002 made again with no
offset; 0001 no longer changes the debug line of the proxy URL, which
iroh-relay 1.5.0 masks itself. The command of each patch fails on the
crate with no patch (`cargo test -p pod-iroh --all-features --test
proxy_env socks5`: 2 failed, no tunnel within 60 s) and passes with the
patches; the plant `iroh-socks5-sends-the-name` is caught.
`crates/pod-iroh/README.md` records each patch with its command. The
values of `src/tuning.rs` are the same in noq-proto 1.6.0 (only the
deprecated `send_fairness` changed). The question of a refused version
offers relay protocol 3 (`version::versions()`), goes to the path of the
relay URL (iroh 1.5 keeps a path prefix), and `online` gives the notice
of a relay that iroh marks with `is_protocol_incompatible`. Tests:
`cargo test -p pod-iroh --all-features` 76 passed; `pod-quic` and
`pod-cloudflare` (noq 1.6) pass; clippy of `pod-iroh`, `pod-quic`,
`pod-cloudflare`, `pod-relay`, `pod-link` and `static-probe` with `-D
warnings` passes; `python3 -I scripts/check-vendor.py` passes; `cargo tree
-p pod-iroh -i iroh-relay -e normal` shows the fork 1.6.0. New plant
`iroh-t1103-question-at-the-root`. `cargo test -p pod-link --all-features
--test quic`: 11 passed. Not run here: the other tests of `pod-link` and
the tests of `pod-relay` (they build noq 1.6 and pass clippy), and cargo
deny (CI).

# T-1129: `pod-ws`: a refusal of the proxy from a dialer of the caller loses the stage Proxy, and its line names the target two times (PodUtils/podnet#707, ask 5)

**Source:** PodUtils/podnet#707 (COORD-115 of podnet, PodUtils/podnet@T-521, PodUtils/podnet@T-522), ask 5.
**Category:** defect
**Milestone:** M2
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask of podnet: "`crates/pod-ws/src/way.rs` (`dial_error`): keep the stage Proxy of a dialer failure whose cause is not a `DialError`, for a refusal of the proxy (403, 407, 502). Also strip a lead `TARGET through the proxy P`, as `connecting to` and `could not connect to` are stripped. Test: `Failure::caused(Stage::Proxy, Class::Refused, ...)` gives a `ConnectError` with the stage Proxy; the text "x:443 through the proxy http://p:1: refused" names x:443 once."

podnet's dialer gives a refusal of the proxy as a `Failure` at the stage Proxy, with the text `HOST:PORT through the proxy URL: ...` and its own error as the cause. `dial_error` makes each failure that is not at the stage Dns a `DialError::Connect`: the stage becomes Connect, and the line reads `could not connect to x:443: x:443 through the proxy http://p:1: refused`.

## Premise

- Read: PodUtils/podnet#707; `crates/pod-ws/src/way.rs` (`dial_error`, `connect_error`); `crates/pod-proxy/src/error.rs` (`DialError`, `stage_and_class`); podnet's dialer at `cabe7b8` (PodUtils/podnet:src/egress.rs, `failed` and `dial_failure`).
- Not measured: podnet's line after the fix (its test `tests/error_words.rs`).

## Approach

`dial_error` reads a lead `TARGET through the proxy P: ` of the text: the name of the proxy and the detail. A failure at the stage Proxy with no `DialError` cause becomes the `DialError` of its class: `ProxyRefused` with the status 0 (no status is known) for Refused, `ProxyProtocol` for Protocol, else `ProxyUnreachable`. The `Display` of `ProxyRefused` with the status 0 has no status, and a proxy with no name is "the proxy". The stage and the class of each stay Proxy and the class of the failure. A test gives `connect_error` the failure of the ask.

## Prove

```sh
cargo test -p pod-ws --all-features --lib way::tests
cargo test -p pod-proxy --all-features
```

## Done

2026-11-24, 67980e7. `dial_error` reads a lead `TARGET through the proxy P: `. A failure at the stage Proxy with no `DialError` cause becomes `ProxyRefused` with the status 0 (Refused), `ProxyProtocol` (Protocol) or `ProxyUnreachable`. The `Display` of `ProxyRefused` with the status 0 has no status, and `pod-relay` says "the proxy refused" for it. The line now: `the proxy http://p:1 refused CONNECT x:443: refused`, at (Proxy, Refused). Test: `crates/pod-ws/src/way.rs::a_refusal_of_the_proxy_keeps_its_stage` (failed before the fix: `(Connect, Unavailable)`). `sh scripts/agent/check.sh`: each step 0.

# T-1130: `pod-proxy`: the line of a proxy that does not answer names the proxy two times (PodUtils/podnet#707, ask 6)

**Source:** PodUtils/podnet#707 (COORD-115 of podnet, PodUtils/podnet@T-522), ask 6.
**Category:** defect
**Milestone:** M2
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask of podnet: "`crates/pod-proxy/src/stream.rs` `ProxyUnreachable` keeps "could not connect to P" as its detail, so the line reads "could not reach the proxy P: could not connect to P: ...". Strip that lead. Test: the text of a refused proxy names it once."

## Premise

- Read: PodUtils/podnet#707; `crates/pod-proxy/src/stream.rs` (`open_proxy`); `crates/pod-proxy/src/error.rs`; podnet's second path (`proxy_named_once` of PodUtils/podnet:src/egress.rs).
- Not measured: podnet's line after the fix.

## Approach

`open_proxy` keeps the detail of a `DialError::Connect` to the proxy without its lead `could not connect to TARGET` (`pod_core::failure::strip_lead`). The `Display` of `ProxyUnreachable` also strips a lead `could not connect to P` from a detail that another dialer made. A test dials through a port where nothing listens and counts the proxy in the line.

## Prove

```sh
cargo test -p pod-proxy --all-features --test dial an_unreachable_proxy_is_named
cargo test -p pod-proxy --all-features --lib error::tests
```

## Done

2026-11-24, 67980e7. `open_proxy` strips the lead `could not connect to TARGET` from the detail of a `DialError::Connect`, and the `Display` of `ProxyUnreachable` strips `could not connect to P` from the detail of another dialer. The line now: `could not reach the proxy 127.0.0.1:P: Connection refused (os error 111)`. Tests: `crates/pod-proxy/tests/dial.rs::an_unreachable_proxy_is_named` (failed before the fix: 2 names of the proxy) and `error::tests::the_words_of_a_dial_error_are_said_once`. The expected line of `api::tests::each_base_failed_at_one_hop_names_it_once` of `pod-warp` names the proxy once. `sh scripts/agent/check.sh`: each step 0.

# T-1131: `pod-dns`: the line of a name that does not resolve holds the list of each resolver of DNS over HTTPS, 567 bytes and more (PodUtils/podnet#707, ask 7)

**Source:** PodUtils/podnet#707 (COORD-115 of podnet, PodUtils/podnet@T-522, PodUtils/podnet#698), ask 7.
**Category:** defect
**Milestone:** M2
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask of podnet: "`crates/pod-dns/src/lookup.rs` (`fold`): one line of at most 200 bytes for a name that does not resolve: one phrase for each source (the system resolver, DoH), and the full list at debug. Test: the failures of #698 give a line under 200 bytes (the `bench` line is 631 bytes now)."

The line of PodUtils/podnet#698 in a lab with no network out:

```text
could not resolve nowhere.invalid: system resolver: failed to lookup address information: Try again; DNS over HTTPS: 4 resolvers (2606:4700:4700::1111, 2606:4700:4700::1001, 2001:4860:4860::8888, 2001:4860:4860::8844): could not connect to [the address of the resolver]:443: Address family not supported by protocol (os error 97); 4 resolvers (1.1.1.1, 1.0.0.1, 8.8.8.8, 8.8.4.4): could not connect to t...
```

## Premise

- Read: PodUtils/podnet#707 and #698; `crates/pod-dns/src/lookup.rs` (`over`, `fold`); `crates/pod-dns/src/order.rs` (`resolve_in`); `crates/pod-dns/src/resolver.rs`.
- Not measured: the line of podnet in its lab after the fix.

## Approach

`fold` gives one phrase: `each of N resolvers failed: CAUSE` when each failed alike, else `N resolvers failed, M with: CAUSE` with the cause of the most. A cause loses the address of its resolver (`could not connect to [A]:443: X` is `could not connect: X`) and the `(os error N)` of the system. `over` logs the full list at debug. `resolve_in` joins the phrase of each source in at most 160 bytes: the longest phrase is cut first (`pod_core::text::clip`), and the full line goes to debug. A test gives the failures of #698, of a lab and of a host whose proxy re-signs TLS, and measures the line of `DialError::Resolve`.

## Prove

```sh
cargo test -p pod-dns --all-features --lib
```

## Done

2026-11-24, 67980e7. `fold` gives one phrase (`each of N resolvers failed: CAUSE`, or `N resolvers failed, M with: CAUSE`), with no address and no `(os error N)`; `each` gives the full list at debug. `resolve_in` joins the phrases in at most 160 bytes (`fit`, `pod_core::text::clip`). The line of #698 now (195 bytes): `could not resolve nowhere.invalid: system resolver: failed to lookup address information: Try again; DNS over HTTPS: 8 resolvers failed, 4 with: could not connect: Address family not supported...`. Test: `crates/pod-dns/src/lookup.rs::a_name_that_does_not_resolve_gives_one_short_line` (failed before the fix: 472 bytes). The plant `dns-each-resolver-said-alone` patches the new `fold`. `sh scripts/agent/check.sh`: each step 0.

# T-1516: `pod-derp`: the derper tests read `PODSSH_DERP_TEST_*`, and the adoption map says that podnet has no DERP road (PodUtils/podnet#783)

**Source:** PodUtils/podnet#783 (COORD-138 of podnet, PodUtils/podnet@T-128; author MEMBER).
**Category:** chore
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The ignored tests `through_derper_*` of `crates/pod-derp/tests/derp_link.rs`
read `PODSSH_DERP_TEST_SERVER` and `PODSSH_DERP_TEST_CA`: the names of one
consumer, so another consumer cannot run them with names of its own. The
README of `pod-derp` (section "podnet" of the adoption map) says that
podnet has no DERP road; podnet takes the crate at `v0.86.0` (its T-128:
`podnet derp node`, `derp connect`, `send --derp`).

## Premise

- Read: the body of PodUtils/podnet#783; `crates/pod-derp/tests/derp_link.rs`;
  `crates/pod-derp/README.md`. No workflow of podcrates sets the two names
  (`grep -rn PODSSH_DERP .github scripts`).

## Approach

Rename the two variables to `POD_DERP_TEST_SERVER` and `POD_DERP_TEST_CA`
in the test and the README; write podnet's road in the adoption map, and
the fact of podnet about the leaf certificate of a derper
(`basicConstraints=critical,CA:FALSE`).

## Prove

```sh
cargo test -p pod-derp --all-features
```

## Done

2026-11-26. `derp_link.rs` reads `POD_DERP_TEST_SERVER` and
`POD_DERP_TEST_CA`; the README names them, the fact of the leaf
certificate, and podnet's DERP road. The tests that run with no derper
pass. Commit: see `git log` for T-1516.

# T-1432: `pod-egress`: the stand-ins of the second proxy over TLS, of a wstunnel server and of VLESS, Trojan, Shadowsocks and Wisp servers, behind the feature `standin` (PodUtils/podnet#779, ask 2; PodUtils/podnet#782, ask 2)

**Source:** PodUtils/podnet#779 (COORD-134 of podnet), ask 2; PodUtils/podnet@T-126; author MEMBER. PodUtils/podnet#782 (COORD-137 of podnet), ask 2; PodUtils/podnet@T-127; author MEMBER
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The test servers of `pod-egress` (a forward proxy over TLS, a wstunnel
server) are in its `tests/` folder, so a consumer cannot use them. podnet
wrote small stand-ins of its own for its tests
(`PodUtils/podnet:src/networks/road_stand.rs`). The ask: a feature
`standin` (as `pod-devtunnel` has) that exports a `via` stand-in (HTTP/1.1
and HTTP/2 CONNECT over TLS, with Basic) and a wstunnel stand-in (with the
path prefix), so that podnet drops its copies.

PodUtils/podnet#782, ask 2: "The tests of `pod-egress` have servers of
VLESS, Trojan, Shadowsocks and Wisp (`tests/*_support`). A consumer cannot
use them. Ask: a feature `standin` (or `pod-testkit`) with these servers,
for `[dev-dependencies]` only. podnet then drops
`src/networks/servers_stand.rs` and `src/networks/road_stand.rs`."

## Premise

- Read: `crates/pod-egress/tests/vless_support/mod.rs` (a VLESS server over
  a WebSocket and over XHTTP on HTTP/2 and HTTP/1.1, with a fixed made-up
  ID), `crates/pod-egress/tests/trojan_support/mod.rs` (Trojan in TLS and in
  a WebSocket, with its fallback), `crates/pod-egress/tests/wisp_support/mod.rs`
  (a Wisp server of version 1 and 2 that counts the credit), and the
  servers of `crates/pod-egress/tests/shadowsocks.rs` and
  `crates/pod-egress/tests/shadowsocks_2022.rs` (the specification's own
  ciphers: AES-GCM, ChaCha20-Poly1305, MD5, HKDF-SHA1, BLAKE3).
- Read: `crates/pod-egress/tests/via.rs` (the proxy over TLS: ALPN, a
  mode, Basic, HTTP/1.1's and h2's CONNECT, the bridge of a stream of
  HTTP/2) and `crates/pod-egress/tests/wstunnel.rs` (the reading of
  wstunnel 11's `handle_tunnel_request`, the answers of 9 and of another
  server, the masks, the Close).
- Read: `crates/pod-devtunnel/Cargo.toml` and
  `crates/pod-devtunnel/src/standin.rs`: the feature `standin`, a module of
  the library, and `required-features` on each test that uses it.
- The certificates of the tests come from
  `crates/pod-tls/tests/common/cert_for_test.rs`, a file of tests. The
  stand-in takes the caller's `rustls::ServerConfig`, so the library mints
  no certificate and adds no dependency.

## Approach

1. `pod_egress::standin` (feature `standin`): `standin::target` (a version
   line, then an echo); `standin::via` (`start` with a `Plan`: the ALPN,
   the `Mode`, the Basic credentials; `Seen`); `standin::wstunnel`
   (`start` with a `Wst`, over TLS or not; `Seen`); `standin::vless`,
   `standin::trojan`, `standin::wisp`, and `standin::shadowsocks` (with the
   feature `shadowsocks` too). A server of TLS takes the caller's
   `rustls::ServerConfig`. The ciphers of the Shadowsocks servers become
   optional dependencies of the feature.
2. The tests use the exported stand-ins; `tests/*_support` keep the
   certificates of the tests, the way out and the targets. The test names
   stay.
3. README of the crate; `crates/pod-egress/SOURCES` names the new place of
   the files that came from podssh.

## Prove

```sh
cargo test -p pod-egress --all-features
cargo clippy -p pod-egress --all-targets --all-features -- -D warnings
```

## Done

2026-11-26. Commit: see `git log` for T-1432.

- The feature `standin` of `pod-egress` exports `pod_egress::standin`
  (`crates/pod-egress/src/standin.rs`): `echo` and `BANNER`; `Stand<S>`
  (`port`, `seen`, `detach`); `standin::via` (a forward proxy over TLS:
  HTTP/1.1's CONNECT and h2's, `Plan { alpn, mode, credentials }`, `Mode`,
  Basic and `407`); `standin::wstunnel` (`Wst`, `Answer`: wstunnel 11, 10.0
  with the signature, 9, another server; the path prefix, the masks, the
  Close); `standin::vless` (a WebSocket at `/ws`, XHTTP on HTTP/2 and on
  HTTP/1.1, the made-up `ID`); `standin::trojan` (TLS alone and a
  WebSocket at `/tr`, the fallback, the made-up `PASSWORD`);
  `standin::wisp` (version 1 and 2, the credit counted, `grant`); and with
  the feature `shadowsocks` too, `standin::shadowsocks` (`aead`, `sip022`,
  `Spec`, `evp`, `Answer`). A server of TLS takes the caller's
  `rustls::ServerConfig`; the crate mints no certificate. AES-GCM and
  ChaCha20-Poly1305 are new optional dependencies of the feature.
- The tests of `via`, `wstunnel`, `vless`, `vmess`, `trojan`, `wisp`,
  `shadowsocks` and `shadowsocks_2022` use the exported stand-ins, with the
  same test names; `tests/*_support` keep the certificates of the tests,
  the way out and the targets. `tests/vless_support/xhttp.rs` and
  `xhttp1.rs` moved to `crates/pod-egress/src/standin/vless/`, and
  `crates/pod-egress/SOURCES` names them there.
- Commands: `cargo test -p pod-proxy -p pod-egress --all-features`: 491
  passed, 0 failed. `cargo clippy -p pod-proxy -p pod-egress --all-targets
  --all-features -- -D warnings` and `cargo fmt --all --check`: no finding.
  The plants of the moved tests (`egress-via-*`, `egress-wstunnel-*`,
  `egress-vless-*`, `egress-trojan-dial-untyped`, `egress-wisp-*`,
  `egress-shadowsocks-dial-untyped`): 10 caught, 0 missed;
  `scripts/plants/egress-via-dial-untyped.patch` now names
  `pod_core::Stage`, as `via/mod.rs` no longer imports `Stage` (the TLS
  hop moved to `pod-proxy`, T-1431). `sh scripts/plant-each.sh --apply`: 0
  stale.
- For podnet: a `[dev-dependencies]` entry
  `pod-egress = { ..., features = ["standin", "shadowsocks"] }` replaces
  `PodUtils/podnet:src/networks/servers_stand.rs` and
  `PodUtils/podnet:src/networks/road_stand.rs`. Not measured: a run of the
  tests of podnet on the exported stand-ins.

# T-1433: `pod-iroh`: an `https` proxy goes to iroh's relay dial by its address, so TLS checks the proxy's certificate for the address and not the name

**Source:** T-1431 (a finding of the work on PodUtils/podnet#779); PodUtils/podssh#381 (COORD-162 of podssh, ask 3, PodUtils/podssh@T-1097) asks the same after `v0.87.0`; `v0.88.0` has the fix.
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

After T-1431, `Proxy::parse` takes `https://HOST`, and an environment
gives such a proxy to `pod-iroh`. `relay_proxy` in
`crates/pod-iroh/src/endpoint.rs` resolves the proxy host and gives iroh
`proxy.url_at(ADDRESS)`. The fork of iroh-relay
(`vendor/iroh-relay/src/client/tls.rs`, `dial_url_proxy`) makes TLS to a
proxy whose scheme is not `http` with the server name of the URL, which is
the address, and with the relay's TLS connector. A proxy certificate for
its name fails, with words that do not name the cause.

## Premise

- Read: `crates/pod-iroh/src/endpoint.rs` (`relay_proxy`, `sendable`) and
  `vendor/iroh-relay/src/client/tls.rs` (`dial_url_proxy`).
- Not measured: a run of the iroh road through an HTTPS proxy.

## Approach

`relay_proxy` refuses a proxy of `ProxyKind::Https` with words (the iroh
road takes an `http`, `socks5` or `socks5h` proxy), as it refuses a proxy
that is not on TCP; or it gives iroh `proxy.url()` with the name and a
resolver pin. A test of `relay_proxy` with `https://proxy.example`.

## Prove

```sh
cargo test -p pod-iroh --all-features
```

## Done

2026-12-02, commit `7732632` (code) and this commit (plant). The first
option of the Approach: `proxy_url` of `crates/pod-iroh/src/endpoint.rs`
refuses a proxy of `ProxyKind::Https`, of the caller or of an environment,
before it resolves the proxy: "https://proxy.example:443: the iroh road
takes an http, socks5 or socks5h proxy, not an https proxy; use the relay
road, which makes TLS to an https proxy" (in `BindError::Proxy`). The
second option does not do the work: iroh makes TLS to the proxy with the
TLS connector of the relay (`ca_tls_config`, the relay's trust or the
caller's `relay_tls`), and iroh's HTTPS probe of the relays gives the URL
to reqwest. A proxy of its own trust, as `Dialer::with_proxy_tls` gives
the relay road, needs a second TLS connector through iroh's endpoint,
which the fork of iroh-relay alone cannot give. The README row of
`Options::proxy` says the refusal. Test
`tests/proxy_env.rs::an_https_proxy_is_refused_with_its_reason`
(`ProxyChoice::Via` and `ALL_PROXY`); plant
`iroh-t1433-https-proxy-by-address` (the refusal off: the bind tries to
resolve `proxy.example`, and the test fails). `cargo test -p pod-iroh
--all-features` and clippy pass.

# T-1505: `pod-acme`: the contacts of the account, sent in newAccount, a refused contact named

**Source:** PodUtils/podnet#780 (COORD-135 of podnet), ask 1; PodUtils/podnet@T-129; author MEMBER.
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The text of the ask: "`Client::account` sends `termsOfServiceAgreed` only, and `Acme::new` takes no contact. A CA (Let's Encrypt) sends the warnings of expiry and of revocation to the contact of the account. podnet cannot give `--acme-email`. Ask: an optional list of contacts (`mailto:` URIs, RFC 8555 section 7.3) on `Acme::new` or on the account step, sent in `newAccount`. A contact that the CA refuses (`invalidContact`, `unsupportedContact`) gives a failure that names the contact." podnet adds `--acme-email` at the tag that has this ask.

## Premise

- Read: `crates/pod-acme/src/client.rs` (`Client::account` sends `{"termsOfServiceAgreed": true}` alone), `crates/pod-acme/src/lib.rs` (`Acme::new`, `Acme::obtain`), `crates/pod-acme/src/failed.rs`; RFC 8555, sections 6.7 (`invalidContact`, `unsupportedContact`), 7.3 (`contact`) and 7.3.2 (the update of an account).
- Read: `PodUtils/podnet:crates/podnet-serve/src/acme.rs` at its default branch: it calls `Acme::new` and matches each variant of `Failed` in `failure`. A new variant of `Failed` breaks its build.
- An account that exists keeps its contacts at newAccount (RFC 8555, section 7.3.1): a contact that a user adds later needs an update of the account.

## Approach

1. `contact::Contact` (crate root `Contact`): `parse` of a `mailto:` URI and `mailto` of an address; each checks one address, no `,`, no `?` header, no `%`, the characters of RFC 5322 atext, a domain of DNS labels, at most 254 characters; a refusal names the contact.
2. `Acme::with_contacts(Vec<Contact>)` and the field `Acme::contacts` (a builder: `Acme::new` does not change); `Client::contacts`. `Client::account` sends `contact`; on 200 (the account exists) with other contacts, it posts the update to the account URL.
3. A refusal of type `invalidContact` or `unsupportedContact` names the contact (the one that the problem names, else each), as `Failed::Ca`.
4. Unit tests of the check and of the refusal; the whole order against the stand-in of T-1506.

## Decision

No new variant of `Failed`: podnet's `failure` matches each variant, and a new one breaks its build. The CA's refusal of a contact is `Failed::Ca` (`Origin`/`Unavailable`, exit 69 in podnet), with the contact in its words. A bad contact is refused before the request by `Contact::parse` and `Contact::mailto`, whose `String` error the consumer maps to a usage error.

## Prove

```sh
cargo test -p pod-acme --all-features
sh scripts/plant-each.sh net780-t1505-contact-not-sent net780-t1505-contact-two-addresses
```

## Done

2026-11-26. Commit: see `git log` for T-1505.

- `contact::Contact` (crate root `Contact`): `parse("mailto:ADDR")` (the scheme in any case, kept in lower case), `mailto("ADDR")`, `as_str`, `address`, `Display`; `MAX_ADDRESS` (254). A refusal reads `the contact "TEXT": WHY`, for example `give one address alone: a contact has no ','`, `a contact has no header: remove '?' and the text after it`, `the character '%' is not allowed before '@'`.
- `Acme::with_contacts(Vec<Contact>)` and the field `Acme::contacts` (none by default); `Client::contacts`. `Client::account` sends `contact` with `termsOfServiceAgreed`; on 200 (the account exists) whose account object holds other contacts, it posts `{"contact": [...]}` to the account URL. With no contact, nothing is sent and the account keeps its contacts.
- A refusal of type `invalidContact` or `unsupportedContact` is `Failed::Ca` with the words "the account: the CA refuses the contact mailto:ADDR: invalidContact: DETAIL" (the contact that the detail names, else the one contact, else "one of the contacts A, B"). The line `acme.account` of a new account ends with ", contact mailto:ADDR".
- Tests: `contact::tests::a_mailto_uri_of_one_address_is_a_contact`, `contact::tests::a_contact_that_a_ca_refuses_is_refused_by_name_before_the_request`, `client::tests::a_contact_that_the_ca_refuses_is_named_in_the_failure`, `client::tests::an_account_holds_its_contacts_in_any_order`; against the stand-in of T-1506: `one_whole_order_gives_a_chain_of_the_ca_and_the_account_has_its_contact`, `a_contact_that_the_ca_refuses_ends_the_order_with_a_failure_that_names_it`, `an_account_that_exists_takes_the_contacts_that_the_user_adds_later` (`crates/pod-acme/tests/standin.rs`).
- Plants: `net780-t1505-contact-not-sent` (the account step sends no contact) and `net780-t1505-contact-two-addresses` (a `,` passes the check); each caught.
- podnet: no change to build at the tag (no new variant of `Failed`, `Acme::new` as before). For `--acme-email`: `Contact::mailto(email)` (its error is a usage error, exit 64), then `Acme::new(...)?.with_contacts(vec![contact])`.

# T-1506: `pod-acme`: a stand-in of an ACME CA behind the feature `standin`

**Source:** PodUtils/podnet#780 (COORD-135 of podnet), ask 2; PodUtils/podnet@T-129; author MEMBER.
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The text of the ask: "The crate has no stand-in of a CA. podnet tests the kept certificate, the modes, the challenge on the listener and a failed first order, but not one full order in `cargo test`. podnet runs Pebble in `live.yml` for the full order. Ask: a stand-in of a directory, an account, an order, a TLS-ALPN-01 challenge (the stand-in connects to the listener of the caller with ALPN `acme-tls/1` and checks the certificate of RFC 8737), a finalization and a certificate, behind a feature (`standin`), as `pod-derp` and `pod-egress` do. A consumer turns it on in `[dev-dependencies]` only." T-129 of podnet stays partial until its live step with Pebble passes.

## Premise

- Read: the stand-ins of `crates/pod-devtunnel/src/standin.rs` and `crates/pod-cloudflare/src/standin.rs` (a test CA of rcgen, TLS on the provider of the caller), the server of `crates/pod-tls/src/server.rs` and its `Served`, the request head of `pod_proxy::http::request`; RFC 8555, sections 6, 7.1 to 7.4 and 7.4.2; RFC 8737, sections 3 and 4.
- No test of podcrates runs a whole order (T-637: Pebble in CI, open).
- `rcgen` has no crypto feature here: each signature of the test CA is the P-256 `Key` of the crate. x509-parser has no `verify` feature: the stand-in checks the signature of a CSR with `p256`.

## Approach

1. The feature `standin` (tokio `net`, `io-util`, `rt`, `sync`). `src/standin.rs` with `Plan`, `Seen`, `Standin` (`start(provider, plan)`, `directory`, `ca_pem`, `trust`, `http`, `seen`), and the modules `ca`, `serve`, `signed`, `flow`, `validate`, each under 500 lines.
2. The checks of a CA: the JWS (ES256, its signature, the nonce, the `url`, `jwk` for newAccount alone, the `kid` of a known account), each object of its own account, the contacts (`unsupportedContact`, `invalidContact` for a contact that the plan names), the order state (`orderNotReady`), the CSR (its signature, its names, a key that is not the account's), TLS-ALPN-01 of RFC 8737 (ALPN `acme-tls/1` alone and chosen, SNI, one dNSName, a critical `acmeIdentifier` with the SHA-256 of the key authorization), and a chain signed by its test CA.
3. Tests (`tests/standin.rs`, `tests/standin_checks.rs`, feature `standin`): one full order through `Acme::obtain`, the refused contact, the update of the contacts, and a refusal of each check. Plants: the stand-in skips the `acmeIdentifier` check, the client omits it, the stand-in skips the JWS signature.

## Prove

```sh
cargo test -p pod-acme --all-features --test standin --test standin_checks
sh scripts/plant-each.sh net780-t1506-standin-skips-identifier net780-t1506-challenge-no-identifier net780-t1506-standin-skips-signature
```

## Done

2026-11-26. Commit: see `git log` for T-1506.

- The feature `standin` (tokio `net`, `io-util`, `rt`; no new dependency). `standin::Standin` (`start(provider, plan)` on the caller's runtime and provider, `directory`, `ca_pem`, `trust()`, `http()`, `seen()`; the task ends at its drop), `Plan { validate_at, refused_contacts, bad_nonces, days }` (`Plan::new(validate_at)`), `Seen { accounts, refusals, validations, issued, bad_nonces }`; the modules `ca` (the test CA: rcgen with the crate's P-256 `Key`; a CSR checked by x509-parser and `p256`), `serve` (HTTPS, HTTP/1.1 with keep-alive), `signed` (the JWS checks, `Problem`), `flow` and `flow/orders` (the resources), `validate` (TLS-ALPN-01: `validate`, `check_certificate`, `ACME_IDENTIFIER`). The largest file has 340 lines.
- The checks: ES256 and its signature, a nonce that the stand-in gave and no request used, the `url`, `jwk` at newAccount alone, the `kid` of a known account, the type `application/jose+json`; the terms; each contact (`unsupportedContact`, `invalidContact`, and `invalidContact` for each contact of the plan); the owner of each object; DNS names alone and no wildcard (`rejectedIdentifier`); `orderNotReady`; the CSR (its signature, its names against the order, a P-256 key that is not the account's: `badCSR`); TLS-ALPN-01 in a task after the client's POST (ALPN `acme-tls/1` alone and chosen, the name as SNI, one dNSName, one critical `acmeIdentifier` with the SHA-256 of the key authorization; the handshake signature checked with the key of the certificate, as webpki does not read a certificate with a critical acmeIdentifier). The authorization lists `http-01` too, and refuses it.
- Tests (`crates/pod-acme/tests/standin.rs`, `crates/pod-acme/tests/standin_checks.rs`, each with `need_loopback!`): `one_whole_order_gives_a_chain_of_the_ca_and_the_account_has_its_contact` (two good nonces refused and sent again, the chain verified for the name against the test CA alone, a second order on the same account), `the_stand_in_refuses_a_certificate_of_tls_alpn_01_that_rfc_8737_does_not_allow`, `the_stand_in_checks_each_jws_as_a_ca_does`, `the_stand_in_issues_for_a_csr_of_the_names_of_the_order_and_a_key_of_its_own`.
- `cargo test -p pod-acme --all-features`: 30 unit tests, 3 in `standin`, 3 in `standin_checks`, all passed. `cargo clippy -p pod-acme --all-targets` with `--all-features` and with no feature, `-D warnings`: clean. `cargo fmt --all --check`: clean.
- Plants: `net780-t1506-standin-skips-identifier` (the stand-in skips the digest of the acmeIdentifier), `net780-t1506-challenge-no-identifier` (the client's certificate has no acmeIdentifier: the whole order fails), `net780-t1506-standin-skips-signature` (the stand-in takes a JWS whose signature does not verify); each caught.
- podnet: `pod-acme = { git = "https://github.com/PodUtils/podcrates", tag = "vX.Y.Z", features = ["standin"] }` in the `[dev-dependencies]` of `podnet-serve`; a test binds its listener (`acceptor` with `HTTP1` and `ACME_TLS_1`, `serve_tls`), starts `Standin::start(provider, Plan::new(listener_addr))`, and gives `Standin::directory` and `Standin::http()` to `acme::open`.
- Not done: a whole order against Pebble in podcrates stays T-637.

# T-1525: `pod-egress`: a Wisp road that opens a new connection on the next dial after its connection ended, with a bound on the tries and a backoff (PodUtils/podnet#782, ask 1)

**Source:** PodUtils/podnet#782 (COORD-137 of podnet), ask 1; PodUtils/podnet@T-127; author MEMBER
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

PodUtils/podnet#782, ask 1: "`wisp::Wisp` ends with its WebSocket (Gone,
Failed, or a CLOSE on stream 0). A long run needs a road that keeps its URL
and `Connect` and opens a new connection when the old one ended, or
`Wisp::is_open()`. podnet holds one retry in
`src/networks/servers/wisp.rs` (`Held`) and drops it at the tag that has
this."

`wisp::Road` holds one `Wisp`. After the end of its WebSocket, each dial
fails, and a consumer cannot see the end before a dial.

## Premise

- Read: `crates/pod-egress/src/wisp/mod.rs` (`Wisp`, `Road`) and
  `crates/pod-egress/src/wisp/mux.rs` (`Streams::gone`: the end of the
  connection, set before each stream ends).
- Read: `PodUtils/podnet:src/networks/servers/wisp.rs` (`Held`: a road
  under a lock, forgotten when a dial fails with `Gone`, `Failed` or
  `Refused`, then one new connection).
- Read: `crates/pod-core/src/backoff.rs` (`backoff(retry)`: 1 s, 2 s, 4 s
  to 30 s, each scaled by a random factor).

## Approach

1. `Wisp::is_open()`: false once the connection ended.
2. `wisp::Reopening`: a `pod_core::Dial` that keeps the URL, the `Connect`
   and the end of input. A dial takes the open connection, or opens a new
   one. No task opens a connection with no dial. A dial makes `TRIES`
   connections at most, with `pod_core::backoff` between two, before its
   deadline. A failure that a new try cannot change (a refusal of the
   server, a usage error) stops the tries. After a dial that found no
   connection, the next dial before the end of the backoff fails at once
   with the same words. A stream whose connection ended under it is tried
   one more time on a new connection.
3. The stand-in of Wisp gains `Stand::end_all`, which closes each
   WebSocket. Tests: a new connection after the end, one connection for
   many dials, the bound on the tries, the quiet time.

## Prove

```sh
cargo test -p pod-egress --all-features --test wisp_more
cargo clippy -p pod-egress --all-targets --all-features -- -D warnings
```

## Done

2026-11-26. Commit: see `git log` for T-1525.

- `Wisp::is_open()`: false once the WebSocket closed or failed, or the
  server closed stream 0 (`crates/pod-egress/src/wisp/mux.rs`, `is_open`).
- `wisp::Reopening` (`crates/pod-egress/src/wisp/reopen.rs`): `new(url,
  connect, at_end)`, `connect(..)` (the first connection at once),
  `with_tries`, `shown`, `is_open`, `opened`; a `pod_core::Dial`. A dial
  takes the open connection or opens a new one; `TRIES` (3) connections at
  most for one dial, `pod_core::backoff` between two, within the deadline;
  a failure of a class other than unavailable, timeout or temporary stops
  the tries; a dial in the backoff after a failed dial fails at once with
  the last words and "(no new connection to the Wisp server within N s)";
  a stream whose connection ended under it is tried once more. No task
  opens a connection with no dial.
- The stand-in: `standin::wisp::Stand::end_all`.
- Tests: `tests/wisp_more.rs`,
  `a_reopening_road_opens_a_new_connection_on_the_next_dial_after_the_end`,
  `a_dial_opens_a_bounded_number_of_connections_and_the_next_dial_waits_for_the_backoff`,
  `a_refused_credential_is_not_tried_again`; the unit test
  `only_a_server_that_was_down_or_slow_is_tried_again`. Plants:
  `scripts/plants/egress-wisp-reopen-kept.plant`,
  `scripts/plants/egress-wisp-reopen-unbounded.plant`.
- `cargo test -p pod-egress --all-features`: each target passes (unit 165,
  `wisp_more` 5, `wisp` 10). `cargo clippy -p pod-egress --all-targets
  --all-features -- -D warnings`: clean.
- podnet can drop `Held` and `connection_ended` of
  `src/networks/servers/wisp.rs`: `Reopening::connect` gives the road and
  `opened()` the status.

# T-1526: `pod-egress`: a Shadowsocks node that a key file builds whole (an Outline key with a `wss://` URL), and the salt prefix of Outline's keys (PodUtils/podnet#782, ask 3)

**Source:** PodUtils/podnet#782 (COORD-137 of podnet), ask 3; PodUtils/podnet@T-127; author MEMBER
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

PodUtils/podnet#782, ask 3: "Shadowsocks over a WebSocket (Outline) from a
key file: a `Node` that a key file builds whole, with the `wss://` URL and
its secret path, so the path stays out of argv."

`shadowsocks::access_key` reads the body of an Outline key, but a caller
must read the file itself, and `Node` has no `Display`. Outline's keys can
carry a salt `prefix` (in the YAML of a dynamic key, or as `prefix=` in an
`ss://` link): `access_key` refuses it, and `Node::parse` drops it with no
word, so the stream goes with no disguise.

## Premise

- Read: `crates/pod-egress/src/shadowsocks/key.rs` (`access_key`: an
  `ss://` link, SIP008's JSON, Outline's YAML with a `websocket`
  endpoint), `crates/pod-egress/src/shadowsocks/uri.rs` (`Node`, `shown`)
  and `crates/pod-egress/src/shadowsocks/open.rs` (the salt goes first).
- Read: Outline's documents, "Disguise Connections with Prefixes"
  (developer.getoutline.org/vpn/advanced/prefixing): the prefix is the
  first bytes of the salt, at most 16 bytes; in YAML each code point
  U+0000 to U+00FF is one byte; in an `ss://` link it is the URL-encoded
  UTF-8 of the same code points.
- Read: `crates/pod-core/src/files.rs` (`read_private_up_to`: a regular
  file of this user that nobody else can read).

## Approach

1. `shadowsocks::key_file(path)`: the node of a private file, as
   `access_key` reads its body. A failure names the file and never its
   text.
2. `impl Display for Node`: `shown()`, which shows no password and no path
   of a WebSocket.
3. The prefix: `Node::prefix()`, read from `prefix` of a key and from
   `prefix=` of an `ss://` link; the salt of each stream starts with it.
   A prefix leaves 8 random bytes of the salt at least, and is 16 bytes at
   most. `Node::to_uri` writes it back.

## Prove

```sh
cargo test -p pod-egress --all-features --test shadowsocks_outline
cargo test -p pod-egress --all-features --lib shadowsocks
```

## Done

2026-11-26. Commit: see `git log` for T-1526.

- `shadowsocks::key_file(path)`: the node of an access key in a private
  file (`pod_core::files::read_private_up_to`, 64 KiB at most); a failure
  names the file and never its text. `impl Display for Node` (`shown()`).
- `shadowsocks::prefix` (`from_text`, `to_url_text`, `check`, `salt`,
  `MAX_PREFIX`, `MIN_RANDOM`), `Node::with_prefix` and `Node::prefix`: the
  prefix of Outline's YAML, of SIP008's JSON and of `prefix=` in an `ss://`
  link goes first in each stream's salt; at most 16 bytes, and 8 bytes of
  the salt stay random. `Node::to_uri` writes it back. The reader of YAML
  takes merge keys (`<<`), as Outline's example of a prefix has them.
- Tests: `tests/shadowsocks_outline.rs`,
  `a_key_file_builds_the_whole_node_and_no_line_shows_its_path_or_secret`,
  `a_key_file_that_others_can_read_is_refused`,
  `a_prefix_goes_first_in_the_salt_and_the_server_reads_the_stream`,
  `a_prefix_that_leaves_too_few_random_bytes_is_refused`; the unit tests
  `a_merge_key_takes_the_keys_of_its_mapping_and_the_own_keys_win`,
  `a_prefix_is_a_byte_for_each_code_point_and_its_url_text_is_outline_s`,
  `the_salt_starts_with_the_prefix_and_keeps_eight_random_bytes`. Plant:
  `scripts/plants/egress-shadowsocks-prefix-unsent.plant`.
- `cargo test -p pod-egress --all-features`: each target passes
  (`shadowsocks_outline` 4, `shadowsocks` 10). Clippy: clean.

# T-1527: `pod-egress`: the password extension of Wisp v2, from a secret of the caller (PodUtils/podnet#782, ask 4)

**Source:** PodUtils/podnet#782 (COORD-137 of podnet), ask 4; PodUtils/podnet@T-127; author MEMBER
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

PodUtils/podnet#782, ask 4: "The crate refuses a server that asks for a
password. Ask: send it from a secret of the caller."

## Premise

- Read: MercuryWorkshop/wisp-protocol:protocol.md (branch v2), "0x02 -
  Password Authentication": the server's metadata is one byte, whether the
  password is required; the client's metadata is the length of the user
  name (one byte), the user name, then the password to the end, each UTF-8.
  A wrong user name or password is a CLOSE 0xc0 on stream 0, then the
  Close of the WebSocket. "If either key or password auth is required, the
  client must prompt the user for their credentials."
- Read: `crates/pod-egress/src/wisp/handshake.rs` (`answer` refuses a
  server that requires a password or a key).

## Approach

1. `wisp::Login` (`new`, `parse` of `USER:PASSWORD`): no `Debug` and no
   line shows the password; it is zeroed on drop.
2. `Connect::login`: when the server lists the extension, this side's
   INFO carries it. A server that requires it, with no login, is refused
   as before. A login goes over `wss://` only, or to the loopback.
3. A CLOSE 0xc0, 0xc1 or 0xc2 on stream 0 is a refusal of the credential
   (stage relay, class refused).
4. The stand-in of Wisp gains `Speaks::Password`, a server that asks for a
   password and refuses a wrong one.

## Prove

```sh
cargo test -p pod-egress --all-features --test wisp_more
cargo test -p pod-egress --all-features --lib wisp
```

## Done

2026-11-26. Commit: see `git log` for T-1527.

- `wisp::Login` (`new`, `parse`, `user`; `MAX_USER`), `Connect::login`,
  `answer(info, login)`: the password extension goes where the server
  lists it; a server that requires it with no login is refused as before;
  a login goes over `wss://` alone, or to the loopback (else a
  `ConnectError::Config` before the dial). The `Debug` of `Login`,
  `Connect` and of an `Extension` 0x02 shows no password; the metadata is
  zeroed once it is encoded.
- `Reason::WRONG_PASSWORD`, `WRONG_SIGNATURE`, `NO_CREDENTIAL`,
  `is_credential`; `WispError::Refused` of these is stage relay, class
  refused.
- The stand-in: `standin::wisp::Speaks::Password { user, password,
  required }`, `Seen::logins`.
- Tests: `tests/wisp_more.rs`,
  `a_server_that_asks_for_a_password_takes_the_login_and_refuses_a_wrong_one`,
  `an_optional_password_is_not_needed_and_a_login_goes_over_wss_alone`; the
  unit tests
  `a_login_goes_where_the_server_lists_the_password_extension_and_nowhere_else`,
  `a_bad_login_is_refused_and_no_message_or_debug_holds_the_password`.
  Plant: `scripts/plants/egress-wisp-password-unsent.plant`.
- `cargo test -p pod-egress --all-features`: each target passes. Clippy:
  clean.

# T-1978: `pod-egress`: the Wisp stand-in registers a connection after its CONTINUE, so `Stand::end_all` can miss it and `wisp_more` fails on a busy runner

**Source:** `ci` run 47128586604 at `551e554` (push, 2026-12-03), job `test` (144331707173), `cargo test -p pod-egress --all-features --test wisp_more`.
**Category:** defect
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The job `test` of `ci` run 47128586604 failed:

```text
thread 'a_reopening_road_opens_a_new_connection_on_the_next_dial_after_the_end'
panicked at crates/pod-egress/tests/wisp_more.rs:95:9:
the end of both connections: not within 30s
test result: FAILED. 4 passed; 1 failed
```

Line 95 is the `until` after `stand.end_all()`. The push changed no file
of `pod-egress`. The full local check of the same tree passed. CI runs the
tests as a normal user, on a busy runner.

## Premise

- Read: the log of the job 144331707173 (`gh api`).
- Read: `crates/pod-egress/src/standin/wisp.rs` (`serve`): the stand-in
  sends its CONTINUE on stream 0, then adds the connection to `conns`.
  `Stand::end_all` closes only the connections in `conns`.
- Read: `crates/pod-egress/src/wisp/handshake.rs`: `Wisp::connect`
  returns when the CONTINUE on stream 0 comes. So the test can call
  `end_all` before the stand-in task adds the `plain` connection. Then
  `plain` stays open, and the `until` fails after 30 s.
- Read: the Wisp client reads its upgrade with `pod-ws`, not with
  `pod_core::http1::Exact` or `read_head_exact`; the change of the push is
  not in the path of this test.
- Measured: a pause of 200 ms in the stand-in between its CONTINUE and
  the registration makes the test fail with the same text at each run.
  With the registration before the CONTINUE and the same pause, the five
  tests of `wisp_more` pass.
- Not measured: the failure on this host under load with no pause.

## Approach

1. Reproduce: a pause in the stand-in between the CONTINUE and the
   registration makes the test fail at each run.
2. The stand-in adds the connection to `conns` before it sends its
   CONTINUE on stream 0: a client that holds an open connection is then
   always in `conns`.
3. The test keeps what it proves: both connections end after `end_all`,
   and the next dial opens a third connection.

## Prove

```sh
cargo test -p pod-egress --all-features --test wisp_more
cargo clippy -p pod-egress --all-targets --all-features -- -D warnings
```

## Done

2026-12-03. Commit: see `git log` for T-1978.

- `crates/pod-egress/src/standin/wisp.rs` (`serve`): the stand-in adds
  the connection to `conns` before it sends its CONTINUE on stream 0. The
  test `a_reopening_road_opens_a_new_connection_on_the_next_dial_after_the_end`
  of `tests/wisp_more.rs` does not change, and it proves the same.
- The cause is the stand-in, not `Reopening` or `Wisp`, and not
  `pod-core`.
- The test binary of `wisp_more`, 50 runs as the user nobody with
  `--test-threads=16` and 8 busy loops of CPU: 50 passed.
- `cargo test -p pod-egress --all-features`: each target passes.
  `cargo clippy -p pod-egress --all-targets --all-features -- -D
  warnings`: clean. The five plants of Wisp still apply.

# T-1528: `pod-egress`: a wait for the answer of a VLESS server that does not delay a protocol where the client speaks first (PodUtils/podnet#782, ask 5)

**Source:** PodUtils/podnet#782 (COORD-137 of podnet), ask 5; PodUtils/podnet@T-127; author MEMBER
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

PodUtils/podnet#782, ask 5 (optional): "A wait for the answer of the
server that does not delay a protocol where the client speaks first, so
that a refused ID can be a failure of the dial, not of the first read."

The answer of a VLESS server comes with the first bytes of the target
(Xray-core flushes its answer with the first write). Where the client
speaks first, no answer comes before the client writes. `vless::Dial`
waits `answer` for it; podnet sets `answer: Duration::ZERO` and
`silence_is_ready: true`, so that a pipe is not delayed, and a refused ID
is then the failure of the first read.

## Premise

- Read: `crates/pod-egress/src/vless/mod.rs` (`open_as`: the wait for the
  answer, `silence_is_ready`) and `crates/pod-egress/src/vless/header.rs`
  (`Answered`).
- Read: `PodUtils/podnet:src/networks/servers/vless.rs` (`answer:
  Duration::ZERO`).
- Not measured: the time from the request to the end of the session at a
  server that refuses the ID.

## Approach

1. A server that refuses the ID ends the session, or sends its fallback,
   one round trip after the request. The dial measures the round trip of
   its last step (the upgrade, or the first HTTP answer of XHTTP).
2. `Dial::answer_wait`: a wait of a number of those round trips (bounded
   by `answer`), after which silence is a stream to take. An end or bytes
   of another protocol in that wait fail the dial.

## Decision

Left open: the wait needs the round trip of the last step of each
transport, and `pod_ws::url::dial` and the XHTTP modes do not give it. The
first step is a measurement of that round trip in `pod-ws`, a shared part.
Until then, podnet keeps `answer: Duration::ZERO`, and a refused ID is the
failure of the first read, in the words of `vless::ENDED`.

## Prove

```sh
cargo test -p pod-egress --all-features --test vless
```

## Done

2026-12-02, commit `c27dde4`. `vless::AnswerWait` (`Bound`, the default
wait of `answer`; `Open`) and `Dial::answer_wait`: with `Open` and
`silence_is_ready`, the wait for the answer is the time of the whole open
(TCP, TLS, the upgrade or the first HTTP answer), at least
`OPEN_WAIT_FLOOR` (250 ms) and at most `answer` (`vless::answer_wait`).
The Decision above is wrong in one point: no round trip of each step is
needed. The request goes at the end of the open, a refusal comes one round
trip after it, and an open takes two round trips or more (call C1068).
Trojan and VMess share `Dial` and take the same wait. podnet sets
`answer: vless::ANSWER_WAIT`, `silence_is_ready: true` and
`answer_wait: AnswerWait::Open`: a refused ID is `VlessError::Ended` at the
dial. Test `a_pipe_that_waits_one_open_fails_a_refused_id_and_takes_a_silent_target_soon`
(over a WebSocket and XHTTP packet-up, with a bound of 10 s: the silent
target gives the stream in less than 5 s, and a wrong ID fails the dial);
`cargo test -p pod-egress --all-features`: each target passed; clippy
clean. Plant `egress-vless-open-wait-none` caught. A breaking change of
`Dial` (`docs/releases/v0.88.0.md`).

# T-1531: `pod-egress`: a parser of a Trojan request on the accept side (PodUtils/podnet#785, ask 1)

**Source:** PodUtils/podnet#785 (COORD-140 of podnet), ask 1; PodUtils/podnet@T-295; author MEMBER
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

PodUtils/podnet#785, ask 1: "A Trojan service at a peer waits: the feature
`trojan` has the client side only (`trojan::request` builds a request;
`answer` is private). podnet does not write a codec that the crate holds.
Ask: a parser of a Trojan request." The parser compares the 56 hex bytes of
SHA-224 in constant time, reads the command, the address and the port, and
tells "not this password" from "not a Trojan request", so that a server can
give its fallback answer.

## Premise

- Read: the protocol page of trojan-gfw and Xray-core
  `proxy/trojan/protocol.go`: the request is the hash, CRLF, the command
  (`0x01` CONNECT, `0x03` UDP ASSOCIATE), the address as SOCKS5 writes it
  (types 1, 3 and 4), the port, CRLF.
- Read: `crates/pod-egress/src/trojan/request.rs` (the client's writer) and
  `crates/pod-egress/src/standin/trojan.rs` (a reader for the stand-in,
  which stays: its feature does not turn on `trojan`).
- `pod_testkit::vectors::TROJAN` holds three published requests.

## Approach

1. `trojan::address` (private): `write` and `read` of the SOCKS5 address,
   used by the client's `request` and by the parser: one codec.
2. `trojan::accept::parse(buf, &Password) -> Result<Option<Request>,
   RequestError>`: `None` while the bytes are too short; `Request {
   command, host, port, used }`; `RequestError::WrongPassword` and
   `RequestError::NotTrojan(Malformed)`. `MAX_REQUEST` (320) bounds the
   request; a name has 1 to 255 bytes.
3. `Password::matches`: the compare of the hash, in constant time.
4. The fuzz target `trojan_request_accept` (feature `fuzzing` turns on
   `trojan`).

## Prove

```sh
cargo test -p pod-egress --all-features trojan
cargo test -p podcrates-fuzz
sh scripts/plant-each.sh egress-trojan-accept-password-unchecked
```

## Done

2026-11-26. Commit: see `git log` for T-1531.

- `trojan::accept::{parse, Request, Command, RequestError, Malformed,
  MAX_REQUEST}`; `Password::matches` (constant time). The client's
  `request` and the parser share `trojan::address`. The stand-in of Trojan
  reads its request with `accept::parse`; the feature `standin` turns on
  `trojan`.
- The fuzz target `trojan_request_accept` with its seeds; the feature
  `fuzzing` turns on `trojan`.
- Tests: the unit tests of `trojan::accept` (the vectors of
  `pod_testkit::vectors::TROJAN` parse back and each prefix gives `None`;
  a wrong password; a bad command, address type and name; a missing CRLF;
  the longest request; the compare). Plant:
  `scripts/plants/egress-trojan-accept-password-unchecked.plant`.
- `cargo test -p pod-egress --all-features`: each target passes (172 unit
  tests). Clippy and doc: clean.

# T-1532: `pod-egress`: the accept-side API of Shadowsocks: `Decoder::salt` and the docs of `parse_address` and `Decoder::new` (PodUtils/podnet#785, ask 2)

**Source:** PodUtils/podnet#785 (COORD-140 of podnet), ask 2; PodUtils/podnet@T-295; author MEMBER
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

PodUtils/podnet#785, ask 2 (minor): "`parse_address` says 'for the tests' in
its doc, and `Decoder::new` does not say that it is the accept side. Ask:
document both as API of the accept side, and add `Decoder::salt()`, so that
a server puts the salt of the request in its replay window without reading
the first bytes itself."

## Premise

- Read: `crates/pod-egress/src/shadowsocks/codec.rs` (`Decoder` takes the
  salt from the first bytes of the stream and keeps no copy of it) and
  `crates/pod-egress/src/replay.rs` (`ReplayWindow::admit`).

## Approach

1. `Decoder::salt() -> Option<&[u8]>`: the peer's salt once its bytes came.
2. The docs of `Decoder`, `Decoder::new` and `parse_address` name the accept
   side.

## Prove

```sh
cargo test -p pod-egress --all-features --test shadowsocks
```

## Done

2026-11-26. Commit: see `git log` for T-1532.

- `Decoder::salt()`; the docs of `Decoder`, `Decoder::new` and
  `parse_address` name the accept side.
- Test: `tests/shadowsocks.rs`,
  `the_decoder_of_the_accept_side_gives_the_salt_that_the_encoder_wrote_and_the_target`
  (the salt of the decoder equals the salt that the encoder of each vector
  wrote; the replay window refuses it twice).
- `cargo test -p pod-egress --all-features`: each target passes.

# T-1681: `pod-derp`: `far::home` tries each DERP server after a failure of the proxy hop, and gives each cause again (PodUtils/podnet#800, ask 2)

**Source:** PodUtils/podnet#800 (COORD-142 of podnet, PodUtils/podnet@T-623 and PodUtils/podnet#789), ask 2.
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`far::home` loops through each DERP server after a failure of the proxy
hop, and gives an ungrouped `Vec<String>`. The ask: stop after the first
failure that says the proxy cannot be reached, and group the causes that
come again.

## Premise

- Read: the body of PodUtils/podnet#800.
- Not read: `crates/pod-derp/src/far.rs`.

## Approach

A test with a proxy that refuses: one try and one cause. Fix the loop.
Answer PodUtils/podnet#800 with the tag.

## Prove

```sh
cargo test -p pod-derp --all-features
```

## Done

2026-12-02, commit 876bcc6. `far::home` and `servers::home` end the
search at the first failure of the proxy itself, in a probe or in the dial
of the handshake (`DialError::at_proxy` of `pod-proxy`: the setting, the
connection, the protocol, the command or the time limit of the proxy; a
refusal of one target is not), and add the note "N other servers not
tried: each one goes through the same proxy". The causes are grouped
(`servers::Misses`, `pod_proxy::grouped_texts`): `SERVER: CAUSE`, or
`N servers (A, B, ...): CAUSE`. A probe of `far::home` gives an error that
is `Into<servers::Unanswered>` (`why`, `at_proxy`); a `String` stays
accepted. `servers::answers` gives `Unanswered` with the flag of the
proxy. Tests (`crates/pod-derp/tests/derp_home.rs`):
`a_proxy_that_refuses_ends_the_search_after_one_probe`,
`a_proxy_that_refuses_the_handshake_ends_the_search`,
`a_cause_that_comes_again_is_said_once_with_its_servers` (3 passed);
`pod_proxy` `error::tests::a_failure_of_the_proxy_itself_is_told_from_a_refusal_of_a_target`.
Plant `derp-home-tries-each-after-the-proxy` is caught (run by hand);
`derp-home-stops-at-refusal` follows the new loop and is caught.
`cargo test -p pod-derp --all-features`: each target passed.

# T-1691: `pod-egress`: `ForwarderError::line` carries "(os error N)" (PodUtils/podssh#368, ask 1)

**Source:** PodUtils/podssh#368 (COORD-155 of podssh, its ninth black-box pass; PodUtils/podssh@T-1049), ask 1.
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The line of a forwarder that cannot be reached carries Rust's " (os error
N)", for example "could not reach the proxy 127.0.0.1:1: Connection
refused (os error 111)", four times in podssh's line "no forwarder
carried the pipe". podssh removes it where it builds that line. The ask:
plain words at the source, as COORD-154 asked of `pod-relay`.

## Premise

- Read: the body of PodUtils/podssh#368.
- Not read: `ForwarderError::line` of `pod-egress`; the plain words of
  T-1421 in `pod-core`.

## Approach

Use the plain words of an `io::Error` that `pod-core` has (T-1421) in
`ForwarderError::line`, with a test of a refused connect. Answer
PodUtils/podssh#368 with the tag.

## Prove

```sh
cargo test -p pod-egress --all-features
```

## Done

2026-12-02. Commit: see `git log` for T-1691.

- Changed text for consumers: `ForwarderError::line` gives the words of
  the system with no " (os error N)" (`pod_core::text::plain` of the
  line), for example "the forwarder ws://127.0.0.1:1/: could not connect
  to 127.0.0.1:1: Connection refused". The error keeps its typed cause.
- The same defect, fixed in place: `WstunnelError::line`,
  `VmessError::line`, `VlessError::line`, `TrojanError::line` and
  `shadowsocks::OpenError::line` said a `DialError` with its code too.
- Tests: `a_refused_connect_says_the_words_of_the_system_alone`
  (`crates/pod-egress/tests/forwarder.rs`, a real refused connect);
  `crates/pod-egress/tests/lines.rs` (the six lines with the proxy line of
  podssh's report).
- Plant `scripts/plants/egress-t1691-forwarder-line-keeps-code.plant`: run
  by hand in this worktree (the test failed with "Connection refused (os
  error 111)"): caught.
- `cargo test -p pod-egress --all-features`: 273 passed, 0 failed.
  `cargo clippy -p pod-egress --all-targets --all-features -- -D warnings`
  and `cargo fmt --all --check`: clean.
- podssh can drop the `plain` of `failed_line`
  (`PodUtils/podssh:crates/podssh-cli/src/forwarder/fallback.rs`) after it
  takes the tag.

# T-1975: `pod-iroh`: a lossy loopback harness to measure keys and echoes on the iroh road; QUIC datagrams only if the measure asks (PodUtils/podssh#387)

**Source:** PodUtils/podssh#387 (COORD-164 of podssh, podssh@T-304; author COLLABORATOR).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh wants keys and screen frames as QUIC datagrams (RFC 9221) on the iroh road, so that a lost packet costs only itself. Its entry podssh@T-304 builds only if a measure asks for it: the p95 from a key to its echo at 2 % loss is longer than three round trips.

## Premise

- Read: the ask.
- Not read: whether iroh 1.6 exposes `send_datagram` and its largest size.

## Approach

1. A stand-in UDP forwarder on the loopback that drops a seeded share of datagrams (2 %, 10 %, 29 %) between two `pod-iroh` endpoints with direct UDP, in `pod-iroh` or `pod-testkit`, that podssh can run with its own client.
2. After podssh's numbers: if they ask, an API of `pod-iroh` for QUIC datagrams beside the stream, named in the layer's features so both ends agree first.

## Decision

- The harness is in `pod-iroh` (`crates/pod-iroh/src/lossy.rs`, feature
  `test-relay`). iroh's hole punching opens a path to each address that the
  far end announces, and on the loopback that path goes around the
  forwarder (a first trial: 21 datagrams passed it, then each one went
  around). So the far end binds `127.0.0.2`, and the near end binds
  `127.0.0.1` with the subnet `127.0.0.1/32` and no default route: iroh
  sends a datagram of a new path only on a socket whose subnet holds its
  address. Each datagram then passes the forwarder (call C1115).
- The round trip of the rule is the p50 from a key to its echo at no loss
  on the same link. The rule is applied at three links: 5, 20 and 50 ms
  each way.
- The rule asks for datagrams only at the 10 ms round trip, where the p95
  at 2 % loss is 48.2 ms (3.56 round trips): QUIC's probe timeout has a
  floor of the peer's largest ACK delay (25 ms) that does not change with
  the round trip. At 40 ms and 100 ms it does not ask (2.02 and 2.15 round
  trips). The datagrams of item 2 of the ask are T-2030; it starts on
  podssh's numbers with its own client.

## Prove

```sh
cargo test -p pod-iroh --all-features lossy
cargo test -p pod-iroh --all-features --test lossy -- --ignored --nocapture
```

## Done

2026-12-03, commits 66afcb94 and ca023712 (branch `w-iroh`).

- `pod_iroh::lossy` (feature `test-relay`): `Forwarder` (a UDP forwarder on
  the loopback; a seeded share of datagrams dropped in each direction by a
  hash of the seed and the number of the datagram, a delay in each
  direction, the counts), `endpoint` and `road` (two endpoints with direct
  UDP and no relay, QUIC's default arm, the forwarder between them),
  `Road::far_addr`, `Road::paths_around`, `echoes` (keys of one byte at a
  set interval, the time from each key to its echo) and `Summary` (the
  nearest-rank p50, p95, p99 and largest). podssh runs its own session and
  keys over `Road::near` and `Road::far_addr`.
- `cargo test -p pod-iroh --all-features lossy`: 3 passed (the unit tests
  of the drops and of the percentiles, and
  `lossy_link_drops_its_share_and_each_echo_comes`: 0, 2, 10 and 29 % at
  20 ms each way, 100 keys each, about 20 s), 1 ignored (the measure).
- The measure (`lossy_measure_of_keys_and_echoes`, 498 s): 400 keys, one
  each 50 ms, on one stream of the resumable layer to an echo; two seeds
  (387, 164), the larger percentile of the two. Each datagram passed the
  forwarder.

| One way | Loss | p50 | p95 | p95 in round trips | p99 |
| --- | --- | --- | --- | --- | --- |
| 5 ms | 0 % | 13.5 ms | 16.3 ms | 1.21 | 17.9 ms |
| 5 ms | 2 % | 14.2 ms | 48.2 ms | 3.56 | 76.7 ms |
| 5 ms | 10 % | 14.3 ms | 97.9 ms | 7.24 | 147.4 ms |
| 5 ms | 29 % | 77.5 ms | 326.7 ms | 24.14 | 476.7 ms |
| 20 ms | 0 % | 43.6 ms | 46.1 ms | 1.06 | 47.7 ms |
| 20 ms | 2 % | 44.1 ms | 88.2 ms | 2.02 | 138.2 ms |
| 20 ms | 10 % | 47.5 ms | 189.0 ms | 4.34 | 288.6 ms |
| 20 ms | 29 % | 186.3 ms | 536.0 ms | 12.30 | 735.7 ms |
| 50 ms | 0 % | 103.8 ms | 107.0 ms | 1.03 | 108.8 ms |
| 50 ms | 2 % | 104.7 ms | 223.0 ms | 2.15 | 307.1 ms |
| 50 ms | 10 % | 160.2 ms | 456.6 ms | 4.40 | 609.9 ms |
| 50 ms | 29 % | 409.1 ms | 1457.6 ms | 14.04 | 2257.9 ms |

- The rule of podssh@T-304 (p95 at 2 % longer than three round trips):
  necessary at 5 ms each way (48.2 ms against 40.6 ms), not necessary at
  20 ms (88.2 against 130.7 ms) and at 50 ms (223.0 against 311.4 ms).
  Item 2 of the ask is T-2030.
- iroh 1.6 (the Premise): `Connection::send_datagram`,
  `send_datagram_wait`, `read_datagram`, `max_datagram_size` (`None` when
  the peer takes none; a little over 1 KB at least when the peer's limit
  is large) and `datagram_send_buffer_space`. noq-proto's default
  transport takes datagrams (a receive buffer of `STREAM_RWND`, a send
  buffer of 1 MiB), and `pod_iroh::tuning` does not change them.
- Not measured: podssh's client, `-tt` and its screen frames (podssh's
  side of the ask); a lossy link on a system other than Linux (the far end
  needs `127.0.0.2` on the loopback).

# T-2046: `pod-egress`: a stand-in proxy that refuses IP literals, maps names, and has plain TCP, SOCKS5 and MITM TLS faces (PodUtils/podnet#820)

**Source:** PodUtils/podnet#820 (COORD-152 of podnet, podnet@T-673, for podnet@T-636 and PodUtils/podnet#812; author COLLABORATOR).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The test of `podnet route` behind a proxy (`PodUtils/podnet:src/router/guest/proxy_tests.rs`) needs a proxy stand-in that `pod_egress::standin::via` (v0.87.0) does not have; podnet keeps its own until podcrates has one. The asks, for the feature `standin`:

1. A mode that refuses a CONNECT to an IP-literal target (HTTP 403, and the SOCKS5 reply 0x02), as a corporate proxy that allows names only does.
2. A map of names to addresses in `Plan`, so that only the stand-in resolves a test name (for example `origin.test`).
3. A plain-TCP face and a SOCKS5 face (with a domain address, `socks5h://`) beside the TLS face.
4. A MITM face: the stand-in ends the TLS of the client with a leaf of a given test root CA, and opens its own TLS to the origin.

podnet takes the tag that has these and removes its stand-in.

## Premise

- Read: the ask; `crates/pod-egress/src/standin/via.rs`: `Plan` has `alpn`, `mode` (`Carry`, `Forbid`, `ResetHttp2`) and `credentials`; `start` serves TLS alone and dials the target as the CONNECT names it.
- Code to reuse: the server face of `pod-proxy` (`crates/pod-proxy/src/serve.rs`: the SOCKS5 greeting and request, `REPLY_NOT_ALLOWED`, the HTTP CONNECT); the lab proxy of `pod-lab` (`crates/pod-lab/src/net/proxy.rs`: a leaf of a name signed by a CA of the lab); the CA of a job of `pod-broker` (`crates/pod-broker/src/ca.rs`).

## Approach

1. `Mode::NamesOnly`: a CONNECT (HTTP or SOCKS5) to an IP literal gets 403 or the reply 0x02, and `Seen` records it.
2. `Plan::names: Vec<(String, SocketAddr)>`: the stand-in dials a mapped name at its address, and refuses another name with 502 (or reply 0x04).
3. `Face::{Tls, Plain, Socks5}`: one listener for each face; the SOCKS5 face uses the server face of `pod-proxy`.
4. `Plan::mitm: Option<Ca>`: after the CONNECT, the stand-in ends the TLS of the client with a leaf of the target's name, and makes its own TLS to the origin with the trust of the plan. `Seen` records the SNI and the first bytes of the request.
5. A table test of each face and mode with `pod_proxy::Dialer` as the client; a plant for each refusal.

## Prove

```sh
cargo test -p pod-egress --features standin via
```

## Done

2026-12-04, commit 6b01aecf (code) and 1df506be (plant): `pod_egress::standin::via` (now `via.rs` with `via/face.rs`, `via/http2.rs`, `via/mitm.rs`, `via/tests.rs`) has `serve(Face, Plan)` with `Face::{Tls, Plain, Socks5}` (the SOCKS5 face uses `pod_proxy::serve::read_socks5` and `socks5_reply`; `start(config, plan)` stays the TLS face); `Mode::NamesOnly` (an IP literal gets 403 or the SOCKS5 reply 2); `Plan::names` (a mapped name is dialed at its address; another name gets 502 or the reply 4); `Plan::mitm: Option<Mitm { ca, origin }>` with the test CA `Ca` (rcgen on ring, a leaf for the SNI, else the host of the CONNECT), on HTTP/1.1, SOCKS5 and HTTP/2 (by a pipe). `Seen::connects` gives `Connect::refused: Option<Refusal>`, and `Seen::intercepted` gives the target, the SNI, the first 1024 bytes and the failure of the TLS to the origin. Calls C1520 to C1523. Tests (`pod_proxy::Dialer` as the client on each face, h2's client for HTTP/2): `standin::via::tests::{each_face_carries_a_name_of_the_map, names_only_refuses_an_ip_literal_on_each_face, a_name_out_of_the_map_is_refused_and_a_literal_is_carried, the_mitm_ends_the_tls_of_the_client_on_each_face, the_mitm_keeps_why_the_tls_to_the_origin_failed, the_mitm_ends_the_tls_of_the_client_in_an_http2_stream, an_authority_with_an_ip_literal_is_an_address}`. `cargo test -p pod-egress --features standin via`: 7 passed. `cargo test -p pod-egress --all-features`: 281 passed, 4 ignored; `cargo test -p pod-proxy --all-features --test https_proxy`: 5 passed; clippy of pod-egress and pod-proxy (all targets, all features) passes. Plant `egress-standin-literal-carried` (the arm of `NamesOnly` removed) is caught. Not verified: a CA that the caller loads from a file (`Ca::new` alone; C1523), and the stand-in against podnet's own test. The hand-off line for podnet: "`pod-egress` (feature `standin`): `standin::via::serve(Face::{Tls, Plain, Socks5}, Plan)`, `Mode::NamesOnly` (403, SOCKS5 reply 2), `Plan::names` (502, reply 4 for another name), `Plan::mitm` with `standin::via::Ca` and the trust of the origin; `Plan` has two new fields (`..Plan::new()`). podnet removes its stand-in of `src/router/guest/proxy_tests.rs`."

# T-2048: `pod-relay-serve`: a state file that a second host of the deployment reads, so that it serves the pairs of the first (PodUtils/podnet#822, asks 1, 2 and 5)

**Source:** PodUtils/podnet#822 (COORD-154 of podnet, asks 1, 2 and 5, podnet@T-684, PodUtils/podnet#497, rules MOVE-2 to MOVE-4; author COLLABORATOR).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** M
**Status:** partial

## Problem

podnet@T-161 (the renewal of a pair) and podnet@T-200 (the alternate hosts of the reverse road) are blocked: the relay contract has no renew path, and it makes a pair on the control host only (the answer to PodUtils/podnet#482, T-124). A client reaches a relay by its name, and a pair file keeps the relay that made it, so a moved name needs no change of the client when the pair and its tokens stay valid. The asks for the relay role:

1. State: `pod-relay-serve` keeps its pairs, the names, the expiry of each pair and the keys of its tokens in one state file. A new host that reads the file serves each pair of the old host (MOVE-3).
2. A second host: a node socket for a pair of host A is accepted on host B of the same deployment (MOVE-2). Then `pod-relay` can give its reverse road a host loop (podnet@T-200).
5. A test with two relays that share one state file: a node and an operator of a pair of relay A reconnect through relay B with no new pair (MOVE-4).

The operator of the public deployment decides whether to deploy it.

## Premise

- Read: the ask; T-036 (the import of the role from podssh, open); T-124.
- Not read: podssh's `serve/` of the role on its `main`.

## Approach

1. After T-036: the state of the role (pairs, names, expiry, the keys of the tokens) in one file, written whole (`pod_core::files` replace) at each change, read at the start.
2. A node socket of a pair that this host did not make is accepted when the state file names the pair. Two hosts that share a file see each new pair at the next read (a watch of the file, or a read at each miss).
3. The test of ask 5 with two roles on the loopback and one file; a plant that skips the read at a miss.

## Prove

```sh
cargo test -p pod-relay-serve --all-features state
```

## Start condition

T-036 is done.

## Correction

2026-12-08, the ruling "Relays" (GitHub #312, `docs/decisions.md`; calls C1681 to C1687). The relay role is podcrates' (T-036, T-3106). The state of the pairs
is pure state of `pod-relay-core` (call C1681), so a Worker and a
middleware can keep the same state.

T-4529 has the first part: `podrelay serve --state DIR` keeps the pairs in
a file of DIR and reads them at the start, so a node joins again with its
old pair after a restart. One host alone uses a directory: a lock refuses a
second one. Asks 2 and 5 (a second host that reads the file) are open.

# T-2049: `pod-relay-serve` and `pod-relay`: the renewal of a pair with the node token, and the expiry of each token (PodUtils/podnet#822, asks 3 and 4)

**Source:** PodUtils/podnet#822 (COORD-154 of podnet, asks 3 and 4, podnet@T-161 and podnet@T-684, rules MOVE-1, TOKEN-2 and TOKEN-3; author COLLABORATOR).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** M
**Status:** partial

## Problem

`pod_relay::pair::renew::renew` sends `POST /v1/renew/NAME` with the stop token; a relay of the contract answers 404 or 405. The asks:

3. A renewal: `POST /v1/pair/NAME/renew` with the node token (not the connect token) gives a new `expires` with no new pair and no new name (MOVE-1, podnet@T-161). The node of `pod-relay` renews at half of the life of the pair.
4. Expiry: each mint answer and each pair answer gives `expires`. A token past its expiry gets 401 (TOKEN-3). A long-lived token is issued only on an explicit request, and the answer says so (TOKEN-2).

## Premise

- Read: the ask; `crates/pod-relay/src/pair/renew.rs` (its `PATH` is `/v1/renew/`, and `renew` sends the stop token, as the role of podssh does since PodUtils/podssh@T-592).
- Not read: the role on podssh's `main`. The path and the token of a renewal change the words of the relay contract, which the ruling "Compatibility" allows.

## Approach

The contract, agreed with the agent of the default relay, whose Worker gets
the same. The path stays `/v1/renew/NAME`; the path of the ask is not taken.

1. The renewal: `POST /v1/renew/NAME`, `X-Relay-Token` with the node token
   or the stop token. `200 {"name","expires"}`, the end in ms since the
   epoch: 72 h from then, and never earlier than it was. The three tokens
   stay, and a live socket hears nothing. The connect token and a pair that
   ended get `403`: a renewal brings no pair back.
2. The replacement (PodUtils/podssh@T-1155), as a frozen node holds its name
   for more than 10 minutes: `WSS /v1/node/NAME?replace=1` with the node
   token. The older socket gets `1001 node replaced`, and the new node is
   taken at once with a new generation. The operators of the older node get
   `1011 node disconnected`: a released client resumes after it, and ends
   its session after a `1001` that it does not know.
3. More than one replacement of a name in 5 s: `429` with `Retry-After`, and
   the node that is there stays. Without `?replace=1`: `409`, with the age
   in whole seconds in `X-Relay-Node-Age`. A relay that does not know
   `?replace=1` answers `409`.
4. `pod-relay`: a node renews its pair by itself at half of the life, with a
   jitter, and keeps the new end in the file of the pair. It asks for a
   replacement of its own older socket alone, and never after it was
   replaced itself.
5. The expiry of each token (ask 4): the Correction of 2026-12-08.

## Prove

```sh
cargo test -p pod-relay-core --all-features
cargo test -p pod-ws --all-features retry_after
cargo test -p pod-relay --all-features renew
cargo test -p pod-relay --all-features --test node_renews --test reverse_conflict --test reverse_closes --test session_policy --test wire_vectors
cargo test -p pod-relay-serve --all-features --test ssh_reverse --test ssh_reverse_replace --test conform --test relay_limits
python3 -I scripts/check-wire-vectors.py
```

## Start condition

T-036 is done.

## Correction

2026-12-08, the ruling "Relays" (GitHub #312, `docs/decisions.md`; calls C1681 to C1687). The tokens and their expiry are T-3100's (`pod_relay_core::token`):
each token carries its `expMs`, and a token past it is refused. The
renewal goes with T-036 and T-3106.

2026-12-25, on the branch `pair-renew`: the parts 1 to 4 are written, with
their tests and three plants, and not compiled on the host of the writer
(call C2434). Open:

- The Prove, the three plants, and the generated files: `relay-facts.json`,
  `vectors/docs/` and the manual of `podrelay`.
- The Worker of the default relay. The version of the contract
  (`contract::ssh::VERSION`) stays until it serves the renewal and the
  replacement: the pin of `pod-services` is the version of the live document.
- The word of podnet that a node that renews by itself is its ask 3.

2026-12-25, a defect of the released versions that the test of the
replacement found: the watch of a node's socket waited for a first Pong, so
it never found a link that died before it. `reverse/watch.rs` of `pod-relay`
has the repair. The tests are
`a_stream_goes_on_whole_when_the_link_of_its_node_dies_before_the_first_pong`
and `crates/pod-relay/tests/node_watch.rs`. The other callers are in T-4528.
The line for the notes of the next release:

- `pod-relay`: a node whose link died in its first ten seconds, before the
  relay answered its first ping, did not find that and stayed away until its
  program was started again. It now finds the dead link in 40 s and joins
  again.

# T-2106: `pod-wormhole` and the code pairing of `pod-relay`: an ML-KEM-768 exchange under the SPAKE2 key, so a recorded mailbox gives no secret (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), with T-1977.
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** M
**Status:** open

## Problem

#294: "Classical SPAKE2 transcript can be harvested and cracked via quantum/AI discrete-log + offline dictionary attack"; "for PodUtils-to-PodUtils pairing (`pod-relay` code), add a v2 pairing mode". The phases of the code pairing carry the operator's part of a pair across a public mailbox.

## Premise

- Read: `crates/pod-wormhole/src/wormhole.rs` (SPAKE2 over the Ed25519 group, XSalsa20-Poly1305 phases); `crates/pod-relay/src/code/mod.rs` and `crates/pod-relay/src/code/exchange.rs` (the phases move the operator's part, the node's key and the operator's key; a version phase names podssh's pairing). The SPAKE2 of magic-wormhole is fixed by its protocol; the exchange of `pod-relay` is ours.
- Not measured: the time of the extra phase over a mailbox.

## Approach

1. After SPAKE2, the giver sends an ML-KEM-768 encapsulation key in a sealed phase, and the taker the ciphertext; the key of the next phases is HKDF over the SPAKE2 key and the ML-KEM secret. The key confirmation of SPAKE2 covers both phases, so an active attacker needs the code at the time.
2. A passive recorder who later breaks SPAKE2 and guesses the code gets the SPAKE2 key and not the ML-KEM secret: the operator's part stays secret.
3. The version phase names the new exchange; the plain magic-wormhole of other applications keeps SPAKE2 alone.
4. Tests: a transcript with the SPAKE2 key given to the test does not open the operator's part.

## Prove

```sh
cargo test -p pod-relay --all-features code
cargo test -p pod-wormhole --all-features
```

# T-2117: Each road with a classical protocol carries `pod-e2e`: a test for each road, and the list in the inventory (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), with T-1977.
**Category:** chore
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

#294: "Enforce `pod-e2e` v2 inside all 5 carriers so classical carrier compromise/harvest never exposes PodUtils payloads"; "For non-PQ egress protocols (Shadowsocks/VMess/raw relays), always layer `pod-e2e` v2 inside." The protocols of DERP, Tor, gsocket, iroh, magic-wormhole, the dev tunnels and the egress roads stay classical.

## Premise

- Read: `crates/pod-derp/src/key.rs` (NaCl box), `crates/pod-tor/src/onion.rs` (Arti), `crates/pod-gsr/src/lib.rs` (TLS-SRP through OpenSSL), `crates/pod-egress/src/lib.rs` (the roads of other products), `crates/pod-devtunnel/src/ssh.rs` (russh). `docs/research/post-quantum.md`, table 1, marks each one `classical, external`.
- Not read: which roads of podssh and podnet carry `pod-e2e` and which carry plain data (a forward of a port to a third party carries the data of the user, not of PodUtils).

## Approach

1. For each road of `pod-relay` and `pod-link`: a test that the bytes on the carrier are records of `pod-e2e` (no plaintext of a known payload on the carrier).
2. Each road that cannot carry `pod-e2e` (a forward to a server of another party) is a row of the inventory with the reason.
3. A COORD part of T-2108 asks podssh and podnet to say the same of their roads.

## Prove

```sh
cargo test -p pod-relay --all-features e2e_on_each_road
```

# T-2030: `pod-iroh`: QUIC datagrams beside the session's stream, named in the layer's features, when podssh's measure asks (PodUtils/podssh#387)

**Source:** PodUtils/podssh#387 (COORD-164 of podssh, podssh@T-304, item 2; T-1975).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

podssh wants keys and screen frames as QUIC datagrams (RFC 9221) on the iroh road, so that a lost packet costs only itself. Item 2 of its ask: "an API of `pod-iroh` for them beside the stream, named in the layer's features so that both ends agree before either sends one. The datagrams stay inside the iroh connection, whose keys both ends proved." The measure of T-1975 asks for it at a 10 ms round trip alone (p95 at 2 % loss 48.2 ms, 3.56 round trips), not at 40 ms or 100 ms (2.02 and 2.15 round trips).

## Premise

- Read: iroh 1.6 `Connection::send_datagram`, `send_datagram_wait`, `read_datagram`, `max_datagram_size` and `datagram_send_buffer_space`; noq-proto's default transport takes datagrams.
- Measured (T-1975): the p95 at 2 % loss on one stream; the excess at a 10 ms round trip is the floor of QUIC's probe timeout (the peer's largest ACK delay, 25 ms).
- Not measured: podssh's client with its screen frames; a lower largest ACK delay (`QuicTransportConfig::ack_frequency_config`) as an arm of `pod_iroh::tuning`, which can cut the same floor with no new wire.

## Approach

1. First, an arm of `pod_iroh::tuning` with a lower largest ACK delay, measured with `lossy_measure_of_keys_and_echoes`: if it brings the p95 at 2 % under three round trips at each link, record it and ask podssh by its COORD issue.
2. Else, `pod_iroh::Datagrams` on a `Connection`: send and read with the size of `max_datagram_size`, a feature of the resumable layer (`datagram.v1` in `pod_iroh::FEATURES`) that both ends offer before either sends one, and a refusal of a datagram that is too large with its size.
3. A test over `pod_iroh::lossy::road`: datagrams at 2 % loss, each lost one costs only itself; the time of each key in datagrams against the stream.

## Prove

```sh
cargo test -p pod-iroh --all-features lossy
cargo test -p pod-iroh --all-features datagram
```

## Start condition

podssh's numbers with its own client and screen frames over `pod_iroh::lossy` give a p95 at 2 % loss longer than three round trips at a round trip of the field, or the owner asks for the datagrams.

# T-2327: `pod-proxy`, `pod-egress`: a failure of `Dial::dial` from a `DialError` has the text "opening the connection" alone, so a consumer that shows the text loses the words of the dial (PodUtils/podnet#883, ask 1)

**Source:** PodUtils/podnet#883 (COORD-170 of podnet, ask 1; author COLLABORATOR).
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The text of `Failure::from(DialError)` is "opening the connection", and the `DialError` is its cause (call C1062). A consumer that shows the text of the failure, not `chain()`, loses the words of the dial: podnet lost the 407 of a proxy in its test `networks::via_tests::https_proxy_dialer_through_a_test_ca`, and adds `podnet_core::network::with_dial_words` as a stopgap.

## Premise

- Read: the ask; call C1062 in `docs/decisions.md`; the Done section of the entry of C1062 in `TODO/adapters.md` ("the dial half").
- Not read: each place of `pod-egress` that makes a `Failure` from a `DialError`.

## Approach

1. Choose one rule and record it as a call: the text of the failure keeps the words of the dial ("opening the connection: WORDS"), with `Failure::said` (T-1972) so that `chain()` does not name the cause twice; or the README of `pod-core` says that a consumer shows `chain()`.
2. A test of a 407 of a proxy through `Dial::dial` that reads the text that a consumer shows. A plant that drops the words.

## Prove

```sh
cargo test -p pod-proxy --all-features dial
cargo test -p pod-egress --all-features via
```

## Done

2026-12-04, commit 8e3d7bd: the rule is call C1235. The text of `Failure::from(DialError)` stays the step "opening the connection" (C1062), and the line for a person is `Failure::chain`. The text with the words and `Failure::said` was not chosen: `failure::joined` (anyhow's `{:#}`) then says the words two times, against T-1840. The README of `pod-core` ("The line of a failure") and the row of `Dial::dial` in the README of `pod-proxy` give the rule. Tests: `a_407_through_the_dial_trait_is_said_once_in_the_line_of_a_consumer` (`crates/pod-proxy/tests/dial.rs`) and the 407 part of `the_client_is_a_dialer_and_a_refusal_is_a_typed_failure` (`crates/pod-egress/tests/via.rs`): the text is the step, and `chain` and `joined` say the words of the 407 one time. They pass on the code before: the code keeps C1062, and the fault was a rule that no README gave. Plant `proxy-dial-words-dropped` (the failure is `Failure::said`, so `chain` drops the words) is caught (run by hand). `cargo test -p pod-proxy --all-features`: 258 passed, 1 ignored; `cargo test -p pod-egress --all-features`: 274 passed, 4 ignored; clippy of both passes. podnet shows `Failure::chain` and removes `podnet_core::network::with_dial_words`; its test `networks::via_tests::https_proxy_dialer_through_a_test_ca` reads `err.chain()`.

# T-2328: `pod-derp`: `far::home` records a miss with `why.to_string()`, so the cause of a miss is lost (PodUtils/podnet#883, ask 2)

**Source:** PodUtils/podnet#883 (COORD-170 of podnet, ask 2; author COLLABORATOR).
**Category:** defect
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_derp::far::home` records the miss of a server with `why.to_string()`. The text of a `Failure` names its stage, not its cause, so the record of a miss loses why it failed.

## Premise

- Read: the ask; `crates/pod-derp/src/far.rs` (`pub async fn home<P, F, E>(`).

## Approach

1. Record a miss with `why.chain()` (or the chain of its error type).
2. A test: a miss whose cause is a refused connection names that cause in the record. A plant that records `to_string()`.

## Prove

```sh
cargo test -p pod-derp --all-features far
```

## Correction

2026-12-04: the work is in the code and not proven. `crates/pod-derp/src/far.rs` records the miss with `why.chain()`. The test `a_miss_names_the_cause_of_its_failed_handshake` of `crates/pod-derp/tests/derp_home.rs` and the plant `scripts/plants/derp-home-miss-without-cause.plant` are written. Left: run the Prove and the plant, then write Done.

## Done

2026-12-04, commits a9ba5724 (the fix) and 96628aa8 (the test): `far::home` in `crates/pod-derp/src/far.rs` records the miss of a failed handshake with `why.chain()`, so the record names the cause (a refused connection) and not the step alone. Test: `a_miss_names_the_cause_of_its_failed_handshake` (`crates/pod-derp/tests/derp_home.rs`): a dial whose failure has the text "opening the connection" and a refused connection as its cause; the miss holds both. The dial of the test has the step alone, because the text of `dial::tls` holds the cause already and would pass on the plant. Plant `derp-home-miss-without-cause` (the record uses `to_string()`) is caught (`sh scripts/plant-each.sh derp-home-miss-without-cause`). `cargo test -p pod-derp --all-features --test derp_home`: 4 passed; clippy of `pod-derp` passes.

# T-2341: `pod-ws`: `ConnectError::Config(String)` loses the typed TLS cause of a roots file that does not load (PodUtils/podnet#885)

**Source:** PodUtils/podnet#885 (COORD-172 of podnet, podnet@T-734, PodUtils/podnet#874; author COLLABORATOR).
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`ConnectError::Config(String)` holds a TLS configuration that does not load (a roots file: `CA bundle PATH: Permission denied`) in the same variant as a fault of a request (a header with a line break, a bad server name), and the typed `pod_tls::Error` is lost. A consumer cannot name the file and give exit 78 with no match of the text. podnet has the stopgap `trust::roots_fault`.

## Premise

- Read: the ask; `crates/pod-ws/src/error.rs` and `crates/pod-ws/src/client.rs` (each has `Config(String)`).

## Approach

1. Keep the TLS cause typed: a variant `ConnectError::Roots(pod_tls::Error)` (or a source on `Config`), with its stage and class (`Config`, exit 78).
2. A test with a roots file that cannot be read: the error is the new variant and names the file. A plant that makes it `Config(String)`.

## Prove

```sh
cargo test -p pod-ws --all-features
```

## Done

2026-12-04, commit cfba114: `ConnectError::Roots(pod_tls::Error)` in `crates/pod-ws/src/client.rs` holds a TLS configuration of the trust that does not load (a roots file that cannot be read or holds no certificate). Its stage and class are `(Stage::Tls, Class::Config)` (exit 78), its source is the `pod_tls::Error`, and its words stay as before ("CA bundle PATH: WHY", or "TLS configuration: WORDS"). `Way::open_tls`, the copy of the configuration with ALPN, and `Way::tls_over` (which now checks the roots before the handshake) give it. `Config(String)` holds the faults of the configuration and of the request alone. `pod-relay` takes `Roots` as final, as `Config` (`open.rs`, `failures.rs`, `quic_road/mod.rs`, `reverse/node.rs`). Tests: `client::roots_tests::a_roots_file_that_does_not_load_is_a_typed_roots_error` and `client::roots_tests::a_handshake_with_a_roots_file_that_does_not_load_is_a_typed_roots_error`; they do not build on the code before the fix (no variant). Plant `ws-roots-error-untyped` (the error becomes `Config(String)` again) is caught (run by hand). `cargo test -p pod-ws --all-features`: 173 passed, 1 ignored; `pod-relay`: 566 passed, 22 ignored; clippy of both passes. Not verified: a roots file with no read right (the tests run as root, so they use a missing file, which gives the same `pod_tls::Error::Bundle`). The README of `pod-ws` names the variant. podnet matches `ConnectError::Roots(e)` and removes `trust::roots_fault`.

# T-2342: `pod-warp`: `forward::Listen::parse` moves to a neutral crate (PodUtils/podnet#886)

**Source:** PodUtils/podnet#886 (COORD-173 of podnet, podnet@T-735, PodUtils/podnet#875; author COLLABORATOR).
**Category:** chore
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_warp::forward::Listen::parse` is the general listen reader of `podnet-netns` (`ProxyListen`); it has nothing of WARP.

## Premise

- Read: the ask; `crates/pod-warp/src/forward.rs` (`impl Listen`, `pub fn parse(value: &str) -> Result<Listen, Failure>`).

## Approach

1. Move `Listen` and its parse to `pod-proxy` (or `pod-core`, when it needs no type of `pod-proxy`), with its tests; `pod-warp` re-exports it.
2. The README of both crates.

## Prove

```sh
cargo test -p pod-warp --all-features forward
```

## Done

2026-12-04, commits d0f01fe6 and c6fa80fb (branch `w-p3b`).

- `Listen` (`Tcp`, `Unix`), `Listen::parse` and its `Display` move to the
  new module `pod_core::listen`, re-exported as `pod_core::Listen` (call
  C1490): the type needs no item of `pod-proxy` and builds with no
  default feature. A bad form is `Usage` of the stage `Host`, not `Warp`.
  `pod-warp` re-exports it as `forward::Listen` (`Rule::listen` is of that
  type). The parse test moves with it as
  `listen::tests::the_forms_of_a_listen_address`, with more forms (a
  relative Unix path, IPv6, the round trip of `Display`, the stage and
  class of each refusal). The README of both crates and `docs/design.md`,
  section 3, name it.
- `cargo test -p pod-warp --all-features forward`: passes (4 tests).
  `cargo test -p pod-core --all-features --lib listen`: passes. `cargo
  clippy -p pod-core -p pod-warp --all-targets --all-features -- -D
  warnings`: passes. `cargo check --workspace --all-targets
  --all-features`: passes; no other crate names `forward::Listen`.
- For podnet: `podnet-netns` takes `pod_core::Listen` (`Listen::parse`,
  `Display`) for `ProxyListen` and drops its dependency on
  `pod_warp::forward` for it; `pod_warp::forward::Listen` stays the same
  type. A refusal of a bad form now has the stage `host`, not `warp`.

# T-2992: `pod_relay_core::token`: verify allows 5 minutes of clock skew, and `token::plain` gives the API of the operator's Worker (GitHub #312)

**Source:** GitHub #312 (the comment of 2026-12-08 on clock skew and the proposed API; author MEMBER).
**Category:** defect
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The operator's comment: "A 72 h token minted on a middleware whose clock
is even 1 ms ahead of Cloudflare's is refused on first use. The contract
now says: a minter issues at most 72 h; a verifier refuses a token that
has expired, or that expires more than **72 h + 5 min** ahead of its own
clock. [...] The tolerance belongs in the shared token crate
(`pod_relay_core::token`, T-3100) and its vectors, so that no deployment
encodes it by hand." The verifiers disagree: the relay role of podssh
takes 72 h + 5 min, the ssh Worker and the iroh Worker took exactly 72 h.
`pod_relay_core::token::verify` takes exactly 72 h (calls C1682 and
C1696). The comment proposes this API, from the iroh Worker's `token.rs`,
which moves here:

```rust
mac_hex(secret: &[u8], exp_ms: u64, scope: &str) -> String
issue(secret: &[u8], scope: &str, now_ms: u64, ttl_ms: u64) -> (String, u64)        // (token, exp)
verify(secret: &[u8], token: &str, scope: &str, now_ms: u64) -> Option<u64>      // Some(exp) if live
from_request(authorization: Option<&str>, query_token: Option<&str>) -> Option<&str> // Bearer, else ?token=
```

## Premise

- Read: `crates/pod-relay-core/src/token.rs` refuses `exp - now >
  LIFE_MAX_MS` as `too-far`; `mint` refuses a life of more than 72 h
  (`Error::Life`). The vector "taken at exactly 72 hours ahead" and
  "refused at 72 hours and one ms ahead" of
  `crates/pod-relay-core/vectors/tokens.json` hold the old window, and
  `scripts/check-wire-vectors.py` reads the same window.
- Read: `docs/wire.md` is version 4, published on `main`; section 8 says
  that a changed vector needs a new version and a new row.
- The typed `verify` keeps its name; the four functions take the
  operator's exact names in the module `token::plain`, so no name clashes.
- Not read: the iroh Worker's `token.rs` (its repository is private).

## Approach

1. `SKEW_MS` (300000) and `AHEAD_MAX_MS` (`LIFE_MAX_MS + SKEW_MS`); the
   typed `verify` takes `now < exp <= now + AHEAD_MAX_MS`; `mint` keeps
   72 h at most. Call C1708 replaces the window of C1682 and C1696.
2. `token::plain::{mac_hex, issue, verify, from_request}` over the typed
   core. Each one gives `None` for a short secret, a scope out of the set
   and each error or refusal of the core; `issue` cuts a `ttl_ms` of more
   than 72 h to 72 h.
3. The vectors: the edges of the new window, and the kinds `issue` and
   `request`; the readers of the crate, of `pod-relay` and of Python;
   `docs/wire.md` version 5.

## Prove

```sh
cargo test -p pod-relay-core --all-features
cargo test -p pod-relay --all-features --test wire_vectors
python3 -I scripts/check-wire-vectors.py
python3 -I scripts/check-wire-vectors.py --plant
cargo build -p pod-relay-core --target wasm32-unknown-unknown --release
```

## Done

2026-12-08, commit `c00ae61b` (branch `w-skew`). `token::SKEW_MS`
(300000) and `token::AHEAD_MAX_MS`; the typed `verify` takes `now < exp <=
now + 72 h + 5 min`, `mint` keeps 72 h at most (call C1708).
`token::plain::{mac_hex, issue, verify, from_request}` give `Option`;
`issue` cuts a long `ttl_ms` to 72 h. `tokens.json` holds 38 vectors: the
edges 72 h and one ms ahead (taken), exactly 72 h and 5 min ahead (taken),
one ms more (`too-far`), 5 of kind `issue` and 8 of kind `request`.
`docs/wire.md` is version 5 (sections 3, 7 and the row of section 8).
Tests: `crates/pod-relay-core/tests/token.rs::verify_allows_five_minutes_of_skew_and_no_more`
(it fails on the old window), the 4 tests of
`crates/pod-relay-core/tests/plain.rs`,
`crates/pod-relay-core/tests/vectors.rs::each_vector_of_tokens_json_gives_its_result`,
`crates/pod-relay/tests/wire/tokens.rs::each_issue_vector_gives_its_token_or_none`
and `crates/pod-relay/tests/wire/tokens.rs::each_request_vector_gives_its_token`.
`cargo test -p pod-relay-core --all-features`: 11 passed;
`cargo test -p pod-relay --all-features --test wire_vectors`: 23 passed.
`python3 -I scripts/check-wire-vectors.py`: "163 vectors of 7 files, wire
version 5: ok"; `--plant` finds the change of each file. The wasm32
release build and clippy `-D warnings` pass.

# T-3100: `pod-relay-core`: the new sans-IO crate, and its `ephm1` token of one form for each deployment and middleware, with the vectors (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays", the operator's spec, "Tokens"; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The operator's spec: "`ephm1.<expMs>.<scope>.<mac>` with `mac =
hex(HMAC-SHA256(key = UTF-8 bytes of the deployment's MINT_SECRET, message
= "ephm-token-v1\n<expMs>\n<scope>"))`. Lifetime: 72 h at most, compared in
constant time, and refused when expired or more than 72 h ahead. Scopes:
`forward` (ssh) and `iroh`. A middleware holds each deployment's secret,
one per scope. A token minted by a Worker works on the middleware, and the
reverse. The ssh relay's `MINT_SECRET` is being rotated today so that the
middleware can hold it." The relay role of podssh makes another form: a
base64url MAC over `ephm1.<exp>.forward` under a key of each run, so a
token of one is refused by the other. The two vectors of the spec:

```json
{"secret":"test-mint-secret-0123456789abcdef","exp":1767225600000,"scope":"forward","mac":"1975cc64d7ab91d4190b25869c0b8b8ffe59e737f1303b24803a427635fcdad5"}
{"secret":"test-mint-secret-0123456789abcdef","exp":1767225600000,"scope":"iroh","mac":"ae328c25728feca2fe734b368429e8ff1addb8deafb9d97722503aa288e403aa"}
```

## Premise

- Measured (2026-12-08, Python `hmac` and `hashlib`): both vectors agree
  with the stated form.
- `exp` 1767225600000 is 2026-01-01 00:00 UTC, before today, so a check
  vector must give its own `now_ms`.
- Read: `docs/wire.md`, section 3, and
  the old `tokens.json` of `crates/pod-relay/tests/vectors/` describe the role's old
  form (base64url, a secret of 32 bytes, the message `ephm1.` EXPIRY
  `.forward`). T-856 skips those vectors because podcrates has no role.
- Read (podssh `main`, 2026-12-08, through the mirror):
  `PodUtils/podssh:crates/podssh-relay/src/serve/tokens.rs` has no tokio; it holds the
  forward token, `once1` (one upgrade, 5 minutes) and `c1` (a challenge
  for a key).
- Read: `crates/pod-relay/src/token.rs` is the client: it treats a token
  as opaque text, so it needs no change for the form.
- Not read: the Worker's token code (its repository is private).

## Approach

1. Make crates/pod-relay-core (calls C1681, C1682): no tokio, no clock,
   no randomness of its own; a row in `docs/design.md`, section 4.
2. `token`: `mint(secret, scope, now_ms, life_ms)`, `verify(secrets,
   token, now_ms)` with a list of secrets for each scope (current and
   previous), lowercase hex only, constant-time compare (`subtle`), the
   window `now < exp <= now + 259200000`, a closed set of scopes, a secret
   of 32 bytes or more. `once1` and `c1` move with their forms (C1682).
3. crates/pod-relay-core/vectors/tokens.json: the two vectors of the
   spec, and vectors for the edges (one ms before and at `exp`, 72 h
   ahead and one ms more, a wrong scope, uppercase hex, a short MAC, a
   short secret). Replace the old `tokens.json` of `crates/pod-relay/tests/vectors/` and
   section 3 of `docs/wire.md`; T-856 reads them through the new crate.
4. `scripts/check-wire-vectors.py` checks the vectors with Python's
   `hmac`, so a second implementation agrees.
5. The vectors file is a release asset, so that the Workers' JavaScript
   and TypeScript check against it before they take the Wasm build.

## Prove

```sh
cargo test -p pod-relay-core --all-features token
python3 -I scripts/check-wire-vectors.py
```

## Done

2026-12-08, commit `764b98b5` (branch `w-relaycore`). The crate
`crates/pod-relay-core` (`#![forbid(unsafe_code)]`; `hmac`, `sha2` and
`zeroize` only; no tokio, no clock, no randomness) with the module `token`:
`Secret::new` (32 bytes or more), `mint`, `verify` with a list of secrets
for one scope (the index of the secret that takes the token), `mac`, and
the refusals `form`, `scope`, `other-scope`, `mac-form`, `expired`,
`too-far`, `no-secret` and `mac`, each with one line with no secret and no
MAC (call C1696). `cargo build -p pod-relay-core --target
wasm32-unknown-unknown` passes; `cargo tree` shows no tokio and no
getrandom. `crates/pod-relay-core/vectors/tokens.json` holds 24 vectors:
the two of the spec (verified first with Python's `hmac`) and the edges.
It replaces the old `tokens.json` of `crates/pod-relay/tests/vectors/`; `docs/wire.md`
is version 4 (section 3, section 7 and the row of section 8), and
`crates/pod-relay/SOURCES` skips podssh's token vectors. Tests:
`crates/pod-relay-core/tests/vectors.rs::each_vector_of_tokens_json_gives_its_result`,
`crates/pod-relay-core/tests/vectors.rs::a_changed_mac_fails_the_reader`,
`crates/pod-relay-core/tests/token.rs::a_minted_token_of_each_scope_is_taken_by_its_relay_alone`,
`crates/pod-relay-core/tests/token.rs::verify_refuses_each_bad_form`,
`crates/pod-relay-core/tests/token.rs::no_word_of_a_refusal_or_a_secret_shows_the_secret_or_the_mac`
and `crates/pod-relay/tests/wire/tokens.rs::each_verify_vector_is_taken_or_refused_by_its_kind`
(T-856: "149 in all, 149 run, 0 skipped"). `python3 -I
scripts/check-wire-vectors.py`: "149 vectors of 7 files, wire version 4:
ok"; with `--plant` the changed MAC of `tokens.json` is found. The crate
is in `examples/static-probe-lean`, `docs/design.md` (section 4, M4, and
section 7) and `README.md`. Step 5 (the vectors as a release asset) needs
more than one line of `release.yml` (the copy, `SHA256SUMS`, the index):
T-3101 takes it (its Correction). `once1` and `c1` stay in podssh (call
C1682): T-3171. The name on crates.io: T-3170.

# T-3101: The target class `wasm32-unknown-unknown`: the build, the check of the imports and the tests of the crates that a Worker links (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays": "a Wasm build of it for the Workers"; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The Workers of the three relays are to run cores that podcrates builds.
No workflow of podcrates builds for a wasm32 target, and
`docs/design.md`, section 7, has no such class. The static rule of
`AGENTS.md`, section 2, has no form for a module that a Worker loads.

## Premise

- Read: `.github/workflows/` and `docs/design.md`, section 7: no wasm32
  target.
- Read: the ruling "The relay Worker (Q-A7)": the Worker is Rust on
  wasm32 with a thin TypeScript shell.
- Not measured: the size of a release build of `pod-relay-core` for
  wasm32, and the Worker's size limit for the operator's plan.

## Approach

1. A row of section 7 (call C1684): `wasm32-unknown-unknown` for the
   crates that a Worker links.
2. scripts/check-wasm.sh: build each such crate in release for
   `wasm32-unknown-unknown`, list the imports of the module (a pinned
   `wasm-tools`), and fail on an import or a WASI name; fail over the size
   budget. A plant adds a call of `SystemTime::now` and must fail.
3. Run the tests of each such crate on `wasm32-wasip1` under a pinned
   wasmtime.
4. A job of `ci.yml` runs both on each push.

## Prove

```sh
sh scripts/check-wasm.sh
```

## Correction

2026-12-08, T-3100. Step 5 of T-3100 comes here: `release.yml` publishes
`crates/pod-relay-core/vectors/tokens.json` as an asset of each release,
with its line in `SHA256SUMS` and in the release index, so that the CI of a
Worker fetches it by tag.

## Done

2026-12-08, commits `99c3e68f`, `febcf28c`, `8b349de8`, `e9942c33` and
`77f84d41` (branch `w-wasm`). The class is in `docs/design.md`, sections
1, 2, 7 and 9 (calls C1704 to C1706). `scripts/wasm-class.txt` lists each
crate with its budget (`pod-relay-core 65536`); a new crate adds one line,
and its feature and its function in `examples/wasm-probe` (a cdylib, call
C1704). `scripts/check-wasm.sh` builds each module in release, checks it
with `scripts/check-wasm.py` (no import, the export `probe_NAME`, the
budget; no third-party package), runs `probe_NAME` under wasmtime v51.0.1
(upstream, pinned by SHA-256, call C1705), and runs the tests of the crate
on `wasm32-wasip1`. Measured here: the module of `pod-relay-core` has
45485 bytes, imports nothing, and its probe returns 1; its tests pass on
`wasm32-wasip1` (4 and 2). The job `wasm` of `ci.yml` runs it on each push,
and the job `all` needs it. `scripts/agent/check.sh` runs it when both
targets are there; `scripts/cloud-setup.sh` adds them, and
`scripts/cloud-ready.sh` names them. The plants
`scripts/plants/wasm-import.plant` and `scripts/plants/wasm-clock.plant`
are caught (`sh scripts/plant-each.sh wasm-import wasm-clock`).
`python3 -I scripts/check-wasm.py --self-test`: 8 cases, 0 failed. Test:
`examples/wasm-probe/src/lib.rs::the_probe_of_pod_relay_core_returns_1`.
Step 5 of T-3100: `release.yml` copies the vectors to
`dist/pod-relay-core-tokens.json` and puts the file in the release index
and in `SHA256SUMS`. The commands of the step ran by hand on a copy of
`dist/`: `pod-release sums --all` gave "12 files checked, 0 missing".
Not verified here: the job `wasm` on GitHub, `plants.yml` with the two
plants, and the publish of the asset on a tag. cargo-deny does not check
a dependency of the class for wasm32 alone: T-3190.

# T-3102: `pod-relay-core::contract` and `pod-services`: the facts of the three relays from one model, the copies made from it, and a check of drift (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays", "Relay facts" and ask 1; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

"Facts about the relays (hosts, limits, close codes, versions) are copied
by hand in at least three places: pod-services, podssh's
`relay-facts.toml` and `relay-limits.toml`, and the Workers' configs."
Ask 1: "pod-services relay facts, podssh's `relay-facts.toml` and
`relay-limits.toml`, and the Workers' `/relays.json` limits should all
come from one model in podcrates, with a check that fails on drift."

## Premise

- Read: `crates/pod-services/services/ajam-relay.toml`,
  `crates/pod-services/services/ajam-ts-relay.toml` and
  `crates/pod-services/services/n0-iroh-relay.toml`. No file holds the
  iroh relay of the operator or a middleware.
- Read (podssh tree, 2026-12-08): `PodUtils/podssh:crates/podssh-probe/facts/relay-facts.toml`
  (5.3 KB), `relay-limits.toml` and `PodUtils/podssh:scripts/check-relay-limits.py`.
- Not read: the Workers' configs (private repositories).

## Approach

1. `pod_relay_core::contract` (call C1683): the paths, limits, close codes,
   versions and token form of each relay, as constants.
2. `pod-services`: the facts of each deployment (hosts, middlewares with
   `colo`, `region` and `roads`); a new `ajam-iroh-relay.toml`.
3. A generator (a command of `podrelay`, T-3106, or an example until it
   exists) makes the JSON that a Worker reads and podssh's two facts
   files; the outputs are release assets.
4. scripts/check-relay-facts.py in CI fails on a drift between a made
   copy in the repository and its source; a plant changes one limit.

## Prove

```sh
cargo test -p pod-relay-core --all-features contract
cargo test -p pod-services --all-features
```

## Correction

2026-12-08, PodUtils/podssh#404 ask 4 (COORD-168): the new
`ajam-iroh-relay.toml` and the middleware `mw-lax-1` of
`ajam-ts-relay.toml` are T-3207. The model, the generator and the check of
drift stay here.

2026-12-08, the worker brief of T-3102: the generator is the ignored test
`write_the_generated_files` of `crates/pod-services/tests/relay_facts.rs`
(the form of `pod-release`), not a command of `podrelay` or an example. It
writes one file, `crates/pod-relay-core/vectors/relay-facts.json`; podssh
and a Worker read their parts of it (the table of
`crates/pod-relay-core/README.md`, "contract"), so podcrates writes no TOML
of podssh. The check of drift is the tests `relay_facts_json_equals_the_model`
of `pod-services` and `the_contract_of_each_relay_is_in_relay_facts_json` of
`pod-relay-core`, not a new script of Python: `cargo test` in CI
runs them. The Prove of the entry is these commands.

```sh
cargo test -p pod-relay-core --all-features contract
cargo test -p pod-services --all-features --test relay_facts
cargo test -p pod-relay --all-features --test contract
sh scripts/check-wasm.sh
```

## Done

2026-12-08, the commits `8430a6c82`, `071a2aa31` and the commit of this
section. `pod_relay_core::contract::{ssh, ts, iroh}` give the version, the
paths, the limits, the close codes with their reasons and sides, and the
token use of each relay, from the live `llms-full.txt` of each (ssh and
ts `2026-12-08-r8`, iroh `2026-12-08-r6`); `contract::token_json` gives
the token form from the constants of `token` (`MAC_HEX` and `TEXT_MAX` are
public now). `contract::facts::document` makes `relay-facts.json`
(schema `relay-facts.v1`) from the constants and the deployments that the
caller gives. `pod-services`: `ajam-relay.toml` has the middleware
`mw-lax-1.ssh.relay.ajam.dev`; each of the three own relays has the facts
`mw-lax-1-region` and `mw-lax-1-colo`, and `ajam-ts-relay.toml` and
`ajam-iroh-relay.toml` have `measured-version` with a watch of `/health`.
Each release attaches `pod-relay-core-relay-facts.json`. The plants
`services-relay-limit-not-the-contract` and
`services-relay-facts-json-drifts` change one idle limit, and their tests
fail.

- `cargo test -p pod-relay-core -p pod-relay -p pod-services --all-features`:
  each test passes, with
  `crates/pod-services/tests/relay_facts.rs::relay_facts_json_equals_the_model`,
  `crates/pod-services/tests/relay_facts.rs::each_limit_of_the_ssh_relay_is_the_contract_constant`,
  `crates/pod-services/tests/relay_facts.rs::the_version_of_each_own_relay_is_the_contract_version`,
  `crates/pod-relay-core/tests/contract.rs::the_contract_of_each_relay_is_in_relay_facts_json`
  and `crates/pod-relay/tests/contract.rs::the_table_of_closes_is_the_contract_table`.
- `sh scripts/check-wasm.sh`: the module has no import and 232374 bytes
  (budget 327680); the tests pass on `wasm32-wasip1`.

The copies in other repositories change there: podssh moves
`relay-facts.toml` and `relay-limits.toml` to the asset, and each Worker
checks its limits and `MIDDLEWARES` against it (the hand-off lines of
`docs/HANDOFF.md`, by the lead). pod-relay keeps its own copy of the caps
and closes of the reverse road under a test of equality: T-3315. The ts
and iroh deployments pin their contract documents (T-3316).

# T-3103: `pod-relay-core::middleware`: the list of middlewares, the health judgement, the order (preferred, own hosts, slow) and the shapes of `/relays.json` and the DERP map, with a Wasm build (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays", scope item 5 and "Discovery and failover"; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The spec: each Worker has a `MIDDLEWARES` list; from the colo of a request
it probes `https://HOST/health` with a 2.5 s timeout and keeps the result
30 s. "Healthy means a 200 JSON object whose `ok` is not false, which is
not `paused`, and where none of the roads it needs is false." The order:
healthy middlewares under `MIDDLEWARE_SLOW_MS` (750 ms), fastest first, as
`preferred`; the deployment's own hosts; healthy middlewares at or over the
limit, as `slow`. Down middlewares are left out and named in `/health`.
ssh: `pool` entries with `"kind": "middleware"`, `state` and `probe_ms`.
ts: `/relays.json` (`hosts`, each `wss://HOST/derp`) and `/derpmap.json`
with region 900 of the middlewares only. iroh: `/relays.json`, the
middlewares, then the Worker. Today this is
`tcp.ssh.relay.ajam.dev/shared/middlewares.js`; the TS Worker vendors it
and the Rust Worker ports it.

## Premise

- Not read: `shared/middlewares.js` (the repository is private). The port
  needs read access.
- Read: `crates/pod-relay/src/health.rs` (the client's reading of
  `/health`) and `crates/pod-relay/src/rank_list.rs`.
- Read (2026-12-08, through the proxy of the session): `/relays.json`,
  `/health` and `llms-full.txt` of `tcp.ssh.relay.ajam.dev` (version
  2026-12-08-r8: `middleware_policy` with `slow_ms` 150,
  `leave_slow_ms` 200, the minimum of 5 samples in 600 s, two GETs back
  to back); `/relays.json` and `/derpmap.json` of `tcp.ts.relay.ajam.dev`;
  `/relays.json` of `iroh.relay.ajam.dev`; `/health` of
  `mw-lax-1.ssh.relay.ajam.dev`. The shapes of the module follow these
  reads (calls C1737 and C1738).
- Read: `pod_relay::pool::middleware` (T-3205), the reader of the `pool`.

## Approach

1. Pure functions: `judge(status, body, elapsed, needs) -> State`,
   `order(list, states, own_hosts, slow_ms) -> Vec<Entry>`, and the three
   shapes of `/relays.json` and the DERP map, with no I/O and no clock.
   The Worker and the daemon do the probes and the cache.
2. Vectors (`vectors/middlewares.json`): bodies of `/health` and their
   states; lists and their orders; taken from the outputs of
   `middlewares.js` when the access is given, so that the JavaScript and
   the crate agree before the Worker takes the Wasm build.
3. The client half of the order is T-3113.

## Prove

```sh
cargo test -p pod-relay-core --all-features middleware
sh scripts/check-wasm.sh
```

## Start condition

T-3100 and T-3101 are done. The read of `middlewares.js` needs read access
to the operator's Worker repository (question of the reply to GitHub #312).

## Done

2026-12-08, the commit `0fa15b372` and the commit of this section.
`pod_relay_core::middleware` gives `list`, `judge`, `probe`, `faster`,
`Table` (the state of each middleware, serde data for the cache of a
colo), `plan` (`preferred`, own hosts, `slow`; `down` and `unknown` out of
the order) and `shape::{middlewares, ssh_pool, ts_hosts, iroh_hosts,
derp_map, pin}`, sans-IO. The rules of the state are the live contract
r8 (call C1737); the edges are call C1738; the budget of the Worker class
is 327680 bytes (call C1739; the module has 232279 bytes). Each release
attaches `pod-relay-core-middlewares.json`. The check of the vectors
against `middlewares.js` is T-3291.

- `cargo test -p pod-relay-core --all-features`: 22 tests pass, with
  `crates/pod-relay-core/tests/middleware_vectors.rs::each_order_vector_gives_its_order_and_its_shapes`
  and `crates/pod-relay-core/tests/middleware.rs::checked_has_the_form_of_to_iso_string`.
- `cargo test -p pod-relay --all-features --test middleware_core`:
  `crates/pod-relay/tests/middleware_core.rs::the_client_reads_the_pool_that_the_core_writes`
  passes (the core writes the `pool`, `pod_relay::pool::middleware`
  reads it).
- `sh scripts/check-wasm.sh`: the module has no import and 232279 bytes
  (budget 327680); `probe_pod_relay_core` (the token and the middlewares)
  returns 1 under wasmtime 51.0.1; the tests pass on `wasm32-wasip1`. The
  plants `--plant-import` and `--plant-clock` still fail.

# T-3291: Check `vectors/middlewares.json` against the operator's `middlewares.js` and the live shapes of the three relays (GitHub #312)

**Source:** T-3103 (the Approach, item 2: the vectors come from the outputs of `middlewares.js`; the file is private).
**Category:** chore
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`crates/pod-relay-core/vectors/middlewares.json` comes from the spec of
GitHub #312 and from reads of the live `/relays.json`, `/health` and
`/derpmap.json`, not from the code of the Workers. The rules that the
deployments do not show are calls of podcrates (C1737, C1738): the words
of a `reason`, the median of an even number of samples, the place of an
`unknown` middleware, the `paused` and `ok` values that are not booleans,
and the field names `ipv4` and `ipv6` of a `MIDDLEWARES` entry. A Worker
can disagree with the core on each one, and no check finds it.

## Premise

- Not read: `shared/middlewares.js` of the ssh Worker (private).
- Read (2026-12-08): the live shapes of the three relays (T-3103,
  Premise). The live `middlewares` entries also carry
  `probe_median_ms`, `samples`, `reason`, `checked` and `cached`, which
  the core writes.

## Approach

1. When the operator gives read access (question of the reply to GitHub
   #312): run `middlewares.js` on each input of the vectors, and fix the
   core or the file where they disagree, with a call for each change.
2. A live test in `live.yml`: read `/relays.json` of the three relays and
   `/derpmap.json`, and check that each middleware entry has the fields
   and the words of `pod_relay_core::middleware::shape`, and that the
   order of `pool` and `hosts` is `preferred`, own hosts, `slow`.

## Prove

```sh
cargo test -p pod-relay-core --all-features middleware
```

## Start condition

Item 1 waits for read access to the operator's Worker repository. Item 2
has no condition.

# T-3104: `pod-relay-core::docs`: the contract, `llms.txt` and `llms-full.txt` of each relay and each host, made from the model (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays", scope item 6 and "Documents"; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

"Every Cloudflare host and every middleware host serves `/llms.txt` and
`/llms-full.txt`, generated from its live configuration and the `Host`
asked for." Today each is written by hand: `PodUtils/podssh:docs/relay.md`,
`PodUtils/podssh:docs/relay-operator.md` and `serve/spec_doc.rs`, and each Worker's own
files.

## Premise

- Read (podssh `main`): `serve/spec_doc.rs` (264 lines, no tokio) makes the
  role's `/llms-full.txt` from the role's constants, with the lines that
  `podssh relay spec` checks; `PodUtils/podssh:docs/relay.md` is 135 KB.
- Read: `crates/pod-manual/src/llms.rs` gives the form of the two files
  for a command line (`index`, `full`).
- Not measured: whether `pod-manual` builds for wasm32 with no default
  feature.

## Approach

1. `docs::render(relay, host, live) -> Files`: from `contract` (T-3102),
   the deployment facts and the live configuration of the server (the
   roads that are on, the middlewares). The same function serves the
   daemon and, by the Wasm build, the Workers.
2. Take the form of `pod_manual::llms` where it builds for wasm32;
   otherwise move its text helpers into a part that does.
3. Golden tests for each relay and each kind of host; `podssh relay spec`
   moves to `podrelay conform` (T-3110).
4. The contract part of `PodUtils/podssh:docs/relay.md` is made from the model;
   podssh keeps its user guide.

## Prove

```sh
cargo test -p pod-relay-core --all-features docs
```

## Start condition

T-3102 is done.

## Done

2026-12-08, `787d43d2f`. `pod_relay_core::docs` writes `/llms.txt` and
`/llms-full.txt` of each relay (ssh, ts, iroh) and each kind of host
(`Kind::Worker`, `Kind::Middleware`) from `contract`, the deployment facts
(`contract::facts::deployments` reads `vectors/relay-facts.json`), the
`Host` of the request (`docs::site`, `docs::authority`) and the live state
(`Live`: the plan of the middlewares, who mints, the reverse road, the
STUN and QAD ports, the program). The text is ASCII and holds the facts of
the model only (call C1763). `pod_manual::llms` is not the writer (call
C1762). The module builds for `wasm32-unknown-unknown`; the probe of
`examples/wasm-probe` writes the documents of a middleware, and
`sh scripts/check-wasm.sh` passes (module 301776 bytes, budget 327680).
Golden files: the 12 files of `crates/pod-relay-core/vectors/docs/` (each
relay and each kind, `llms.txt` and `llms-full.txt`). Tests:
`crates/pod-relay-core/tests/docs.rs::the_files_of_vectors_docs_equal_the_model`,
`crates/pod-relay-core/tests/docs.rs::each_fact_of_the_contract_is_in_the_full_document`,
`crates/pod-relay-core/tests/docs.rs::the_order_in_the_document_is_the_order_of_relays_json`,
`crates/pod-relay-core/tests/docs.rs::the_host_of_a_request_picks_the_relay_and_the_kind`.

What differs from the live documents (2026-12-08): the structure (the
index with its links and entry points; the full document with its
addresses, token, middlewares with their state and the rule of the probe,
hosts in order, close tables, flow, protocol and limits) is the same; the
sentences are new ASCII-only ASD-STE100 text. These facts of the live text
are not in the model and are not in the documents: the 37 hosts of the ssh
pool with their buckets and placements (the model holds 6 seed hosts),
named relays, the knobs `?family=`, `?path=`, `?dial=lazy`, the knobs of
`/trace`, the brake of 120 each minute, the IPv6 egress rule, the egress by
the VPC binding, `/client/relay.mjs` and `/.well-known/security.txt`, the
column "Meaning and action" of the close tables, the rate limit and the
caches of admission, the protocol of the key feed (ETag,
`X-Allowlist-State`), the DERP map as JSON with its region code and name,
the DERP server key, the shard count of the iroh Worker, PAUSE, and the
Markdown page at `/`. T-3356 adds them to the model. Item 4 (the contract
part of `PodUtils/podssh:docs/relay.md`) and the move of `podssh relay
spec` are the hand-over of T-3355 and T-3110.

# T-3105: `pod-acme` and `pod-tls`: one order with several identifiers (one certificate with several SANs) and the certificate chosen by the server name (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays", scope item 3 and the table "In flight today"; author MEMBER); PodUtils/podssh#404, ask 1 (COORD-168 of podssh; author COLLABORATOR).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A middleware serves `mw-<colo>-<n>.{ssh,ts,iroh}.relay.ajam.dev` on 443
with "one certificate with the three names as SANs, ACME TLS-ALPN-01". The
work is in flight in podssh `relay_serve/certs.rs` and `pod-acme`; under
the ruling it lands in `pod-acme` and `pod-tls`.

## Premise

- Read: `crates/pod-acme/src/lib.rs` (a `Leaf` with `names`; an order
  for one name).
- Read (podssh `main`): `PodUtils/podssh:crates/podssh-cli/src/relay_serve/certs.rs` (367
  lines) reads the pair again on SIGHUP and on a change of the files.
- Not read: podssh's change in flight.

## Approach

1. `pod-acme`: an order with a list of identifiers; one TLS-ALPN-01
   challenge for each, served at once through `pod-tls`'s `Served`; one
   CSR with each name; the renewal of the whole set.
2. `pod-tls`: a server that picks the certificate by the SNI name, and
   one certificate for several names.
3. Port podssh's change in flight when it is handed over (T-3114).
4. Tests against the ACME stand-in of the crate with three identifiers;
   a plant that drops one SAN.

## Prove

```sh
cargo test -p pod-acme --all-features
cargo test -p pod-tls --all-features
```

## Done

2026-12-08, `15640b011` and the commit after it. `pod-acme` takes a
`Names` (one or more DNS names, sorted and lower case; an empty list, a
name given twice, a wildcard and a name that is not a DNS name are
refused by name). `Acme::new(names, ...)`; `order::order` sends an
identifier for each name, answers the TLS-ALPN-01 challenge of each
authorization for its own identifier (`authz.identifier.value`, which
must be one of the set) before it polls them, and finalizes with a CSR of
each name; the chain and `held` are checked against each name, and each
error names the identifier. The store keeps `KEY.pem` (`Names::key`: the
one name, or the sorted names joined by `+`, a digest past 200 bytes), so
a renewal is keyed by the set. The stand-in has the plant
`Plan::drop_name` (a CA that drops a SAN). `pod-tls`'s `Served` gives a
pair for each server name (`set_for`, `clear_for`, `for_name`; SNI), else
the pair served now. Item 3 (the port of podssh's change in flight) is
T-3114. Proof:
`crates/pod-acme/tests/standin_names.rs::one_order_of_three_names_proves_each_by_its_own_challenge_and_gives_one_certificate_of_three_sans`,
`crates/pod-acme/tests/standin_names.rs::a_ca_that_drops_one_name_gives_a_failure_that_names_it_and_nothing_is_kept`,
`crates/pod-acme/tests/standin_names.rs::a_kept_chain_that_lacks_one_name_of_the_set_is_not_held`,
the unit tests of `crates/pod-acme/src/names.rs`
(`a_set_is_sorted_and_lower_case_so_each_order_gives_one_key`),
`a_csr_of_a_set_names_each_name_and_no_other`, and
`a_hello_for_a_name_gets_the_pair_of_that_name_and_another_the_pair_served_now`
of `crates/pod-tls/src/server/served.rs`; the plants
`acme-held-one-name` and `acme-order-san-dropped` are caught.

# T-3106: `pod-relay-serve`: the daemon of a middleware: one listener for several names, ports 443, 80, 3478 and 7842, `/health` with `roads`, budgets for a host of 1 GB, and the binary `podrelay` (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays", scope item 3, "Hosts and roads" and ask 6; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** L
**Status:** partial

## Problem

A middleware (1 vCPU, 1 GB, Debian 13 x86_64, IPv4 only) serves the three
relays from one process: 443/tcp TLS with HTTP/1.1 and HTTP/2 (the ssh
contract, DERP, iroh, `/health`, `/llms.txt`, `/llms-full.txt`); 80/tcp
`/generate_204` and a redirect to 443; 3478/udp STUN; 7842/udp iroh QUIC
address discovery. It needs "`/health` with `roads`, a hardened unit, and
budgets that fit a 1 GB host" and ask 6: "resume buffers, connection caps,
and a memory ceiling the daemon enforces itself". Today it runs `podssh
relay serve`.

## Premise

- Read: T-036 (the import of the role, open) and calls C1681, C1685,
  C1686.
- Read (podssh tree): `PodUtils/podssh:crates/podssh-cli/src/relay_serve.rs` and
  `relay_serve/` (about 130 KB: args, certs, cover, derp, keys_url,
  limits, quic, quota, resumes, roads, sshd).
- Read: `crates/pod-unit` renders a hardened unit (`--print-unit`).
- Not measured: the memory of the role under load on 1 GB.

## Approach

1. After T-036: the daemon over the library: one listener, the server
   names of T-3105, the routes of the three roads by path, the port 80
   answer, the two UDP loops (T-3108, T-3109).
2. `/health` with `ok`, `paused`, `roads` (each road on or off) and the
   contract version of each relay, in the shape that T-3103 judges.
3. Budgets: a cap of connections in all and for each address, a bound of
   all resume buffers, and a ceiling of memory that the daemon counts
   itself and that refuses new sessions with a close code before the
   kernel stops it; the unit adds `MemoryMax`.
4. The binary `podrelay` (C1685): `serve`, `mint`, `docs`, `print-unit`,
   `conform` (T-3110), its manual from `pod-manual`, static Linux musl
   x86_64 and aarch64 in the release.
5. A planned stop sends `1012` on each WebSocket before it ends.

## Prove

```sh
cargo test -p pod-relay-serve --all-features
sh scripts/agent/check.sh
```

## Start condition

T-036 is done (the first part, the listener and `/health`, can start with
T-3100 and T-3105).

## Correction

2026-12-08, the answer of podssh (PodUtils/podssh#405). The daemon takes
`a6343493` and `f88aedc9`, the fixes after them and the items that the
port keeps, as listed in the Correction of T-036. The several `--acme`
names are T-3105 (done: `pod-tls` `Served::set_for` is the resolver by
SNI; podssh's `ByName` is not needed). Its `--print-unit` is
`podrelay print-unit` (T-3301 for the path of a credential).

## Done

2026-12-08, partial (phase 1). Commits `5458ce00a`, `72823a224`,
`cc807fe76`. The crate `pod-relay-serve` and the binary `podrelay`
(feature `cli`): one TLS listener (HTTP/1.1) for several names with the
pair of each name (`pod_tls::server::Served`), the routes by path to the
DERP road (`/derp`, `/derp/probe`, `/derp/latency-check`,
`/generate_204`), the iroh road (`/relay`, `/ping`) and `/health` with
`roads` by the names of `pod_relay_core::middleware::Relay::road`; `501`
for each path of the ssh contract and the documents; port 80 with
`/generate_204` and `308` to HTTPS; STUN and QUIC address discovery on
the caller's sockets; `TCP_NODELAY` on each accepted socket
(PodUtils/podssh@b5355506); the cap of connections (closed at the accept)
and the memory ceiling (`VmRSS`; the close `1013` of a new session,
`/health` `ok: false`) (calls C1755 to C1758). `podrelay serve` takes the
names, a certificate from files or ACME, the ports, the iroh secrets, the
DERP keys from a file or a URL with its bearer file, the cap and the
ceiling; `podrelay print-unit` writes the unit with each secret file as a
credential, `CAP_NET_BIND_SERVICE` and `MemoryMax=`; the help and the
manual from `pod-manual`. `cargo test -p pod-relay-serve --all-features`:
13 unit tests, 9 of the binary, 5 of
`crates/pod-relay-serve/tests/daemon.rs` (among them
`crates/pod-relay-serve/tests/daemon.rs::a_derp_client_and_two_iroh_clients_pass_through_one_listener`
and
`crates/pod-relay-serve/tests/daemon.rs::the_cap_closes_a_connection_past_it_before_its_tls`),
each passed; a run of the debug binary on the loopback answered `/health`,
`308` and `501`. The release profile needs no lines (T-3302): the binary
takes the root profile.

Left: the road of the ssh contract, the resume buffers and their bound
(T-036); `podrelay conform` (T-3110); `podrelay mint` and `podrelay docs`
(T-3345); HTTP/2 (T-3346); a cap of each source and the close `1012` at a
planned stop (T-3347); the static binaries of the release, the installer
and the lab (T-3348); the v3 URLs of the iroh road (T-3349).

# T-3107: `pod-derp`: the server road (the hub from podssh's `serve/derp*.rs`), its admission by a key list from a URL, and a sans-IO hub (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays", scope item 2 and "Admission"; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

DERP on a middleware: `Upgrade: DERP` and the WebSocket subprotocol `derp`
at `/derp`, `/derp/probe`, `/derp/latency-check`, `/generate_204`.
Admission: "the Worker's node-key allowlist (KV) is the one source. The
middleware fetches it from `GET
https://tcp.ts.relay.ajam.dev/v1/middleware/derp-keys` with a bearer token
and refreshes it every 60 s. The answer is in the `--derp-keys` file
format. The middleware keeps the last good copy on disk and refuses every
key until its first fetch. It keeps a stale copy up to 30 days."

## Premise

- Read (podssh `main`): `serve/derp.rs` (256 lines) and
  `serve/derp_hub.rs` (233 lines) on tokio, with derper's frames (v1.104.4)
  from podssh's own `derp::frame`; `relay_serve/keys_url.rs` (309 lines)
  fetches a key list of `--mint keys:URL` with a TTL and a stale bound.
- Read: `crates/pod-derp/src/frame.rs`, `key.rs` and `standin.rs` (the
  stand-in server of the tests, 328 lines).
- Not read: the change in flight of podssh (`--derp-keys-url`).

## Approach

1. Split `pod-derp`: the frames, the keys and a sans-IO hub (which key is
   up, where a packet goes) with no default feature, so that it builds for
   wasm32; `client` (today's code) and `server` (the road on tokio) as
   features.
2. The server road takes both upgrade forms and the three probe paths.
3. The admission: a list from a file or a URL, the bearer from a file,
   a refresh each 60 s, the last good copy on disk (written whole), no key
   before the first good copy, a stale copy kept 30 days.
4. The stand-in moves on the server road. Tests: a stock frame exchange,
   a refused key (`1008`), a fetch that fails after a good one, a start
   with no copy.

## Prove

```sh
cargo test -p pod-derp --all-features server
```

## Start condition

T-3106 has its listener.

## Done

2026-12-08, commits `ea8d79f8a` and `ff7511e7c` (the source:
PodUtils/podssh@f88aedc9, with the rate of the lines of
PodUtils/podssh@1b257772; `crates/pod-derp/SOURCES`). `pod-derp` has the
feature `server` (module `server`): the sans-IO hub (`server::hub`: the
clients, the route of a packet, the frames of the handshake, a refused
key said once in ten minutes with the count between), both upgrade forms
and the three probes sans-IO (`server::http`), the admission by a file or
by the copy of a feed (`server::keys::Admission`: the list read again at
each login, nobody before the first answer, a copy kept 30 days from its
mtime), the rules of the feed sans-IO (`server::feed::Feed`: an empty 200
is the list with a warning, a 304 to the ETag touches the copy, another
answer keeps it, `Retry-After` delays the next ask, `/health`'s
`derp_list`), the feed on tokio with the caller's fetch and the bearer read
again for each ask (`server::feed_task`), and the road on tokio
(`server::serve::DerpServer`). The paths and the closes come from
`pod_relay_core::contract::ts` (calls C1749, C1750, C1751). Tests:
`crates/pod-derp/tests/derp_server.rs::a_client_of_this_crate_reaches_a_node_through_the_websocket_form`,
`two_clients_of_the_raw_form_exchange_a_packet_and_a_ping`,
`a_key_that_the_list_does_not_name_is_closed_with_1008_not_authorized`,
`a_feed_s_copy_admits_nobody_before_its_first_answer_and_keeps_its_keys_after_a_failure`,
`the_three_probes_answer_on_the_server_road`; the unit tests of
`server::hub`, `server::http`, `server::keys` and `server::feed`. Left:
the build for wasm32 (Approach 1) is T-3335; the stand-in stays apart
(C1751); the wiring into the daemon is T-3106's.

# T-3108: `pod-turn` and `pod-relay-serve`: a STUN responder on 3478/udp with a rate bound for each source (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays", the table "In flight today": "STUN responder: none (`pod-turn` codec)"; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

DERP's net check asks a STUN server on the DERP host (3478/udp). No server
of PodUtils answers STUN; `pod-turn` has the codec only.

## Premise

- Read: `crates/pod-turn/src/stun.rs` (`binding_request`,
  `binding_success`, the constants of the Binding methods).
- Read: T-829 (done): the dig study gave the STUN responder as an idea to
  podssh.

## Approach

1. `pod_turn::stun::answer(request, from) -> Option<Vec<u8>>`: a Binding
   success with XOR-MAPPED-ADDRESS for a valid Binding request; no answer
   to each other packet. Pure; it builds for wasm32 with the `stun`
   feature.
2. The loop of `pod-relay-serve` on 3478/udp: a token bucket for each
   source address, and an answer never larger than the request plus the
   address attribute, so the port does not amplify.
3. Tests: Tailscale's request bytes and RFC 5769's vectors; a flood from
   one source is cut.

## Prove

```sh
cargo test -p pod-turn --all-features stun
```

## Done

2026-12-08, commit `f2a843e5`. The port of `serve/stun.rs` of
`PodUtils/podssh@f88aedc9` (`answer`, the loop, its two tests), with the
rate bound added:

- `pod_turn::stun::answer(request, from)`: a Binding success with
  XOR-MAPPED-ADDRESS for a well-formed Binding request (a FINGERPRINT, when
  present, must be last and match); no answer to each other datagram; the
  answer is never larger than the request plus the address attribute
  (call C1743). It builds for `wasm32-unknown-unknown` with the feature
  `stun` alone.
- `pod_turn::stun::{Limit, Rates}`: a token bucket for each source (an IPv4
  address or an IPv6 /64) and one in total, on the caller's clock
  (`Duration`), with a bound on the table (call C1744). The QAD port of
  T-3109 takes the same limit.
- `pod_turn::stun::serve(socket, rates)` (feature `stun-serve`): the loop
  on a tokio UDP socket that the caller bound. The daemon of T-036 binds
  3478/udp and spawns it.

Tests: `cargo test -p pod-turn --all-features`: the lib (47) and each test
file pass;
`crates/pod-turn/src/stun_answer_tests.rs::a_binding_request_gets_its_source_in_xor_mapped_address`
(IPv4, mapped IPv4, IPv6; a header alone and Tailscale's form),
`rfc_5769_s_request_gets_the_address_of_its_response`,
`each_other_datagram_gets_no_answer`,
`an_answer_is_never_larger_than_the_request_and_the_address`,
`a_flood_from_one_source_is_cut_and_others_are_not`,
`an_ipv6_64_and_a_mapped_ipv4_are_one_source`,
`the_total_bucket_cuts_many_sources`,
`a_full_table_refuses_a_new_source_until_an_idle_one_is_dropped`;
`crates/pod-turn/tests/stun_serve.rs::a_binding_request_gets_its_address_over_the_loopback`
and `a_flood_from_one_source_gets_its_burst_alone`.

# T-3109: `pod-iroh`: the server road over `vendor/iroh-relay` with the gate of an `iroh` token and QUIC address discovery on 7842/udp (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays", scope item 2 and "Admission"; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

"iroh: public with no rate limit, but self-minted like the ssh relay. A
live `iroh` token on `/relay`, sent as `Authorization: Bearer` (native iroh
1.6, `ClientBuilder::auth_token`) or `?token=` (Wasm)." The middleware
serves `/relay` and `/ping` on 443 and QAD on 7842/udp; QAD "exists nowhere
on the server side".

## Premise

- Read (podssh `main`): `serve/meet_iroh.rs` (317 lines) serves `/relay`
  with iroh-relay's server code (`Clients`, `AccessControl`) behind the
  role's listener; `meet_iroh_urls.rs` gives protocol version 3.
- Read: `vendor/iroh-relay/Cargo.toml` has the feature `server`;
  `crates/pod-iroh/src/test_relay.rs` runs iroh's own server for tests.
- Not measured: a build of the iroh-relay protos for wasm32 (T-3112).

## Approach

1. `pod-iroh` feature `server`: the route of `/relay` and `/ping` on a
   caller's stream (podssh's code, ported to `pod-ws`), the access hook
   that takes a live `iroh` token (T-3100) from the header or the query,
   and never writes the query in a log.
2. QAD on 7842/udp with iroh-relay's server; the bound of T-3108 for each
   source.
3. Tests: a pair of iroh 1.6 endpoints, relay-only, through the road with
   a token and refused with none or an expired one; a QAD answer.

## Prove

```sh
cargo test -p pod-iroh --all-features --lib serve::
cargo test -p pod-iroh --all-features --test serve_relay --test serve_qad
```

## Start condition

T-3100 is done and T-3106 has its listener.

## Done

2026-12-08, commits `d30f60747` and the commit before it on the branch of
the worker. `pod-iroh` has the feature `server` with the module `serve`:

- `Relay::serve(stream, head, pending)`: `/relay` on a stream whose head
  the caller read, ported from podssh's `serve/meet_iroh.rs` (crate `podssh-relay`)
  at `f88aedc9` (`SOURCES`): iroh-relay's handshake, hook of access and
  registry of clients over a `pod-ws` session; v3 where the relay holds
  its URLs (`set_urls`), else v2 and v1. `ping()` answers `/ping`.
- `Gate`: a live `ephm1` token of the scope `iroh`
  (`pod_relay_core::token::verify` with a list of secrets), read with
  `token::plain::from_request` from `Authorization: Bearer` or `?token=`
  (decoded); else 401 with `WWW-Authenticate: Bearer` before the upgrade.
  No refusal and no `Outcome` holds the token or the query. The `Gate` is
  also iroh-relay's `AccessControl` (call C1752).
- `qad::spawn(socket, tls, rates)`: iroh-relay's own QUIC server of
  address discovery on the caller's UDP socket, each attempt under
  `pod_turn::stun::Limit` of its source (call C1753), by the patch
  `vendor/patches/iroh-relay/0004-qad-socket-and-admit.patch`
  (`QuicConfig::from_socket`, `QuicAdmit`; `scripts/check-vendor.py`
  passes; the reproduce command is in `crates/pod-iroh/README.md`).

Tests: `crates/pod-iroh/tests/serve_relay.rs::two_clients_with_live_iroh_tokens_meet_through_the_road`,
`crates/pod-iroh/tests/serve_relay.rs::a_client_with_no_token_or_a_refused_token_gets_401`
(no token, an ended one, one of `forward`, one of another secret: each
401), `the_401_asks_for_a_bearer_and_never_echoes_the_token`,
`a_live_token_in_the_query_opens_the_upgrade`,
`a_v3_client_meets_where_the_road_holds_its_url_and_not_where_it_does_not`,
`the_gate_as_iroh_relay_s_hook_denies_a_client_with_no_token`;
`crates/pod-iroh/tests/serve_qad.rs::a_client_learns_its_own_address_from_the_server_on_the_caller_s_socket`,
`crates/pod-iroh/tests/serve_qad.rs::an_attempt_past_the_burst_of_its_source_gets_no_answer`;
the unit tests `serve::tests` (the version table and the head of
podssh's `meet_iroh_tests.rs`, the gate). The plants
`iroh-serve-gate-open` and `iroh-qad-no-bound` are caught.
`cargo test -p pod-iroh --all-features` passes.

Left to other entries: the listener of the middleware that routes
`/relay`, `/ping` and `/generate_204` and binds 7842/udp (T-3106); the
Worker's `proto.rs` and `route.rs` in `pod_relay_core::iroh` (T-3112; the
source is private). Hand-off to podssh: `relay serve` takes
`pod_iroh::serve::{Relay, Gate, qad}` in place of `serve/meet_iroh.rs`
and `serve/qad.rs` (its QAD then gets a bound of each source).

# T-3110: `podrelay conform`: one conformance harness for the three relays, against any `https://HOST` (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays", scope item 7 and ask 4; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

Ask 4: "A relay conformance tool in podcrates, for the three relays,
runnable against `https://HOST`. Its first job: a token minted by a Worker
opens a session on the middleware, and the reverse."

## Premise

- Read: `crates/pod-relay/tests/e2e_harness` and `tests/stand_in` (the
  client against stand-ins); T-361 (the end-to-end tests against the role
  and workerd).
- Read (podssh): `podssh relay spec` checks the lines of a relay's
  `/llms-full.txt` against `PodUtils/podssh:crates/podssh-probe/facts`.

## Approach

1. A module `conform` of `pod-relay-serve` with the clients of
   `pod-relay`, `pod-derp` and `pod-iroh`; the command `podrelay conform
   HOST...` gives one line for each case and an exit code.
2. The cases: the shape of `/health`, `/relays.json`, `/llms.txt`; a mint
   on host A and a session on host B for each pair of hosts (the first
   job); a token of the wrong scope refused; the close codes; a DERP
   exchange between two keys; an iroh exchange; STUN and QAD where the
   host has them.
3. The same cases run on each push against the daemon on the loopback,
   and by hand or in `live.yml` against the deployments.

## Prove

```sh
cargo test -p pod-relay-serve --all-features conform
```

## Start condition

T-3106 is done.

## Done

2026-12-10, commit `e760bf09`. Items 1 and 2, and item 3 on each push and in
`live.yml`. `pod_relay_serve::conform` and `podrelay conform HOST...`
(`--target`, `--addr`, `--ca-file`, `--stun-port`, `--qad-port`,
`--timeout`, `--json`; exit 0, 1, 64, 78; help and manual from
`pod-manual`). A host takes its relay and its kind (Worker or middleware)
from the facts of `pod-relay-core`, else from a label of its name, else
from `RELAY=NAME`. The rows: `health` (`middleware::judge`), `llms.txt`,
`contract version`, `close codes` (ssh, ts), `relays.json`, `mint`,
`wrong token refused`, `wrong scope refused`, `token opens a session` for
each ordered pair of hosts of one relay (`426` before the upgrade, a whole
session with `--target`, an iroh login), `DERP exchange` (`pod-derp`),
`iroh exchange` and `QUIC address discovery` (iroh-relay's own clients),
`STUN` (`pod-turn`). Each row is pass, fail with the reason, or not seen
with the reason; the exit is 0 when no row failed and each required row
passed. Tests: `tests/conform.rs` (the daemon on the loopback: each row of
the three relays passes; a host given as the wrong relay fails) and the
unit tests of `conform`. Plant: `relay-serve-conform-closes-any`.
`live.yml` (job `live`) runs `podrelay conform` against the origin, the
other hosts and the middlewares of each relay of the facts.

Left: the first run of that step of `live.yml`, which the lead dispatches.
The row of a token with no `--target` reads the order of the middleware
(the token before the `426`); a Worker that answers `426` first fails the
rows `wrong token refused` and `wrong scope refused`, and that finding
then becomes an entry. The close codes on the wire (a target that closes)
wait for the test bed of T-3111.

2026-12-10, the first live run: `live` run 48491715093 (job 148963974551,
the step "podrelay conform against the deployments and middlewares of the
three relays", at `13357bf1`): 139 pass, 21 fail, 4 not seen. Each row of
the tokens passed: `wrong token refused` and `wrong scope refused` on each
host of the ssh and iroh relays (the Workers refuse a token before the
`426`), and `token opens a session` for each of the 64 ordered pairs of the
ssh relay and the 2 pairs of the iroh relay, a Worker and the middleware
both ways (the first job of GitHub #312). `iroh exchange` passed on the
Worker and the middleware, QUIC address discovery and STUN on the
middleware. The 21 failures:

| Rows | Class | Action |
| --- | --- | --- |
| `contract version` of the 7 hosts of the ssh Worker (the version is in headings, not in bold) | harness | T-4397 (done) |
| `close codes` of `tcp.ts` (the Worker gives a list, not a table) | harness | T-4397 (done) |
| `DERP exchange` of `tcp.ts` and `mw-lax-1.ts` (`1008 not authorized`: the relay admits known keys alone) | harness | T-4397 (done): the run admits its keys at `POST /v1/admit` |
| `llms.txt`, `contract version`, `relays.json` and `mint` of `iroh.relay.ajam.dev` (`500`) | deployment | T-4398 |
| `contract version` of the three names of `mw-lax-1`, `close codes` of `mw-lax-1.ssh` and `mw-lax-1.ts`, `relays.json` of `mw-lax-1.iroh` and `mw-lax-1.ts` (podssh 1.1.0-beta.3, contract 2026-10-03-r2) | deployment | T-4399 |

Commit `13cb04ab`. The harness side is complete. The next live run proves
the admission of T-4397 against the deployments; T-4398 and T-4399 wait for the operator
(one COORD issue to podssh, which the lead posts).

The second live run (`live` run 48501825514, 2026-12-10 08:10 UTC, at
`757b3b15`) proved the admission of T-4397: 152 checks pass, and the DERP
exchange passes on `tcp.ts` and `mw-lax-1.ts`.

# T-4397: `podrelay conform`: the rows of the version, the close codes and the DERP exchange read the deployments as the contract gives them

**Source:** T-3110 (the first live run: `live` run 48491715093, job 148963974551, 2026-12-10).
**Category:** defect
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The first run of `podrelay conform` against the deployments failed rows
where the deployments obey the contract:

- `contract version`: the row wanted the version in bold
  (`**2026-12-08-r8**`), the form of the generated document. The ssh
  Worker names its version in headings ("## Forward close codes (version
  2026-12-08-r8)"), so the row failed on each of its seven hosts.
- `close codes`: the row wanted a table row (`| 1008 | not authorized |`).
  The ts Worker gives its closes as a list ("Close codes: `1008` not
  authorized / bad client info / duplicate login / mesh not supported;
  `1009` frame too large; `1003` binary frames only."), so the row failed
  with "6 close code(s) ... the first: 1008 not authorized".
- `DERP exchange`: the row logged in two new keys. The ts relay admits
  known keys alone (fail-closed) and closes another login with `1008 not
  authorized`; its contract gives a self-service admission at the origin
  (`POST /v1/admit`, `nodekey:<64 hex>`, a `ttl` of 120 s to 72 h), which
  the Worker takes at once in one isolate and within about a minute in
  the others, and a middleware within about 2 minutes. The row failed on
  the Worker and on the middleware.
- The words of a `5xx` gave the status alone, so the operator cannot find
  the request in the logs of a Worker.

## Premise

- Read: the log of job 148963974551 (139 pass, 21 fail, 4 not seen).
- Read (2026-12-10, GET through the proxy of the session):
  `/llms-full.txt` of `tcp.ssh`, `tcp.ts`, `iroh` and the three names of
  `mw-lax-1` under `relay.ajam.dev`. The ssh Worker names
  `2026-12-08-r8` in two headings and in no bold text; the ts Worker gives
  "Version **2026-12-08-r8**" and the list of closes above, and the section
  "Admission: self-service" (the request, the answer `200`, the reach, the
  fail-closed refusal).
- Not measured: a run of the harness against the deployments from this
  host (a run mints tokens and logs in; the live step of `live.yml` does
  it).

## Approach

1. `conform::doc`: a version is a whole word (`YYYY-MM-DD-rN`) anywhere in
   the document; a failure names the versions that the document gives. A
   close is a row of a table or an item of a list after a code in
   backticks.
2. `conform::derp`: at the start of the run, two keys for each place of
   admission (the origin of the deployment of the facts, else the host)
   are admitted with `POST /v1/admit?ttl=900`. A login that the host
   refuses with `not authorized` tries again each 5 s until 150 s after
   the admission. A place with no admission road (`404`, `405`) makes the
   row optional and not seen; a failed admission fails the row with its
   words.
3. `web::answered`: the words of an answer that a case did not want add
   the first line of the body (the value of a `token` key left out) and
   the `cf-ray`.

## Prove

```sh
cargo test -p pod-relay-serve --all-features conform
```

## Done

2026-12-10, commit `13cb04ab`. `conform::doc` (the tests
`a_version_is_a_whole_word_in_a_heading_or_in_bold`,
`a_close_is_a_row_of_a_table_or_an_item_of_a_list`,
`the_document_of_the_model_has_the_version_and_each_close`),
`conform::derp` (`a_host_of_the_facts_admits_at_its_origin_another_at_itself`,
`the_life_of_an_admission_is_in_the_bounds_of_the_contract`), and
`web::answered` (`an_answer_that_a_case_did_not_want_says_its_body_and_its_ray`).
`tests/conform.rs`: `a_closed_derp_with_no_admission_road_is_not_seen` (the
daemon with an empty list of keys). The two document checks against the
documents read on 2026-12-10: each Worker passes the version and the
close codes; each name of `mw-lax-1` fails them (T-4399).
`cargo test -p pod-relay-serve --all-features conform`: 9 unit tests and
3 tests of `tests/conform.rs` pass. Plants: `relay-serve-conform-closes-any`
(its patch moves to `conform/doc.rs`) and `relay-serve-conform-derp-refused`.
The manual of `podrelay conform` (and `man/`) says that the run admits its
two DERP keys at the origin of the ts relay for 15 minutes.

The second live run (`live` run 48501825514, 2026-12-10 08:10 UTC, at
`757b3b15`) proved the admission against the deployments: both rows of the
DERP exchange (`tcp.ts` and `mw-lax-1.ts`) pass, and 152 checks pass.

# T-4398: The iroh Worker `iroh.relay.ajam.dev` answers `500` to `/llms.txt`, `/llms-full.txt`, `/relays.json` and `POST /v1/mint`

**Source:** T-3110 (the first live run: `live` run 48491715093, job 148963974551, 2026-12-10).
**Category:** defect
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** open

## Problem

In the live run, the iroh Worker failed four rows:

```text
fail     iroh iroh.relay.ajam.dev llms.txt: GET /llms.txt answered 500
fail     iroh iroh.relay.ajam.dev contract version: GET /llms-full.txt answered 500
fail     iroh iroh.relay.ajam.dev relays.json: GET /relays.json answered 500
fail     iroh iroh.relay.ajam.dev mint (optional): POST /v1/mint answered 500
```

In the same run, its `/health` passed, a token of `mw-lax-1.iroh` opened
an iroh session on it, and its `iroh exchange` passed. So the relay road
and the secret of the tokens work; the documents and the mint fail.

The second live run (`live` run 48501825514, 2026-12-10 08:10 UTC, at
`757b3b15`) shows the same `500` on three documents, each with the body
`error code: 1101` (Cloudflare: the Worker script threw):

| Path | cf-ray |
| --- | --- |
| `/llms.txt` | `a67ac5d09e97ff03-PDX` |
| `/llms-full.txt` | `a67ac5d0bed0ff03-PDX` |
| `/relays.json` | `a67ac5d0ef08ff03-PDX` |

The rays are in a comment on COORD-184 (PodUtils/podcrates#334). The fault
is a script that throws, not a route that is missing.

## Premise

- Read: the log of job 148963974551 (07:06 to 07:08 UTC, a runner of
  GitHub).
- Measured (2026-12-10, about 07:15 UTC, GET through the proxy of this session,
  with the `User-Agent` of the harness and with none): `/llms.txt`,
  `/llms-full.txt` and `/relays.json` answer `200`; `/relays.json` gives
  `"version": "2026-12-08-r6"`. The fault did not show from this host.
- Not measured: `POST /v1/mint` from this host (no token is minted outside
  `live.yml`); the colo of the runner; the logs of the Worker.

## Approach

1. The next live run gives the first line of the body and the `cf-ray` of
   each `500` (T-4397).
2. The operator reads the logs of the Worker for those rays (the deploy
   of the Worker repository `iroh.relay.ajam.dev`), fixes the fault there,
   and answers the COORD issue of T-3110.
3. A live run that passes the four rows closes the entry.

## Prove

```sh
cargo run -p pod-relay-serve --features cli --bin podrelay -- conform iroh.relay.ajam.dev
```

## Start condition

The operator answers the COORD issue of T-3110, or a live run passes the
four rows.

The operator answers through PodUtils/podssh#410 (problem 9); the entry 1257 of podssh is blocked on the operator.

# T-4480: A client's probe of a middleware takes a stale build as healthy: `judge` does not read the contract version or the service of `/health`

**Source:** T-3113 (the order of the default lists of `pod-iroh` and `pod-derp`; T-4399).
**Category:** defect
**Milestone:** M2
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`pod_relay_core::middleware::judge` takes each 200 JSON object of
`/health` whose `ok`, `paused` and `roads.ROAD` do not refuse. The build of
`mw-lax-1` (T-4399) gives `"contract": "2026-10-03-r2"` and serves the ssh
relay at the ts and iroh names. A client that probes it and gives the
record to `pod_iroh::relays::default_urls_with` or
`pod_derp::servers::operator_with` can put it before the Worker as
`preferred`.

## Premise

- Read: `crates/pod-relay-core/src/middleware.rs` (`judge`, `probe`).
- Not read: the `/health` of the current `middlewares.js`; `judge` follows
  the live contract r8 (call C1737) and the vectors of T-3291.

## Approach

1. A client check beside `judge` (not in it: the Worker keeps the rules of
   the vectors): a middleware whose `/health` names a `contract` that is
   not the pin of the relay (`pod_relay_core::contract`), or a `service`
   of another relay, is `down` with its own `Reason`.
2. A test with the `/health` of the stale build and with a current one.

## Prove

```sh
cargo test -p pod-relay-core --all-features middleware
```

# T-4399: The middleware `mw-lax-1` runs podssh 1.1.0-beta.3: its documents give the contract 2026-10-03-r2, no close codes of the forward road and of DERP, and the ssh relay's `/relays.json` at the iroh and ts names

**Source:** T-3110 (the first live run: `live` run 48491715093, job 148963974551, 2026-12-10).
**Category:** defect
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** open

## Problem

The rows of the documents failed on each name of the middleware `mw-lax-1`:

```text
fail     iroh mw-lax-1.iroh.relay.ajam.dev contract version: /llms-full.txt does not name the contract version 2026-12-08-r6 of this build
fail     iroh mw-lax-1.iroh.relay.ajam.dev relays.json: /relays.json names the service "tcp-ssh-relay", not iroh-relay
fail     ssh  mw-lax-1.ssh.relay.ajam.dev contract version: /llms-full.txt does not name the contract version 2026-12-08-r8 of this build
fail     ssh  mw-lax-1.ssh.relay.ajam.dev close codes: 18 close code(s) of the contract are not in the document, the first: 1000 target closed
fail     ts   mw-lax-1.ts.relay.ajam.dev contract version: /llms-full.txt does not name the contract version 2026-12-08-r8 of this build
fail     ts   mw-lax-1.ts.relay.ajam.dev close codes: 6 close code(s) of the contract are not in the document, the first: 1008 not authorized
fail     ts   mw-lax-1.ts.relay.ajam.dev relays.json: /relays.json names the service "tcp-ssh-relay", not tailscale-relay
```

The cause is the build of the middleware, not the harness: its `/health`
gives `"contract":"2026-10-03-r2"` and `"version":"podssh 1.1.0-beta.3"`,
and its `/llms-full.txt` says "a `podssh relay serve` role (podssh
1.1.0-beta.3), serving the contract of version 2026-10-03-r2". The facts
pin 2026-12-08-r8 (ssh, ts) and 2026-12-08-r6 (iroh) for each deployment
(`relay-facts.json`, `pin.version`), and the Workers give these versions.

## Premise

- Read (2026-12-10, GET through the proxy of this session): `/health`,
  `/llms-full.txt` and `/relays.json` of the three names of `mw-lax-1`.
  `/relays.json` gives `"service": "tcp-ssh-relay"` and `"version":
  "podssh 1.1.0-beta.3"` at each of the three names. The ssh document has
  only the table "Reverse close codes (version 2026-10-03-r2)"; the ts
  document has no close code.
- Read: `pod-relay-serve` at v0.93.0 serves `/relays.json` of the ts and
  iroh relays at their names (T-3466, commit `d81c23b7`) and the generated
  documents with the version and each close (the test
  `the_document_of_the_model_has_the_version_and_each_close`).
- With the checks of T-4397, each name of `mw-lax-1` still fails the
  version, and the ssh and ts names fail the close codes.

## Approach

1. The operator runs the middleware on a build of `pod-relay-serve` of
   podcrates v0.93.0 or later: the daemon `podrelay` of the release
   (T-3348), or a podssh that took `pod-relay-serve` (T-3114).
2. The next live run passes the rows `contract version`, `close codes`
   and `relays.json` of the three names of `mw-lax-1`.

## Prove

```sh
cargo run -p pod-relay-serve --features cli --bin podrelay -- conform mw-lax-1.ssh.relay.ajam.dev mw-lax-1.ts.relay.ajam.dev mw-lax-1.iroh.relay.ajam.dev
```

## Start condition

The operator redeploys the middleware (the COORD issue of T-3110).

The operator answers through PodUtils/podssh#410 (problem 9); the entry 1257 of podssh is blocked on the operator.

# T-3111: The test bed of the three relays: a stock `tailscaled` pair forced through region 900, an iroh 1.6 pair relay-only and a TCP target (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays", ask 5; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

Ask 5: "A test bed: a stock `tailscaled` pair forced through region 900,
an iroh 1.6 endpoint pair relay-only, and a TCP target. This becomes a
podcrates integration test that siblings never copy."

## Premise

- Read: `crates/pod-testkit` has a headscale harness (call C1073).
- Not read: whether static-pkgs publishes a static `tailscaled`.

## Approach

1. A workflow job (Linux) that starts the daemon of T-3106 on the
   loopback with a test certificate, a headscale and two `tailscaled` with
   a DERP map of region 900 alone, two iroh endpoints with the relay alone,
   and a TCP echo target.
2. The checks: a ping between the two `tailscaled` through DERP, a stream
   between the iroh endpoints, an ssh contract session to the target.
3. Each binary is pinned by SHA-256 (static-pkgs or the release of its
   project).

## Prove

```sh
cargo test -p pod-relay-serve --all-features --test bed -- --ignored
```

## Start condition

T-3107 and T-3109 are done.

# T-3112: The Worker cores: the Wasm builds that the three Workers run, with the rules of the platform (writes of 32 KiB, a bound on queued bytes, IPv6, `1012`), and a run in workerd (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays", scope items 1 and 5, and asks 2 and 3; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** L
**Status:** open

## Problem

The Workers become "thin shells over podcrates builds". Ask 2: "workerd#7074
(one write over 64 KiB breaks the next read) is still open, so a core write
must go out in pieces of 32 KiB or less. `WebSocket.bufferedAmount` is now
real in workerd, and queued bytes count toward the 128 MB isolate limit, so
a core should bound its queues on it. Refuse an IPv6 target before the
upgrade when the egress has no route. Send `1012` before a planned stop."
Ask 3: workers-rs 0.9 has the hibernation API; workerd can host Durable
Objects itself (experimental).

## Premise

- Read: the ruling "The relay Worker (Q-A7)" and call C1681.
- Read: `PodUtils/podrelay-worker` holds a design only (its tree on
  2026-12-08: `README.md`, `TODO/`, `docs/`).
- Not read: the three Worker repositories (private).
- Not measured: the build of iroh-relay's protos and of `pod-derp`'s hub
  for wasm32.

## Approach

1. The rules of ask 2 as code of `pod-relay-core` that both the daemon and
   the Workers use: a writer that cuts at 32 KiB, a queue bound that the
   shell feeds with `bufferedAmount`, the IPv6 refusal, the `1012` stop.
2. A study: which parts of `pod-derp` (T-3107) and of iroh-relay build for
   wasm32; each part that builds joins the check of T-3101.
3. The ssh contract core as a state machine of one Durable Object, with a
   thin shell in `PodUtils/podrelay-worker` (or the operator's repository,
   question of the reply); its run in workerd on the loopback with the
   cases of T-3110 (step 2 of T-361).
4. A later study: the daemon runs the same core in workerd's own Durable
   Objects.

## Prove

```sh
sh scripts/check-wasm.sh
cargo test -p pod-relay-core --all-features worker
```

## Start condition

T-3103 and T-3110 are done.

# T-3113: The clients: `pod-relay` puts a `preferred` middleware before the default host, `pod-iroh` takes the operator's relays then n0's, and the DERP host list comes from `pod-services` (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays", scope item 5 and the table "In flight today"; author MEMBER).
**Category:** feature
**Milestone:** M2
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The table of work in flight: "middleware ordering in the client, iroh
defaults (operator's relays, then n0), `podssh ts` host list: podssh
client, `pod-services` -> `pod-relay`, `pod-iroh`, `pod-services`."

## Premise

- Read: `crates/pod-relay/src/rank_list.rs`, `pool.rs` and `health.rs`;
  `crates/pod-iroh/src/relays.rs`; `crates/pod-services/services/n0-iroh-relay.toml`.
- Not read: podssh's client change in flight.

## Approach

1. `pod-relay`: a `/relays.json` entry of `"kind": "middleware"` with
   `state` `preferred` goes before the default host in the rank; `slow`
   after the deployment's hosts (the order of T-3103).
2. `pod-iroh`: the default relay list is the operator's middlewares, then
   `iroh.relay.ajam.dev`, then n0's, from `pod-services`.
3. `pod-derp`: the host list of the operator's DERP relay from
   `pod-services`, for `podssh ts`.

## Prove

```sh
cargo test -p pod-relay --all-features rank
cargo test -p pod-iroh --all-features relays
```

## Start condition

T-3103 is done.

## Correction

2026-12-08, PodUtils/podssh#404 (COORD-168): the client half of item 1
(a `preferred` middleware before the default host) is T-3205, with no wait
for T-3103: the Worker already sends `kind`, `state` and `probe_ms`. The
token of each iroh relay is T-3206; the facts of the operator's iroh
relays and of the middleware of the DERP relay are T-3207. Item 2 (the
default relay list of `pod-iroh`) and item 3 stay here.

## Done

2026-12-10, the commits `9b5a8141` and `818e8367` (this section), and the commit of call C2422. The
order is `pod_relay_core::middleware::plan` (T-3103) through the new
`pod_relay_core::middleware::in_order`, which the shapes of `/relays.json`
also use: each `preferred` middleware, the own hosts, each `slow`
middleware; a `down` or `unknown` middleware is out.

- `pod-services` (feature `relays`): `relays::{middlewares, states,
  in_order_of}`. A middleware is an endpoint with the fact `NAME-colo`; its
  state is the fact `NAME-state` (a word of `State::parse`), and a record
  of the caller's probes (`Table`) replaces it. An own host is each other
  endpoint of the role `relay` or of no role.
- `pod-iroh`: `relays::default_urls` (the table of `select` and of an
  empty `Options::relays`) is `own_urls` (`ajam-iroh-relay` in that order),
  then `n0_urls`; `default_urls_with(&Table)` and `defaults_with(&Table)`
  take the caller's probes; `n0()` serves `pkarr::n0_relays`. A list of the
  caller (the flag, the variable, `Options::relays`) wins over the table.
- `pod-derp`: `servers::operator()` and `operator_with(&Table)` give the
  hosts of `ajam-ts-relay` for `podssh ts`; `Dialer::with_servers` with no
  servers tries the ticket's server, then the rest of `operator()` when the
  ticket's server is in it.
- A stale middleware: no fact gives a state, so `mw-lax-1` (an old
  contract, the ssh relay's `relays.json` at the ts and iroh names, T-4399)
  is `unknown` and out of each default list. The iroh table is
  `https://iroh.relay.ajam.dev`, then n0's four; the DERP list is
  `tcp.ts.relay.ajam.dev:443`. A probe of the caller that gives
  `preferred` puts it first, `slow` after the Worker. `judge` does not
  read the contract version, so a probe can find the stale build healthy:
  T-4480.
- `pkarr::server_for(Choice::Default, ..)` gives n0's server when each
  relay is of the default table (n0's or the operator's), whatever the home
  relay is (`pkarr::table_relays`, call C2422): the default publishes to
  n0's pkarr as before. A list of the caller keeps the rule of
  `n0_relays`; the question of T-3206 stays open for it.

Tests: `crates/pod-services/tests/relay_order.rs` (made-up facts:
`a_preferred_middleware_comes_first_and_a_slow_one_last`,
`a_probe_of_the_caller_replaces_the_state_of_the_fact`), the unit tests of
`pod_services::relays`, `crates/pod-iroh/tests/relays.rs`
(`the_table_is_the_operator_s_relays_in_order_then_n0_s`,
`a_caller_s_list_wins_over_the_table`, `the_table_of_n0_is_iroh_s_own_list`),
`pkarr::tests::n0_s_server_is_the_default_for_n0_s_relays_alone` (the
default table and each home relay of it keep n0's server),
`crates/pod-derp/tests/derp_operator.rs` (3 tests). `cargo test -p
pod-relay-core -p pod-services -p pod-iroh -p pod-derp --all-features`
passes; clippy `-D warnings` of the four is clean. The plant
`iroh-table-n0-first` (n0's relays before the operator's) fails the test
of the order; `plant-each.sh --apply`: 0 stale. The draft lines for
podssh and podnet are in `docs/HANDOFF.md`.

# T-3114: The hand-over of the relay code: COORD issues to podssh, podrelay-worker and all, the freeze of podssh's `serve/`, and the takes (GitHub #312)

**Source:** GitHub #312 (the ruling "Relays": "Siblings ... never hand-roll a relay implementation, a token format, a relay list, a relay document or a relay test"; author MEMBER).
**Category:** chore
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** partial

## Problem

podssh holds the relay role and its work in flight (the table of the
spec); `PodUtils/podrelay-worker` plans its Worker on a crate that does not
exist; the Workers hold their own token code, `middlewares.js` and their
documents. Each must stop and hand over, or the copies drift.

## Premise

- Read: the rulings "Who edits", "The move of podssh" and "COORD only".
- Read: call C1686 (the source and the freeze).

## Approach

1. COORD to podssh: freeze `PodUtils/podssh:crates/podssh-relay/src/serve/` and
   `PodUtils/podssh:crates/podssh-cli/src/relay_serve/` for fixes alone; name the commit
   with the changes in flight; stop `relay-facts.toml`,
   `relay-limits.toml`, `check-relay-limits.py` and `spec_doc.rs` as
   sources; take `pod-relay-core` at T-3100's tag, and `pod-relay-serve`
   at T-036's.
2. COORD to podrelay-worker: its core is `pod-relay-core` (Wasm), not a
   crate of its own; its plan follows T-3112.
3. COORD to all: the ruling, and the rule that no sibling writes relay
   code, tokens, relay lists, relay documents or relay tests.
4. The answer to GitHub #312 (the lead posts it).

## Prove

```sh
cargo todo check
```

## Done

2026-12-08, steps 1 to 4 sent: the answer on GitHub #312 (two comments:
the plan, and the answers to the move of the Worker's `relay-core`);
COORD-175 to podssh (GitHub #313: no second token crate, the freeze of
`serve/` and `relay_serve/`, the source commit, the facts, the takes);
COORD-176 to podrelay-worker (GitHub #314); COORD-177 to all (GitHub #315).
Left: the answers of podssh (the source commit) and of the owner (the
questions 1 to 9 of the reply, and the access to the Worker repositories).

2026-12-08, podssh answered (PodUtils/podssh#405, COORD-169). The source
commits are `a6343493` (the role as a middleware), `f88aedc9` (the DERP
feed rules) and the test-only `6ae2524d`. podssh accepts the freeze and
writes no token crate. PodUtils/podssh#404 is superseded by the plan and
podssh closes it. The later fixes to port and the asks are in the
Correction of T-036 and T-3106 and in T-3300 to T-3302. Left: the answer
of the owner (the questions 1 to 9 of the reply, and the access to the
Worker repositories).

# T-3170: The names `pod-relay-core` and `pod-trial` on crates.io before the release

**Source:** T-3100 (`python3 -I scripts/check-crates-io-names.py` on 2026-12-08).
**Category:** release
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`docs/design.md`, section 4, names `pod-relay-core` and `pod-trial`, and
`scripts/check-crates-io-names.py` fails for each name that is not on
crates.io with the repository of podcrates. A publish needs the reserved
name.

## Premise

- Measured (2026-12-08): `python3 -I scripts/check-crates-io-names.py`
  gives `pod-relay-core missing` and `pod-trial missing`, "139 names, 2
  faults".
- Read: T-387 (the same work for `pod-devtunnel`); `docs/design.md`,
  section 10 (the owner reserves each new name before its first publish).

## Approach

The main session asks the owner to reserve `pod-relay-core` and
`pod-trial` (a 0.0.0 placeholder with the repository of podcrates) with
the next release, and adds the names to the list of GitHub #1.

## Prove

```sh
python3 -I scripts/check-crates-io-names.py
```

## Start condition

The owner reserves the names on crates.io.

# T-3171: `pod_relay_core::token`: the `once1` token and the `c1` challenge, each with its domain string and its vectors

**Source:** T-3100 (call C1682; question 3 of the reply to GitHub #312).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The relay role of podssh makes two more forms under its secret: `once1`
(a token of one upgrade for the cleartext road, 5 minutes) and `c1` (the
challenge of the proof of a key). `pod_relay_core::token` holds only
`ephm1`. The daemon (T-036, T-3106) needs both forms, and a Worker that
serves those roads needs them with vectors.

## Premise

- Read: `docs/wire.md`, section 3: `once1.` EXPIRY `.` NONCE `.` MAC, the
  NONCE 16 random bytes in base64url, the MAC over `once1.` EXPIRY `.`
  NONCE, a life of 5 minutes.
- Read (through the mirror, 2026-12-08):
  `PodUtils/podssh:crates/podssh-relay/src/serve/tokens.rs` holds `once1`
  and `c1` with no tokio.
- Not read: the bytes of `c1`.
- Call C1682: both keep their forms under the `forward` secret until the
  operator answers question 3 of the reply to GitHub #312. The
  recommendation of the reply: each one under the `forward` secret, with
  its own domain string (`once-token-v1`, `challenge-v1`), and vectors.

## Approach

1. Read `serve/tokens.rs` of podssh at the commit of the COORD issue of
   T-3114.
2. Put `once1` and `c1` in `pod_relay_core::token` in the form that the
   answer gives. The caller gives the random bytes of each nonce.
3. Add their vectors to `vectors/tokens.json` (a new version of
   `docs/wire.md`) and their reader to `scripts/check-wire-vectors.py`.

## Prove

```sh
cargo test -p pod-relay-core --all-features token
python3 -I scripts/check-wire-vectors.py
```

## Start condition

The operator answers question 3 of the reply to GitHub #312.

# T-3190: cargo-deny checks no dependency that only the Worker class `wasm32-unknown-unknown` links

**Source:** T-3101 (a trial of `deny.toml` with the target `wasm32-unknown-unknown`, 2026-12-08).
**Category:** chore
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`deny.toml` checks the dependencies of the release targets of the
consumers (`docs/design.md`, section 7). The Worker class
`wasm32-unknown-unknown` is not in its list. A dependency that a crate of
the class takes for wasm32 alone (for example the `wasm_js` backend of
getrandom, and wasm-bindgen) then goes into a Worker with no check of its
licence, its advisories or its source.

## Premise

- Measured (2026-12-08, cargo-deny 0.22.2 of static-pkgs): with
  `wasm32-unknown-unknown` in the `targets` of `deny.toml`, `cargo deny
  --locked check licenses` fails on `async_io_stream`, `pharos` and
  `ws_stream_wasm` (licence `Unlicense`), which the wasm32 road of iroh
  takes, not a crate of the class.
- Read: `scripts/wasm-class.txt` has `pod-relay-core` alone; its tree for
  wasm32 is `hmac`, `sha2` and `zeroize`, each in the native tree too. So
  no dependency is out of the check today.

## Approach

1. A step of `deny.yml` that runs cargo-deny for each crate of
   `scripts/wasm-class.txt` alone, with the target `wasm32-unknown-unknown`
   (a second config file, or `--exclude` of each other member), so that the
   wasm32 road of iroh stays out.
2. A plant: a crate of the class that takes a dependency with a refused
   licence for wasm32 alone must fail the step.

## Prove

```sh
cargo deny --locked check licenses advisories bans sources
```

## Start condition

A crate of `scripts/wasm-class.txt` takes a dependency for wasm32 alone,
or T-3112 adds the cores of `pod-derp` and `pod-iroh` to the class.

# T-3205: `pod-relay`: a `preferred` middleware of `/relays.json` goes before the default host at the dial (PodUtils/podssh#404 ask 2)

**Source:** PodUtils/podssh#404 ask 2 (COORD-168, to podcrates; author COLLABORATOR).
**Category:** feature
**Milestone:** M2
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

"`/relays.json`'s `pool` of the ssh relay carries `{"host", "kind":
"middleware"|"cloudflare", "state": "preferred"|"slow", "probe_ms"}` in
order. `parse_pool` reads `host` alone and `select_relays` puts the
default host first. Ask: read `kind`, `state`, `probe_ms`; keep the
preferred middlewares in `CachedPool` (`#[serde(default)]`); place them
before the default host at the dial (`rank_list::placed_now`, so that
`failures::order` still demotes one that failed), leaving
`RelayList::primary()` the default host as the key of the pool's cache and
of the token cache." podssh's T-1135 waits for a tag with it.

## Premise

- Read: `crates/pod-relay/src/pool.rs` (`parse_pool`, `CachedPool`,
  `alternates`, `same_deployment`), `rank_list.rs` (`placed_now`),
  `relay.rs` (`select_relays`, `MAX_ALTERNATES`), `token.rs`
  (`token_key`) and `open.rs` (the order of a race).
- `same_deployment("tcp.ssh.relay.ajam.dev", "mw-lax-1.ssh.relay.ajam.dev")`
  is true: a middleware gets the deployment's token.
- Not read: the live `/relays.json` with middlewares (the Worker of the
  ssh relay lists none as `preferred` while `mw-lax-1` is down).

## Approach

1. `pool::middleware`: `entries` reads `kind`, `state` and `probe_ms` of
   each `pool` entry; a value of a wrong type reads as none.
   `preferred(body, primary)` gives the preferred middlewares of the
   deployment, in order.
2. `CachedPool.preferred` (`#[serde(default)]`), written by `refresh`;
   `pool::preferred(cache, primary)` reads it; `pool::alternates` puts them
   first, so that `MAX_ALTERNATES` keeps them.
3. `rank_list::placed_now` puts them first after the rank
   (`middleware::first`), also with the rank off; a list that the user
   named stays as it is. `failures::order` runs after it.

## Prove

```sh
cargo test -p pod-relay --all-features --lib pool::middleware
```

## Done

2026-12-08, commits `71c8660c5` and `8974ee5c9`. `pool::middleware` reads
`kind`, `state` and `probe_ms`; `CachedPool.preferred` keeps the preferred
middlewares; `rank_list::placed_now` puts them before the default host;
`RelayList::primary()` stays the default host. The test with the pool
fixture `crates/pod-relay/tests/fixtures/pool/middlewares.json`:
`pool::middleware::tests::the_dial_tries_the_preferred_middlewares_first_and_demotes_one_that_failed`,
with three more tests of the module. `cargo test -p pod-relay
--all-features --lib`: 287 passed; `cargo test -p pod-relay -p pod-iroh -p
pod-services --all-features`: 802 passed, 0 failed, 23 ignored; clippy
`-D warnings` of the three crates clean.

# T-3206: `pod-iroh`: a token for each relay URL, sent as `Authorization: Bearer` (PodUtils/podssh#404 ask 3)

**Source:** PodUtils/podssh#404 ask 3 (COORD-168, to podcrates; author COLLABORATOR).
**Category:** feature
**Milestone:** M2
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

"The operator's iroh relays (`https://mw-lax-1.iroh.relay.ajam.dev`,
`https://iroh.relay.ajam.dev`) take a client with a live `iroh` token
(`POST https://HOST/v1/mint` answers `{token, expires, scope: "iroh"}`).
Ask: `Options` gets a token for each relay URL, set as
`RelayConfig::auth_token` in `relay_mode` (iroh-relay's
`ClientBuilder::auth_token` sends `Authorization: Bearer`). podssh mints
the tokens and lists the operator's relays before n0's
(`iroh_way::relays`). Mind `pkarr::n0_relays`/`server_for`: with mixed
relays nothing goes to n0's pkarr, which is a choice for the owner."

## Premise

- Read: `crates/pod-iroh/src/endpoint.rs` (`Options`, `relay_mode`).
- Read: `vendor/iroh-relay` 1.6.0: `RelayConfig::auth_token` and
  `RelayConfig::with_auth_token` (`src/relay_map.rs`); `ClientBuilder`
  sends `Authorization: Bearer TOKEN` at the upgrade (`src/client.rs`).
  iroh 1.6.0 gives the token of each `RelayConfig` to the relay's client
  (`socket/transports/relay/actor.rs`).
- Not read: `pkarr::n0_relays` and `server_for` against a list with the
  operator's relays first.

## Approach

1. `Options::tokens: Vec<(RelayUrl, String)>`; `relay_mode` sets each
   relay's token by its URL. A relay with no token gets none. `Debug`
   shows the count, not a token.
2. The consumer mints each token and renews it; the crate does not mint.

Question for the owner: with the operator's relays first and n0's after
them, `pkarr::n0_relays` and `server_for` find no relay of n0 as the home
relay, so no record goes to n0's pkarr. Keep it so (the operator's
relays carry no pkarr), or publish to n0's pkarr whatever the home relay
is? Recommendation: publish to n0's pkarr whatever the home relay is,
because a peer that dials by its key alone reads n0's pkarr.

## Prove

```sh
cargo test -p pod-iroh --all-features --lib endpoint::token_tests
```

## Done

2026-12-08, commit `71c8660c5`. `Options::tokens` gives each relay URL its
token; `relay_mode` sets it with `RelayConfig::with_auth_token`; `Debug`
shows the count alone. Tests: `endpoint::token_tests::each_relay_takes_its_own_token_and_one_with_none_takes_none`,
`a_token_of_a_relay_not_in_the_list_goes_nowhere` and
`the_options_never_show_a_token` (3 passed). The question of n0's pkarr
stays for the owner (Approach). The whole suite of the three crates: 802
passed, 0 failed.

# T-3207: `pod-services`: the service `ajam-iroh-relay` and the middleware `mw-lax-1` of `ajam-ts-relay` (PodUtils/podssh#404 ask 4)

**Source:** PodUtils/podssh#404 ask 4 (COORD-168, to podcrates; author COLLABORATOR).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

"A service `ajam-iroh-relay` (the two relays above, role `relay`), and
the middleware `mw-lax-1.ts.relay.ajam.dev:443` in `ajam-ts-relay` before
`default` (podssh holds it in `podssh_ts::config::MIDDLEWARES` until then,
T-1134)." The two relays: `https://mw-lax-1.iroh.relay.ajam.dev` and
`https://iroh.relay.ajam.dev`.

## Premise

- Read: `crates/pod-services/services/ajam-ts-relay.toml`,
  `n0-iroh-relay.toml`, `ajam-relay.toml`, the README table, and
  `docs/maintenance.md`, "A red run of `services.yml`".
- Measured on 2026-12-08 through the proxy of the session:
  `curl -sS -m 10 https://iroh.relay.ajam.dev/health` answers 200 with
  `"service": "iroh-relay"` and lists `mw-lax-1` as `down`;
  `mw-lax-1.iroh.relay.ajam.dev` and `mw-lax-1.ts.relay.ajam.dev` give no
  answer in 10 s.

## Approach

1. `ajam-iroh-relay.toml`: kind `iroh-relay`, own, the endpoints
   `mw-lax-1` and `worker` (role `relay`, in order). The watches read the
   Worker alone (`http-status` of `/health`, `tls-name`): a middleware
   gives no stable answer.
2. `ajam-ts-relay.toml`: the endpoint `mw-lax-1` (role `middleware`)
   before `default`; no live watch.
3. The README table; a test of the order.

## Prove

```sh
cargo test -p pod-services --all-features --test own_relays
```

## Done

2026-12-08, commit `71c8660c5`. `ajam-iroh-relay.toml` (watches of the
Worker alone) and the endpoint `mw-lax-1` of `ajam-ts-relay.toml`; the
README table. Tests: `crates/pod-services/tests/own_relays.rs`
(`the_iroh_relays_of_the_owner_come_in_order_before_n0s`,
`the_middleware_of_the_ts_relay_comes_before_the_worker`); `cargo test -p
pod-services --all-features` passes. No live watch of a middleware: it
gave no answer in 10 s.

# T-3300: `pod-ws`: a frame past the receive cap closes the session with `1009` and its words, not `1002` (PodUtils/podssh#405)

**Source:** `PodUtils/podssh#405` (COORD-169 of podssh; author COLLABORATOR; the answer to COORD-175, GitHub #313).
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The session reader of `pod-ws` closes a frame past the receive cap with
`1002` and no reason. The relay contract says `1009` with the words
`frame larger than 262144 bytes`. podssh reads up to four times the frame
and closes by itself until the crate does it.

## Premise

- Read: `crates/pod-ws/src/session.rs`, `read_frame` (the `fail(1002, ...)`
  of an error of `next_event_from`), and `crates/pod-ws/src/limits.rs` (its
  comment says that a larger frame closes with 1002).
- Read: `crates/pod-ws/src/close.rs` (`TOO_BIG`, and the words of the
  default relay in its test).
- Not measured: which error type `next_event_from` gives for a frame past
  the cap.

## Approach

1. In `read_frame`, a frame past the cap fails the session with `1009`
   and the reason `frame larger than {cap} bytes`; `SessionError::TooLarge`
   carries it. A protocol error stays `1002`.
2. Correct the comment of `Limits` in `limits.rs`.
3. Tell podssh by the take of T-036 that its interim reader can go.

## Prove

```sh
cargo test -p pod-ws --all-features
```

## Done

2026-12-08. Commit `79d2928af`. `read_frame` closes a frame past the
receive cap with `1009` and the reason `frame larger than {cap} bytes`, and
returns `SessionError::TooLarge`. A new `WsError::FrameTooLarge` tells this
fault from the other frame faults, which stay `1002`. The comment of `Limits`
is right. No other test and no plant names `1002` for this case. Test:
`crates/pod-ws/tests/limits.rs::a_frame_past_the_forward_cap_ends_the_session_with_1009`.
podssh can drop its interim reader at the take of T-036.

# T-3301: `pod-unit`: `Unit::secret_file` gives the program a path that systemd 249 keeps (`/run/credentials/UNIT/NAME`) (PodUtils/podssh#405)

**Source:** `PodUtils/podssh#405` (COORD-169 of podssh; author COLLABORATOR; the answer to COORD-175, GitHub #313).
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Unit::secret_file` renders `Environment=VAR=%d/NAME`. systemd 249
drops this line ("Invalid slot"), so a unit of a credential starts with
no path of its secret. Debian 13 has systemd 257, but 249 is in use.

## Premise

- Read: `crates/pod-unit/src/systemd.rs` (the `Environment=` line with
  `%d`), `crates/pod-unit/src/quote.rs` (`systemd_env_spec`),
  `crates/pod-unit/src/model.rs` (`secret_file`).
- Read: PodUtils/podssh#405, "What the port should keep", item 3.
- Not measured: the unit name that the render knows at that point (the
  file name, or the `name` of the unit).

## Approach

1. Render `Environment=VAR=/run/credentials/UNIT/NAME` with the unit
   name, which systemd expands in no specifier, in place of `%d`. A unit
   with a `User` or a template name keeps its form as the file name gives it.
2. Give consumers `Unit::credential_path(name)` for a program that reads
   the path itself (`$CREDENTIALS_DIRECTORY/NAME` is the other form).
3. A test that the rendered text has no `%d`; a test of the path.

## Prove

```sh
cargo test -p pod-unit --all-features
```

## Done

2026-12-08. Commit `cf8428d5f`. The unit renders
`Environment=VAR=/run/credentials/NAME.service/SECRET`, with the file name of
the unit, and no `%d`. `Unit::credential_path(name)` gives the same path.
Test: `crates/pod-unit/tests/systemd.rs::a_secret_of_a_unit_of_the_system_is_a_credential_of_systemd`
(the `systemd-analyze verify` test passes with the golden file).

# T-3302: The release profile: `opt-level = 3` for `pod-tls` and the RustCrypto crates in each binary that is not built at `opt-level = "z"` by default, and the line for the consumers (PodUtils/podssh#405)

**Source:** `PodUtils/podssh#405` (COORD-169 of podssh; author COLLABORATOR; the answer to COORD-175, GitHub #313).
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A binary that ships the pure provider of `pod-tls` at `opt-level = "z"`
seals AES-GCM at 30 to 38 MiB/s for each core (each block is a call to
the `memcpy` of musl); half of the CPU of the relay role went to TLS
records. Overrides of the RustCrypto crates alone gave 62 MiB/s; with
`pod-tls` too, 1390 MiB/s (podssh T-1142, `4bef762a`, a 2.1 GHz Xeon with
AES-NI, fat LTO). The binary grew 284 KiB. The profiles are those of the
root workspace, so each binary needs its own lines.

## Premise

- Read: the root `Cargo.toml`: `[profile.release]` has `opt-level = 3`,
  `lto = "thin"`, `codegen-units = 1`; no profile sets `"z"`. The binaries
  of this repository are `pod-release`, `podlab` and `podrelay` (T-3106,
  to come); they take the root profile.
- Read: PodUtils/podssh#405, the entry of `4bef762a`: the list of crates
  `pod-tls`, `aes`, `aes-gcm`, `ctr`, `ghash`, `polyval`, `chacha20`,
  `poly1305`, `chacha20poly1305`, `cipher`, `universal-hash`, `aead`,
  `inout`, `crypto-common`, `hybrid-array`.
- Not measured here: the speed of the seal on this host.

## Approach

1. Keep `opt-level = 3` for the root release profile, and add a check
   (a test of `scripts/` or of `pod-todo`'s sibling checker) that fails
   when a workspace profile sets `"z"` or `"s"` and the override list of
   this entry is missing.
2. Add to `docs/design.md` (the section of the static build) the rule and
   the list of crates for a binary that sets a size profile.
3. Add the same lines to `podrelay`'s own profile if T-3106 sets a size
   profile for the release binary.
4. Hand-off: one line in the next COORD to podssh and podnet (and each
   consumer with a size profile): a binary with the pure provider at
   `"z"` adds `[profile.release.package.*] opt-level = 3` for the list.

## Prove

```sh
python3 -I scripts/check-release-profile.py
cargo todo check
```

## Done

2026-12-08. Commit `c3bfc11d6`. `scripts/check-release-profile.py` checks each
manifest: the root release profile sets `opt-level = 3`, and a profile at
`"s"` or `"z"` (also by `inherits`) sets `opt-level = 3` for each crate of the
list. `--self-test` plants ten faults and a control. `check.sh` and `ci.yml`
run both. `docs/design.md` section 7 has the rule and the list. No binary of
this repository sets a size profile, so `podrelay` (T-3106) needs no lines
until it does. The check is `scripts/check-release-profile.py --self-test`
(`member z without overrides`).

# T-3320: `pod-testkit`: `Headscale::unknown_key` has the form and the length of a real pre-auth key of headscale, so the plant proves the refusal of headscale (PodUtils/podnet#977)

**Source:** `PodUtils/podnet#977` (COORD-189 of podnet; to podcrates).
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Headscale::unknown_key` gives `hskey-auth-` and 48 hex characters. `tailscale up` 1.104.7 and headscale 0.29.7 need at least 77 characters after the prefix. The client refuses the key as too short before headscale reads it. A plant of a consumer (`TS_HS_PLANT=unknown-key`) fails at the parse and proves no refusal of headscale.

## Premise

- Read: `crates/pod-testkit/src/headscale.rs` (`unknown_key`), `crates/pod-testkit/tests/headscale.rs` (`an_unknown_key_is_refused`), `scripts/plants/testkit-headscale-unknown-key.plant`.
- Read: headscale 0.29.7 `hscontrol/db/preauth_keys.go`: the form is `hskey-auth-` PREFIX `-` SECRET, PREFIX 12 and SECRET 64 characters of the base64 URL-safe alphabet; an unknown prefix gives "auth-key not found".
- Not measured: the live test. This host has no headscale and no Tailscale. The words that the client and the log of headscale show for the refusal come from the source of headscale.

## Approach

1. `unknown_key` makes 88 bytes of the form above from 76 random bytes.
2. A unit test of the form and the length.
3. The live test checks that the client did not refuse the key as too short, and that the line "auth-key not found" is in the error or in the log of headscale.

## Prove

```sh
cargo test -p pod-testkit --all-features headscale
```

## Correction

2026-12-08: the `ci` run 48128182247 (job `test`) ran the live test: the
client of headscale 0.29.7 gives "backend error: invalid pre auth key" for
a key of the right form that headscale does not hold, not "auth-key not
found". `crates/pod-testkit/tests/headscale.rs::an_unknown_key_is_refused`
takes both texts; "too short" still fails it.

## Done

2026-12-08, commit ffe2e944c: `unknown_key` gives `hskey-auth-` and 12 and 64 characters of the base64 URL-safe alphabet (88 bytes). The unit test `an_unknown_key_has_the_form_and_length_of_a_real_key` (`crates/pod-testkit/src/headscale.rs`) passes. The live test `crates/pod-testkit/tests/headscale.rs::an_unknown_key_is_refused` checks the refusal line; it did not run here (no headscale, no Tailscale).

# T-3315: `pod-relay`: take the caps and the closes of the reverse road from `pod_relay_core::contract::ssh`, not from a copy

**Source:** T-3102 (the review of the copies of the contract).
**Category:** chore
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`crates/pod-relay/src/reverse/framing.rs` holds the caps of the reverse
road (`NODE_FRAME_MAX_WIRE`, `NODE_PAYLOAD_MAX`, `CONTROL_FRAME_MAX`, the
cap of a Close reason) and `crates/pod-relay/src/reverse/closes.rs` holds
`CLOSE_ROWS`, the codes and reasons of the table of closes. The same
numbers and words are constants of `pod_relay_core::contract::ssh`. Only
the test `crates/pod-relay/tests/contract.rs` holds the two copies equal.

## Premise

- Read: `crates/pod-relay/Cargo.toml`: `pod-relay-core` is a
  dev-dependency only. Each dependency of `pod-relay-core` (`hmac`,
  `serde`, `serde_json`, `sha2`, `zeroize`) is a dependency of `pod-relay`
  already.

## Approach

1. Move `pod-relay-core` to the dependencies of `pod-relay`.
2. Set each cap of `framing.rs` to its constant of
   `contract::ssh::reverse`, and take the code and the reason of each row
   of `CLOSE_ROWS` from `contract::ssh::REVERSE_CLOSES` (the action and
   the line of the spec stay in `pod-relay`).
3. Keep `crates/pod-relay/tests/contract.rs` for the side of each row.

## Prove

```sh
cargo test -p pod-relay --all-features --test contract
cargo test -p pod-relay --all-features reverse
```

## Done

2026-12-08, commit f0b5a3a5c. `pod-relay` takes `pod-relay-core` as a normal
dependency. The caps of `reverse/framing.rs` are the constants of
`contract::ssh::reverse`. Each row of `CLOSE_ROWS` takes its code and its
reason from `contract::ssh::REVERSE_CLOSES`; a match ignores the case of the
reason. The cap test is removed. The test
`crates/pod-relay/tests/contract.rs::the_table_of_closes_is_the_contract_table`
still holds the order and the side of each row.

# T-3316: `pod-services`: the pin of the contract documents of the ts and iroh relays

**Source:** T-3102 (`relay-facts.json` has `pin: null` for `ts` and `iroh`).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`ajam-relay.toml` pins the contract document of the ssh relay
(`contract-sha256`, `contract-bytes`, a watch `http-sha256`), so a change
of the contract is a finding of `services.yml`. `ajam-ts-relay.toml` and
`ajam-iroh-relay.toml` pin only `measured-version`: a change of their
`llms-full.txt` (a limit, a close, a path) with no new version is not
found, and the constants of `pod_relay_core::contract::{ts, iroh}` can
drift from the deployments.

## Premise

- Read (2026-12-08, through the proxy of the session):
  `https://tcp.ts.relay.ajam.dev/llms-full.txt` (9915 bytes) and
  `https://iroh.relay.ajam.dev/llms-full.txt` (5165 bytes). Each holds the
  live state of the middlewares (state, probe time), so its bytes change
  with each probe.

## Approach

1. Measure whether two reads of each document give the same bytes. If the
   middleware lines change them, pin a part of the document (the sections
   "Limits" and "Protocol") or ask the operator for a stable path of the
   contract (the question goes to the reply to GitHub #312).
2. Add `contract` endpoints, the facts `contract-sha256` and
   `contract-bytes`, and a watch `http-sha256` to the two files; the pin
   then goes into `relays.ts.deployment.pin` and
   `relays.iroh.deployment.pin` of `relay-facts.json`.

## Prove

```sh
cargo test -p pod-services --all-features --test relay_facts
```

## Done

2026-12-09, commit 1b3c4022. `ajam-ts-relay.toml` and `ajam-iroh-relay.toml`
have a `contract` endpoint (`/llms-full.txt`), the facts `contract-sha256`,
`contract-bytes` and `contract-live-lines`, and a watch `http-sha256` that
skips the live lines (the line of each middleware and the rank rows of the
host table; for iroh also the numbered list of relay URLs). Ten reads of each
document gave one sum with the live lines left out: ts 9628 bytes, sha256
`36201b43cd590e07fdb64cd0ff4d1ee141c0a15ee078b439ec788edc786a798a`; iroh 4793
bytes, sha256 `154c2ca440c9e98b73012778b9e4ed3be012bcf6447e9eb7a4972aa6696d365d`.
Two raw reads of the same document differ by the probe lines, so no stable
path of the operator is needed. `relay-facts.json` has `pin` for `ts` and
`iroh`. The live watch runs in `services.yml` at its next run.

# T-3335: `pod-derp`: the frames, the keys and the sans-IO hub of the server road build for `wasm32-unknown-unknown`, with the client and the server road as features

**Source:** T-3107 (Approach 1; the ruling "Relays", GitHub #312): the work left after the server road.
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

The sans-IO parts of DERP (`frame`, `key`, `server::hub`,
`server::http`, `server::feed`) need no tokio and no socket, but
`pod-derp` depends on tokio, `pod-ws`, `pod-proxy`, `pod-session` and
`pod-services` with no feature. A Worker that runs DERP (the ts Worker,
call C1681) cannot link the crate for `wasm32-unknown-unknown`.

## Premise

- Read: `crates/pod-derp/Cargo.toml` and `src/lib.rs` after T-3107; the
  feature `server` adds `pod-relay-core` alone, which builds for wasm32.
- `server::http` reads `pod_ws::server::offers`, `check_upgrade` and
  `switching_to`. Not measured: whether those build with no tokio.
- The consumers of the client (`pod-iroh`, podssh, podnet) take the crate
  with its default features.

## Approach

1. A default feature `client` holds `client`, `conn`, `dial`, `far`,
   `link`, `send`, `recv`, `rtt`, `servers`, `ticket` and their
   dependencies; `server` splits into a sans-IO part and `serve`,
   `feed_task` on tokio (feature `server-tokio` or the same feature with
   tokio).
2. `server::http` takes the checks of an upgrade from a sans-IO place
   (`pod_core::http1` or a sans-IO module of `pod-ws`).
3. CI builds `pod-derp --no-default-features --features server-core` for
   `wasm32-unknown-unknown`.

## Prove

```sh
cargo build -p pod-derp --no-default-features --target wasm32-unknown-unknown
cargo test -p pod-derp --all-features
```

# T-3345: `podrelay mint` and `podrelay docs`: a token of a scope from a secret file, and the documents of the relays of a host

**Source:** T-3106 (call C1685: the commands `serve`, `conform`, `mint`, `docs` and `print-unit`; GitHub #312).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podrelay` has `serve`, `print-unit` and `man` (T-3106, phase 1). Call
C1685 also names `mint` and `docs`. An operator has no command to mint a
token for a test of a middleware, and the daemon answers `/v1/mint`,
`/llms.txt`, `/llms-full.txt`, `/relays.json` and `/derpmap.json` with
`501`.

## Premise

- Read: `crates/pod-relay-serve/src/route.rs` (`MINT_NOT_YET`,
  `DOCS_NOT_YET`); `pod_relay_core::token::mint`.
- T-3104 (`pod-relay-core::docs`) makes the documents from the model; it
  is open.

## Approach

1. `podrelay mint --scope SCOPE --secret FILE [--life SECONDS]`: one
   token on the output, from the first secret of the file.
2. `podrelay docs HOST`: the documents of T-3104 for the host, on the
   output.
3. The daemon serves the documents of T-3104 at their paths, and
   `POST /v1/mint` of the scope of the host where it holds its secret
   (T-036, item 1 of "what the port keeps").

## Prove

```sh
cargo test -p pod-relay-serve --all-features
```

## Start condition

T-3104 is done for item 2 and the documents of item 3.

## Done

2026-12-10, commit `b5474e2e`. Items 1 and 2: `podrelay mint --scope
SCOPE --secret FILE [--life SECONDS]` writes one token of the scope
`forward` or `iroh` from the first secret of a private file (`read_secrets`:
a file that others can read is refused, exit 78; a wrong scope or a life
out of range is exit 64). `podrelay docs [--full] HOST` writes the
`/llms.txt` or the `/llms-full.txt` of `pod_relay_core::docs` for the host,
with the live state of its kind. Help, manual and the generated files come
from `pod-manual`, with the drift tests. Item 3 was done before: the daemon
serves the documents (`src/docs.rs`) and `POST /v1/mint` (`src/ssh/mint.rs`).
Tests: `token::tests` and `site::tests` in `src/bin/podrelay/`.

# T-3346: `pod-relay-serve`: HTTP/2 on port 443, with the extended CONNECT of a WebSocket

**Source:** T-3106 (the spec of GitHub #312, "Hosts and roads": "HTTP/1.1 and HTTP/2").
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The TLS listener of the daemon offers the ALPN `http/1.1` alone (T-3106,
phase 1; call C1758). The spec of the operator asks for HTTP/1.1 and
HTTP/2 on port 443. A client that dials HTTP/2 only (a browser's
WebSocket over RFC 8441, undici) cannot reach a road.

## Premise

- Read: `vendor/h2` (the fork of `h2`, the crate `pod-h2`) and the
  HTTP/2 road of podssh's role (`1b257772`, `d5721294`: a whole answer
  over HTTP/2 for each request but the HTTP road and the probes; the 200
  of an extended CONNECT carries `Sec-WebSocket-Accept`; `RST_STREAM`
  after 2 s with no END_STREAM of the client).
- The roads of `pod-derp` and `pod-iroh` take a stream after an HTTP/1.1
  head. Not measured: whether derper's clients and iroh's clients dial
  HTTP/2.

## Approach

1. The acceptor offers `h2` and `http/1.1`; a connection of `h2` goes to
   a server of `pod-h2` with `SETTINGS_ENABLE_CONNECT_PROTOCOL`.
2. Each request maps to the head that the roads read (`pod_core::http1::Request`);
   an extended CONNECT of a WebSocket gives the stream of its body to the
   road as the stream after the head.
3. The fixes of podssh's `1b257772` and `d5721294` for HTTP/2.

## Prove

```sh
cargo test -p pod-relay-serve --all-features h2
```


## Done

2026-12-09, commits `0c82afe7` and the next on the branch `w-ssh13` (call
C1975). From podssh at `3d268a64` (`serve/http2/`, no fix of it after
that commit): `podrelay serve` offers `h2`, `http/1.1` and `acme-tls/1` by
ALPN, and `--no-http2` offers `http/1.1` alone. A connection of `h2` goes
to `pod_relay_serve::http2` (the fork `pod-h2` of `vendor/h2`, with
`SETTINGS_ENABLE_CONNECT_PROTOCOL`, 16 streams, a window of 1 MiB each and
a GOAWAY after 120 s with no stream). Each stream is one request of
HTTP/1.1 to the daemon's own router (`conn::requests`) over a pipe in
memory, with the name, the client and the exporter of its TLS, so that the
cover and each road decide it as over HTTP/1.1. What a stream asks for, the
heads and the settings are `pod_relay_core::http2`. The fixes of
`1b257772` and `d5721294`: a whole answer for each document, the mint and
the reverse road's calls; `HTTP_1_1_REQUIRED` for the rest of the HTTP road
and the probes; the one-POST form on its stream (now with the trailer
`X-Close` of a planned stop as the stream's trailers); `Sec-WebSocket-Accept`
in the `200` of a keyed CONNECT and a reset of a keyed refusal; the reset
after 2 s with no END_STREAM of the client. The DERP client of `pod-derp`
and the client of iroh-relay 1.6 pass against a listener that offers `h2`
(`tests/daemon.rs`); Go's DERP client is T-3673. Tests: podssh's
`relay_serve_h2.rs` (`crates/pod-relay-serve/tests/ssh_h2.rs::eight_sessions_of_one_process_share_one_connection_to_the_daemon`
and nine more, with `tests/ssh_h2/rig.rs`; and
`the_mailbox_and_the_layer_take_an_extended_connect`, the other roads of
a WebSocket), the unit tests of `stream.rs`
(`pod_relay_serve::http2::stream::tests`,
`the_upgrade_of_a_connect_is_one_that_the_router_takes`) and of
`pod_relay_core::http2` (`each_stream_asks_for_its_road`,
`a_field_that_breaks_a_line_is_left_out`). Run on the test machine:
`cargo test --all-features` of `pod-relay-core` and `pod-relay-serve`
passes, with clippy and `cargo doc` clean.

# T-3347: `pod-relay-serve`: a cap of each source address, and the close `1012` of each WebSocket at a planned stop

**Source:** T-3106 (Approach 3 and 5; GitHub #312, ask 6).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The budget of the daemon has one cap of all connections and a memory
ceiling (T-3106, phase 1). One source can take the whole cap. At SIGTERM
the daemon ends each session with no close code, so a client of a relay
cannot tell a planned stop from a failure.

## Premise

- Read: `crates/pod-relay-serve/src/budget.rs`; `pod_ws::serve::Caps`
  (`per_prefix`: a /32 of IPv4 and a /64 of IPv6).
- Read: `crates/pod-derp/src/server/serve.rs` and
  `crates/pod-iroh/src/serve.rs`: neither road keeps a handle to close
  each session from outside.

## Approach

1. `Limits::per_source`: the connections of one /32 or /64; a connection
   past it is closed at the accept, as past the cap.
2. A stop handle of each road: DERP's hub and iroh's registry close each
   WebSocket with `1012` ("service restart") before the daemon ends,
   within the `TimeoutStopSec` of the unit.

## Prove

```sh
cargo test -p pod-relay-serve --all-features
```

## Correction

2026-12-09 (call C1809). The cap of a source address takes podssh's name,
`per_address` (`--max-connections-per-address`), not `per_source`. The
close `1012` covers each WebSocket of the ssh road: the forward road, the
resumable layer, the mailbox and the reverse road. DERP's hub and iroh's
registry keep no handle of their sessions (the Premise), and the HTTP road
holds no WebSocket: their close of a planned stop is T-3505.

## Done

2026-12-09, commits `1f8a010b`, `c1c4b63b` and `dc8b1218` on the branch
`w-ssh8` (calls C1808, C1809). The cap of each source address
(`budget::Limits::per_address`, default 256 as podssh's, 0 none) over
`pod_relay_core::ssh::slots`, checked before the cap of all, at the TLS
and the plain listener; its words are podssh's, once a minute for each
address; a failed `accept` is said once a minute and pauses 100 ms.
`/health` names `connections.per_address`, and `/relays.json` names
`max_connections_per_address` (C1801 said 0). The planned stop:
`pod_relay_core::ssh::stop` (`1012`, `relay restarting`, the waits),
`pod_relay_serve::ssh::stop` (each socket of the forward road, the layer
and the mailbox is told and counted), `Ssh::restart` with
`Pairs::restart`, `Daemon::stop`, which `podrelay serve` runs at SIGTERM
or SIGINT for 3 s at most. A socket that upgrades after the stop began
gets its `1012` at once. Tests (podssh's `slots.rs`, `pairs_tests.rs` and
`a_planned_stop_closes_each_socket_with_1012` of
`relay_serve_contract.rs`):
`crates/pod-relay-serve/tests/ssh_stop.rs::a_planned_stop_closes_each_websocket_of_the_road_with_1012`,
`crates/pod-relay-serve/tests/ssh_stop.rs::a_planned_stop_closes_each_socket_with_1012`,
`crates/pod-relay-serve/tests/daemon.rs::a_planned_stop_closes_a_forward_session_with_1012`,
the unit tests `an_address_over_its_cap_is_refused_until_one_of_its_connections_ends`,
`one_slash_64_shares_a_count_and_the_loopback_counts_in_all_alone`,
`no_cap_of_an_address_refuses_nothing_and_a_failed_accept_is_said_once_a_minute`
(`budget.rs`), `a_planned_stop_sends_what_waits_then_its_1012`,
`past_the_grace_a_socket_that_took_nothing_gets_1012_first`
(`ssh/reverse/link_tests.rs`), `a_stop_tells_each_socket_and_waits_for_its_end`
(`ssh/stop.rs`) and `relays_json_publishes_the_limits_in_force`
(`ssh/docs.rs`).
Run on the test machine: `cargo test -p pod-relay-serve -p pod-relay-core
--all-features`, 185 and 136 passed, 0 failed; `cargo clippy -p
pod-relay-serve -p pod-relay-core --all-targets --all-features -- -D
warnings` and `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` of the two
crates pass.

# T-3348: `podrelay` in the release: static Linux musl x86_64 and aarch64, the installer and the lab

**Source:** T-3106 (call C1685; the rulings "Discipline" and "Installer and issues": T-692, T-702).
**Category:** release
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

The binary `podrelay` builds (T-3106, phase 1), but the release of
podcrates does not hold it, no installer installs it, and no lab runs it.
The middleware runs `podssh relay serve` until it can download
`podrelay`.

## Premise

- Read: `.github/workflows/release.yml` (the binaries `podlab`,
  `pod-release`, `pod-trial`), `scripts/agent/check.sh` (the static
  check of `pod-release`), T-692 and T-702.

## Approach

1. The release builds `podrelay` for `x86_64-unknown-linux-musl` and
   `aarch64-unknown-linux-musl` with `--features cli`, checks that each is
   static, and puts each in `SHA256SUMS` and the release index.
2. The POSIX `sh` installer of T-702 installs `podrelay` and its unit
   (`podrelay print-unit`).
3. A lab of `pod-lab` runs the daemon with its unit and the clients of
   T-3111.

## Prove

```sh
python3 -I scripts/check-workflows.py
cargo todo check
```

## Done

2026-12-10, commit `bec2d28f`: parts 1 and 2 are done; part 3 is open.

- `release.yml`, step "The assets of podlab": for each of the two musl
  targets it builds `podrelay` (`-p pod-relay-serve --features cli --bin
  podrelay`), runs `check-static.sh` and `check-strings.py`, and copies it
  to `dist/podrelay-TARGET`; then it stamps `podrelay-install.sh` from
  `scripts/install/podrelay.sh` and makes `podrelay-VERSION.tar.gz`. The
  lists of `release-index.py` and of `SHA256SUMS` hold `podrelay-*`. The
  step "The published installer installs" installs from the bundle twice;
  the step "The published installer checks the signature" (on the tag) runs
  the installer with the signature check. `podrelay` has no image.
- `scripts/install/podrelay.sh`: the installer of `podrelay`; its
  self-check is `podrelay print-unit`. `scripts/install/test-podrelay.sh`
  tests it (the tree copy, a first and a second run, a target with no
  asset, the offline bundle, the labs of `podlab`); the job `install` of
  `ci.yml` runs it with `--strict`, and the job of the static builds checks
  `podrelay` for each Linux target. `check.sh` runs shellcheck over both.
- `scripts/check-strings.py`: the magic of the DERP key frame
  (`DERP` and U+1F511, by the format of the protocol) is no text of the
  program; the check removes it before the rules (2 self-test cases).
  Before the change, `podrelay` failed the strings check on it.
- Proof on the x86_64 musl build: `check-static.sh` and
  `check-strings.py` pass. The proof of the aarch64 build and of a real
  release run waits for the next tag (the dry run and the run on the tag
  of `release.yml`).
- Open: part 3, the lab of `pod-lab` that runs the daemon with its unit and
  the clients of T-3111. It needs the test bed of T-3111.

# T-3349: `pod-relay-serve`: the iroh road offers version 3 with the URLs of the names of the host

**Source:** T-3106 (`pod_iroh::serve::Relay::with`, T-3109).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podrelay serve` makes the iroh road with `Relay::new`, which holds no
relay URL: it offers the versions 2 and 1 of iroh's relay protocol
alone. A client of version 3 signs the URL that it dialed, and the road
needs the URLs of the host to check it.

## Premise

- Read: `crates/pod-iroh/src/serve.rs` (`Relay::with`, `set_urls`,
  `OFFERED`, `UNBOUND`); `iroh_relay::server::RelayUrls`.
- The test `tests/daemon.rs` of `pod-relay-serve` connects iroh-relay's
  client of version 2.

## Approach

1. `podrelay serve` gives `Relay::with` the URLs `https://NAME` of each
   `--name`.
2. A test of the daemon connects a client of version 3 at the name of the
   certificate.

## Prove

```sh
cargo test -p pod-relay-serve --all-features
```

## Done

2026-12-09, commit `7a9086a7` on the branch `w-ssh9` (call C1813).
`pod_iroh::serve::urls_of(names, port)`: `https://NAME/` of each name, and
`https://NAME:PORT/` where the TLS port is not 443; a wildcard holds no
URL, and no URL offers v2 and v1 alone. `podrelay serve` gives the iroh
road the URLs of its `--name`s on the port of `--https` (`Relay::set_urls`).
The test daemon gives the names of its certificate the same way, and its
iroh clients dial a name through a resolver of the loopback. Tests:
`crates/pod-relay-serve/tests/daemon.rs::two_clients_of_version_3_meet_at_a_name_of_the_certificate`
(with no URL, the road refuses the v3 client with `400`) and
`the_urls_of_v3_are_the_names_on_the_tls_port` (`pod-iroh`
`serve_tests.rs`). Run on the test machine: `cargo test -p pod-relay-serve
-p pod-iroh --all-features` passes.

# T-3355: podssh and the Workers serve the documents of `pod_relay_core::docs` in place of their own (GitHub #312)

**Source:** T-3104 (the ruling "Relays", scope item 6).
**Category:** chore
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`pod_relay_core::docs` writes `/llms.txt` and `/llms-full.txt` of each
relay and each host. podssh still serves its own text
(`PodUtils/podssh:crates/podssh-relay/src/serve/spec_doc.rs`), and each Worker serves its
own hand-written text, so the documents of one relay drift between hosts.

## Premise

- Read: `PodUtils/podssh:crates/podssh-relay/src/serve/spec_doc.rs` at
  `f88aedc9` (`document` and `index` from the role's `Config`).
- Read: the live documents of `tcp.ssh.relay.ajam.dev`,
  `tcp.ts.relay.ajam.dev` and `iroh.relay.ajam.dev`.
- Not read: the checks of `podssh relay spec` on the lines of the role's
  document (`PodUtils/podssh:crates/podssh-probe/facts`).

## Approach

1. A COORD issue to podssh: `spec_doc::document` and `spec_doc::index`
   become `pod_relay_core::docs::files(&site, &live)`, with `Site::new`
   for a name that is not in the facts and `Live` from the role's
   `Config` (who mints, the reverse road, the UDP ports, the version).
2. The contract part of `PodUtils/podssh:docs/relay.md` points to the
   generated documents; podssh keeps its user guide.
3. A note to the operator for the Workers: the Rust Worker calls
   `docs::files`; the JS and TS Workers take the Wasm build (T-3112).
4. `podssh relay spec` moves to `podrelay conform` (T-3110), which reads
   the generated documents.

## Prove

```sh
cargo test -p pod-relay-core --all-features --test docs
```

# T-3356: the facts of the live relay documents that the model does not hold go into the contract, the facts or `Live` (GitHub #312)

**Source:** T-3104 (the comparison of the generated documents with the live ones).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

The live documents of the three Workers state facts that
`pod_relay_core` does not hold, so `pod_relay_core::docs` leaves them
out (the list is in the Done section of T-3104). A Worker that serves the
generated documents loses them.

## Premise

- Read: the live `/llms.txt` and `/llms-full.txt` of
  `tcp.ssh.relay.ajam.dev`, `tcp.ts.relay.ajam.dev` and
  `iroh.relay.ajam.dev`; `crates/pod-relay-core/src/contract/*.rs`.
- Not measured: which of these facts the daemon of T-3106 also has (for
  example the brake and the knobs of `/connect`).

## Approach

1. A fact of the protocol (the knobs `?family=`, `?dial=lazy`, the brake,
   the admission rate, the protocol of the key feed, the meaning of each
   close) becomes a constant of `contract`, with its line in
   `relay-facts.json`.
2. A fact of a deployment (the pool with buckets and placements, the
   region code and name of the DERP map, the IPv6 egress) becomes data of
   `pod-services` and of `facts::Deployment`.
3. A fact of the run (the DERP server key, the shard count, PAUSE) becomes
   a member of `docs::Live`.
4. `docs` writes each one, and the golden files change with them.

## Prove

```sh
cargo test -p pod-relay-core --all-features
cargo test -p pod-services --test relay_facts
```

# T-3365: `pod-relay-core`: the pure decisions of podssh's relay role in `ssh`: the routes, the request-target, the target and its policy, the brake and the slots (T-036, phase 1)

**Source:** T-036 (the phase plan, call C1766); GitHub #312 (the ruling "Relays"; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The roads of the relay role (T-036) and a Worker (T-3112) need the same
decisions: which route a path is, what a request-target says, which target
the role dials, when an address waits, and when a connection is refused.
podssh holds them in `serve/` beside its sockets, with a global for each
road and `Instant` for the time, so a Worker cannot link them.

## Premise

- Read (podssh at `3a7306b9`): `serve/surface.rs`, `brake.rs`,
  `brake_tests.rs`, `slots.rs`, `ranges.rs`, `policy.rs`,
  `policy_ranges_tests.rs`, `forward_asked.rs`, `forward_tests.rs`,
  `absolute.rs`, `routes.rs` (`path_token`), `mod.rs` (`token_of`), and
  the `serves` of `derp.rs`, `meet.rs`, `leg.rs`, `layer.rs`, `probe.rs`,
  `mailbox/mod.rs`, `reverse/mod.rs` and `http_road/mod.rs`.
- The fixes `8030ab69` (`token_of`), `1b257772` (`path_token`, the bad
  target of digits and dots), `f97f1eb3` (`bad_target`, the target in one
  segment), `f0a968fb` (IPv6 literals and `0x` hosts) and `31d76a94` (the
  absolute form) touch these modules.

## Approach

1. `pod_relay_core::ssh` with `routes`, `target`, `asked`, `policy`,
   `ranges`, `brake` and `slots`; each file under 500 lines.
2. No global and no clock (call C1767): `routes::Served` for DERP and
   iroh, the caller's `Clock` and `now_ms`, the resolver's addresses as an
   argument, text in and text out for the request-target.
3. The unit tests of podssh for these modules, ported; the async tests of
   the policy run with a resolver of the test.
4. `SOURCES` with the blob of each file at `3a7306b9`; the Worker probe
   calls each module (`examples/wasm-probe`).

## Prove

```sh
cargo test -p pod-relay-core --all-features ssh
sh scripts/check-wasm.sh
```

## Done

2026-12-08, commits `91e116c2` and `731ce0a4` (branch `w-ssh`). 31 unit
tests of `pod_relay_core::ssh` pass on the host and on `wasm32-wasip1`;
`sh scripts/check-wasm.sh` passes with the budget of call C1765 (the
module is 368302 bytes); `python3 -I scripts/check-sources.py --clone
PodUtils/podssh=DIR pod-relay-core` gives 21 files, 0 changes. The tests:
`crates/pod-relay-core/src/ssh/routes_tests.rs::every_public_route_is_in_the_allow_list`,
`crates/pod-relay-core/src/ssh/target_tests.rs::the_path_form_of_a_token_is_read_as_the_default_relay_reads_it`,
`crates/pod-relay-core/src/ssh/policy_tests.rs::a_bad_target_by_its_form_is_refused_before_any_resolver`,
`crates/pod-relay-core/src/ssh/asked_tests.rs::the_target_and_options_of_a_connect_path_are_read`,
`crates/pod-relay-core/src/ssh/brake_tests.rs::the_121st_request_of_an_address_waits_until_its_oldest_is_a_minute_old`,
`no_cap_is_no_count_that_refuses_and_a_failed_accept_is_said_once_a_minute`
(`crates/pod-relay-core/src/ssh/slots.rs`).
Not ported here: `kept_probe` of `routes.rs` (T-3366), the I/O of
`policy.rs` (the resolver, the proxy, the IPv6 route; T-3368), the
`monotonic` clock of `brake.rs` (T-3368).

# T-3366: `pod-relay-serve`: a probe of DERP and of iroh and port 80's `/generate_204` keep their connection, as derper's do (podssh `78629a0a`, `3a7306b9`)

**Source:** T-036 (the read of podssh at `3a7306b9`); `python3 -I scripts/check-sources.py pod-derp` (2026-12-08).
**Category:** defect
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podssh's role keeps the connection of a GET or a HEAD of HTTP/1.1 to
`/derp/probe`, `/derp/latency-check`, `/generate_204` and `/ping`, with
no body and no `Connection: close` (`routes.rs::kept_probe`, `78629a0a`),
and port 80 keeps the connection of `/generate_204` (`3a7306b9`). The
fork of tailscale-rs measures DERP's latency with several GETs on one
connection and fails the region at a close. The daemon of T-3106 closes
after each probe (`pod_derp::server::http::Asked::Answer`). The check of
the sources says that `serve/derp.rs` of `pod-derp`'s `SOURCES` changed
at `78629a0a` (it adds `is_probe`, which `pod_relay_core::ssh::routes::derp_probe` has).

## Premise

- Read (podssh at `3a7306b9`): `serve/routes.rs` (`kept_probe`),
  `PodUtils/podssh:crates/podssh-cli/src/relay_serve/plain.rs`, `serve/derp.rs`.
- Read: `crates/pod-relay-serve/src/conn.rs`, `plain.rs`;
  `crates/pod-derp/src/server/http.rs`.

## Approach

1. A pure rule in `pod_relay_core::ssh::routes`: whether a probe keeps
   its connection (HTTP/1.1, GET or HEAD, no pending bytes, no
   `Connection: close`), and the answer with no `Connection: close`.
2. `pod-relay-serve` reads the next request on the same connection after
   such a probe, on 443 and on 80.
3. `pod-derp`'s `SOURCES`: the blob of `serve/derp.rs` at `78629a0a`.
4. A test with three GETs of `/derp/latency-check` on one connection, and
   one with `Connection: close`.

## Prove

```sh
cargo test -p pod-relay-serve --all-features probe
python3 -I scripts/check-sources.py pod-derp
```

## Done

2026-12-09, commit `7ada80aa` on the branch `w-ssh10` (call C1837). The
rule is `pod_relay_core::ssh::routes::keeps_probe` (HTTP/1.1, GET or HEAD,
no body, no `close` in `Connection`, at `/derp/probe`,
`/derp/latency-check`, `/generate_204` or `/ping`), with `kept_answer`
(the answer with no `Connection: close`) and `KEPT_PROBE_IDLE_MS` (30 s,
derper's read timeout). `conn.rs` of `pod-relay-serve` answers such a
probe where its road is on and gives the next request of the connection,
read after the bytes that came with the probe, to the router again
(`conn::keep`); port 80 (`plain.rs`) keeps `/generate_204` the same way,
takes the absolute form of a request-target, and ends the connection at
each other answer. `pod-derp`'s `SOURCES` held the blob of `serve/derp.rs`
after `78629a0a` already (`b2cb6632`, at `3d268a64`); `kept_probe` of
`serve/routes.rs`, port 80's `plain.rs` and the test of `relay_meet.rs`
are recorded in the `SOURCES` of `pod-relay-serve` and `pod-relay-core`.
A finding, fixed in place: `/generate_204` of the daemon answered
Tailscale's challenge alone, where podssh's `meet::no_content` answers
iroh's (`X-Iroh-Challenge`) too, which iroh's client checks;
`pod_derp::server::http::no_content` takes the request and answers both.
Tests: `crates/pod-relay-serve/tests/probes.rs::a_probe_keeps_its_connection_for_the_next_request`
(three GETs of `/derp/latency-check`, the other probes and the absolute
form on one connection, then `/health`; a close asked and HTTP/1.0 end
it), `crates/pod-relay-serve/tests/probes.rs::port_80_keeps_the_connection_of_generate_204_and_a_redirect_ends_it`,
and the unit tests
`a_probe_of_http_1_1_keeps_its_connection_and_a_close_a_body_or_http_1_0_ends_it`,
`the_answer_of_a_kept_probe_has_no_close_and_keeps_each_other_byte`
(`pod-relay-core` `routes_tests.rs`) and
`generate_204_answers_iroh_s_challenge_of_63_characters_with_no_colon`
(`pod-derp` `server/http.rs`). With the defect planted (no probe kept, on
443 and on 80), both tests of `probes.rs` fail.
`tests/daemon.rs` and `tests/common/mod.rs` ask the close where they read
an answer to its end. Run on the test machine: `cargo test --all-features`
of `pod-derp`, `pod-relay-core` and `pod-relay-serve` passes; the check of
the sources gives 0 changes.

# T-3367: `pod-relay-core`: the pure state of podssh's relay role in `ssh`: the pairs, the mailbox table, the spares, the usage counts and the window of the HTTP road (T-036, phase 2)

**Source:** T-036 (the phase plan, call C1766); GitHub #312 (the ruling "Relays"; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** L
**Status:** partial

## Problem

The tables of the role (the pairs of the reverse road and their names, the
mailbox of the pairing by a code, the spares, the outbox, the halt, the
lost nodes, the usage counts, the tokens of one use, the sessions of the
HTTP road) are in podssh's `serve/` with `Instant` and tokio's locks. The
daemon and a Worker need the same tables (call C1681), and T-3018,
T-2048 and T-2049 change them.

## Premise

- Read (podssh at `3a7306b9`): the list of phase 2 in the Correction of
  T-036 (about 5,300 lines with their tests).
- Not read: which of `usage.rs`, `sni.rs` and `proxy_header.rs` read a
  clock or a file in a path that a Worker cannot take.

## Approach

1. Each table as a value with its time as an argument, under
   `pod_relay_core::ssh` (`pairs`, `mailbox`, `spares`, `outbox`, `halt`,
   `usage`, `once`), each file under 500 lines; the maps are `BTreeMap`.
2. `once1` and `c1` of `tokens.rs` next to `token` (call C1682).
3. `spec_doc.rs` and `spec_doc_roads.rs` against `pod_relay_core::docs`:
   each fact that the role's document has and `docs` does not is a fact of
   `docs::Live` (T-3356).
4. The unit tests of each file, ported; `SOURCES` at the commit of the
   read; the Worker probe calls the pairs and the mailbox.

## Prove

```sh
cargo test -p pod-relay-core --all-features ssh
sh scripts/check-wasm.sh
```

## Start condition

T-3365 is done.

## Correction

2026-12-08, the first part of the move (commits on the branch `w-ssh2`;
calls C1773 and C1774). Done, from podssh at `3a7306b9`, with the unit tests
of each file: `pairs` (`reverse/pairs.rs` with `draw.rs`, `share.rs`,
`legs.rs`, `member_leg.rs` and the join guard of `stop.rs`; the sockets of a
pair are the caller's `Sockets`), `mailbox` (`mailbox/table.rs`), `once`
(`once1` and `c1` of `tokens.rs`; the scope of a mint at a name), `usage`
(`usage.rs`, `usage_keyed.rs`, `usage_file.rs`; the meter and the counts,
the file as text in and a body out), `said`, `sni`, `proxy_header` (the
parse and the reader's steps) and `ipv6` (the parse of the route table and
the kernel's choice). The Worker probe makes a pair, meets at the mailbox
and takes a token of one session. `SOURCES` holds the blob of each file.
None of the five fixes after `4bef762a` touches these files.

Left in this entry: `reverse/halt.rs` (the halt and its status, its pure
part), `reverse/spares.rs` (the spares and their spacing), the sessions of
a pair's state (`State::forget`, `in_flight`, the grace of a frame in
flight), `spec_doc.rs` and `spec_doc_roads.rs` against
`pod_relay_core::docs`, and the server half of `http_road/sessions.rs`.
Each of them holds a session's writer (`Outbox`) in podssh: the port takes
it as a parameter of the caller's `Sockets`, as `pairs` does. The I/O of
the list goes to T-3368 and T-3369 (call C1774).

2026-12-08, the daemon's part (T-3369, call C1791): the halt, the spares
and the sessions of a pair's state (`forget`, `in_flight`, the grace of a
frame in flight) are in `pod_relay_serve::ssh::reverse` (`link`, `halt`,
`spares`), as they hold the daemon's writers; the parse of a halt's words,
its status and its frames are there too. Left in this entry: the same for
a Worker, in `pod_relay_core::ssh`, when the Worker's reverse road
(T-3112) needs them; `spec_doc.rs` and `spec_doc_roads.rs`; the server
half of `http_road/sessions.rs`.

# T-3368: `pod-relay-serve`: the forward roads of the ssh contract: the router, `/connect/`, the cleartext road, the resumable layer, the HTTP road and HTTP/2 (T-036, phase 3)

**Source:** T-036 (the phase plan, call C1766); GitHub #312 (the ruling "Relays"; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** L
**Status:** partial

## Problem

The daemon of T-3106 answers each path of the ssh contract with `501`
(call C1758). A middleware must serve the forward road as podssh's role
does, with each fix of the list of T-036.

## Premise

- Read (podssh at `3a7306b9`): the list of phase 3 in the Correction of
  T-036 (about 6,800 lines); `serve/` imports `podssh_ws` (call C1686).
- Read: `crates/pod-relay-serve/src/route.rs` (the `501` of the ssh
  paths), `conn.rs`.

## Approach

1. The router of `pod-relay-serve` over `pod_relay_core::ssh::routes`:
   the path form of a token, the absolute form, the cover's gate, the
   brake and the strike, then the road.
2. `/connect/` with the order of `1b257772` (the token, the target, its
   policy and its route before the `426`), the policy with the host's
   resolver, its proxy and its IPv6 route, `TCP_NODELAY` (`b5355506`),
   the `1009` of a large frame (`pod-ws`, T-3300).
3. The cleartext road, the resumable layer, the HTTP road (its window over
   `pod_relay::http_road::window`), HTTP/2 with the extended CONNECT
   (`d5721294`, `f0a968fb`; T-3346), the documents and the mint.
4. The tests of these roads of podssh (`relay_serve_contract.rs`,
   `relay_serve_routes.rs`, `relay_serve_h2.rs`, `relay_serve_cleartext.rs`,
   `relay_serve_dialect.rs`, `relay_serve_ipv6.rs`, `relay_serve_limits.rs`,
   `relay_serve_rate.rs`, `relay_serve_backpressure.rs`, `http_road*.rs`).

## Prove

```sh
cargo test -p pod-relay-serve --all-features
```

## Start condition

T-3365 is done.

## Correction

2026-12-08, the first part (commits on the branch `w-ssh3`; calls C1787 to
C1790). Done, from podssh at `3d268a64`: the router of the ssh paths
(`ssh::request`: the path form of a token, `?token=` and the header first,
the brake's strike of a missing or wrong token and its count of the mints,
the `429` with `Retry-After`), `/connect/` (`ssh::forward`, `ssh::pump`:
the token, the target and its policy before the `426`, the bad target by
its form `400` before any resolver, `?family=6` of an IPv4 address with no
IPv6 route `502`, `?dial=lazy`, `?precheck`, the limits, the half-close,
`1009 frame larger than 262144 bytes`, `1003` of a text frame, the usage
meter), the policy with the host's resolver and its IPv6 route
(`ssh::dial`, `ssh::ipv6`: the table of `/proc/net/ipv6_route` held 30 s,
a dial that met no route held 60 s), `TCP_NODELAY` and the bound of unsent
bytes on each dialed target, the mint (`ssh::mint`: `ephm1` of the scope of
the name, `once1` with `?once=1`, `405` of another method, `413` past 4096
bytes, `503` where nobody mints), the absolute form, and `podrelay serve
--forward-secret`, `--no-mint`, `--allow-private`, `--route`. `/health`
says `roads.forward: true`.

Left in this entry: the egress through the host's proxy (`egress.rs`), the
resumable layer (`layer.rs`), the cleartext road (`cleartext.rs`,
`listener.rs`), the HTTP road (`http_road/`), HTTP/2 with the extended
CONNECT (`http2/`; T-3346), the documents (`docs.rs`, `/relays.json`,
`/trace`, `/llms.txt`, `/llms-full.txt`), the probes (`probe.rs`), the
cover and its control socket (`cover.rs`, `control.rs`), the quick tunnel
(`behind.rs`), the published names (`published.rs`), the mint for keys
(`keys.rs`, `keys/list.rs`) and the PROXY header on a socket; and podssh's
tests of these roads (`relay_serve_h2.rs`, `relay_serve_cleartext.rs`,
`relay_serve_once.rs`, `relay_serve_usage.rs`,
`relay_serve_backpressure.rs`, `relay_serve_rate.rs`, `http_road*.rs`,
and the parts of `relay_serve_contract.rs` and `relay_serve_ipv6.rs` that
go through a proxy or read `/trace` and `/relays.json`).

2026-12-08, the second part (commits on the branch `w-ssh5`; calls C1795
to C1799). Done, from podssh at `3d268a64` (no fix of these files after
it): the resumable layer at `/v1/layer/HOST/PORT` (`ssh::layer`: the far
end of `pod-session`'s layer, the target dialed once after a new
session's handshake, the budget of replay buffers with the sessions let in
before their dial, the refusal in the handshake, the offer;
`pod_relay_core::ssh::layer`: `Admission`, `refusal`, `offer`), its route
through the TLS listener, and `podrelay serve --resume-deadline`,
`--resume-budget`, `--resume-host`; the egress through the host's proxy
(`ssh::egress`: `Egress::from_vars`, the checked address to the proxy, the
name where nothing is checked, the loopback and `NO_PROXY` directly, the
proxy's refusal as the `502`, the IPv6 route that the proxy decides;
`podrelay` reads the variables at its start); the cleartext road at the TLS
listener (`ssh::cleartext`, `conn.rs`: the first byte peeked, `/health`,
`POST /v1/mint?once=1`, `/connect/` with a token of one session,
`--no-cleartext`); `/health` names `service`, `version` and `contract`
with the ssh road, as `pod_relay::health` reads them. Tests: podssh's
`session_relay_resume.rs` (`tests/ssh_layer.rs`, OpenSSH included),
`relay_serve_cleartext.rs` (`tests/ssh_cleartext.rs`), the proxy parts of
`relay_serve_contract.rs` and `relay_serve_ipv6.rs` (`tests/ssh_egress.rs`),
`reverse_restart.rs` of T-3369 (`tests/ssh_reverse_restart.rs`, with the
pairs that the road kept), and the unit tests of `egress.rs` and
`layer.rs`. The task that forgets the sessions past their deadline is one
(`pod_session::keep::sweep`), for the node's `Layered` of `pod-relay` and
the road's layer. Fixed on the way: two public documents of
`pod-relay-core` and `pod-relay-serve` that linked a private item
(`RUSTDOCFLAGS="-D warnings" cargo doc` failed).

Left in this entry: the HTTP road (`http_road/`, and its links of the
layer at `/v1/http/open-layer/` and `/v1/http/one-layer/`), HTTP/2 with
the extended CONNECT (`http2/`; T-3346), the documents (`docs.rs`,
`/relays.json` with the offer of the layer and the word of IPv6 of the
egress, `/trace` with the leg of a dial, `/llms.txt`, `/llms-full.txt`),
the probes (`probe.rs`), the cover and its control socket (`cover.rs`,
`control.rs`), the quick tunnel (`behind.rs`), the published names
(`published.rs`), the mint for keys (`keys.rs`, `keys/list.rs`), the PROXY
header and the sshd of the listener (`listener.rs`, the rest), the offer
of podssh's QUIC road (`Resumes::with_quic`), and podssh's tests of these
(`relay_serve_h2.rs`, `relay_serve_once.rs`, `relay_serve_usage.rs`,
`relay_serve_backpressure.rs`, `relay_serve_rate.rs`, `http_road*.rs`, the
`/trace` and `/relays.json` parts of `relay_serve_contract.rs`,
`relay_serve_ipv6.rs` and `session_relay_resume.rs`).

2026-12-08, the third part (commits on the branch `w-ssh6`; calls C1800
to C1802). Done, from podssh at `3d268a64` (no fix of these files after
it): the documents and the probes. `/llms.txt` and `/llms-full.txt` of
each name of the daemon are the text of `pod_relay_core::docs` for the
relay of the `Host` (`docs::site_on`, from the facts that the crate holds,
`contract::facts::own`), with the live state of the roads; podssh's
`spec_doc.rs` is not ported, so there is one text. `/relays.json`
(`pod_relay_core::ssh::relays`, `pod_relay_serve::ssh::docs`: the host,
the target of `?host=&port=`, the policy, the IPv6 word of the egress, the
offer of the resumable layer, the meeting points, `auth`, the limits in
force with the cap of the listener and the probes' limits) and `/trace`
(no token in the URL, a token of the `forward` scope in its header, the
policy, the dial through the host's proxy with its leg by its kind, the
first line of the target). The probes of a stream, `/v1/probe/drip` and
`/v1/probe/anything` (`ssh::probe` of each crate: the query of
go-httpbin, the parts of a body, 16 at once). The answers of `200` carry
`Date`. Tests: podssh's `docs.rs` and `probe_tests.rs` (the unit tests of
`ssh::relays`, `ssh::probe` and `ssh::docs` of each crate), and the parts
that the second part left out: `/trace` and `/relays.json` of
`relay_serve_contract.rs` and `relay_serve_ipv6.rs`
(`tests/ssh_egress.rs`, `tests/ssh_forward.rs`, with the target on `::1`)
and the offer read from `/relays.json` of `session_relay_resume.rs`
(`tests/ssh_layer.rs`, also through the name that two processes share);
`tests/daemon.rs` reads `/trace`, `/relays.json` and the documents of each
name. `probe.rs` has no probe of DERP or iroh: the kept connection of
`/derp/probe`, `/derp/latency-check`, `/generate_204` and `/ping`
(`kept_probe` of `routes.rs`) stays T-3366.

Left in this entry: the HTTP road (`http_road/`, with its links of the
layer and the limits `limits.http` of `/relays.json`), HTTP/2 with the
extended CONNECT (`http2/`; T-3346), the cover and its control socket
(`cover.rs`, `control.rs`), the quick tunnel (`behind.rs`, with the
node's limits of the probes), the published names (`published.rs`), the
mint for keys (`keys.rs`, `keys/list.rs`), the PROXY header and the sshd
of the listener (`listener.rs`, the rest), the offer of podssh's QUIC road
(`Resumes::with_quic`), the signed list of `/relays.json` (podssh's
`--deployment`, a flag of T-3370), and podssh's tests of these
(`relay_serve_h2.rs`, `relay_serve_once.rs`, `relay_serve_usage.rs`,
`relay_serve_backpressure.rs`, `relay_serve_rate.rs`, `http_road*.rs`).
The ts and iroh forms of `/relays.json` and `/derpmap.json` are T-3466.

2026-12-09, the fourth part (commits on the branch `w-ssh7`; calls C1805
to C1807). Done, from podssh at `3d268a64` (no fix of these files after
it): the HTTP road (`ssh::http_road`: the open at `/v1/http/open/` with
the forward token, the policy, the bound of 256 sessions at once and the
dial through the host's proxy; the split and serial forms at
`/v1/http/s/ID/` by the key of a session, with `pod-relay`'s window up;
the one-POST form at `/v1/http/one/`; the links of the resumable layer at
`/v1/http/open-layer/` and `/v1/http/one-layer/`; the kept connection;
the forward road's limits and the byte cap of the pumps;
`pod_relay_core::ssh::http_road`: `Flow`, `limits`, `opened`, `drawn`),
and `limits.http` in `/relays.json`. Tests: podssh's `http_road.rs`,
`http_road_role.rs`, `http_road_one.rs` (curl) and `http_road_layer.rs`
with their harness (`tests/http_road*.rs`), and the unit tests of
`sessions.rs`, `answers.rs`, `one.rs` and `mod.rs`
(`pod_relay_core::ssh::http_road` and `pod_relay_serve::ssh::http_road`).
podssh's `http_road_quick.rs` waits for the quick tunnel (`behind.rs`).
A request of another road on a kept connection of the HTTP road is T-3488.

Left in this entry: HTTP/2 with the extended CONNECT (`http2/`; T-3346),
the cover and its control socket (`cover.rs`, `control.rs`), the quick
tunnel (`behind.rs`, with the node's limits of the probes and its bound on
a batch of the HTTP road), the published names (`published.rs`), the mint
for keys (`keys.rs`, `keys/list.rs`), the PROXY header and the sshd of the
listener (`listener.rs`, the rest), the offer of podssh's QUIC road
(`Resumes::with_quic`), the signed list of `/relays.json` (podssh's
`--deployment`, a flag of T-3370), and podssh's tests of these
(`relay_serve_h2.rs`, `relay_serve_once.rs`, `relay_serve_usage.rs`,
`relay_serve_backpressure.rs`, `relay_serve_rate.rs`,
`http_road_quick.rs`).

2026-12-09, the fifth part (commits on the branch `w-ssh11`; calls C1875
to C1879). Done, from podssh at `3d268a64` (no fix of these files after
it): the mint for keys (`ssh::keys`, `ssh::keys::list`;
`pod_relay_core::ssh::keys`, feature `keys`): the `401` with a challenge
of `{}` at `/v1/mint` and `/v1/pair`, the key's proof of it, taken once,
the `403` with why, a list of a file read for each request or the copy of
a URL's list fetched each TTL, the members of a net that a caller gives
(`Mint::Net`), the token of a key counted against it, a key's share of the
table of pairs; `podrelay serve --mint WHOM` (podssh's words `anyone`,
`nobody`, `keys:FILE`, `keys:https://URL`) with `--list-ttl` and
`--list-stale`, which replaces `--no-mint`; `/health` says `mint`;
`pod_relay::keyed` signs the message of the core. The published names
(`ssh::published`, `pod_relay_core::ssh::published`): the peek of a
ClientHello at the TLS listener and the carry to the pair's node. The
signed list of `/relays.json` (`Ssh::signed`, `podrelay serve
--deployment`, `--list-key`). Tests: podssh's `keys.rs`, `keys/list.rs`
and `published.rs` unit tests (`pod_relay_core::ssh::keys`,
`ssh::published`, `pod_relay_serve::ssh::keys::list`),
`relay_serve_publish.rs` (`tests/ssh_published.rs`, with
`tests/publish_harness/`), the test of a key's share of
`relay_serve_reverse.rs` and a mint by a key (`tests/ssh_keys.rs`), the
signed list read by `pod-relay`'s client (`tests/ssh_signed.rs`),
`relay_serve_usage.rs` (`tests/ssh_usage.rs`: a key's budget on each road
of the forward path), and the words of `--mint` and `--deployment`
(`bin/podrelay/mint.rs`, `bin/podrelay/list.rs`). Findings: the daemon's own fetches go direct, not
through the host's proxy (T-3585); `--mint net` (T-3586).

Left in this entry: HTTP/2 with the extended CONNECT (`http2/`; T-3346),
the cover and its control socket (`cover.rs`, `control.rs`), the quick
tunnel (`behind.rs`, with the node's limits of the probes and its bound on
a batch of the HTTP road), the PROXY header and the sshd of the listener
(`listener.rs`, the rest), the offer of podssh's QUIC road
(`Resumes::with_quic`), and podssh's tests of these (`relay_serve_h2.rs`,
`relay_serve_once.rs`, `relay_serve_backpressure.rs`,
`relay_serve_rate.rs`, `http_road_quick.rs`). The flags `--publish` (with
the file of the pairs, call C1878) and `--quota` of a key's budget are
T-3370's.

2026-12-09, the sixth part (commits on the branch `w-ssh12`; calls C1925 to
C1928). Done, from podssh at `3d268a64` (no fix of these files after it):
the PROXY header of the owner's TCP balancers at the TLS listener
(`ssh::proxy_header` over `pod_relay_core::ssh::proxy_header`;
`Roads::proxy_protocol`, `podrelay serve --proxy-protocol RANGES`): a
balancer's connection takes its ticket of the caps for the client that its
header names, which the brake and the lines count, and another peer's
header closes its connection (`relay.proxy`); the owner's sshd on the TLS
port (`ssh::sshd`, `pod_relay_core::ssh::sshd`, `podrelay serve --sshd`);
a head that is no request of HTTP/1 hears its status; the cover of the
public listener (`ssh::cover`, `covered.rs`, `pod_cover::wire`; `podrelay
serve --cover`, `--cover-server`, `--cover-script`, `--cover-issuer-key`,
`--cover-issuer-public`): the site and its own 404, the documents and the
probes on the owner's control socket (`ssh::control`, `--control-socket`,
`Daemon::serve_local`), the credential of `POST /v1/delegate` bound to the
TLS exporter and taken once on each road of a token, the mint under a
cover, the cleartext road as the site. The daemon's own fetches go through
the host's proxy (T-3585), and the mint takes `--mint net` (T-3586).
Tests: podssh's `serve_proxy_header.rs` (`tests/ssh_proxy_header.rs`),
`relay_serve_sshd.rs` (`tests/ssh_sshd.rs`), `relay_serve_cover.rs` and
`relay_serve_cover_credential.rs` (`tests/ssh_cover.rs`,
`tests/ssh_cover_credential.rs`, with `tests/cover_rig/`), podssh-ws's
`delegated_tests.rs` (`pod-cover` `wire_tests.rs`), and the unit tests of
`sshd.rs`, `cover.rs`, `control.rs` and of the flags
(`bin/podrelay/door.rs`, `bin/podrelay/cover.rs`).

Left in this entry: HTTP/2 with the extended CONNECT (`http2/`; T-3346),
the quick tunnel (`behind.rs`, with the node's limits of the probes and its
bound on a batch of the HTTP road), the offer of podssh's QUIC road
(`Resumes::with_quic`), the client's side of the cover's credential
(`request_and_verify` of podssh-ws `delegated.rs`, for `pod-relay`), the
hygiene of the certificate of a cover (podssh's `cover_refusal.rs`: a
wildcard leaf, a leaf that does not hold the `--acme` name), podssh's cover
tests of two names of one certificate and of two deployments
(`a_role_owns_a_name_locally_and_forwards_another_on_one_certificate`,
`two_deployments_present_two_chains_and_two_names`), and podssh's tests
`relay_serve_h2.rs`, `relay_serve_once.rs`, `relay_serve_backpressure.rs`,
`relay_serve_rate.rs` and `http_road_quick.rs`.

2026-12-09, the seventh part (commits on the branch `w-ssh13`; calls C1975
to C1977). Done, from podssh at `3d268a64` (no fix of these files after
it): HTTP/2 with the extended CONNECT (`http2/`; T-3346 is done): each
stream is one request of HTTP/1.1 to the daemon's router, so each road of
the ssh contract that takes a WebSocket over HTTP/1.1 takes it over HTTP/2
too; `podrelay serve --no-http2`. The client's side of the cover's
credential: `pod_cover::delegate` (the request, its one answer, the check
of its credential) and `pod_relay::cover::request_and_verify` (feature
`cover`, the I/O on the TLS stream). The hygiene of the daemon's leaf
(podssh's `cover_refusal.rs`, `bin/podrelay/cover.rs` `hygiene`): a
wildcard leaf and a leaf with no DNS name stop the start (78) with or
without `--cover`; under `--cover`, a leaf that does not hold each `--name`
and an ACME certificate that is not held at the start stop it too. Tests:
podssh's `relay_serve_h2.rs` (`tests/ssh_h2.rs`), the client's credential
on its own connection (`tests/ssh_cover_credential.rs`,
`the_client_s_credential_opens_the_upgrade_on_its_own_connection`), the
unit tests of `pod_cover::delegate` and of `hygiene`
(`a_wildcard_and_a_name_that_the_leaf_does_not_hold_are_refused`).
Findings: Go's DERP client against a listener that offers `h2` (T-3673);
the upgrade that carries the credential, podssh-ws `connect_with_cover`
(T-3674).

Left in this entry: the quick tunnel (`behind.rs`, with the node's limits
of the probes and its bound on a batch of the HTTP road), the offer of
podssh's QUIC road (`Resumes::with_quic`), podssh's cover tests of two
names of one certificate and of two deployments
(`a_role_owns_a_name_locally_and_forwards_another_on_one_certificate`,
`two_deployments_present_two_chains_and_two_names`), and podssh's tests
`relay_serve_once.rs`, `relay_serve_backpressure.rs`,
`relay_serve_rate.rs` and `http_road_quick.rs`.

# T-3369: `pod-relay-serve`: the reverse road, the mailbox, the leg, the meeting point of iroh and the DERP hub of the ssh contract (T-036, phase 4)

**Source:** T-036 (the phase plan, call C1766); GitHub #312 (the ruling "Relays"; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** L
**Status:** partial

## Problem

The reverse road (`/v1/pair`, `/v1/node/`, `/v1/connect/`, `/v1/status/`,
`/v1/stop/` and the others), the mailbox of the pairing by a code and the
leg of a member are podssh's alone. A node behind NAT reaches only the
relays that serve them (T-3016).

## Premise

- Read (podssh at `3a7306b9`): the list of phase 4 in the Correction of
  T-036 (about 3,600 lines); the fix of `f97f1eb3` (a `close {id}` of a
  node comes back to it) and of `f0a968fb` (the pair's `413`).
- `pod-derp` (feature `server`) and `pod-iroh` (feature `server`) hold
  the server roads of DERP and iroh; the role's `derp_hub.rs` and
  `meet_iroh.rs` go over them.

## Approach

1. The sockets of the node and of the operator over the pairs of T-3367,
   with the rules of T-3018 (the takeover of a held slot) and the lost
   node (podssh T-801).
2. The mailbox and the leg over the tables of T-3367.
3. The tests of podssh: `relay_serve_reverse.rs`,
   `relay_serve_reverse_cap.rs`, `relay_serve_lost.rs`,
   `relay_serve_halt.rs`, `relay_serve_spares.rs`,
   `relay_serve_publish.rs`, `relay_serve_once.rs`,
   `relay_serve_usage.rs`, `reverse_carrier.rs`, `reverse_restart.rs`,
   `pair_code.rs`, `relay_meet*.rs`, `session_relay_resume.rs`.

## Prove

```sh
cargo test -p pod-relay-serve --all-features reverse
```

## Start condition

T-3367 and T-3368 are done.

## Correction

2026-12-08, the first part (commits on the branch `w-ssh4`; calls C1791 to
C1794). Done, from podssh at `3d268a64` (with `f97f1eb3`: a node's `close
{id}` comes back to it; `f0a968fb`: the `413` of a body of `/v1/pair` past
1 KiB): the reverse road (`ssh::reverse`: `/v1/pair` with `?once=1`,
`/v1/node/`, `/v1/connect/` with the tokens of one leg, `/v1/status/`,
`/v1/stop/`, `/v1/renew/`, `/v1/rotate/`, `/v1/halt/`, `/v1/resume/`; the
writer of each socket with the bound of 1 MiB and a fair line for each
session, the lost node of 30 to 40 s of silence, the dialect's `426`, the
spares, the frame in flight, the planned stop `Pairs::restart`), over
`pod_relay_core::ssh::pairs` with the daemon's sockets (`reverse::link`),
and the mailbox (`ssh::mailbox`) over `pod_relay_core::ssh::mailbox`. The
`409` of a second node says the age of the socket that holds the name
(T-3018, the server's half of its age). `/health` says `roads.reverse`,
`roads.mailbox` and `reverse.enabled` (T-3016, the server's half). The
unit tests of each file, and podssh's `relay_serve_reverse.rs`,
`relay_serve_reverse_cap.rs`, `relay_serve_halt.rs`,
`relay_serve_lost.rs`, `relay_serve_spares.rs` and `pair_code.rs` (at the
road's mailbox) against the daemon, with `pod-relay`'s own node and
operator.

Left in this entry: the leg of a member (`leg.rs`,
`reverse/member_leg.rs`; it needs the mint for keys of T-3368), the
carrier (`reverse/carrier.rs`) and its tests (`reverse_carrier.rs`, the
fair line of `relay_serve_reverse.rs` on a carrier's pipes), the
published names (`reverse/publish.rs`, `relay_serve_publish.rs`), the
meeting point of iroh (`meet.rs`, `meet_iroh.rs`, `meet_iroh_urls.rs`,
`relay_meet*.rs`), the DERP hub (`derp.rs`, `derp_hub.rs`), `quic.rs`,
`qad.rs`, `stun.rs`, `sshd.rs`, `reverse_restart.rs` and
`session_relay_resume.rs` (they need the resumable layer of T-3368), the
test of the mint for keys of `relay_serve_reverse.rs` (its share of the
table), `relay_serve_once.rs` and `relay_serve_usage.rs`, and a file of
the pairs (podssh's `--pairs FILE`, `Pairs::open` with a keep; the flag is
T-3370's).

2026-12-08, from T-3368 (branch `w-ssh5`, call C1799): podssh's
`reverse_restart.rs` is `tests/ssh_reverse_restart.rs`, with the pairs kept
by `Pairs::open` and read again by the next run; `session_relay_resume.rs`
is T-3368's `tests/ssh_layer.rs`.

2026-12-09, the second part (commits on the branch `w-ssh11`; calls C1875,
C1877, C1878). Done, from podssh at `3d268a64` (no fix of these files
after it): the leg of a member (`ssh::leg`: `POST /v1/leg/KEY`, the
asker's key proven as for a mint, a token of one leg of the pair that the
node's key made, which one upgrade takes; `403` where the road mints for
no key, `404` with no node of that key joined); the test of the mint for
keys of `relay_serve_reverse.rs` (a key's share of the table,
`tests/ssh_keys.rs`); the published names (`ssh::published`, the carry of
`reverse/publish.rs` as an operator's leg, `operator::leg_of`;
`relay_serve_publish.rs` as `tests/ssh_published.rs`); podssh's
`relay_serve_usage.rs` (`tests/ssh_usage.rs`). Test of the leg:
`tests/ssh_keys.rs::a_member_draws_a_leg_to_the_pair_of_a_nodes_key_and_one_upgrade_takes_it`.

Left in this entry: the carrier (`reverse/carrier.rs`) and its tests
(`reverse_carrier.rs`, the fair line of `relay_serve_reverse.rs` on a
carrier's pipes), the meeting point of iroh (`meet.rs`, `meet_iroh.rs`
with its admission by the keys of the mint, `meet_iroh_urls.rs`,
`relay_meet*.rs`), the DERP hub (`derp.rs`, `derp_hub.rs`), `quic.rs`,
`qad.rs`, `stun.rs`, `sshd.rs`, `relay_serve_once.rs`, and a file of the
pairs (podssh's `--pairs FILE`,
`Pairs::open` with a keep; the flag is T-3370's).

2026-12-09, the third part (commits on the branch `w-relay4`; calls C2340
to C2342). Done, from podssh at `3d268a64` (no fix of these files after
it): the meeting point of iroh with its admission by the keys of the mint
(`ssh::meet`: `admits` and the hook of access over the mint's list and net,
`pod_iroh::serve::Door`; `podrelay serve` gives it to the iroh road where
the ssh road mints for keys); the carrier (`ssh::reverse::carrier`, the
node's socket that comes with no upgrade, `node::carried`, with the
client's watch and a `hello` that offers nothing). The DERP hub
(`derp.rs`, `derp_hub.rs`) is `pod-derp`'s feature `server` (T-3107) and
the daemon routes it; `meet.rs`, `meet_iroh_urls.rs`, `qad.rs`,
`relay_meet_v3.rs` and the iroh part of `relay_meet_token.rs` are
`pod-iroh`'s (T-3109, T-3349); `stun.rs` is `udp::stun` over `pod-turn`
(T-3106); `sshd.rs` is `ssh::sshd` (T-3368). Tests:
`src/ssh/meet.rs::tests::whom_it_admits_follows_the_mint`,
`tests/meet_iroh.rs::iroh_admits_the_endpoints_of_the_keys_that_the_mint_admits`,
`pod-iroh` `serve::door::tests::the_door_asks_the_caller_s_rule`, and the
eight tests of `tests/ssh_reverse_carrier.rs` (podssh's
`reverse_carrier.rs`, and the fair line of `relay_serve_reverse.rs`:
`an_operators_bytes_reach_a_slow_node_before_anothers_backlog`).

Left in this entry: `quic.rs` (the ssh road over QUIC, `--quic`; its
`TokenKey` is `pod-quic`'s), `relay_serve_once.rs`, and a file of the pairs
(podssh's `--pairs FILE`, `Pairs::open` with a keep; the flag is T-3370's).

# T-3370: `podrelay serve` takes the command of `podssh relay serve`, its tests and its three plants (T-036, phase 5)

**Source:** T-036 (the phase plan, call C1766); GitHub #312 (the ruling "Relays"; author MEMBER).
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** L
**Status:** open

## Problem

podssh's `relay_serve.rs` and `relay_serve/` (about 4,300 lines) read the
flags, the certificates, the cover, the DERP keys from a URL, the limits,
the quota, the resumes, the roads, the secrets, the unit and the UDP
ports. `podrelay` (T-3106) has a part of them. podssh can drop its role
only when `podrelay serve` takes each flag that a deployment uses.

## Premise

- Read (podssh at `3a7306b9`): `PodUtils/podssh:crates/podssh-cli/src/relay_serve.rs`
  (485 lines) and `relay_serve/` (3,842 lines), with `3156670c`
  (`--fallback ROAD=URL`) and `3a7306b9` (port 80).
- Read: `crates/pod-relay-serve/src/bin/podrelay/args.rs`.

## Approach

1. Each flag of `podssh relay serve` that a deployment uses, in
   `podrelay serve`, with its help from `pod-manual`; a flag that
   `podrelay` has under another name keeps one name, written in the
   adoption map.
2. The plants `t173-resume-to-the-shared-name`, `t255-backoff-back` and
   `t326-cleartext-first` on the code of `pod-relay-serve`.
3. The live run of the drops through the role (`reverse-drops.yml` with
   `relay: role`) in `live.yml`.
4. The hand-over to podssh by a COORD issue: podssh removes its role.

## Prove

```sh
cargo test -p pod-relay-serve --all-features
sh scripts/plant-each.sh --apply
```

## Start condition

T-3368 and T-3369 are done.

# T-3371: `pod-relay` takes the paths of the HTTP road and of the layer from `pod_relay_core::ssh::routes::path`

**Source:** T-3365 (a finding: one path in two crates).
**Category:** chore
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_relay::http_road::{PREFIX, OPEN, ONE, OPEN_LAYER, ONE_LAYER}` and
`pod_relay::forward_layer::PATH` are the client's copies of the paths
that `pod_relay_core::ssh::routes::path` gives the role. A change of one
copy breaks the road with no failed test.

## Premise

- Read: `crates/pod-relay/src/http_road/mod.rs`,
  `crates/pod-relay/src/forward_layer/mod.rs`, `crates/pod-relay/Cargo.toml`
  (`pod-relay` takes `pod-relay-core` for the caps of the reverse road,
  T-3315).

## Approach

1. `pod_relay::http_road` and `pod_relay::forward_layer` re-export the
   paths of `pod_relay_core::ssh::routes::path`; one copy stays.

## Prove

```sh
cargo test -p pod-relay --all-features http_road
```

## Done

2026-12-08, commit `4b050a4e` (branch `w-ssh`). `pod_relay::http_road::{PREFIX,
OPEN, SESSION, ONE, OPEN_LAYER, ONE_LAYER}` and
`pod_relay::forward_layer::PATH` re-export the paths of
`pod_relay_core::ssh::routes::path` (`HTTP_SESSION` is new there); one
copy stays. `cargo test -p pod-relay --all-features http_road` passes
(21 tests), with
`crates/pod-relay-core/src/ssh/routes_tests.rs::each_road_knows_its_paths`.

# T-3402: `pod-derp`: `a_fetched_copy_admits_nobody_before_its_first_answer_and_past_its_grace` fails where the file system keeps fine times

**Source:** the nightly runs of `nightly.yml` at `fb4ed0d` (2026-12-08): aarch64, armv7, riscv64, Windows ARM and macOS (for example the job `test (windows-2025)` of 48083184022).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The test `crates/pod-derp/src/server/keys_tests.rs::a_fetched_copy_admits_nobody_before_its_first_answer_and_past_its_grace` fails with:

```
the list of node keys was fetched 30 days ago, past its 30 days
```

The test expects `fetched 31 days ago`.

## Premise

- Read: the test. It takes `now` before it writes the file. The file gets a mtime after `now`. At `now + 31 * DAY` the age of the copy is 31 days less the time between the two. A file system with fine mtimes gives an age just under 31 days, and the text says 30. A file system with coarse mtimes rounds it up, so Linux x86_64 passes.
- Not measured: the failure on each target. The logs show the same text on all of them.

## Approach

Set the mtime of the copy to `now` with `set_modified` after the write, as the later part of the test does for `old`. The age is then exact on each file system.

## Prove

```sh
cargo test -p pod-derp --all-features keys
```

## Done

2026-12-08, the commit of this entry. The test sets the mtime of the copy to `now` with `set_modified` after the write, so the age is exact on each file system. `cargo test -p pod-derp --all-features` passes. The test: `crates/pod-derp/src/server/keys_tests.rs::a_fetched_copy_admits_nobody_before_its_first_answer_and_past_its_grace`.

# T-3406: `pod-relay-serve`: the unit text of `podrelay print-unit` has the credential path of the host (`unit.rs:90`, `tests.rs:133`)

**Source:** the jobs `test (windows-2025)` and `test (windows-11-arm)` of the scheduled run 48083184022 of `nightly.yml` at `fb4ed0d` (2026-12-08).
**Category:** defect
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Two tests of `pod-relay-serve` fail on both Windows jobs:

- `crates/pod-relay-serve/src/unit.rs:90` `unit::tests::the_unit_keeps_each_secret_as_a_credential_and_out_of_exec_start`: the line `Environment="PODRELAY_IROH_SECRET_FILE=/run/credentials/podrelay.service/iroh-secret"` is not in the text.
- `crates/pod-relay-serve/src/bin/podrelay/tests.rs:143` `tests::print_unit_keeps_each_secret_file_out_of_exec_start`: `text.contains("Environment=\"PODRELAY_IROH_SECRET_FILE=/run/credentials/podrelay.service/iroh-secret\"\n")` is false.

## Premise

- Read: the unit comes from `pod-unit`, whose credential path is made with `Path::join` (T-3405). The cause is the same: a backslash in the path on Windows.
- Not measured: a local run on Windows.

## Approach

Fix T-3405 first. Then run both tests; where the text still differs, build the path in `unit.rs` as a string.

## Prove

```sh
cargo test -p pod-relay-serve --all-features unit
```

The next `nightly.yml` run passes both tests on both Windows jobs.

## Done

2026-12-08, commit `7bf12ed0b`. `Unit::credential_path` builds the path as a string with `/`; the other paths of the unit text are not joined with `Path::join`. Proof: `a_unit_of_the_system_has_no_backslash_in_a_path_on_any_host` (`pod-unit`; the unit of `pod-relay-serve` comes from `Unit::credential_path`), `unit::tests::the_unit_keeps_each_secret_as_a_credential_and_out_of_exec_start` and `tests::print_unit_keeps_each_secret_file_out_of_exec_start` pass on Linux. The Windows run is not measured here.

# T-3409: `pod-iroh`: `an_attempt_past_the_burst_of_its_source_gets_no_answer` fails on powerpc64le under emulation

**Source:** the job of powerpc64le of the nightly 147536460215 (run of 2026-12-08).
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`crates/pod-iroh/tests/serve_qad.rs:73` fails: `the next attempt gets no answer`, left `Some(127.0.0.1:60577)`, right `None`. The second client gets an answer after the burst of one.

## Premise

- Read: the test. It gives the server a rate of 1 and expects no answer to the second attempt within 1 s. Under QEMU the first attempt takes long, so the bucket of the source refills before the second attempt.
- Not measured: the refill rate of `rates(1)`.

## Approach

Make the bound a count, not a time: give the rate a refill of zero (or a very long period) in the test, so that no time under emulation refills the bucket. Where the server cannot take that, skip the test under QEMU with one skip line (`pod_testkit::host::skip_line`).

## Prove

```sh
cargo test -p pod-iroh --all-features --test serve_qad
```

The next `nightly.yml` run passes the test on powerpc64le.

## Done

2026-12-08, commit `9aff1d56`. `rates` in the test has `per_source: 0`: the bucket of a source never refills, so the burst is a count and no emulated time changes it. The test `crates/pod-iroh/tests/serve_qad.rs::an_attempt_past_the_burst_of_its_source_gets_no_answer` keeps its proof: the first attempt gets an answer and the second gets none.

# T-3466: `pod-relay-serve`: `/relays.json` of the ts and iroh relays and `/derpmap.json` at a middleware

**Source:** T-3368 (the documents of the daemon, call C1801).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The daemon answers `/relays.json` in the shape of the ssh relay on each of
its names where the ssh road is on, and `404` where it is off. A client of
the ts relay or of the iroh relay that asks a middleware for its
`/relays.json` gets the wrong shape, and `/derpmap.json` gets `501`. The
documents of the ts and iroh relays (`pod_relay_core::docs`) link both
paths for each host.

## Premise

- Read: `crates/pod-relay-serve/src/route.rs` (`/derpmap.json` is
  `Road::NotYet`); `crates/pod-relay-core/src/docs/ts.rs` (the links of
  `path::RELAYS` and `path::DERP_MAP`); `pod_relay_core::middleware`
  (the shapes of `/relays.json` and of the DERP map of the Workers).
- Not read: which form of `/relays.json` the clients of the ts and iroh
  relays read from a middleware, and whether the Worker of each relay is the
  one host that serves `/derpmap.json` (the documents of the ts relay
  link it at the origin).

## Approach

1. The relay of the `Host` picks the shape (`docs::site_on`): the ssh
   shape of `pod_relay_core::ssh::relays`, or the shape of
   `pod_relay_core::middleware` for ts and iroh, with this host alone.
2. `/derpmap.json` at a middleware: the DERP map of `middleware` with this
   host, or a redirect to the origin, as the facts say.
3. A test of each name of `tests/daemon.rs`.

## Prove

```sh
cargo test -p pod-relay-serve --all-features --test daemon
```

## Done

2026-12-09, commits `d81c23b7` and `6b499272` on the branch `w-ssh7`
(calls C1803, C1804). `/relays.json` of each name has the shape of the
relay of its `Host`: the ssh road's for the ssh relay; the Worker's shape
of the ts and iroh relays from `pod_relay_core::docs::relays_json`, whose
`hosts` are the order of the text documents (`text::order`: a middleware
that the facts do not name first, then the listed middlewares, then the
Worker's hosts). `/derpmap.json` at a name of the ts relay is a `302` to
the Worker's map (`docs::derp_map_url`); at another name it is `404`.
Found: tailscaled reads its DERP map from the tailnet policy, not from a
relay host, and an iroh endpoint takes its relay URLs from its own
configuration; `/relays.json` serves the clients that pick a host in
order. Tests: `crates/pod-relay-core/tests/docs.rs::relays_json_of_a_middleware_names_the_hosts_of_its_documents_in_their_order`
and `crates/pod-relay-serve/tests/daemon.rs::each_name_serves_each_road_and_the_documents_of_its_relay`.

Open question (no answer in the contract or the facts): a middleware that
the facts do not name (the owner's own name) sends a client of
`/derpmap.json` to the map of the deployment of the facts, which does not
hold it. A map of that host alone, or a `404`, is the other choice; the
call C1804 keeps the documents' link until the owner rules.

# T-3488: `pod-relay-serve`: a request of another road on a connection that the HTTP road kept gets the ssh road's answer

**Source:** T-3368 (the HTTP road of the daemon, call C1807).
**Category:** defect
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The HTTP road keeps its connection for the next request. A request of
another path on it goes to `ssh::request::serve`, not to the router of
the daemon (`conn.rs`): `GET /health` there gets `501`, and a path of
DERP or iroh gets `404`. podssh's role gave such a request to its one
router.

## Premise

- Read: `crates/pod-relay-serve/src/ssh/request.rs` (the arm of
  `Id::HttpRoad`), `crates/pod-relay-serve/src/conn.rs` (the router of
  the TLS listener).
- Not measured: a client that sends another road's request on a kept
  connection of the HTTP road. `pod-relay`'s client sends none.

## Approach

1. `ssh::request::serve` gives back a request that is not of the ssh
   road (as `http_road::serve` gives one back).
2. `conn.rs` routes it again with `route::road`, in a loop.
3. A test: `POST /v1/http/open/...` then `GET /health` on one kept
   connection of TLS gets `200`.

## Prove

```sh
cargo test -p pod-relay-serve --all-features --test daemon
```

## Done

2026-12-09, commit `1f8a010b` on the branch `w-ssh8` (call C1810).
`ssh::request::serve` gives back the next request that the HTTP road kept
its connection for (`ssh::request::Kept`), and `conn.rs` routes it again
with `route::road`, in a loop; `serve_connection` gives it to the ssh road
again. Test:
`crates/pod-relay-serve/tests/daemon.rs::a_request_of_another_road_on_a_kept_connection_of_the_http_road_takes_its_own_road`
(`POST /v1/http/open/...`, then `GET /health` or `GET /derp/probe` on
the kept connection of TLS gets `200`; a request of the road goes on with
the road). It fails on the code before the fix (the ssh road's `501` and
`404`).
Run on the test machine: `cargo test -p pod-relay-serve -p pod-relay-core
--all-features`, 185 and 136 passed, 0 failed; `cargo clippy -p
pod-relay-serve -p pod-relay-core --all-targets --all-features -- -D
warnings` and `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` of the two
crates pass.

# T-3505: `pod-relay-serve`: the DERP road, the iroh road and the HTTP road end their sessions at a planned stop with no word of a restart

**Source:** T-3347 (a finding: the close `1012` of a planned stop reaches the WebSockets of the ssh road alone; call C1809).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

At SIGTERM, `Daemon::stop` closes each WebSocket of the ssh road with
`1012 relay restarting`. The sessions of the DERP road and of the iroh road
end with the process, with no close code and no frame of a restart, and a
session of the HTTP road ends with its connections. A client of these
roads cannot tell a planned stop from a failure: it backs off, where it
could connect again at once to the same host or to the next one.

## Premise

- Read: `crates/pod-derp/src/server/serve.rs` and the hub (no handle to
  end each client from outside); `crates/pod-derp/src/frame.rs` (DERP's
  `RESTARTING` frame, `0x15`, with the time to connect again and the time
  to try; `pod-derp`'s client reads it in `conn.rs`);
  `crates/pod-iroh/src/serve.rs` (no handle of the registry to end each
  client); `pod_relay::http_road::window::Refusal` (no word of a restart).
- Not read: the `Restarting` message of iroh's relay protocol in
  iroh-relay, and what iroh's client does with it.
- Not measured: what tailscaled and an iroh endpoint do with a WebSocket
  Close `1012`.

## Approach

1. `pod-derp` (feature `server`): a stop of the hub that sends each client
   the `RESTARTING` frame, then closes its WebSocket with `1012` (its raw
   form with no code), and waits for each end within a limit.
2. `pod-iroh` (feature `server`): the same over the registry, with iroh's
   own message of a restart where the protocol has one.
3. The HTTP road: a word of a restart in the refusal of a request after the
   stop began, which `pod-relay`'s client of the road reads as a planned
   stop.
4. `Daemon::stop` runs the three with the ssh road's stop, within
   `pod_relay_core::ssh::stop::WAIT_MS`.

## Prove

```sh
cargo test -p pod-derp --features server
cargo test -p pod-iroh --features server
cargo test -p pod-relay-serve --all-features --test daemon
```

## Correction

2026-12-09 (call C1811). The HTTP road says the restart with the words that
it has: a session of the split or serial form ends with `1012 relay
restarting`, which the `410` of its next request tells in `X-Close`, as of
each end of a session; no new word of a refusal. The one-POST form has no
word of an end and ends as a cut (T-3517). iroh-relay's server sends no
`Restarting` message at a stop (`Clients::shutdown`), so the iroh road
sends the close alone. derper and podssh send no `FrameRestarting`: its
values are the daemon's own.

## Done

2026-12-09, commit `44f103e7` on the branch `w-ssh9` (call C1811). The
words of a planned stop are `pod_relay_core::stop` (`CODE`, `REASON`,
`WAIT_MS`; DERP's `derp::RECONNECT_MS` 1 s and `derp::TRY_MS` 5 s);
`ssh::stop` keeps the grace of a reverse socket. `pod_core::stop` (`Stop`,
`Socket`) tells each session and waits for each end; the ssh road, the
DERP road and the iroh road share it. `DerpServer::stop`: the writer of
each client sends `hub::restarting_frame` after the write that runs, then
the close `1012 relay restarting` (the raw form: the end of the link), and
the reader waits 3 s at most for the client's end. `Relay::stop` of
`pod-iroh`: the bridge closes each session with `1012 relay restarting`
and waits 3 s at most for the answer. The HTTP road: `Sessions::restart`
ends each session of the split and serial forms with `1012 relay
restarting` and waits until each `410` told its client (`Flow::tell`,
`Flow::told`). A session that starts after the stop began gets its close
at once on each road. `Daemon::stop` runs the four together within its
limit. Tests:
`crates/pod-derp/tests/derp_server.rs::a_planned_stop_sends_the_restart_frame_then_closes_each_form_with_1012`,
`crates/pod-iroh/tests/serve_relay.rs::a_planned_stop_ends_each_client_and_waits_for_its_answer`,
`crates/pod-relay-serve/tests/daemon.rs::a_planned_stop_tells_a_derp_client_and_ends_an_iroh_client`,
`crates/pod-relay-serve/tests/http_road.rs::a_planned_stop_ends_a_session_with_1012_and_waits_until_its_client_was_told`,
and the unit tests
`a_planned_stop_closes_each_session_with_1012_and_waits_for_its_answer`
(`pod-iroh` `serve_tests.rs`),
`the_restart_frame_names_when_to_connect_again_and_for_how_long`
(`pod-derp` `hub_tests.rs`), `an_end_is_told_only_by_an_answer_after_it`
(`pod-relay-core` `http_road_tests.rs`) and
`a_stop_tells_each_socket_and_waits_for_its_end` (`pod-core` `stop.rs`).
Run on the test machine: `cargo test --all-features` of `pod-core`,
`pod-relay-core`, `pod-derp`, `pod-iroh` and `pod-relay-serve` pass;
`cargo clippy --all-targets --all-features -- -D warnings` and
`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` of the five crates pass.
A finding of the run, fixed in place: `pod-core`'s test
`a_signal_during_a_provision_removes_each_resource_and_no_state_is_written`
failed in a job in the background of a shell, whose children ignore
SIGINT; its child now starts with the default action of each signal
(`provision/tests.rs`, `signal_the_child`).

# T-3506: `pod-relay-core`: the documents of the ssh relay at a middleware name no close `1012` of a planned stop

**Source:** T-3347 (a finding: `podrelay` closes each WebSocket of the ssh road with `1012 relay restarting` at a planned stop; call C1809).
**Category:** docs
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`/llms-full.txt` of the ssh relay lists the close codes of the forward road
and of the reverse road from the contract (`FORWARD_CLOSES`,
`REVERSE_CLOSES`). A middleware that `podrelay` serves also closes each
WebSocket with `1012 relay restarting` at a planned stop, and the
documents of that host do not name it. podssh's documents of its role had
the row (`spec_doc.rs`: "A planned stop of this role. Connect again once it
is back.").

## Premise

- Read: `crates/pod-relay-core/src/docs/ssh.rs` (`closes`, the tables of
  the contract); `crates/pod-relay-core/src/ssh/stop.rs`.
- The Worker of the ssh relay has no planned stop, so the row belongs to
  the text of a middleware alone. Not read: whether `docs::Live` or the
  site tells a middleware from the Worker.

## Approach

1. A row `1012 relay restarting` (either side) in the tables of the
   forward and reverse closes where the host of the text is a middleware,
   with the words of `pod_relay_core::ssh::stop`.
2. A test of the text of a middleware and of the Worker.

## Prove

```sh
cargo test -p pod-relay-core --test docs
```

## Done

2026-12-09, commit `44f103e7` on the branch `w-ssh9` (call C1812). The
close of a planned stop is not a fact of the contract (the Worker has no
planned stop), so `contract`, `vectors/relay-facts.json` and its schema do
not change. Where the host of the text is a middleware (`Kind::Middleware`),
`docs::ssh` adds the row `| 1012 | relay restarting |` to the table of the
forward closes and the row `| 1012 | relay restarting | either |` to the
table of the reverse closes, from `pod_relay_core::stop`, with podssh's
words ("Connect again once it is back."); the documents of the ts relay
name the row and `FrameRestarting` with its values, and those of the iroh
relay the close. The golden files `vectors/docs/*-middleware.llms-full.txt`
are written again. Test:
`crates/pod-relay-core/tests/docs.rs::a_middleware_names_the_close_of_a_planned_stop_and_the_worker_does_not`
and `the_files_of_vectors_docs_equal_the_model`. Run on the test machine:
`cargo test -p pod-relay-core --all-features` passes.

# T-3507: `pod-relay-serve`: `/relays.json` takes the caps of connections from fields of `Ssh`, not from the daemon's budget

**Source:** T-3347 (a finding: two places hold the caps; call C1808).
**Category:** defect
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The daemon applies the caps of its `Budget` (`Limits::connections`,
`Limits::per_address`). `/relays.json` names the values of
`Ssh::connections` and `Ssh::per_address`, which `podrelay serve` sets
from the same flags. A caller of the library that builds a `Daemon` with
the default `Limits` and an `Ssh` of `Ssh::new` publishes `0` for each cap
(no cap), while the daemon applies 2048 and 256. A client reads the wrong
limits.

## Premise

- Read: `crates/pod-relay-serve/src/ssh/docs.rs` (`relays`),
  `crates/pod-relay-serve/src/bin/podrelay/run.rs` (the two places that
  take the flags), `crates/pod-relay-serve/src/lib.rs` (`Daemon::new`).
- `ssh::request::serve_connection` serves the road with no daemon and no
  budget: there, no cap is the truth.

## Approach

1. `Daemon::new` gives the ssh road the limits of its budget (a value that
   is set once), and `/relays.json` reads them; with no daemon, the road
   names no cap.
2. A test of `tests/daemon.rs`: `/relays.json` names the caps of the
   budget of the daemon.

## Prove

```sh
cargo test -p pod-relay-serve --all-features --test daemon
```

## Done

2026-12-09, commit `dc8b1218` on the branch `w-ssh8` (call C1808).
`Daemon::new` gives the ssh road the caps of its budget (`Ssh::set_caps`,
set once), and
`/relays.json` names them (`Ssh::caps`); with no daemon, it names no cap.
`podrelay serve` sets them in one place, its `Limits`. Test:
`crates/pod-relay-serve/tests/daemon.rs::each_name_serves_each_road_and_the_documents_of_its_relay`
(`/relays.json` names the cap of 64 of the test's budget; the road before
the fix named 0) and `relays_json_publishes_the_limits_in_force`
(`ssh/docs.rs`).
Run on the test machine: `cargo test -p pod-relay-serve -p pod-relay-core
--all-features`, 185 and 136 passed, 0 failed; `cargo clippy -p
pod-relay-serve -p pod-relay-core --all-targets --all-features -- -D
warnings` and `RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` of the two
crates pass.

# T-3516: `pod-derp`: a node takes DERP's restart frame as a lost link, and a planned stop of its home can move it to another server

**Source:** T-3505 (a finding: `DerpServer::stop` sends `FrameRestarting`; call C1811).
**Category:** defect
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`Conn` ends at `FrameRestarting` with a line, and `far::serve_roaming`
connects again with its backoff and counts each failed try. While the
home's new process starts (up to 3 s of the old one's stop, then its
start), the tries fail; past `MOVE_AFTER` failures, the node moves its
home to another server of its list, though its home comes back at once.
The frame's two values (connect again after, try for) are not used.

## Premise

- Read: `crates/pod-derp/src/conn.rs` (`Frame::Restarting` ends the
  connection), `crates/pod-derp/src/far.rs` (`serve_roaming`: `retry`,
  `failed`, `MOVE_AFTER`).
- Not measured: how many tries fail during a restart of `podrelay` under
  systemd.

## Approach

1. `Conn` keeps the frame's values (`why_ended` names them; a new
   `restarting()` gives them).
2. `far::serve_roaming`: after a restart frame, wait the time to connect
   again, then try the home with no count of a failure until the time to
   try ends; past it, the backoff and the count of a failure as now.
3. A test over the server road: a node whose home stops with the frame
   connects again to the same home and does not move.

## Prove

```sh
cargo test -p pod-derp --all-features
```

## Done

2026-12-09, commit `beb670c5` on the branch `w-ssh10` (call C1835).
`Conn::restarting` gives the values of the restart frame
(`conn::Restart`, set before the end). The count of the tries is sans-IO,
`pod_derp::far::tries::Tries`: after the frame, the node waits the time to
connect again, then tries its home each 250 ms (`RESTART_STEP`), and no
failed try counts toward a move and no line is said until the time to try
ends; past it, the backoff and the count run as after a lost link. Each
value is taken up to 30 s (`RESTART_MOST`). Go's derphttp client and
magicsock parse the frame and ignore it; the node follows the comment of
`ServerRestartingMessage`. Test:
`crates/pod-derp/tests/derp_server.rs::a_node_whose_home_restarts_connects_again_to_it_and_does_not_move`
(a home of `DerpServer` stops with the frame; its next process takes no
connection for 4 tries, more than `MOVE_AFTER`; the node connects again to
it and does not try the next server of its list); with the defect planted
(the frame not taken), the node moves and the test fails. Unit tests
`a_lost_link_counts_each_failed_try_and_backs_off`,
`after_the_restart_frame_no_try_counts_until_the_server_s_time_to_try_ends`
and `a_server_s_values_are_taken_up_to_their_limit` (`far/tries.rs`). Run
on the test machine: `cargo test -p pod-derp --all-features` passes.

# T-3517: `pod-relay-serve`: the one-POST form of the HTTP road ends at a planned stop as a cut, with no word of a restart

**Source:** T-3505 (a finding: the split and serial forms say `1012 relay restarting` in a `410`; call C1811).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A session of the one-POST form (`POST /v1/http/one/HOST/PORT`) carries its
bytes down in one answer in chunks. Its wire has no word of an end but the
last chunk, which says that the target ended. At a planned stop, the
session ends with the process: its client reads a cut, as of a lost link,
and cannot tell a planned stop.

## Premise

- Read: `crates/pod-relay-serve/src/ssh/http_road/one.rs` (a limit ends
  the answer with no last chunk), `crates/pod-relay/src/http_road/one.rs`
  (the client of the form).
- Not read: whether a hop of a proxy passes the trailer of a chunked
  answer.

## Approach

1. The road ends the answer of a session of the form at a planned stop
   with the last chunk and a trailer `X-Close: 1012 relay restarting`; a
   target's end keeps the last chunk with no trailer.
2. `pod-relay`'s client of the form reads the trailer as the end
   `Closed { 1012, "relay restarting" }`; a last chunk with no trailer
   stays the target's end.
3. A test of each side.

## Prove

```sh
cargo test -p pod-relay-serve --all-features --test http_road_one
cargo test -p pod-relay --all-features
```

## Done

2026-12-09, commit `f316da22` on the branch `w-ssh10` (call C1836). At a
planned stop, `down` of the one-POST form (`pod-relay-serve`
`ssh/http_road/one.rs`) ends the answer after the write that runs with the
last chunk and the trailer `X-Close: 1012 relay restarting`
(`pod_relay::http_road::last_chunk_closed`), and the stop waits for it
(the session holds a socket of `Ssh::stop`); the head names `Trailer:
X-Close`. `pod-relay`'s `answer::Body` keeps the trailers of a body in
chunks (16 KiB at most; `Body::trailer`), and the client of the form reads
`X-Close` as the end `Closed { 1012, "relay restarting" }`; a last chunk
with no trailer stays `1000 target closed`. Tests:
`crates/pod-relay-serve/tests/http_road.rs::a_planned_stop_ends_a_session_with_1012_and_waits_until_its_client_was_told`
(now with the one-POST form; with the defect planted, the stop does not
end its answer and the test fails), and the unit tests
`a_planned_stop_ends_the_answer_with_the_last_chunk_and_its_trailer`
(`pod-relay-serve` `ssh/http_road/one.rs`),
`the_trailers_of_a_body_in_chunks_are_kept_within_their_limit`
(`pod-relay` `http_road/answer.rs`) and
`the_trailer_of_the_last_chunk_names_the_end_and_none_is_the_target_s`
(`pod-relay` `http_road/one.rs`). Run on the test machine: `cargo test
--all-features -p pod-relay -p pod-relay-serve` passes.

# T-3585: `podrelay`: the fetches of the daemon (the feed of DERP keys, the list of keys of `--mint keys:https://`, ACME) dial directly, not through the host's proxy

**Source:** T-3368 (a finding: podssh fetched its list of keys through the host's proxy with `--ca-file`; call C1876).
**Category:** defect
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podrelay serve` reads `HTTPS_PROXY`, `ALL_PROXY` and `NO_PROXY` for the
targets of the forward road (C1795). Its own fetches use `run::client`,
a direct dial with the compiled roots: the feed of DERP keys, the list of
keys of a URL and ACME. On a host whose only way out is the owner's proxy,
each of these fails, and the start stops (78) for a list of a URL.
podssh's role fetched its list through the host's proxy, with the trust of
`--ca-file`.

## Premise

- Read: `crates/pod-relay-serve/src/bin/podrelay/run.rs` (`client`),
  `crates/pod-relay-serve/src/bin/podrelay/mint.rs`,
  `PodUtils/podssh:crates/podssh-cli/src/relay_serve/keys_url.rs` at
  `3d268a64`.
- Not measured: a middleware behind a proxy that fetches its DERP keys.

## Approach

1. `run::client` takes the proxy of the variables that the start read
   (`pod_proxy::ProxyChoice` from the same words as `Egress::from_vars`),
   with the loopback and `NO_PROXY` direct.
2. A flag of the trust of these fetches (podssh's `--ca-file`), for an
   owner's server of a private CA: T-3370's adoption map names it.
3. A test: the list of keys of a URL through a stand-in proxy.

## Prove

```sh
cargo test -p pod-relay-serve --all-features --bin podrelay
```

## Done

2026-12-09, commit `4b7929a8` on the branch `w-ssh12` (call C1925). The
start of `podrelay serve` reads the proxy variables once
(`bin/podrelay/way.rs`, `Vars`), for the forward road's `Egress` and for
one client of the daemon's own fetches (`Way`: `pod_proxy::ProxyChoice::FromEnvironment`,
the loopback and `NO_PROXY` directly). ACME, the feed of DERP keys and
the list of keys of `--mint keys:https://URL` take that client and the
trust of `--ca-file FILE` (podssh's flag), else the default roots.
`--ca-file` with no fetch to trust is a usage error (64); a proxy that
cannot be read and a CA file with no root stop the start (78). The first
line names the proxy by its host and port. Tests:
`crates/pod-relay-serve/src/bin/podrelay/way_tests.rs::the_list_of_a_url_comes_through_the_hosts_proxy_with_the_trust_of_ca_file`
(a stand-in proxy gets `CONNECT keys.test:PORT`; the default roots refuse
the server's own CA),
`the_loopback_and_what_no_proxy_names_go_directly`,
`a_proxy_that_cannot_be_read_and_a_ca_file_with_no_root_stop_the_start`
and `ca_file_goes_with_a_fetch_alone`. Run on the test machine: `cargo
test -p pod-relay-serve --all-features --bin podrelay` passes.

# T-3586: `podrelay serve --mint net`: the daemon mints for the members of a net

**Source:** T-3368 (a finding: podssh's `--mint net` and `net,keys:FILE` are not in `podrelay`; call C1876).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

podssh's role mints for the members of the owner's net (`--mint net`):
the binary reads the net's document, checks its owner's
signature and answers for each key. `pod_relay_serve::ssh::Mint::Net` and
`pod_relay_core::ssh::keys::Members` take such a reader, but `podrelay`
has none, so a deployment of podssh's role with `--mint net` cannot move
to `podrelay`.

## Premise

- Read: `PodUtils/podssh:crates/podssh-cli/src/relay_serve/mint.rs` and
  its use of `crate::net::mint::Members` at `3d268a64`.
- Not read: where the document of a net and its check live in podcrates
  (a crate of the net of podssh, if one is ported).

## Approach

1. Find the reader of a net's document in podcrates, or port it with its
   signature check into the crate that owns the net.
2. `podrelay serve --mint net` and `net,keys:FILE` over it, with podssh's
   words of the first line and of a refusal.
3. podssh's tests of a mint for a net (`serve_net`) against the daemon.

## Prove

```sh
cargo test -p pod-relay-serve --all-features
```

## Done

2026-12-09, commit `f1b0ba85` on the branch `w-ssh12` (call C1926). No
crate of podcrates read a net's document, so podssh's reader is ported:
`pod_identity::net` (feature `net`: `Doc`, `net::policy` for a relay's
mint, `net::sign`, the owner's SSHSIG over ssh-key),
`pod_relay_core::ssh::keys::net` (feature `net`: `verdict`, `shown`,
`count`, `ended`, podssh's words) and `pod_relay_serve::ssh::keys::NetFile`
(the file read and checked for each request). `podrelay serve --mint net`
and `net,keys:FILE` take podssh's words, with `--net FILE` (default
`/var/lib/podrelay/net.doc`); a host with no document that it can trust
does not start (78). Tests:
`crates/pod-relay-serve/tests/ssh_net.rs::a_relay_that_mints_for_the_net_takes_its_members_and_a_member_removed_is_refused`
(podssh's `serve_net`),
`a_mint_for_a_net_that_this_host_does_not_hold_does_not_start`
(`bin/podrelay/mint.rs`), `the_file_of_the_net_is_read_and_checked_for_each_request`
(`ssh/keys/net.rs`), podssh's `net/mint.rs` tests in
`pod-relay-core` `ssh/keys/net.rs`, and podssh's `net/tests.rs` with its
vectors of OpenSSH in `pod-identity` `net/tests.rs`. Run on the test
machine: `cargo test --all-features` of the three crates passes, with
clippy and `cargo doc` clean. Left: the owner's writes and a node's
wants stay podssh's (call C1926).

# T-3856: `pod-derp`: a client makes the DERP key of a member from its Ed25519 public key, or the join request carries the ticket (PodUtils/podssh#409, ask 2)

**Source:** PodUtils/podssh#409 (COORD-172 of podssh, ask 2; PodUtils/podssh@T-1188; author COLLABORATOR)
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`podssh ssh NAME` finds no DERP road to a member of the net whose entry has no `--derp-ticket`. A `Ticket` (`crates/pod-derp/src/ticket.rs`) is the node's key, its DERP key and a server. `Secret::of_node` (`key.rs`) makes the DERP key by HKDF of the secret seed of the identity, so a client that has only the member's public key in the signed net document cannot compute it. podssh prints one line on the node for the owner (`podssh net add NAME KEY --derp-ticket TICKET`). The bar of one command on the node needs one of two things: a DERP key that a client computes from the node's Ed25519 public key (for example the Ed25519 to X25519 map of `crypto_sign_ed25519_pk_to_curve25519`), so that a client tries the default DERP servers for a member with no ticket; or the node's DERP key (or whole ticket) in the signed join request that the owner's `net add` takes. podcrates decides which, and when. podssh takes it at the next tag.

## Premise

- Read: the ask; `Secret::of_node` in `crates/pod-derp/src/key.rs` (HKDF of the seed).
- Not read: how the node publishes its DERP public key today; whether the X25519 map keeps the key unlinked from the signing key in the way the node needs.

## Approach

1. Decide with the code in hand: the map from the Ed25519 public key (no change of the join request) or the ticket in the join request. Recommendation: the ticket (DERP public key) in the signed join request. The Ed25519 to X25519 map would tie the DERP key to the signing key, which the HKDF key of `Secret::of_node` avoids on purpose, and it needs no change of the ticket format only for default servers. Write the call in `docs/decisions.md`.
2. Implement it in `pod-derp` (and `pod-identity` or the net document if the join request carries the ticket).
3. Tests: a client with only the public key reaches a node through a stand-in DERP server; a vector of the derived key.
4. A hand-off line to podssh (PodUtils/podssh#409) with the API.

## Prove

```sh
cargo test -p pod-derp --all-features
```

## Done

2026-12-10, commit a57be7b1 (call C2417). The DERP key of a node is the
X25519 form of its Ed25519 key, so the join request does not change.
`pod_derp::Key::of_member(&PublicKey) -> Option<Key>` computes it from the
member's key alone (`None` for a weak key), and `Secret::of_node` gives the
same key on the node (`pod_identity::Identity::x25519_secret`,
`PublicKey::x25519`). `pod_derp::server::keys::parse_keys` takes a
member's `ssh-ed25519 BASE64 [comment]` line. The wire of DERP does not
change. Proof: `crates/pod-identity/tests/vector.rs` and
`crates/pod-derp/src/key.rs` (OpenSSL's X25519 of made-up seeds),
`crates/pod-derp/tests/derp_server.rs::a_client_with_only_a_member_s_ed25519_key_reaches_its_node_and_a_stranger_node_is_refused`,
`crates/pod-derp/src/server/keys_tests.rs::a_member_s_ed25519_line_admits_the_derp_key_of_its_node_alone`,
and the plant `derp-member-key-raw`. The hand-off lines for podssh and
podnet are in `docs/HANDOFF.md`.

A security review (call C2418) found one defect: a ticket of the old key
reached no node and gave only `NOT_HERE`. A ticket is now of version 2, and
`Ticket::parse` refuses version 1 and a DERP key that is not
`Key::of_member` of the node key, with "print the ticket again on the
node". Proof:
`crates/pod-derp/src/ticket.rs::a_ticket_from_before_the_x25519_key_or_with_another_derp_key_says_to_print_it_again`, and the plant `derp-ticket-key-unchecked`.
C2418 records the accepted risks: one scalar for Ed25519 and the DH of
DERP's handshake (ePrint 2021/509), the DERP key that an operator links to
a known Ed25519 key, P and -P on one DERP key, and the stack copies of the
scalar.

# T-3630: one rule of the name of a net's member and of a deployment: `pod_relay::pool::signed::check_name` and `pod_identity::net::check_name`

**Source:** T-3586 (a finding of `codegraph.py new`: the rule of a name in two crates).
**Category:** chore
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_relay::pool::signed::check_name` (the name of a deployment of
`--deployment`) says that it names a deployment "as a member of the net is
named", and `pod_identity::net::check_name` holds the same rule with the
cause of each refusal. A change of one copy does not change the other, and
no test compares them.

## Premise

- Read: `crates/pod-relay/src/pool/signed.rs` (`check_name`),
  `crates/pod-identity/src/net.rs` (`check_name`, feature `net`).
- Not read: podssh's words of a refusal of `--deployment`, which a test of
  podssh may hold.

## Approach

1. `pod_identity` holds the rule with no feature (`pod_identity::name`), and
   `pod_identity::net` and `pod_relay::pool::signed` call it.
2. The words of a refusal of a deployment's name keep podssh's form, with
   the cause of the rule.

## Prove

```sh
cargo test -p pod-identity --all-features
cargo test -p pod-relay --all-features pool
```

## Done

2026-12-08, commit ef4bab411. `pod_identity::name` holds the rule (`check_name`,
`NAME_MOST`) with no feature. `pod_identity::net` re-exports it, and
`pod_relay::pool::signed::check_name` re-exports it. A refusal of a
deployment's name now says its cause. Proof:
`crates/pod-relay/src/pool/signed_tests.rs::a_deployment_s_name_follows_the_rule_of_a_net_s_member`
and `crates/pod-identity/src/net/tests.rs::names_have_no_dot_and_each_refusal_says_its_cause`.

# T-3693: `podrelay serve`: a cover page at `/` by default, with no word that names a protocol (PodUtils/podssh#406, ask 3, part 1)

**Source:** PodUtils/podssh#406 (COORD-170, ask 3; GitHub #400 and its comment); T-3368 (the sixth Correction).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`podrelay serve --cover DIR` serves a static site at `/` (T-3368), but only
when the operator gives it. Without `--cover`, `GET /` of the relay
answers the markdown page of the protocol, and `--cover-server`,
`--control-socket`, `--cover-script` and the issuer flags are usage errors.
The default deployment must answer `GET /` with a static site, a plain
`Server` header and no word that names a protocol, and a client with a
token must still reach the roads.

## Premise

- Read: `crates/pod-relay-serve/src/bin/podrelay/cover.rs`: `check`
  returns a usage error for each cover flag when `flags.cover` is `None`;
  a cover needs `--control-socket`, which serves the documents and the
  probes that the cover takes off the public listener.
- Read: `crates/pod-relay-serve/src/ssh/cover.rs` (`Cover`) and
  `pod_cover::{Site, Sites}`: a `Site` is read from a tree. No crate holds
  a built-in neutral site, so a default needs one in the binary.
- Read: T-3368's sixth Correction: `--cover`, `--cover-server`,
  `--cover-script`, `--cover-issuer-key`, `--cover-issuer-public` exist and
  are tested (`relay_serve_cover.rs`, `relay_serve_cover_credential.rs`).
- Not read: where the documents (`/llms.txt`, the contract documents) go
  when the cover is on by default and no control socket is set.

## Approach

1. A built-in neutral site in `pod-cover` (a small static tree, compiled
   in, a plain 404): no word of a protocol, of a relay, of SSH or of a
   tunnel in its text, its names or its headers.
2. `podrelay serve` with no `--cover` serves that site at `/` on the
   public listener; the documents and probes go to the control socket
   when it is set, else they stay off the public listener. A flag
   `--no-cover` returns the old page, for a deployment that wants it.
3. `Server` header: the value of `--cover-server`, else a neutral
   default (the name of a common static server is not copied; the
   built-in value is one plain word).
4. A test that `GET /` answers the site with no protocol word (a table of
   forbidden words over the body and headers), and that a client with a
   token still opens `/connect/` and the other roads.

## Prove

```sh
cargo test -p pod-relay-serve --all-features cover
```

- `GET /` with no flag answers the built-in site; the body and headers
  hold none of the words of the table.
- A token client reaches each road of the ssh contract with the cover
  on by default.

## Done

2026-12-09, commits `19c18198` (the default cover), `d85a9320` (the manual, the README, the design row, call C2000 and the plant of the built-in site), `1e75326c` and `18d7d0ed` (the test and clippy), merged from `wip/w-coverdef`. `podrelay serve` with the ssh road alone, no `--sshd` and no DERP or iroh road serves `pod_cover::Site::neutral()` at `/` for each `--name`, with the `Server` of `--cover-server`, else `web`; `--no-cover` gives the page of the roads; `--control-socket` is optional (call C2000). Tests: `crates/pod-relay-serve/tests/ssh_cover_default.rs::the_default_daemon_answers_a_site_with_no_protocol_word`, `::the_documents_stay_off_the_public_listener` and `::a_client_with_a_token_still_reaches_the_roads`. They passed in the full check of `scripts/agent/check.sh` (EXIT 0) on the test machine at tree `b90a3aef`, branch `rel092`. The answers of the open mint under the cover are T-3712.

# T-3712: Under a cover the open mint answers a GET and an empty POST in its own words, with no `Server` header

**Source:** found in T-3693.
**Category:** defect
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

Under the cover, `GET /v1/mint` answers `405` with a body "the mint takes a
POST" and an `Allow` header, and a `POST /v1/mint` with no body answers
`400` with its own text. Neither has the `Server` header of the site. A
prober that sends `GET /v1/mint` sees an answer that the site does not
give for another path. With the cover on by default (T-3693), this is the
one answer of the public listener that is not the site's.

## Premise

- Read: `crates/pod-relay-serve/src/covered.rs`, `gate`: the `Id::Mint`
  arms build `refusal(405, ...)` and `refusal(400, ...)`.
- Read: `crates/pod-relay-serve/tests/ssh_cover.rs`,
  `the_mint_is_a_post_with_a_body_alone`, asserts both answers.
- Not read: whether a client of podssh depends on the `405` or the `400`.

## Approach

1. Give the two answers the `Server` value of the cover, from
   `Cover::server`, and keep their status and body, or answer the site's
   own 404 for a GET and its 405 for a POST with no body.
2. Change `the_mint_is_a_post_with_a_body_alone` to match, and remove the
   exception in `ssh_cover_default.rs` for the routes of `Reach::Open`.

## Prove

```sh
cargo test -p pod-relay-serve --all-features --test ssh_cover_default
```

- Each path of the table, the mint too, answers with the `Server` of the
  cover.

# T-3694: The relay deployment: a neutral hostname, and the current names kept as aliases (PodUtils/podssh#406, ask 3, part 2)

**Source:** PodUtils/podssh#406 (COORD-170, ask 3; GitHub #400 and its comment; the ruling "Relays"); GitHub #367.
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** blocked

## Problem

The default relay has `ssh` in its name (`tcp.ssh.relay.ajam.dev` and the
regional names that `pod-services` holds as data), so a prober that reads
a hostname sees a protocol. The deployment must get a neutral hostname
and keep the current names as aliases, so a client that uses them works.

## Premise

- Read: `docs/decisions.md`, the ruling "Services: the own relay"
  (2026-11-05): the defaults of the owner's relay, the host and the
  SEED of the regional hosts, are data of `pod-services`.
- Read: `crates/pod-services/services/` holds that data; no entry names a
  second host. `podrelay serve --name` takes several names for one
  listener and one certificate (T-3105), so aliases need no new code.
- The new hostname, its DNS and its certificate belong to the operator
  of the deployment. This tree cannot choose them.
- Not read: the records of DNS and the CDN of the deployment.

## Approach

1. The owner answers Q28 (`TODO/PROGRESS.md`): the neutral hostname and
   the regional pattern.
2. `pod-services` gets the new host first in the list, the current names
   after it as aliases with a note why they stay; the order of
   `middleware` keeps both.
3. The deployment scripts and the documents give the aliases to `--name`
   so one certificate covers all of them (T-3105).
4. A test in `pod-services` that the data holds the new host and each
   old name, and that no new host holds a protocol word.

## Prove

```sh
cargo test -p pod-services --all-features
```

- The data test above passes.
- After the deployment: `GET /` at the new name answers the cover of
  T-3693, and a client with a token reaches the roads by the new name and
  by an old name.

## Blocker

Q28 (`TODO/PROGRESS.md`) and the call in `docs/decisions.md`: the owner
or the operator chooses the neutral hostname and its DNS. Recommendation:
the name has the form `HOST.relay.ajam.dev` with no protocol word, with
the old names as aliases for one release.

# T-3695: `pod-relay`: `Figures` gives the client leg and the target leg, timed to the first byte of the target round by round (PodUtils/podssh#406, ask 4, part 1)

**Source:** PodUtils/podssh#406 (COORD-170, ask 4; GitHub #401).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The target leg dominates a session (about 2.8 times between the best and
the worst host of a pool of relays), and a rank cannot see it. Each probe
of `rank_auto` names its target with `?dial=lazy` and sends no byte, so it
measures the client leg only; the total (a session that dials the target)
is not measured, and `Figures` has no field for it.

## Premise

- Read: `crates/pod-relay/src/rank.rs`: `Figures { host, tries, opened,
  open_p50_ms, open_p95_ms, ping_p50_ms, why }`; `Probe { open_ms,
  ping_ms, why }`. `open_ms` is the time to open the session, the token's
  time left out.
- Read: `crates/pod-relay/src/rank_auto.rs`: `LAZY = "?dial=lazy"`; the
  probe sends no byte, so the relay dials no target.
- Read: a rank orders hosts by `open_p50_ms` with the ties `TIE_MS` and
  `TIE_SHARE`.
- Not read: whether a probe that dials the target costs the target a
  connection that its owner sees (the plan must keep the number of such
  probes small).
- Read: podssh's correction of ask 4 (PodUtils/podssh#406, 2026-12-09
  12:15 UTC): the target leg is not the difference of two upgrades. Some
  relays answer the upgrade before their dial of the target ends, and a
  second connection to one host is 60 to 200 ms faster on a warm path.
  Time the first byte of the target, and compare only what follows the
  TLS of each session, round by round: the target leg is the median of
  (first byte - connect and TLS - the upgrade of the lazy session); the
  client leg is the median of (connect and TLS + the upgrade of the lazy
  session). podssh does this in `PodUtils/podssh:crates/podssh-cli/src/relay_rank_legs.rs`
  (`two`). Approach steps 1 and 2 follow this method, not the difference
  of the two totals.

## Approach

1. `Figures` gets `client_p50_ms` (the lazy open, the figure that
   `open_p50_ms` holds today) and `total_p50_ms` (an open that sends a
   first byte, so the relay dials the target), and a method
   `target_leg_ms()` that is the difference, `None` when either is
   missing. Keep the schema number and bump `SCHEMA`.
2. `Probe` gets the total; the probes of `rank_auto` take one total
   probe for a host in a rank that the user asked for, within `MOST` and
   `GAP`.
3. The order of a rank can use the total when the target leg is known
   (`rank.hosts` order), and says which figure it used.

## Prove

```sh
cargo test -p pod-relay --all-features rank
```

- A test where the client leg and the target leg disagree in order: host
  A is first by client leg, host B is first by total, and `target_leg_ms`
  is the difference.
- A test that a probe with no total leaves `target_leg_ms` as `None`.

## Done

2026-12-09, commit: the one of this entry on `w-figures`, then the
correction on `ranktarget` (call C2211, which replaces the difference of
C1995). `Probe` has `round` (`Round { pre_ms, first_ms, up_ms }`: of a
session to the target, its connect and TLS and its first byte of the
target; of a lazy session beside it, its upgrade); `Figures` has
`client_leg_ms` (median of `pre_ms + up_ms`) and `target_leg_ms` (median
of `first_ms - pre_ms - up_ms`, never below 0), as podssh's
`relay_rank_legs::two`; `rank::legs` gives the two; `open_p50_ms` stays the
lazy open. `rank::{Basis, basis, before_by}` and `Entry::basis` name the
figure of the order: `Basis::Legs` (the two legs together) when each host
that opened has them, else `Basis::Client`. `rank_auto::{legs_due,
with_round}` give one round to each host that opened, `TARGET_PROBES`
(`MOST`) for each run, so that an entry reaches `Basis::Legs` in the run
that made it; `with_probe` keeps the legs of a host. Tests:
`crates/pod-relay/src/rank_tests.rs::the_client_leg_and_the_target_leg_disagree_in_order`,
`::the_target_leg_is_the_first_byte_less_the_tls_and_the_lazy_upgrade`,
`::a_probe_with_no_round_leaves_the_target_leg_unknown`,
`crates/pod-relay/src/rank_auto_tests.rs::each_host_that_opened_gets_one_round_of_the_legs_and_the_order_follows_the_legs`,
`::a_failed_round_is_not_repeated_and_a_run_asks_for_no_more_than_the_bound`
and `::a_new_probe_of_a_host_keeps_its_legs`; the plants
`relay-rank-order-ignores-the-legs` and
`relay-rank-target-leg-keeps-the-tls`. The full check on the test machine
(`sh scripts/agent/check.sh` at tree `8f4a2c44`): each step passed, and
each test passed but three tests of `pod-enter` `tests/userns` that fail on
that machine with no change of `pod-enter` (T-3552); EXIT 1.

# T-3696: `pod-relay`: a rank for each (host, target), with a short TTL and a bounded number of targets (PodUtils/podssh#406, ask 4, part 2)

**Source:** PodUtils/podssh#406 (COORD-170, ask 4; GitHub #401).
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

`rank::Rank` holds one `target` (`HOST:PORT`) for all its hosts, and
`HOLDS` is 24 hours. A session to another target uses the order that was
made for the first one, though the target leg dominates the session. The
rank must keep figures for each (host, target), hold for hours and not a
day, and stay bounded in the number of targets.

## Premise

- Read: `crates/pod-relay/src/rank.rs`: `Rank { schema, made_ms, egress,
  target, rounds, named, hosts, samples, source, partial, background_ms }`;
  `Rank::holds(now_ms, egress)` tests the schema, the egress and the age
  against `HOLDS` (24 h). The file is `relay-rank.json` of the cache.
- Read: `rank_auto.rs`: the plan is a day's rank for each egress, with
  `MOST` (8) hosts; the target of the probes is `Run::target`.
- Read: T-3695 adds the legs to `Figures`; this entry keys what T-3695
  measures.
- Not read: the way the binary of podssh picks a target for the rank
  call today; it keeps working with one target.

## Approach

1. `Rank` keeps `by_target: BTreeMap<String, Entry>` where `Entry` holds
   the `hosts` and `made_ms` of one target; the number of targets is
   bounded by a constant (`MOST_TARGETS`, with the oldest dropped), and
   `SCHEMA` goes up.
2. The TTL of an entry is a constant of hours (`HOLDS` becomes a few
   hours; the value is a call recorded in `docs/decisions.md`).
3. A session reads `Rank::for_target(target, now_ms, egress)`: the entry
   of its own target, else the order of the last rank with a flag
   `Order::Other` so the caller can say so in its output.
4. `rank_auto` makes the probes for the target of the session and adds
   to that entry; `samples` stay by host.

## Prove

```sh
cargo test -p pod-relay --all-features rank
```

- A test where two targets get two orders from one cache file.
- A test that an entry older than the TTL does not hold and the next
  entry does, and that the number of targets stays at the bound.
- A test that a session with no entry for its target reads the order of
  the last rank and the result says so.

## Done

2026-12-09, commit: the wip of `w-ranktarget` and the one of this entry on
`ranktarget` (call C2210). `rank::Rank { schema, egress, by_target,
samples, background_ms }` keeps an `Entry` for each `HOST:PORT`; `SCHEMA`
is 3; `HOLDS` is 4 hours and `SAMPLE_HOLDS` 24 hours; `MOST_TARGETS` is 8
and `Rank::put` drops the entries past `HOLDS`, then the oldest.
`Rank::for_target` gives `(Order::Own, entry)` or the newest entry that
holds as `Order::Other`; `rank_list::placed_now(ctx, list, target)` and
`order_now(ctx, primary, target)` take the target, and `open.rs` gives the
note `Order::Other.word()`. `rank_auto::plan` and `with_probe` work on the
entry of `Run::target`. Tests:
`crates/pod-relay/src/rank_tests.rs::a_session_with_an_unknown_target_falls_back_to_the_last_rank_and_says_so`,
`::the_figures_of_a_target_hold_for_hours_for_its_egress`,
`::the_client_leg_and_the_target_leg_disagree_in_order`,
`crates/pod-relay/src/rank_auto_tests.rs::two_targets_get_two_orders`,
`::the_bound_drops_the_oldest_target`, `::the_ttl_ends_the_figures_of_a_target`,
`crates/pod-relay/src/rank_list_tests.rs::a_session_to_another_target_takes_the_order_of_the_last_rank_and_says_so`;
the plants `relay-rank-target-own-entry-ignored` and
`relay-rank-targets-unbounded`. The full check on the test machine
(`sh scripts/agent/check.sh` at tree `8f4a2c44`): each step passed, and
each test passed but three tests of `pod-enter` `tests/userns` that fail on
that machine with no change of `pod-enter` (T-3552); EXIT 1.

# T-4150: `pod-derp`: `Dialer::link` takes one bound for the whole attempt across its servers (PodUtils/podssh#420, ask 1)

**Source:** PodUtils/podssh#420 (COORD-182 of podssh, ask 1; author COLLABORATOR)
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A node of the DERP road that is offline made `podssh ssh derp:TICKET` wait 110 s with no line. `Dialer::link` (`crates/pod-derp/src/client.rs`, the loop over `self.servers`) gives each server `link::OPEN_LIMIT` (6 s, `crates/pod-derp/src/link.rs:36`), then tries the next server: the ticket's server, the rest of the tailcat fleet, then Tailscale's main fleet. Nothing ends the attempt sooner, and no event says that a server was missed. podssh bounds the first link at 15 s in `PodUtils/podssh:crates/podssh-cli/src/ssh/derp_wait.rs` (`FIRST_ANSWER`).

Ask 1: `Dialer::link` takes a bound for the whole attempt across its servers (or a setting of the dialer), so that an embedder needs no timer around it, and the crate drops the attempt that runs out cleanly.

## Premise

- Read: `crates/pod-derp/src/client.rs` (`Dialer::link`), `crates/pod-derp/src/link.rs` (`Open`, `step`, `Link::opened`), `crates/pod-derp/src/conn.rs` (`handle`, `Frame::PeerGone`), `crates/pod-derp/src/standin.rs` (`forward`), `crates/pod-core/src/event.rs` (`Event` is a struct with a `kind`, so a new kind is no breaking change).
- Measured by the source: the sum of the limits is 6 s for each server of the list.
- `Dialer` has private fields only, so a new field is no breaking change.
- The attempt holds the lock of the connection slot, so a timer that drops the future frees the slot; a link that the dropped attempt held is dropped too, and its task sends `RESET`.

## Approach

1. `Dialer::with_bound(Duration) -> Dialer` sets the bound of each `link` (and of each link of `carry`). `Dialer::link_within(Duration)` takes it for one call. No bound stays the default.
2. `link_within` runs the attempt under `tokio::time::timeout`. At the end it returns `Failure` (stage `Relay`, class `Timeout`) with the text "the node did not answer through FIRST or the servers after it in N s: it may be offline", where FIRST is the first server of the attempt.
3. The test of the three silent servers with a bound of 2 s.

## Prove

```sh
cargo test -p pod-derp --all-features --test derp_bound bound
cargo clippy -p pod-derp --all-targets --all-features -- -D warnings
```

## Done

2026-12-09, commit `T-4150: pod-derp: a bound, an event per missed server, NOT_HERE at the home` of branch w-derplink. `Dialer::with_bound` and `Dialer::link_within` in `crates/pod-derp/src/client.rs`; the attempt runs under `tokio::time::timeout` and returns class `Timeout` that names the first server and the bound. Tests `a_bound_ends_the_attempt_across_three_silent_servers` (bound 2 s, three silent servers, ends in under 2.9 s) and `a_bound_of_the_dialer_holds_for_link` in `crates/pod-derp/tests/derp_bound.rs`. `cargo test -p pod-derp --all-features`: passed.

# T-4151: `pod-derp`: an `Event` for each server that an attempt of `Dialer::link` missed, with its reason (PodUtils/podssh#420, ask 2)

**Source:** PodUtils/podssh#420 (COORD-182 of podssh, ask 2; author COLLABORATOR)
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A node of the DERP road that is offline made `podssh ssh derp:TICKET` wait 110 s with no line. `Dialer::link` (`crates/pod-derp/src/client.rs`, the loop over `self.servers`) gives each server `link::OPEN_LIMIT` (6 s, `crates/pod-derp/src/link.rs:36`), then tries the next server: the ticket's server, the rest of the tailcat fleet, then Tailscale's main fleet. Nothing ends the attempt sooner, and no event says that a server was missed. podssh bounds the first link at 15 s in `PodUtils/podssh:crates/podssh-cli/src/ssh/derp_wait.rs` (`FIRST_ANSWER`).

Ask 2: an `Event` for each server that the attempt missed (its name and why: no answer in its limit, refused, `NOT_HERE`), so that `-v` names them.

## Premise

- Read: `crates/pod-derp/src/client.rs` (`Dialer::link`), `crates/pod-derp/src/link.rs` (`Open`, `step`, `Link::opened`), `crates/pod-derp/src/conn.rs` (`handle`, `Frame::PeerGone`), `crates/pod-derp/src/standin.rs` (`forward`), `crates/pod-core/src/event.rs` (`Event` is a struct with a `kind`, so a new kind is no breaking change).
- Measured by the source: the sum of the limits is 6 s for each server of the list.
- `Dialer` has private fields only, so a new field is no breaking change.

## Approach

1. `client::MISSED` (`derp.missed`) is the kind of the event. Its level is `Info`.
2. `attempt` says one event for each server that it leaves: "DERP server S: the node did not answer in 6 s", "... the node is not connected there (NOT_HERE)", "... no link: WHY" (connect or open refused), and, for the server that a bound cut, "... did not answer when the bound of N s ended".
3. The reason is typed inside the crate (`link::Miss`, set by the link's task for the limit and by the connection for `NOT_HERE`), so the event does not read the text of an error.

## Prove

```sh
cargo test -p pod-derp --all-features --test derp_bound event
cargo test -p pod-derp --all-features --test derp_bound silent
```

## Done

2026-12-09, commit `T-4150: pod-derp: a bound, an event per missed server, NOT_HERE at the home` of branch w-derplink. `client::MISSED` and one `Event` for each missed server, with the reason typed by `link::Miss`. Tests `each_server_that_the_attempt_missed_is_an_event_with_its_reason` (refused, `NOT_HERE`) and `a_server_that_is_silent_for_its_limit_is_an_event_with_the_limit` in `crates/pod-derp/tests/derp_bound.rs`. `cargo test -p pod-derp --all-features`: passed.

# T-4152: `pod-derp`: a `NOT_HERE` from the ticket's own server ends the attempt of `Dialer::link` at once (PodUtils/podssh#420, ask 3)

**Source:** PodUtils/podssh#420 (COORD-182 of podssh, ask 3; author COLLABORATOR)
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A node of the DERP road that is offline made `podssh ssh derp:TICKET` wait 110 s with no line. `Dialer::link` (`crates/pod-derp/src/client.rs`, the loop over `self.servers`) gives each server `link::OPEN_LIMIT` (6 s, `crates/pod-derp/src/link.rs:36`), then tries the next server: the ticket's server, the rest of the tailcat fleet, then Tailscale's main fleet. Nothing ends the attempt sooner, and no event says that a server was missed. podssh bounds the first link at 15 s in `PodUtils/podssh:crates/podssh-cli/src/ssh/derp_wait.rs` (`FIRST_ANSWER`).

Ask 3: a `NOT_HERE` (the peer is not connected) from the ticket's own server ends the attempt at that server at once, with its own error: the node's home says it is not there, and the other servers cannot reach it either.

## Premise

- Read: `crates/pod-derp/src/client.rs` (`Dialer::link`), `crates/pod-derp/src/link.rs` (`Open`, `step`, `Link::opened`), `crates/pod-derp/src/conn.rs` (`handle`, `Frame::PeerGone`), `crates/pod-derp/src/standin.rs` (`forward`), `crates/pod-core/src/event.rs` (`Event` is a struct with a `kind`, so a new kind is no breaking change).
- Measured by the source: the sum of the limits is 6 s for each server of the list.
- `Dialer` has private fields only, so a new field is no breaking change.
- `Conn::handle` read `PEER_GONE` with `NOT_HERE` and failed the link with the text of a server that does not know the far end; the loop took that as a miss and went on to the next server. A node that roamed while its home still answers is ended too: a node roams only when its home goes away, and a home that is up and says `NOT_HERE` is the answer that podssh asked for.

## Approach

1. `Dialer` keeps the ticket's server as `home`.
2. The attempt ends at the home when its link failed with `Miss::NotHere`: `Failure` (stage `Relay`, class `NotFound`) with the text "the node is not connected to its DERP server S (NOT_HERE): it is offline, and the other servers cannot reach it". The class tells the case from a silent fleet (`Unavailable`, `Timeout`).
3. A `NOT_HERE` of another server is a miss, and the attempt goes on.

## Prove

```sh
cargo test -p pod-derp --all-features --test derp_bound not_here
```

## Done

2026-12-09, commit `T-4150: pod-derp: a bound, an event per missed server, NOT_HERE at the home` of branch w-derplink. The attempt ends at the ticket's server on `Miss::NotHere` with class `NotFound`. Test `not_here_of_the_home_ends_the_attempt_at_once` (no other server is dialed; ends in under 2 s). `cargo test -p pod-derp --all-features`: passed.

# T-4153: `pod-derp`: the stand-in server answers a packet to a key that is not connected with `PEER_GONE` and `NOT_HERE`, as derper does (PodUtils/podssh#420)

**Source:** PodUtils/podssh#420 (COORD-182 of podssh; tests of T-4150 to T-4152)
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The stand-in (`crates/pod-derp/src/standin.rs`, `forward`) dropped a packet to a key that is not connected and said nothing. Derper sends `PEER_GONE` with the reason `NOT_HERE` to the sender. The tests of T-4152 need that frame.

## Premise

- Read: `StandIn::forward`; `frame::gone::NOT_HERE`. Derper's behaviour is from `crates/pod-derp/src/frame.rs` and its tests.
- The field is opt in, so the other tests keep their silent stand-in.

## Approach

A public field `StandIn::not_here: AtomicBool` (false by default). When set, `forward` sends the sender a `PEER_GONE` frame with the key and `NOT_HERE`.

## Prove

```sh
cargo test -p pod-derp --all-features --test derp_bound
```

## Done

2026-12-09, commit `T-4150: pod-derp: a bound, an event per missed server, NOT_HERE at the home` of branch w-derplink. `StandIn::not_here` in `crates/pod-derp/src/standin.rs`; used by the tests of T-4151 and T-4152. `cargo test -p pod-derp --all-features`: passed.

# T-3673: `podrelay`: Go's DERP client (tailscaled, derpprobe) against a TLS listener that offers `h2`

**Source:** T-3346 (its Premise: "not measured: whether derper's clients and iroh's clients dial HTTP/2").
**Category:** measurement
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`podrelay serve` offers `h2` before `http/1.1` by ALPN (call C1975). The
DERP client of `pod-derp` and the client of iroh-relay 1.6 pass against
such a listener (`crates/pod-relay-serve/tests/daemon.rs`). No test runs
Go's DERP client against it: a client that offers `h2` and then sends
DERP's upgrade of HTTP/1.1 would fail at each middleware.

## Premise

- Read: tailscale's `derp/derphttp/derphttp_client.go` (the TLS
  configuration of the dial and its `NextProtos`), `cmd/derpprobe`.
- Read: `crates/pod-relay-serve/src/conn.rs` (the ALPN `h2` goes to
  `http2::serve`), the labs of `pod-lab` (T-692) that run tailscaled.

## Approach

1. A lab of `pod-lab` runs `podrelay serve` with its DERP road and the
   ALPN of the release, and tailscaled and derpprobe with a DERP map of it.
2. Two nodes reach each other through the DERP road, and derpprobe reports
   the region good. The same with `--no-http2`, for a comparison.

## Prove

```sh
cargo test -p pod-relay-serve --all-features --test daemon
```

and the lab's run of the DERP road with Go's client.

# T-3674: `pod-relay`: the upgrade that carries a cover's credential (podssh-ws `connect_with_cover`)

**Source:** T-3368 (the seventh Correction; call C1976).
**Category:** feature
**Milestone:** M4
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_relay::cover::request_and_verify` gets a verified credential on an
authenticated TLS connection to a covered relay. podssh's client then
sends the upgrade on that same connection with the credential in
`X-Cover-Credential` (podssh-ws `client.rs`, `connect_with_cover`). No
function of `pod-relay` or `pod-ws` sends that upgrade, so a client of
`pod-relay` cannot open a session at a covered relay, and podssh cannot
replace its client with `pod-relay`'s.

## Premise

- Read: podssh-ws `client.rs` at `3d268a64` (`connect_with_cover`,
  `CoverError`), `pod_ws::client::upgrade_carrying` and `Way::open_tls`.
- Read: `crates/pod-relay/src/cover.rs`, `crates/pod-relay/src/open.rs`
  (where a relay of a list is known to be covered).

## Approach

1. `pod_relay::cover::connect`: the TLS of the config, the credential of
   `request_and_verify` for the caller's subject key, a check that its
   subject key is the one asked for, and the upgrade on the same
   connection with the credential after the caller's headers.
2. A `RelaySession` of the relay's limits, as podssh-ws returns it.

## Prove

```sh
cargo test -p pod-relay-serve --all-features --test ssh_cover_credential
```

## Done

2026-12-09, commit: see `git log --grep T-3674`. `pod_relay::cover::connect`
gets the credential of the caller's subject key on the TLS connection of
`WsClientConfig`, refuses a credential of another key
(`pod_cover::delegate::for_subject`), and sends the upgrade with
`X-Cover-Credential` on the same connection; `config.timeout` bounds the
credential and the upgrade each; `CoverError` keeps the connection and
the credential apart (call C2190). Proof:
`crates/pod-relay-serve/tests/ssh_cover_credential.rs::connect_opens_a_session_with_the_credential_of_its_own_key`
(the SSH banner of the target through the session; a wrong token is
`CoverError::Credential(Refused { status: 404 })`) and
`crates/pod-cover/src/delegate_tests.rs::a_credential_of_another_subject_key_is_refused`.

# T-4490: `podrelay`: the tests of `mint` use unix permissions with no gate, and the check of Windows fails

**Source:** the job `check-os (windows-2025)` of the `ci` run of `main` at `757b3b15` (2026-12-10)
**Category:** defect
**Milestone:** M4
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`crates/pod-relay-serve/src/bin/podrelay/token.rs` (T-3345) has a test
module that uses `std::os::unix::fs::PermissionsExt` with no gate.
`cargo check --workspace --all-targets` fails on Windows with
`cannot find unix in os` and `no associated function from_mode`.

## Premise

- The tests set the mode of a secret file; the refusal of a file that
  others can read is a rule of a unix host alone.

## Approach

The test module of `token.rs` is `cfg(all(test, unix))`.

## Prove

```sh
cargo check --workspace --all-targets --all-features --target x86_64-pc-windows-msvc
```

## Done

2026-12-10. The test module of `token.rs` is `cfg(all(test, unix))`; its
tests (`a_secret_file_that_others_can_read_is_refused_and_not_shown` and the
others) run on each unix host. The job `check-os` of `ci` on Windows proves
the build on the next push.

# T-4517: `pod-ts`: a node on a private tailnet with a long path and loss: its DERP map, WebSocket for each region, the queue and the path choice (GitHub #339)

**Source:** GitHub #339.
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** L
**Status:** open

## Problem

The issue gives what a node in the process (T-039) needs on a private tailnet. The client is behind a hard NAT, has an
RTT of 280 ms and loses packets. The node of podssh has none of the parts below.

1. The DERP map of the control server, with its private regions (`derper --verify-clients`). The node never sends the
   traffic of a private tailnet to the public relays. The types hold this separation: a node whose control server is not
   the Headscale of the public relays cannot choose the mode for the public relays.
2. WebSocket for each DERP region, from the map or from a local list, not for all regions. The other regions use TCP with
   `Upgrade: DERP`. A sent WebSocket message has at most 16 KiB. The receive side has no limit, or at least 64 KiB.
3. The DERP connection over WebSocket stays across a rebind: the node pings it and does not close it.
4. A deeper DERP queue of the client, with a bound in bytes and in time: about one RTT, and at least 256 packets. A packet
   leaves the queue by its age. Counters give the queued and the dropped packets.
5. A path choice that knows the loss. When the disco pings on the direct path lose more than 0.3 to 0.5 % in about 30 s,
   the node prefers DERP. It probes the direct path again. A hysteresis prevents fast changes. The status gives the choice and the loss.
6. More than one DERP connection for each region, or more than one stream below one carrier, for a relay with a limit for
   each connection.
7. Explicit buffers and congestion control of the netstack, with measurements at 60, 150 and 280 ms. The report has the
   second run of PodUtils/podssh@T-1150.
8. A JSON status for each peer: the path (direct, DERP or peer relay), the RTT, the loss and the bytes in each direction.

## Premise

- Read: GitHub #339. Its numbers are the measurements of its author on 2026-12-10. This repository did not repeat them:

| Path | Result |
| --- | --- |
| Direct, to a host with a good place | 80 to 300 Mbit/s |
| DERP, one stream | 4 to 11 Mbit/s |
| `tailscaled` 1.106.4 at 280 ms, a DERP queue of 32 packets | 1.3 to 2.3 Mbit/s |
| The same path, a queue of 256 packets | 26 to 38 Mbit/s |
| Direct with 0.5 % loss, against a relay | 1.5 against 14 Mbit/s |
| The DERP of Tailscale, for each client and direction | about 22.8 Mbit/s |
| The relay of the project behind Cloudflare, no loss | 22 to 30 Mbit/s |
| The same relay at 0.5 % loss (the DERP of Tailscale: 1.0 and 1.3) | 9.8 and 13.1 Mbit/s |

- `tailscaled` closes the WebSocket DERP connection on each rebind when UDP is blocked (tailscale/tailscale#22589).
- T-4510 has the bound of a WebSocket message of the server. T-4511 has its queue. T-4512 has the client of the
  LocalAPI that asks for the same status.

## Approach

1. Do asks 1 to 3 with the import of T-039. A stand-in DNS records each lookup of the test.
2. Then do asks 4, 5 and 8. Measure asks 6 and 7 before the code.
3. Measure on the profiles of the issue: 135 ms in each direction, and 0, 0.5 and 2 % loss on one side.

## Prove

```sh
cargo test -p pod-ts --all-features
```

The measurements must show:

- Through a private `derper` over WebSocket, one stream has at least 20 Mbit/s with no loss, and at least 8 Mbit/s at 0.5 %.
- In a run of 15 s with UDP blocked, the node does not dial DERP again.
- A node on a private tailnet dials no public relay.
- A direct path with 0.5 % loss moves to DERP in 30 s. It moves back when the loss stops.

## Start condition

T-039 is done.

# T-4529: `podrelay`: nets that the relay does not know before: a signed list for each owner's key, legs by key between its members, and pairs that survive a restart

**Source:** the owner's need: about 30 machines, containers with outgoing HTTPS alone, are made and thrown away each day, and reach each other with podssh's net while the owner's PC is off. The session of podssh gave the split into an index and a body.
**Category:** feature
**Milestone:** M4
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

`POST /v1/leg/KEY` serves the one net whose file `--mint net` names. A public relay cannot serve many nets that it does not know. The pairs of `podrelay` are in memory, so a restart ends each pair and each node.

1. The relay keeps one signed list for each owner's key. It takes a list only with the owner's signature and a higher serial, gives it to the members of that list, and draws legs by key between them.
2. A new list that lacks a key ends the open legs and the pairs of that key at once.
3. The serial survives a restart and a deletion.
4. The pairs survive a restart (T-2048).
5. A flood of new owners cannot push out or lock out the owners that are there.

## Premise

- Read: `crates/pod-relay-serve/src/ssh/leg.rs`, `crates/pod-relay-core/src/ssh/keys.rs`, `crates/pod-relay-core/src/ssh/pairs.rs`, and `PodUtils/podssh:docs/mesh.md`.
- `Road` of `crates/pod-relay-serve/src/route.rs` had no row for `/v1/leg/`: the daemon answered `404` there. The tests of the leg call the road with no daemon, so they did not see it.
- A public key is public. A relay that draws a leg by the node's key alone gives the owner of any list a leg to the machine of a stranger whose key it wrote there.

## Approach

1. The contract, `docs/relay-nets.md`, with the vectors `crates/pod-relay-core/vectors/net-index.json`. `scripts/net-index-vectors.py` writes and checks them from the page alone.
2. The sans-IO core in `pod-relay-core`, which builds for wasm32.
3. `podrelay serve --state DIR` keeps the pairs. `--nets WHOM` serves the nets; it is off by default.
4. The client in `pod-relay`: put, get with a known serial, pair and leg by key.
5. A test for each rule of the page. Plants for the end of the legs of a removed member and for the serial after a deletion.

What is written (call C2433):

- The page, the vectors (66 puts, 7 proofs, 14 asks) and their script. `ssh-keygen -Y verify` and WebCrypto agree with the signatures.
- `crates/pod-relay-core/src/ssh/nets.rs` with its modules, `crates/pod-relay-core/src/ssh/proof.rs`, and `crates/pod-relay-core/src/ssh/pairs/nets.rs`.
- `crates/pod-relay-serve/src/ssh/nets.rs`, `crates/pod-relay-serve/src/ssh/state.rs`, and the flags `--state`, `--nets` and `--nets-lists` of `podrelay serve`.
- `crates/pod-relay/src/pair/nets.rs`: `put`, and `Member` with `get`, `pair` and `leg`.
- `route.rs` sends `/v1/leg/` and `/v1/net/` to the ssh road.

What is open:

- The compile and the tests of the repairs of the review: the names of a proof, the serial bound, the files of one net, the owners of `--nets`, the clock of the floors, the end of a deletion, the codes, and the `open` of a leg.
- The wasm check (the budget of `scripts/wasm-class.txt`).
- The use by podssh, and the relay in JavaScript.
- An index of a net whose document is near its bound of 60 KiB has room for about 50 members.
- The rates of new owners are in memory: a restart begins them again. The bound of the records holds across a restart.
- A put, a pair and a new end of a pair each sync a file. The time of many of them at once is not measured.

### Release notes

- `podrelay`: the mint for keys (`--mint keys:...`, `net`, `net,keys:...`) takes a proof only for a name of `--name`. A client that dials `podrelay` by its IP address, or by a name that is no `--name`, gets `403` at `/v1/mint`, `/v1/pair` and `/v1/leg/KEY`. Give each name that a client dials with `--name`, or let the client dial one of them. The line of the daemon has the name that the client dialed and the names of the relay. The reason: a hostile relay could use the proof that a client made for it at another relay.
- `podrelay serve --state DIR` keeps the pairs across a restart, and `--nets WHOM` serves the nets of `docs/relay-nets.md`. Both are off by default.
- `pod-relay`: `pair::nets` has the client of the nets.
- `podrelay` routes `/v1/leg/KEY`, which had `404` at the daemon.

## Prove

```sh
python3 -I scripts/net-index-vectors.py
cargo test -p pod-relay --all-features --lib nets
cargo test -p pod-relay-core --all-features
cargo test -p pod-relay-serve --all-features --test nets --test nets_state --test nets_client
sh scripts/plant-each.sh net-removed-member-keeps-its-legs net-serial-lost-after-a-deletion \
  net-proof-of-another-relay net-serial-past-its-issue
```

## Done


2026-12-29. Commits `d036c06c0`, `298a237fd`, `3f1f52a71`, `d526c99d6`, `51b053aec` and the commits before them. Tests: `a_leg_needs_both_keys_in_one_list`, `crates/pod-relay-serve/tests/nets.rs`, `crates/pod-relay-serve/tests/nets_state.rs`, `crates/pod-relay-serve/tests/nets_client.rs`. The `ci` run 51953414186 on `94f32ef08` (v0.98.1) passed. The `plants` run 51953414259 caught the plants `net-removed-member-keeps-its-legs`, `net-serial-lost-after-a-deletion`, `net-proof-of-another-relay`, `net-serial-past-its-issue`. This run includes `scripts/net-index-vectors.py` and the `wasm` job.

# T-4649: Return a DERP node to its first home and find it after a move

**Source:** Owner, 2026-12-29.
**Category:** defect
**Milestone:** M4
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A node stays at its replacement server after its first home returns.
A client can spend its whole bound at servers where the node is absent.

## Premise

The owner measured the loss after an outage of about 80 seconds.
The node selects a replacement after three failed connections.
The client stops at a NOT_HERE from the ticket server.

## Approach

Keep the first home. Test its connection before a return. Serve the links
on the old connection until they end. Ask the home first, then one more
server each 350 ms. Cut no slow server. Keep the connection on which the
node answers, and the logins of a search that found nothing.

## Prove

`cargo test -p pod-derp --all-features`

## Done

2026-12-30. The node confirms its return with a pong and keeps the
alternate until the last link ends. A node with no server tries its home
after each four others. The client keeps the last winner, takes a hint
and rotates the rest of the list. A search asks 12 servers at most.
A client of a node that is off logs in once at each fixed server
(`a_client_of_a_node_that_is_off_logs_in_once_at_each_server_of_every_search`).
A node at home costs one login (`a_node_at_home_costs_one_login`).
`a_moved_node_is_found_in_the_bound_at_each_place_of_the_default` covers
the 12 places up to a round trip of 1.5 s.
`one_mib_in_flight_across_promotion` checks the stream at the move.

2027-01-01, commit `cddccba19`. `DerpDoor` shares the loop of `serve_roaming` and tries its first server again. A trial that
fails cuts no link. An idle alternate stays for 30 s after the return. Tests: `derp_return`, `ways_doors`.

# T-4666: `pod-cloudflare`: a quick tunnel refuses a deeper name

**Source:** podnet, the coordinator, 2026-12-31.
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod-cloudflare` refuses deeper names of quick tunnels.

## Premise

- Reported by podnet. Not measured here.

## Approach

Accept a deeper name of a quick tunnel, or give the reason of the refusal.

## Prove

```sh
cargo test -p pod-cloudflare --all-features
```

## Done

2027-01-01, commit `b1e652880`. A name that is one label too deep is asked again, three issues at most; then the start ends with a protocol failure that says so. Test: `provision_replaces_only_nested_names_within_three_issues`. On Linux, at the code of `cd1625c49`, the command of the Prove passes.

# T-4722: `pod-warp`: the door of a later connection stays outside the tunnel

**Source:** PodUtils/podnet@T-968.
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A door that a transport picks after the routes are made goes into the tunnel.

## Premise

- Read: `pod-warp` `Routes`.

## Approach

`Routes::exempt(&addrs, &tables)`, between the connect and `Routes::up`. A caller returns at the first error and drops the routes.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2027-01-01, commit `4430b4cac`. Test, as root in a network namespace, IPv4 and IPv6: `a_door_that_comes_later_stays_outside_the_tunnel`.

# T-4723: `pod-egress`: a VLESS write that fails gives the refusal of the server

**Source:** PodUtils/podnet@T-1049.
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A server that refuses the ID closes the connection, and the first write of the flow says "broken pipe" and not the refusal.

## Premise

- Read: `pod-egress` `vless`.

## Approach

A write that fails before the answer reads for 1 s what the server sent, and wakes the reader also when the write is cancelled.

## Prove

```sh
cargo test -p pod-egress --all-features
```

## Done

2027-01-01, commits `313f22782` and `fcaebc353`. Tests: `a_write_that_fails_gives_what_the_server_said`, `a_cancelled_write_leaves_the_reader_awake`. Plant `vless-write-hides-the-refusal`.

# T-4734: `pod-wg`: a peer that does not answer, or that lost the session, gets a new handshake at once

**Source:** podnet, 2027-01-01.
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

After a change of the address on the way, or a restart of the peer, the edge of Cloudflare answers with a message of the type `0xcf`. The tunnel ignored it and sent into the session that was gone, until the next rekey.

## Premise

- Measured by podnet: no new handshake for a minute and more.
- Read: WireGuard starts a handshake when a packet had no answer for 15 s (`KEEPALIVE_TIMEOUT` and `REKEY_TIMEOUT`).

## Approach

A packet with no message of the peer for 15 s makes a rekey due. The message `0xcf` makes it due at once, only when it names the current session, and one time in 5 s at most, as it has no tag.

## Prove

```sh
cargo test -p pod-wg -p pod-warp --all-features
```

## Done

2027-01-01, commits `efbb3a14a` and `d704897fc`. `Tunnel` has the rule, and `Received::NoSession` is new. Tests: `a_peer_that_does_not_answer_gets_a_new_handshake` and
`a_peer_that_lost_the_session_gets_a_new_handshake_at_once`. Measured by podnet at the edge of Cloudflare from Toronto, a new source port in the middle of a download: a new dial works again in 8 of 9 cases, before the change in none of 7 for a minute.

# T-4735: `pod-warp`: a WireGuard handshake with no answer tries another port

**Source:** podnet, 2027-01-01.
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Each try of a WireGuard handshake used one port. A way can drop each datagram of one port and carry those of the next one. At the edge of Cloudflare, from Toronto, 6 of 60 starts of WARP over WireGuard failed after 15 s.

## Premise

- Measured by podnet: the start after a failure, from another port, worked each time.

## Approach

With no answer, a new port tries beside the first one after 1, 3 and 7 s. The first answer wins. A port that answers opens no other one.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2027-01-01, commit `61d3ec896`. Test: `a_port_with_no_answer_gives_its_turn_to_the_next`. `wg::connect_over` and `PORTS` are new. Measured by podnet with new ports after 2, 6 and 10 s: 60 of 60 starts, 8 of them by a later port. The times of this commit ran in the tests and not at the edge. Read, not measured: with a round trip of more than 1 s the peer can take a later handshake after the first answer came; T-4734 then makes a new session after 15 s.

# T-4738: `pod-warp`: one flow through WARP is as fast as the edge allows

**Source:** podnet and the refutation of its limit, 2027-01-01.
**Category:** defect
**Milestone:** M4
**Priority:** P1
**Effort:** M
**Status:** open

## Problem

One TCP flow through WARP over HTTP/2 has 10 to 18 MB/s. The same edge gives 22 to 23 MB/s to a client with an MTU of 1500.

## Premise

- Measured at one exit, 12 ms from the edge, 10 runs of 30 s: one flow has about 16,000 packets each second, whatever the size of a packet. Segments of 648, 948, 1228 and 1448 bytes gave 10.6, 15.4, 19.3 and 22.6 MB/s. A delay of 10 and 25 ms did not change it. Two flows in one session gave 36.7 MB/s.
- Measured: 1500-byte pings pass both ways over HTTP/2. The comment of `NetSettings::mtu` says that the front door drops a packet above 1280. Over WireGuard, 1420 passes and 1500 does not. HTTP/3 was not measured.
- Measured: the edge offers the segment for each session. Of 44 new sessions, 25 had 1107, 2 had 1257 and 17 had 1460. It can change while a session lives.
- Measured at 12 ms: a `TCP_BUFFER` of 512 KiB, 1, 4 and 8 MiB gave 14.6, 16.6, 15.3 and 18.6 MB/s. Most packets come out of order.
- Not known: if the same rate holds at other exits, for an upload, and for the L4 door, which has no inner packets.

## Approach

1. The MTU is 1500 over HTTP/2 and what was measured over each other road. Correct the comment. `tun.rs` takes packets of the host up to the same size.
2. The first check of a session reads the segment that the edge offers. A session with a small one serves, and a second one opens beside it; the better one takes the new flows. Say what it costs at the start of a login.
3. The buffer of a flow grows with its path, and a flow with no traffic holds little. Measure the memory of 64 idle and of 64 busy flows.
4. Measure the L4 door from a host with good UDP.

## Prove

One flow of 30 s, 10 runs, at two exits: the median is 22 MB/s or more with a segment of 1448. Eight flows and a login are not slower.

```sh
cargo test -p pod-warp -p pod-netstack --all-features
```
