This file holds the entries of milestone M1: the crates of the transport
(identity, terminal, TLS, proxies, DNS, WebSocket). Each crate follows the
procedure of `docs/design.md`, section 8. The quiet code of podssh goes
first (`docs/design.md`, section 5).

# T-010: `pod-identity`: the Ed25519 identity, the key files and the entropy

**Source:** `docs/design.md`, section 4 (M1).
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podssh's identity of a node (an Ed25519 seed, its public key, its
fingerprint, its key files) is in `PodUtils/podssh:crates/podssh-relay/src/identity/`.
The layer, the e2e channel and podnet need it.

## Premise

- Read: `identity/` (694 lines) uses `crate::session::Entropy` and the
  private files of `crate::cache` (they go to `pod-core`).
- Tests: `PodUtils/podssh:crates/podssh-relay/tests/identity.rs`,
  `PodUtils/podssh:crates/podssh-relay/tests/identity_file.rs`.

## Approach

The procedure of `docs/design.md`, section 8: import `identity/` and
`Entropy`, `OsEntropy` of `session/`; edition; adapt to `pod-core`; the
tests; the README with the adoption map of podssh.

## Decision

The entropy source goes to `pod-core`, not here: `pod-session` and
`pod-e2e` take it too. The generic part of podssh's `cache` (the private
files, the places, the owners and the access lists) goes to
`pod_core::files`, with the name of the app and its variable as an `App`;
the token cache waits for `pod-relay`. A function that read the places of
the process takes the `Places` of the caller.

## Prove

```sh
cargo test -p pod-identity -p pod-core
sh scripts/agent/check.sh
sh scripts/adoption.sh podssh pod-identity
```

## Start condition

T-005 is done.

## Done

2026-11-05, the commits of this entry (import, adaptation). The import
could not build before its adaptation (it named the modules of
podssh-relay), so the edition 2024 came with the adaptation; clippy is
clean on Linux, Windows and macOS. `cargo test -p pod-identity -p
pod-core`: 70 passed (identity 10, key files 10, foreign trees 3; the
files of `pod-core` 9 and its unit tests). The trial in podssh at
`d4e186d` (its patch is in git at `371b447`; podssh took it in `8caf2d1`): `podssh-relay` re-exports
the crate in its module `identity` with podssh's places; `podssh-relay`
builds with each feature, its tests `identity` (7 without the feature
`pair`), `identity_file` (10), `cache` (21), `e2e` (10) and `e2e_faults`
(10) pass, and `podssh-cli` and `podssh-iroh` build with the features
`iroh` and `warp`.

# T-011: `pod-term`: the line discipline and the grammar of a terminal's output

**Source:** `docs/design.md`, section 4 (M1).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh and podvm share the terminal code of
`PodUtils/podssh:crates/podssh-terminal` (3,691 lines).

## Premise

- Read: the crate has no pod dependency; its tests are
  `PodUtils/podssh:crates/podssh-terminal/tests/discipline.rs` and
  `PodUtils/podssh:crates/podssh-terminal/tests/keys.rs` and the unit
  tests. It is the quietest crate of podssh (one change in 50 commits).

## Approach

The procedure of `docs/design.md`, section 8. The crate is the first
whole move: it is the test of the procedure.

## Prove

```sh
cargo test -p pod-term
sh scripts/agent/check.sh
sh scripts/adoption.sh podssh pod-term
```

## Start condition

T-003 is done.

## Done

2026-11-05, the commits of this entry (import, edition 2024, the
adaptation). `cargo test -p pod-term`: 176 passed, the same tests with
their names. The comments name no record of podssh and no line of the
source of podvm; the test switches are `POD_TERM_PLANT` and
`POD_TERM_TEST_TMUX`. The terminal oracle of its tests moved to
`pod-testkit` (feature `screen`), because the tests of podssh-ws,
podssh-ssh and podssh-cli read it too. The plants C, D and E are caught
(`scripts/plants/term-plant-*.plant`). `examples/static-probe` links it.
The trial in podssh at `d4e186d` (its patch is in git at `2ad40ad`; podssh took it in `bbd4038`):
the record agrees (640 entries), `terminal_oracle` of podssh-ws (3) and
of podssh-ssh (5), `silent_notice` of podssh-ssh (4) and of podssh-cli
(1), and the 17 tests of `session::` of podssh-cli pass.

# T-012: `pod-tls`: trust, the TLS configurations, the pure-Rust provider and ECH

**Source:** `docs/design.md`, section 4 (M1).
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

podssh's TLS (its own pure-Rust provider, the stores, the TLS wrapper,
the server side, ECH) and podnet's trust (roots, pins, the fragments of
a ClientHello) are two implementations of one layer.

## Premise

- Read: podssh-ws `crypto/` (2,448), `tls.rs` and `tls/` (922),
  `stores/` (326), `tls_server.rs` and `tls_server/` (378), `bundle.rs`,
  `tls_wrap.rs`, `ech/` (1,021), and podssh-relay `tls_groups.rs`.
- Read: podnet `PodUtils/podnet:src/trust.rs` (495; it calls
  `init_crypto` and names the edge roots of Cloudflare) and
  `PodUtils/podnet:src/tls_fragment.rs` (397).
- RUSTSEC-2023-0071 concerns operations with the private key of `rsa`
  0.9; podssh uses it to verify only.

## Approach

1. The base: podssh's files, with the provider behind the feature `pure`,
   the RSA verifier behind `rsa`, ECH behind `ech`.
2. The merge: podnet's roots, pins and `SSL_CERT_FILE` as settings, the
   ClientHello fragments, extra roots from the caller (the edge roots go
   to `pod-cloudflare`), no process default provider.
3. The parity list; the trials of podssh and podnet.

Step 1 is done: the commits `2bc2e06` to `6ec42f5` (import, edition,
adaptation, tests, README, static probe). Step 2 is done: the commits
`6040431` to `7923ab7` (import of podnet, the module `fragment`, the
roots of podnet, the clock hint and the notAfter dates, the verifier
scan, the README). `cargo test -p pod-tls --all-features`: 154 passed, 7
ignored (live and system-store tests). Step 3 is done: the commits
`de95d00` to `97d32f5` (the 6 plants of podssh's TLS as
`scripts/plants/tls-*`, all caught; the trials). The trial in podssh at
`d4e186d` passes its record, `check-repo.py`, the library crates with no
C compiler, the builds of the default features and of `iroh,warp`,
clippy, and the tests of each crate that uses TLS: podssh-ws 405,
podssh-relay 623, podssh-ssh 2, podssh-cli 1111, 0 failed. The trial in
podnet at `b7682c5` passes its record, the build, clippy, `cargo test
--lib` (716) and the tests `tls`, `egress`, `relay_reverse`, `cli`,
`doctor`, `api_surface`. No trial needed a change of `pod-tls`.

## Decision

- One `pod_tls::Context` (the provider, the `Settings`, the kept
  configurations, the groups, the state of ECH) replaces the six process
  statics of the source. The consumer makes it once and shares it.
- `Settings.words` (`Words`: the app name and the words of its options)
  makes the hints of a failed handshake; with podssh's words the text is
  the same as before.
- The feature `ech` turns on `pure`: the HPKE of the sealed hello is in
  the pure provider (rustls has HPKE only from aws-lc). The ECDHE_RSA
  suites of TLS 1.2 follow the feature `rsa`, and a check refuses a suite
  whose signature the provider cannot verify.
- The read of a name's HTTPS record is the trait `ech::Records`; `pod-dns`
  implements it (T-015).
- The file of the TLS groups has the header `pod-tls groups 1`; a file of
  podssh is set aside once, with a note, and written again.
- `deny.toml` ignores RUSTSEC-2023-0071 (rsa 0.9): `pod-tls` verifies
  with RSA public keys only.
- podnet's order of roots (a CA file alone; else the file beside the
  binary, the first system bundle and the compiled roots) is its own
  road: `Context::roots()` with `Settings::ca_file`. The tests of each
  source want other texts of the sources and another answer to a bad
  certificate in a CA file (podssh refuses the file; podnet skips the
  certificate), so one road cannot hold both. The roots of the road are
  read once for each `Context`, and a failure is kept, as in podnet.
- The split of the ClientHello is an argument, `fragment::wrap(io,
  Option<Split>)`: podnet parses it after the `Context` exists. A bad
  value is `Error::Split { part, value }`, from which the consumer writes
  the words of its flag.
- `client_config_with(extra, alpn)` gives an owned `ClientConfig` for each
  call, as podnet changes it for quinn.
- `pod_core::clock::hint` gives a clock before the epoch as it reads, as
  podnet did (`the_hint_gives_a_clock_before_the_epoch`, which fails on
  the code before the fix).

## Prove

```sh
cargo test -p pod-tls --all-features
sh scripts/agent/check.sh
```

## Start condition

T-005 is done.

## Done

2026-11-05. The podssh base `2bc2e06` to `6ec42f5`, the merge of podnet
`6040431` to `7923ab7`, the clock hint of `pod-core` `01c2a8c`, the plants
and the trials `de95d00` to `97d32f5`, and the patches on the newer
commits of the consumers `83b5d03` and `35cc732` (podnet `c7a31f3`, podssh
`85d4e9d`, with Rust 1.99 and the tag `v0.2.0`). `cargo test -p pod-tls
--all-features`: 154 passed, 7 ignored; `sh scripts/agent/check.sh`
passes on Rust 1.99. `scripts/plant-each.sh --group tls`: 6 caught. The
trials: podssh at `85d4e9d` (podssh-ws 405, podssh-relay 623, podssh-ssh
2, podssh-cli 1113, 0 failed; its record, `check-repo.py`, clippy and
rustfmt) and podnet at `c7a31f3` (716 tests of the library and the
targets `tls` 3, `egress` 8, `relay_reverse` 10, `cli` 55, `doctor` 3,
`api_surface` 2) pass here. CI: the adoption runs 42044831717 (podssh at
`d4e186d`, podnet at `b7682c5`) and 42047077773 (podnet at `c493a27`);
the ci run 42048395812 at `00568db` (Rust 1.99).

# T-013: `pod-proxy`: the dial, the proxies, the race of addresses and the HTTP client (the base of podssh)

**Source:** `docs/design.md`, section 4 (M1).
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

Each crate that opens a connection needs one dialer. podssh's dial
(`PodUtils/podssh:crates/podssh-ws/src/dial.rs`), its proxies, its
SOCKS5, its race of addresses and its HTTP GET client are the base.

## Premise

- Read: podssh-ws `dial.rs`, `proxy.rs`, `proxy_auth.rs`, `socks5.rs`,
  `mptcp.rs`, `race.rs`, `cut.rs`, `lowat.rs`, `write_limit.rs`,
  `stun.rs`, `http.rs`, `http/`, the GET client of `client.rs`.
- `dial.rs` calls `resolve::pinned` and `socks5.rs` calls
  `resolve::resolve`: they take `&dyn Resolve` of `pod-core`.

## Approach

The procedure of `docs/design.md`, section 8, with podssh's files only.
The merge of podnet's code is T-014.

Steps 1 to 4 and 6 are done: the commits `614f68a` to `17ff19a` (import at
podssh `6ece2ff`, edition, adaptation, tests, the plants `proxy-*`, the
README, the static probe). `cargo test -p pod-proxy --all-features`: 85
passed, 1 ignored (a live test); `plant-each.sh --group proxy`: 5 caught.
The trial in podssh and the release come with T-014: its change of
`socks5://` (the rule of curl) changes podssh too, so podssh takes the
crate once.

## Decision

- `pod_core::Found` has `more` and `pod_core::SOURCE_WAIT` (4 s): the race
  gives a source of names 4 s, then asks the next one.
- `DialError` stays an enum of `pod-proxy` (the tests match on it); it
  converts into `Failure` with itself as the cause. A refusal of a proxy
  with a 5xx status is `Unavailable`, another refusal `Refused`.
- `resolve::System` is the system resolver with the caller's pins; the
  bypass of a pinned loopback takes the pins of the dialer's resolver.
- The user agent is a setting with no default; the words of a 407 take
  `Settings::app`.
- The feature `ech`: the GET client opens through `pod_tls::ech::open`,
  as podssh's `https_get` did.

## Prove

```sh
cargo test -p pod-proxy
sh scripts/agent/check.sh
```

## Start condition

T-005 and T-012 are done.

## Done

2026-11-05. The podssh base `614f68a` to `17ff19a` and the trial commits
`04848e9` to `fb71265` (with T-014). `cargo test -p pod-proxy
--all-features`: 141 passed, 1 ignored; the plants of the group `proxy`:
9 caught. The trial in podssh at `d3745ab`: its record, `check-repo.py`,
the builds of the features of its gate, clippy, rustfmt, and 2,237 tests
of podssh-ws (342), podssh-relay (669) and podssh-cli (1,226), 0 failed.
CI: the adoption run 42108955836 at `1ca1c6e`, the ci run 42089986177.

# T-014: `pod-proxy`: podnet's proxy chain, Digest and fetch

**Source:** `docs/design.md`, section 8, step 5.
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podnet's egress has capabilities that podssh's dial does not have: HTTP
CONNECT with Digest, `unix:`, `+exec:`, the detection of the proxy of a
tool, and its HTTP client under DoH and the mint of the relay.

## Premise

- Read: podnet `PodUtils/podnet:src/egress.rs` (1,707),
  `PodUtils/podnet:src/proxy_auth.rs` (615), `PodUtils/podnet:src/fetch.rs`
  (548).
- `socks5://` differs: podnet resolves the name locally and `socks5h://`
  sends it; podssh sends the name for both (`docs/design.md`, section 8,
  step 5: the rule of curl).
- podnet allows `+exec:` only from a value that the user gave on purpose.

## Approach

Each capability of podnet with its tests, behind a feature when it
changes a behaviour; the parity list; the trials of podssh and podnet.

The merge is done: the commits `4b22d84` to `16dd70b` (import at podnet
`a8071b1`; the proxy URLs, the rules of the variables, the proxy of a
tool; the dial with `socks5://` resolved here, Digest, a proxy on a Unix
socket or at a command; the credentials of a served proxy; the HTTP
client; the README; the plants). `cargo test -p pod-proxy --all-features`:
139 passed, 1 ignored, with the 33 tests of podnet by their names;
`plant-each.sh --group proxy`: 9 caught. Next: the trials of podssh and
podnet, then the release.

## Decision

- What differs between the consumers (the order of the variables, an
  unusable URL passed over, the default port of `http://` (80 or 8080),
  the ports of `NO_PROXY`, the rule of the loopback) is a field of
  `env::Rules`, not a cargo feature: features unify in one binary.
  podssh's values are the default; the README gives podnet's.
- `socks5://` resolves the name here, after the greeting; `socks5h://`
  sends it (the rule of curl). podssh's tests that sent a name take
  `socks5h://`.
- The words of a 407 are podnet's (they name Digest), with the program of
  `Settings::app`.
- The Digest client nonce comes from `OsEntropy`, and no random bytes is
  an error (podnet sent zeros); the credentials file is read with
  `pod_core::files::read_own` (no symbolic link, no file of another user).
- `read_response` passes over up to 5 interim (1xx) answers and takes a
  TLS end with no close_notify as the end of the stream, for both
  consumers: it corrects the reading.
- A `+exec:` proxy only from `Origin::User` (podnet's rule); the plant
  `proxy-command-from-a-variable` proves it.

## Prove

```sh
cargo test -p pod-proxy --all-features
sh scripts/agent/check.sh
```

## Start condition

T-013 is done.

## Done

2026-11-05. The merge `4b22d84` to `16dd70b`, the allow list `237d0da`,
and the trial commits `04848e9` to `fb71265`. The 33 tests of podnet in
`pod-proxy` by their names. The trial in podnet at `95d1cf2`: its record,
`check-size.py`, the build, `cargo deny --locked check bans sources`,
clippy, the fuzz workspace, rustfmt, `cargo test --lib` (687) and the
targets `api_surface`, `cli`, `connect`, `docs`, `doctor`, `egress`,
`relay_reverse`, `tls`, `update_umask` (97), 0 failed. CI: the adoption run
42108955836 at `1ca1c6e`.

# T-015: `pod-dns`: the resolver: system, DoH in both forms, pins, HTTPS records

**Source:** `docs/design.md`, section 4 (M1).
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podssh resolves through RFC 8484 DoH over HTTP/2 with HTTPS and SVCB
records; podnet through DoH JSON, pins and the query by name through a
proxy. Each consumer needs both.

## Premise

- Read: podssh-ws `resolve.rs` and `resolve/` (2,215); podnet
  `PodUtils/podnet:src/resolve.rs` (591).
- Timeouts differ (podssh 5 s and 3 s); they become settings.

## Approach

The base of podssh, then podnet's DoH JSON, pins and query by name; one
`Resolve` implementation; the parity list; the trials.

The crate is in: the commits `f8902e2` to `1276611` (import of podssh at
`a791553`, edition, adaptation, tests, the plant `dns-length-past-end`,
the target `dns_wire`; import of podnet at `380d9a4`, the merge, the
target `doh_json`, the plants `dns-nxdomain-ends-the-lookup` and
`dns-cache-not-off`; README; static probe). `cargo test -p pod-dns
--all-features`: 58 passed, 4 ignored (live), 8 of them podnet's by
their names; 70 runs with no failure. A defect of the merge is fixed in
`1276611`: an NXDOMAIN of AAAA after the addresses of A kept no address
(`an_nxdomain_of_aaaa_after_the_addresses_of_a_keeps_them` fails before).
The trials come with v0.4.0.

## Decision

- The resolvers are data of `pod-services`: the default settings take the
  services of kind `doh` (role `v4`), the operators in turns, the
  wire-only ones last, which gives podssh's list.
- `Resolver::new` asks no DoH (podnet's `resolve_no_doh`): the dial of the
  DoH questions takes such a resolver, so no question recurses.
- The differences of the consumers are settings, not features: `system`,
  `both`, `nxdomain`, `names` (`First` for podssh, `Last` for podnet),
  `connect`, `trust`, `user_agent`, `memory`; the defaults are podssh's.
- A resolver is asked by name when the dial resolves names inside
  (`Dial::names_inside`).
- The feature `ech`: `Resolver` and `Way` read the ECH list of a name for
  `pod-tls`.

## Prove

```sh
cargo test -p pod-dns --all-features
sh scripts/agent/check.sh
```

## Start condition

T-014 is done.

## Done

2026-11-06. The crate is on `main` (`be940fd` and before). The trials of
v0.4.0 pass each step: podssh at `fd261a1` (`8847ba3`: 2,356 tests, the
features `tor` and `ts`, the static binary) and podnet at `57cfc0b`
(`e1c2f15`: 773 tests, cargo-deny, clippy, the fuzz targets, the static
binary). The podnet trial found two faults of its glue, fixed in the
patch: the step of an IP literal is `literal`, and `-v` showed no line of
the pod crates (`report::log_filter`).

# T-016: `pod-ws`: the WebSocket client and server, HTTP/2 and cleartext roads

**Source:** `docs/design.md`, section 4 (M1).
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podssh has its own WebSocket client and server; podnet uses
tokio-tungstenite and a bridge of its own. One crate serves both.

## Premise

- Read: podssh-ws `client.rs`, `frame.rs`, `handshake.rs`, `session.rs`,
  `url.rs`, `close.rs`, `error.rs`, `plain.rs`, `server.rs`, `h2_road/`,
  `cleartext/`, `wake.rs`; podnet `PodUtils/podnet:src/ws.rs` (596).
- Read podnet at `a026974` or later: its layer cuts changed the origin
  dial of `src/ws.rs` to `origin::dial::dial` (PodUtils/podnet#418).
- The limits differ: podssh 16 MiB a message; podnet the defaults of
  tokio-tungstenite. They become settings.
- `server.rs` calls the WebTunnel road (`pod-egress`): a trait.

## Approach

The base of podssh, then podnet's bridge, close codes and `close_hint`;
the parity list; the trials.

## Prove

```sh
cargo test -p pod-ws --all-features
sh scripts/agent/check.sh
```

## Start condition

T-015 is done.

## Done

2026-11-10, partial: the release (the next tag after `v0.12.0`, so the
trials name `v0.13.0`) and the takes of podssh and podnet remain.
Commits `000eef0` (the import of `PodUtils/podssh:crates/podssh-ws` at `8cd0f2b`
and podnet `src/ws.rs` at `76ffb5e`, with `SOURCES`), `e474bc9` (the
adaptation, podnet's bridge, the tests, the fuzz targets), `028a1eb`
(README, the static probe, the row of `docs/design.md`, C41), `709b008`
(the doc link; `plain::loopback_tcp` public), `27d8510` (the bridge takes
any stream), `623de6d`, `89cb9cc` and `2d8cdbc` (the trials), and the
commit of this record.

- API: each connection goes through the caller's `Way` (the TLS context,
  the dialer, the reader of HTTPS records for ECH, the user agent);
  `h2_road::Pool` is a value of the caller; `Limits::{RELAY,
  TUNGSTENITE}` are the limits of each source; `ConnectError`,
  `SessionError` and `WsError` are each a `pod_core::Failure`. The crate
  depends on `pod-core`, `pod-tls` and `pod-proxy` (C41). It has 25
  source files, each under 500 lines.
- Cut: podssh keeps its glue in `podssh-ws` (its `WsClientConfig` with a
  `ProxyChoice`, the GET client, the provider line of `doctor`,
  `ForwardClose::remedy` as the trait `close::Remedy`, `USER_AGENT`, a
  `static` pool); podnet keeps its words and hops in `ws.rs`,
  `serve_websocket`, `forward_path`, `forward_url`, `LocalSpec` and a
  bridge of tokio-tungstenite for its relay client until `pod-relay`.
- Defects: a first form of the bridge did not end when the WebSocket way
  ended while the raw stream stayed open (podnet's control channel ended
  it); `bridge_moves_bytes_both_ways` hung on it, and passes 30 runs of
  30 after the fix. The bridge took `pod_core::BoxedIo` alone, and
  podnet's `BoxedIo` is a trait of its own: the podnet trial found it.
  The seeds of the fuzz targets were normalized to LF by
  `.gitattributes`; `fuzz/seeds/**` is now `-text`.
- Tests: 122 with 1 measure ignored: the unit tests (28), `rfc6455`
  (27), `session` (16), `control_frames` (10), `handshake_tail` (9),
  `h2_road` (6), `properties` (6), `frame_lengths` (5), `cleartext_road`
  (4), `limits` (3), `plain_loopback` (2), `random_source` (2) keep the
  names of podssh; `bridge` (4, and the measure `throughput`) and
  `accept_key_matches_rfc_example` are podnet's, with new tests for the
  bridge, `Authorization`, a 401 and `close_hint`. The same pass as i686
  musl binaries, and as aarch64 musl binaries under QEMU. The fuzz
  targets `ws_frame`, `ws_upgrade` and `close_reason` pass the stable
  test of `fuzz/`.
- Trials: podnet at `22d99a1` (14 files, 125 lines in, 272 out) and
  podssh at `2f8e0bb` (63 files, 304 lines in, 6,641 out); each step of
  `sh scripts/adoption.sh podnet pod-ws` and `sh scripts/adoption.sh
  podssh pod-ws` passed (the counts are in the commit `2d8cdbc`), with
  the static binary of each for x86_64 musl.
- Checks: `python3 -I scripts/check-sources.py` on `pod-ws` (podssh 33
  files, podnet 2 files, 0 changes); `sh scripts/agent/check.sh` (fmt,
  clippy, doc, record, size, paths, the static probes, the tests).

- Released in `v0.13.0` (`947603a`, release 42802815017; GitHub #49).
  podnet took `pod-ws` at `5eace6e` (PodUtils/podnet#420; `--3way` at
  podnet `99014d5`, each hunk clean; each line of the `.run` passed): the
  `taken` line of the podnet block is in `crates/pod-ws/SOURCES`, and the
  trial of podnet ends. podssh took `pod-ws` at `a083593e`
  (PodUtils/podssh#184; `--3way` at podssh `b61efbdf`, conflicts only in
  the tag lines and the citations; each line of the `.run` passed, and
  `cargo test` of podssh-cli, podssh-relay and podssh-ws: 3,384 passed):
  the `taken` line of the podssh block is in `crates/pod-ws/SOURCES`, and
  the trial of podssh ends.

# T-017: The fuzz workspace and its weekly workflow

**Source:** `docs/design.md`, section 8, step 4.
**Category:** chore
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh has 23 fuzz targets and podnet 16. Each moves with its code, and
the targets need a workspace and a run.

## Premise

- Read: podssh `PodUtils/podssh:fuzz/` and `PodUtils/podssh:scripts/fuzz.sh`;
  podnet `PodUtils/podnet:fuzz/` and `PodUtils/podnet:src/fuzzing.rs` (the
  facade of the targets). `no_proxy` and `proxy_url` exist in both.

## Approach

A cargo-fuzz workspace in fuzz/; a `fuzzing` feature in each crate;
the targets of the crates of M1; `fuzz.yml` each week.

## Prove

```sh
cargo check --manifest-path fuzz/Cargo.toml --bins
```

## Start condition

T-013 is done.

## Done

2026-11-05, commits `942372b` to `19e8394`. `fuzz/` is its own workspace
(the root excludes it) with 8 targets: `one_line` (pod-core),
`pem_bundle` (pod-tls), `http_head`, `http_chunked`, `socks5_answer`,
`proxy_url`, `no_proxy`, `connect_status` (pod-proxy; the last three join
the targets of podssh and podnet). Each ran 61 s here on
nightly-2026-11-01 with cargo-fuzz 0.13.2 and the address sanitizer, with
no crash (0.66 to 4.49 million runs). The stable test of the targets runs
in `ci.yml`; `fuzz.yml` runs each target each week; the plant
`fuzz-one-line-escape` is caught. A defect that the stable test of
`proxy_url` found is fixed in `942372b`: a proxy host with a colon is an
IPv6 address (`a_host_with_a_colon_is_an_ipv6_address` fails on the code
before). `fuzz/README.md` names each target that waits, with its crate.

# T-041: `pod-testkit`: the SSH test server of podssh (the feature `ssh`)

**Source:** `docs/design.md`, section 4 (M0); T-006, Decision.
**Category:** chore
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

podssh's tests have an SSH server in the test process (russh). podnet's
git hosting needs one in its tests too.

## Premise

- Read: `PodUtils/podssh:crates/podssh-cli/tests/ssh_harness/` (20 files,
  2,054 lines): `serve.rs`, `shell.rs`, `pass.rs`, `ends.rs`, `eof.rs`,
  `forward.rs`, `sftp.rs` are generic; the rest answers podssh's own
  commands.

## Approach

The generic parts behind the feature `ssh` of `pod-testkit`, on russh
0.65 of crates.io with ring (`docs/decisions.md`, call C9); the commands
of podssh stay in podssh.

## Prove

```sh
cargo test -p pod-testkit --features ssh
```

## Start condition

A crate of podcrates or a consumer needs an SSH server in its tests.

# T-044: The tests of the system stores of `pod-tls` with a root in the store, on Windows and macOS

**Source:** the trial of `pod-tls` in podssh (T-012).
**Category:** chore
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The tests `system_store` of `pod-tls` (the stores of Windows and macOS)
are ignored: they need a root in the store of the host. podssh's
`build.yml` put a root in the store and ran them; its trial of `pod-tls`
drops those steps, as the tests are in `pod-tls` now. No CI of podcrates
runs them.

## Premise

- Read: `crates/pod-tls/tests/system_store.rs` (2 ignored tests, the
  switches `POD_TLS_TEST_STORE_ROOT` and `POD_TLS_TEST_STORE_HOLDS`) and the
  steps of podssh's `build.yml` at `d4e186d` that add a root to the store.

## Approach

A job of `nightly.yml` on Windows and on macOS: add a test root to the
store of the runner, run the ignored tests of `system_store` with the
switches, and remove the root.

## Prove

```sh
cargo test -p pod-tls --test system_store -- --ignored
```

The job of `nightly.yml` passes on Windows and on macOS, and fails on a
planted defect (a store that is not read).

## Start condition

T-012 is done.

## Done

2026-11-05, commit `6939b31` (`nightly.yml`). The nightly run 42057509096:
on windows-2025 and windows-11-arm the test passed with the root out of
the store (the control) and passed with the root in the machine's ROOT
store ("the root comes from the current user's ROOT store", 1 passed in
each step); on macos-15 and macos-15-intel the trust settings were read
and the server that the root signs was refused. The control of the first
step is the planted defect: the same test with the root out of the store
must not find it.

# T-045: The adoption trials check the static binaries of the consumer and build each feature

**Source:** `docs/design.md`, section 8, step 7; the trial of `pod-tls`.
**Category:** chore
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Step 7 of the procedure asks each trial for "the static check of the
consumer binary on its targets" and "a build with the consumer's
features". The trials of `pod-tls` build the default features and the
features of podssh's gate, but not `tor` and `ts`, and no `.run` checks a
static binary.

## Premise

- Read: the run files of the trials of `pod-tls` (in git at `8dc1fb5`).
- Read: podssh has `scripts/check-static.sh` (PodUtils/podssh@T-685); this repository has
  `scripts/check-static.sh` for the probe.

## Approach

1. Each `.run` builds the consumer's binary for `x86_64-unknown-linux-musl`
   with zig and checks it with the static check of the consumer (else of
   podcrates).
2. The podssh trial builds the features `tor` and `ts` too.
3. Each trial checks the toolchain of each job of the consumer's release
   workflow against the `rust-version` of podcrates (podnet's armv7 job
   built with Alpine's Rust 1.96.1, below 1.99).

The infrastructure is in: `adoption.yml` gives each trial the musl
target, zig and cargo-zigbuild (the versions of `ci.yml`), and
`adoption/README.md` asks each `.run` for the static build and the check.
The lines of the `.run` files come with the next trials (`pod-dns`,
T-015), as the trials of `pod-proxy` leave when the consumers take it.

## Prove

```sh
sh scripts/adoption.sh podssh pod-tls
sh scripts/adoption.sh podnet pod-tls
```

Each trial checks a static binary of the consumer.

## Start condition

T-012 is done.

## Done

2026-11-06. The `.run` files of v0.4.0 build each consumer's binary for
`x86_64-unknown-linux-musl` and check it static (podssh, podnet, and
podvm's `shell`); the podssh trial builds the features `tor` and `ts`;
each trial runs `scripts/check-consumer-toolchains.py` (`794d065`). The
podvm trial raised podvm's `rust-version` from 1.85 to 1.99 on its fault.

# T-048: `pod-services`: the inventory of the relays and services of other parties in podssh and podnet

**Source:** the owner, 2026-11-05 (`docs/decisions.md`, Services crate).
**Category:** research
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The owner: "they hardcode/measure many relays/third party services, it
risks drift and staleness, so we move that code & related script here as
a new crate". podssh and podnet each hold lists of hosts of other parties
in their code, and scripts and workflows that measure or watch them.

## Premise

- Asked: the sessions of podssh and podnet send an inventory: each list of
  hosts, the code that measures or watches them, the workflows, the
  scripts and the data files, with the file and lines, the source of each
  value and the code that reads it.
- Read: the inventories of podssh (`docs/research/services/podssh.md`, at
  podssh `9d0623d`) and of podnet (`docs/research/services/podnet.md`, at
  podnet `aaf6f4c`).

## Approach

1. Join both inventories; read each item at the consumer's main.
2. Choose, for each item, what moves to `pod-services` (a list with its
   source and date; a watch; a script) and what stays, with why.
3. Write the design of the crate in `docs/design.md` (its API, its
   dependencies, where each watch runs) and the entry of the move (T-049).

## Decision

The owner's answers of 2026-11-05 (`docs/decisions.md`, Services): the
defaults of the own relay and the facts of the probes (GitHub's SSH keys,
the ACME directory) move as data, with watches; the design is pluggable
and agnostic ("we will soon add other relay/services"); the release
identity of `update` and the cloud endpoints of the user's accounts stay
with their code. `docs/design.md`, section 4, `pod-services`, has the
design.

## Prove

```sh
cargo todo check
```

The inventory and the choices are in this entry, and `docs/design.md`
has the row of `pod-services` with its sources.

## Done

2026-11-05. The inventories of podssh (`docs/research/services/podssh.md`)
and of podnet (`docs/research/services/podnet.md`) are in this repository;
the owner ruled each group that the sessions left open; `docs/design.md`
has the design of `pod-services`. The move is T-049 (the library and the
data) and T-050 (the watches, the workflows, the scripts).

# T-049: `pod-services`: the schema, the data of each service and the library

**Source:** the owner, 2026-11-05 (`docs/decisions.md`, Services crate).
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

The lists of relays and services of other parties, and their watches,
must have one home, so that they do not drift and do not go stale in two
repositories.

## Premise

- The inventory of T-048.

## Approach

`docs/design.md`, section 4, `pod-services`: the schema and its check in
`build.rs`; one data file for each service of the inventories (A of
podssh, 1 of podnet), each value with its source and its date; the API by
id and by kind, and the overlay of the consumer's files; the tests of the
constants that the consumers had (for example podssh's test that ties
the relay's limits to `relay-limits.toml`, and the test that the n0
relays are iroh's list); the README with the parity list and the
adoption map of each place of the inventories; the trials of podssh and
podnet.

The crate is in: the commits `5b347c4` to `8518632`: 27 services in 19
kinds (`crates/pod-services/services/`), the schema and its check in
`build.rs`, the API by id and by kind, the overlay (feature `overlay`),
the README with the parity list and the adoption maps. `cargo test -p
pod-services --all-features`: 34 passed, 8 of them the tests of the
consumers by their names; the plant `services-no-source` is caught. The
trials of podssh and podnet come with `pod-dns` and the release v0.4.0.

## Decision

- A source has one of `url`, `measured` or `ruling`, a `read` date and an
  optional note; a value read again on 2026-11-06 keeps the consumer's
  read in the note.
- Where the consumers differed: both WARP version pairs are kept
  (`usque-api-version`/`usque-client-version` of podssh,
  `api-version`/`client-version` of podnet; the API refuses a pair that
  does not match); the cloudflared pin is podnet's 2026.10.7 with the
  files of both; both edge addresses are kept (each is an A record of
  `region1.v2.argotunnel.com`); the DoH lists are joined.
- An optional `[rank]` with its source orders the services of a kind.
- An overlay file replaces a whole service by id; a second overlay of the
  same id is an error of the class `Config`.

## Prove

```sh
cargo test -p pod-services
sh scripts/agent/check.sh
```

## Start condition

T-048 is done, and the owner reserved `pod-services` on crates.io.

## Done

2026-11-06. The same trials as T-015: one patch for each consumer takes
`pod-dns` and `pod-services`; each moved constant of the adoption maps is a
read of `pod-services`. The data of podvm is T-066.

# T-050: `pod-services`: the watches, their workflows and the measurement scripts

**Source:** the owner, 2026-11-05 (`docs/decisions.md`, Services crate, Services: the design).
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

The consumers watch and measure the services of other parties in their own
workflows and scripts (the inventories, B, C and D of podssh, 2, 3 and 4
of podnet). The watches must run in one place, on the data of
`pod-services`.

## Premise

- Read: `docs/research/services/podssh.md`, `docs/research/services/podnet.md`.

## Approach

The member crate `pod-services-watch` (`docs/design.md`, section 4): the
`Watch` trait and one implementation for each watch kind that the
inventories need, each with a plant; the workflows of podcrates that run
the watches each day and the measurements by hand; the measurement scripts
of the consumers in a directory services of `scripts/`; the trials of podssh and podnet
(their workflows and scripts of watches leave them).

## Decision

Call C42 (`docs/decisions.md`): the runner is the binary of the member
crate; a watch that cannot speak a form of a service is `skipped`;
`http-json` with `member` finds a host of the file that the document
lacks, and counts the hosts of the document that the file lacks.

## Prove

```sh
cargo test -p pod-services-watch
sh scripts/plant-each.sh --group services
python3 -I scripts/check-workflows.py
```

## Start condition

T-049 is done.

## Done

2026-11-10, the commit of this entry. `crates/pod-services-watch`: the
trait `Watch`, `Net` (the dial and the client of `pod-proxy`, the TLS of
`pod-tls`, the DoH of `pod-dns`, the WebSocket of `pod-ws`), `Report`,
and 24 watch kinds, each the kind of at least one watch of the data
(`http-json`, `http-status`, `http-text`, `github-ssh-keys`, `http-sha256`,
`tls-name`, `tls-names`, `dns-srv`, `dns-addresses`, `doh-answer`,
`stun-binding`, `websocket-upgrade`, `forward-banner`, `proxy-banner`,
`ssh-banner`, `ssh-host-key`, `github-release`, `github-files`,
`github-file`, `tls-roots`, `crate-file`, `rdap`, `oci-ping`, `oci-digest`);
the runner prints one line for each watch. `pod-testkit` has the
stand-ins (feature `stand`: HTTP, raw TCP and UDP, TLS from the caller).
`cargo test -p pod-services-watch`: 30 passed (`tests/watches/`: each
kind against a stand-in, and the test that each kind of the data has its
implementation). The plants `scripts/plants/services-*` (24, group
`services`): `sh scripts/plant-each.sh --group services`: 25 caught (with
`services-no-source`), 0 missed. `sh scripts/agent/check.sh` passes (fmt,
clippy, doc, record, size, paths, static); `cargo test --workspace
--all-features`: each test binary passes.
`.github/workflows/services.yml`: the watches each day and by hand (a
service, a kind), and the measurements of `scripts/services/`.
`scripts/services/edge-facts.sh` comes from podnet `tools/edge-facts.sh`
(`scripts/services/SOURCES`, which `scripts/check-sources.py` now reads);
the trial `adoption/podnet/pod-services-watch.*` removes the script and
its step of podnet's `live.yml` and names v0.14.0 (`sh scripts/adoption.sh podnet
pod-services-watch` at podnet `5bf153d`: each step passed). A run from this cloud
session (an allowlist): 62 hold, 2 skipped, 21 failed, each failure a
reset of the proxy, a UDP that does not pass, the limit of GitHub's API
with no token, or Docker Hub's limit (429). Fixed in place from the live
run: the forwarders of the query form have no watch `websocket-upgrade`
(their Worker refuses an upgrade with no host); a text frame of a
forwarder is its own word (Mudlet's `{"type":"game.connected"}`); the
first frame of the first-frame form, also binary (ssheasy), is the
answer; `github-file` looks for the addresses of an endpoint; 429 of a
registry is a failure, not a moved digest; `tls-roots` takes `tag`. The
rest: T-151 (the watch scripts of podssh and podnet that leave them),
T-152 (VLESS over XHTTP).

The dispatch of `services.yml` at `7d17a57` (run 42803032733, GitHub
Actions): 72 hold, 2 skipped (the XHTTP nodes), 9 failed. Fixed in the
next commit: a runner of GitHub has no IPv6 (5 failures of the IPv6
addresses of `cloudflare-doh`, `google-doh` and `cloudflare-dns`: the
runner probes a route, and with none a watch does not check an IPv6
address); Pinggy sends its banner only after the client's (`ssh-banner`
now sends the client's first; `ssh-host-key` held); ECR Public answered
429 to one HEAD (one more try after its `Retry-After`). The outside facts
that moved: four Trojan nodes of T-133 fail (T-157). The run with
`measure` `edge-facts` at `966bd01` (run 42803038882) passed.

The dispatch at `b9bab61`, after the fixes (run 42806121501): 79 hold, 2
skipped, 5 failed: the four Trojan nodes (T-157), and the watch
`websocket-upgrade` of `croc` (T-156), which the bridge refuses with no
relay in the query (`HTTP 403: relay index is not allowed`; T-158).
- The take: podnet took the trial `pod-services-watch` at `0b945a3`
  (PodUtils/podnet#448): `tools/edge-facts.sh` and its step of `live.yml`
  left podnet. `scripts/services/SOURCES` has the `taken` line;
  `check-sources.py` with a clone: 1 file, 0 changes. The trial files are
  removed. podnet's fix `54bd958`: a patch that names a file of podcrates
  in a document of the consumer writes it as
  `PodUtils/podcrates:PATH`, or the consumer's test of the paths of its
  documents fails.

# T-052: The tests of a closed port of `pod-proxy` race with the other tests

**Source:** the run of the targets of T-017 (300 runs of the binary of `tests/egress.rs`).
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`a_failed_dial_keeps_the_kind_of_its_last_error` bound a listener, dropped
it and dialed the freed port; a parallel test of the same binary could
bind the port first, and the dial then reached it. Four other tests of
`pod-proxy` (`dial`, `fetch`, `get`, `dialer`) find a closed port the same
way.

## Premise

- Measured: the binary of `tests/egress.rs` failed 26 of 300 runs.

## Approach

`tests/closed/mod.rs`: a socket bound to the port that does not listen,
held until the test ends; a connection to it is refused, and no other
test takes the port. The five tests use it.

## Prove

```sh
cargo test -p pod-proxy --all-features --test egress --test dial --test fetch --test get --test dialer
```

## Done

2026-11-05, commit `df023da`. The binary of `tests/egress.rs` failed 26 of
300 runs before and 0 of 300 after; the binaries of `dial`, `fetch`, `get`
and `dialer` 0 of 100 each.

# T-054: `pod-services`: the inventory of podvm

**Source:** PodUtils/podvm#194; the owner, 2026-11-05 (`docs/decisions.md`, Services crate).
**Category:** research
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm compiles in the URL of the relay, the endpoints of registries and
the sources of guest images (PodUtils/podvm#194). The services crate holds
the hosts of other parties of each consumer.

## Premise

- podvm sent no inventory. This session read podvm itself, at
  `ecf61c0` of its branch `migrate/podvm`, after its rename `98112cb`.

## Approach

podvm's inventory in a page podvm.md of `docs/research/services/`, as T-048 did for
podssh and podnet; its data files are T-066.

## Prove

```sh
cargo todo check
```

## Done

2026-11-06. `docs/research/services/podvm.md`: the hosts in the Rust
code (A), the guest images and their digests (B), the pinned OCI images of
the test corpus (C), the trust data (D), the code that measures (E), the
workflows (F), the scripts (G), the proposed data files (H) and what stays
in podvm (I). Findings: podvm's code has no default relay (`--relay` is
required); only `tcp.ssh.relay.ajam.dev` is in `pod-services` already. The
new data are five OCI registries and three guest images, with the kinds
`oci-registry` and `guest-image` and the watch kinds `oci-ping`,
`oci-digest` and `http-sha256` (T-050). podvm's facts of the relay
(document `r12`, a hello frame cap of 65504) differ from
`ajam-relay.toml` (`2026-10-03-r2`, 262144): T-047 takes them.

# T-063: The synchronous face for podvm: `pod-tls` with no tokio, a blocking `pod-proxy`

**Source:** PodUtils/podvm#194, question 1; `docs/decisions.md`, call C20.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm is synchronous and measures the size of each dependency. It asks
for a synchronous face of `pod-proxy` and `pod-tls`.

## Premise

- Read: `pod-tls` uses tokio for `tls_over`, the ECH road and the server's
  acceptor; its configurations, roots and stores need none.

## Approach

1. `pod-tls`: tokio behind a default feature `async`; with
   `default-features = false` the configurations, roots, stores and the
   server's configuration build with no tokio.
2. `pod-proxy`: a feature `blocking`: `blocking::Dialer` and
   `blocking::Client` over a private current-thread runtime, the same code
   path; a test of each over a loopback server.
3. The size of each in podvm's binary, measured.

## Prove

```sh
cargo clippy -p pod-core -p pod-tls --no-default-features --features pod-tls/pure,pod-tls/rsa -- -D warnings
cargo test -p pod-proxy --features blocking --test blocking
cargo test -p pod-tls --test blocking
```

## Done

2026-11-06. `pod-core` and `pod-tls` have the default feature `async`; with
no default feature neither has tokio (`cargo tree`: 0 tokio, 4 with the
defaults), and `ci.yml` runs their clippy so. `pod-tls` adds
`tls_over_blocking` (rustls's `StreamOwned` over a `Read + Write` stream,
with the words of a failure) and `server::server_config`. `pod-proxy`'s
feature `blocking` gives `blocking::Dialer` and `blocking::Client` on a
private current-thread runtime: a TCP connection comes back as the
standard `TcpStream`. Tests: 4 of `pod-proxy` (direct, CONNECT, a proxy at
a command, a GET over HTTPS) and 2 of `pod-tls` (a handshake, a wrong name),
on a thread with no runtime; `scripts/agent/check.sh` passes. The size of a
static musl program (release, LTO, stripped) that makes one HTTPS GET:
rustls with ring and webpki-roots 1,310,800 bytes; with `pod-tls` and no
tokio 1,376,128 (+64 KiB); with `pod-proxy`'s `blocking` (tokio, the
proxies, the client) 1,710,144 (+390 KiB). The I/O-free state machines of
C20 wait for a measurement of podvm that asks for no tokio.

# T-065: A vectored write through `pod_proxy::Stream` sends only its first buffer

**Source:** the podssh session, 2026-11-06: the step `resume.cut.up.sftp` of
podssh's release gate after podssh took `pod-proxy` (podssh `a791553`).
**Category:** defect
**Milestone:** M1
**Priority:** P0
**Effort:** S
**Status:** done

## Problem

podssh: "pod_proxy::Stream (stream.rs, AsyncWrite) does not forward
poll_write_vectored / is_write_vectored (WriteLimit and pod_core::Metered
do); rustls writes its records with write_vectored, so each call sends one
buffer, and a write that the far end holds keeps the TLS session from
reading." An upload through a stand-in relay that cuts each 1.5 MB gets no
answer after 0.12 s, and no write is acknowledged. `ChildIo` and
`pod_tls::fragment::Fragmenting` do not forward them either.

## Premise

- Measured by podssh: podssh `d3745ab` (before `pod-proxy`) reads the
  answers of the server at 0.53 s; `a791553` reads nothing after 0.12 s;
  a `Dial` that gives the bare `TcpStream` finishes the upload. The socket
  options are the same in both (`TCP_NODELAY`, `TCP_NOTSENT_LOWAT` 16384).
- Read: the default `AsyncWrite::poll_write_vectored` of tokio writes the
  first buffer that is not empty; `TcpStream`, `UnixStream`, `ChildStdin`
  and `DuplexStream` write each buffer.

## Approach

`Stream`, `ChildIo` and `Fragmenting` (after the first record) forward
`poll_write_vectored` and `is_write_vectored`. A test of each stream kind
makes one vectored write of three buffers and expects each byte in one
call.

## Prove

```sh
cargo test -p pod-proxy --all-features --test stream
cargo test -p pod-tls --all-features --lib fragment
```

## Done

2026-11-06, commit `161a4d0`. The four tests failed before the change
(no stream said that it writes vectored) and pass after it; the checks of
`scripts/agent/check.sh` pass. The fix goes to podssh with v0.4.0, whose
patch removes podssh's workaround
`PodUtils/podssh:crates/podssh-ws/src/dial/bare.rs` (podssh `ccfef9e`,
PodUtils/podssh@T-690).

# T-066: `pod-services`: the data files of podvm

**Source:** T-054 (`docs/research/services/podvm.md`, section H).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm compiles in the endpoints of five OCI registries and the sources and
digests of three guest images (`docs/research/services/podvm.md`). The
services crate holds the hosts of other parties of each consumer.

## Premise

- Read: `docs/research/services/podvm.md`, sections H and I.
- Read: `docs/research/services/podvm-inventory.md`, podvm's own
  inventory (PodUtils/podvm#196, 67 rows), with the rootfs completion
  (mirrors, DNS, CAs) that `podvm.md` does not list.

## Approach

1. The kinds `oci-registry` and `guest-image` in the schema of
   `pod-services`.
2. One data file for each service of section H, with its facts and their
   sources.
3. The adoption map of podvm in the README of `pod-services`; the trial of
   podvm (T-040).

## Prove

```sh
cargo test -p pod-services
```

## Start condition

T-049 is released (v0.4.0).

## Done

2026-11-06, the commit of this entry. Eight files in
`crates/pod-services/services/`: `docker-hub-registry`,
`ecr-public-registry`, `ghcr-registry`, `quay-registry`,
`opensuse-registry` (kind `oci-registry`) and `alpine-netboot`,
`freedos-image`, `microsoft-validationos` (kind `guest-image`). The kinds
are words of the data: the schema did not change. Each value was read in
podvm at `0249527` and measured on 2026-11-06: each of the 27 pinned
digests answered a HEAD of its manifest with the same digest; the token
realms are the challenges of `/v2/`; the FreeDOS zip, its member and the
VHDX extent of the ISO (a range read) have podvm's sums and lengths. The
Alpine pins are the files of 3.22.6; `netboot/` of v3.22 now holds 3.22.8,
with other sums, so podvm's experiments fail on their sum. The watches
name the new kinds `oci-ping`, `oci-digest` and `http-sha256` (T-050).
The README has the services, the watch kinds, podvm's parity and its
adoption map; `SOURCES` has podvm's 23 files (`scripts/check-sources.py
--clone PodUtils/podvm=...`: 0 changes). `cargo test -p pod-services
--all-features`: 40 passed (schema 12, api 9, moved 8, overlay 5, podvm 6).
The trial in podvm is T-040.

# T-067: Two tests fail on macOS and Windows in the nightly

**Source:** the run 42195081977 of `nightly.yml` at `f08ddaf`.
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The nightly at `f08ddaf` failed: `pod-dns`'s
`a_close_a_silence_and_a_refusal_are_kept_apart` on macOS ("127.0.0.1: no
connection within 3 s": `TimedOut`, not `Refused`), and `pod-proxy`'s
`the_proxy_of_a_tool_comes_through_the_readers_of_the_caller` on both
Windows hosts (the origin was `/etc/environment`, not the `.npmrc` of
`HOME`). Both tests came after the last green nightly (`6939b31`).

## Premise

- Read: macOS drops a SYN to a port that a socket holds and does not
  listen on, so the dial times out. `pod-proxy`'s `tests/closed/mod.rs`
  holds a port the same way.
- Read: the code joins `HOME` and the name of a tool's file with the
  separator of the host; the test's reader matched the text
  `/home/u/.npmrc`, which Windows does not make.

## Approach

On macOS the refused port is free (a listener bound and dropped), in the
test of `pod-dns` and in `pod-proxy`'s `closed::port`. The test of the
tool's file builds the path with `Path::join`.

## Prove

```sh
cargo test -p pod-dns --lib cuts
cargo test -p pod-proxy --lib env
cargo test -p pod-proxy --test egress --test dial --test fetch --test get --test dialer
```

The nightly proves macOS and Windows.

## Done

2026-11-06. Linux: the tests pass. macOS and Windows: the next nightly.

# T-068: The hint of an unknown issuer names a CA that replaces the roots, which podvm has not

**Source:** the trial of `pod-tls` in podvm (T-040, `87a1338`).
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Words::unknown_issuer_hint` always names a place for a CA that replaces
the roots. podvm has only its host bundle, which adds to them: its hint
said "which replace podvm's roots", and that is wrong.

## Premise

- Read: `crates/pod-tls/src/hint.rs`; podssh and podnet set
  `replace_roots` to a flag and a variable.

## Approach

An empty `replace_roots` means that there is no such place: the hint then
names `add_roots` (else "a CA file") as the place that adds to the roots.
The field keeps its type, so the patches of v0.4.0 do not change.

## Prove

```sh
cargo test -p pod-tls --lib hint
```

## Done

2026-11-06. The test
`a_consumer_with_only_a_place_that_adds_gets_no_word_of_replace` passes
with the 6 tests of the hint. podvm sets `replace_roots` empty and
`add_roots` to its host bundle from the release after v0.4.0.

# T-069: `pod-proxy`: a streamed body for `blocking::Client` (and the async one)

**Source:** the trial of `pod-proxy` in podvm (T-040, `27f8688`).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm's registry client streams each blob to disk. `blocking::Client`
reads each body into memory, so podvm keeps ureq for its registry and
image pulls (the trial of `pod-proxy` in podvm, `27f8688`).

## Premise

- Read: `crates/pod-proxy/src/blocking.rs`, `crates/pod-proxy/src/client.rs`.

## Approach

A response whose body is a reader (`Read` for the blocking face, a stream
for the async face), with the same caps and the same errors; the GET of
today stays a convenience over it. A test streams a body larger than the
cap of the buffered GET.

## Prove

```sh
cargo test -p pod-proxy --all-features
```

## Done

2026-11-06. `Client::send_streamed(request) -> Result<client::Streamed,
Failure>` sends the request and reads the head of the answer within
`Request::timeout`. `Streamed` has `status`, `reason`, `headers`, `header`
and `is_success`, and implements `tokio::io::AsyncRead` over the body; it
owns the connection. The body has no bound of its size. Each wait for
bytes has the limit `Request::body_idle` (`client::BODY_IDLE`, 30 s), else
`TimedOut`. A body that ends before its `Content-Length` or its last chunk
is `UnexpectedEof`; a `HEAD`, 1xx, 204 and 304 have no body. The client
follows no redirect, as `send`. The blocking face:
`blocking::Client::send_streamed(request) -> Result<blocking::Streamed,
Failure>`; `blocking::Streamed` has `status()`, `reason()`, `headers()`,
`header()` and `is_success()`, and implements `std::io::Read` with
`block_on` on the runtime of the client.

One code path (call C20): `http::read_head` reads the head and
`http::Body` (`src/http/body.rs`) reads each body, by length, by chunks or
to the close, with an optional bound and an optional idle limit
(`http::Idle`). `Client::send` is `send_streamed` with the bound
`max_body`, no idle limit and the body read whole, under its one time
limit; `http::read_answer` (under `https_get` and `http::exchange`) reads
through `read_head` and `Body`. The words and the caps of `send`,
`https_get` and `read_answer` did not change: their tests pass with no
change.

Tests: `tests/streamed.rs` (5) and `tests/blocking_streamed.rs` (5), with
the TLS server of `tests/served/`: a body of 17 MiB (more than `MAX_BODY`)
by `Content-Length` and by chunks of many sizes, read in reads of 7919
bytes, with its SHA-256 equal to the server's (async and blocking); the
buffered `send` refuses the same answer; a body cut at half its length is
`UnexpectedEof`; a server that stops in the middle of the body gives
`TimedOut` within 5 s for a `body_idle` of 300 ms; a `HEAD` has no body;
the blocking face through a CONNECT stand-in (`ProxyChoice::Via`), and
directly where `NO_PROXY` names the host while the proxy of the
environment fails (the rules of podnet, no loopback rule). Without the
change the new tests do not compile (no `send_streamed`, no `Streamed`).
`cargo test -p pod-proxy --all-features` passes (each test target), clippy
and fmt too.

# T-070: `pod-proxy`: the drop of a `blocking::Dialer` waits for a name lookup that the dial left

**Source:** the trial of `pod-proxy` in podvm (T-040, `27f8688`).
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The runtime of a `blocking::Dialer` waits, when it drops, for a system
name lookup that the time limit of a dial already abandoned (a proxy given
by its name; the trial of `pod-proxy` in podvm, `27f8688`).

## Premise

- Read: `crates/pod-proxy/src/blocking.rs`, `crates/pod-proxy/src/client.rs`.

## Approach

The drop shuts the runtime down in the background
(`Runtime::shutdown_background`). A test drops a dialer whose lookup
hangs and returns at once.

## Prove

```sh
cargo test -p pod-proxy --features blocking --test blocking
```

## Done

2026-11-06. The runtime of the blocking face shuts down in the background
when the last value that holds it drops (`blocking::Background`). The
test found a second fault under the first: the dial of `race.rs` gave the
deadline to the resolver and trusted it, so a resolver that did not keep to
it held the dial past its time limit (30 s for a limit of 200 ms). The dial
now bounds each call of the resolver by the deadline (the async face too).
`the_drop_of_a_dialer_does_not_wait_for_a_lookup_that_the_dial_left`:
without the change of `blocking.rs` the drop waited 29.8 s; with both
changes the test ends in 0.2 s. `cargo test -p pod-proxy --all-features`
passes, clippy too.

# T-071: `pod-proxy`: a read limit for `blocking::Stream::Exec`

**Source:** the trial of `pod-proxy` in podvm (T-040, `27f8688`).
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`blocking::Stream::set_timeouts` sets no limit for a proxy at a command,
and podvm's pump needs one; podvm refuses such a proxy now (the trial of
`pod-proxy` in podvm, `27f8688`).

## Premise

- Read: `crates/pod-proxy/src/blocking.rs`, `crates/pod-proxy/src/client.rs`.

## Approach

The read and the write of `Exec` take the limit with `tokio::time::timeout`
on the runtime of the dialer, and give `TimedOut` at the limit, as a
socket does. A test with a command that writes nothing.

## Prove

```sh
cargo test -p pod-proxy --features blocking --test blocking
```

## Done

2026-11-06. `blocking::Stream::set_timeouts` sets the limit of a proxy at a
command too: each read and each write of `Exec` runs within it, and at the
limit fails with the kind of a socket's limit (`WouldBlock` on Unix,
`TimedOut` elsewhere); a cancelled read or write of a pipe loses no byte.
`a_read_from_a_proxy_at_a_command_ends_at_its_limit`: without the change
the read waited 30 s; with it the test ends in 0.3 s. podvm can take a proxy
at a command for its pump.

# T-073: `pod-dns` names the DoH server that answered in its diagnostics

**Source:** PodUtils/podnet#322 (COORD-004 of podnet).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet: "The live check of podnet (`live.yml`, step 'Quick tunnel with no
system DNS, then with 1.1.1.1 blocked') proves that DoH falls to a second
operator ... before the take it read `server=\"https://8.8.…\"` in the debug
line of `podnet::resolve` ... since the take, the line is `pod_dns::resolver`
`resolved` with `host`, `source` and `addrs`, and no server."

## Premise

- Read: `crates/pod-dns/src/way.rs` (`Way::lookup_with`), `resolver.rs`.

## Approach

Each answer of DNS over HTTPS writes a debug line `doh answered` of the
target `pod_dns::way` with `host`, `server` (the URL with no query:
`https://8.8.8.8/resolve`) and `operator`, before the line `resolved`.

## Prove

```sh
cargo test -p pod-dns --lib way
```

## Done

2026-11-06. `the_server_url_names_the_resolver_that_was_asked` passes;
podnet's check greps `server="https://8\.8\.` in the line `doh answered`
from the release after v0.5.0.

# T-074: `pod-proxy`: the words of a failed dial name the target twice

**Source:** the trial of the registry of podvm on `pod-proxy` (T-040, `44d1bd0`).
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The trial of the registry in podvm (`44d1bd0`): a failed dial reads
`could not connect to H: H: Connection refused`; podvm's glue removes the
repeats, as its tests pin each host once.

## Premise

- Read: `crates/pod-proxy/src/client.rs`, `src/env.rs`, `src/error.rs`.

## Approach

The words of `DialError::Connect` name the target once; a test pins the
text of a refused dial.

## Prove

```sh
cargo test -p pod-proxy --all-features --test dial
```

## Done

2026-11-06. When the one address that was tried is the target (a dial of
an address), the words name it once. `a_refused_dial_of_an_address_names_it_once`
failed on the old code (`could not connect to 127.0.0.1:50891:
127.0.0.1:50891: Connection refused`) and passes; `cargo test -p pod-proxy
--all-features` and clippy pass. A dial of a name keeps the address of each
attempt after the name.

# T-075: `pod-proxy`: `HTTP_PROXY` for a target of `http://`

**Source:** the trial of the registry of podvm on `pod-proxy` (T-040, `44d1bd0`).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The trial of the registry in podvm (`44d1bd0`): the client reads
`HTTPS_PROXY` and `ALL_PROXY`, not `HTTP_PROXY`/`http_proxy` for a request
of `http://` (ureq did; podvm's insecure registries fall back to plain
HTTP). A host with only `HTTP_PROXY` set loses its proxy there.

## Premise

- Read: `crates/pod-proxy/src/client.rs`, `src/env.rs`, `src/error.rs`.

## Approach

`Environment::proxy_for` takes the scheme of the request: `http://`
reads `http_proxy`/`HTTP_PROXY` (then `ALL_PROXY`), `https://` as now; the
rules of each consumer (`env::Rules`) say the order. Tests of each
variable for each scheme.

## Prove

```sh
cargo test -p pod-proxy --lib env
```

## Done

2026-11-06. The proxy decision takes the scheme of the connection
(`env::Scheme`: `Http`, `Https`). `Rules::http_proxy_vars` gives the
variables of a request of plain `http://`: `HTTP_PROXY_VARS` (the
default: `http_proxy`, `HTTP_PROXY`, `all_proxy`, `ALL_PROXY`),
`HTTP_PROXY_VARS_LOWER` (curl, no `HTTP_PROXY`) or
`HTTP_PROXY_VARS_UPPER_FIRST` (podnet). `Environment::http_proxy`,
`proxy_of(scheme)` and `proxy_for_scheme(scheme, host, port, &pins)`;
`Dialer::proxy_for_scheme` and `blocking::Dialer::proxy_for_scheme`;
`pod_core::Dial::dial_http` (the default is `dial`), which `Dialer`
implements and which `Client::send` and `send_streamed` call for an
`http://` URL. An HTTP proxy gets `CONNECT host:port` for each scheme.
`HTTPS_PROXY` alone no longer serves `http://`, as in curl. The loopback
rule and `NO_PROXY` hold for each scheme. Tests:
`the_scheme_chooses_the_variables_of_the_proxy` and
`the_user_and_a_file_hold_for_each_scheme` (`src/env_tests.rs`), 3 in
`tests/http_proxy.rs`, and `a_request_of_http_takes_the_proxy_of_http_proxy`
in `tests/blocking_streamed.rs`. On the old code,
`a_request_of_http_takes_the_proxy_of_http_proxy` failed (`GET
http://name.test:42861/v2/: could not reach the proxy 127.0.0.1:47215`:
the request took `HTTPS_PROXY`), and so did
`a_request_of_http_takes_https_proxy_when_it_is_the_only_one`.
`cargo test -p pod-proxy --all-features` (168 tests, 6 new),
`cargo test -p pod-dns --all-features` (59), clippy, fmt, `cargo todo check` and `check-size.py` pass.

The default list for `http://` ends with `https_proxy` and `HTTPS_PROXY`:
a host that names only the proxy of `https://` keeps it for `http://`, as
the dial and podvm's ureq did (no capability is lost); curl's list
`HTTP_PROXY_VARS_LOWER` does not read them.

# T-076: `pod-proxy`: redirects in the client

**Source:** the trial of the registry of podvm on `pod-proxy` (T-040, `44d1bd0`).
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The client follows no redirect. podvm's glue follows 301/302/303/307/308
for GET and HEAD, five at most, with `Authorization` kept to its host and no
step from `https://` to `http://` (the registry trial, `44d1bd0`); each
consumer would write the same.

## Premise

- Read: `crates/pod-proxy/src/client.rs`, `src/env.rs`, `src/error.rs`.

## Approach

`Request::redirects(n)` (0 by default): the client follows them for GET
and HEAD with podvm's rules; podvm's glue then goes. Tests of each rule.

## Prove

```sh
cargo test -p pod-proxy --all-features --test streamed
```

## Done

2026-11-06. `Request::redirects(n)` (the field `redirects: u8`, 0 by
default: no change for a request that does not ask). `Client::send` and
`send_streamed` go through one loop (`src/client/redirect.rs`), and the
blocking face through them. With n > 0 a `GET` or a `HEAD` follows 301,
302, 303, 307 and 308, at most n; another method, and a 3xx with no
`Location`, give the 3xx as it is. The `Location` resolves against the URL
that gave it (absolute, `//host/path`, `/path`, a relative path with `.`
and `..`, `?query`; the fragment goes). Each hop takes the proxy of its own
URL and the trust of the request; `Request::timeout` covers the heads of
the chain, `body_idle` the last body. `Authorization`,
`Proxy-Authorization` and `Cookie` go only to the scheme, host and port of
the first URL. A step from `https://` to `http://` is a `Failure`
(`a redirect from https:// to http:// is refused: FROM to TO`), and so is
one more redirect than n (`more than N redirects; the last one to URL`);
the URLs in the words have no query. `Response::url`, `Streamed::url` and
`blocking::Streamed::url()` give the URL of the answer (after redirects,
the last one); an answer of `http::exchange` has an empty `url`. Tests:
`tests/redirect.rs` (8: a 302 on the same host, each status, the
credentials and another port, a redirect over HTTPS with the trust of the
request, https to http refused, n=2 with 3 redirects, a `POST` and the
default, a relative `Location`), `a_redirect_is_followed` in
`tests/blocking_streamed.rs`, and `a_location_joins_its_base`
(`src/client/redirect.rs`). With the loop off, 7 of the 8 failed, for
example `a_302_to_another_path_of_the_host_is_followed` (`left: (302, "")`,
`right: (200, "ok")`); `a_post_and_the_default_get_the_redirect_as_it_is`
keeps the old behaviour. `cargo test -p pod-proxy --all-features` (178),
`cargo test -p pod-dns --all-features` (59), clippy, fmt, rustdoc with
`-D warnings`, `cargo todo check` and `check-size.py` pass. podvm's
redirect glue goes with `Request::redirects(5)` (`crates/pod-proxy/README.md`,
adoption map).

# T-077: `pod-proxy`: keep-alive connections in the client

**Source:** the trial of the registry of podvm on `pod-proxy` (T-040, `44d1bd0`).
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Each request of the client is a new TCP and TLS connection
(`Connection: close`); ureq kept a pool (the registry trial in podvm,
`44d1bd0`). A pull of many blobs from one registry pays a handshake each.

## Premise

- Read: `crates/pod-proxy/src/client.rs`, `src/env.rs`, `src/error.rs`.

## Approach

A small pool of idle connections for each host and port in `Client`,
with a limit of idle time; a streamed body returns its connection when it
was read to its end. A test counts the connections of three requests.

## Prove

```sh
cargo test -p pod-proxy --all-features
```

## Done

2026-11-06, the commit of this entry. `Client::with_keep_alive(on)` (and
`blocking::Client::with_keep_alive`), on by default: the registry pull
of podvm is the reason, and no test of a consumer shows a reason against
it. `Client::send`, `send_streamed` and each redirect take an idle
connection of the pool (`src/client/pool.rs`), shared by the clones of a
client. The key: the scheme, the host, the port, the way out (the same
`Arc<dyn Dial>`) and the trust (`Default`, the path of `File`, the `Arc`
of a caller's configuration). A connection goes back after an answer of
`HTTP/1.1` with no `Connection: close`, not 1xx, whose body was read to
its end by its length or its chunks (on the drop of `Streamed`); a body
dropped before its end closes it. Limits: `IDLE` 30 s, `PER_KEY` 4,
`TOTAL` 16. An idle connection that is closed, or has stray bytes, is
dropped before use; a `GET` or a `HEAD` that fails on an idle connection
before a byte of the answer goes again once on a new connection, another
method does not. With keep-alive on, the head has no `Connection` line;
off, `Connection: close`. `https_get` and `https_get_accepting` keep
`http::exchange` with `Connection: close` (a stream that the caller
opened), out of the pool. Tests: `tests/keep_alive.rs` (9) and
`tests/blocking_keep_alive.rs` (1), over a counting server
(`tests/kept/`). With keep-alive off by default (a plant), 7 of the 9 and
the blocking test failed, for example
`three_requests_to_one_host_use_one_connection` and
`the_blocking_client_keeps_its_connection` (`left: ("c1r1", "c2r1",
"c3r1")`); `with_keep_alive_off_each_request_opens_a_connection` does not
compile on the old code, and
`a_connection_that_the_server_closed_is_not_used` keeps the old
behaviour. With the retry off (a plant),
`a_get_on_a_stale_connection_goes_again_once` failed. Three tests that
waited for the close of a tunnel now drop the client
(`tests/blocking_streamed.rs`) or take the head of the proxy when it
comes (`tests/http_proxy.rs`); `tests/fetch.rs` checks that the head has
no `Connection` line. `cargo test -p pod-proxy --all-features` (188),
`cargo test -p pod-dns --all-features` (59), 30 loops of the tests of the
pool, clippy, fmt, rustdoc with `-D warnings`, `cargo todo check` and
`check-size.py` pass.

# T-078: `pod-services`: a second public Piping Server

**Source:** PodUtils/podssh#158 (COORD-004 of podssh, for PodUtils/podssh@T-497).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh: "podssh's PodUtils/podssh@T-497 wants a second public Piping Server after
`ppng.io`, tried only once the first failed. A host of another party is
pod-services' data now, so podssh asks it of podcrates rather than
compiling it in."

## Premise

- Read: the README of Piping Server lists `ppng.io`, `piping.onrender.com`
  and `piping.glitch.me`; podssh measured `/version` 1.12.9 on the second
  and 410 on the third; the owner's archive `ff-relay` found that the second
  holds a streamed request body until its end.

## Approach

`services/onrender-piping.toml` (kind `piping`, rank 1) with the facts
`streams-request-body` (false) and `idle-stop-minutes` (15, Render's free
services), and `ppng-piping` gets rank 0.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

2026-11-06. `the_piping_servers_come_in_their_order` passes, with each test
of `pod-services`. podssh reads `of_kind("piping")` from the release after
v0.6.0.

# T-079: `pod-services`: Tailscale's main DERP fleet after tailcat's

**Source:** PodUtils/podssh#159 (COORD-005 of podssh, for PodUtils/podssh@T-534).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh: "Q74 asks podssh to try Tailscale's main DERP fleet after tailcat's
four servers, once a short test shows that it lets podssh in. ... 27 of 28
relayed; `derp24b.tailscale.com` (hnl) was reset during TLS on this host,
likely by its proxy." The ask: a service beside `tailcat-derp`, in the order
of the regions' ids and each region's first server first, with the map's
URL and its date as the source.

## Premise

- Read: `https://login.tailscale.com/derpmap/default` on 2026-11-06: 28
  regions, 91 servers, none marked `Avoid` or `NoMeasureNoHome`.

## Approach

`services/tailscale-derp.toml` (kind `derp`, rank 1): one endpoint for each
server (`CODE-N`), its role the code of its region, its IPv4 and IPv6
addresses, in the order of the regions' ids and of the servers in each;
`tailcat-derp` gets rank 0. The watch reads `/Regions` of the map.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

2026-11-06. `the_derp_fleets_come_in_their_order` passes (tailcat first;
the first server `derp1f.tailscale.com` of `nyc`; 28 regions), with each test
of `pod-services`. podssh reads it from the release after v0.6.0.

# T-082: `pod-proxy`: the `Host` header of an IPv6 literal on port 443 (GitHub #20)

**Source:** GitHub #20
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Issue #20: `Client::https_get` and `https_get_accepting` write
`Host: ::1` for an IPv6 literal on port 443, and `Host: [::1]:8443` on
another port. RFC 9110, section 7.2, needs brackets in both cases. The
line `let host_header = if port == 443 { host.to_string() } else {
authority(host, port) };` is in `crates/pod-proxy/src/client.rs`. The
function `authority` in `crates/pod-proxy/src/host.rs` brackets a host
with a colon, but the port 443 branch skips it. `check_name` lets a
literal with colons pass.

## Premise

- Read: `crates/pod-proxy/src/client.rs`, `crates/pod-proxy/src/host.rs`.
  The siblings `crates/pod-proxy/src/client/request.rs` and
  `crates/pod-dns/src/get.rs` bracket the host correctly.
- Not measured: a TLS exchange with a server on `[::1]`.

## Approach

Add `host_header(host, port)` to `crates/pod-proxy/src/host.rs`. It
omits the port for 443 and brackets a host with a colon. Use it in
`crates/pod-proxy/src/client.rs`. The unit test of `host_header` is the
necessary check. The TLS test on `[::1]` is best effort: it skips when
the host has no IPv6 loopback.

## Prove

```sh
cargo test -p pod-proxy host_header
cargo test -p pod-proxy --test get
```

The unit test covers `[2001:db8::1]`, `[2001:db8::1]:8443`,
`example.com` and `example.com:8443`. A plant reverts the call in
`crates/pod-proxy/src/client.rs`; the test then fails.

## Done

2026-11-09, `394d1e6`, plant `4204dd8`. `host_header(host, port)` in `crates/pod-proxy/src/host.rs`, used by `Client::https_get_accepting`. `cargo test -p pod-proxy host_header`: `the_host_header_brackets_an_ipv6_literal_on_each_port` passes (`::1` and `2001:db8::1` on 443 and 8443, a bracketed literal, `example.com`). The plant `proxy-host-header-unbracketed` is caught. The TLS test on `[::1]` is not written (best effort in the entry).

# T-083: `pod-proxy`: the SOCKS5 datagram path (UDP ASSOCIATE and command 0x83) (GitHub #21)

**Source:** GitHub #21
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Issue #21: `pod-proxy` dials TCP only. `crates/pod-proxy/src/socks5.rs`
has the command `CONNECT` (0x01) only, and the crate has no UDP code.
The move of `pod-warp` (T-028) needs the framing of podnet
(`PodUtils/podnet:crates/podnet-netns/src/upstream.rs`):
`socks5_udp_in_stream`, `udp_associate`, `wrap_udp`, `wrap_udp_name`,
`write_udp_frame`, `read_udp_frame`. A refused command 0x83 (reply 0x07)
must be a `DialError` variant. T-020 (`pod-session`, UDP in a stream) and
T-023 cover other mechanisms.

## Premise

- Read: `crates/pod-proxy/src/socks5.rs` (337 lines),
  `crates/pod-proxy/src/error.rs`, `docs/design.md` (the `pod-warp` row).
- Call C23 (`docs/decisions.md`) puts the framing in `pod-proxy`.
- Not measured: the size of the new module.

## Approach

A new module `socks5/udp.rs` under `crates/pod-proxy/src/` (the file
stays under 500 lines), exported from `crates/pod-proxy/src/lib.rs`. A
new variant `DialError::UdpRefused`. Update the `pod-warp` row of
`docs/design.md` and name the boundary with T-020: `pod-session` keeps
its own UDP-in-a-stream adapter.

## Prove

```sh
cargo test -p pod-proxy --test socks5_udp
sh scripts/plant-each.sh
```

Mock servers test the 0x83 round trip, the reply 0x07 followed by
ASSOCIATE, a close after 0x83 (a `DialError`), and the byte layout with
`Ok(None)` on end of stream. A plant flips the length prefix.

## Done

2026-11-09. Commits `176a8d9` (the module), `9995003` (the plant),
`8a22c7f` (the bound of the test). `crates/pod-proxy/src/socks5/udp.rs`
(204 lines) is `pod_proxy::udp`: `open_in_stream` (0x83), `associate` (UDP
ASSOCIATE), `write_frame`, `read_frame`, `wrap`, `wrap_name`, and the
constants of the commands. The reply 0x07 to 0x83 is
`DialError::UdpRefused` (stage Proxy, class Unsupported); a refusal of a
rule is a `ProxyRefused` (403), a close or a break of the protocol is a
`ProxyProtocol`. `wrap_name` refuses a name of more than 255 bytes
(`InvalidTarget`); podnet cut it. The caller dials the proxy and gives the
stream. `tests/socks5_udp.rs` (8 tests): the 0x83 round trip, 0x07 then
ASSOCIATE, a close after 0x83, the refusals, the bound address of each
type, the bytes of the frame and of the header, `Ok(None)` at the end of
the stream. Plant `proxy-udp-frame-length` (a length in little endian):
caught. `SOURCES` of `pod-proxy` has a block of `PodUtils/podnet` at
`29ba18a` for the file upstream.rs of `podnet-netns`: podnet freezes the
file. The `pod-warp` row of `docs/design.md` names the boundary with
T-020.

podnet took the datagram path in podnet `127c095` (PodUtils/podnet#417,
PodUtils/podnet@T-224): `PodUtils/podnet:crates/podnet-netns/src/upstream.rs` calls `pod_proxy::udp`. The
block `repo PodUtils/podnet 29ba18a` of `crates/pod-proxy/SOURCES` has
`taken 127c095`; `check-sources.py` reads 0 changes. The freeze of
GitHub #42 ends.

# T-089: `pod-services`: `tailscale-derp` watches the hosts and holds the four missing servers (GitHub #27)

**Source:** GitHub #27
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Issue #27: the only watch of
`crates/pod-services/services/tailscale-derp.toml` is
`pointer = "/Regions"`. It does not compare the hosts. The map of
2026-11-07 has 95 nodes and the file has 91 endpoints. The servers
`derp1j`, `derp1k`, `derp4k` and `derp4l` are missing. The sibling
`crates/pod-services/services/tailcat-derp.toml` uses
`member = "HostName"` and `role = "region"`.

## Premise

- Read: both files, and the `http-json` row of
  `crates/pod-services/README.md`. `grep -c '^\[\[endpoint\]\]'` gives 91.
- Not measured: the live map (no egress in a cloud session).
- The watch runs only when T-050 builds the runner; the data change does
  not wait for it. T-079 added the fleet.

## Approach

Add `member = "HostName"` and `role = "region"` to the watch. Add the
four servers, with the addresses and `read` dates of the live map, in the
order of the file. T-050 gets a line for the "count" watch kind.

## Prove

```sh
cargo test -p pod-services
```

The compare script of issue #27 (live map against the file) prints no
host in either difference list. It needs egress: run it in a workflow or
let the owner run it.

## Done

2026-11-09, `fa09d1e`. The live map (`https://controlplane.tailscale.com/derpmap/default`, read 2026-11-09) has 95 nodes; the file had 91 and no extra host. The servers `derp1j`, `derp1k` (`nyc-5`, `nyc-6`), `derp4k` and `derp4l` (`fra-6`, `fra-7`) have their addresses and a `read` date. The watch of `/Regions` has `member = "HostName"`; it has no `role`: the roles of the file are the codes of the regions, so no endpoint has the role `region`, and with no `role` the watch compares each endpoint (`crates/pod-services/README.md`). `cargo test -p pod-services`: `the_tailscale_fleet_holds_the_four_servers_and_a_watch_of_the_hosts` passes. The compare of the live map against the file printed no host in either list. The line for the watch kind "count" in T-050 is not added: the watch uses `http-json` with `member`.

# T-090: `pod-services`: `ajam-relay` watches its seven hosts and the pool (GitHub #28)

**Source:** GitHub #28
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Issue #28: `crates/pod-services/services/ajam-relay.toml` has 7
endpoints (`default` and 6 `seed-*`) and 3 watches (`/limits`,
`/version`, `rdap`). No watch names a host. The six seeds are the default
pool of podssh and podnet. The note "in the member pool" has no re-read.
The sibling `crates/pod-services/services/ajam-ts-relay.toml` uses
`tls-name`.

## Premise

- Read: the file, its sibling, and the watch forms of
  `crates/pod-services/README.md`.
- Not measured: the live pool.
- The run of the watches waits for T-050; the data change does not.

## Approach

Add three watches: `tls-name` (role `seed`, and the endpoint `default`),
`http-json` with `pointer = "/pool"`, `member = "host"`, `role = "seed"`,
and `http-status` with role `seed`, path `/health`, status 200.

## Prove

```sh
cargo test -p pod-services
grep -c 'kind = "tls-name"' crates/pod-services/services/ajam-relay.toml
```

The `grep` prints 2 or more.

## Done

2026-11-09, `09cfb80`. `ajam-relay.toml` has two `tls-name` watches (role `seed`, endpoint `default`), an `http-json` watch (`/pool`, `member = "host"`, `role = "seed"`) and an `http-status` watch (role `seed`, `/health`, 200). `grep -c 'kind = "tls-name"'` prints 2; `cargo test -p pod-services`: `the_relay_watches_its_hosts_and_its_pool` passes. The live `/relays.json` has a list `pool` of objects with a `host` member. The run of the watches waits for T-050.

# T-091: `pod-dns`: `Way::lookup` refuses a name that is not DNS-safe (GitHub #29)

**Source:** GitHub #29
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Issue #29: `Way::lookup` and `Way::lookup_with` reach `Doh::target` with
no `dns_safe` check. The JSON arm of `Doh::target` writes `?name={name}`
raw into the query string. A space, `&`, `#` or `%` in the name changes
the question. `dns_safe` is in `crates/pod-dns/src/lib.rs`. The files
`crates/pod-dns/src/question.rs`, `crates/pod-dns/src/wire.rs` and
`crates/pod-dns/src/resolver.rs` apply it; `crates/pod-dns/src/way.rs`,
`crates/pod-dns/src/ask.rs` and `crates/pod-dns/src/doh.rs` do not.
`crates/pod-proxy/src/http.rs` refuses only CR and LF.

## Premise

- Read: the files above. `grep dns_safe crates/pod-dns/src/lookup.rs`
  has no hit.
- Not measured: the answer of a public resolver to a changed question.

## Approach

Check `dns_safe` in `ask_kept` (`crates/pod-dns/src/ask.rs`) and give
`Missed::words` on failure. Percent-encode the name in the JSON arm of
`Doh::target`. Keep the check of the wire form.

## Prove

```sh
cargo test -p pod-dns refuses_a_name
sh scripts/plant-each.sh
```

The tests: `a b.example`, `a&b.example`, `x#y.example` and
`a%b.example` give `Err`; `relay.example` and `a-b_c.example` keep their
target. A plant removes the new check.

## Done

2026-11-09, `e81f5f2`, plant `1959e37`. `ask_kept` refuses a name that is not DNS-safe with `Missed::words`; the JSON arm of `Doh::target` percent-encodes the name. `cargo test -p pod-dns`: 45 unit tests and the tests of `tests/` pass, among them `refuses_a_name_that_changes_the_question` (`a b.example`, `a&b.example`, `x#y.example`, `a%b.example`; the same through `lookup_with`) and `the_json_name_is_percent_encoded` (`relay.example` and `a-b_c.example` keep their target). The plant `dns-name-not-checked` is caught.

# T-096: `pod-proxy` README: the six variables of `Rules::http_proxy_vars` (GitHub #34)

**Source:** GitHub #34
**Category:** docs
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Issue #34: the row of `crates/pod-proxy/README.md` for
`Rules::http_proxy_vars` lists 4 variables for each list. Each list has 6
entries in `crates/pod-proxy/src/env.rs`. The test
`crates/pod-proxy/src/env_tests.rs` pins the fallback to `HTTPS_PROXY`
for the default list only. `HTTP_PROXY_VARS_UPPER_FIRST` appears there in
a helper only.

## Premise

- Read: the README, `crates/pod-proxy/src/env.rs`,
  `crates/pod-proxy/src/env_tests.rs`.
- Not measured: the behaviour of a consumer with the two missing names.

## Approach

List the 6 variables of each list. State the fallback for both lists in
the other places of the README that describe it. Add a test for
`HTTP_PROXY_VARS_UPPER_FIRST` in `crates/pod-proxy/src/env_tests.rs`.
Option: a check that the row lists as many names as the code.

## Prove

```sh
cargo test -p pod-proxy env_tests
cargo todo check
```

## Done

2026-11-09. Commit `4865802`. The row of `Rules::http_proxy_vars` and the
two places that describe the fallback list the six variables of each list.
The new test `the_upper_case_first_list_of_http_ends_with_the_proxy_of_https`
in `crates/pod-proxy/src/env_tests.rs` pins the order and the fallback to
`https_proxy` and `HTTPS_PROXY` of `HTTP_PROXY_VARS_UPPER_FIRST`.
`cargo test -p pod-proxy env_tests`: the test passes. `cargo todo check`:
the record agrees.

# T-112: `pod-services`: the party of each service as a filter, and the effective set as JSON (GitHub #35)

**Source:** GitHub #35 (A-S-04)
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podssh needs one switch over the services of other parties (`PODSSH_PUBLIC=off`, `fallback` or `default`).
Each service file of `pod-services` names its party.

## Premise

- Read: `crates/pod-services/` and the ask of A-S-04.
- Not measured: a dial recorder.

## Approach

Add `of_party` and a filter by own or third party. Give the effective set as JSON. The switch stays in
podssh.

## Prove

```sh
cargo test -p pod-services
```

## Done

2026-12-05, `ea191545` (plant `547ff7a4`). The optional bool key `own` of a service file (`false` when not given) marks a service of PodUtils, its owner or the consumer; the nine built-in files of the parties `PodUtils` and `ajam.dev, the owner of PodUtils` set it. `Party::{Own, Third}`, `Service::of_party`, `pod_services::of_party(Party)` and `Catalog::of_party(Party)` filter the set in its order (an overlay file names its own party). The feature `json` gives `json::document(services)`: `{"schema": 1, "services": [...]}`, each service with `id`, `kind`, `party`, `side` (`own` or `third`), `about`, `rank` and the `name`, `role` and `url` of each endpoint. The feature `schema` gives its schema, `schemas/services-set.v1.schema.json` (a `new` row in `schemas/CHANGES.md`), generated from the wire types. Calls C1590, C1591. `cargo test -p pod-services`: 115 passed; `cargo test -p pod-services --all-features`: 122 passed, with `tests/party.rs` (`a_built_in_service_is_own_only_when_podutils_or_its_owner_runs_it`, `the_two_parties_split_the_set_and_keep_its_order`, `a_file_of_the_overlay_names_its_party`, `the_json_of_a_set_gives_each_service_with_its_side_and_its_urls`), `json::schema::tests` (the file is the schema of the types; boon validates each built-in set and refuses four bad sets) and `the_key_own_is_a_bool_and_false_when_it_is_not_given`. Clippy with and without features is clean. The plant `services-own-key-ignored` is caught; `plant-each.sh --apply`: 0 stale. Hand-off line: `pod-services`: `own` in a service file, `Party` and `of_party` filter the own and third-party services, and `json::document` (feature `json`) gives the effective set as JSON (`services-set.v1`) for `podssh status --json` (A-S-04, podssh T-711).

# T-125: `pod-dns`: one kept connection for each DoH server (PodUtils/podnet#413)

**Source:** PodUtils/podnet#413, ask 5 (PodUtils/podnet@T-175, PodUtils/podnet#370)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Each DoH query opens a new TLS connection: the exchange of `pod-dns` sends `Connection: close`
through `pod-proxy`.

## Premise

- Read: the ask of podnet; the keep-alive of the client of `pod-proxy` (T-077).
- Not measured: the time of N queries with one connection.

## Approach

Keep one connection for each server and way out in `Resolver`, through the keep-alive of
`pod-proxy`; close it after about 5 s idle; one reconnect; the deadline covers one exchange. A
loopback test: N queries, one connection.

## Prove

```sh
cargo test -p pod-dns --all-features
```

## Done

2026-11-09, `5d3f791`, plant `d4e9244`. `Kept` (`crates/pod-dns/src/kept.rs`) holds at most one connection for each host and port, 5 s idle; `Resolver` owns one and a `Way` has the field `kept` (`None`: a connection for each question). HTTP/1.1 uses the new `pod_proxy::http::exchange_keep`; HTTP/2 keeps its `SendRequest`. A kept connection that failed gets one reconnect. `cargo test -p pod-dns --all-features`: `many_questions_use_one_connection` (four questions, one connection), `a_closed_connection_is_replaced_by_one_reconnect`, `no_kept_connection_opens_one_for_each_question`; `cargo test -p pod-proxy --test http`: `exchange_keep_gives_the_stream_back_only_when_it_can_carry_another_request`. The plant `dns-connection-not-kept` is caught. Not measured: the time of N queries with one connection.

# T-126: `pod-dns`: a pin table that the caller can replace (PodUtils/podnet#413)

**Source:** PodUtils/podnet#413, ask 6 (PodUtils/podnet@T-172, PodUtils/podnet#367)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A caller cannot pin a name that becomes resolvable while the process runs: the pins of the
resolver are fixed at its start.

## Premise

- Read: the ask of podnet; `pod_core::Resolve::pinned`.
- Not measured: a change.

## Approach

A pin table of the resolver that the caller can replace at run time (an `Arc` swap). A test that
replaces a pin between two lookups.

## Prove

```sh
cargo test -p pod-dns --all-features
```

## Done

2026-11-09, `3fb3d0c`, plant `6a803a5`. `Resolver::set_pins` swaps the table (an `Arc` under a lock), `Resolver::pins` reads it; `Settings::pins` is the first table. `cargo test -p pod-dns --all-features`: `a_pin_table_replaced_at_run_time_counts_from_the_next_lookup` (a pin set after the start, a replacement between two lookups, an empty table) and `the_pins_of_the_settings_are_the_first_table` pass. The plant `dns-pins-not-replaced` is caught.

# T-127: `pod-services`: the file host of PyPI (PodUtils/podnet#413)

**Source:** PodUtils/podnet#413, ask 7 (PodUtils/podnet@T-182, PodUtils/podnet#378)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`podnet doctor --agent` checks the host of a package index only. podnet reads the file hosts of
docker and cargo from the answers of the index; PyPI names its file host in no answer.

## Premise

- Read: the ask of podnet.
- Not measured: the host from a session.

## Approach

A service file for `files.pythonhosted.org` (the file host of PyPI), in the form of the docker
registry file, with a source and a watch.

## Prove

```sh
cargo test -p pod-services
```

## Done

2026-11-09, `c1e17f2`. `crates/pod-services/services/pypi-files.toml`: the kind `package-files`, the endpoint `files` (`files.pythonhosted.org`, no address: a CDN serves it), the fact `probe-path` (the wheel of a release) and the watches `tls-name` and `http-status` (200 on the probe path, read 2026-11-09). `cargo test -p pod-services`: `the_file_host_of_pypi_is_a_service` passes.

# T-130: `pod-services`: the public Wisp servers, a kind `wisp-public` (PodUtils/podssh#175)

**Source:** PodUtils/podssh#175 (COORD-008 of podssh; PodUtils/podssh@T-535, the owner's ruling Q75 of podssh)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh's fallback tries the public Wisp servers after its own forwarders
(the kind `forwarder`, last `wisp-forwarder`). podssh holds no host of
another party, so the list must be data of `pod-services`. No kind
`wisp-public` exists; podssh reads an empty list today.

## Premise

- Read: the ask (PodUtils/podssh#175); `crates/pod-services/services/wisp-forwarder.toml` (the form, its watches).
- Not read: the public Wisp servers and their pages; `PodUtils/podssh:docs/carriers.md` (the sweep of 2026-11).

## Approach

A kind `wisp-public`: one service file for each server, with `[rank]`
after `wisp-forwarder`, one endpoint `forwarder` (scheme `wisp+wss`, host,
port, path), the facts `word` (unique among `forwarder` and
`wisp-public`), `template` (`wisp+wss://HOST/PATH/`) and `note` (the
server, its operator, its terms and limits, a filter of port 22 or of
names), each with a `source` (URL and the date read), and the watches of
`wisp-forwarder` (websocket-upgrade, forward-banner to `github-ssh`).
A server qualifies only when (Q75) its operator runs it for the use of
others and says so on a page of its own, with no account, on the
operator's own domain; and (Q79) the domain does not look taken over, the
server does not come from the list of a web proxy, and the sweep of
2026-11 did not flag it. A short live check: a forward to `github.com:22`
gives GitHub's version line, from GitHub Actions. If no server qualifies,
a note on PodUtils/podssh#175 is the answer.

## Prove

```sh
cargo test -p pod-services
```

The live check of each server runs in a dispatched workflow; its run id
goes in the Done section.

## Done

2026-11-10, commit `c4c9197`. No server qualifies; no file of the kind `wisp-public` exists, and the answer is a note on PodUtils/podssh#175 (written by the parent session). What was looked at: the search mirrors (queries for public Wisp servers, lists of them, "free to use" pages), the TitaniumNetwork and Mercury Workshop pages, the READMEs of the server projects (wisp-server-python, wisp-js, epoxy-tls, ghostproxyofficial/wisp-server, wasmer/wisp-server), the v86 networking page, and `PodUtils/podssh:docs/carriers.md` (the sweep of 2026-11-02). Result:

* `wisp.mercurywork.shop` (Mercury Workshop): already the kind `forwarder` (`wisp-forwarder`); not repeated.
* `anura.pro` (Mercury Workshop): the Wisp server of the demo of its own web proxy, not offered to others; flagged by the sweep.
* `relay.widgetry.org`: the wsproxy of v86's example, not a Wisp server for others (the sweep).
* The 76 servers of the lists of web proxies: refused by Q79 (a web proxy's list; 54 flagged as other parties' domains).
* The server projects (ghostproxyofficial and the others): software for the user's own deployment; no page of an operator that offers a running server to others (read 2026-11-10).

No page of an operator, on the operator's own domain, offers a Wisp server to others with no account (Q75), apart from Mercury Workshop's. The test `a_wisp_server_is_a_wss_forwarder_with_a_unique_word` in `crates/pod-services/tests/public_carriers.rs` holds the rules for a file that a later session adds: a `forwarder` endpoint on `wisp+wss`, a unique `word`, the two watches. `cargo test -p pod-services` passes. No live run is needed: no server.

# T-133: `pod-services`: the public proxy lists and nodes, the kinds `proxy-list` and `proxy-node` (PodUtils/podssh#177)

**Source:** PodUtils/podssh#177 (COORD-010 of podssh; PodUtils/podssh@T-574, the rulings Q78, Q79 and Q90 of podssh)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

podssh's last fallback of its forward road (for `podssh ssh` only) tries the
public proxy nodes of aggregator lists (VLESS and Trojan). podssh names no
host of another party, so the lists and a short list of nodes must be data of
`pod-services`. The kinds `proxy-list` and `proxy-node` do not exist; podssh
reads an empty catalog today and changes no behaviour.

## Premise

- Read: the ask (PodUtils/podssh#177), with the fields of each kind.
- Not read: the public lists, their maintainers and their nodes.

## Approach

`proxy-list`: one service for each public list of `vless://` and `trojan://`
share links at an https URL (`party` the maintainer, `[rank]`, one endpoint
`list` with `path`, a fact `note` with how often the list changes and the
share of VLESS or Trojan nodes on 443, a watch `http-status` 200).
`proxy-node`: the short list for a host that cannot fetch a list (Q90): one
service for each node (the endpoint as the link gives it, a fact `link` in
the form podssh's `Server::parse` reads, no `flow=`, no `security=reality`,
VLESS `type` `ws` or `xhttp`, Trojan `type` `tcp` or `ws`), and a watch that
carries GitHub's SSH version line through the node before each release.
Each entry keeps the rules of the ask: a source for each fact (Q79); no host,
SNI or `Host` under `.edu`, `.k12.`, `.ac.`, `.sch.`, `.gov`, `.mil` or a
church's name, and none that fronts another party's name; port 443 with TLS,
and a public address or one name for host, SNI and `Host`; no VMess
(PodUtils/podssh@T-573); at most one short probe a day to each list and node. The share links
of public nodes go in `.github/secrets-allow.txt` with the reason. If no list
or node qualifies, a note on PodUtils/podssh#177 is the answer.

## Prove

```sh
cargo test -p pod-services
```

The live check of each node runs in a dispatched workflow; its run id goes in
the Done section.

## Done

2026-11-10, commit `c4c9197`. Partial: the files and the test are done; the live check of the nodes remains (no workflow of this shape exists in podcrates: the runner of the watches is T-050, and the egress of a cloud session is an allowlist).

Lists (kind `proxy-list`, read 2026-11-10, each file counted on the day of the read; the maintainer's repository README names the file):

* `barry-far-list`: https://raw.githubusercontent.com/barry-far/V2ray-Config/main/All_Configs_Sub.txt (MIT; source https://github.com/barry-far/V2ray-Config): 8777 nodes, 7076 VLESS or Trojan, 4299 of those on 443, 314 that podssh takes.
* `mahdibland-list`: https://raw.githubusercontent.com/mahdibland/V2RayAggregator/master/sub/sub_merge.txt (source https://github.com/mahdibland/V2RayAggregator): 4585 nodes, 766 VLESS or Trojan, 406 on 443, 146 that podssh takes.
* `v2go-list`: https://raw.githubusercontent.com/Danialsamadi/v2go/main/AllConfigsSub.txt (source https://github.com/Danialsamadi/v2go): 589 nodes, 288 VLESS or Trojan, 188 on 443, 6 that podssh takes.

Nodes (kind `proxy-node`, from the lists above; each link is a line of the list, with no name after `#`):

* `node-bolab-trs02` (trs02.bolab.net, Trojan tcp), `node-bonds-sg1` (sg1-trojan.bonds.id, Trojan tcp), `node-udpgw-trojan1` (trojan1.udpgw.com, Trojan tcp), `node-tr202607-nl1` (nl-1.tr202607.com, Trojan tcp): the list of mahdibland.
* `node-xhttp-193-160-208-240` (193.160.208.240) and `node-xhttp-78-17-39-129` (78.17.39.129): VLESS xhttp with TLS, a public address for host and SNI; each is in the lists of barry-far and Danialsamadi.

Rules applied: port 443 with TLS; one name for host, SNI and Host, or a public address; no `flow=`, no `security=reality`; VLESS `type` ws or xhttp; Trojan `type` tcp or ws; no VMess; no host under `.edu`, `.k12.`, `.ac.`, `.sch.`, `.gov`, `.mil`. The domains of the named nodes have no category of adult or security at the domain mirror (read 2026-11-10); `udpgw.com` is in the category Anonymizer (a name made for a proxy).

Left out: the other lists (MatinGhanbari/v2ray-configs: 3 nodes qualify; Pawdroid/Free-servers: none; the lists of Epodonios, ebrasha and soroushmirzaei: no file at the path read); the aggregator sites with their own subscription pages (their terms were not read). Left out of the nodes: each host that looks taken over or that fronts another party's name (`onecloudtraining.com`, `lnmarketplace.net`, `findlocaljobnetworkandbuildcommunityconnections.com`, `pleadcourt.org`, `gadgetflow.my` and similar names; read 2026-11-10); each node whose SNI or Host differs from its host (a front); the nodes on the platforms `*.up.railway.app`, `*.onrender.com`, `*.workers.dev` and `*.hf.space` (a project of one user on another party's platform, removed within days); the Trojan node `au.tronsg.com` (its password holds an `@`, which a parser can read in two ways); all VMess, Reality and `flow=` lines.

Files: `crates/pod-services/services/{barry-far-list,mahdibland-list,v2go-list}.toml` and `node-*.toml` (6). The watch of a node is a new kind `proxy-banner` (`fact`, `target`), listed in the README; its runner is T-050. `crates/pod-services/tests/public_carriers.rs` (6 tests) holds the rules. `cargo test -p pod-services` passes.

The live check (T-050): `services.yml`, run 42803032733 (GitHub Actions, 2026-11-10): the three lists answer 200; `node-bolab-trs02` and `node-bonds-sg1` time out on the TCP connect, `node-udpgw-trojan1` refuses the TLS name (`UnrecognisedName`), `node-tr202607-nl1` answers the Trojan request with `HTTP/1.1 400 Bad Request` (a password that it no longer takes); the two XHTTP nodes are skipped (T-152). The nodes that fail leave or change by T-157.

The clause of before: the live check (Q75, Q90), before the tag that carries the nodes: for each node, a session through its share link to `github.com:22` gives GitHub's SSH version line (`SSH-2.0-...`), from GitHub Actions; at most one short probe a day to each list and node; each node that fails leaves by a change of its file. For each list: a GET gives 200 (`http-status`). `.github/secrets-allow.txt`: a line for each finding of the scanner on the links, when the run of `secrets.yml` on the push names one (the link has no `user:password` form).

# T-135: `pod-services`: Pinggy's SSH inside TLS, its host key and its facts (PodUtils/podssh#178)

**Source:** PodUtils/podssh#178 (COORD-011 of podssh; PodUtils/podssh@T-548)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh's node dials SSH inside TLS to Pinggy and pins the host key. The
service `pinggy` has the endpoint `ssh` (raw SSH) and the fact
`dashboard-host` only. podssh keeps the rest as constants.

## Premise

- Read: the ask (PodUtils/podssh#178); the pages `pinggy.io/docs/client_behind_proxy/`,
  `pinggy.io/docs/tls_tunnels/` and `pinggy.io/`, through read.web.pkgforge.dev on
  2026-11-09. Each value is on its page.
- Not read: a live SSH handshake with the edge.

## Approach

Add to `services/pinggy.toml`, with no change to what is there: the endpoints
`ssh-tls` (port 443) and `ssh-tls-alt` (port 7878), scheme `ssh+tls`, `sni`
`free.pinggy.io`; the facts `host-key-sha256`, `tunnel-zone` and
`free-tunnel-minutes` (unit `min`); a watch `ssh-host-key` on the endpoint
`ssh` that names the fact. The schema takes any scheme, unit and watch word,
so its code does not change. The README lists the scheme, the unit and the
watch kind. The runner of the kind is T-050.

## Prove

```sh
cargo test -p pod-services
```

## Done

2026-11-09, `48539d2`. `crates/pod-services/services/pinggy.toml` holds the two endpoints, the three facts and the watch `ssh-host-key`. `crates/pod-services/README.md` lists `ssh+tls`, `min` and the kind. `cargo test -p pod-services`: `pinggy_has_ssh_inside_tls_and_its_host_key` passes.

# T-151: `pod-services`: the watch scripts of podssh and podnet that the watches replace leave them

**Source:** T-050 (the scripts of the inventories that `services.yml` now does).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

podssh and podnet still watch facts that `pod-services` holds and that
`services.yml` watches each day. Two checks of one fact drift. podssh:
`PodUtils/podssh:scripts/check-domain.py` (the expiry of `ajam.dev`; a step of
`relay-watch.yml`, and the issues of `relay_watch.py`),
`PodUtils/podssh:scripts/check-relay-limits.py` (the limits of `/relays.json` against
`PodUtils/podssh:crates/podssh-probe/facts/relay-limits.toml`; steps of `relay-watch.yml`
and `build.yml`), `PodUtils/podssh:scripts/check-upstream.py` (cloudflared against
`quick/cloudflared-pin.txt`; `upstream.yml`), and the parts `roots`,
`discover`, `matrix`, `api` and `through` of
`PodUtils/podssh:scripts/quick-tunnel-edge.py`, which measure the edge as
`scripts/services/edge-facts.sh` does. podnet: `tools/check-upstream.py`
(cloudflared against `src/cloudflare/cloudflared-pin.txt`;
`upstream.yml`). Each compares a file of the consumer that the consumer
reads today; the consumers did not take the rows of `relay-limits.toml`
and `cloudflared-pin.txt` of the adoption maps.

## Premise

- Read: podssh `961acb1` and podnet `5bf153d` (the files above, their
  workflows); the adoption maps of `crates/pod-services/README.md`.
- Not done: no trial of podssh; the take of the pin of cloudflared waits
  for `pod-cloudflare` (T-029) or the take of the facts.

## Approach

1. podssh: when its code reads the limits of `ajam-relay` (the row of
   `relay-limits.toml`), a trial `adoption/podssh/pod-services-watch.*`
   removes `check-domain.py`, `check-relay-limits.py`, their steps and
   the domain part of `relay_watch.py`, and keeps the relay spec (T-047).
   `services.yml` opens no issue: the red daily run is the signal, or an
   issue step joins `services.yml` first (a call of this entry).
2. podssh and podnet: `check-upstream.py` and `upstream.yml` leave with
   the take of the facts `cloudflared-*` (the rows `cloudflared-pin.txt`).
3. podssh: the generic parts of `quick-tunnel-edge.py` go to
   `scripts/services/` beside `edge-facts.sh`; its `run` and `relay` parts
   stay (they run podssh and cloudflared).

## Prove

```sh
sh scripts/adoption.sh podssh pod-services-watch
sh scripts/adoption.sh podnet pod-services-watch
```

# T-152: `pod-services-watch`: `proxy-banner` speaks no VLESS over XHTTP

**Source:** T-050 (the live run: two nodes skipped).
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The watch `proxy-banner` speaks Trojan and VLESS over TCP, with or without
TLS. The nodes `node-xhttp-193-160-208-240` and `node-xhttp-78-17-39-129`
are VLESS over XHTTP (`mode=auto`, `mode=packet-up`, `alpn=h2,http/1.1`):
the watch reports them `skipped`, so no daily check proves that they carry
a session (T-133, the live check of the nodes).

## Premise

- Read: the links of the two files; the code of `src/proxy.rs`.
- Not read: the XHTTP transport of Xray (its modes, its paths and its
  padding) at its source.

## Approach

Read the XHTTP transport of Xray-core at a pinned commit. Add the
packet-up mode over HTTP/1.1 and HTTP/2 (`pod-proxy`'s client for the
uploads, a streamed GET for the downloads) to `proxy-banner`, with a
stand-in test of each mode and a plant. A node that no mode reaches leaves
the data (podssh decides, PodUtils/podssh#177).

## Decision

C52 (`docs/decisions.md`). The client follows XTLS/Xray-core at
`c43ee98ec7c5a9d34b32cedf891b4c8707e9c8b0` (`transport/internet/splithttp/`,
read 2026-11-11). `auto` is `packet-up` for TLS and for no security. The
HTTP version is the protocol that the server chose by ALPN; with no
choice, the version of Xray's client (`decideHTTPVersion`). The other forms
stay `skipped`, with the reason.

## Prove

```sh
cargo test -p pod-services-watch --test watches -- ssh:: xhttp::
sh scripts/plant-each.sh services-xhttp-no-sequence
```

## Done

2026-11-11, the commit of this entry.

Read: XTLS/Xray-core at `c43ee98ec7c5a9d34b32cedf891b4c8707e9c8b0`, the
default branch: `dialer.go`, `client.go`, `config.go`, `xpadding.go`,
`hub.go` and `upload_queue.go` of `transport/internet/splithttp/`, and
`transport/internet/tls/config.go` (the default ALPN: `h2`, `http/1.1`).

What the watch speaks now (`crates/pod-services-watch/src/xhttp.rs`):
VLESS over XHTTP in the mode `packet-up`, with TLS or with no security. A
streamed GET of `PATH/SESSION` carries the downloads. A POST of
`PATH/SESSION/0` carries the VLESS request of
`crates/pod-services-watch/src/proxy.rs` (the same bytes as over TCP); the
watch then reads the VLESS answer and the banner as over TCP. Each request
has the padding `x_padding` (100 to 1000 `X`) in the query of a `Referer`.
The session id is a random UUID of version 4. The path has a `/` at each
end and keeps the query of the path of the link. TLS offers the `alpn` of
the link, else `h2` and `http/1.1` (`Net::tls_alpn`). HTTP/1.1: the GET and
the POST each on a connection of their own, through `pod_proxy::http`
(`exchange`, `read_head`, `Body`). HTTP/2: two streams of one connection,
through `h2`. Skipped, with the reason: the modes `stream-up` and
`stream-one`, HTTP/3, the `extra` settings of a link, a VLESS `flow` or
`encryption`.

Dependencies: `h2`, `http` and `bytes` (pure Rust; in the workspace for
`pod-dns` and `pod-ws`). `pod_proxy::Client` speaks HTTP/1.1 alone, and it
takes the host of its URL as the dial target, the server name and the
`Host` together.

Fixed in the same work: `Link::parse` percent-decodes the user and each
value of the query (a path `%2F...`, a password with `%40`); the transport
names `raw` (the new name of `tcp`) and `splithttp` (the old name of
`xhttp`) are spoken; a VLESS answer with a version other than 0 is a
failure; the helper of the test certificates
(`crates/pod-tls/tests/common/cert_encoding.rs`) printed two debug lines
for each certificate.

Tests (`crates/pod-services-watch/tests/watches/xhttp.rs`, 3):
`proxy_banner_speaks_xhttp_packet_up_over_http1` (a stand-in node on
HTTP/1.1 over TLS; a path with a query, percent-encoded; a path that the
node refuses gives `answered HTTP 400`),
`proxy_banner_speaks_xhttp_packet_up_over_http2` (a stand-in node on
HTTP/2 over TLS, the server of `h2`, with the forms of the links of the
two nodes), `proxy_banner_skips_an_xhttp_form_that_it_does_not_speak`. Each
stand-in checks the host, the path and its query, the padding, the session
id, and the sequence numbers from 0 in order; then it sends the VLESS
answer and a banner. `cargo test -p pod-services-watch --all-features`: 34
passed. `cargo test -p pod-services --all-features`: passed.

Plant: `scripts/plants/services-xhttp-no-sequence.plant` (each upload with
no sequence number). Applied by hand: both tests of `packet-up` failed
(`the XHTTP upload answered HTTP 400`); then reversed. The patch of
`scripts/plants/services-trojan-no-password.patch` moves to the new line of
the Trojan request; applied by hand, its test failed.
`sh scripts/plant-each.sh services-xhttp-no-sequence services-trojan-no-password`:
2 caught, 0 missed or stale.

Not run: a live node. The sandbox reaches no proxy node. The next run of
`services.yml` checks the two nodes.

# T-153: `pod-services`: the services `serveo` and `ssh-j` (PodUtils/podssh#182)

**Source:** PodUtils/podssh#182 (COORD-015 of podssh; PodUtils/podssh@T-549, PodUtils/podssh@T-570, the ruling Q78 of podssh)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh's Serveo road and ssh-j road are last fallbacks. podssh names no
host of another party in its code, so each road reads its server from
`pod-services`, which had neither service.

## Premise

- Read: https://serveo.net/docs/ (2026-11-10): port 443 and port 22, the
  jump by alias, and the Ed25519 host-key fingerprint
  `SHA256:GnmVK+70U6GqbupoV+gg7LnHHUsW1IjrK0cLqvDJxIk` (the RSA fingerprint
  on the same page is an example of a user key). https://ssh-j.com/
  answers 200; its host key is not read yet.

## Approach

`services/serveo.toml` (endpoints `ssh-443`, `ssh`; the fact
`host-key-sha256`; the watch `ssh-host-key`) and `services/ssh-j.toml`
(endpoint `ssh`; the watch `ssh-banner`); a row of each in the README.

## Prove

```sh
cargo test -p pod-services
```

## Done

2026-11-10. Commit: the commit that names T-153. `cargo test -p
pod-services` passes. The host key of ssh-j comes as a fact when a live
run of podssh reads it.

# T-156: `pod-services`: the service `croc` (PodUtils/podssh#183)

**Source:** PodUtils/podssh#183 (COORD-016 of podssh; PodUtils/podssh@T-694, the ruling Q78 of podssh)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh's croc road meets a pair at croc's public relay through croc-web's
WebSocket bridge, and reads the bridge from `pod-services` alone.

## Premise

- Read: croc v11.6.4: `src/webrelay/webrelay.go` (`/ws?relay=INDEX&port=PORT`),
  `src/publicrelay/publicrelay.go` (`1.getcroc.com:9009` to
  `4.getcroc.com:9009`), `src/models/constants.go` (`DEFAULT_PASSPHRASE`
  is `pass123`, croc's public default).
- `Endpoint::url()` keeps the path: `wss://getcroc.com/ws`.

## Approach

`services/croc.toml`: the endpoint `bridge`, the facts `relays`,
`relay-port` and `password`, each with its source line; the watch
`websocket-upgrade`; a row in the README.

## Prove

```sh
cargo test -p pod-services
```

## Done

2026-11-10. Commit: the commit that names T-156. `cargo test -p
pod-services` passes.

# T-157: `pod-services`: four public Trojan nodes fail the live check

**Source:** T-050 (`services.yml`, run 42803032733); T-133.
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The live check of the proxy nodes (the watch `proxy-banner`, from GitHub
Actions on 2026-11-10) fails for each Trojan node of T-133:
`node-bolab-trs02` and `node-bonds-sg1` (the TCP connect to port 443
times out after 29 s), `node-udpgw-trojan1` (TLS: `received fatal alert:
UnrecognisedName`), `node-tr202607-nl1` (the answer to the Trojan request
is `HTTP/1.1 400 Bad Request`: the node no longer takes the password of
the link). podssh tries these nodes as its last fallback; a node that does
not carry a session costs each user a timeout.

## Premise

- Measured: run 42803032733 of `services.yml` (one try of each node).
- Not measured: a second day; the lists of 2026-11-11 and later.

## Approach

Run the watch again by hand (`services.yml`, input `kind` `proxy-banner`)
on a second day. Remove the file of each node that fails both days, or
replace it with a Trojan node of the same lists that passes the watch and
the rules of T-133. Write the change to podssh (PodUtils/podssh#177), which
reads the nodes.

## Prove

```sh
cargo test -p pod-services --test public_carriers
cargo run -q -p pod-services-watch -- --kind proxy-banner
```

## Done

2026-11-11. The second day: `services.yml` run 42933757949 (input `kind`
`proxy-banner`) failed each of the four nodes with the same reasons as
run 42803032733 (two connect timeouts after 29 s, `UnrecognisedName`,
`HTTP/1.1 400 Bad Request`). The files `node-bolab-trs02.toml`,
`node-bonds-sg1.toml`, `node-udpgw-trojan1.toml` and
`node-tr202607-nl1.toml` are removed; the README counts 2 nodes; the
refusal test takes a name of `example.net` in place of a removed host.
`cargo test -p pod-services --all-features` passes. The short list now
holds no Trojan node: T-174 looks for a replacement. podssh (PodUtils/podssh@T-574) hears
of it in its brief of 2026-11-11.

# T-158: `pod-services`: the watch of `croc` upgrades with no relay, and the bridge refuses it

**Source:** T-050 (`services.yml`, run 42806121501); T-156.
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The watch `websocket-upgrade` of `croc` upgrades `wss://getcroc.com/ws`
with no query. The bridge answers `HTTP 403: relay index is not allowed`:
it takes `/ws?relay=INDEX&port=PORT` (the note of the endpoint). The daily
run of `services.yml` fails on each day, and no watch proves that the
bridge carries a session to the pool.

## Premise

- Measured: run 42806121501 of `services.yml` (one upgrade, 403).
- Read: croc v11.6.4 `src/webrelay/webrelay.go`: `strconv.Atoi` of the
  query `relay`, `0 <= index < len(relayHosts)`: the index is 0-based.

## Approach

Read the handler of croc-web at v11.6.4. Give the watch the query of one
relay of the pool: a new optional argument `query` of
`websocket-upgrade` (`relay=INDEX&port=9009`, from the facts), with its
test and its plant in `pod-services-watch`, and its row in the README of
`pod-services`; or a watch kind that sends the handshake of croc's relay
through the bridge. Run the watch by hand (`services.yml`, input
`service` `croc`).

## Prove

```sh
cargo test -p pod-services-watch --test watches -- ws::
cargo run -q -p pod-services-watch -- --service croc
```

## Done

2026-11-10. Commit: the commit that names T-158. The simplest of the two
approaches, with no new argument: an endpoint `bridge-relay-0` of `croc`
with the path `/ws?relay=0&port=9009`, which the watch upgrades (the
endpoint `bridge` stays the address of podssh's client). `cargo test -p
pod-services -p pod-services-watch` passes; `cargo run -p
pod-services-watch -- --service croc` here: "holds croc websocket-upgrade:
wss://getcroc.com:443/ws?relay=0&port=9009 upgraded".

# T-164: `pod-services`: the Actions control-plane hosts and the pin of `actions/runner`, with watches (PodUtils/podvm#227)

**Source:** PodUtils/podvm#227 section 2.5 (COORD-021 of podvm, 2026-11-10)
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podrunner needs the hosts that the official runner reaches (the default `allow` policy and `hello.control_hosts`), and the age of the `actions/runner` pin: the runner must be updated within 30 days of a release (SPEC sections 6.4 and 11.3 of the design review). GitHub changed the broker flow in 2025 (plan risk 5). The ruling "Services crate" makes third-party hosts data with a watch.

## Premise

- Read: `crates/pod-services/services/` holds `ghcr-registry.toml` and `github-ssh.toml` as the only GitHub files. It has no Actions host. This agrees with the issue.
- Read: `crates/pod-services-watch/src/lib.rs` has the kinds `github-release`, `github-file`, `github-files`, `http-json` and others (T-050, call C42). A first form needs no new watch code (inferred).
- Not read: the list of the "Self-hosted runners reference" of GitHub, and the `domains.actions` list of GitHub's meta API (the issue says that it did not read it). Not run: any watch of an Actions host.

## Approach

Add a data file of `pod-services` with the hosts that the official runner reaches. Each host has its source and the date read. A multi-tenant host (for example the blob storage domain) carries a flag. Add a daily watch for drift: candidate source is the `domains.actions` list of GitHub's meta API through an `http-json` watch, else a `github-file` watch. Add a second file or entry for the release pin of `actions/runner`, with the `github-release` watch.

## Prove

```sh
cargo test -p pod-services --all-features
cargo test -p pod-services-watch --all-features
sh scripts/agent/check.sh
```

The tests that the issue names:

1. The file lists the hosts with their source and the date read, and the multi-tenant hosts carry a flag.
2. The daily watch fails on a host that the source adds or removes.
3. The `github-release` watch of `actions/runner` reports the age of the pin.

## Start condition

None. The owner named podrunner on 2026-11-11 (the ruling "podrunner online"; call C49: DR-1 and DR-2 are yes). Take the entry when podrunner's work needs it (`TODO/PROGRESS.md`, Work order).

Depends on T-050 (done).

## Done

2026-11-11. Read: GitHub's meta API (`/meta`, through the mirror
forge.web.pkgforge.dev), `domains.actions_inbound`: 218 full domains and 6
wildcards; `actions/runner` `v2.338.2` (published 2026-10-26).

- `services/github-actions.toml` (kind `ci-service`): 7 endpoints (role
  `control`: `github.com`, `api.github.com`, the broker, the runner auth,
  the results receiver; role `download`: `codeload.github.com`,
  `release-assets.githubusercontent.com`); the facts `full-domains` and
  `wildcard-domains` (each with an `http-json` watch of the meta API) and
  `multi-tenant` (`*.core.windows.net`, `*.githubusercontent.com`: the
  storage of each customer of Azure, the raw files and assets of each user
  of GitHub). The source of each value is the meta API, read 2026-11-11.
- `services/github-actions-runner.toml` (kind `runner-release`): the fact
  `runner-tag` and a `github-release` watch with `max-age-days = 30`: a pin
  of that age can be past GitHub's rule of 30 days after a new release, so
  the watch warns early, never late.
- Tests: `tests/actions.rs` of `pod-services` (3: the source and the date
  of each list, the endpoints in the list, the flags among the wildcards;
  the two list watches; the watch of the pin); the watch test
  `http_json_fails_on_a_host_that_a_list_adds_or_removes` (a host added,
  a host removed). `cargo test -p pod-services --all-features` and
  `cargo test -p pod-services-watch --all-features` pass.

# T-165: `pod-tls`: mutual TLS with pinned keys (PodUtils/podvm#227)

**Source:** PodUtils/podvm#227 section 2.6 (COORD-021 of podvm, 2026-11-10)
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The remote mint and the unit host of podrunner use mutual TLS with pinned keys on both sides (SPEC section 5.3 and `contracts/source-driver.md` of the design review, transport 3). Each config of `pod-tls` calls `with_no_client_auth()`. This is needed only if the owner answers yes to DR-4 (trusted jobs at the `redirect` boundary on hosts with no root), which builds WP-05b of podrunner.

## Premise

- Read: `with_no_client_auth` is at `crates/pod-tls/src/context.rs:267`, `crates/pod-tls/src/server.rs:70`, `crates/pod-tls/src/kept.rs:104`, `crates/pod-tls/src/ech/config.rs:98` and `crates/pod-tls/src/fragment.rs:339`. This agrees with the issue.
- Not measured: a handshake with a client certificate. Not read: the contract of the design review.

## Approach

Add a client config that presents a certificate and key. Add a server config that requires a client certificate and accepts only pinned public keys. Both use the caller's provider (rule 4 of `docs/design.md`).

## Prove

```sh
cargo test -p pod-tls --all-features
sh scripts/agent/check.sh
```

The tests that the issue names:

1. A loopback test: a client with a pinned key connects. A client with another key, or with no certificate, is refused at the handshake.
2. The server reports the key that the peer proved, for the audit line.
3. A key rotation: two pinned keys at once, then one.
4. The static probe links the feature on each target.

## Start condition

The owner answers yes to DR-4 (PodUtils/podrunner#4): the remote mint of podrunner (PodUtils/podrunner#31) is its only consumer. DR-1 and DR-2 are yes (the ruling "podrunner online", 2026-11-11; call C49).

## Done

2026-11-11 (PodUtils/podrunner#31 needs it; DR-4 is yes). `pod_tls::mutual`:
`server_config` (a client verifier that takes only a pinned key, and a
client is mandatory), `client_config` (a server verifier that takes only a
pinned key, and the client's key presented at each request), `Pin`
(`sha256/BASE64` of the SubjectPublicKeyInfo; `validity::spki` reads it
with the DER reader of the crate), `Pins` (a shared set, changed while a
server runs), `peer_pin`; `server::certified_key(chain, key)`. Both take
the caller's provider; TLS 1.3 only. `sha2` is a dependency of each build
now (pure Rust).

- Defect found by the test of the rotation and fixed: with TLS 1.3
  resumption, a client whose key the rotation removed connected again on
  a resumed session (the server kept the client of the first handshake).
  Both configurations turn resumption off, so each connection proves its
  key against the pins of now.
- Tests (`tests/mutual.rs`, 5, each on the pure provider and on ring where
  it applies): a pinned client connects and the server reports its pin; a
  client of another key and a client with no certificate are refused; a
  client refuses a server of another key; a rotation (two pins, then one);
  the text form of a pin. The static probe links a server of mutual TLS.
  The plant `tls-mutual-pin-not-checked` fails 3 of the 5.

# T-171: `pod-services`: the services `localhost-run`, `localtunnel` and `bore` (PodUtils/podssh#186)

**Source:** PodUtils/podssh#186 (COORD-019 of podssh; PodUtils/podssh@T-565, PodUtils/podssh@T-568, PodUtils/podssh@T-569, the ruling Q78 of podssh)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Three more last fallbacks of podssh read their server from `pod-services`
alone, and are off until a tag names them: localhost.run, localtunnel and
bore.pub.

## Premise

- Read: PodUtils/podssh#186 (the facts, read by podssh on 2026-11-10 through
  web.pkgforge.dev). Not read here: each source. Read each again before the
  data, as T-153 and T-156 did.
- `localhost-run`: kind `ssh-tunnel`; endpoint `ssh` = `localhost.run:22`,
  user `nokey`; no host key is published (podssh's live run reads it).
- `localtunnel`: kind `localtunnel` (a new kind: check the schema and the
  watch kinds of `pod-services-watch`); endpoint `api` =
  `https://localtunnel.me:443`; fact `tunnel-zone` = `loca.lt`; watch
  `rdap` of `localtunnel.me` (`/` redirects, `/?new` makes a tunnel).
- `bore`: kind `tcp-tunnel` (new; check the schema); endpoint `control` =
  `tcp://bore.pub:7835` (`CONTROL_PORT` of ekzhang/bore `src/shared.rs` at
  `00a735a89917`); fact `tunnel-hours` = 24 (ekzhang/bore issue 150).

## Approach

One file under `crates/pod-services/services/` for each, each fact with its
source, each with a watch that `pod-services-watch` can run (or a new watch
kind with its test and plant); a row of each in the README. Run the watches
by hand once (`cargo run -p pod-services-watch -- --service ID`).

## Prove

```sh
cargo test -p pod-services -p pod-services-watch
```

## Done

2026-11-11. Three files under `crates/pod-services/services/`, each fact
read again at its source on 2026-11-11:

- `localhost-run` (`ssh-tunnel`): endpoint `ssh` `localhost.run:22` (the
  CLI reference), fact `user` `nokey` (the FAQ: "For free tunnels, skip the
  key check with the nokey user"). No host key is published. Watches:
  `ssh-banner` of `ssh`, `rdap` of `localhost.run`.
- `localtunnel` (`localtunnel`): endpoint `api` `https://localtunnel.me:443`
  (`lib/Tunnel.js` of localtunnel/localtunnel at `decafd5c0fce`), fact
  `tunnel-zone` `loca.lt` (measured: a name under `loca.lt` resolves to the
  address of `localtunnel.me`). Watches: `github-file` of `lib/Tunnel.js`
  (the host of `api`), `rdap` of `localtunnel.me`. No watch asks for a
  tunnel (`/?new` makes one).
- `bore` (`tcp-tunnel`): endpoint `control` `tcp://bore.pub:7835`, facts
  `control-port` 7835 (`src/shared.rs` of ekzhang/bore at `00a735a89917`)
  and `tunnel-hours` 24 (ekzhang/bore issue 150; the issue is open, and
  `bore.pub` resolves on 2026-11-11). Watches: `github-file` of
  `src/shared.rs` (the fact) and of `README.md` (the host), `rdap` of
  `bore.pub`.

No new watch kind: a service kind is free text, and each watch is of a
kind that `pod-services-watch` runs. The README has a row of each. Test:
`the_tunnels_of_localhost_run_localtunnel_and_bore` (`tests/api.rs`).
podssh took the three in `v0.18.0` (`50ef8922`), and its live run
42967245046 (`last-roads-live.yml`) passed for each road, with each planted
stranger refused (PodUtils/podssh@T-565, PodUtils/podssh@T-568,
PodUtils/podssh@T-569).

# T-172: `pod-session`: `Rewound::new`, a public constructor (PodUtils/podssh#186)

**Source:** PodUtils/podssh#186 (COORD-019 of podssh; PodUtils/podssh@T-568).
**Category:** feature
**Milestone:** M2
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh's localtunnel router reads the head of a request to choose who
serves it, then hands the link on with that head read again first. That is
`Rewound` of `pod-session` (from podssh's `session/client.rs`), which has no
public constructor. podssh keeps a private copy (`Replay`) until it can
call the crate.

## Premise

- Read: PodUtils/podssh#186. `Rewound` is in `crates/pod-session`.

## Approach

`pub fn new(first: Vec<u8>, link: L) -> Rewound<L>`, with a test that reads
the head again and then the rest of the link; the README's API. podssh
drops `Replay` when it takes the crate.

## Prove

```sh
cargo test -p pod-session
```

## Done

2026-11-11. `client::Rewound::new(first, link)`; `Client::rewound` uses it.
The README names it. Tests (`tests/rewound.rs`, 3):
`a_rewound_link_reads_the_head_again_then_the_rest`,
`a_small_buffer_reads_the_head_in_parts_and_a_write_reaches_the_link`,
`an_empty_head_is_the_link_alone`. podssh drops `Replay` when it takes the
tag.

# T-174: `pod-services`: a public Trojan node of the lists that passes the live check

**Source:** T-157 (the four Trojan nodes of the short list are removed).
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The short list of `proxy-node` services (podssh's last fallback of its
forward road, PodUtils/podssh#177, Q90) holds two VLESS nodes over XHTTP
and no Trojan node since T-157. A host whose path refuses XHTTP has no
node to try.

## Premise

- Read: the run 42933757949 of `services.yml`; the two files that stay.
- Not read: the lists of 2026-11-11 and later (`mahdibland-list`,
  `barry-far-list`, `v2go-list`).

## Approach

Read the three lists, pick Trojan nodes on 443 with TLS that pass the
rules of T-133, add each as `services/node-*.toml` with its `source`, run
the watch `proxy-banner` on them in `services.yml` on two days, and keep
the ones that pass both days. Tell podssh (PodUtils/podssh@T-574) the new ids.

## Prove

```sh
cargo test -p pod-services --test public_carriers
cargo run -q -p pod-services-watch -- --kind proxy-banner
```

## Correction

2026-11-15: `services.yml` run 43699230156 at `98017c3`: `node-trojan-149-28-130-108` ends the TLS handshake ("tls handshake eof"). T-684 has the next step.

## Done

2026-11-12. Seven Trojan nodes held the live check on both days; one
left.

- Read: the three lists on 2026-11-11 (`mahdibland-list` 759 Trojan
  links, `barry-far-list` 716, `v2go-list` 108). 541 links pass the static
  rules of T-133 (port 443, TLS, type `tcp` or `ws`, no flow, no insecure
  flag, one name or a public address, no refused suffix); 91 host:port are
  in two or more lists. The watch speaks Trojan over TCP only (not `ws`),
  and it checks the certificate, so a node with an address and no name of
  its own fails. Kept: 8 Trojan `tcp` nodes that are in all three lists,
  each an address with its own name in `sni` (no name of another party):
  `services/node-trojan-*.toml`, rank 7, the endpoint `sni` set, the
  README row (10 nodes).
- Defect found and fixed: `proxy-banner` took a link with no `security`
  as plain TCP. Trojan has no plain form, and share links often leave the
  parameter out: a Trojan link now defaults to TLS. Test
  `proxy_banner_speaks_tls_to_a_trojan_link_with_no_security`; plant
  `services-trojan-plain-by-default`.
- `cargo test -p pod-services --all-features` (the rules of
  `tests/public_carriers.rs` hold for the 8 nodes) and
  `cargo test -p pod-services-watch --test watches proxy_banner` pass.
- Day 1 (2026-11-11): `services.yml` 42999819735 to 42999852055, one
  run for each node: each of the 8 holds (for example
  `trojan 70.34.207.14:443 to github.com:22 gave "SSH-2.0-a07fe5ff"`).
- Day 2 (2026-11-12): `services.yml` 43145931146 to 43145957804, one run
  for each node (the scheduled run of the day had not started): seven
  hold; `node-trojan-70-34-207-14` timed out on the TCP connect (29 s) and
  left. The seven that stay: `node-trojan-149-28-130-108`,
  `node-trojan-167-88-61-175`, `node-trojan-169-197-140-218`,
  `node-trojan-216-238-104-154`, `node-trojan-45-63-30-142`,
  `node-trojan-64-176-7-205`, `node-trojan-66-163-112-121`. The README
  row counts 9 nodes. podssh (PodUtils/podssh@T-574) gets the ids with the
  next hand-off.

# T-181: `pod-services`: the host key of `ssh-j` as a fact (podssh's message, 2026-11-11)

**Source:** podssh's message of 2026-11-11 to podcrates (PodUtils/podssh@T-570, the run 42954754303 of `ssh-j-live.yml`)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The service `ssh-j` has no host key. podssh takes the key of `ssh-j.com`
unpinned, so a road through it trusts the first key that it sees.

## Premise

- Read: podssh's message. Its live run on a GitHub runner read the key
  `SHA256:EQqn3kjIF8XkXoN40tNJmRRE/eiz+AQmK2EWuEzOz6Y` on 2026-11-11, and
  the job `live` of the run passed.
- Read: `https://ssh-j.com/` publishes no fingerprint. The egress of this
  sandbox has no SSH: the key cannot be read here.

## Approach

Add the fact `host-key-sha256` to `services/ssh-j.toml` with the measured
source, and the watch `ssh-host-key` of the endpoint `ssh`, as `serveo`
has. `services.yml` runs the watch on GitHub each day: a wrong or changed
key is a finding there.

## Prove

```sh
cargo test -p pod-services
```

The next run of `services.yml` reads the key and agrees.

## Done

2026-11-11. `services/ssh-j.toml` has the fact `host-key-sha256`
(`SHA256:EQqn3kjIF8XkXoN40tNJmRRE/eiz+AQmK2EWuEzOz6Y`, measured by the run
42954754303 of podssh's `ssh-j-live.yml`) and the watch `ssh-host-key` of
the endpoint `ssh`; the README row names it. `cargo test -p pod-services`
passes. The first run of `services.yml` after the push reads the key
again.

# T-185: `pod-services`: the host key of `localhost-run` as a fact (podssh's message, 2026-11-11)

**Source:** podssh's message of 2026-11-11 to podcrates (PodUtils/podssh@T-565, the run 42967245046 of `last-roads-live.yml`)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The service `localhost-run` has no host key. podssh takes the key of
`localhost.run` unpinned, so a road through it trusts the first key that
it sees.

## Premise

- Read: podssh's message. Its live run on a GitHub runner read the key
  `SHA256:pG6qrBxubYfWa1Zadu/V0NUgjEDiBds/7e2xzte/QNM` on 2026-11-11; the
  greet and 1 MiB down passed, and a planted stranger key was refused.
- Read: localhost.run publishes no fingerprint (T-171). The egress of this
  sandbox has no SSH.

## Approach

Add the fact `host-key-sha256` to `services/localhost-run.toml` with the
measured source, and the watch `ssh-host-key` of the endpoint `ssh`, as
T-181 did for `ssh-j`. `services.yml` reads the key again each day.

## Prove

```sh
cargo test -p pod-services
```

## Done

2026-11-11. `services/localhost-run.toml` has the fact `host-key-sha256`
(`SHA256:pG6qrBxubYfWa1Zadu/V0NUgjEDiBds/7e2xzte/QNM`, measured by the run
42967245046 of podssh's `last-roads-live.yml`) and the watch
`ssh-host-key` of `ssh`; the README row names it; the test
`the_tunnels_of_localhost_run_localtunnel_and_bore` reads it.
`cargo test -p pod-services` passes.

# T-186: `pod-services`: the service `sandhole`, the demo of Sandhole (podssh's message, 2026-11-11)

**Source:** podssh's message of 2026-11-11 to podcrates (PodUtils/podssh@T-743; the runs 42970029119 and 42970697875 of podssh)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh adds one more last fallback, the demo server of Sandhole, of the
shape of `localhost-run`. It reads its server from `pod-services` alone,
so it is off until a tag names it.

## Premise

- Read: podssh's message; the README of EpicEric/sandhole at
  `6a57467237f4` (`ssh -R 80:localhost:4321 demo.sandhole.com.br`); the CLI
  of the Sandhole book (`--connect-ssh-on-https-port`: SSH on the HTTPS
  port as well); the DNS of `demo.sandhole.com.br` and of a name under it
  (`178.156.220.190`).
- Measured by podssh only: SSH on port 443, the host key, a request that
  reached the server of the runner. The site publishes no fingerprint, and
  this sandbox has no SSH.

## Approach

`services/sandhole.toml`: endpoints `ssh` (22) and `ssh-443` (443), facts
`host-key-sha256` and `tunnel-zone`, watches `ssh-banner`, `ssh-host-key`
on each port, `github-file` of the README, `rdap` of `sandhole.com.br`; a
row of the README; a test.

## Prove

```sh
cargo test -p pod-services
```

## Done

2026-11-11. `services/sandhole.toml` as the Approach says, with the
sources of the Premise; the README row; the test
`the_demo_of_sandhole_has_two_ssh_ports_and_one_key`.
`cargo test -p pod-services` passes. The first run of `services.yml` reads
the key on both ports again.

# T-187: `pod-services`: the kind `bare-node` and the node `openbare-xyz` (podssh's message, 2026-11-11)

**Source:** podssh's message of 2026-11-11 to podcrates (PodUtils/podssh@T-740)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh uses a TompHTTP Bare v3 server as its last WebSocket hop. It reads
the node from `pod-services` alone, so the hop is off until a tag names it.

## Premise

- Read: podssh's message; the README of nirholas/openbare at
  `da38032de3a0` (`servers: ['https://openbare.xyz/bare/']`, "Live
  Example"); tomphttp/specifications `BareServerV3.md` at `e27d6370b816`.
- Measured here through fetch.web.pkgforge.dev on 2026-11-11: `/` answers
  `"service":"openbare-edge"`, `"protocol":"bare-v3"`, `"websocket":true`;
  `/bare/` answers `"versions":["v1","v2","v3"]`.
- The repository's licence is proprietary; podssh speaks the open protocol
  and uses the public node, which the data names only.

## Approach

`services/openbare-xyz.toml`: kind `bare-node` (a kind of a service is
free text), endpoint `bare`, facts `service` and `protocol`, watches
`http-json` of each fact, `http-status` of `/bare/`, `rdap` of
`openbare.xyz`; a row of the README; a test.

## Prove

```sh
cargo test -p pod-services
```

## Done

2026-11-11. `services/openbare-xyz.toml` as the Approach says; the README
row; the test `the_bare_node_of_openbare_is_a_bare_v3_endpoint`.
`cargo test -p pod-services` passes.

# T-189: `pod-proxy`: a TCP congestion controller on request for each dialed socket, read back (PodUtils/podnet#437)

**Source:** PodUtils/podnet#437 (COORD-019 of podnet), the owner's donor
review: satmux 3. The donor: Th0rgal/satmux at
`2922ebb835d0eb939ddbdfa3b5e7e0f247a0dc0c` (MIT), `tune_socket` in
satmux.py.
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

A host sends a large upload (a backup, a log batch, `git push`) on a path
with a long round trip and some loss (a satellite link, a mobile uplink).
The default controller of the host is usually `cubic`, which halves its
window at each loss. An operator knows that `bbr` is available and wants it
for each connection, with no sysctl and no root. `pod-proxy` has no setting
for it. A call written by hand fails with no message on a host that has no
such module. A report must never say `bbr` when the socket runs `cubic`.

The donor sets `TCP_CONGESTION` to `bbr` (with `TCP_NODELAY`,
`SO_KEEPALIVE`, buffers of 2 MiB and `TCP_MAXSEG` 1280) on each carrier
socket, ignores each error, and reads nothing back. On the Linux 6.12 host
of the review, the kernel refused `bbr` (ENOENT), and the socket kept
`cubic` with no message.

## Premise

- Read (this tree): `crates/pod-proxy/src/lowat.rs:1-56` is the model. It
  tries `TCP_NOTSENT_LOWAT`, gives the words of the system on a refusal,
  and its test reads the value back with `get_on`. Two facts differ from
  the review: `lowat` works on Linux and macOS
  (`crates/pod-proxy/src/lowat.rs:12-15`), not on Linux only; `get_on` is
  a function of the tests only (`:46`). The new `get` must be public, for
  a doctor line.
- Read: `crates/pod-proxy/src/dial.rs:67-70` (the field `lowat`),
  `:82-96` (`Settings::new`) and `:275-284` (`Dialer::tuned` calls
  `lowat::set` and writes `TCP_NOTSENT_LOWAT is not set` at debug). They
  agree with the review. `Dialer::tuned` runs on each stream of
  `Dialer::open` (`:261`) and of the dial of addresses (`:364`).
- Read: `crates/pod-proxy/src/stream.rs:21-29`. `tuned` changes only a TCP
  stream: on the direct road, the socket to the target; through an HTTP or
  SOCKS5 proxy, the socket to the proxy; through a proxy on a Unix socket
  or at a command, no socket. `blocking::Dialer` wraps the async `Dialer`
  (`crates/pod-proxy/src/blocking.rs:55-58`), so it gets the setting too.
- Read: `crates/pod-proxy/README.md:190` (the parity row of `TCP_NODELAY`
  and `TCP_NOTSENT_LOWAT`) and `crates/pod-proxy/tests/mptcp.rs:153` (the
  ignored live test of MPTCP). They agree with the review.
- No crate of this tree sets `TCP_CONGESTION`. The controller of the
  userspace stack of `pod-netstack` is a different setting (T-188).
- Not read: the podnet callers that the review names (src/egress.rs,
  src/fetch.rs, src/proxy.rs, src/warp/nc.rs,
  crates/podnet-serve/src/ingress.rs of PodUtils/podnet at `649c8e3`).
- Not measured here: each observation of the review. Open questions of
  the review: an unprivileged process can select only a controller of
  `tcp_allowed_congestion_control` (Inferred); `bbr` gives more throughput
  on a path of PodUtils (Unverified); a buffer size set by hand stops the
  autotuning of the kernel (Inferred).

## Approach

Licence: satmux is MIT. The donor is Python. Write new Rust code from this
description. No donor text goes into the crate, so the crate needs no
notice.

- A new module congestion.rs of `pod-proxy` with four functions:
  `set(tcp, name)` gives `Result<(), String>`; `get(tcp)` gives
  `Option<String>`; `available()` and `allowed()` give the names
  (`Vec<String>`). The last two read
  `/proc/sys/net/ipv4/tcp_available_congestion_control` and
  `/proc/sys/net/ipv4/tcp_allowed_congestion_control`. Linux only:
  elsewhere `set` gives `Err("this system has no such option")`, as
  `lowat` does, and `get` gives `None`.
- `Settings::congestion: Option<String>`. `Settings::new` gives `None`:
  the default of the kernel stays, and no consumer changes.
- `Dialer::tuned` calls `set` after `lowat`, then `get`. When `set` fails,
  or the name read back is not the name of the request, it writes one
  debug line with both names and the words of the system. A refusal never
  fails the dial.
- The doc comment gives the limits: the setting changes what this host
  sends, not a download; the kernel refuses a name that it does not know;
  the controller of `pod-netstack` and of the QUIC roads are other
  settings; no `TCP_MAXSEG` and no buffer size.
- The parity row of the README adds `TCP_CONGESTION` on request, read
  back.
- Then measure: an upload of 64 MiB through a loopback shaper in userspace
  (1 percent loss, 300 ms delay), with `cubic` and with `bbr`, three runs
  each. Write the host, the kernel and the result in the Done section. The
  setting stays off by default whatever the result.
- The consumers: podnet (a flag or a row of `podnet doctor`) and podssh
  (`podssh doctor`) take it after the release. No consumer changes here.

## Prove

```sh
cargo test -p pod-proxy --all-features
cargo test -p pod-proxy --all-features -- --ignored congestion
```

The tests:

- On a Linux TCP socket, `set` of the default controller gives `Ok`, and
  `get` gives the same name.
- `set("no-such-controller")` gives an `Err` with the words of the system,
  and `get` still gives the default (the negative case).
- A live test, ignored: it selects `bbr` where `available()` lists it and
  asserts the read back. Where `bbr` is not listed, it prints "did not
  run" with the reason, as the live test of MPTCP does, and asserts
  nothing.
- A dial with `Settings::congestion = Some("bbr")` on a host with no `bbr`
  connects and writes the debug line.
- `Settings::new` gives `congestion: None`.
- Where the host has a controller that is available but not allowed, an
  unprivileged test asks for it. Its result answers the Inferred question
  of the review.

# T-198: `pod-services`: the WebSocket of `openbare-xyz` fails (podssh's messages, 2026-11-11)

**Source:** podssh's messages of 2026-11-11 to podcrates (its take of `v0.21.0`, PodUtils/podssh#189; its live run 42994885604)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`openbare-xyz` names the kind `bare-node`, the protocol `bare-v3` and an
edge that says `features.websocket: true`. podssh's live road found that
no WebSocket passes the edge: the connect form of BareServerV3.md got 400,
and with the header `X-Bare-URL` each upgrade ends in 500. A consumer that
reads the service tries a hop that cannot carry a byte.

## Premise

- Read: podssh's two messages; its live run 42994885604 ("WebSocket
  Constructor: The protocol header token is invalid"); nirholas/openbare
  `edge/src/websocket.js` at `65a4d8d`, as podssh names it (the edge calls
  `new WebSocket(url, {headers})` on Workers, where the second argument
  is the protocols). The licence of openbare is proprietary: read, copy
  nothing.
- The watch `websocket-upgrade` asserts 101 only; no watch kind asserts an
  upgrade that fails.

## Approach

A fact `websocket-upgrade` (`500`) of `openbare-xyz` with podssh's run as
its source; a test; the row of the README. A public Bare node whose
WebSocket works is T-200.

## Prove

```sh
cargo test -p pod-services
```

## Done

2026-11-11. `services/openbare-xyz.toml` has the fact `websocket-upgrade`
(`500`, the source podssh's run 42994885604 and the line of openbare's
edge), with a comment that no WebSocket passes the edge; the README row
names it; `the_bare_node_of_openbare_is_a_bare_v3_endpoint` reads it.
`cargo test -p pod-services --all-features` passes. The fact
`connect-form` of the first approach is not written: no form passes. podssh speaks both forms at `6de121b2` (`bare.rs`, the header
form; rustfmt at `d1ec1e0b`).

# T-200: `pod-services`: a public Bare node whose WebSocket passes (PodUtils/podssh@T-740)

**Source:** T-198; podssh's message of 2026-11-11 (PodUtils/podssh@T-740 is blocked until a `bare-node` passes its live job)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

podssh's last WebSocket hop needs a public TompHTTP Bare server whose
upgrade gives 101 and carries bytes. The one node of the data,
`openbare-xyz`, gives 500 on each upgrade (T-198).

## Premise

- Read: `services/openbare-xyz.toml`; T-187 and T-198.
- Not read: the lists of public Bare servers (tomphttp's own list, the
  lists of the proxy front ends that use Bare), and their licences.

## Approach

Read the public lists, pick nodes that need no account and pass the rules
of T-133 (443 with TLS, no refused suffix, no name of another party),
add each as a `bare-node` with a watch `websocket-upgrade` and a watch
that carries GitHub's SSH banner through it, run `services.yml` on two
days, keep the ones that pass both days, and tell podssh the ids. If none
passes, write that on PodUtils/podssh@T-740's ask and keep the entry
open.

## Prove

```sh
cargo test -p pod-services
```

# T-203: `pod-services`: the TCP relay of ZeroTier (PodUtils/podssh#190)

**Source:** PodUtils/podssh#190 (COORD-023 of podssh, for PodUtils/podssh@T-733)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh's ZeroTier road links the core of ZeroTierOne; the roots come from
its planet, and the one host that podssh needs is the TCP fallback relay.
podssh must not write the host in its code, so the live run of its road
waits for a service of `pod-services`.

## Premise

- Read: PodUtils/podssh#190; ZeroTierOne `service/OneService.cpp` at
  `899352e38405968516bb12a770f0ac02f6058fa8` (line 164:
  `#define ZT_TCP_FALLBACK_RELAY "204.80.128.1/443"`) and its
  `tcp-proxy/README.md` ("an anycast address"); the default branch holds
  the same line on 2026-11-11.
- No watch kind does a TCP connect alone.

## Approach

`services/zerotier-tcp-relay.toml`: kind `tcp-relay`, endpoint `tcp`
(`204.80.128.1:443`), fact `relay`, two `github-file` watches (the
define and the README); a row of the README; a test. A watch of a TCP
connect is a later kind if a consumer asks for one.

## Prove

```sh
cargo test -p pod-services
```

## Done

2026-11-11. `services/zerotier-tcp-relay.toml`: kind `tcp-relay`, endpoint
`tcp` (`204.80.128.1:443`), fact `relay` (`204.80.128.1/443`, the form of
`ZT_TCP_FALLBACK_RELAY`), the source ZeroTierOne `service/OneService.cpp` at
`899352e3`, and two `github-file` watches (the define and
`tcp-proxy/README.md` on the default branch). The README row names it; the
test `the_tcp_relay_of_zerotier_is_its_fallback_address` reads the
endpoint and the fact. `cargo test -p pod-services --all-features` passes.
podssh needs no watch of a TCP connect (its amended PodUtils/podssh#190).

# T-211: `pod-services`: gcr.io, mirror.gcr.io and the NIC modules of podvm's guest (PodUtils/podvm#263)

**Source:** PodUtils/podvm#263 (COORD-044 of podvm, for PodUtils/podvm@T-1679)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm reads its hosts and pins from `pod-services` and keeps no copy. A
test of podvm compares the hosts of its sources with the hosts of the
crate. Three gaps stay in a list of podvm that the test reports: the
registry `gcr.io` (the image of the profile `distroless-static`), the
mirror `mirror.gcr.io` (the measure workload pulls there where
public.ecr.aws answers 429), and the SHA-256 of the NIC modules that the
machine tier loads out of `boot/initramfs-virt` (`failover`,
`net_failover`, `virtio_net`).

## Premise

- Read: PodUtils/podvm#263; podvm at `1cb2fb1`:
  `PodUtils/podvm:crates/podvm/src/machine/guest/kernel.rs` (`MODULES`),
  `PodUtils/podvm:crates/podvm/src/profile/builtin.rs` (`gcr.io/distroless/static-debian12`,
  no digest), `PodUtils/podvm:crates/podvm-measure/src/workload.rs` (`ALPINE_MIRROR_REF`).
- Measured on 2026-11-11: the archive `alpine-netboot-3.22.6-x86_64.tar.gz`
  has the SHA-256 of the fact `archive-sha256`, and its `boot/vmlinuz-virt`
  the one of `vmlinuz-virt-sha256`. Its `boot/initramfs-virt` (a gzip newc
  cpio) holds `lib/modules/6.12.110-0-virt/kernel/net/core/failover.ko`,
  `kernel/drivers/net/net_failover.ko` and
  `kernel/drivers/net/virtio_net.ko`, plain `.ko` files whose SHA-256 are
  podvm's values. `GET https://gcr.io/v2/` and `https://mirror.gcr.io/v2/`
  answer 401 with a Bearer challenge (mirror.gcr.io names no service).
  The tag `latest` of `distroless/static-debian12` is the index
  `sha256:d75cdd72…`. mirror.gcr.io serves `library/alpine` at the digest
  of `guest-userland` of `ecr-public-registry`.

## Approach

A service `gcr-registry` (kind `oci-registry`, endpoint `registry`
`gcr.io`, facts `token-realm` and `images`). A service
`mirror-gcr-registry` (`mirror.gcr.io`, facts `mirror-of`, `token-realm`,
`images`), not an endpoint of `docker-hub-registry`: Google runs it, and
its challenge and its quota are not those of Docker Hub (call C59). The
facts `kernel-release`, `module-failover-sha256`,
`module-net-failover-sha256` and `module-virtio-net-sha256` of
`alpine-netboot`. A test of each value of podvm.

## Prove

```sh
cargo test -p pod-services --all-features
cargo run -q -p pod-services-watch -- --service gcr-registry --service mirror-gcr-registry
```

## Done

2026-11-11. The two services and the four facts; the README rows.
`the_gaps_of_podvm_s_inventory_come_from_the_files` checks each value of
podvm, and `each_registry_answers_at_v2_over_https` lists seven
registries. `cargo test -p pod-services --all-features`: each suite
passes. The live watches: 4 hold (the two `oci-ping`, the two
`oci-digest`).

# T-224: `pod-services`: the facts of an SSH forward relay, and a reader of its banner across chunks (PodUtils/podnet#455)

**Source:** PodUtils/podnet#455 (COORD-037 of podnet; PodUtils/podnet@T-165, PodUtils/podnet@T-166)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podnet has the command `podnet ssh-relay --server HOST:PORT --user USER
--url-match TEXT [--url-skip TEXT]` (PodUtils/podnet@T-165). The flags
are required until `pod-services` holds the facts of each relay. Then
they become overrides. The ask, for each SSH forward relay, as data (no
host in podnet's code):

- the SSH endpoints (`HOST:PORT`, a list that podnet tries in order);
- the SSH user that the relay expects (a fixed word or a token form);
- the rule of the URL in the banner: the texts that the URL holds
  (`match`) and the texts that it does not hold (`skip`);
- the transport: plain SSH on TCP, and whether the relay answers on 443;
- the limits: the session time limit, and the keepalive that the relay
  needs.

Also: a reader of the banner that holds a line across two chunks. podnet
reads the banner chunk by chunk, so it loses a URL that two chunks cut.

## Premise

- Read: PodUtils/podnet#455; podnet `main` at `9df5438`:
  `PodUtils/podnet:crates/podnet-serve/src/relay.rs` (`UrlRule`: a token
  that starts with `http://` or `https://`, with no text of `skip` and
  each text of `hold`; `RelayConfig::default()`: the user `podnet` and the
  endpoint `ssh` of `pinggy`), `PodUtils/podnet:src/cli/cmd/ssh_relay.rs`
  (`--url-match` fills `hold`, "the URL holds each text"; `--url-skip`
  fills `skip`, "the URL holds none of the texts"; a keepalive of 30 s),
  and the banner of `free.pinggy.io` that podnet read on 2026-10-09 (the
  test `picks_the_tunnel_url_and_not_the_dashboard` of
  `PodUtils/podnet:crates/podnet-serve/src/relay/tests.rs`).
- Read on 2026-11-11, through the proxy and read.web.pkgforge.dev: the
  pages of Pinggy (`pinggy.io/docs/`, `/docs/usages/`,
  `/docs/guides/long_running_tunnels/`, `pinggy.io/` and its script), of
  Serveo (`serveo.net/docs/`, its article on SSH servers, `serveo.net/`),
  of localhost.run (`localhost.run/`, `/docs/`, `/docs/faq`,
  `/docs/forever-free`) and of Sandhole (`sandhole.com.br/cli.html`, and
  `src/ssh/forwarding.rs` of EpicEric/sandhole at `6a57467237f4`).
- Read: podssh's facts of the same relays
  (`PodUtils/podssh:docs/carriers.md`; the line of Sandhole that its runs
  42970029119 and 42970697875 measured; its words and its reader `Lines`
  in `PodUtils/podssh:crates/podssh-relay/src/ssh_http/`).
- The fact `dashboard-host` of `pinggy` has two readers: podnet
  (`UrlRule::default()`) and podssh (`pinggy::dashboard()`,
  `PodUtils/podssh:crates/podssh-relay/src/pinggy/mod.rs`).
- Not measured: the banner of a relay. This sandbox has no SSH, and the
  watch `ssh-banner` reads the version line, not the text of a session.

## Approach

1. The facts go into the files of the kind `ssh-tunnel`, each with its
   source and its date, and only where a source states them. Keep the
   names that exist: `user` (of `localhost-run`) and
   `free-tunnel-minutes` (of `pinggy`). New names: `url-match` and
   `url-skip` (lists of texts), and `keepalive-seconds` (unit `s`). Move
   `dashboard-host` of `pinggy` into `url-skip`, so that one name holds
   the skip texts of each relay.
2. The order of the endpoints: the endpoints of the scheme `ssh` (plain
   SSH on TCP), in the order of the file, an endpoint on 443 first. Put
   `ssh-443` of `sandhole` before `ssh`.
3. In `pod-services` (code over its facts, with no relay in it): a service
   read as a forward relay (`forward::Relay`), podnet's rule of the URL
   (`forward::UrlRule`: each text of `url-match`, no text of `url-skip`),
   and the reader of a banner in chunks (`forward::Banner`: a URL is one
   word, so the reader holds the word that a chunk cut, with a bound).
4. Tests of the data and of the reader, the README, plants for the
   reader, the adoption map for podnet and podssh.

## Prove

```sh
cargo test -p pod-services --all-features
cargo clippy -p pod-services -p pod-services-watch --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh services-forward-word-not-held services-forward-held-unbounded
```

## Done

2026-11-11, commit `719961a` (the work), and the commit of this section
(the plants). Each value has its source and its date in its file
(`crates/pod-services/README.md`, "SSH forward relays"; call C66):

- `pinggy`: plain SSH `ssh` (443); `user` `http` (`/docs/usages/`: the
  user carries the keywords, and `http` is the type of the tunnel);
  `url-match` `https://`, `.run.pinggy-free.link` (`/docs/`: the two
  sample URLs); `url-skip` `dashboard.pinggy.io` (the banner that podnet
  read on 2026-10-09; it was `dashboard-host`); `keepalive-seconds` 30
  (`pinggy.io/`: the setting Keep Alive adds `-o ServerAliveInterval=30`);
  `free-tunnel-minutes` 60 (kept).
- `serveo`: plain SSH `ssh-443`, `ssh`; `url-match` `https://`,
  `.serveo.net` (`/docs/`: "A subdomain of serveo.net will be assigned");
  `keepalive-seconds` 30 (its article on SSH servers).
- `localhost-run`: plain SSH `ssh` (22); `user` `nokey` (kept);
  `url-match` `https://`, `.lhr.life` (the sample of the landing page);
  `keepalive-seconds` 60 (`/docs/faq`).
- `sandhole`: plain SSH `ssh-443`, then `ssh`; `url-match` `https://`,
  `.demo.sandhole.com.br` (podssh's runs 42970029119 and 42970697875;
  `src/ssh/forwarding.rs` of Sandhole).
- `ssh-j` gives no URL: none of the facts.

Not read, so not in the files: the `user` of `serveo` and of `sandhole`
(each takes any user); `free-tunnel-minutes` of `serveo` (the 10 minutes
of its documents are of an anonymous public TCP port), of `localhost-run`
(its free names change after some hours; no session limit is stated) and
of `sandhole`; `keepalive-seconds` of `sandhole` (the server sends its
own, `--ssh-keepalive-interval`; the values of the demo are not known);
SSH on 443 of `localhost-run`; a `url-skip` of `serveo` (no source shows
its banner: `console.serveo.net` would hold `.serveo.net`). Not measured:
a banner with the user `http` of Pinggy. T-225 reads the banners.

The code: `crates/pod-services/src/forward.rs`. `Relay::of(service)`
(`endpoints`, `user`, `url_rule`, `session_limit`, `keepalive`);
`UrlRule { matches, skips }` (`accepts`: each text of `matches` and no
text of `skips`, as podnet's `--url-match` and `--url-skip`; `pick`);
`Banner` (`new`, `push`, `finish`, `url`, `held`, `MOST_HELD` = 2048). A
word ends at a space or a control byte; the URL of a word starts at
`http://` or `https://`. podnet's `UrlRule::pick` takes a token that
starts with `http`, so it misses the URL of Sandhole, whose escape of a
color comes first; `Banner` takes it (the test of the banner of Sandhole
in `crates/pod-services/tests/forward.rs`). The moved fact has two
readers that change at their next tag: podnet `UrlRule::default()` and
podssh `pinggy::dashboard()` (the adoption map of the README).

Checks:
- `cargo test -p pod-services --all-features`: 75 passed (`forward` 5,
  `banner` 10, `api` 19 with `url-skip`, and the rest as before).
- `cargo test -p pod-services-watch --all-features`: 35 passed.
- `cargo clippy -p pod-services -p pod-services-watch --all-targets
  --all-features -- -D warnings`, `cargo fmt --all --check`,
  `cargo todo check`, `python3 -I scripts/check-design-paths.py`: 0.
- The plants (`cargo test -p pod-services --test banner` on each patch):
  `services-forward-word-not-held` fails 4 tests, with
  `a_url_that_two_chunks_cut_is_read_whole`;
  `services-forward-held-unbounded` fails 2, with
  `a_banner_with_no_end_of_line_holds_at_most_the_bound`.
  `sh scripts/plant-each.sh --apply`: 0 stale.

# T-225: `pod-services-watch`: a watch that reads the banner of each SSH forward relay and holds its URL rule

**Source:** T-224 (the facts of the SSH forward relays come from documents, and no watch reads a banner)
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The facts `url-match` and `url-skip` of `pinggy`, `serveo`,
`localhost-run` and `sandhole` (T-224) come from the documents of the
relays and from podssh's runs. No watch reads the banner of a relay: the
watch `ssh-banner` reads the version line, and `ssh-host-key` reads the
key of the key exchange. A relay that moves the zone of its tunnels
(podssh's `ssh_http::word_of_name` says that the zone of localhost.run
moves) or writes another URL before the
tunnel's breaks the default of `podnet ssh-relay` with no finding in
`services.yml`. No source shows the banner of Serveo (its documents name
the zone only), and the user `http` of Pinggy is not measured.

## Premise

- Read: `crates/pod-services-watch/src/ssh.rs` (a key exchange up to the
  reply of the server; no authentication, no channel).
- The documents that hold the zones today, in their raw HTML (read on
  2026-11-11): `https://pinggy.io/docs/` (`run.pinggy-free.link`),
  `https://localhost.run/` (`a1b2c3d4e5f6.lhr.life`) and
  `https://serveo.net/docs/` ("A subdomain of serveo.net"). The watch
  `http-text` takes an endpoint, not a URL, and these relays have no
  HTTPS endpoint.
- Not measured: a banner, from this sandbox (no SSH).
- PodUtils/podnet#460: a banner of Pinggy of 2026-10-09 held URLs in
  `*.free.pinggy.net`; the fact `url-match` of `pinggy` holds
  `.run.pinggy-free.link`. If the live banner has only the other zone,
  `podnet ssh-relay --service pinggy` finds no URL. podnet took
  `pod_services::forward` at `6aa41b3` and holds no relay host now.

## Approach

1. `http-text` takes `url` in place of `endpoint` (as `http-json` does),
   with its test and its plant. A watch of each document above, with the
   text of the zone: a document that moves the zone is a finding.
2. A watch kind `forward-url` (`endpoint`): an SSH client with a key made
   for the run and given up after it, the user of the fact `user` (else a
   fixed word), a remote forward of port 80 (`tcpip-forward`), a session
   channel with a shell, the banner read through `forward::Banner` with
   the rule of the service, a time limit of 45 s, then the close. It
   reports the host of the URL, and finds a banner with no URL that the
   rule accepts. The client: russh (as podnet's leg) or the OpenSSH of the
   runner; `pod-services-watch` runs in CI alone.
3. Its offline test against a stand-in SSH server on loopback that writes
   a banner in chunks; its plant; the watches of the four relays in their
   files. `services.yml` runs it at most once a day for each relay.

## Prove

```sh
cargo test -p pod-services-watch --test watches
cargo run -q -p pod-services-watch -- --service pinggy --service serveo --service localhost-run --service sandhole
```

## Done

2026-11-12. `52220f9` (the work, the entry T-267, the calls C88 and C89),
and the commit of this section (the plants and the record).

- `http-text` takes `url` in place of `endpoint`
  (`crates/pod-services-watch/src/http.rs`); `cloudflare-dns` gives the
  URL of its trace.
- The documents of the zones, read on 2026-11-12 through the proxy of the
  session with the user agent of the watch (each 200): `https://pinggy.io/docs/`
  holds `.run.pinggy-free.link` (its two sample URLs),
  `https://localhost.run/` holds `.lhr.life` (`a1b2c3d4e5f6.lhr.life`),
  `https://serveo.net/docs/` holds "A subdomain of serveo.net". Each is a
  watch `http-text` of its service.
- The kind `forward-url` (`crates/pod-services-watch/src/forward.rs`, call
  C88): russh 0.65 on ring and pure-Rust RSA over the dial of `Net`; an
  Ed25519 key made for the run, then no key; the fact `user`, else
  `pod-services-watch`; `tcpip-forward` of `localhost` and the port
  (`port`, 80 if none); a session channel with a shell and no terminal;
  `forward::Banner` with the rule of the service, within 45 s (`seconds`);
  the close. It reports the host of the URL. A banner with other URLs and
  none that the rule accepts is a `MOVED` on `url-match`; a banner with no
  URL is a failure. The watches: `pinggy` `ssh` with `port = 0` (its
  document writes `-R0:localhost:8000`), `serveo` `ssh-443`,
  `localhost-run` `ssh` (the user `nokey`), `sandhole` `ssh-443`.
- `services.yml` (call C89): the daily run opens one session with each
  relay; a run by hand that names no service and no kind gives the new
  `--skip-kind forward-url` to the runner.
- Tests: `tests/watches/forward.rs`, a forward relay of russh's server on
  the loopback that writes its banner in chunks, with six tests (a URL
  that chunks cut, `MOVED` on `url-match`, no URL, the bound, no key and
  the port of the watch, a refused forward and a service that is no
  relay); `http::http_text_wants_the_text` with a URL and a 404;
  `each_forward_relay_has_a_watch_of_its_banner_and_of_the_document_of_its_zone`
  in `crates/pod-services/tests/forward.rs`.
- Plants, each run in place with its patch and caught:
  `services-text-not-searched` (its patch made again for the URL) and
  `services-text-any-status` fail `http::http_text_wants_the_text`;
  `services-forward-url-skips-dropped` fails
  `forward::forward_url_finds_a_banner_with_no_url_that_the_rule_accepts`
  (the dashboard passes as the tunnel);
  `services-forward-url-user-dropped` fails
  `forward::forward_url_reads_a_url_that_two_chunks_cut`.

- A flaw that the Prove's run showed, fixed in place: `rdap` gave the
  failure of its last server alone (rdap.org's 429 for `localhost.run`)
  and dropped the failure of the registry's own server. The finding names
  each server now (`crates/pod-services-watch/src/rdap.rs`); the new case
  of `apis::rdap_wants_a_registration_that_does_not_end_soon` fails on the
  old code, which named the 429 alone.

Not measured: a live banner. The proxy of this session resets each SSH
connection. The Prove's run gives 5 holds (the three `http-text`, `rdap`
of `sandhole`, `github-file`) and 13 failures: each `forward-url`
(`free.pinggy.io:443 as http`, `localhost.run:22 as nokey`,
`serveo.net:443` and `demo.sandhole.com.br:443` as `pod-services-watch`),
`ssh-banner` and `ssh-host-key` with "Connection reset by peer", and
`rdap` of `localhost-run` (rdap.org answered 429; the same watch held in a
run some minutes earlier). The lead runs `services.yml` with the kind
`forward-url` on GitHub; its lines give the host of the URL of each
relay. T-267 proves the URL through the tunnel.

Checks: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets
--all-features -- -D warnings`; `cargo test -p pod-services -p
pod-services-watch --all-features` (pod-services 84 passed,
pod-services-watch 45 passed); `cargo todo check`; `python3 -I
scripts/check-design-paths.py`; `sh scripts/plant-each.sh --apply` (0
stale); `cargo deny --all-features --locked check advisories licenses bans
sources`; the runner links static on `x86_64-unknown-linux-musl` (`cargo
zigbuild`: no `PT_INTERP`, no `NEEDED`).
- The live run on GitHub (`services.yml`, kind `forward-url`, run
  43162302910 at `cb228fa`): 3 hold. `pinggy` (`free.pinggy.io:443`, the
  user `http`, a key of the run): `hxwaw-64-236-177-98.run.pinggy-free.link`
  (the zone of the fact holds; PodUtils/podnet#460). `localhost-run`
  (`nokey`, no key): `4b9581eb802ee3.lhr.life`. `sandhole` (a key of the
  run): `bc4urp.demo.sandhole.com.br`. `serveo` failed: it offers
  `publickey, keyboard-interactive`, and the watch tried a key and no key
  alone (T-272). The kind `http-text` (run 43162306650): each holds.

# T-267: `pod-services-watch`: `forward-url` proves the URL of the tunnel with a request through it

**Source:** T-225 (a URL that the rule of a relay accepts is not always the URL of the tunnel)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The watch `forward-url` (T-225) holds when the banner of a relay holds a
URL that the rule of the service accepts. The rule is a list of texts, so
a URL of the service that is not the tunnel's can pass it: the fact
`url-match` of `serveo` holds `.serveo.net`, and a URL of
`console.serveo.net` holds that text too (T-224; no source shows the
banner of Serveo). The watch then holds, and reports the host of a page
of the service. podnet's `ssh-relay` would give that URL to its user.

## Premise

- Read: `crates/pod-services-watch/src/forward.rs` (the remote forward
  goes to no local server; the client takes no channel `forwarded-tcpip`).
- Not measured: a banner of a relay, and the answer of a relay to a first
  request of a client that is no browser (a relay can answer with a page
  of its own). This sandbox has no SSH.

## Approach

1. The client takes each channel `forwarded-tcpip` of the session, and
   answers one HTTP request on it with a fixed answer that holds a word
   made for the run.
2. After the URL, a GET of the URL through the dial of `Net`, within the
   bound of the session. An answer with the word holds; another answer is
   a finding on `url-match` with the host.
3. The offline test: the stand-in relay opens a channel `forwarded-tcpip`
   for a request to its own HTTPS front. A plant that drops the compare
   of the word.

## Prove

```sh
cargo test -p pod-services-watch --test watches -- forward::
cargo run -q -p pod-services-watch -- --kind forward-url
sh scripts/plant-each.sh --group services
```

## Done

2026-11-12. The commit that names T-267.

- `crates/pod-services-watch/src/forward.rs`: the client takes each
  channel `forwarded-tcpip` and answers the head of its request with
  `200` and a word of the run (`pod-services-watch-` and 32 hex digits
  of the SHA-256 fingerprint of the key made for the run). After the URL,
  a GET of it through the dial (three redirects at most) within 20 s
  (`PROOF_LIMIT`): an answer of 2xx with the word holds; another answer,
  or none, is a finding on `url-match` (else `url-skip`) with the URL.
  The argument `prove` (true if none) turns the proof off.
- Tests (`crates/pod-services-watch/tests/watches/forward.rs`): the
  stand-in relay has an HTTPS front for `stand.test` that gives each
  request to the client through a channel `forwarded-tcpip`
  (`forward_url_proves_the_url_with_a_get_through_the_forward`) or answers
  with a page of its own (`forward_url_finds_a_url_that_is_a_page_of_the_relay`).
  The three tests of a banner whose host is no stand-in take `prove =
  false`. `cargo test -p pod-services-watch --all-features --test watches
  forward`: 12 passed.
- The plant `services-forward-url-word-not-compared` (any answer of 2xx
  holds) is caught by the test of a page of the relay.
- The READMEs of both crates name `prove` and the front of the stand-in.
- Not measured: the four live relays. The next run of `services.yml`
  (`--kind forward-url`) proves each URL from GitHub; a relay that
  answers a first request with a page of its own is a finding there.

# T-233: `pod-services`: the registry mcr.microsoft.com of podvm's profile playwright-chromium (PodUtils/podvm#269)

**Source:** PodUtils/podvm#269 (COORD-050 of podvm, for PodUtils/podvm@T-1694)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm's profile `playwright-chromium` names
`mcr.microsoft.com/playwright:v1.65.0-noble@sha256:9beb5460…`. The host
test of podvm finds `mcr.microsoft.com`, which `pod-services` does not
list, and podvm keeps the host in its list of reported hosts until the
crate lists it.

## Premise

- Read: PodUtils/podvm#269. The profile is not on podvm's `main` at
  `65e0c59` yet (PodUtils/podvm@T-1694 is open there).
- Measured on 2026-11-12: `GET https://mcr.microsoft.com/v2/` answers 200
  with no challenge. A HEAD of `/v2/playwright/manifests/v1.65.0-noble`
  with no token answers 200 with the digest of podvm's pin (an OCI image
  index).

## Approach

A service `mcr-registry` (kind `oci-registry`, endpoint `registry`
`mcr.microsoft.com`, fact `images`, no `token-realm`), the watches
`oci-ping` and `oci-digest`, as `opensuse-registry`. A test of podvm's
pin; the README row.

## Prove

```sh
cargo test -p pod-services --all-features --test podvm
cargo run -q -p pod-services-watch -- --service mcr-registry
```

## Done

2026-11-12. The service `mcr-registry` and its README row.
`the_registry_of_playwright_holds_the_pin_of_podvm` checks podvm's pin
and the absence of a token realm; `each_registry_answers_at_v2_over_https`
lists eight registries. `cargo test -p pod-services --all-features`: each
suite passes. The live watches: 2 hold (`oci-ping`, `oci-digest`).

# T-244: `pod-services`: the public TCP relays of Tox on port 443, with the key of each node and a watch of the list (PodUtils/podssh#196)

**Source:** PodUtils/podssh#196 (COORD-028 of podssh, for PodUtils/podssh@T-734)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

PodUtils/podssh@T-734 adds Tox's public TCP relays as a last road of a
pair. podssh writes no host of another party, so it needs the relays from
`pod-services`. The ask:

- A service `tox-tcp-relay`: each node of `https://nodes.tox.chat/json`
  whose `tcp_ports` holds 443 and whose `status_tcp` is true, as an IP
  literal and port 443.
- For each endpoint, the node's `public_key` (64 hex digits): the TCP
  relay's handshake boxes to that key.
- A watch: the list moves, so a watch of that JSON keeps the file current.
- podssh picks a relay by the SHA-256 of the pair's name among the
  endpoints in the file's order. A stable order helps both ends of a pair
  agree.
- The third party: the Tox project's public nodes, run by volunteers, no
  account. Each relay sees the keys of the two ends, the times and the
  sizes. podssh's end-to-end channel keeps the bytes from it.

## Premise

- Read: PodUtils/podssh#196; `crates/pod-services/services/zerotier-tcp-relay.toml`
  (the kind `tcp-relay`); `crates/pod-services-watch/src/http.rs` (the
  watch `http-json` and its form `member`, which finds the hosts of the
  endpoints anywhere in a document, but no port, no key and no condition
  of one item).
- Measured on 2026-11-12: `GET https://nodes.tox.chat/json` (its
  `last_scan` is 02:29 UTC) gives 28 nodes. Five list 443 in `tcp_ports`
  with `status_tcp` true: 119.59.101.63, 205.185.115.131, 188.245.84.166,
  172.104.215.182, 139.162.110.188. Each has `status_udp` true. The list
  writes `-` for a node with no IPv6.
- Not measured: a TCP connect or a handshake to a relay from here. The
  egress of the sandbox is an HTTPS proxy. The watch trusts the list's
  own `status_tcp`.

## Approach

1. `services/tox-tcp-relay.toml`: kind `tcp-relay`, one endpoint for each
   node (scheme `tcp`, the IPv4 literal, port 443, the name `node-` and
   the first eight digits of its key in lower case), and a fact
   `public-key-NAME` for each endpoint (the key as the list gives it).
   The endpoints come in the order of their keys (C83).
2. A general form of `http-json` (`key`): the list at the pointer holds
   one item for each endpoint, found by its member `key`, which equals
   the fact `fact-prefix` + NAME. The item holds the endpoint's host in a
   member of `member`, its port in `port-member` (a number or a list),
   and `true` in each member of `true-members`. An item with the port and
   the true members that the file does not have is counted, not found.
   A test against a stand-in document; a plant.
3. A test of the service in `crates/pod-services/tests/`; the README rows.

## Prove

```sh
cargo test -p pod-services -p pod-services-watch --all-features
cargo run -q -p pod-services-watch -- --service tox-tcp-relay
sh scripts/plant-each.sh --apply
```

## Done

2026-11-12. `f49e0c0` (the entry) and `09eb44c` (the work).

- `crates/pod-services/services/tox-tcp-relay.toml`: kind `tcp-relay`,
  five endpoints in the order of their keys (C83): `node-197f7466`
  (119.59.101.63), `node-3091c6be` (205.185.115.131), `node-96b66d30`
  (188.245.84.166), `node-da2bd927` (172.104.215.182), `node-f76a1128`
  (139.162.110.188), each scheme `tcp`, port 443; five facts
  `public-key-node-KEY8` (64 hex digits). Each source is the list, read on
  2026-11-12.
- `http-json` takes the form `key` (`key`, `fact-prefix`, `member`,
  `port-member`, `true-members`) in
  `crates/pod-services-watch/src/http.rs`; a host compares as an IP
  address in its one text form; `args::Args::opt_texts` is new. The
  READMEs of both crates name the form, the service and
  `crates/pod-services/tests/tox.rs`.
- `cargo test -p pod-services -p pod-services-watch --all-features`:
  each suite passes (`tests/tox.rs` 3, `tests/watches` 37 with the two
  new tests of the form). `cargo clippy -p pod-services -p
  pod-services-watch --all-targets --all-features -- -D warnings` and
  `cargo fmt --all --check` pass.
- The live watch, `cargo run -q -p pod-services-watch -- --service
  tox-tcp-relay`: `holds tox-tcp-relay http-json: 5 endpoints at /nodes of
  https://nodes.tox.chat/json; 5 of 28 items with tcp_ports 443 and
  status_tcp true, 0 of them not in the file`. With `--file` of a copy
  whose first key and second host are changed, it gives two `MOVED`
  lines (no item with the key; the host is `ipv4 "205.185.115.131"`) and
  exits 1.
- The plants `scripts/plants/services-json-items-key-not-compared.plant`
  and `scripts/plants/services-json-items-flag-dropped.plant` are caught
  (exit 101: their tests fail), each run as `scripts/plant-each.sh` runs
  it, with the target directory of the session.
  `sh scripts/plant-each.sh --apply`: 0 stale.
- Not measured: a TCP connect or a handshake to a relay. The watch trusts
  the list's `status_tcp`.

# T-252: podnet's change of `src/doctor.rs` for the lanes of A-C-10 (PodUtils/podnet#462)

**Source:** PodUtils/podnet#462 (COORD-042 of podnet; PodUtils/podnet@T-260, commit `9814f2d`)
**Category:** chore
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

PodUtils/podnet@T-260 gives a probe to the lanes `masque_udp443` and
`ws_upgrade` of `doctor --json`. It changed `src/doctor.rs`, a file of the
podnet block of `crates/pod-services/SOURCES`: a field `probes` of
`Report`, the calls of `lane_probes::start` and `finish`, the module
`lane_probes`. podnet asks whether `pod-services` takes the same lines.

## Premise

- Read: PodUtils/podnet#462; `crates/pod-services/SOURCES` (the podnet
  block: only the values of other parties moved; the code stays in
  podnet; the block has `taken bf0c7ca`, so the check compares its files
  with the parent of that commit).
- The changed lines hold no value of another party: no host, no port, no
  key.

## Approach

No port: the probes are podnet's code. Answer podnet in the next
hand-off: a new value of another party that a probe needs (a host, a
port) comes to `pod-services` by a COORD issue.

## Prove

```sh
python3 -I scripts/check-sources.py pod-services
```

## Done

2026-11-12. No change of `pod-services`: the lines are code, and the
block's take at `bf0c7ca` ended the freeze of its code. The answer goes
in the hand-off of the next tag.

# T-253: `pod-services`: a watch of the relay contract that `pod-relay` implements (PodUtils/podnet#463)

**Source:** PodUtils/podnet#463 (COORD-043 of podnet; the owner's ruling in podnet, "Relay contract watch"; PodUtils/podnet@T-134)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The owner ruled in podnet that the watch of the relay contract belongs to
`pod-relay` in podcrates: a scheduled job that reads
`https://tcp.ssh.relay.ajam.dev/llms-full.txt` and fails when the
contract that `pod-relay` implements changes (the frame format, the
paths, the limits of a session). No workflow of podcrates reads it.

## Premise

- Measured on 2026-11-12: `GET https://tcp.ssh.relay.ajam.dev/llms-full.txt`
  answers 200, `text/plain`, 18,359 bytes, SHA-256 `88eb1b0b…`, the same
  on two reads.
- `services.yml` runs the watches of `pod-services` each day; the watch
  kind `http-sha256` compares the SHA-256 and the length of a file at an
  endpoint with facts.

## Approach

An endpoint `contract` (role `contract`, path `/llms-full.txt`) of the
service `ajam-relay`, the facts `contract-sha256` and `contract-bytes`,
and an `http-sha256` watch of them. Each edit of the document is a
finding; the session reads the change against `pod-relay`, moves the
facts, and changes the crate where the contract changed.

## Prove

```sh
cargo test -p pod-services --all-features
cargo run -q -p pod-services-watch -- --service ajam-relay
```

## Done

2026-11-12. The endpoint, the two facts and the watch in
`crates/pod-services/services/ajam-relay.toml`. `cargo test -p
pod-services -p pod-relay --all-features` passes. The live watch:
`holds ajam-relay http-sha256: the SHA-256 of
https://tcp.ssh.relay.ajam.dev/llms-full.txt is the fact's; ... is 18359
bytes` (8 hold for the service). The watch kind has its own tests and
plants (T-050).

# T-254: `pod-services`: the npm archive of workerd for podvm's profile workerd-test (PodUtils/podvm#274)

**Source:** PodUtils/podvm#274 (COORD-053 of podvm, for PodUtils/podvm@T-1661)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm's profile `workerd-test` fetches the npm package
`@cloudflare/workerd-linux-64` (Cloudflare gives no OCI image of
workerd). podvm keeps the pins in its code and the host
`registry.npmjs.org` in its list of reported hosts until the crate lists
them.

## Premise

- Read: PodUtils/podvm#274 (the facts that podvm measured; podvm
  `392a1b92` adds the profile).
- Measured on 2026-11-12: the registry's document of version
  `1.20261029.1` (licence Apache-2.0) names the tarball; the archive is
  43,615,013 bytes, SHA-256 `771936b7…`, and its SHA-512 is
  `dist.integrity`; its member `package/bin/workerd` is 148,775,704
  bytes, SHA-256 `685acc33…`. Each value is podvm's.

## Approach

A service `cloudflare-workerd-npm` (kind `tool`, endpoint `archive`, the
facts of the table of podvm), an `http-sha256` watch of the archive, as
`alpine-netboot`; a test of podvm's pins; the README row.

## Prove

```sh
cargo test -p pod-services --all-features --test podvm
cargo run -q -p pod-services-watch -- --service cloudflare-workerd-npm
```

## Done

2026-11-12. `crates/pod-services/services/cloudflare-workerd-npm.toml`
and the README row. `the_archive_of_workerd_holds_the_pins_of_podvm`;
`cargo test -p pod-services --all-features --test podvm`: 9 pass. The
live watch: `holds cloudflare-workerd-npm http-sha256: the SHA-256 of
... is the fact's; ... is 43615013 bytes`.

# T-255: `pod-services`: the release archive of wasmtime for podvm's profile wasmtime-wasi (PodUtils/podvm#275)

**Source:** PodUtils/podvm#275 (COORD-054 of podvm, for PodUtils/podvm@T-1661)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm's profile `wasmtime-wasi` fetches the release archive of wasmtime.
podvm keeps its pins (`WASMTIME`) in its code until the crate holds them.
The Bytecode Alliance publishes no checksum file for the archives.

## Premise

- Read: PodUtils/podvm#275 (the facts that podvm measured; podvm
  `9817d687` adds the profile).
- Measured on 2026-11-12: the archive of the release `v50.0.1`
  (published 2026-10-29) is 11,577,424 bytes, SHA-256 `68546645…`, the
  digest that the release API gives for the asset; its member
  `wasmtime-v50.0.1-x86_64-linux/wasmtime` is 67,964,264 bytes, SHA-256
  `983e5757…`. Each value is podvm's.

## Approach

A service `wasmtime-release` (kind `tool`, endpoint `archive` on
`github.com`, the facts of podvm's table), an `http-sha256` watch of the
archive (it follows the redirect of GitHub), as T-254; a test of podvm's
pins; the README row.

## Prove

```sh
cargo test -p pod-services --all-features --test podvm
cargo run -q -p pod-services-watch -- --service wasmtime-release
```

## Done

2026-11-12. `crates/pod-services/services/wasmtime-release.toml` and the
README row. `the_archive_of_wasmtime_holds_the_pins_of_podvm`; `cargo
test -p pod-services --all-features --test podvm`: 10 pass. The live
watch: `holds wasmtime-release http-sha256: the SHA-256 of ... is the
fact's; ... is 11577424 bytes`.

# T-256: `pod-services`: the public wss:// peers of Yggdrasil on port 443 (PodUtils/podssh#203)

**Source:** PodUtils/podssh#203 (COORD-029 of podssh, for PodUtils/podssh@T-735)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

PodUtils/podssh@T-735, the last fallback of a pair after the road of Tox,
joins Yggdrasil's network through one WebSocket (`ygg-ws`), also
through an HTTPS proxy. It needs public peers that listen on `wss://`
and port 443, from `pod-services`: podssh reads the fact `urls` of the
service `yggdrasil-wss-peer` and picks one peer by a hash of the pair's
name.

## Premise

- Read: PodUtils/podssh#203; the list of the network
  (`yggdrasil-network/public-peers` at `0dc7fe1c`): seven `wss://` peers,
  six on port 443; the status page `https://publicpeers.neilalexander.dev/`
  on 2026-11-12: two online (`ygg-evn-1.wgos.org`, 100%;
  `donotclickthis.link/api/v2/socket`, 95%), four offline for 5 weeks.
- Measured on 2026-11-12: each of the two answers the WebSocket upgrade
  (the watch `websocket-upgrade`).
- Not measured: a join of the network through them from this sandbox.

## Approach

A service `yggdrasil-wss-peer` (kind `mesh-peer`), an endpoint for each
online peer, the fact `urls` sorted (one order for both ends of a pair),
a `websocket-upgrade` watch and a `github-file` watch of the list for
each peer; a test of the form; the README rows.

## Prove

```sh
cargo test -p pod-services --all-features --test yggdrasil
cargo run -q -p pod-services-watch -- --service yggdrasil-wss-peer
```

## Done

2026-11-12. `crates/pod-services/services/yggdrasil-wss-peer.toml`,
`tests/yggdrasil.rs` (2 tests), the README rows. The live watches: 4
hold (each peer upgraded; each host is in its file of the list). Only
two peers fit; the offline four stay out.

# T-260: `pod-services`: the public bootstrap nodes of HyperDHT (PodUtils/podssh#204)

**Source:** PodUtils/podssh#204 (COORD-030 of podssh, for PodUtils/podssh@T-736)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

PodUtils/podssh@T-736 is a road of HyperDHT where UDP passes: a node of
a pair announces a topic of a key, and the client connects by that key
through a hole that both ends punch. podssh adds no host of another
party, so the bootstrap nodes of HyperDHT's public network come from
`pod-services`: podssh reads the fact `nodes` of the service
`hyperdht-bootstrap` (`PodUtils/podssh:crates/podssh-cli/src/hyperdht.rs`,
`listed()`).
Until the list names a node, the road is off unless the user names a
DHT.

## Premise

- Read: PodUtils/podssh#204; `lib/constants.js` of `hyperdht` 6.36.0
  (the npm archive, `gitHead` `4fa85cdf`; the newest release on
  2026-11-12): `BOOTSTRAP_NODES` names three nodes in the form
  `IP@NAME:PORT`, each on port 49737. podssh read the same three in
  `peeroxide-dht` 1.7.4 (`DEFAULT_BOOTSTRAP`).
- Measured on 2026-11-12: the A record of each name holds the address of
  its text.
- Not measured: a DHT query to a node over UDP (no UDP from this
  sandbox).

## Approach

A service `hyperdht-bootstrap` (kind `dht-bootstrap`), an endpoint for
each node (role `node`, scheme `udp`, its address), the fact `nodes` in
the order of the source, the fact `addresses`; a `dns-addresses` watch
of the addresses and a `github-file` watch of `lib/constants.js`; a test
of the form; the README rows.

## Prove

```sh
cargo test -p pod-services --all-features --test hyperdht
cargo run -q -p pod-services-watch -- --service hyperdht-bootstrap
```

## Done

2026-11-12. `crates/pod-services/services/hyperdht-bootstrap.toml`,
`tests/hyperdht.rs` (2 tests), the README rows. The live watches: 2 hold
(each address is in the A records; `holepunchto/hyperdht`
`lib/constants.js` holds each text of `nodes`).

# T-271: `pod-services`: the VLESS node `node-xhttp-78-17-39-129` leaves (PodUtils/podssh#207)

**Source:** PodUtils/podssh#207 (COORD-033 of podssh, the live check of Q90 in PodUtils/podssh@T-574)
**Category:** chore
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh's live check of the public proxy nodes (its workflow
`proxy-nodes-live.yml`, run 43157171177 at podssh `0872c2c6`, on
`v0.27.0`): each node alone carries a session to `github.com:22`. Two of
the ten failed: the VLESS node `78.17.39.129:443` (path
`/assets/finvip02/`: connection refused) and the Trojan node
`70.34.207.14:443` (a timeout after 7 s). Q90 of podssh says a node that
fails leaves the catalog.

## Premise

- Read: PodUtils/podssh#207.
- `node-trojan-70-34-207-14` left with T-174 (`v0.28.0`).
- Not measured here: the nodes (no egress to them from this sandbox).

## Approach

Remove the file of the service `node-xhttp-78-17-39-129` from
`crates/pod-services/services/`; the README count of the kind
`proxy-node`.

## Prove

```sh
cargo test -p pod-services -p pod-services-watch --all-features
```

## Done

2026-11-12. The file is gone; 8 nodes of the kind `proxy-node` stay (one
VLESS, seven Trojan), the ones that carried the session in podssh's run.
A comment of `crates/pod-services-watch/tests/watches/xhttp.rs` no longer
names the node.

# T-272: `pod-services-watch`: `forward-url` tries keyboard-interactive, which Serveo's anonymous tunnel takes

**Source:** T-225 (its live run)
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The live run of `forward-url` (`services.yml` run 43162302910) failed on
`serveo`: "the relay takes neither a key of the run nor no key; it
offers: publickey, keyboard-interactive". `https://serveo.net/docs/`
says that an anonymous tunnel needs no account and no key. OpenSSH tries
keyboard-interactive after a key and no key; the watch did not, so it
found a failure that a user does not see.

## Premise

- Read: `https://serveo.net/docs/` ("You can try an anonymous tunnel
  without creating an account or key"); russh 0.65
  `authenticate_keyboard_interactive_start` and `_respond`.
- Not measured: the prompts of Serveo (no SSH from this sandbox); the
  next live run reads them.

## Approach

After a key of the run and no key, where the relay offers
`keyboard-interactive`: an empty answer to each prompt, for four rounds
at most. A test with a stand-in that takes only that login; a plant.

## Prove

```sh
cargo test -p pod-services-watch --all-features --test watches -- forward
```

## Done

2026-11-12. `crates/pod-services-watch/src/forward.rs`
(`Session::keyboard_interactive`): the method of a session that it lets
in reads "keyboard-interactive, no answer". Test:
`forward_url_takes_an_empty_keyboard_interactive_login` (a stand-in that
refuses a key and no key and asks one prompt); the 10 tests of
`forward` pass. The plant `services-forward-url-no-keyboard-interactive`
is caught. The live run follows the push.

# T-276: `pod-services`: the public Syncthing relays on port 443, with their device IDs (PodUtils/podssh#209)

**Source:** PodUtils/podssh#209 (COORD-035 of podssh, for PodUtils/podssh@T-571)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

PodUtils/podssh@T-571 adds Syncthing's relay road (podssh's feature
`strelay`) as a last fallback of the reverse road. It reads the service
`syncthing-relay` of `pod-services` and has no relays until it exists.
podssh pins each relay to its device ID in TLS.

## Premise

- Read: PodUtils/podssh#209: 8 of the 100 relays of
  `https://relays.syncthing.net/endpoint` listen on 443 (2026-11-12), with
  their device IDs in the issue.
- Not measured here: the pool, the relays.

## Approach

A service `syncthing-relay` (kind `relay`, or a kind that the README
names for it): an endpoint for each relay on 443 (its IP literal), a fact
`device-id-NAME` for each (as `public-key-node-KEY8` of `tox-tcp-relay`,
call C83), each value read from the pool endpoint with a date; an
`http-json` watch of the pool (form `key`, as T-244) that holds each
endpoint to the pool; a test of the form; the README rows.

## Prove

```sh
cargo test -p pod-services --all-features
cargo run -q -p pod-services-watch -- --service syncthing-relay
```

## Done

2026-11-12. `c71f9a5` (the work and call C104).

- `crates/pod-services/services/syncthing-relay.toml`: kind
  `syncthing-relay`, 25 endpoints `relay-ID7` (scheme `tls`, port 443,
  each an IPv4 literal), each with the fact `device-id-relay-ID7` (the
  device ID of the URL of the relay); the order of the device IDs. The
  rule (call C104): each relay of `/endpoint/full` on 443 with an IP
  literal and 7 days or more of uptime at the read. On 2026-11-12 the pool
  had 1036 relays, 68 of them on 443. `/endpoint` gives 100 relays at
  random: the 8 relays of PodUtils/podssh#209 were one sample; 2 of them
  are in the file, 5 were up for 1 to 2 days (one operator has 32 relays
  on 443, 30 of them up for less than 3 days), and 1 for 6.6 days.
- `http-json` takes `url-member` (`crates/pod-services-watch/src/http.rs`,
  `url_members`): the URL of an item gives the members `host` (an IPv6
  address with no brackets), `port` and each parameter of its query,
  decoded. The READMEs of both crates name the form, the service and
  `crates/pod-services/tests/syncthing.rs`.
- Tests: `crates/pod-services/tests/syncthing.rs` (3: each relay an IP
  literal on 443 with a device ID of eight groups of seven whose head is
  in its name; the order; the watch).
  `http_json_items_read_the_host_the_port_and_the_query_of_a_url` in
  `crates/pod-services-watch/tests/watches/http.rs` failed with the code
  before (no item has the key of its fact) and passes. `cargo test -p
  pod-services -p pod-services-watch --all-features`: each suite passes.
- The plant `services-json-url-query-dropped` (the query gives no member)
  is caught by that test.
- The live watch, `cargo run -q -p pod-services-watch -- --service
  syncthing-relay`: `holds syncthing-relay http-json: 25 endpoints at
  /relays of https://relays.syncthing.net/endpoint/full; 68 of 1036 items
  with port 443, 43 of them not in the file`.
- Not measured: a session through a relay (podssh's
  `strelay-interop.yml` runs it after its take).

# T-278: `pod-identity`: a display form of a fingerprint: base32 in five groups with a checksum of 4 bytes (PodUtils/podnet#479)

**Source:** PodUtils/podnet#479 (COORD-048 of podnet, ask A1, for PodUtils/podnet@T-261)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podnet's link workstream shows the identity of a peer to a person. It asks for a display form of a fingerprint beside the OpenSSH form `SHA256:`: base32 in five groups, with a checksum of 4 bytes, so that a person can read it aloud and a typing error fails.

## Premise

- Read: PodUtils/podnet#479 and its ruling "The link workstream" (podnet's
  `docs/decisions.md`, 2026-11-12); the workstream is P3 in podnet.
- Not measured: podnet's use of it; podnet writes no code for it now.
- `pod_identity` gives the OpenSSH form only. Find the alphabet, the group size and the checksum (a CRC-32 or the head of a SHA-256) in a published form first; record the choice as a call.

## Approach

`pod_identity::fingerprint::display(&key)` and its parse, which refuses a wrong checksum; tests of a known key, of each one-character change and of a swap of two characters.

## Prove

```sh
cargo test -p pod-identity --all-features
```

## Start condition

podnet starts its PodUtils/podnet@T-261 (it writes a COORD issue).

## Done

2026-11-12. The commit that names T-278 (call C118).

- `crates/pod-identity/src/display.rs`: `DisplayFingerprint::{of, parse,
  matches}`, its `Display` (`XXXXXXXX-XXXXXXXX-XXXXXXXX-XXXXXXXX-XXXXXXXX`),
  `DisplayError` (`Length`, `Character`, `Checksum`), and
  `PublicKey::display_fingerprint`. `PublicKey::fingerprint` and the form
  share one digest (`PublicKey::digest`).
- Tests (5): the form and its parse (either case, `-` or spaces or none);
  the form holds the head of the digest of the OpenSSH fingerprint; each
  change of one character (40 times 31) and each swap of two neighbours
  that differ fails the checksum; another length or alphabet is refused; a
  known vector, the key of the zero seed, computed apart with Python's
  `cryptography`: `SHA256:tAXFyTXI8xtDaujAEcwJslAYc9/6FKcUkd2Lw0xDhPo` and
  `WQC4LSJV-ZDZRWQ3K-5DABDTAJ-WJIBQ467-7KYVQCOL`. `cargo test -p
  pod-identity --all-features`: each suite passes; clippy is clean.
- Not done: the form in an allowlist file (`KeyName` keeps its forms, C118).

# T-304: `pod-tls`: a verifier that pins an Ed25519 identity of the peer (PodUtils/podnet#479)

**Source:** PodUtils/podnet#479 (COORD-048 of podnet, ask A7, for PodUtils/podnet@T-268 and PodUtils/podnet@T-273)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet's link authenticates a peer by its Ed25519 identity in TLS. The `mutual` module of `pod-tls` pins P-256 keys only.

## Premise

- Read: PodUtils/podnet#479 and its ruling "The link workstream" (podnet's
  `docs/decisions.md`, 2026-11-12); the workstream is P3 in podnet.
- Not measured: podnet's use of it; podnet writes no code for it now.
- Read `crates/pod-tls/src/mutual*` before the change: the pin of a P-256 key and the certificate it takes; rustls takes Ed25519 certificates with ring.

## Approach

A verifier of each side that takes a certificate whose key is the pinned Ed25519 key (a raw public key or a self-signed certificate), and refuses another key; tests with a minted certificate of each kind.

## Prove

```sh
cargo test -p pod-tls --all-features
```

## Start condition

podnet starts its PodUtils/podnet@T-268: met on 2026-11-12 (PodUtils/podnet#513).

## Done

2026-11-12, commits `f22be7c`, `89f3ed0` and the commit that closes this
entry (on a local branch; the main session merges). The module `peer` of
`pod-tls` (`crates/pod-tls/src/peer.rs`, `crates/pod-tls/src/peer/cert.rs`;
calls C175, C176): a client configuration that takes one server key and a
server configuration that requires a client key of a shared set, each
named as `pod_identity::KeyName` names a key; each side presents the
self-signed Ed25519 certificate of its `pod-identity` key, signed by the
identity itself; TLS 1.3, the scheme Ed25519, no resumption; the handshake
signature checked with the pinned key; a refused key is `Refusal` with
the key seen. Of the two kinds of the Approach, the self-signed
certificate is the one (C175): a raw public key of RFC 7250 is not
offered, and a certificate of another form with the pinned key passes.

- The Prove: `cargo test -p pod-tls --all-features` passes: `tests/peer.rs`
  9 passed (each on the pure provider and on ring: the pinned key on each
  side, another key refused on each side with the key named, a
  certificate of another form, no Ed25519 key, a certificate signed by
  another key, no client certificate, the names by fingerprint and by
  display form with a rotation, a provider with no Ed25519), the unit
  tests 66 passed (2 of the certificate),
  `tests/no_permissive_verifier.rs` 2 passed with `peer.rs` in `PINNED`
  and `DANGEROUS`.
- `cargo test --workspace --all-features`: 3150 passed, 0 failed, 44
  ignored. `cargo clippy --workspace --all-targets --all-features -- -D
  warnings`, `cargo fmt --all --check`, `cargo doc --workspace --no-deps
  --all-features` with `-D warnings`, `scripts/check-size.py`,
  `scripts/check-design-paths.py`, `scripts/check-probe.py`: clean.
- The plants `tls-peer-pin-skipped` and `tls-peer-signature-unchecked`
  are caught; `sh scripts/plant-each.sh --apply`: 0 stale.

# T-305: `pod-dns`: a reader of TXT and CNAME answers with EDNS0 and the TC bit, for DNS carriers (PodUtils/podnet#479)

**Source:** PodUtils/podnet#479 (COORD-048 of podnet, ask A10, for PodUtils/podnet@T-278 and PodUtils/podnet@T-281)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podnet's DNS carriers move bytes in TXT and CNAME answers. They need a reader of these answers that sends EDNS0 with a size and sees the TC bit (a cut answer).

## Premise

- Read: PodUtils/podnet#479 and its ruling "The link workstream" (podnet's
  `docs/decisions.md`, 2026-11-12); the workstream is P3 in podnet.
- Not measured: podnet's use of it; podnet writes no code for it now.
- Read `crates/pod-dns/src` before the change: which record types the parser reads, and whether a query sends an OPT record.

## Approach

The parse of TXT (the strings of each record) and CNAME; a query with EDNS0 and a size; the TC bit in the answer; tests against a stand-in server and the fuzz target of the parser.

## Prove

```sh
cargo test -p pod-dns --all-features
```

## Start condition

podnet starts its PodUtils/podnet@T-278.

## Correction

2026-11-13: PodUtils/podnet:TODO/link.md (read on 2026-11-13) gives
PodUtils/podnet@T-278 the start condition "Ask A10 is answered". The two
start conditions wait on each other; the work here ends the cycle (call
C248). `crates/pod-dns/src` before the change: `wire.rs` reads A, AAAA,
SRV and HTTPS records, its query has the ID 0 and no OPT record, and a
cut message is an error.

## Done

2026-11-13, commit 7ae9513. The module `txt` of `pod-dns`
(`crates/pod-dns/src/txt.rs`): `query(id, name, kind, edns)` with an OPT
record of the size (512 or more; `EDNS_SIZE` 1232), and `read(msg, id,
name, kind)`: the strings of each TXT record, each CNAME target, the TC
bit, the RCODE with its extended bits, the server's size. A cut in the
records is an answer only with the TC bit. The transport is the caller's
(call C248). `cargo test -p pod-dns --all-features`: 51 unit tests (4 in
`txt::tests`), `tests/txt_udp.rs` 2 (a stand-in server on the loopback
cuts at 512 bytes with no EDNS0 and sends 1232 whole; TCP gives the whole
answer), the other targets pass. The fuzz target `dns_wire` reads each
input as a TXT and a CNAME answer, with two new seeds;
`cargo test --manifest-path fuzz/Cargo.toml --lib` passed (9). The plants
`dns-txt-cut-taken` and `dns-txt-opt-not-sent` fail their tests.

# T-329: `pod-services`: the services `smee-io` and `hostc` (PodUtils/podssh#213)

**Source:** PodUtils/podssh#213 (COORD-039), PodUtils/podssh@T-741 and PodUtils/podssh@T-742.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Two last fallbacks of podssh (smee.io, a relay of webhooks; hostc, a
tunnel service) read their servers from `pod-services` alone. Until a
tag has them, each road stays off.

## Premise

- Read: `lib/server.js` of probot/smee.io at `922d925` (2026-11-12):
  `fastify.get('/:channel')` answers `text/event-stream`;
  `fastify.post('/:channel')` takes the payload.
- Read: akazwz/hostc at `c19ff67` (2026-11-12): `apps/cli/tsdown.config.ts`
  (`HOSTC_DEFAULT_SERVER ?? "https://hostc.dev"`),
  `packages/protocol/src/constants.ts` (`PROTOCOL_VERSION = 5`), the README
  (tunnels under `hostc.app`).
- Measured: IANA's RDAP bootstrap has no row for `io` and a row for `dev`
  (2026-11-12).

## Approach

`services/smee-io.toml` (kind `smee`, endpoint `server`) and
`services/hostc.toml` (kind `hostc`, endpoint `api`, facts `tunnel-zone`
and `protocol-version`), each with watches.

## Prove

```sh
cargo test -p pod-services -p pod-services-watch --all-features
cargo run -q -p pod-services-watch -- --service smee-io --service hostc
```

## Done

2026-11-12. `smee-io`: the fact `routes` held by a `github-file` watch of
`lib/server.js`, and `tls-name` of `server` (no `rdap`: `.io` has no RDAP
server). `hostc`: a `github-file` watch that the CLI's default server is
`hostc.dev`, an `http-text` watch of the whole statement
`export const PROTOCOL_VERSION = 5;` (a `github-file` watch of the value 5
would match any digit 5 of the file), and `rdap` of `hostc.dev`. Test
`the_servers_of_smee_io_and_hostc` (`tests/api.rs`); rows in the README.
The run of the watches: 5 hold.

# T-370: `pod-proxy`: MESSAGE-INTEGRITY, FINGERPRINT and the long-term key in `stun`, for TURN (PodUtils/podssh#214)

**Source:** PodUtils/podssh#214 (COORD-040), PodUtils/podssh@T-621 (TURN with RFC 6062).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod_proxy::stun` reads and writes the attributes of a message, but it
does not sign or check them. podssh's TURN road needs MESSAGE-INTEGRITY
(HMAC-SHA1 over the message, with the header's length set to cover the
attribute), its check (a later FINGERPRINT outside the length), the
FINGERPRINT (CRC-32 XOR `0x5354554e`), and the long-term key
(MD5 of `user:realm:password`). podssh holds copies in
`PodUtils/podssh:crates/podssh-ws/src/turn/msg.rs`.

## Premise

- Read: crates/pod-proxy/src/stun.rs at `a40b04f` (the codec, no I/O);
  `crates/pod-proxy/src/digest.rs` has an MD5.
- Read: podssh's ask: its functions pass RFC 5769's vectors 2.1, 2.2 and
  2.4.

## Approach

`stun::signed`, `stun::integrity`, `stun::fingerprint` and
`stun::fingerprint_ok`, `stun::long_term_key`, with TURN's methods and
attributes (RFC 8656, RFC 6062) as constants. HMAC-SHA1 through `hmac`
and `sha1` (pure Rust); the CRC-32 of the IEEE in the module. The tests
of RFC 5769, 2.1, 2.2 and 2.4, and a plant.

## Prove

```sh
cargo test -p pod-proxy --all-features stun
```

## Done

2026-11-12. crates/pod-proxy/src/stun_auth.rs at `a40b04f` (in `stun`; in
`crates/pod-turn/src/stun_auth.rs` since T-377):
`signed`, `integrity` (with `IntegrityError`; the compare of `hmac`
takes the same time for each value), `fingerprinted`, `fingerprint_ok`,
`long_term_key` (no SASLprep: the caller gives the prepared texts),
`message_type` with `Class`, and the methods and attributes of TURN.
HMAC-SHA1 through `hmac` 0.13 and `sha1` 0.11; the CRC-32 in the module.
Tests (`stun_auth_tests.rs`): the vectors of RFC 5769, 2.1, 2.2 and 2.4
check, and signing writes each again byte for byte; a changed byte and a
wrong key fail; the types of TURN. Plant
`proxy-stun-integrity-length-kept`.

# T-350: `pod-dns`: the daily DoH test to the public resolvers fails on Quad9's connect from a runner; CoreDNS on the loopback takes its place

**Source:** `docs/live-calls.md` (row L1); `live.yml` runs 42786042141,
42987300429 and 43172235777.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

`live.yml` runs `crates/pod-dns/tests/live_doh.rs` each day against the
six fallback resolvers of `pod-dns`. The test fails when one resolver
gives no TCP connection within 3 s. Quad9 did so from the runners in two
of the runs read ("9.9.9.9: no connection within 3 s", "149.112.112.112:
no connection within 3 s"), and a retry hid a third. The failure is the
network of the runner, not the crate: the runs of the same days of
`services.yml` hold the watches `doh-answer` of `quad9-doh`. The daily
test also repeats the watches: the liveness of each resolver is their
purpose.

## Premise

- Measured (the logs read 2026-11-12): `live.yml` run 42786042141 (job
  129727363776) failed in `every_resolver_answers_in_the_wire_form` on
  9.9.9.9; run 42987300429 (job 130411416214) on 149.112.112.112; run
  43172235777 printed "149.112.112.112 alone, attempt 1: Err(no connection
  within 3 s)" and passed on attempt 2.
- Read: the loopback tests of `pod-dns` (`crates/pod-dns/tests/doh_h2.rs`
  on h2's own server with Quad9's recorded answer, `doh_wire.rs`,
  `doh_json.rs`, `doh_kept.rs`, `doh_names.rs`) prove the client against
  servers that this crate wrote or recorded.
- Read (2026-11-12): https://coredns.io/plugins/tls (the server block
  `https://.` with `tls cert key` serves DoH);
  https://github.com/coredns/coredns/releases/tag/v1.15.0 (2026-10-21,
  Apache-2.0; `coredns_1.15.0_linux_amd64.tgz`, SHA-256
  `2495c5b8f3fab6d0a336c397f1227b75406d86e6ec7125744a29df9e936ab8cd`);
  the image `coredns/coredns:1.15.0`, index
  `sha256:0a9d8c8ddf34347eb59aad9a8784f0710de88d6d112726d11d271f9bc6daca26`.
- Not measured: CoreDNS's DoH with the client of `pod-dns` (HTTP/2, GET
  and POST of the wire form, a certificate for 127.0.0.1); CoreDNS has no
  JSON form, so the JSON form stays with the recorded fixtures.

## Approach

1. A step of the job `test` of `ci.yml`, scripts/ci/coredns-tests.sh
   (call C151): the image of images/coredns/Dockerfile, pinned to the
   index digest, through `scripts/pull-image.sh`; a Corefile with a
   server block `https://.:8443` and a zone file of the test (the plugins
   `tls` and `file`), a certificate for 127.0.0.1 that the script makes;
   the port on 127.0.0.1 alone.
2. A test target `doh_coredns` of `pod-dns`: a `Settings` with the one
   resolver 127.0.0.1:8443 and the test's root; the wire form by GET and
   by POST over HTTP/2 and over HTTP/1.1, an answer of the zone, NXDOMAIN
   at the first answer, and a refused certificate. With no server it
   skips, unless `POD_DNS_TEST_COREDNS=required`, which the step sets.
3. `live_doh.rs` runs each week (T-352) and by hand. A resolver that
   gives no connection is the watch's finding (T-351), not the test's.

## Prove

```sh
sh scripts/ci/coredns-tests.sh
cargo test -p pod-dns --all-features
sh scripts/plant-each.sh doh-coredns-skip-fails
```

## Correction

2026-11-12 (call C156):

- The release archive of CoreDNS 1.15.0 is the artifact, not the image of a
  Dockerfile in images/coredns/: the archive, read through the proxy of a
  session on 2026-11-12, has the SHA-256 of the Premise, and its program
  is static. The test target starts CoreDNS itself, on a free port of
  127.0.0.1, with a Corefile, a zone and a certificate that it makes for
  each test; `scripts/ci/coredns-tests.sh` downloads and checks the
  archive, and names the program in `POD_DNS_TEST_COREDNS_BIN`. A
  container cannot read files that a test makes unless the script makes
  them too.
- `pod-dns` asks by GET alone: it sends no POST. The test asks by GET over
  HTTP/1.1 and over HTTP/2.
- The test certificate of `pod-tls` (`crates/pod-tls/tests/common/cert_encoding.rs`)
  had a `dNSName` alone; a client that asks a resolver by its address
  verifies an `iPAddress`. The helper now writes an `iPAddress` for an IP
  literal.

## Done

2026-11-12, commit `4accab4` (call C156):

- `crates/pod-dns/tests/doh_coredns.rs`: 3 tests, each over HTTP/1.1 and
  HTTP/2 (the wire form of a name with two addresses, AAAA when A gave
  none, the SRV records; NXDOMAIN at the first answer with no connection
  to the second resolver; a certificate of another root refused).
- `sh scripts/ci/coredns-tests.sh` (the archive downloaded through the
  proxy of the session, its SHA-256 checked): exit 0, 3 passed, each line
  said. The test binary passed 30 runs in a loop.
- `cargo test -p pod-dns --all-features`: each target passed (with no
  CoreDNS on the path, `doh_coredns` skips).
- `sh scripts/plant-each.sh doh-coredns-skip-fails`: caught.
- `ci.yml` runs the script in the job `test`; `live.yml` runs `live_doh`
  on Thursdays and by hand. Not run here: the first run of `ci.yml` after
  the merge must show the step "pod-dns against CoreDNS" green, with the
  four lines `CoreDNS: ...`.

# T-356: `pod-services-watch`: `forward-url` against sish and sandhole on the loopback

**Source:** `docs/live-calls.md` (row L18).
**Category:** feature
**Milestone:** M5
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

The code of `forward-url` (`crates/pod-services-watch/src/forward.rs`)
is proven offline only against the stand-in of
`crates/pod-services-watch/tests/watches/forward.rs`, a server of russh
that this repository wrote. A second proof comes only from the daily
sessions with the free relays (Serveo, Pinggy, localhost.run, sandhole's
demo). When one of them changes (Serveo's console in T-323, Serveo's
login in run 43162302910), the code and the service are read together.
A relay that another party wrote, on the loopback, proves the client on
each push, apart from the services.

## Premise

- Read (2026-11-12): https://github.com/antoniomika/sish/releases/tag/v4.0.0
  (2026-10-27, MIT; `sish-4.0.0.linux-amd64.tar.gz`, SHA-256
  `3adb57cc008cb1d95d178a0ec0ceb67cf0d3645c0004d0d789011ce7dc01956f`; the
  image `antoniomika/sish:v4.0.0`, index
  `sha256:475a4943def8fdb3f28b5c58fa26ba74009266981e049cd125fdac9916cd8f44`);
  https://docs.ssi.sh/getting-started (`--ssh-address`, `--http-address`,
  `--domain`, `--authentication`, `--bind-random-ports`).
- Read (2026-11-12): https://github.com/EpicEric/sandhole/releases/tag/v0.10.5
  (AGPL-3.0; the binary `sandhole-linux-amd64`). The job runs it and links
  nothing of it.
- Measured: `services.yml` run 43162302910 failed `serveo forward-url` on
  the login ("it offers: publickey, keyboard-interactive").
- Not measured: the banner of sish and of sandhole with the rule of a
  service file; how each names the URL of a forward on the loopback.

## Approach

A step of the job `test` of `ci.yml`, scripts/ci/forward-relays-tests.sh
(call C151): sish on 127.0.0.1 (SSH 2222, HTTP 8080, the domain
`sish.test`, no login), and sandhole from its release binary checked by
its SHA-256. A test of `pod-services-watch`, with a service file of the
test for each (`url-match` `http://`, `.sish.test`), runs `forward-url`:
the session, the banner, the URL, and the GET through the tunnel with the
word of the run (the `Host` set to the name of the URL, the connect to
the loopback). With no relay it skips, unless
`POD_SERVICES_TEST_FORWARD=required`.

## Prove

```sh
sh scripts/ci/forward-relays-tests.sh
cargo test -p pod-services-watch --all-features
```

# T-358: `pod-proxy`: the STUN client against coturn on the loopback

**Source:** `docs/live-calls.md` (row L19).
**Category:** feature
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The STUN client of `pod-proxy` (`crates/pod-turn/src/stun.rs` since T-377) is proven
offline against the UDP stand-in of `crates/pod-testkit/src/stand.rs` and
the tests of `crates/pod-turn/src/stun_tests.rs`. A server of another
party is reached only by the daily watches `stun-binding` (UDP to
Cloudflare and Google). A server that another party wrote, on the
loopback, proves the client on each push (the attributes, the
XOR-MAPPED-ADDRESS, the transaction).

## Premise

- Read (2026-11-12): https://github.com/coturn/coturn (LICENSE: the three
  clauses of BSD; release 4.18.0, 2026-09-08); the image
  `coturn/coturn:4.18.0`, index
  `sha256:bbefd3e1fdfdc0d58770fe01b581fd8b00d9f3a5580d00acb77cf719a6bc78e3`
  (51 MB for amd64).
- Measured: the watches `stun-binding` hold in `services.yml` run
  43195020023: UDP leaves a runner.
- Not measured: coturn's answer to the Binding request of `pod-proxy`
  with `--stun-only` on 127.0.0.1.

## Approach

A step of the job `test` of `ci.yml`, scripts/ci/stun-tests.sh (call
C151): coturn with `--stun-only --listening-ip=127.0.0.1
--listening-port=3478 --no-cli`, with the host network. A test of
`pod-proxy` sends a Binding request and checks the mapped address
127.0.0.1 and the port of its socket. With no server it skips, unless
`POD_PROXY_TEST_STUN=required`.

## Prove

```sh
sh scripts/ci/turn-tests.sh
cargo test -p pod-proxy --all-features stun
```

## Done

2026-11-12, commit `d96eb0b` and the commit that closes this entry (on a
local branch; the main session merges). One script for T-358 and T-380
(call C197): `scripts/ci/turn-tests.sh`, in place of the planned
`stun-tests.sh` of the Prove, runs coturn 4.18.0 of
`images/coturn/Dockerfile` (the index digest of the Premise, read again
from Docker Hub's API and from its registry) on 127.0.0.1 with TURN and
STUN on port 3478, not with `--stun-only`: coturn answers Binding on the
port of TURN. The test target `crates/pod-proxy/tests/stun_coturn.rs`
(call C198) goes through `pod_proxy::stun`, and skips with no server
unless `POD_PROXY_TEST_STUN=required`; the script needs its two lines.
The step "pod-turn and pod-proxy against coturn" of the job `test` of
`ci.yml`; the row L19 of `docs/live-calls.md` names it.

- Measured (the "Not measured" of the Premise): a Binding request from a
  UDP socket on 127.0.0.1 gets a Binding success of the same transaction
  with XOR-MAPPED-ADDRESS, which maps the address and the port of the
  socket, and a FINGERPRINT that holds (`--fingerprint`). A request with
  the attribute 0x7f01 (one that a server must understand, not assigned)
  gets 420 with UNKNOWN-ATTRIBUTES 0x7f01. The same holds with Ubuntu's
  coturn 4.6.1.
- The run here: `sh scripts/ci/turn-tests.sh` passed 4 times in a row
  against the pinned image (docker ran in this sandbox); `cargo test -p
  pod-proxy --all-features stun` passes (the target skips with no
  server). The plant `proxy-stun-coturn-skip-fails` is caught (checked by
  hand); `sh scripts/plant-each.sh --apply`: 0 stale.
- CI proves at its first run: the pull of the pinned image on a runner,
  the step of `ci.yml`, and the plant in `plants.yml`.

# T-372: `pod-services`: `github-ssh` names SSH over port 443 (GitHub #95)

**Source:** GitHub #95.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`github-ssh.toml` has one endpoint, `github.com:22`. GitHub also serves
SSH at `ssh.github.com:443` with the same host keys. A host whose egress
permits only TCP 443 cannot select that endpoint from the data.

## Premise

- Read: the issue (GitHub's pages "Using SSH over the HTTPS port" and
  "GitHub's SSH key fingerprints", as the issue cites them).
- Not read here: the two pages themselves.

## Approach

An endpoint `ssh-443` (`ssh.github.com:443`) after `ssh`, with its source;
a watch `ssh-host-key` of `ssh-443` with the fact `host-key-sha256`; `about`
names both ports. The order of the endpoints stays.

## Prove

```sh
cargo test -p pod-services --all-features
cargo run -q -p pod-services-watch -- --service github-ssh
```

## Done

2026-11-12. `github-ssh.toml`: the endpoint `ssh-443` (`ssh.github.com:443`)
after `ssh`, its source GitHub's page (read here: it names
`ssh.github.com:443` and the Ed25519 fingerprint of the file); a watch
`ssh-host-key` of `ssh-443`; `about` names both ports. The README row.
`cargo test -p pod-services -p pod-services-watch` passes (the argument
check of T-324 holds the new watch). The next `services.yml` run reads the
keys on port 443.

# T-373: `pod-services`: Sandhole's remote port as a fact, and `Relay::remote_port` (GitHub #97)

**Source:** GitHub #97.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The Sandhole demo refuses a remote forward of port 0 and takes port 80. A
consumer that asks for port 0 (podnet's `ssh-relay`) fails, and the data
does not say why: `sandhole.toml` has no fact of the remote port, and
`forward::Relay` gives none.

## Premise

- Read: the issue, with the reporter's two runs of the watch
  `forward-url` (port 0 refused; port 80 holds).

## Approach

A fact `remote-port` = 80 in `sandhole.toml` with its source;
`forward::Relay::remote_port() -> Option<u16>`; a test for `sandhole`
(`Some(80)`) and for a relay with no fact (`None`); the README rows.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

2026-11-12. `sandhole.toml`: the fact `remote-port` = 80 with the
reporter's measure as its source; `forward::Relay::remote_port()`; test
`the_remote_port_is_the_relay_s_fact` (`Some(80)` for Sandhole, `None` for
the others); the README rows of the fact and of Sandhole.

# T-374: `pod-services`: Serveo's tunnels are under `serveousercontent.com`; the anonymous login (GitHub #98)

**Source:** GitHub #98; T-323 (the console URL).
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The banner of an anonymous Serveo session names its tunnel as
`https://NAME.serveousercontent.com`, and the console
`https://console.serveo.net/settings`. The rule `url-match` =
(`https://`, `.serveo.net`) accepts neither: T-323 skipped the console URL,
but the tunnel URL stays refused, and the watch `forward-url` moves. A
consumer that reads the banner finds no URL.

## Premise

- Read: the issue, with the reporter's run of `forward-url` on `ssh-443`
  (the banner held both URLs) and the documentation's placeholder
  `myapp.serveousercontent.com`.
- Read: `services.yml` run 43195020023 (T-323): the console URL first.

## Approach

`url-match` = (`https://`, `.serveousercontent.com`), with a measured
source; `url-skip` stays. The watch `http-text` of the prose "A subdomain
of serveo.net" goes, and `serveo` leaves `ZONE_DOCUMENTS` of
`tests/forward.rs`; the samples of the tests take the measured banner. A
fact `auth` (`publickey`, `keyboard-interactive`) with a note: an anonymous
session answers keyboard-interactive with an empty answer. A note of the
form with a named alias (private TCP, no URL).

## Prove

```sh
cargo test -p pod-services --all-features
cargo run -q -p pod-services-watch -- --service serveo
```

The next `services.yml` run holds `serveo forward-url`.

## Done

2026-11-12. `serveo.toml`: `url-match` = (`https://`,
`.serveousercontent.com`) with a measured source; `url-skip` stays; the
facts `auth` and `note`; the watch `http-text` holds the documentation's
placeholder `myapp.serveousercontent.com` (read here, 2026-11-12), so
`serveo` stays in `ZONE_DOCUMENTS`, against the issue's plan to drop the
watch. `tests/forward.rs`: the rule of the measured banner, and the
console refused. The README rows. The run here: the document holds; the
SSH watches need a direct egress, and the next `services.yml` run proves
`forward-url`.

# T-375: `pod-services`: `tuns-sh`, the hosted SSH tunnel of pico.sh, as data (GitHub #99)

**Source:** GitHub #99.
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The catalog has no entry for `tuns.sh` (pico.sh, on sish). A consumer
cannot name it, its endpoint or its host key.

## Premise

- Read: the issue (pico.sh's pages of the host keys and of tuns).
- Not measured: the URL in the banner of a session (a session needs an
  account).

## Approach

`services/tuns-sh.toml`: kind `ssh-tunnel`, endpoint `ssh` (`tuns.sh:22`),
facts `host-key-sha256`, `account-required`, `note` (the URL form
`https://{user}-NAME.tuns.sh`); watches `ssh-host-key` and `http-text` of
`https://pico.sh/tuns`. No `url-match`: `Relay::of` gives `None`, and
`tuns-sh` joins `NOT_FORWARD` of `tests/forward.rs` with the reason.

## Prove

```sh
cargo test -p pod-services --all-features
cargo run -q -p pod-services-watch -- --service tuns-sh
```

## Done

2026-11-12. `services/tuns-sh.toml`: endpoint `ssh` (`tuns.sh:22`), facts
`host-key-sha256` (computed here from the Ed25519 key of
https://pico.sh/host-keys; it equals the issue's), `account-required`,
`note`; watches `ssh-host-key` and `http-text` of https://pico.sh/tuns
(holds here). No URL rule: `tuns-sh` joins `NOT_FORWARD` of
`tests/forward.rs` with its reason; the README rows.

# T-376: `pod-services`: QSocket's relay and Portal's public relays as candidates, with their measured limits (GitHub #96)

**Source:** GitHub #96.
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The catalog has no entry for QSocket's relay (`relay.qsocket.io:443`) or
for Portal's public relays (`gosunuts.xyz`, `portal.dawnfullstack.com`).
Neither has a proven path both ways: the reporter's QSocket client sent
bytes to the server and got no output back; Portal registered a lease, and
the public URL of the lease failed TLS.

## Premise

- Read: the issue (the reporter's measurements).

## Approach

`services/qsocket-qsrn.toml` (kind `qsr-relay`) and
`services/gosuda-portal.toml` (kind `portal-relay`), each with its
endpoints, facts and watches as the issue gives them, a `note` that states
the measured limit, and no `[rank]`. No consumer selects either kind.

## Prove

```sh
cargo test -p pod-services --all-features
cargo run -q -p pod-services-watch -- --service qsocket-qsrn --service gosuda-portal
```

## Done

2026-11-12. `services/qsocket-qsrn.toml` (kind `qsr-relay`; endpoint `relay`
from QSocket's README at `f0dbbf7`, MIT; facts `secret-scheme`, `cipher`,
`note`; watches `tls-name` and `github-file`; no `rdap`, against the
issue's plan: `.io` has no RDAP server) and `services/gosuda-portal.toml`
(kind `portal-relay`; endpoints `gosunuts` and `dawnfullstack` from the
project's `registry.json` at `88d6457`; facts `identity`, `note`; watches
`http-status` of each root, one `github-file` for each endpoint (the kind
takes no `role`), `rdap` of `gosunuts.xyz`). No rank. The run here: 7 hold.
The README rows.

# T-377: `pod-turn`: a TURN client (RFC 8656) over UDP and TLS, on the STUN codec moved out of `pod-proxy` (GitHub #100)

**Source:** GitHub #100; PodUtils/podnet#485 (TURN-1 to TURN-7); PodUtils/podssh@T-621.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

The tree has the STUN codec in `pod-proxy` (`stun`, with the integrity of
T-370) and no TURN client. A host that reaches a TURN server on TCP 443
cannot allocate a relayed address. The codec has no SHA-256 credentials
(`PASSWORD-ALGORITHM`, `MESSAGE-INTEGRITY-SHA256`).

## Premise

- Read: the issue: the interface (`Settings`, `Client::{allocate, refresh,
  create_permission, bind_channel, send, recv, close}`, `Event`), the
  features `stun` and `turn`, the scope (no plain TCP, no DTLS, no
  RFC 6062), and the tests (a mock server with 401, 438 and 441).
- Read: crates/pod-proxy/src/stun.rs at `a40b04f`, `stun_auth.rs` and their tests.

## Approach

A new crate `pod-turn`: the codec moves there (feature `stun`, no async),
with its own MD5; `pod-proxy` depends on it with `stun` alone and keeps
`pod_proxy::stun` as a re-export. SHA-256 credentials with a fixed vector.
The client (feature `turn`) over the caller's dialer, TLS provider, clock
and UDP source; 401 and 438 answered with the fresh nonce; a changed user
refused (441). A mock TURN server on the loopback for the tests; a live
test that skips with no server of the caller (T-358: coturn on the
loopback). The static probe, a fuzz target of the codec, plants.

## Prove

```sh
cargo test -p pod-turn -p pod-proxy -p pod-services-watch --all-features
```

## Done

2026-11-12, commits `0a848e1`, `b7e059f`, `49b270b`, `74cec6f` and the
commit that closes this entry (on a local branch; the main session
merges). `crates/pod-turn`: the codec of STUN (moved with its tests, its
two plants under their names, and the one MD5 of the tree; calls C160,
C161), the SHA-256 credentials against a vector computed apart with
Python's `hashlib` and `hmac`, and the TURN client over UDP and TLS on
TCP (calls C162 to C164). `pod_proxy::stun` and `pod_proxy::digest::md5`
are re-exports; no copy of the codec stays in `pod-proxy`.

- The Prove (in `cargo test --workspace --all-features`: 3075 passed, 0
  failed, 43 ignored): `pod-turn` 35 passed (19 unit, `turn_udp` 12,
  `turn_tls` 4), 1 ignored (`live`, no server of the caller);
  `pod-proxy` 150 passed, 1 ignored; `pod-services-watch` 59 passed.
- `cargo test -p pod-turn --no-default-features --features stun`: 16
  passed (the codec alone, with no tokio and no TLS).
- `cargo clippy --workspace --all-targets --all-features -- -D warnings`,
  `cargo fmt --all --check`, the docs with `-D warnings`,
  `scripts/check-size.py`, `scripts/check-design-paths.py`,
  `scripts/check-probe.py` (`pod-turn` with `stun` in
  `static-probe-lean`, with `turn` in `static-probe`),
  `scripts/check-publish-order.py`: clean.
- `fuzz/`: the target `stun_message` with 10 seeds; `cargo test
  --manifest-path fuzz/Cargo.toml --lib` 9 passed; fmt and clippy clean.
- `sh scripts/plant-each.sh --apply`: 0 stale. The 7 plants of the crate
  are caught: `proxy-stun-integrity-length-kept`,
  `proxy-stun-length-trusted`, `turn-sha256-integrity-length-kept`,
  `turn-stale-nonce-not-taken`, `turn-channel-data-not-padded`,
  `turn-answer-integrity-unchecked`, `turn-refresh-not-on-timer`.
- Not run here: the static build on the targets of CI (the probes build
  in CI), the CI of a push, a live TURN server (T-380 runs coturn on the
  loopback). Before the release: the owner reserves `pod-turn` (and
  `pod-link`) on crates.io. GitHub #100 closes after the release, with
  the commits and the CI runs.

# T-378: `pod-devtunnel`: a client of Microsoft Dev Tunnels: the management API and the relay (GitHub #94)

**Source:** GitHub #94; PodUtils/podssh#216 (COORD-041, PodUtils/podssh@T-755, which PodUtils/podssh#215 of a tester asks for).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

No PodUtils binary can use Microsoft Dev Tunnels: create or list a tunnel,
get its connect information, open the relay WebSocket and a TCP channel to
a port of the tunnel host. A host that permits only TCP 443 can reach the
relay.

## Premise

- Read: the issue: the management host and API version, the device-code
  flows of GitHub and AAD (each identity a setting), a token store in a
  private file (`pod_core::files`), the relay's WebSocket subprotocol
  `tunnel-relay-client`, SSH with the user `tunnel`, `direct-tcpip`
  channels, a bounded reconnect.
- Read: podssh's ask (PodUtils/podssh#216): the client side alone: find a
  tunnel by name or id, its connect information and connect token; the
  relay's WebSocket with its subprotocol through the caller's TLS, proxy
  and WebSocket client; SSH with `none`; `direct-tcpip` as `AsyncRead +
  AsyncWrite`; named failures (management, WebSocket, SSH, channel,
  reconnect); a bounded reconnect with a fresh connect token; no token in a
  `Debug` or a line; a stand-in relay for the tests. podssh keeps the road,
  the token file and its doctor.
- Not read: the vendor's client (the only form of the protocol).

## Approach

A study of the vendor's client first: each value of the data with its
source in two `pod-services` files. Then the crate: the management client,
the token store (no token in output, logs or events), the relay client over
`pod-ws` and an SSH client of the tree, stand-ins of both for the tests.
The first part is podssh's client side (PodUtils/podssh#216); the
creation of tunnels, the device-code flows and the token store of #94
follow as a second part.

## Prove

```sh
cargo test -p pod-devtunnel --all-features
```

## Correction

2026-11-12: the first part is in (`7b8c2b7`, the crate; the next commit,
its plants `devtunnel-*` of `scripts/plants/`): `crates/pod-devtunnel`,
the client side that PodUtils/podssh#216 asks for.

- The study: the vendor's client microsoft/dev-tunnels (MIT) at
  `37956c63675e3339b42c7f852a5af5da1566c5b9`, its Rust client `rs/`
  first. Each value of the protocol is a fact of
  `crates/pod-services/services/microsoft-devtunnel.toml` with its source:
  the management host, `api-version`, `/tunnels/NAME` and
  `/tunnels/ID` on the host of the cluster, `tokenScopes=connect`, the
  schemes of `Authorization`, the subprotocol `tunnel-relay-client`, the
  relay's `tunnel TOKEN`, the SSH user `tunnel` with `none`, `direct-tcpip`
  to `127.0.0.1:PORT`. Its watches: six `github-file` of the vendor's
  client, `tls-name` of the management host, `rdap` of
  `visualstudio.com`. The Premise did not read the vendor's client; the
  host key of a session is one of the endpoint's `hostPublicKeys`, which
  neither ask names.
- In: `Management::connect_info` (a tunnel by name or by `ID.CLUSTER`),
  `ConnectInfo::parse`, `Relay` (the relay WebSocket over the caller's
  `pod_ws::Way`, SSH of russh with a host key of the tunnel, `open(port)`
  as a `Stream`, the bounded reconnect with a fresh connect token),
  `Step` and `step_of`, `UserToken` and `ConnectToken` with no `Debug` of
  the secret, the feature `standin`, the fuzz target
  `devtunnel_connect_info`, the static probe, the calls C165 to C169.
- The tests: `cargo test -p pod-devtunnel --all-features`: 12 unit tests,
  5 of the management API, 8 of the relay, 5 of the reconnect, 1 of the
  secrets (each line of `tracing`), and the ignored live test.
- The second part, open: the creation, the list and the delete of
  tunnels; the device-code flows of GitHub and AAD with the identities as
  settings and the refresh of an AAD token; the token store in a private
  file (`pod_core::files`); their stand-in tests (a create, a list). Then
  T-386 (the live run) and T-387 (the name on crates.io).

2026-11-17: the writes of the management API are in (the second part,
step 1 of 3): `Management::list` (`GET /tunnels` with `global=true`, the
tunnels of each region), `Management::create` (`PUT /tunnels/ID` on the
host of the cluster, or the global host with no cluster, with the name),
`Management::delete`, `Management::add_port` (`PUT /tunnels/ID/ports/PORT`),
`new_id` (the vendor's form of an id: an adjective, a noun, 7 characters),
`Owned` and `OwnedPort`. The facts `list-query`, `ports-path`,
`tunnel-id-*` and `write-calls` of `microsoft-devtunnel.toml`, each with
its source in the vendor's client at the same commit; the watch of
`http_client.rs` holds `write-calls`. The stand-in serves the writes (the
user's token alone; a tunnel access token gets 403). Tests: `tests/writes.rs`
(3), two unit tests. Plants `devtunnel-list-not-global`,
`devtunnel-create-unchecked`.

2026-11-17: the device-code logins are in (the second part, step 2 of 3):
`pod_devtunnel::login`. `Login::github()` (the vendor's GitHub App,
`https://github.com/login/device/code` and `/login/oauth/access_token`)
and `Login::aad(client_id)` (the caller's client id, the authority
`organizations`, the scope `PROD_FIRST_PARTY_APP_ID/.default`, at
`https://login.microsoftonline.com`); `Login::at` for a stand-in. `start`
gives a `DeviceCode` (the user code, the address, the life, the interval;
the device code stays in the crate). `poll` waits each interval through the
caller's clock, adds 5 s at `slow_down`, ends at a token, `access_denied`,
`expired_token` or the end of the code's life, and gives `Granted` (a
`UserToken` of the scheme `github` or `aad`, the refresh token of Entra ID,
the life). `refresh` gives a new Entra token. No token and no device code
is in a `Debug`, a line or an error text. The facts `github-login`,
`github-client-id`, `aad-login`, `aad-tenant`, `aad-app-id` of
`microsoft-devtunnel.toml`, each with its source (the vendor's client at
the same commit, GitHub's document of the device flow). The stand-in serves
both hosts on its listener (`Standin::set_logins`, `Standin::logins`):
GitHub's pending poll with 200, Entra's with 400, as the hosts do; the
token that it gives is the plan's user token, which its management API
takes. Tests: `tests/login.rs` (4: a GitHub login whose token the
management API takes, an Entra login with its refresh and a refused
refresh, `slow_down`, a refusal and the end of the code with no secret in
the words) and two unit tests. The plant `devtunnel-poll-no-slow-down` is
caught. Login failures name the step `Management`: a new step would break
the exhaustive match of podssh's `step_word`.

## Done

2026-11-17: the token store (the second part, step 3 of 3), and so the
second part. `pod_devtunnel::store::TokenStore` (`TokenStore::at(path)`):
`save(granted, now_ms)` writes the scheme, the token, the refresh token and
the end in milliseconds as JSON with `pod_core::files::replace_private`
(mode 0600, its directory made private; `Some(why)` when the directory was
not synced); `load()` reads it with `read_own(Others::NoAccess)` and gives
`Kept` (a `UserToken`, the refresh token, the end; `old(now_ms)` within
`MARGIN`, 5 minutes), and refuses a file that others can read or of another
shape or schema with no byte of it in the words; `forget()`. The text and
the tokens are cleared when they go; `Kept` has a `Debug` with no token.
Tests: `tests/store.rs` (4: a kept token read back and taken by the
management API of the stand-in, an Entra token with its refresh and end,
the mode 0600 and a file of mode 0644 refused, a file of another shape
refused). `cargo test -p pod-devtunnel --all-features`: 53 passed. The
plant `devtunnel-store-others-read` is caught. The live run is T-386.

# T-385: `pod-ws`: a client upgrade checks the subprotocol of the answer

**Source:** T-378 (found in the work of `pod-devtunnel`).
**Category:** defect
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_ws::url::dial_asking` offers a subprotocol in
`Sec-WebSocket-Protocol`, and does not read the answer's
`Sec-WebSocket-Protocol`. RFC 6455 section 4.1 says that a client fails
the connection when the server names a subprotocol that the client did not
offer. `pod-devtunnel` (the relay of Dev Tunnels) and the MQTT meeting
points of `pod-wormhole` offer one subprotocol each, and a server that
answers with another one goes on as if it took the offer.

## Premise

- Read: `crates/pod-ws/src/url.rs:280` (`dial_asking`) and its call of
  `client::upgrade_with`, which checks the status, `Upgrade` and the
  accept key, and gives back no header; `crates/pod-ws/src/handshake.rs:198`
  (`check_response`). The doc of `dial_offering` says that the server's
  choice is not checked, for a Wisp server of version 1 that names none.
- Not measured: a server that names another subprotocol; the stand-in of
  `pod-devtunnel` names the one offered.

## Approach

Give the head of the answer (or its subprotocol) back from
`upgrade_with`. In `dial_asking`, refuse an answer that names a
subprotocol that the request did not offer (`ConnectError::Upgrade`), and
keep an answer that names none, as a Wisp server of version 1 does. A test
with a server of the test that names another subprotocol; a plant that
removes the check.

## Prove

```sh
cargo test -p pod-ws --all-features
cargo test -p pod-devtunnel --all-features
```

## Done

2026-11-17. `pod_ws::client::upgrade_answering` (beside `upgrade_with`, which keeps its type for its callers in `pod-piping`, `pod-egress` and `pod-iroh`) gives the subprotocol that the 101 names. `url::dial_asking` (so `dial_offering`) refuses with `ConnectError::Upgrade` an answer that names a subprotocol that the request did not offer, or one when it offered none (`url::check_chosen`: any of a list offered, in any case; its words clean the name); an answer that names none goes on, as a Wisp server of version 1 does. `handshake::check_chosen_protocol` stays the stricter rule of `pod-link`'s carrier, which refuses an answer with none too. The upgrade moved to `src/client/upgrade.rs`, so `client.rs` stays under 500 lines. Tests: `tests/subprotocol.rs` (3: another subprotocol refused, also when none was offered; the one offered, none, and none with none go on, through `dial_offering` against a server of the test; the rule). The tests of `pod-ws`, `pod-devtunnel`, `pod-egress`, `pod-services-watch` and `pod-wormhole` passed (630). The plant `ws-chosen-protocol-unchecked` is caught.

# T-386: `pod-devtunnel`: the live run against the service with the owner's own token

**Source:** T-378 (GitHub #94: a live test with a token of the user, never a shared account).
**Category:** measurement
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The protocol of Dev Tunnels has no specification, and the stand-in of
`pod-devtunnel` speaks it as the vendor's client reads. No run proves the
crate against the live service: the management API, the relay's upgrade
with `tunnel-relay-client`, the host key of a real host, `direct-tcpip`
to a port of a host of the vendor's CLI, a reconnect with a fresh token,
and the SSH key re-exchange of russh, which the vendor's Rust client
turns off (call C168).

## Premise

- Read: `crates/pod-devtunnel/tests/live.rs` (ignored; the variables
  `POD_DEVTUNNEL_TOKEN`, `POD_DEVTUNNEL_SCHEME`, `POD_DEVTUNNEL_TUNNEL`,
  `POD_DEVTUNNEL_PORT`); `docs/live-calls.md` (its row).
- Not measured: the egress of this sandbox does not reach the service, and
  no token of the owner is a secret of the repository.

## Approach

A job of `live.yml`, by hand only, with the owner's token as a secret of
the environment of the job and a tunnel of the owner whose host runs the
vendor's CLI (`devtunnel host -p 22`) for the time of the run. The job
runs the ignored test. A finding (a value that differs, a refused
re-exchange) becomes an entry and a change of the facts of
`microsoft-devtunnel`.

PodUtils/podssh#403, ask 4, asks for the same run (the host with
`devtunnel host -t -` and a token of an operator), and for the measured
handshake, echo and throughput and the lines of each failure of the form
of the token. If the run passes, podssh turns the road on by default.

## Prove

```sh
cargo test -p pod-devtunnel --test live -- --ignored
```

## Start condition

The owner gives a token of his own account and a tunnel with a host, as
secrets of the job; the ruling of GitHub #94: never a shared account.

## Correction

2026-11-13, the owner's ruling "Open questions": the Problem assumes that
a live run needs the owner's token on each side. Microsoft's pages
(read 2026-11-13, updated 2026-02-12) say that a host needs an account
(or a host access token that an account gives, about 24 h), and that a
client needs none for a tunnel with anonymous access or with a connect
token. T-489 gives the client side with no account (`Credential`, the
step `devtunnel` of `live.yml`); the host side still needs one account to
make the tunnel.

# T-387: `pod-devtunnel`: the name on crates.io before the release

**Source:** T-378 (GitHub #94: the name in the reservation list of GitHub #1).
**Category:** release
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`docs/design.md`, section 4, names `pod-devtunnel`, and
`scripts/check-crates-io-names.py` fails for a name that is not on
crates.io with the repository of podcrates. crates.io answered 404 for
`pod-devtunnel` on 2026-11-12. A publish needs the reserved name (trusted
publishing does not work for a name that is not reserved).

## Premise

- Read: `scripts/check-crates-io-names.py`; `docs/design.md`, section 10
  (the owner reserves each new name before its first publish).
- Measured: `https://crates.io/api/v1/crates/pod-devtunnel` answered 404
  on 2026-11-12.

## Approach

The main session asks the owner to reserve `pod-devtunnel` (a 0.0.0
placeholder with the repository of podcrates) with the next release, as
for `pod-link`, and adds the name to the list of GitHub #1.

## Prove

```sh
python3 -I scripts/check-crates-io-names.py
```

## Start condition

The owner reserves the name on crates.io.

## Done

2026-11-13, in the commit of this record (no code). The owner reserved
`pod-devtunnel` at `0.0.0` with the repository of podcrates (GitHub #1,
the table "Registered on 2026-11-13"). `python3 -I
scripts/check-crates-io-names.py`: "94 names, 0 faults". The names
`pod-link`, `pod-turn`, `pod-warp`, `pod-netlab` and `podswarm` are on
crates.io too.

# T-380: `pod-turn`: the client against coturn on the loopback, over UDP and TLS

**Source:** T-377 (the live test has no server in CI).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The TURN client of `pod-turn` is proven against the mock server of its
tests (`crates/pod-turn/tests/common/mock.rs`), which is the reading of
RFC 8656 of the same author as the client, on the same codec. The live
test (`crates/pod-turn/tests/live.rs`) takes a server of the caller and
skips with none: no workflow names one. A server that another party
wrote proves the client on each push: its challenge, its nonces, its
lifetimes, its padding of ChannelData on TLS, its 441, its 437.

## Premise

- Read: T-358 (coturn 4.18.0 for the STUN client, the image
  `coturn/coturn:4.18.0` pinned by its index digest, call C151).
- Not measured: coturn's answers to the client of `pod-turn`: the
  long-term credentials of a static user (`--user`, `--realm`), TLS on a
  port of the loopback with a certificate that the test makes, the
  SHA-256 algorithm (coturn's `--pa` options), the relay of a peer on the
  loopback (`--allow-loopback-peers`).

## Approach

A script of the job `test` of `ci.yml` (with T-358, the same image and
call C151): coturn on 127.0.0.1 with a made-up user, a realm, a TLS port
and its certificate, and `--allow-loopback-peers`; then
`tests/live.rs` with `POD_TURN_LIVE_SERVER` (`udp://` and `tls://`),
`POD_TURN_LIVE_PEER` (a UDP echo on the loopback), and a variable that
makes a skip a failure. A row in `docs/live-calls.md`. A plant that turns
the TLS padding off must fail it.

## Prove

```sh
sh scripts/ci/turn-tests.sh
```

## Correction

2026-11-12: coturn 4.18.0 has no `--pa` option and no other option of a
password algorithm (`turnserver -h` of the image). Its source at
`1986df21e4b4152b5e0216989f649e20ff76aced` signs each answer with SHA-1
and sends no PASSWORD-ALGORITHMS. coturn proves the MD5 path alone; T-403
takes SHA-256 against a server of another party.

## Done

2026-11-12, commit `d96eb0b` and the commit that closes this entry (on a
local branch; the main session merges). One script for T-380 and T-358
(call C197): `scripts/ci/turn-tests.sh` runs coturn 4.18.0 of
`images/coturn/Dockerfile` (index
`sha256:bbefd3e1fdfdc0d58770fe01b581fd8b00d9f3a5580d00acb77cf719a6bc78e3`,
read from Docker Hub's API and from the manifest list of
`registry-1.docker.io`, the same digest; the pull by digest checked it
again) with the host's network on 127.0.0.1, and the step "pod-turn and
pod-proxy against coturn" of the job `test` of `ci.yml` runs it. The test
target `crates/pod-turn/tests/coturn.rs` (7 tests) skips with no coturn
unless `POD_TURN_TEST_COTURN=required`; the script needs a line of each
test. The row L35 and the rows of coturn in `docs/live-calls.md`; the
README of `pod-turn`.

- The run here: dockerd started in this sandbox, so the pinned image ran:
  `sh scripts/ci/turn-tests.sh` passed 4 times in a row (7 of
  `tests/coturn.rs`, 2 of `stun_coturn`; the coturn target takes 3.5 s).
  With `POD_TURN_TEST_COTURN_BIN=/usr/bin/turnserver` (Ubuntu's coturn
  4.6.1) it passes too; 4.6.1 needs `--no-cli` beside
  `--allow-loopback-peers` and sends reason phrases.
- Measured (the "Not measured" of the Premise): the static user gets a
  401 with ERROR-CODE, NONCE (24 hex digits, no `obMatJos2` cookie), REALM
  and FINGERPRINT, and no PASSWORD-ALGORITHMS: the client keys with MD5,
  and the integrity of each answer holds with FINGERPRINT after it. TLS on
  127.0.0.1:5349 with the certificate of the script: TLS 1.3
  (`openssl s_client`: `TLS_AES_256_GCM_SHA384`); the client with the
  script's root holds, with the default roots it fails at the stage
  `Tls`. The relay of a UDP echo on 127.0.0.1 holds with
  `--allow-loopback-peers`: a Send echo, and ChannelData of 3, 0, 4 and
  1001 bytes each way, padded on TLS. The lifetime: 600 s asked gives
  600 s; 7200 s asked gives the maximum 1800 s at the Allocate and at a
  Refresh. The 438 of a nonce of 2 s comes 2.3 s to 3.5 s after it
  (coturn's clock of each thread ticks each second); a client with no
  answer to 438 fails with `StaleNonce`, the default client sends again
  and holds. An Allocate of another user on the same 5-tuple gets 437; a
  Refresh of another user gets 441, an event of the client; a wrong
  password gets the second 401. An Allocate on the same 5-tuple up to 1 s
  after a close gets 437 (coturn frees the allocation at its next tick;
  the README says so). SHA-256: see the Correction.
- Findings, fixed here: coturn 4.18.0 sends no reason phrase, so a server
  error named the code alone: `Error::Server` names the code of the RFC
  (call C199; a unit test). The entrypoint of the image passes each
  argument through `eval echo`, which dropped `-n`: the script runs
  `turnserver` as the entrypoint (call C197). Written as an entry: T-403
  (SHA-256 against a server of another party). The measured answers go
  to T-381 as its Correction.
- The plants, each checked by hand: `turn-coturn-channel-data-not-padded`
  (the TLS test fails at its bound: coturn waits for the padding, and the
  stream is cut wrong), `turn-coturn-skip-fails`,
  `proxy-stun-coturn-skip-fails`; `sh scripts/plant-each.sh --apply`: 0
  stale.
- `cargo test -p pod-turn -p pod-proxy --all-features`: 240 passed, 0
  failed, 2 ignored (the coturn targets skip with no coturn); clippy of
  both crates, `cargo fmt --all --check`, `scripts/check-workflows.py`,
  `scripts/check-size.py`, `scripts/check-design-paths.py`: clean.
  TruffleHog 3.99.8 (the pinned image) finds nothing in the new files.
- CI proves at its first run: the pull of the pinned image on a runner
  (Docker Hub gave 429 here once, and `mirror.gcr.io` served the same
  digest), the step of `ci.yml`, and the three plants in `plants.yml`.

# T-381: `pod-turn`: the options of RFC 8489 and RFC 8656 that the client does not use

**Source:** T-377 (the parity list of `crates/pod-turn/README.md`).
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The TURN client of T-377 leaves these options out:

- The security features of a nonce (RFC 8489, 9.2): a nonce that starts
  with `obMatJos2` says whether the server sent PASSWORD-ALGORITHMS; a
  client that sees the bit and no attribute fails (a downgrade). The
  order of the 24 bits is not clear: the nonce of the example of RFC 8489,
  B.1 (`AAAB`) fits neither order. The client reads the attribute alone.
- USERHASH (RFC 8489, 14.4): the user's hash in place of the user.
- ALTERNATE-SERVER (300 Try Alternate, RFC 8489, 10): a 300 fails the
  request.
- The ALPN `stun.turn` of TURN over TLS (RFC 7443): the client offers no
  ALPN.
- EVEN-PORT, RESERVATION-TOKEN, DONT-FRAGMENT, ADDITIONAL-ADDRESS-FAMILY
  and REQUESTED-ADDRESS-FAMILY (RFC 8656): an allocation of the server's
  family, with no reservation.

## Premise

- Read: RFC 8489, sections 9.2, 10, 14.4 and appendix B.1; RFC 8656,
  sections 7 and 18; RFC 7443.
- Not measured: what coturn sends and takes (T-380 starts it); no
  consumer asks for an option now.

## Approach

Take each option when a consumer needs it, or when T-380 shows a server
that needs it: the order of the feature bits from coturn's source and its
answer, with a test against the mock and against coturn; ALTERNATE-SERVER
as a new allocation on the named server (with the same credentials, and a
check of the realm); the ALPN as a setting of `Transport::Tls`.

## Prove

```sh
cargo test -p pod-turn --all-features
```

## Correction

2026-11-12, measured by T-380 against coturn 4.18.0 on the loopback: its
401 holds ERROR-CODE, NONCE, REALM and FINGERPRINT alone. The nonce is 24
hex digits with no `obMatJos2` cookie, and no PASSWORD-ALGORITHMS comes,
so coturn needs none of the options of this entry. The client's Allocate
with no EVEN-PORT, no DONT-FRAGMENT and no address family holds. coturn
logs "TURN/STUN ALPN supported" and has the options `--alternate-server`
and `--tls-alternate-server`: a test of ALTERNATE-SERVER and of the ALPN
against coturn can use them.

## Done

2026-11-14, commits `623f6c4` (the code, the tests, the README of
`pod-turn` and `pod-tls`, the script and calls C562 to C567), `bc34417`
(the plants) and the commit that closes this entry (the test of a dropped
success, and its plant). Each option of the Problem:

- The nonce cookie (call C562): `SecurityFeature` reads PASSWORD-ALGORITHMS
  and username anonymity in both orders of the 24 bits (erratum 6290 of
  RFC 8489, 18.1, and the text of 9.2 with the example of RFC 8656, 20).
  coturn writes no cookie, so neither its source nor its answer gives the
  order (call C566). The nonce of RFC 8489, B.1 is `AAAC`, not `AAAB`: in
  the order of the erratum it announces username anonymity alone. A 401
  or 438 that announces PASSWORD-ALGORITHMS and holds none fails with
  `Error::Downgrade`; another such answer is dropped
  (`a_success_with_a_downgraded_nonce_is_dropped`: the Refresh goes again
  and fails by time).
- USERHASH (RFC 8489, 14.4): sent in place of USERNAME when the nonce
  announces username anonymity; `stun::userhash`. Proven by the request of
  RFC 8489, B.1 as erratum 6268 corrects it (its USERHASH, and its
  MESSAGE-INTEGRITY-SHA256 with the key of `TheMatrIX`) and by the mock;
  coturn has no USERHASH (call C566).
- ALTERNATE-SERVER (call C563): one redirect of the Allocate to another
  server, the same credentials, the realm of the settings or of the first
  server, ALTERNATE-DOMAIN only from a 300 signed with SHA-256; a refusal
  of the caller's way out fails with its words and its stage
  (`Error::Redirected`). Against coturn: a second coturn with
  `--alternate-server` and `--tls-alternate-server` (call C567).
- The ALPN `stun.turn` (call C565): `Transport::Tls { alpn }`, off in
  `Settings::tls`; `Client::alpn`; `pod_tls::Context::connect_over_alpn`.
- The options of an Allocate (call C564): `Settings::allocation`
  (`Allocation`, `Family`, `Port`), `Client::{relayed_addresses,
  reservation_token, address_error}`, DONT-FRAGMENT in each Send
  indication. Measured on 127.0.0.1: coturn 4.18.0 gives an even port and
  a token, and the next port for the token; takes DONT-FRAGMENT; answers
  IPv6 with 440; answers both families with IPv4, `0.0.0.0:0` and
  ADDRESS-ERROR-CODE 440 of IPv6 (the client drops the unspecified
  address); coturn 4.6.1 answers both families with IPv4 alone.
- Tests: `cargo test -p pod-turn --all-features`: 28 unit (8 new),
  `turn_redirect` 10, `turn_allocation` 4, `turn_udp` 12, `turn_tls` 4,
  `coturn` 7 and `coturn_options` 6 (skip with no coturn), `live` 1
  ignored. `sh scripts/ci/turn-tests.sh` passed with the pinned image of
  coturn 4.18.0 (dockerd started here) and with
  `POD_TURN_TEST_COTURN_BIN=/usr/bin/turnserver` (coturn 4.6.1 of
  Ubuntu); the 13 lines of `tests/coturn*.rs` and the line of
  ADDRESS-ERROR-CODE (the image alone). `cargo test -p pod-tls
  --all-features`: `caller_tls` 4 (1 new), each target passed.
  `cargo test -p pod-turn --no-default-features --features stun`: 18
  passed.
- Plants, each caught by hand: `turn-downgrade-not-checked`,
  `turn-downgraded-answer-kept`, `turn-downgraded-success-taken`, `turn-userhash-not-sent`,
  `turn-userhash-without-colon`, `turn-feature-one-order`,
  `turn-redirect-not-followed`, `turn-redirect-followed-twice`,
  `turn-redirect-realm-unchecked`, `turn-alternate-domain-unsigned`,
  `turn-redirect-stage-lost`, `turn-alpn-not-offered`,
  `turn-reservation-token-dropped`, `turn-dont-fragment-not-in-send`,
  `turn-family-unchecked`, `turn-unspecified-relay-kept`,
  `tls-connect-over-alpn-ignored`, and through coturn
  `turn-coturn-redirect-not-followed`, `turn-coturn-alpn-not-offered`,
  `turn-coturn-unspecified-relay-kept`, `turn-coturn-options-skip-fails`;
  `turn-stale-nonce-not-taken` (its patch takes the new context),
  `turn-coturn-skip-fails` and `turn-coturn-channel-data-not-padded` are
  caught again. `sh scripts/plant-each.sh --apply`: 0 stale.
- Not proven against a server of another party: the nonce cookie and
  USERHASH (coturn has neither; T-403 looks for a server with SHA-256), a
  dual allocation with an IPv6 relay (the host here has no IPv6, and
  coturn relays on 127.0.0.1 alone).

# T-396: `pod-link`: a TCP carrier with TLS 1.3 that pins the Ed25519 key of the peer, and its accept side (PodUtils/podnet#513)

**Source:** PodUtils/podnet#513 (COORD-057), for PodUtils/podnet@T-268; call C117 (the carriers are in `pod-link`).
**Category:** feature
**Milestone:** M2
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`pod-link` has the unix and the memory carriers. A link that crosses a
network needs a carrier over TCP. podnet's hello proves the keys on the
local carriers only: on a network the key of the peer belongs in the TLS
handshake of the carrier.

## Premise

- Read: PodUtils/podnet#513: TLS 1.3, the pin of the peer's Ed25519 key
  of `pod-identity` on each side (T-304), the accept side, a dial through
  the caller's dialer (proxy, egress) as the relay roads take one; podnet
  does not offer its hello on a network carrier; the keys of a multi-hop
  link come from `pod-e2e` (T-301).
- Read: `crates/pod-link/src/carrier.rs` (`Carrier`, `Listener`,
  `available()`), `crates/pod-link/src/unix.rs`.

## Approach

`tcp::Tcp` (the dial through the caller's `pod_core::Dial` or
`pod_proxy` dialer, TLS 1.3 alone, the client certificate of the local
identity, the pin of the peer's key by T-304) and its `Listener` (a bound
address, the server certificate of the local identity, the pin of each
allowed client key); `available()` with a reason; tests on the loopback
(a pinned key passes, another key is refused at the handshake on each
side, TLS 1.2 is refused), plants.

## Prove

```sh
cargo test -p pod-link -p pod-tls --all-features
```

## Done

2026-11-12, commits `1ed645b`, `89f3ed0` and the commit that closes this
entry (on a local branch; the main session merges). `tcp::Tcp` of
`pod-link`, behind the feature `tcp` (`crates/pod-link/src/tcp.rs`,
`crates/pod-link/src/tcp/listen.rs`; calls C177 to C179): the dial of
`KEY@HOST:PORT` through the caller's `Arc<dyn pod_core::Dial>`, TLS 1.3
with `pod_tls::peer` (T-304) and the ALPN `podlink/1`, the byte of
acceptance of the listener; the listener of `IP:PORT` with the shared set
of client keys, at most 64 handshakes at once, and the key of each client
at its accept (`accept_key`, and `accept_peer` of the trait `Listener`,
which the unix and the memory carriers give with no key); `available()`
names a provider or a host that cannot use it; the facts of a stream. The
README of `pod-link` has the API, the features and the parity list of
PodUtils/podnet#513; the README of `pod-tls` has the module `peer`. The
static probe links to itself over the carrier.

- The Prove: `cargo test -p pod-link -p pod-tls --all-features` passes:
  `tests/tcp.rs` 8 passed (a link of 3 streams of 256 KiB over TLS on the
  loopback, the dial through the way of the caller, the keys of each
  side, each form of a key name, `available()`, the usage errors, the
  class of a failure of the way, a silent peer that holds no other
  handshake and its time limit), `tests/tcp_refused.rs` 4 passed (another
  key refused on each side with the key named and the listener open
  after it, TLS 1.2 refused on each side); each other target of the crate
  passes as before.
- `cargo test --workspace --all-features`: 3150 passed, 0 failed, 44
  ignored. Clippy, fmt, the docs with `-D warnings`,
  `scripts/check-size.py`, `scripts/check-design-paths.py`,
  `scripts/check-probe.py` (`tcp` in `static-probe`): clean.
- The 6 plants are caught: `link-tcp-server-key-unchecked`,
  `link-tcp-client-key-unchecked`, `link-tcp-acceptance-skipped`,
  `link-tcp-tls12-listener`, `link-tcp-tls12-dialer`,
  `link-tcp-handshake-inline`; `sh scripts/plant-each.sh --apply`: 0
  stale.
- Not done here: the release of the tag that podnet takes, and the
  hand-off on PodUtils/podnet#513 (the main session).

# T-403: `pod-turn`: the SHA-256 credentials against a TURN server of another party

**Source:** T-380 (coturn 4.18.0 keys with SHA-1 alone).
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The SHA-256 credentials of `pod-turn` (PASSWORD-ALGORITHMS,
PASSWORD-ALGORITHM, MESSAGE-INTEGRITY-SHA256; RFC 8489, 9.2) are proven
by the vector of `crates/pod-turn/src/stun_sha256_tests.rs` and by the
mock of `crates/pod-turn/tests/common/mock.rs`, both of the same author
as the client. coturn 4.18.0 on the loopback (T-380) proves the MD5 path
alone: its 401 has no PASSWORD-ALGORITHMS. A server of another party with
SHA-256 does not prove the client on any push.

## Premise

- Read: coturn at `1986df21e4b4152b5e0216989f649e20ff76aced` (the
  revision of the image `coturn/coturn:4.18.0`):
  `src/server/ns_turn_server.c` signs each answer with `SHATYPE_DEFAULT`
  (SHA-1) and has no PASSWORD-ALGORITHMS; `turnserver -h` has no option of
  a password algorithm.
- Measured (T-380): coturn's 401 holds ERROR-CODE, NONCE (24 hex digits,
  with no `obMatJos2` cookie), REALM and FINGERPRINT.
- Not read: the TURN servers of other parties that can offer SHA-256
  (eturnal, Pion's `turn`, STUNner, and others) and their licences.

## Approach

Read the candidates: which one sends PASSWORD-ALGORITHMS and checks
MESSAGE-INTEGRITY-SHA256, its licence, and a pinned static artifact or
image. Run the chosen one on the loopback in `scripts/ci/turn-tests.sh`
(call C151) with a test of `tests/coturn.rs`'s form that needs SHA-256 and
fails on a skip, and a plant that signs with MD5. With no such server,
keep the entry open with what the reading found.

## Prove

```sh
sh scripts/ci/turn-tests.sh
```

## Done

2026-11-14, commits `6ef5f6e` (the script, the program, the test, the
plants, the README of `pod-turn` and call C576) and the commit that
closes this entry. The search (call C576) read coturn, pion/turn and
pion/stun (STUNner and LiveKit take them), processone/stun (eturnal),
turn-rs, xturn and libjuice. libjuice 1.7.4 alone takes the whole
request of RFC 8489, 9.2 and builds in seconds with no other package;
it has no release binary and no image, so `scripts/ci/turn-tests.sh`
fetches its source at the commit `b89c792e3612faf2f12cf35bcc56857313a06be3`,
checks the id, and builds its TURN server with `scripts/ci/juice-turn.c`
on 127.0.0.1:3498. `tests/juice.rs`, 2 tests: the 401 has the nonce
cookie `AAAD` (both features) and offers SHA-256 and MD5; the client
sends USERHASH, the PASSWORD-ALGORITHMS of the 401, PASSWORD-ALGORITHM
SHA-256 and MESSAGE-INTEGRITY-SHA256 alone, and libjuice answers a
success; a wrong password gets 401. libjuice signs each answer with
MESSAGE-INTEGRITY and the MD5 key alone, so the client refuses the
success (`Error::Integrity`), and the test asserts that refusal. The
check of an answer's MESSAGE-INTEGRITY-SHA256 by a server of another
party stays with the mock and the vector: xturn signs so, but needs
Erlang and Elixir in CI (a finding for the parent). `sh
scripts/ci/turn-tests.sh` passed with `POD_TURN_TEST_COTURN_BIN` (coturn
4.6.1 of Ubuntu) and libjuice 1.7.4: the 3 lines of `tests/juice.rs` and
each line of before. `cargo test -p pod-turn --all-features`: no
failure. Plants, each caught by hand: `turn-juice-sha256-key-of-md5`
(the SHA-256 key is the MD5 key: libjuice answers 401),
`turn-juice-md5-preferred` (the client takes MD5: no
MESSAGE-INTEGRITY-SHA256 goes), `turn-juice-skip-fails`. `sh
scripts/plant-each.sh --apply`: 0 stale.

# T-407: `pod-proxy`: fuzz targets of the server face of a proxy

**Source:** T-338 (the server face `pod_proxy::serve`, call C200).
**Category:** chore
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`pod_proxy::serve` (`read_socks5`, `read_http_proxy`) and
`pod_proxy::udp::unwrap` read the bytes of each client of the WARP proxy,
and a proxy that listens beyond the loopback takes them from other hosts.
The fuzz workspace (T-017) has the client face (`socks5_answer`) and the
HTTP head of a response (`http_head`), but no target reads a request of a
client.

## Premise

- Read: `fuzz/src/targets.rs` (`socks5_answer` runs the async exchange of
  the client face on a scripted stream), `fuzz/README.md`, the tests of
  `crates/pod-proxy/tests/serve.rs`.
- Not measured: no fuzz run of the server face.

## Approach

Two targets: `socks5_request` (the first byte chooses credentials or none;
the rest is what the client sends to `read_socks5` on a scripted stream,
on a current-thread runtime; no panic, a target that reads back) and
`proxy_udp_datagram` (`udp::unwrap`; a datagram that unwraps wraps back to
the same bytes with `wrap` or `wrap_name`); a third for
`read_http_proxy` (no panic; a `Forward` head has no `proxy-` header and
one `Connection`). Their seeds, the rows of `fuzz/README.md`, and the
check of the fuzz workspace.

## Prove

```sh
cargo check --manifest-path fuzz/Cargo.toml --bins
```

# T-416: `pod-services`: the kind `file-host` and four public file hosts, for PodUtils/podssh@T-738 (PodUtils/podssh#220)

**Source:** PodUtils/podssh#220 (COORD-045), ask 1.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

PodUtils/podssh@T-738 carries the resumable layer as one sealed upload to
a public file host for each piece, the last of the last fallbacks. The
catalog of `pod-services` has no kind for a file host, so podssh cannot
name a host, its upload form, its answer, its limits or its watch.

## Premise

- Read: PodUtils/podssh#220 (the four hosts as podssh read them on
  2026-11-12; its sources in the file docs/carriers.md of podssh, "the second
  reading of the file hosts").
- Not measured: an upload to each host from here and from a runner; the
  answer of 0x0.st (its page answered 500 to podssh on 2026-11-12).

## Approach

A kind `file-host` in the schema of `pod-services` (and its check in
`pod-services-watch`): an endpoint `upload` (https, 443, path) and the
facts `file-field`, `fields` (name=value, the shortest life), `answer`
(`text`, or `json` with a path), `serves` (the hosts of the answer's
URLs), `fetch-segment`, `fetch-method`, `delete` (`none`, or `token-form`
with its header and fields), `upload-bytes-most`, `uploads-per-hour`
(where published) and `one-person`; a watch `http-text` of each upload
page. Four services in podssh's order: `tmpfiles-org`, `litterbox`,
`temp-sh`, `0x0-st` (the last, with its terms against automated mass
uploads in a `note`). Each fact read again from the host's page with its
date; a test that each `file-host` service has each fact of its kind.

## Prove

```sh
cargo test -p pod-services --all-features
cargo test -p pod-services-watch --all-features
```

## Done

2026-11-13, commit 87085a0. The kind `file-host` with four services in
podssh's order: `tmpfiles-org` (rank 1), `litterbox` (rank 2), `temp-sh`
(rank 3) and `null-pointer-0x0` (0x0.st; no rank, C220; the id starts with
a letter, C221). Each has the endpoint `upload` (https, 443, a path) and
the facts `file-field`, `fields`, `life-seconds`, `answer` (with
`answer-pointer` for JSON), `serves`, `fetch-segment`, `fetch-method`,
`delete` (with `delete-token-header`, `delete-token-field` and
`delete-fields` for `token-form`), `upload-bytes-most`, `uploads-per-hour`
(tmpfiles.org alone), `one-person`, `automated-uploads-refused`,
`user-agent-names-program` (0x0.st) and `note` (C218).
`pod_services_watch::schema::kind_facts` holds the table of the kind;
`service_faults` checks a service against it in the data test and before
the network of a run. The watches: `http-text` of the pages of the facts,
`http-status` of the upload forms (temp.sh 405, Litterbox 412), and
`tls-name` alone for 0x0.st, which answers 500 to automated reads (C219).
No upload was made.

The readings (C219): read here on 2026-11-13, the pages of temp.sh and
Litterbox through the proxy, the pages of tmpfiles.org and catbox.moe's
terms through fetch.web.pkgforge.dev (the proxy resets tmpfiles.org and
0x0.st), and 0x0.st from the Wayback Machine's capture of 2026-03-11.
From podssh's reading of 2026-11-12 (the source names
PodUtils/podssh#220): `fetch-segment` and `fetch-method` of tmpfiles.org;
`answer`, `serves` and `fetch-method` of Litterbox and of temp.sh (a POST);
`answer` and `fetch-method` of 0x0.st. A run of the watches through the
proxy: 8 of Litterbox and temp.sh hold; tmpfiles.org and 0x0.st give a
reset of the proxy. T-418 gives podssh the terms; T-419 reads the facts of
podssh's reading again from its first live run.

`cargo test -p pod-services --all-features`: 97 passed (`tests/file_host.rs`
4). `cargo test -p pod-services-watch --all-features`: 61 passed (the data
tests `each_service_has_the_facts_of_its_kind` and
`a_file_host_with_faults_is_found_before_the_network`). The plant
`services-file-host-fact-missing` (no fact `one-person` of temp.sh) fails
`each_file_host_has_each_fact_of_its_kind`, checked by hand. Fixed in
place: the counts of `docs/live-calls.md` (176 watches of 81 files) and of
`tests/api.rs` (20) in the README of `pod-services`.

# T-439: `pod-ws`: a module `serve` with an accept loop, stage deadlines and caps for each address (GitHub #116)

**Source:** GitHub #116 (podswarm P-2).
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A coordinator of podswarm (and later its hub) listens for workers over
`wss` with mutual TLS. The accept loop must survive a flood of
unauthenticated connections and a reconnect storm: a deadline for each
stage before the session is ready, caps for each source prefix and in
total, an eviction by stage, and the socket options on each accepted
socket. `pod-ws` gives the calls of one handshake; each caller writes its
own loop. podssh#168 and podnet#384 name the same hazard.

## Premise

- Read (2026-11-13): GitHub #116; podswarm spec, file 21, sections 6.9
  and 7 (ask P-2, milestone M4); file 16, section 14; file 26, rulings
  R-01 and R-04.
- In podcrates now: `crates/pod-ws/src/server.rs` has `check_upgrade`,
  `check_upgrade_or_raw`, `switching` and `session`; no accept loop, no
  stage deadline, no cap. `crates/pod-link/src/tcp.rs` has a listener
  with `handshake_timeout` and `MAX_HANDSHAKES` (64), with no WebSocket
  and no cap for each address.
- T-036 (the relay role of podssh) and T-420 (the server half of the
  WebSocket carrier of `pod-link`) can take the same loop.
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podnet and podssh: the server half of the
  WebSocket carrier of `pod-link` (T-420, podnet) and the relay role of
  podssh (T-036) take the same loop, and PodUtils/podssh#168 and
  PodUtils/podnet#384 name the hazard. It moved from M8 to M1, with T-420
  in item 3 of the work order.

## Approach

A module `pod_ws::serve` behind a feature `serve`, with the interface of
file 21, section 6.9: `Deadlines` (TLS, head, ready, first frame), `Caps`
(`max_unauth`, `per_prefix` on /32 and /64 with no loopback exemption,
`preauth_bytes`, the size and lines of the head), `Serve`, `Accepted`
(the session, the peer address, `pod_tls::peer::peer_key`, a `PreAuth`
gate) and `serve` over listeners that the caller binds with the caller's
TLS server config. Eviction of the earliest stage, the oldest in it; an
accept over `per_prefix` closes. `TCP_NODELAY`, and `TCP_NOTSENT_LOWAT`
where the system has it, on each socket.

## Prove

```sh
cargo test -p pod-ws --all-features
```

The tests: 1,000 upgrades from the loopback with at most 64 pre-auth
reach the caller; a client that stalls in TLS, in the head or before its
first frame is cut at that deadline; with 64 pre-auth from 127.0.0.1 the
next accept from it closes and one from 127.0.0.2 is taken; with
`max_unauth` full an accept evicts the oldest of the earliest stage;
`getsockopt` reads both options; a plant that skips a deadline fails.

## Start condition

It goes with T-420 (the server half of the WebSocket carrier).

## Done

2026-11-13, commit 3ada550: `pod_ws::serve` (feature `serve`) with
`Deadlines`, `Caps`, `Serve`, `Accepted` (with the head and the socket
options), `PreAuth` and `serve`; calls C250 to C252. `cargo test -p pod-ws
--all-features`: 0 failed; `tests/serve.rs` 10 passed (1,000 upgrades
with at most 64 before `ready` in 30 s), `tests/serve_caps.rs` 3 passed,
6 unit tests. The plants `ws-serve-head-deadline-skipped`,
`ws-serve-evict-oldest-of-all`, `ws-serve-prefix-uncapped`,
`ws-serve-ready-not-cut` and `ws-serve-lowat-unset` are caught.

# T-440: `pod-tls`: an enrolment mode of the client verifier of `peer` that admits any Ed25519 key and reports it (GitHub #117)

**Source:** GitHub #117 (podswarm P-3).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

A new worker of podswarm has a key that the coordinator does not know. It
proves its key in the TLS handshake and shows an invite after it. The
server must admit a client of any Ed25519 key whose handshake signature
verifies, report the key, and let the caller check the invite. Such a
client fails with `Refusal::Unpinned` today.

## Premise

- Read (2026-11-13): GitHub #117; podswarm spec, file 21, section 7 (ask
  P-3, milestone M4); file 16.
- In podcrates now (T-304, done): `crates/pod-tls/src/peer.rs` has
  `Keys` (a live set), `Refusal::{Unpinned, NotEd25519}`, `peer_key`,
  `client_config` and `server_config` with a pinned client verifier; TLS
  1.3 only, no tickets. The rest of the ask exists; the gap is the
  enrolment mode. `crates/pod-tls/src/mutual.rs` (P-256 pins) has no such
  mode either.
- `crates/pod-tls/tests/no_permissive_verifier.rs` guards against a
  verifier that admits with no check.
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone (the enrolment of its workers). It
  stays in M8 and waits until the podswarm session starts.

## Approach

A client mode of `peer`: `Clients::{Pinned(Keys), AnyEd25519}` for
`server_config`, or a separate `enrol_server_config` (podcrates chooses
the form that keeps the guard simplest). In the enrolment mode the
verifier admits a certificate of any Ed25519 key when its CertificateVerify
signature verifies with that key, ignores names, dates and extensions,
and refuses each other key type with `NotEd25519`. `peer_key` reports the
key. The pinned mode stays the default.

## Prove

```sh
cargo test -p pod-tls --all-features
```

The tests: a client of a key outside `Keys` passes in the enrolment mode
and `peer_key` gives its key; it fails in the pinned mode with
`Unpinned`; a bad CertificateVerify fails in both modes; a P-256 client
fails with `NotEd25519`; a plant that skips the signature check in the
enrolment mode fails the guard.

## Start condition

The podswarm session starts, or a sibling asks for it (the owner's ruling
"podswarm", 2026-11-13).

# T-441: `pod-proxy`: `ChildIo::spawn_args` with no shell, a stderr pipe and a wait future (GitHub #120)

**Source:** GitHub #120 (podswarm P-10).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The `ssh` and `exec:` roads of podswarm run a known program as a byte
stream. A command through `sh -c` needs quoting, and a quoting mistake
runs another command. The road must read stderr apart (to name the cause
of a failure) and wait for the exit with no poll loop.

## Premise

- Read (2026-11-13): GitHub #120; podswarm spec, file 21, section 7 (ask
  P-10, milestone M1); file 04.
- `ChildIo::start` (private, T-934) takes a `std::process::Command` and
  adds the pipes and the kill on drop; `spawn_args` can use it.
- In podcrates now: `ChildIo` in `crates/pod-proxy/src/stream.rs` has
  `spawn(command)` (`sh -c`, stdin and stdout piped, stderr inherited, a
  kill on drop) and `exited()` (`try_wait`). The argv form, the stderr
  pipe and the wait future are the gap.
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone: each caller of `ChildIo::spawn`
  gives a command line of its user, for which `sh -c` is right. It stays
  in M8 and waits until the podswarm session starts.

## Approach

Add `ChildIo::spawn_args(program, args)` (no shell; stdin, stdout and
stderr piped; `kill_on_drop`), `ChildIo::take_stderr()` and the async
`ChildIo::wait()`. Keep `spawn` and `exited` for the `exec:` proxy of
podnet.

## Prove

```sh
cargo test -p pod-proxy --all-features
```

The tests: an argument with a space, a `;` and a `$` reaches the program
as one value; a line on stderr comes from `take_stderr`, apart from
stdout; `wait` gives the status 0, 7 and 255; a drop kills a running
child; the tests of `spawn` and `exited` do not change.

## Start condition

The podswarm session starts, or a sibling asks for it (the owner's ruling
"podswarm", 2026-11-13).

# T-418: Tell podssh the terms of the file hosts that the catalog records (PodUtils/podssh#220)

**Source:** T-416 (the reading of the terms of the four file hosts).
**Category:** docs
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The terms of 0x0.st refuse backups, CI build artifacts and other automated
mass uploads; its operator asks client software for the consent of its
user and for a User-Agent that names the program, and the host answers 500
to automated reads. The terms of tmpfiles.org refuse commercial automation
without permission; the terms of Catbox refuse commercial use without
approval. podssh asked for the four hosts and does not know these terms.

## Premise

- Read: the pages of the four hosts on 2026-11-13 (T-416, C219, C220);
  the files `crates/pod-services/services/*.toml` of the kind `file-host`
  (the facts `automated-uploads-refused`, `user-agent-names-program` and
  `note`).
- Not measured: whether 0x0.st answers a runner of GitHub.

## Approach

A comment on PodUtils/podcrates#105 (the answer to PodUtils/podssh#220)
by the parent session: the ids of the four services, the rank of each,
the facts `automated-uploads-refused` and `user-agent-names-program`, the
`note` of each host, and that `null-pointer-0x0` has no rank (C220). The
choice to take 0x0.st stays podssh's.

## Prove

```sh
cargo test -p pod-services --test file_host
```

## Done

2026-11-13, the comments 6840697609 and the next one on
PodUtils/podcrates#105: the ids of the four services, the terms of
0x0.st (automated mass uploads refused, consent and a User-Agent that
names the program, 500 to automated reads; no rank, the facts
`automated-uploads-refused` and `user-agent-names-program`), of
tmpfiles.org (commercial automation needs permission), of Catbox
(commercial use needs approval), of temp.sh (one person), the source of
each fact (C219) and T-419.

# T-419: `pod-services`: the facts of the file hosts that podcrates did not read, from podssh's first live run

**Source:** T-416 (the facts that come from podssh's reading).
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

Some facts of the kind `file-host` are podssh's reading of 2026-11-12, not
a page that podcrates read or a measurement: `fetch-segment` (`dl`) and
`fetch-method` of tmpfiles.org; `answer`, `serves` and `fetch-method` of
Litterbox and of temp.sh (a download by POST); `answer` and
`fetch-method` of 0x0.st. podcrates makes no upload, so its watches do not
prove them.

## Premise

- Read: the source of each of these facts names PodUtils/podssh#220 with
  the date 2026-11-12 (C219).
- Not measured: an upload and a fetch at each host.

## Approach

When podssh's first live run of PodUtils/podssh@T-738 reports an upload and a fetch at
a host, change the source of each of these facts of that host to the
measurement (`measured`, with the run and its date), or change the value
that the run disproves.

## Prove

```sh
cargo test -p pod-services --test file_host
```

## Start condition

podssh reports a live run of PodUtils/podssh@T-738 with an upload and a
fetch at a file host.

# T-489: `pod-devtunnel`: a client with no user token, for a tunnel with anonymous access or with a connect token

**Source:** the owner's ruling "Open questions" (2026-11-13), the read of Microsoft's pages of Dev Tunnels.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The client of `pod-devtunnel` asks the management API for the connect
information with a user token (`Scheme::{Github, Aad, Bearer}`) in each
case. A tunnel can grant access with no account: an access control entry
that allows anonymous access (`devtunnel host --allow-anonymous`,
`devtunnel access create --anonymous`), or a connect token that its
owner gives (`devtunnel token TUNNEL --scopes connect`, about 24 h). The
client cannot use either, so a user with no account cannot connect.

## Premise

- Read on 2026-11-13: https://learn.microsoft.com/en-us/azure/developer/dev-tunnels/security
  and .../cli-commands (updated 2026-02-12): "By default, hosting and
  connecting to a tunnel requires authentication with the same ...
  account that created the tunnel"; an allow-anonymous entry gives access
  with no authentication; a client access token "allows the bearer to
  connect to any ports of the tunnel"; a web client sends
  `X-Tunnel-Authorization: tunnel <TOKEN>`; tokens expire after about
  24 h and only a user identity refreshes them.
- Read: `crates/pod-devtunnel/README.md` (`UserToken`, `Scheme`,
  `Management::connect_info`).
- Not measured: the answer of the management API to a request with no
  `Authorization` for a tunnel with anonymous access, and to a request
  with `Authorization: tunnel TOKEN`.

## Approach

A credential of the caller with three forms: a user token (as now), a
tunnel access token (`tunnel TOKEN`, used for the API and for the
relay), and none (a tunnel with anonymous access). The source of each
header in the vendor's client (`microsoft/dev-tunnels`, `rs/src/`),
cited as the README cites the others. The stand-in answers each form and
refuses a missing token where the tunnel has no anonymous entry. A
refusal names the form that the caller gave. The live test of T-386 can
then run its client side with no account.

## Prove

```sh
cargo test -p pod-devtunnel --all-features
```

## Done

2026-11-14, commits 2f3c60c (the client, the stand-in, the live step) and
the commit of this record (the plants). The API: `Credential::{User,
Access, Anonymous}` with `form()`, `AccessToken::new`; `Relay::connect`
takes `impl Into<Credential>`; `Management::connect_info(&locator,
&credential)`; `ConnectInfo::token()` is an `Option`. A tunnel access
token goes to the API as `Authorization: tunnel TOKEN`; with no token the
request has no `Authorization`. An answer with no connect token sends the
caller's tunnel access token to the relay, and no token for a caller with
none; a user token stays refused (C553). The sources are in the README of
the crate, with the facts `access-scheme`, `credential-calls` and
`anonymous-calls` of `microsoft-devtunnel` and their watches. The
stand-in: `Plan::{access, anonymous, mints_for_all}`, `Seen::forms`; it
refuses a missing token at the API and at the relay where the tunnel has
no anonymous entry, and each refusal names the form, never a token
(C554). `tests/live.rs` takes the user's token, else
`POD_DEVTUNNEL_ACCESS_TOKEN`, else no token; `live.yml` runs it by hand
with the input `measure` set to `devtunnel` and the secrets
`POD_DEVTUNNEL_TUNNEL`, `POD_DEVTUNNEL_PORT`, `POD_DEVTUNNEL_ACCESS_TOKEN`
(C555; `docs/live-calls.md`, L45).

`cargo test -p pod-devtunnel --all-features`: 14 unit tests,
`tests/credential.rs` 5, `tests/management.rs` 5, `tests/reconnect.rs` 5,
`tests/relay.rs` 8, `tests/secrets.rs` 1 (now with a tunnel access token),
1 ignored. `cargo test -p pod-services --all-features` and `-p
pod-services-watch` pass. Plants (group `devtunnel`), each caught by hand
with its EXPECT: `devtunnel-access-token-not-kept`,
`devtunnel-standin-takes-no-token`, `devtunnel-refusal-no-form`,
`devtunnel-access-token-in-debug`; `devtunnel-no-subprotocol` moved to the
new code and is caught.

What podssh calls (PodUtils/podssh@T-755): with its token file,
`Relay::connect(way, settings, locator, UserToken::new(scheme, text)?,
report)` as before; with a token that the owner of the tunnel gives,
`AccessToken::new(text)?` in its place; with no token,
`Credential::Anonymous`. Its doctor shows `Credential::form()` and
`step_of`; a refusal of the step `Management` with no token means that the
tunnel has no anonymous access.

# T-490: `pod-tls`: the server half of ECH, a ClientHello in the shape of a browser, and the measure of the handshake (GitHub #130, deferred)

**Source:** GitHub #130 (marked deferred by its author).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** L
**Status:** open

## Problem

`pod-tls` seals a ClientHello with ECH on the client side (`src/ech/`)
and falls back to a plain hello after 4 s, but no crate publishes an ECH
config, accepts a sealed hello or returns `retry_configs`. No crate
shapes a ClientHello as a browser does (the order of the extensions, the
ciphers, the groups, GREASE at random for each connection), and no test
measures the time of a handshake or the size of the first record.

## Premise

- Read: GitHub #130 (2026-11-12; its rules ECH-1 to ECH-5, CH-1 to
  CH-4, TIME-1 to TIME-3 and its gate); `crates/pod-tls/src/ech/`.
- Not measured: none here.
- The issue marks the work deferred; no consumer asks for it now.

## Approach

As the issue says, in three parts: the server half of ECH (a config in
an HTTPS or SVCB record, the accept of a sealed hello on a name of the
deployment, `retry_configs` on a refusal); profiles of a ClientHello as
data files taken from captured browser hellos, compared field by field
and by JA4; the measure of the time to the first byte, the round trips
and the first record against a recorded baseline in CI.

## Prove

```sh
cargo test -p pod-tls --all-features
```

## Start condition

A consumer asks for it, or the owner starts it (the issue is marked
deferred).

# T-501: `pod-turn`: the TCP relay of RFC 6062 (PodUtils/podnet#521)

**Source:** PodUtils/podnet#521 (COORD-064), PodUtils/podnet@T-321.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podnet closes each of its issues before a complete beta, and its entry
PodUtils/podnet@T-321 is a take of a crate of podcrates: the TCP relay of RFC 6062: a TURN client that opens a TCP connection to a peer through the server (`Connect`, `ConnectionBind`, `ConnectionAttempt`). The crate has
no such part.

## Premise

- Read: PodUtils/podnet#521 (2026-11-13). Not read yet: the text of
  PodUtils/podnet@T-321 and its tests; the agent of this entry reads them first.

## Approach

in `pod-turn`, the methods and attributes of RFC 6062 and a `Client::connect(peer)` that gives a stream over a second TCP connection bound with `CONNECTION-ID`; tests against coturn with `--tcp-relay` in `scripts/ci/turn-tests.sh` and a mock server.

## Prove

```sh
cargo test --workspace --all-features
```

## Done

2026-11-23, `6fd6b57b`. `cargo fmt --all`, `cargo clippy -p pod-turn
--all-targets --all-features -- -D warnings` and `cargo test -p pod-turn
--all-features` pass. `tests/turn_tcp.rs` proves the TCP allocation,
Connect, ConnectionBind, the bare RFC 6062 section 4.5 data stream, its
refresh, a ConnectionAttempt, and each named error. `tests/coturn_tcp.rs`
is ignored and runs in `scripts/ci/turn-tests.sh` against coturn.

# T-502: `pod-testkit`: a headscale harness for the tests of a Tailscale node (PodUtils/podnet#521)

**Source:** PodUtils/podnet#521 (COORD-064), PodUtils/podnet@T-114; PodUtils/podnet#760 (COORD-130 of podnet: a shared harness from podssh's `ts-headscale`: headscale, its DERP, a `tailscaled` target and a userspace peer, the plant `unknown-key`, and a reusable workflow).
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

podnet closes each of its issues before a complete beta, and its entry
PodUtils/podnet@T-114 is a take of a crate of podcrates: a harness that starts headscale (a self-hosted control server of Tailscale) with a pre-auth key, for the tests of a tailnet node, beside the one of podssh. The crate has
no such part.

## Premise

- Read: PodUtils/podnet#521 (2026-11-13). Not read yet: the text of
  PodUtils/podnet@T-114 and its tests; the agent of this entry reads them first.

## Approach

in `pod-testkit`, feature `headscale`: start a pinned headscale binary (fetched by digest in CI, as `scripts/ci/fetch-tool.sh` fetches tools) on loopback with its DERP server, make a user and a pre-auth key, give the URL and the key, stop and clean up; a skip line where the binary is absent; read podssh's harness first.

## Prove

```sh
cargo test --workspace --all-features
```

## Done

2026-12-03, commit eb51def. The harness is the feature `headscale` of
`pod-testkit` (call C1073), not of `pod-ts`, which does not exist yet:
`headscale::Tailnet::start` starts headscale with its embedded DERP server
and a CA of the run (rcgen), a target node of `tailscaled` with Tailscale
SSH and a peer node, each a child process on 127.0.0.1 in userspace
networking with a SOCKS5 server; `Headscale::key` writes each pre-auth key
to a file of the mode 0600; `need_headscale!` skips, and fails with
`POD_TESTKIT_HEADSCALE=required`. The configuration and the policy come
from the file `ts-headscale-lib.sh` of podssh at `df6c729` (`SOURCES`).
`scripts/ci/headscale-tests.sh` fetches headscale 0.29.7 from its release
(SHA-256 checked) and `tailscaled` and `tailscale` of the image
`tailscale/tailscale:v1.104.7` (index digest), the versions of podssh's
images, and runs `tests/headscale.rs`, where a skip fails; with
`--fetch DIR` it is the contract for a consumer, in place of a reusable
workflow. The step "pod-testkit against headscale and tailscaled" of
`ci.yml`. The plant `testkit-headscale-unknown-key` joins the nodes with an
unknown key. Proved here: the unit tests of the configuration, the key, the
user id and the certificates; the two tests of `tests/headscale.rs` and the
plant against stand-in programs of the same command lines. The cloud
session may not run the downloaded programs: the first run of the step on
GitHub proves the harness against headscale and `tailscaled`.

# T-528: `pod-services`: three of the four file hosts fail live from GitHub: the download URL of tmpfiles.org, the upload form of litterbox, the busy answer of 0x0.st (PodUtils/podssh#230)

**Source:** PodUtils/podssh#230 (COORD-053 of podssh; its live test `filehost-live.yml`, run 43430909173 at podssh `77fd6f1`, podcrates `v0.39.0`; PodUtils/podssh@T-738).
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh's live test sends 32 KiB through each host of the kind `file-host`
from a GitHub runner, by each host's catalog form: upload, download,
delete. `temp-sh` works. `tmpfiles-org`: the upload works, but its
download URL (`/dl/ID/NAME`) gives 2792 bytes of the file's HTML page, not
the file. `litterbox`: the upload answers HTTP 412. `null-pointer-0x0`:
busy at once (429 or 503 with no `Retry-After`); 0x0.st may refuse cloud
addresses.

## Premise

- Read: PodUtils/podssh#230 (2026-11-13); `crates/pod-services/services/`
  (`tmpfiles-org.toml`, `litterbox.toml`, `null-pointer-0x0.toml`,
  `temp-sh.toml`), `crates/pod-services/tests/file_host.rs`, row L37 of
  `docs/live-calls.md`.
- The egress of a cloud session of podcrates does not reach these hosts:
  their pages are read through the read-only mirror
  (`fetch.web.pkgforge.dev`), and a live upload runs only on GitHub.

## Approach

Read the current documents of each host. tmpfiles.org: the URL form
that gives the file today (a header, a query, another segment). litterbox:
the fields and headers that its upload takes today (412 is a refused
precondition, often a missing `User-Agent` or a field). 0x0.st: its policy
on cloud addresses and automated clients; if it refuses them, mark the
host with a fact that a road reads to leave it out by default, and say so
in the note. Fix the facts of each form with their source and date; drop
a host from the rank only where no form works, with a note that says why.
A live check on GitHub (a step of a live workflow that uploads, downloads
and compares a small file for each host) proves each form.

## Prove

```sh
cargo test -p pod-services --all-features
cargo test -p pod-services-watch --all-features
sh scripts/plant-each.sh services-file-host-any-link services-file-host-refusal-text-dropped services-file-host-refused-on-by-default
POD_FILE_HOSTS= cargo test -p pod-services-watch --test file_host_live -- --ignored --nocapture
```

The last command is the step "pod-services, a round trip through each
public file host" of `live.yml` (by hand: `gh workflow run live.yml -f
relay=none -f file-hosts=`); it runs only on GitHub.

## Done

2026-11-13, commit f0c4d30. The readings, each with its source in the
files of `crates/pod-services/services/`:

- tmpfiles.org: the page at the URL of the answer links a signed
  download of a short life, `https://tmpfiles.org/dl/EXPIRY.SIGNATURE/ID/NAME`
  (FreshTomato-Project/freshtomato-arm#344, 2026-11-11;
  Eber-Rodrigues/BA#1, 2026-10-02). A GET of the page, then of that
  link, gave the file from a GitHub runner on 2026-11-13
  (timerloggedout-spec/termux-monorepo#5254, runs 43367104139 and
  43367428428); its `/dl/ID/NAME` gave the page, and a User-Agent of a
  library got 403. New fact `fetch-link-prefix`; `fetch-segment` empty
  (call C283).
- litterbox: the API page (`tools.php`) and its ShareX setting name
  `reqtype`, `time` and `fileToUpload`, and no header; the upload form
  of the front page also sends `fileNameLength=16`. A WAF (BunkerWeb) is
  in front of the API since 2026-10. The cause of the 412 is not known:
  podssh's run did not keep its text. The fields are the form's (call
  C281); the rank stays. T-529 reads the result of the live step.
- 0x0.st: its page (Wayback capture of 2026-11-03) has no rule for cloud
  addresses, blocks the exit nodes of Tor, refuses CI build artifacts,
  automated mass uploads and AI slop; the runners of podssh and of
  another party got 429 or 503 on 2026-11-13. New fact `on-by-default`,
  false for 0x0.st (call C282).

The round trip `pod_services_watch::file_host::trip` and its live test
`crates/pod-services-watch/tests/file_host_live.rs` in the new step of
`live.yml` (L39 of `docs/live-calls.md`). `cargo test -p pod-services
--all-features`: 97 passed. `cargo test -p pod-services-watch
--all-features`: 70 passed, 1 ignored (the live trip). The three plants
were caught by hand; `sh scripts/plant-each.sh --apply`: 0 stale.

The proof that remains: the live run of the step on GitHub, which this
session does not dispatch. T-529 takes its result.

# T-529: `pod-services`: the result of the first live round trip of the file hosts; the text of litterbox's 412

**Source:** T-528 (PodUtils/podssh#230).
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The forms of T-528 come from pages and from the runs of other parties.
The live step of `live.yml` proves them. litterbox answered 412 to
podssh's upload from a GitHub runner on 2026-11-13, and the cause is not
known: the API answers 412 with a text that names the fault, and
podssh's run did not keep the text. T-528 changed the fields to those of
the host's upload form (call C281). A road of podssh reads the new facts
`on-by-default` and `fetch-link-prefix` only after a tag.

## Premise

- Read: the Done section of T-528, calls C281 to C283.
- The egress of a cloud session of podcrates does not reach the hosts.
  Only a run on GitHub measures them.

## Approach

Read the log of the step "pod-services, a round trip through each public
file host" of the first run of `live.yml` after the merge of T-528. A
host that holds: write its run into the sources of its facts. litterbox
with a refusal: read its text, change the form (a field, a header), and
run the step again; when no form works from a runner, leave litterbox
out of the rank and set `on-by-default` false, with a note that says
why. Tell podssh the tag that holds the forms (the answer to
PodUtils/podssh#230), and that its road must read `on-by-default` and
`fetch-link-prefix`.

## Prove

```sh
cargo test -p pod-services --all-features
cargo test -p pod-services-watch --all-features
```

and the log of the live step, with `file hosts: 2 ran, 0 failed` (litterbox is not on by default, C285).

## Start condition

The merge of T-528 on `main`, and a run of `live.yml` (on a Thursday, or
by hand with the input `relay` `none`).

## Done

- Part, 2026-11-13: `live.yml` run 43448958418 at `6b183f6`: tmpfiles.org holds by the signed link of its page (1.5 s), temp.sh holds, litterbox answers HTTP 412 "Invalid uploader" with the fields of its upload form. Two other parties saw the same 412 from cloud networks. litterbox's `on-by-default` is false, with its rank kept (call C285). Open: a run of the step with `file hosts: 2 ran, 0 failed`, and the answer to PodUtils/podssh#230 with the tag.
- 2026-11-13: `live.yml` run 43451618197 at `72632b2`: "file hosts: 2 ran, 0 failed" (tmpfiles.org 1109 ms, temp.sh 763 ms; litterbox skipped). `v0.40.0` at `1335e9a` holds the forms; PodUtils/podssh#230 has the answer with the tag.

# T-539: `pod-term`: a line discipline that follows a termios state, for the tty of `podssh serve` with no /dev/ptmx (PodUtils/podssh#232)

**Source:** PodUtils/podssh#232 (COORD-055 of podssh; PodUtils/podssh@T-776, PodUtils/podssh@T-111).
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`podssh serve` gives a child a tty in user space where no pty opens: a seccomp filter sends the tty `ioctl`s of the child to serve, which answers them from one termios state. `pod-term` has two modes: the echo discipline with the fixed rules of podvm's server (its own prompt and history), and the passthrough. Neither follows a termios that the child sets with `TCSETS*`.

## Premise

- Read: PodUtils/podssh#232; podssh's research of the serve tty (its recommendation and the design of its T-111).
- Read: `crates/pod-term/src/lib.rs` (the two modes and `session::Facts`).
- Not read yet: the probe of podssh that answered the calls.

## Approach

A third mode in `pod-term`, beside `echo` and `passthrough`, that holds a termios state (`c_iflag`, `c_oflag`, `c_lflag`, `c_cc`, the window size) and applies it:

- `ICANON` with `ECHO`, `ECHOE`, `ECHOK`, `ECHOCTL`, `ECHONL` and the characters `VERASE`, `VKILL`, `VWERASE`, `VEOF`, `VLNEXT`, `VREPRINT`; no prompt and no history.
- `ISIG` with `VINTR`, `VQUIT`, `VSUSP`: an event for the caller (SIGINT, SIGQUIT, SIGTSTP to the foreground group); the input flushed unless `NOFLSH`; `^C` echoed with `ECHOCTL`.
- `ICRNL`, `INLCR`, `IGNCR` on input; `OPOST` with `ONLCR` on output.
- With `ICANON` off: each byte straight through; `VMIN` and `VTIME` stay data for the caller.
- A change of the state at any time (`TCSETS`, `TCSETSW`, `TCSETSF`, the flush of `TCSETSF`), and the window size with an event for SIGWINCH.

The tests pin each flag against the rules of the Linux line discipline (`n_tty`), and a plant for each group of flags. Answer PodUtils/podssh#232 with the entry and the tag.

## Prove

```sh
cargo test -p pod-term --all-features
```

## Done

2026-11-13, commit a94ac0d. `pod_term::termios`, the third mode of
`pod-term`: `Tty` follows a `Termios` (`iflag`, `oflag`, `cflag`,
`lflag`, `cc`, with the Linux values in `termios::flags`) and the window
size. `Tty::input` gives `Event::ToChild` (one line for each read in the
canonical mode; an empty line is `VEOF` on an empty line),
`Event::ToUser` (the echo, after `OPOST`), `Event::Signal` (SIGINT,
SIGQUIT, SIGTSTP, with the flush unless `NOFLSH`), and
`Event::StopOutput`, `Event::StartOutput` (`IXON`, `IXANY`).
`Tty::output` applies `OPOST`, `ONLCR`, `OCRNL`, `ONOCR`, `ONLRET` to the
child's output. `Tty::set` takes `When::Now`, `When::Drain` and
`When::Flush` (`TCSETS`, `TCSETSW`, `TCSETSF`); `Tty::resize` gives
SIGWINCH when the size changes. The rules are those of Linux `n_tty`;
the calls C287 (what is applied and what is kept as data), C288 (the
control bytes are ASCII) and C289 (a discipline of its own, not a
`session::Mode`).

The expected bytes of the tests were compared with a Linux 6.18 pty
(`pty.openpty` and `termios` of Python on this host): each case agrees.
The kernel drops the echo that is not yet written at a signal with a
flush; the discipline gives the echo before the `Signal` event, and the
caller drops what it holds.

`cargo test -p pod-term --all-features`: 231 passed (55 new:
`tests/termios.rs` 25, `tests/termios_modes.rs` 30). Five plants of
the group `term`, each caught by hand (`git apply`, the test fails with
the text of `EXPECT`, `git apply -R`): `term-termios-canon` (`VEOF` adds
its byte), `term-termios-echo` (DEL echoes as `^` and DEL),
`term-termios-signals` (`NOFLSH` not read), `term-termios-input`
(`IGNCR` not read), `term-termios-output` (`ONLCR` gives a bare `\n`).
`sh scripts/plant-each.sh --apply`: 0 stale.

The answer to PodUtils/podssh#232 with the tag is the parent session's.

# T-540: `pod-term`: a test of `termios::Tty` against a pty of the kernel, where one opens

**Source:** T-539 (a finding of its work).
**Category:** chore
**Milestone:** M3
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The tests of `termios::Tty` pin the bytes of the line discipline of Linux (`n_tty`). The expected bytes were read from a kernel pty once, by hand. No test compares `Tty` with the kernel, so a later change of either can drift with no failure.

## Premise

- Read: `crates/pod-term/tests/termios.rs` and `tests/termios_modes.rs`; calls C287 to C289.
- Measured: on a host where `/dev/ptmx` opens, a pty with each state and input gives the echo and the reads that the tests pin.

## Approach

A test, where `/dev/ptmx` opens (else it skips with the reason, as `need_loopback!` does): for each case of a table (the state, the input), give the state and the input to a kernel pty (`openpty`, `tcsetattr`, a write to the master, a read of the slave and of the master) and to `Tty`, and compare the bytes to the child and the echo. The table takes the cases of the two test files. The pty code goes in `pod-testkit` or in the test, behind `cfg(target_os = "linux")`.

## Prove

```sh
cargo test -p pod-term --all-features
```

## Correction

2026-11-15: `nightly.yml` run 43699451813 at `98017c3`: on ppc64le 67 steps of the 53 cases differ. The test gave the numbers of `asm-generic` to a powerpc kernel, whose flags and indexes of `c_cc` have other numbers. T-683 has the fix of the test.

## Done

2026-11-14, commit f9f7339. `crates/pod-term/tests/termios_kernel.rs`
(Linux; `libc` as a dev-dependency of Linux; call C361): 53 cases of
`tests/termios.rs` and `tests/termios_modes.rs` given to `Tty` and to a
new pty of the kernel for each case (`posix_openpt`, `tcsetattr` with
`TCSANOW`, `TCSADRAIN` or `TCSAFLUSH`). After each step (input from the
user, a new state, output of the child) the reads of the slave (one line
each in the canonical mode) and of the master (the echo and the output)
equal the bytes of `Tty`. Left out: the flow control, the signals
themselves (their echo and flush are compared), the window size, the
values that are data only. A host where `/dev/ptmx` does not open skips
the test with the reason. Each case agrees with the kernel of this host
(Linux 6.18.44), in 2.3 s. `cargo test -p pod-term --all-features`: 232
passed. The plant `term-termios-kernel-onlcr` (`ONLCR` gives a bare
newline) makes 30 of the 53 cases differ, each named with its step
(checked by hand). `cargo clippy -p pod-term --all-targets --all-features
-- -D warnings` and its `cargo doc` with `-D warnings`: clean.

# T-556: `pod-services`: serv00's public Piping Server as the third of the kind `piping` (PodUtils/podssh#238)

**Source:** PodUtils/podssh#238 (COORD-061 of podssh; PodUtils/podssh@T-575, its ruling Q78).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh's road of Piping Server tries each service of the kind `piping` in the order of the ranks. The catalog has two: ppng.io and piping.onrender.com. podssh asks for a third as a last fallback: a public Piping Server on serv00.

## Premise

- Read: PodUtils/podssh#238; crates/pod-services/services/onrender-piping.toml.
- Measured: `https://p.kokoro.serv00.net/version` answered 1.12.9 from a cloud session of podcrates on 2026-11-14.
- Not read: the terms of serv00 (its pages of terms answered 404 here); the note cites podssh's reading.

## Approach

`serv00-piping.toml` in the style of `onrender-piping.toml`: rank 2, the endpoint `server`, `streams-request-body = false` from podssh's measure, a note on the terms, a watch of `/version`.

## Prove

```sh
cargo test -p pod-services
cargo run -q -p pod-services-watch -- --service serv00-piping
```

## Done

2026-11-14. `crates/pod-services/services/serv00-piping.toml`; the test `the_piping_servers_come_in_their_order` names the three servers; the README lists it. The watch holds: `/version` answered 200.

# T-552: `pod-services`: the services `srv-us` and `tunnl-gg` of the kind `ssh-tunnel` (PodUtils/podssh#236)

**Source:** PodUtils/podssh#236 (COORD-059 of podssh; PodUtils/podssh@T-566, PodUtils/podssh@T-567)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh's tunnel of HTTP made by `ssh -R` has a word for srv.us and one for
tunnl.gg (the operator's ruling Q78 of podssh: last fallbacks). Each word
reads its server and its facts from the catalog, as `localhost-run` does,
and has no server until the catalog names one. The ask:

1. `srv-us` (kind `ssh-tunnel`): srv.us, whose HTTPS name a client derives
   from the node's key: SHA-256 of the key's wire form, a zero byte and the
   forward's port in decimal; its first 16 bytes in base32, lower case.
   The endpoint is `ssh` at `srv.us:22`, with the facts `user = "nomatch"`,
   `remote-port = 1`, `tunnel-zone = "srv.us"` and `url-match`. No
   `host-key-sha256`: srv.us publishes none.
2. `tunnl-gg` (kind `ssh-tunnel`): tunnl.gg, a random name for each
   connection, given on the first line of the command `output=json`. The
   endpoint is `ssh` at `proxy.tunnl.gg:22`, with the facts
   `host-key-sha256 = "SHA256:5uQ6VobmUpY4wyMmm5jnAwFtt3aX06WYDDM4ER+2WUw"`
   (its README), `tunnel-zone = "tunnl.gg"`, `keepalive-seconds = 30`,
   `free-tunnel-minutes = 1440` and `url-match`. Cloudflare files
   `tunnl.gg` as "Anonymizer"; a note may say so.

The TOML of each, with each fact's source, is in podssh's TODO/mesh.md at
`cfb01c0` (the `## Correction` of PodUtils/podssh@T-566 and of
PodUtils/podssh@T-567). podssh asks
whether the watch `forward-url` asks a command: it asks a shell, whose
banner for tunnl.gg is drawn for a terminal.

## Premise

- Read on 2026-11-14 through web.pkgforge.dev: podssh's TODO/mesh.md at
  `cfb01c0`; xmit-dev/srv.us:README.md and xmit-dev/srv.us:backend/main.go
  at `c153c354`; klipitkas/tunnl.gg:README.md, pkg/server/ssh.go,
  pkg/server/auth.go, pkg/server/http.go, pkg/config/config.go and
  pkg/subdomain/subdomain.go at `ea47661c`. Each fact of the ask holds
  there.
- Read: srv.us's `msgs` channel has no buffer, and its reader waits for a
  session; the main loop writes the line of a forward to `msgs` before it
  answers the forward. A client that waits for the answer before it opens
  a session waits for ever. A session with no forward after 1 s closes.
  `pod-services-watch`'s `forward-url` asks the forward first and waits.
- Read: tunnl.gg's shell gets a banner with colour escapes around the URL;
  `output=json` gets one JSON line with no space after the URL. The reader
  `forward::Banner` ends a word at a space or a control byte only, so the
  URL of the JSON line ran on to the end of the line.
- Measured on 2026-11-14 from this sandbox: IANA's RDAP bootstrap
  (publication 2026-10-28) has no server for `.us` and `.gg`;
  `https://rdap.org/domain/srv.us` and `.../tunnl.gg` answer 404;
  `https://srv.us/` and `https://tunnl.gg/` verify. Not measured: SSH to
  either server (the egress of the sandbox has no port 22).
- The facts `user`, `remote-port`, `url-match`, `keepalive-seconds` and
  `free-tunnel-minutes` are facts of a forward relay already
  (`crates/pod-services/README.md`, "SSH forward relays").

## Approach

1. Two files, `services/srv-us.toml` and `services/tunnl-gg.toml`, in the
   style of `localhost-run.toml`, each fact with the URL of its source at
   the pinned commit and the date of the read.
2. Two new facts of a forward relay (C298): `command` (tunnl.gg's
   `output=json`) and `session-first` (srv.us), with
   `Relay::command` and `Relay::session_first`. The watch `forward-url`
   opens the session first where the fact holds, and asks the command in
   place of a shell where the fact is there.
3. `forward::Banner` ends a URL at a byte that RFC 3986 keeps out of a
   URL.
4. Watches: `ssh-banner`, `forward-url` (port 1 for srv.us), `github-file`,
   `ssh-host-key` (tunnl.gg), and `tls-name` of an endpoint `site` in
   place of `rdap` (C299).

## Prove

```sh
cargo test -p pod-services --all-features
cargo test -p pod-services-watch --all-features
sh scripts/plant-each.sh services-t552-url-past-quote services-t552-forward-before-session services-t552-shell-not-command
```

## Done

2026-11-14, commit af592b6. `services/srv-us.toml` and
`services/tunnl-gg.toml`, each fact with its source at the pinned commit
of the service's repository (`xmit-dev/srv.us` at `c153c354`,
`klipitkas/tunnl.gg` at `ea47661c`), read on 2026-11-14. Each fact of the
ask held in its source. New facts of a forward relay (C298): `command`
(`output=json` for tunnl.gg) and `session-first` (true for srv.us), read
by `Relay::command` and `Relay::session_first`; the watch `forward-url`
opens the session first where the fact holds and asks the command in
place of a shell. `forward::Banner` ends a URL at a byte that RFC 3986
keeps out of a URL. Watches: `ssh-banner`, `forward-url` (port 1 for
srv.us), `github-file`, `ssh-host-key` (tunnl.gg), `tls-name` of the
endpoint `site` in place of `rdap` (C299). The note of the filter list
of tunnl.gg is in the comment of its file.

`cargo test -p pod-services --all-features` and
`cargo test -p pod-services-watch --all-features`: 170 passed, none
failed (new: `the_tunnels_of_srv_us_and_tunnl_gg`; the samples of srv.us
and tunnl.gg in `tests/forward.rs`;
`forward_url_opens_the_session_first_where_the_relay_says_so` and
`forward_url_asks_the_command_of_the_relay`). Plants, each caught by
hand: `services-t552-url-past-quote`,
`services-t552-forward-before-session`,
`services-t552-shell-not-command`; `services-forward-url-skips-dropped`
was remade on the new code and caught. Not run: the live watch of each
service (SSH needs the egress of `services.yml`); podssh's live run of
`last-roads-live.yml` checks srv.us's derived name.

# T-575: `pod-services`: the README names the scheme `tcp` of an endpoint (PodUtils/podnet#550)

**Source:** PodUtils/podnet#550 (COORD-077 of podnet, note 2).
**Category:** docs
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The rule of the key `scheme` in the README of `pod-services` lists `https`, `wss`, `wisp+wss`, `ssh`, `ssh+tls`, `stun`, `udp`, `tls` and `quic`, but 8 endpoints of the service files have the scheme `tcp` (for example `magic-wormhole-transit`, `bore`, `tox-tcp-relay`). `Endpoint::url` gives them as `tcp://HOST:PORT`. podnet's parser of a transit relay refused that form and dropped the relay with no word, until podnet's fix (df08245).

## Premise

- Read: PodUtils/podnet#550; `crates/pod-services/README.md`; `grep -h '^scheme = ' crates/pod-services/services/*.toml | sort | uniq -c`.

## Approach

Add `tcp` (a TCP connection with no TLS) to the rule of `scheme`, and say that `url` gives `tcp://HOST:PORT` for it, so that a consumer's parser takes that form.

## Prove

```sh
grep -h '^scheme = ' crates/pod-services/services/*.toml | sort -u
```

Each scheme that the command prints is in the rule of `scheme` of the README.

## Done

2026-11-14. The rule of `scheme` in `crates/pod-services/README.md` lists `tcp` with the form that `Endpoint::url` gives (`tcp://HOST:PORT`). The service files use the schemes `https`, `quic`, `ssh`, `ssh+tls`, `stun`, `tcp`, `tls`, `udp`, `wisp+wss` and `wss`; each is in the rule.

# T-611: `pod-services`: the host `software-download.microsoft.com` of the Windows evaluation media (PodUtils/podvm#361)

**Source:** PodUtils/podvm#361 (COORD-110 of podvm; PodUtils/podvm@T-1679, PodUtils/podvm@T-1861).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm fetches the ISO of `windows:2019` from `software-download.microsoft.com` with a pinned sha256. `pod-services` does not list the host, so podvm's test `each_host_that_podvm_names_is_in_pod_services` keeps it in its list of waits.

## Premise

- Read: PodUtils/podvm#361; `crates/pod-services/services/` (the form of a service file) and its README.

## Approach

Add a service file for the host with the role "Windows evaluation media" (scheme `https`, port 443), as the other download hosts are listed. A test of the list passes; the watch of the service, if the kind has one.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

2026-11-14, commit fc371d9. The service `microsoft-windows-eval` (kind
`guest-image`, about "Windows evaluation media") lists
`software-download.microsoft.com` with the endpoint `server-2019` (the
URL of podvm's `windows:2019`) and podvm's pins `server-2019-sha256` and
`server-2019-bytes` (a HEAD answered the same length). Its watch
`http-sha256` reads the primary volume descriptor (sector 16, 2048
bytes, measured) by a range and compares the length (C472). `cargo test
-p pod-services --all-features`: 99 tests passed, with
`the_windows_evaluation_media_hold_the_pin_of_podvm` and the new id in
`each_sum_of_a_guest_image_is_a_sha256` (`tests/podvm.rs`, 11). `cargo
test -p pod-services-watch --all-features`: 75 passed, 1 ignored (the
arguments of each watch). Plant `services-windows-eval-pin-moved` (group
`services`), caught by hand with its EXPECT.

# T-631: `pod-turn`: the check of a MESSAGE-INTEGRITY-SHA256 answer against a server of another party

**Source:** T-403 (a finding of its work).
**Category:** chore
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

T-403 proves the request side of the SHA-256 credentials against libjuice 1.7.4. libjuice signs its answers with MESSAGE-INTEGRITY and the MD5 key only, also after a SHA-256 request, and RFC 8489, 9.2.4 asks for MESSAGE-INTEGRITY-SHA256 there (call C576). So the check of a SHA-256-signed answer by the client has proof against the mock of the crate and the vector of RFC 8489 B.1 only. xturn (Elixir) signs with SHA-256 by its own tests, but has no release or image.

## Premise

- Read: the Done section of T-403 and call C576; `scripts/ci/turn-tests.sh`; `crates/pod-turn/tests/juice.rs`.
- Not measured: the answers of xturn at commit `28662bedbf1acfe25d374c49fbf31daa6ef015fe`.

## Approach

Run xturn at that commit in CI: a pinned `erlef/setup-beam` (Erlang and Elixir of its `mix.exs`), `mix deps.get` from its `mix.lock`, then the server on the loopback, from `scripts/ci/turn-tests.sh`. A test of a full allocation with SHA-256 credentials against it, where the client checks MESSAGE-INTEGRITY-SHA256 of each answer, and a plant that skips the check. When xturn signs no answer with SHA-256 in practice, record it in the Done section and in a call.

## Prove

```sh
sh scripts/ci/turn-tests.sh
```

## Done

2026-11-14, commit `392e82d` (the script, the test, the patch of
xsockets, the plants, the steps of `ci.yml` and `plants.yml`, the README
of `pod-turn` and calls C587, C588) and the commit that closes this
entry. xturn is at github.com/Lazarus404/xturn (not xirsys/xturn, which
does not hold the commit). It runs on Linux only with a patch: xsockets
1.0.0 opens each relay socket with the option `recverr`, which no
`gen_udp` of Erlang/OTP knows, so each Allocate fails with badarg
(measured; call C588). With the patch, xturn signs each answer to a
signed request with MESSAGE-INTEGRITY-SHA256 alone, with the SHA-256 key
(measured; call C587). `scripts/ci/turn-tests.sh` builds xturn at the
commit with the Erlang/OTP 29.0.5 and the Elixir 1.20.3 of its
`.tool-versions` (`erlef/setup-beam` v1.24.1 in CI; the builds of
builds.hex.pm here) and the packages of its `mix.lock`, and runs it on
127.0.0.1:3508. `tests/xturn.rs`, 2 tests: a full allocation with
USERHASH and SHA-256 (Allocate, CreatePermission, a Send, ChannelBind,
ChannelData, Refresh, the close), each answer checked for
MESSAGE-INTEGRITY-SHA256 with the SHA-256 key and no MESSAGE-INTEGRITY;
a success of the Allocate and of a Refresh whose MESSAGE-INTEGRITY-SHA256
changed on the way, which the client refuses (`Error::Integrity`,
`Mismatch`). `sh scripts/ci/turn-tests.sh` passed in 43 s with
`POD_TURN_TEST_COTURN_BIN` (coturn 4.6.1 of Ubuntu), libjuice 1.7.4 and
xturn: the 4 lines of `tests/xturn.rs` and each line of before. `cargo
test -p pod-turn --all-features`: no failure. Plants, each caught by
hand: `turn-xturn-sha256-unchecked` (the client does not check
MESSAGE-INTEGRITY-SHA256: the test of the changed answer fails),
`turn-xturn-skip-fails`. `sh scripts/plant-each.sh --apply`: 0 stale.

# T-757: `pod-term`: the tmux oracle of the calibration test fails at random with "server exited unexpectedly"

**Source:** the check before a push of T-751 (a finding of its work).
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`the_model_and_tmux_show_the_same_screens` of `crates/pod-term/tests/calibration.rs`
failed once in five runs of `cargo test --workspace`: `tmux ["new-session", ... "c32" ...]: server exited unexpectedly`.
Each case makes a session and kills it after the look. tmux ends a server
with no session, so the next `new-session` can meet the server of the last
case in its exit.

## Premise

- Read: the oracle `Tmux` of the test (`show`, `kill-session` after each
  case, `kill-server` at its drop).
- Measured: the failure in one full run of the workspace here; three runs
  of the test alone passed.
- Not measured: the rate of the failure on a runner of CI.

## Approach

The oracle starts the server with one idle session (`keep`) for its life,
so the server never has no session between two cases. The drop kills the
server, as before.

## Prove

```sh
cargo test -p pod-term --all-features --test calibration
```

## Done

2026-11-16. `Tmux::keep` makes the session `keep` (`exec sleep 600`) before
the first case; the screen test calls it. The test of the scratch directory
(a program that does not exist) starts no server. Here: `cargo test -p
pod-term --all-features --test calibration` passed five times in a row
(3 tests each), and no tmux server stays after the runs.

# T-822: `pod-identity`: a threshold CA of the grants, an authorization of enrollment, a refresh of the shares (PK-1 to PK-7 of the ingest study)

**Source:** the ingest study of 2026-11-16 (an archive of the owner), PK-1 to PK-7.
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** L
**Status:** open

## Problem

One key signs each grant certificate (`pod-relay/src/grant/cert.rs`); an enrollment proves the possession of a key with no object that authorizes it; shares, where they exist, never change.

## Premise

- Read: PK-1 to PK-7 of the ingest study (FROST over Ed25519, a pool of commitments, a vault of nonces taken once in a boot epoch, a quorum with a check of each share).
- Not read: a consumer that asks for a threshold CA.

## Approach

Wait for a consumer's ask. Then: the authorization of enrollment (a nonce of 300 s, a signature, a bootstrap token or a renewal certificate) first; the threshold CA as one unit (PK-1 to PK-4); the refresh by an operator's command.

## Prove

```sh
cargo test -p pod-identity --all-features
```

# T-823: Routing: tokens in a proxy credential, sticky selection by HRW with tiers, a chain length, a quota that reserves before a write (RT-1 to RT-5 of the ingest study)

**Source:** the ingest study of 2026-11-16 (an archive of the owner), RT-1 to RT-5.
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** partial

## Problem

Each pick of a route is random again; there is no tier; the user name of a proxy credential is a flag; `Metered` of `pod-core` signals and does not reserve.

## Premise

- Read: RT-1 to RT-5 of the ingest study; its measurement of sticky selection (HRW with BLAKE2b moves 1/(n+1) of the keys at an add, modulo 0.8 to 0.95, HRW with FNV 0.5 at n=4).
- Read: the code of selection is mostly podnet's.

## Approach

Weighted HRW with BLAKE2b or SipHash (never FNV) and a field of priority, as a function of `pod-core` that podnet and the choice of a relay host can take; the reserve, commit and refund of a quota in `pod-core`; the grammar of tokens with podnet by a COORD issue.

## Prove

```sh
cargo test -p pod-core --all-features
```

## Correction

2026-11-17, part 1 (sticky selection, RT-2): `crates/pod-core/src/pick.rs`. `pick::rank(key, candidates)` and `pick::first` give the order of `Candidate { id, weight, tier }` for a key: each tier from the lowest, and in it the weighted score of HRW, `-weight / ln(u)` with `u` from SipHash-2-4 (fixed keys) of the key and the id; a weight that is not more than zero, or not finite, comes last. `pick::siphash24` holds the five vectors of the paper of SipHash. Tests: 5 in `src/pick_tests.rs` (the vectors; one order for one key; a fifth candidate takes 17 to 23 % of 10,000 keys, and no key moves between the four; a weight of 3 against 1 takes 72 to 78 %; the tiers and a bad weight). The plant `core-pick-without-weight` is caught.

2026-11-17, part 2 (a quota that reserves, RT-5), f3b3e3d: `crates/pod-core/src/quota.rs`. `Quota::new(bytes)` is shared by its clones; `reserve(n)` takes all of `n` or nothing, `reserve_up_to(n)` takes as many as are left, in one atomic exchange, before the write. `Reservation::commit(used)` keeps at most the bytes held and gives the rest back; a drop with no commit gives all back. Tests: 4 in `src/quota_tests.rs` (the bytes in flight count; a dropped reservation costs nothing; a commit past the reservation keeps the reservation; 8 threads of 5,000 writes never take more than the budget, and the committed bytes and the bytes left make the budget). The plant `core-quota-counts-after-the-write` is caught. No caller yet: `Metered` counts after the write, and the byte budget of a relay session can take a `Quota` when a consumer shares one budget across writers.

Open: a caller (the choice of a relay host of `pod-relay`, and podnet's selection, by a COORD issue); the grammar of tokens in a proxy credential, with podnet (RT-1); the length of a chain.

# T-825: `pod-proxy`: a plan of the dial by address family, with the families of both ends and a timeout for each attempt

**Source:** the dig study of 2026-11-16 (an archive of the owner), report 07.
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** partial

## Problem

`race.rs` takes the first connection that opens, so a fast IPv4 path wins over a slower IPv6 path that works; there is no intersection of the families of both ends and no timeout for each attempt.

## Premise

- Read: report 07 of the dig study (a cached probe of the local families, an address set tagged by family, an IPv6 preference that waits rather than races, IPv4-mapped IPv6 as IPv4); `crates/pod-proxy/src/race.rs`.
- Not measured: a dual-stack host.

## Approach

Behind a setting: the intersection, the hold for IPv6 with a timeout for each attempt, the mapped addresses as IPv4. Measure on a dual-stack host before it is the default.

## Prove

```sh
cargo test -p pod-proxy --all-features --lib family
cargo test -p pod-proxy --all-features --test dial_race
```

## Done

2026-11-17, part 1 (the code, behind a setting). `crates/pod-proxy/src/family.rs`: `Settings::families` (`Option<FamilyPlan>`, `None` by `Settings::new`, so the race of RFC 8305 stays the default). `Local::probe` connects a UDP socket of each family to a documentation address (nothing is sent) and counts only a success; `Local::cached` keeps it for 300 s. `plan` takes each address once with a mapped IPv6 address as IPv4, puts IPv6 first and keeps the peer's order in each family, drops a family that the host lacks while another meets, reads no probe as both, and falls open (each address) when no family meets. `race_held` starts the attempts of the plan `attempt_delay` apart, or at once after a failure; each has its own timeout (`ATTEMPT_TIMEOUT`, 10 s); a success returns when no more preferred attempt runs, else it is held and no new attempt starts; at the source wait or the deadline a held success returns. Tests: 9 in `src/family_tests.rs` (the plan, the mapped address, the fall open; with paused time, a slower IPv6 success wins over a faster IPv4 one, a held IPv4 wins after an IPv6 failure and after the timeout of the attempt, a failure starts the next at once, each failure is named) and `the_plan_by_family_dials_a_mapped_address_as_ipv4` in `tests/dial_race.rs` through `Dialer`. The plant `proxy-family-no-hold` (the hold removed) is caught by `a_fast_ipv4_success_waits_for_a_slower_ipv6_that_works`. podssh builds its settings with `Settings::new`, so the new field breaks no literal.

Part 2, open: measure the plan on a dual-stack host (a lab of `pod-lab` with IPv6, or a runner) against the race, then make it the default. A cap of the hold (a count or a time) comes with the measurement.

# T-826: `pod-identity`: a rotation of the identity key with two slots and a retire step

**Source:** the dig study of 2026-11-16 (an archive of the owner), report 08.
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** partial

## Problem

An identity key cannot change without a break of each pin of it.

## Premise

- Read: report 08 of the dig study (two slots on disk, a three-state local policy); T-192 (the durable write).

## Approach

Two slots, the next key published beside the current one, then a retire step; on the durable write of T-192.

## Prove

```sh
cargo test -p pod-identity --all-features
```

## Done

2026-11-17, part 1 (the slots on disk). `crates/pod-identity/src/rotate.rs`: the previous key is the file of the key with `.previous` after its name (`previous_path`). `rotate_at(path)` reads the current key (a rotation makes no first key), refuses when a previous key is there ("retire the previous key first", the current file unchanged), keeps the old key in the previous slot with `create_private` (a new file only, so of two rotations at once one is refused), then writes a new key with `pod_core::files::replace_private` (T-192) and gives `Rotated { previous, current, unconfirmed }`. `previous_at`, `slots_at` (`Single`, `Overlapping`), and `retire_at` (removes the previous slot and syncs the directory; `false` when there was none). `rotate`, `previous` and `retire` take a `Place` in the `Places` of the app; a key of the old name rotates in its own file (`file::kept_path_in`, which `existing_in` now uses). Tests: 6 in `src/rotate_tests.rs` (both keys kept and read by a new run, a second rotation refused with the current file byte for byte, a rotation again after a retire, a retire once then no change, no key and an ephemeral key refused with nothing made, both slots mode 0600, a key of the old name). The plant `identity-rotate-twice` (the two refusals removed) is caught.

Part 2, open: the overlap at the handshake. A node that holds two keys proves the old one to a peer that pins only it (a second listener or a second certificate of `pod-tls`), and a test that such a peer connects during the overlap and fails after the retire. Its form waits for a consumer that rotates a key (podssh's node, podnet's identity), by a COORD issue at the release.

# T-828: `pod-services`: the DIG relay, its measured limits and its framing, or a call that names it unfit

**Source:** the dig study of 2026-11-16 (an archive of the owner), `poc/`.
**Category:** research
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The dig study measured the DIG relay 0.20.4 on the loopback: 1 MiB/s and 256 frames each second for each connection by default, a cap of 1 GiB in a lifetime, messages of 256 KiB, about 3.6 bytes on the wire for each byte of payload (a JSON array of decimal bytes), and a cut of a 16 MiB run after 89 ms. The record has nothing on it.

## Premise

- Read: `poc/` of the dig study; T-376 (relays as candidates with their measured limits).
- Not measured: the hosted `relay.dig.net`.

## Approach

A service file with no rank and its facts, marked unfit for a bulk stream, or a call in `docs/decisions.md`.

## Prove

```sh
cargo todo check
```

## Done

2026-11-17. The call C774 in `docs/decisions.md`: no service file and no rank for the DIG relay, unfit for a bulk stream, with the measured limits of the study (1 MiB/s, 256 frames each second and 1 GiB in a lifetime for each connection; a cut of a 16 MiB copy after 89 ms; messages of 256 KiB; about 3.6 bytes on the wire for each byte; 7.5 to 8.0 MiB/s with the caps off) and the condition to open it again (published caps above the budget of a session, and a binary frame). The Prove is the record: no code changed.

# T-839: `pod-services`: localhost.run's remote forward takes port 80, not 0 (PodUtils/podnet#607)

**Source:** PodUtils/podnet#607 (COORD-100 of podnet; its live run 44005215136).
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`localhost-run.toml` has no fact `remote-port`, so `Relay::remote_port()` gives none and podnet asks for a remote forward of port 0. localhost.run refused each such forward for 60 s in podnet's live run.

## Premise

- Read: PodUtils/podnet#607; `https://localhost.run/docs/cli` and `/docs/faq` (`ssh -R 80:localhost:8080 localhost.run`); `sandhole.toml` (the same fact).

## Approach

The fact `remote-port` = 80 with the source of the CLI document.

## Prove

```sh
cargo test -p pod-services --all-features --test forward
```

## Done

2026-11-17. The fact `remote-port` = 80 in `crates/pod-services/services/localhost-run.toml`, with its source (the CLI document, read again today: `ssh -R 80:localhost:8080 localhost.run`). `the_remote_port_is_the_relay_s_fact` of `tests/forward.rs` holds it. The plant `services-localhost-run-port-zero` (the fact renamed) is caught. podnet takes it with `v0.67.0`; no code change in podnet.

# T-840: `pod-tls`: webpki-roots 1.0.12 and its date (PodUtils/podssh#297)

**Source:** PodUtils/podssh#297 (COORD-101 of podssh, PodUtils/podssh@T-802; Dependabot's PodUtils/podssh#292).
**Category:** chore
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod_tls::trust::ROOTS_VERSION` is `1.0.11` and `ROOTS_PUBLISHED` `2026-10-23`. podssh's test holds its lock to that constant, so podssh cannot take webpki-roots 1.0.12 until a tag of `pod-tls` names it.

## Premise

- Read: PodUtils/podssh#297; `crates/pod-tls/src/trust.rs`; `crates/pod-tls/tests/roots_version.rs` (the lock and the constant agree); crates.io: webpki-roots 1.0.12 published 2026-11-10.

## Approach

The lock of the workspace and of `fuzz/` on 1.0.12, and the two constants.

## Prove

```sh
cargo test -p pod-tls --all-features --test roots_version
```

## Done

2026-11-17. `Cargo.lock` and `fuzz/Cargo.lock` take webpki-roots 1.0.12; `ROOTS_VERSION` is `1.0.12` and `ROOTS_PUBLISHED` `2026-11-10` (the date of crates.io). The tests `roots` and `roots_version` of `pod-tls` pass. The next tag carries it; podssh then takes 1.0.12 with no hold.

# T-841: `pod-tls`: rsa 0.10, so that a consumer has one version of rsa (PodUtils/podssh#297)

**Source:** PodUtils/podssh#297 (COORD-101 of podssh, item 2).
**Category:** chore
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod-tls` (feature `rsa`) takes `rsa` 0.9.10. russh 0.65.2 and ssh-key take rsa 0.10, so podssh's tree holds two versions of rsa.

## Premise

- Read: PodUtils/podssh#297; `Cargo.toml` (`rsa` 0.9 and `sha2-rsa`, sha2 0.10, of the workspace); the users of `rsa` in `crates/pod-tls/src`.
- Not read: the changes of rsa 0.10 (its new `signature` and `digest` versions, so sha2 0.11 with it).

## Approach

Move the workspace to rsa 0.10 with the sha2 that it takes; adapt the signing and the verification of the feature `rsa` of `pod-tls`; the tests of the feature and `cargo deny` pass; podssh's tree has one rsa (the adoption trial of podssh).

## Prove

```sh
cargo test -p pod-tls --all-features
```

## Done

2026-11-17. The workspace takes `rsa` 0.10.0 (features `std`, `encoding`, `pkcs1v15`; crates.io 2026-11-08) with sha2 0.11, the one of the rest of the provider, so the second copy `sha2-rsa` (sha2 0.10) is gone. `crates/pod-tls/src/crypto/rsa_sig.rs`: `PublicKey` (the new name), `Pss::<D>::new()` (the hash is a type of the padding; its salt is the length of the hash, as TLS asks), `bit_width` for the bound of 2048 bits. The tests of `pod-tls` (175, the RSA vectors and the TLS 1.2 tests among them) and of the crates that take the feature `rsa` (`pod-lab`, `pod-services-watch`, `pod-acme`: 180) pass; the clippy of the workspace and `cargo deny` pass. The lock still holds rsa 0.9.10 through arti (`ssh-key-fork-arti`, which `pod-tor` takes): podssh, which takes `pod-tor`, keeps that copy until arti moves.

# T-852: The ignores of the unmaintained chrono and humantime (RUSTSEC-2026-0543, RUSTSEC-2026-0542)

**Source:** the deny run 44063162666 (2026-11-17); call C776.
**Category:** chore
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

chrono and humantime have no maintainer (RUSTSEC-2026-0543, RUSTSEC-2026-0542). chrono comes only through iroh (`tokio-rustls-acme` of `iroh-relay`, `wmi` of `netwatch`), humantime only through arti. `deny.toml` ignores both, so a fault that comes later in either crate has no fix.

## Premise

- Read: the two advisories (the announcement is chronotope/chrono#1768); `cargo tree -i chrono` and `cargo tree -i humantime`.

## Approach

At each release of iroh and of arti, look at `cargo tree -i chrono` and `cargo tree -i humantime`; remove each ignore when no crate brings it; where no plan removes a crate, keep the ignore and read the next release.

## Prove

```sh
cargo deny --locked check advisories
```

# T-858: `pod-tls`: `Trust::Default` does not read the CA file of the settings (PodUtils/podnet#608)

**Source:** PodUtils/podnet#608 (COORD-101 of podnet, podnet T-421).
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`Context::roots_for(&Trust::Default)` gave the default roots, with no `Settings::ca_file`; `Context::roots()` and `client_config_with` read it. So each road of `pod-ws` and `pod-relay` that passes `Trust::Default` ignored the consumer's `--ca-file` or `SSL_CERT_FILE`: behind a proxy that signs TLS with its own CA (`podlab run --way-out ws-upgrade-refused`), `podnet relay connect` failed with `UnknownIssuer`, also with `--ca-file`.

## Premise

- Read: PodUtils/podnet#608; `crates/pod-tls/src/context.rs` (`roots_for`, `config_for`); `crates/pod-tls/src/roots.rs` (`load`, `Context::roots`).

## Approach

`roots_for(&Trust::Default)` takes `Context::roots()` (the CA file alone) where the settings name one; a CA file that cannot be used is an error, not a fall back. A test with a server that the test CA signs; a plant.

## Prove

```sh
cargo test -p pod-tls --all-features --test roots
```

## Done

2026-11-17, baec52a99: `roots_for(&Trust::Default)` gives the roots of `Context::roots()` where `Settings::ca_file` is set (the CA file alone, as `load` reads it), else the default roots; `config_for(&Trust::Default)` follows, so each road of `pod-ws` and `pod-relay` trusts the CA of the consumer. An absent or unusable CA file is the error of the file. Test: `the_default_trust_takes_the_ca_file_of_the_settings` (with each provider: the roots are the file alone; a handshake with a server that the test CA signs passes through `config_for(&Trust::Default)`; with no CA file it fails with `UnknownIssuer`; an absent file is an error that names `--ca-file`). The tests of `pod-tls` pass. Plant `tls-default-trust-ignores-the-ca-file`, caught. podnet can drop its own `ws_trust()` (its T-421) after the take; podssh passes `Trust::Default` too.

# T-934: `pod-proxy`: an exec proxy runs `sh -c`, which breaks a Windows path and needs `sh` on Windows

**Source:** nightly run 44275593101, `quick_tunnel_standin_goes_through_an_exec_proxy` on both Windows jobs: python3 opened `C:\UsersRUNNER~1AppDataLocalTemp.tmp…pipe.py`.
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod_proxy::ChildIo::spawn` runs the command of an `exec:` proxy with `sh -c` (`crates/pod-proxy/src/stream.rs:134`). On Windows, Git's `sh` removes each backslash of an unquoted path, and a host with no `sh` cannot run an exec proxy at all. A user of Windows gets the fault, not only the test.

## Premise

- Read: the log; `crates/pod-proxy/src/stream.rs`. T-441 (a spawn with no shell, PodUtils/podswarm P-10) is related and waits for podswarm.

## Approach

On Windows, run the command with `cmd /C`, or split it into words with the rules of the Windows command line and spawn with no shell; keep `sh -c` on Unix. The test passes a path with backslashes.

## Prove

```sh
cargo test -p pod-proxy --all-features
cargo test -p pod-cloudflare --all-features --test quick_tunnel_standin
```

## Done

2026-11-20, partial (the proof is the next run of the Windows jobs of `nightly.yml`; call C828): `ChildIo::spawn` runs the command with `sh -c` on Unix and with `cmd.exe /D /S /C "COMMAND"` on Windows (`crates/pod-proxy/src/stream.rs`, `shell`). The line goes to `cmd.exe` as it is (`raw_arg`), so each backslash stays and no `sh` is necessary; `/D` stops the AutoRun commands of the registry. The private `ChildIo::start` takes a `std::process::Command` with the pipes and the kill on drop, for the `spawn_args` of T-441. The test `the_shell_of_a_command_keeps_each_backslash` (`crates/pod-proxy/tests/stream.rs`) runs on each system: `echo` of a Windows path through `cmd.exe`, `printf` through `sh`. The consumers: podnet passes `--proxy` and `PODNET_PROXY` to `Proxy::parse_trusted` and calls no `ChildIo` function; podssh does not use an exec proxy (read in their `main` on 2026-11-20). `cargo test -p pod-proxy -p pod-core -p pod-quic --all-features` (0 failed) and `--test quick_tunnel_standin` of `pod-cloudflare` (13 passed) on Linux; `sh scripts/agent/check-windows.sh`: no fault in `pod-proxy`. Open: the result of `quick_tunnel_standin_goes_through_an_exec_proxy` and of the new test on `windows-2025` and `windows-11-arm`.

2026-11-20, the proof: the nightly run 44696810225 at `68fbc96`, jobs `test (windows-2025)` 136155413723 and `test (windows-11-arm)` 136155413649 (both green). On each job `the_shell_of_a_command_keeps_each_backslash` (`crates/pod-proxy/tests/stream.rs`) and `quick_tunnel_standin_goes_through_an_exec_proxy` (`pod-cloudflare`) ran and passed, with no skip line.

# T-937: `pod-dns`: a test of the resolver asks the resolver of the host (nightly 44275593101)

**Source:** nightly run 44275593101, `resolver::tests::each_lookup_is_one_decision_of_the_observer` on `test (macos-15-intel)`: "system resolver: no answer in 19 s" (`crates/pod-dns/src/resolver.rs:283`).
**Category:** defect
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The test asks the system resolver for `no+name.invalid` and expects `Unavailable`; a silent resolver of the runner gives `Timeout`. The result depends on the host.

## Premise

- Read: the log; `resolver.rs`.

## Approach

Give the test a resolver of its own (a stand-in on the loopback, or a name that the code refuses before a query), so the decision of the observer is tested with no host resolver.

## Prove

```sh
cargo test -p pod-dns --all-features --lib resolver
```

## Done

2026-11-18: `each_lookup_is_one_decision_of_the_observer` (`crates/pod-dns/src/resolver.rs`) gives the system resolver a bound of 2 s and accepts `Unavailable` or `Timeout` for the lookup that the host answers: the test reads the decision of the observer (`fail`), and the class of the failure is the host's. A test with no host resolver at all would need a seam of the system resolver that the crate does not have; the decision of the observer does not depend on it. `cargo test -p pod-dns --all-features --lib resolver`: 14 passed.

# T-1034: `pod-services`: the watch `http-status` of the upload of `temp-sh` gets 429 from a runner of GitHub, not 405

**Source:** `services.yml` 44715667153 (schedule, `63fcd26`) and 44739420519 (a dispatch with `service=temp-sh`, `8a2cdd9`), the job `watch`
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The watch `http-status` of the endpoint `upload` of `crates/pod-services/services/temp-sh.toml`
sends a GET to `https://temp.sh/upload` and expects 405 (`Allow: OPTIONS, POST`). In two runs in a row
from a runner of GitHub, the host answered 429: `FAILED temp-sh http-status: https://temp.sh/upload
answered 429, not 405`. The three watches `http-text` of the front page hold in the same runs, so the
host serves; only the endpoint of the upload limits the address of the runner. A 429 says nothing of
the method of the endpoint, so the watch reports a move that it did not see, and `services.yml` is red.

## Premise

- Read: the logs of the job `watch` of both runs; `crates/pod-services/services/temp-sh.toml`; the
  wait and the one more try of a 429 of a registry in `crates/pod-services-watch/src/oci.rs`.
- Not measured: a GET of `https://temp.sh/upload` from this session and from a runner after a wait;
  the header `Retry-After` of the 429.

## Approach

A 429 (and a 503 with `Retry-After`) of an `http-status` watch is a limit of the host of the run, not a
move of the fact: one more try after the wait of `Retry-After` (bounded, as `oci.rs` does), then the
class "no answer" of call C153 (a first one is no failure; a second scheduled run in a row with the
same answer fails). Share the rule of `oci.rs` and each HTTP watch in one place. If temp.sh now answers
429 to each GET of the upload from any address, read the page again and change the watch.

## Prove

```sh
cargo test -p pod-services-watch --all-features
```

## Done

2026-11-24, the commits of this entry. `pod_core::clock::retry_after_secs` is the one reader of `Retry-After`
(seconds or a date); `pod-acme` and `pod-opentunnel` use it, so `pod-opentunnel` reads a date too.
`pod_services_watch::net::limit_wait` says that a 429, or a 503 with `Retry-After`, is a limit of the host of the
run: the wait is the one that the host asks (5 s when a 429 asks none), at most 30 s. `http::status` and
`oci::head` try once more after that wait. Two limits in a row give `Finding::no_answer` (the class of call
C153), not a failure. Tests: `pod-core` `a_retry_after_is_seconds_or_a_date`, `pod-opentunnel`
`a_retry_after_may_be_a_date`, `pod-services-watch` `limit_tests::a_429_or_a_503_with_a_wait_is_a_limit_of_the_host`
and `tests/watches/http.rs::http_status_tries_a_limit_once_more`. Clippy with `-D warnings` is clean;
`cargo test --all-features`: `pod-core` 102, `pod-acme` 26, `pod-services-watch` 10 + 71, `pod-opentunnel` 26 in the
unit tests, all passed. With the retry in `http::status` switched off, the test fails:
`FAILED l1 http-status: https://stand.test:PORT/once answered 429 ... a limit of the host of the run, not 405`
(the stand-in answers 429 once, then 405). The next scheduled `services.yml` run shows whether `temp-sh` still
answers 429 to two tries; read it.

# T-1137: `pod-proxy`: a body over the bound is refused with no status, no size, no bound and no byte of the body (PodUtils/podvm#651)

**Source:** PodUtils/podvm#651 (COORD-235 of podvm, for PodUtils/podrunner#346), ask 1
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm's report: on a hosted `ubuntu-24.04` runner with incusd 6.0.0 and a
pool of the driver `dir`, podvm gave "podvm create: incus tier: POST
/1.0/instances: the response body is larger than allowed" and exit 125.
On a full pool incusd puts the whole stderr of `tar` into the error of
the operation; the wait answers HTTP 200, `Transfer-Encoding: chunked`,
one chunk of 17 MB to 108 MB with an envelope of type `error`. The ask:
"an answer over the bound keeps what it knows. Read up to the bound (or a
head of some KiB) and give a typed error with the HTTP status and reason,
the declared size (the chunk size or `Content-Length`) or the size seen,
the bound, and the head of the body. A chunk size line with more hex
digits than usize can hold stays 'larger than any bound', but says so.
Both decoders (`http.rs` and `http/body.rs`) give the same error."

## Premise

- Read: `crates/pod-proxy/src/http.rs` (`decode_chunked`: a `String`
  error) and `crates/pod-proxy/src/http/body.rs` (`too_large`: an
  `InvalidData` error with the same words; `Body::new` refuses a
  `Content-Length` over the bound before a read).
- Read: the users of `Body::new`: `read_answer`, `exchange_keep`,
  `client::streamed`, `pod-incus` (`attach.rs`, `files/read.rs`),
  `pod-broker`, `pod-services-watch`. podvm matches the words "larger
  than allowed" in an `InvalidData` error
  (PodUtils/podvm:crates/podvm/src/incus/space.rs, `transport`).
- Not measured: a real incusd; the stand-ins of the tests answer as
  podvm's recording shows.

## Approach

One type, `pod_proxy::http::TooLarge` (`http/large.rs`): `status` and
`reason` of the answer where the reader has its head, `size`
(`BodySize`: `Length`, `Chunk { before, size }`, `PastAnyBound { digits
}`, `Seen`), `bound`, `head` (the first `KEPT_HEAD`, 8 KiB, of the body).
It is the inner error of an `InvalidData` I/O error (`TooLarge::of`); its
text starts with the old words. `Body` keeps the first bytes that it
gives, and at a refusal it copies the bytes of the declared size that
follow (it reads for them; a body to the close takes only the bytes that
it holds). `Body::of_answer` gives it the status; `read_answer`,
`exchange_keep` and the streamed client call it. A `Content-Length` over
the bound is refused at the first read, with its head. `decode_chunked`
gives the text of the same type. The copied bytes stay in the buffer:
`Body::read_on(more)` reads on after a refusal, for a reader that keeps
the start of a large answer (T-1139).

## Prove

```sh
cargo test -p pod-proxy --all-features --test too_large
cargo test -p pod-proxy --all-features --lib large
cargo test -p pod-proxy --all-features --test limits --test streamed --test http
```

## Done

2026-11-24, this commit. `pod_proxy::http::TooLarge` with `BodySize`
and `KEPT_HEAD` (`crates/pod-proxy/src/http/large.rs`, with
`chunk_size`, the one parse of a chunk size line of both decoders).
`Body` keeps the first 8 KiB that it gives; at a refusal it copies the
bytes of the declared size that follow into the head, and leaves them in
its buffer; `Body::of_answer` and `Body::read_on` are new.
`read_answer`, `exchange_keep` and the streamed client give the status.
The text: "the response body is larger than allowed (HTTP 200 OK): a chunk
of 3189164 bytes, over the bound of 65536 bytes; the body starts with
..."; a chunk size of 17 hex digits says "a chunk size of 17 hex digits,
larger than any bound". Tests of `crates/pod-proxy/tests/too_large.rs`:
`one_chunk_over_the_bound_keeps_the_status_the_size_and_the_envelope`
(one chunk of 3 MiB, bound 64 KiB), `a_chunk_after_others_names_the_bytes_before_it`,
`a_content_length_over_the_bound_keeps_the_start_of_the_body`,
`a_chunk_size_past_any_width_says_so`, `a_body_to_the_close_names_the_bytes_seen`,
`the_decoder_of_a_whole_body_gives_the_same_refusal`; the lib test
`a_refusal_names_the_status_the_size_the_bound_and_the_head`;
`the_buffered_send_keeps_its_bound` of `tests/streamed.rs` names the
status and the `Content-Length`. `cargo test -p pod-proxy -p pod-incus
-p pod-hostprobe --all-features --no-fail-fast`: 494 passed, 0 failed;
clippy of the three crates with `-D warnings`: 0 warnings.

# T-1144: `pod-term`: a sans-IO 7-bit transfer codec for a pty that damages ZMODEM (PodUtils/podssh#346)

**Source:** PodUtils/podssh#346 (COORD-137 of podssh; PodUtils/podssh@T-831, step 2), answered in #258 (COORD-153).
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh's T-831, step 2, needs a 7-bit transfer envelope for a pty that rewrites bytes and so damages ZMODEM (tmux drops ZDLE; a far pty can remap CR and LF). The framing and its state machine need no SSH: bytes in, bytes and events out. The ruling "Shared code first" puts such a codec in podcrates, so podssh writes no copy and any sibling that runs a transfer inside a terminal can take it.

## Premise

- Read: PodUtils/podssh#346 and the answer in #258.
- Read: `crates/pod-term/src/lib.rs` (the sans-IO form of the crate: it reads and writes bytes, dials nothing, spawns nothing).
- Not read yet: the parts of podssh's design that #346 does not give (the kinds of frames, the limits, the test vectors). podssh gives them as a comment on #258 or #346.

## Approach

A module `transfer` in `pod-term`. It takes bytes in and gives bytes and events out, with no tie to SSH:

- Frames are `#KIND:` lines of base64, with one frame in flight.
- The receiver echoes the count of bytes that it received.
- The chunk size doubles after a fast ack and falls to 1 KiB after a slow one.
- After a read that does not parse, the reader resyncs at the last `#KIND:`.
- The rule of `PodUtils/podssh@T-134` is a set of events for the caller: a temporary name, the SHA-256 of the file, then the rename. The module does no file I/O.

Tests use a stand-in for a pty that rewrites bytes (CR to LF, LF to CRLF, dropped ZDLE, repainted lines) and run a transfer through it. A plant covers each of the rules above. The tag that carries the module gets a hand-off COORD issue `(to all)`; podssh takes it from there.

## Prove

```sh
cargo test -p pod-term --all-features
```

## Done

2026-11-24, the commit of this Done section. `pod_term::transfer` (feature `transfer` of `pod-term`; `crates/pod-term/src/transfer.rs` and `transfer/`): `Transfer::near`, `far_send`, `far_receive`, `feed`, `keys`, `poll_output`, `deadline`, `tick`, `events`, `accept`, `send_file`, `refuse`, `take`, `skip`, `supply`, `kept`, `stop`, `hangup`, `set_width`, with `Event`, `Ended`, `Dir`, `FileInfo`, the codes `stop::*` and the limits as constants. The design is podssh's, read at `PodUtils/podssh@1bb74cdb`, the section "The 7-bit envelope (T-831, step 2): the design for pod-term" of its document of the terminal: the trigger, the nine kinds, the flow, the limits, the ends, the interface and the test vectors. The feature takes base64 (0.23), sha2 (0.11) and crc32fast (1.5, new in the workspace and already in `Cargo.lock` under flate2): pure Rust, in `deny.toml`'s licences, static on each target. The reader of escape sequences is `grammar::next`; a DCS, SOS, PM or APC is so dropped up to its ST, where the design drops `ESC` and one byte.

Calls made where the design is silent or open, each in the rustdoc: an action (`take`, `supply`, `kept` and the others) gives its events to the next `events`, `feed` or `tick`; `NeedData` gives the chunk as `max` (the vector `NeedData { 0, 1024 }` for a file of 6 bytes), and `supply` takes no byte past the size; the ack of a frame that went again does not time the path and does not change the chunk (Karn's rule; the vector X1 asks for 1 KiB after it); a repeated `HELO` gets `HELO` again from the far end, and a repeated `OFFR` gets the same `TAKE`; `End`'s `rest` does not hold the line end of the last frame; keys pass before the caller accepts a trigger.

Tests: 16 unit tests in `crates/pod-term/src/transfer/tests.rs` (the rows T1 to T9 and F1 to F13 of the design, 9 damaged frames, five CAN from the peer, the wrap of a long frame, the rule of a name, the cut of a reason), 16 in `crates/pod-term/tests/transfer.rs` (the download and the upload byte for byte at both ends, the faults X1 to X12, the output after the last frame, a repeated `HELO`, and `the_chunk_doubles_after_a_fast_ack_and_halves_after_a_slow_one`), and 4 in `crates/pod-term/tests/transfer_pty.rs` (whole transfers of up to 300,000 bytes each way through a stand-in that is clean, maps CR to LF, maps LF to CRLF, drops CAN and repaints with a cursor move at each 80 columns as tmux does, paints each read twice, or loses each third read with `DATA`; and an empty file). The module is new, so a test cannot run on the code before: a plant for each rule, each fails its test and passes without it: `scripts/plants/term-transfer-resend.plant` (the frame in flight does not go again: `x1_a_lost_ack_sends_the_same_data_again_and_the_chunk_falls`), `term-transfer-count.plant` (the receiver writes a `DATA` from its offset: `x3_a_duplicate_data_writes_nothing_and_is_acked_again`), `term-transfer-chunk.plant` (no doubling: `the_chunk_doubles_after_a_fast_ack_and_halves_after_a_slow_one`), `term-transfer-resync.plant` (no resync at `#`: `transfer::tests::f10_a_damaged_frame_resyncs_at_the_next_hash`) and `term-transfer-verify.plant` (`Verified` with a SHA-256 that differs: `x4_a_hash_that_differs_keeps_nothing`). `cargo test -p pod-term --all-features` and `cargo test -p pod-term`: each target passes. `cargo clippy -p pod-term --all-targets` with and without `--all-features` and `-D warnings`, `cargo doc -p pod-term --no-deps --all-features` with `-D warnings`, `cargo fmt --all --check` and `sh scripts/plant-each.sh --apply` (0 stale): each exits 0. Not measured: a transfer through a real tmux. Two gaps of the design are T-1198; the three hand copies of CRC-32 in the workspace are T-1197.

For the hand-off: no break; a new module behind the feature `transfer`, so podssh names `features = ["transfer"]`. The constructors of the far end take `now`, and the actions give their events through `events()`. The hand-off COORD issue `(to all)` names the tag; the coordinator opens it.

# T-1132: `pod-tls`: the text of a certificate for another name holds the Debug form `DnsName("x")` of rustls-webpki (PodUtils/podnet#707, ask 8)

**Source:** PodUtils/podnet#707 (COORD-115 of podnet, PodUtils/podnet@T-522, PodUtils/podnet#698), ask 8.
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask of podnet: "Write the names of a certificate plain: rustls-webpki puts `DnsName("x")` in `NotValidForNameContext`. Test: no `DnsName(` in the text."

A host whose proxy re-signs TLS gives: `TLS: invalid peer certificate: certificate not valid for name "1.1.1.1"; certificate is only valid for DnsName("default.domain")`.

## Premise

- Read: PodUtils/podnet#707; `crates/pod-tls/src/hint.rs` (`handshake_failure`, `handshake_error`, `plain_names`); the `Debug` of `GeneralName` of rustls-webpki 0.103 (`DnsName("a")`, `IpAddress(192.0.2.1)`, `UniformResourceIdentifier("u")`).
- Not measured: the line of podnet after the fix.

## Approach

`pod_tls::plain_cert_names` writes each of the three forms as the plain name. `handshake_failure` gives the text of the error through it. `handshake_error` keeps the kind of the error and gives its cause the same plain words, so that the chain says the cause once. A test makes the error of rustls with two names.

## Prove

```sh
cargo test -p pod-tls --all-features --lib hint::tests
```

## Done

2026-11-24, 67980e7. `pod_tls::plain_cert_names` writes `DnsName("a")`, `IpAddress(a)` and `UniformResourceIdentifier("a")` as `a`; `handshake_failure` uses it, and `handshake_error` gives its cause the plain words with the same kind, so the chain says the cause once. Test: `crates/pod-tls/src/hint.rs::the_names_of_a_certificate_are_plain` (before the fix the text held `DnsName("default.domain")`). `sh scripts/agent/check.sh`: each step 0.

# T-1191: `pod-term`: `modes::Modes`, a sans-IO tracker of the modes of a terminal's output with `restore` (PodUtils/podssh#350)

**Source:** PodUtils/podssh#350 (COORD-140 of podssh; PodUtils/podssh@T-161, PodUtils/podssh@T-159 and PodUtils/podssh@T-833), ask 1. Related: T-1144 (the transfer codec of the same crate).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`podssh serve` keeps a shell and its output. A client with a new terminal gets, in this order, the modes in effect at the first byte of its replay, the replay, and a redraw. `pod-term` keeps the bytes (`grammar::Ring`) and finds where a cut is clean (`grammar::Tracker`), but it reads no mode. Without the modes, a client that attaches while vim runs gets the screen of the program with a terminal in the wrong mode: no alternate screen, no mouse reports, no bracketed paste, a hidden or shown cursor that is wrong. The ruling "Shared code first" puts the tracker in `pod-term`, not in podssh.

The ask, in the words that the design needs: `pod_term::modes::Modes` (Clone, Debug, Default, PartialEq), with no I/O: `Modes::new()`, `feed(&mut self, chunk: &[u8])`, `restore(&self) -> Vec<u8>`.

- `feed` reads the DEC private modes 1 (cursor keys), 6 (origin), 7 (autowrap), 25 (cursor shown), 47, 1047 and 1049 (the alternate screen), 1000, 1002 and 1003 (mouse reports), 1004 (focus), 1005, 1006 and 1015 (mouse encodings) and 2004 (bracketed paste); several parameters in one CSI (`CSI ? 1 ; 2004 h`); a sequence split across two chunks; the keypad (`ESC =`, `ESC >`); the G0 set (`ESC ( 0`, `ESC ( B`); and RIS (`ESC c`) as each mode at its default.
- `restore` writes each mode that it reads, set or reset, so that a terminal in any state ends in this one: the reset of the alternate screen is `CSI ? 47 l` (no cursor restored), its set is `CSI ? 1049 h`, and the resets of the mouse come before its set.

## Premise

- Read: PodUtils/podssh#350; `crates/pod-term/src/grammar.rs` (the `Tracker` and its private `next`, the DEC parser states that the crate follows; `ESC`, CAN and SUB act in each state); `crates/pod-term/src/grammar/ring.rs`; `crates/pod-term/README.md`; the `decset` and `decrst` of vt100 0.18.1, the model of `crates/pod-testkit/src/screen.rs`.
- Read: vt100 0.18.1 reads the modes 1, 6, 9, 25, 47, 1000, 1002, 1003, 1005, 1006, 1049 and 2004 only. It does not read 7, 1004, 1015 and 1047, nor the G0 set, and it gives no accessor for the origin mode. It holds one mouse level and one encoding: a set replaces, and a reset changes the value only when the reset names it.
- Not read: the source of xterm for the mouse levels (the same replace rule?) and for the list of DECSTR (`CSI ! p`, which `tput reset` sends). Not measured: the bytes of `restore` on tmux.
- Not read: `modes_before` of `PodUtils/podssh:crates/podssh-ssh/src/server/kept_screen.rs` (a draft that builds only with the tag).

## Approach

A module `modes` of `pod-term` (a file for the code and a file for its tests, each under 500 lines). It has no dependency.

1. One reader of the grammar. `Modes` takes the state machine of `grammar::next` (made `pub(crate)`), so that the crate has one parser of ECMA-48. It adds a bounded buffer of the bytes of a CSI (a CSI past 64 bytes is dropped whole) and the `ESC (` designation. A string (OSC, DCS, SOS, PM, APC) holds no mode: its text `?1049h` changes nothing, and an `ESC` in it starts a new sequence, as in a terminal. A split across chunks needs no extra code: the state lives in the value.
2. The reading. `CSI ? Pm h` and `CSI ? Pm l` with parameters split by `;`; a CSI with another marker (`<`, `=`, `>`) or an intermediate byte is not a mode; a parameter past `u16` or a mode that is not in the list is skipped and the others in the same CSI count. The mouse level (1000, 1002, 1003) is one value, last set wins, and a reset of a level that is not the current one changes nothing; the encodings (1005, 1006, 1015) are three flags. The alternate screen is one flag for 47, 1047 and 1049. `ESC =` and `ESC >` set and clear the keypad. `ESC ( 0` and `ESC ( B` set G0; another final byte after `ESC (` changes nothing. `ESC c` gives `Modes::default()`: cursor keys, origin, focus, mouse, paste and keypad off, alternate screen off, G0 ASCII, autowrap and cursor shown on. DECSTR is read only with the list that the xterm text and tmux agree on (measure first); else the rustdoc names it as not read.
3. `restore`. One fixed order, so that equal modes give equal bytes: the alternate screen (`CSI ? 47 l` or `CSI ? 1049 h`), the mouse resets (`1000`, `1002`, `1003`, `1005`, `1006`, `1015`), then the mouse set, then the keypad, G0, 1, 6, 7, 25, 1004 and 2004, each as `h` or `l`. The rustdoc says that `CSI ? 6 h` homes the cursor in a terminal, so the caller redraws after it, and that the cursor style, the scroll region, the tab stops, the attributes and G1 (`SO`, `SI`) are not modes of this type.
4. `PartialEq` compares the modes only, not the state of the parser. `Default` is `new()`.
5. Tests, in the crate: each mode, set and reset, alone and as the second parameter; the defaults; RIS; a property test that each split of a stream gives the same `Modes` as the whole (the splitting of `tests/grammar_boundary.rs`); a string that holds `?1049h` changes nothing; CAN and SUB end a CSI; the reading of a second parser (`anstyle-parse`, as `tests/grammar_boundary.rs`) for the modes that vt100 does not read; `restore` of the default is the same terminal as a new one; each byte of `restore` is 7-bit and the output is under 256 bytes. A plant for the rule "a reset of the alternate screen is `?47 l`".
6. `crates/pod-term/README.md` gets the row of `modes` in its API table and its adoption map (podssh `modes_before`).

The oracle test of the real captures is T-1192.

## Prove

```sh
cargo test -p pod-term --all-features modes
cargo clippy -p pod-term --all-targets --all-features -- -D warnings
```

## Done

2026-11-24, the commit of this Done section. `pod_term::modes::Modes` (`crates/pod-term/src/modes.rs`): `new`, `feed`, `restore`, and an accessor for each mode (`cursor_keys`, `origin`, `autowrap`, `cursor_shown`, `alternate`, `mouse`, `mouse_encoding`, `focus`, `bracketed_paste`, `keypad`, `g0`), with the enums `Mouse`, `MouseEncoding` and `Charset` and the limit `CSI_MAX` (64). It reads with `grammar::next`, now `pub(crate)`, so the crate has one parser of ECMA-48. `PartialEq` compares the modes only. `restore` writes the alternate screen (`CSI ? 1049 h` or `CSI ? 47 l`), the resets of the mouse levels 9, 1000, 1002, 1003 and the encodings 1005, 1006, 1015, then the level and the encoding, the keypad, G0, and 1, 6, 7, 25, 1004, 2004 (113 bytes for a new terminal). The README of `pod-term` has the row and the adoption map.

What the source of xterm (`charproc.c`, `dpmodes`, `really_set_mousemode`, `ReallyReset`) and of tmux (`input.c`, `input_csi_dispatch_sm_private`, `input_csi_dispatch_rm_private`, the table `input_csi_table`) gave for "measure first":

- The mouse levels: a set replaces the level in both. A reset of any level ends the reports in both (xterm sets `MOUSE_OFF`; tmux clears `ALL_MOUSE_MODES`). So `Modes` takes that rule, not the rule of vt100 0.18.1 (a reset that names another level changes nothing) that the Approach named. xterm also reads mode 9 (X10) as a level, and vt100 reads it: `Modes` reads it as `Mouse::X10`.
- The encodings: xterm holds one value; a set replaces it, and a reset changes it only when it names the current one (vt100 the same). tmux holds 1005 and 1006 as two flags and does not read 1015. So `Modes` holds one value, not the three flags of the Approach: with three flags, `restore` sets them in a fixed order and xterm ends with the last one, which is not always the one that the program set last.
- DECSTR: xterm resets the cursor keys, the keypad, origin, the cursor and the sets with it; tmux has no DECSTR (no `!p` in its table). They do not agree, so `Modes` does not read it, and the rustdoc says so.

Tests: 17 unit tests in `crates/pod-term/src/modes/tests.rs` (each mode set and reset, alone and as the second parameter; the defaults; RIS; the mouse rule; the encoding rule; the keypad and G0; a string holds no mode; CAN and SUB end a CSI; another marker or an intermediate byte is no mode; a parameter past `u16`; a CSI past 64 bytes; equality with a cut sequence; `restore` orders; the property tests `restore_puts_any_modes_into_any_modes` and `each_split_gives_the_modes_of_the_whole`), and 3 in `crates/pod-term/tests/modes.rs` (each split of a synthetic stream that holds 7, 1004, 1015, 1047 and G0 against vte's parser, anstyle-parse; `restore` from any modes against vte; `restore` of a new terminal leaves the model terminal as new). The module is new, so a test cannot run on the code before: the plant `scripts/plants/term-modes-alternate-reset.plant` (`restore` resets the alternate screen with `CSI ? 1049 l`) fails `modes::tests::restore_resets_the_alternate_screen_with_47_and_sets_it_with_1049` with `"\u{1b}[?1049l\u{1b}[?9l..."`, and the test passes without it. `cargo test -p pod-term --all-features`: each target passes (90 unit tests). `cargo clippy -p pod-term --all-targets --all-features -- -D warnings`, `cargo doc -p pod-term --no-deps --all-features` with `-D warnings`, `cargo fmt --all --check` and `sh scripts/plant-each.sh --apply` (0 stale): each exits 0.

For the hand-off: no break; `pod_term::modes` is a new module. The mouse rule and the one encoding differ from the words of PodUtils/podssh#350 as above.

# T-1192: `pod-term`: `Ring::modes_at`, the modes that the stream set before an offset, with an oracle test on the captures of vim, less and top (PodUtils/podssh#350)

**Source:** PodUtils/podssh#350 (COORD-140 of podssh), ask 2 and its test. Needs T-1191.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The kept shell of `podssh serve` sends a new client `restore()` of the modes at the first byte of its replay (`Ring::start()`), but the ring drops its oldest bytes: the modes of the dropped bytes are lost. The ask: `Ring::modes_at(&self, at: u64) -> Option<Modes>`, the modes that the stream set before the offset `at`, for `start() <= at <= end()`, and `None` outside. The ring keeps one `Modes` of the bytes that it drops, so the cost is one `Modes` for each ring.

The test of the ask: the oracle (`pod-testkit`, `screen`) reads `restore()` of `modes_at(start)` and then the kept bytes, and shows the modes of a terminal that read the whole stream, for a cut at each offset of captures of vim, less and top.

## Premise

- Read: PodUtils/podssh#350; `crates/pod-term/src/grammar/ring.rs` (`trim` drops bytes up to the first mark, so `first` is `start()` whenever a mark exists; with no mark the ring holds bytes and gives none); `crates/pod-term/tests/grammar_boundary.rs` and the fixtures `less.bin`, `top.bin`, `vi.bin`, `vi-pty.bin`, `prompt.bin` (captures of the programs that the ask names, one of each); `crates/pod-testkit/src/screen.rs` (`Screen` has `alternate()` and no other accessor of the input modes).
- Read: vt100 0.18.1 gives `application_cursor`, `application_keypad`, `hide_cursor`, `bracketed_paste`, `mouse_protocol_mode`, `mouse_protocol_encoding` and `alternate_screen`. It does not read the modes 7, 1004, 1015 and 1047 and the G0 set.
- Not measured: the time of `modes_at` at the capacity that podssh uses (it feeds at most the held bytes, once for each attach).
- A broken sequence (`Tracker`, `BROKEN_AFTER`) ends at a restart boundary. `Modes` has no clock and keeps reading as a terminal does, which waits with no limit. So at a restart boundary `modes_at` can differ from a terminal that started there. Not measured; the rustdoc names it.

## Approach

1. `Ring` gets a field `dropped: Modes`, the modes of the bytes before `first`. `trim` feeds each byte that it drains into `dropped` (the two slices of the `VecDeque`) before the drain. `Clone` of the ring clones it.
2. `modes_at(at)`: `None` unless `start()` is `Some(s)` with `s <= at <= end()`. Else it clones `dropped`, feeds the held bytes from `first` to `at`, and gives the result. The cost is at most one pass over the held bytes. The rustdoc says that `at` is a boundary: `start()`, a mark, or `end()`. A caller that gives another offset gets the modes at a point inside a sequence.
3. `pod-testkit` (`Screen`): `Screen::modes()` gives a plain struct of what vt100 shows (the seven items above), with `PartialEq` and `Debug`. This is one more reader of the model, not a second model.
4. The oracle test, the file `tests/modes.rs` of the crate: for each capture, for the cuts of `grammar_boundary.rs` (each offset, or 4096 spread over a long capture), with chunks of 61 bytes: terminal A reads the whole stream; terminal B is new, reads `restore()` of `modes_at(at)` of a ring that holds the whole stream, then the stream from `at`; `Screen::modes()` of A and B are equal. A second pair of readers (`anstyle-parse`) checks the modes that vt100 does not read: 7, 1004, 1015, 1047 and G0 (the captures hold some of them; a small synthetic stream holds the rest).
5. The same with a ring of a small capacity (the ring drops bytes): `modes_at(start())` and the kept bytes give the same modes as the whole stream; and for each `at` in `start()..=end()` at a boundary, `modes_at(at)` equals a `Modes` fed with `stream[..at]`. Out of range and no start give `None`. A plant: `trim` that does not feed `dropped` fails the test.
6. The README of `pod-term` gets `Ring::modes_at` in its table. The hand-off COORD issue `(to podssh)` names the tag that carries T-1191 and T-1192.

## Prove

```sh
cargo test -p pod-term --all-features
cargo test -p pod-testkit --all-features
cargo clippy --workspace --all-targets --all-features -- -D warnings
```

## Done

2026-11-24, the commit of this Done section. `Ring` has the field `dropped: Modes`: `trim` feeds the bytes that it drains (the two slices of the `VecDeque`) to it before the drain. `Ring::modes_at(at)` gives `None` unless `start() <= at <= end()`; else it clones `dropped` and feeds the held bytes before `at` (one pass). Its rustdoc says that `at` is a boundary and names the rule of a restart boundary. `pod_testkit::screen::Screen::modes` gives `screen::Modes`, a plain struct of the seven modes that vt100 reads (the mouse level and encoding as the number of their mode). The captures and the boundaries of `tests/grammar_boundary.rs` moved to `crates/pod-term/tests/captures/mod.rs`, which `tests/modes.rs` also takes. The `Debug` of `Modes` shows the modes and the state, not the 64 bytes of its buffer. The README of `pod-term` has the row.

Tests in `crates/pod-term/tests/modes.rs`: `restore_of_the_modes_at_a_cut_and_the_rest_give_the_modes_of_the_whole_stream` (each capture, `less.bin`, `prompt.bin`, `top.bin`, `vi-pty.bin`, `vi.bin`, and two synthetic streams; each boundary, at most 4096 of each, chunks of 61 bytes: `restore` of `modes_at(at)` of a ring that holds the whole stream, then the bytes from `at`, give the modes of the whole stream to `Modes`, to vte and to the model terminal; `modes_at(at)` equals a `Modes` fed with the bytes before `at`), `a_ring_that_drops_bytes_keeps_the_modes_of_what_it_dropped` (rings of 40 and 300 bytes and a third and a half of each stream: the same from `start()` with `kept()`, `modes_at` at each boundary from `start()` to `end()`, and `None` before the start and after the end) and `a_ring_with_no_start_gives_no_modes`. less and top of busybox set no mode in their captures; vim sets 1049, 1, the keypad, 2004, 1004 and 25, and the synthetic streams hold the rest. `modes_at` is new, so a test cannot run on the code before: the plant `scripts/plants/term-ring-modes-dropped.plant` (`trim` does not feed `dropped`) fails `a_ring_that_drops_bytes_keeps_the_modes_of_what_it_dropped` with `vi-pty.bin in 40 bytes, at 5315` (the modes of the dropped `CSI ? 1049 h` are lost), and the test passes without it. `cargo test -p pod-term --all-features` and `cargo test -p pod-testkit --all-features`: each target passes. `cargo clippy -p pod-term -p pod-testkit --all-targets --all-features -- -D warnings`, `cargo doc` of both with `-D warnings`, `cargo fmt --all --check` and `sh scripts/plant-each.sh --apply` (0 stale): each exits 0. Not measured: the time of `modes_at` at the capacity of podssh.

For the hand-off: no break; `Ring::modes_at` and `pod_testkit::screen::Modes` are new items. The hand-off COORD issue `(to podssh)` names the tag that carries T-1191 and T-1192; the coordinator opens it.

# T-1197: CRC-32 has three hand copies in the workspace; each crate takes `crc32fast`

**Source:** T-1144 (the search before the transfer codec of `pod-term`: `python3 -I scripts/codegraph.py similar crc32`).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

CRC-32/ISO-HDLC has three hand copies, each a bitwise loop: `pod_harness::zip::crc32` (`crates/pod-harness/src/zip.rs`), `pod_egress::vmess::kdf::crc32` (`crates/pod-egress/src/vmess/kdf.rs`) and the private `crc32` of `crates/pod-turn/src/stun_auth.rs`. The token forms differ, so `codegraph.py dups` does not find them, but each is the same capability (the ruling "Shared code"). The workspace has `crc32fast` (T-1144 named it; flate2 brings it), which is pure Rust and faster.

## Premise

- Read: the three functions; `Cargo.toml` (`crc32fast = { version = "1.5", default-features = false }` in `[workspace.dependencies]`); `crates/pod-term/src/transfer/wire.rs` takes it.
- Not read: whether a feature of `pod-egress` or `pod-turn` must stay free of a new dependency (their `Cargo.toml` features).

## Approach

Each of the three crates takes `crc32fast = { workspace = true }` and calls `crc32fast::hash`; each copy goes. The known vectors of each crate stay as its tests (`123456789` gives `cbf43926`). A plant changes the polynomial of one call site and a test of that crate fails.

## Prove

```sh
cargo test -p pod-harness -p pod-egress -p pod-turn --all-features
```

## Done

2026-11-24, `2d760e97`. The three hand copies go: `pod_harness::zip::crc32`,
`pod_egress::vmess::kdf::crc32` and the private `crc32` of
`crates/pod-turn/src/stun_auth.rs`. Each call takes `crc32fast::hash`
(`crc32fast = { workspace = true }`): always in `pod-harness`, by the feature
`vmess` in `pod-egress`, by the feature `stun` in `pod-turn`. No copy runs with
no `std` or in a loop that needs its own, so none stays. No file is frozen:
`pod-harness` and `pod-turn` have no `SOURCES`, and podssh took the whole of
`pod-egress` at `94ee6ac`.

No behaviour changes. The known vectors stay at each call site:
`zip::tests::the_crc_is_the_check_value_of_the_specification` reads the CRC
of a ZIP local header (`123456789` gives `cbf43926`, an empty entry 0);
`vmess::kdf::tests::the_auth_id_holds_the_time_and_its_checksum` holds the
CRC-32 of the auth ID (`b85575f7`, the value of Go's `crc32.ChecksumIEEE`);
`stun::auth::tests::the_vectors_of_rfc_5769_check` holds FINGERPRINT. The lib
tests of `pod-egress`, `pod-harness` and `pod-turn` pass before and after the
change (158, 51 and 39). The plant `scripts/plants/turn-fingerprint-crc-reflected.plant`
reverses the bits of the CRC of the check of FINGERPRINT: the test of RFC 5769
fails with it and passes without it. `cargo test`, `cargo clippy
--all-targets --all-features -D warnings` and `cargo doc --no-deps
--all-features` (`-D warnings`) of the three crates, `cargo fmt --all --check`:
each exits 0. `sh scripts/plant-each.sh --apply`: 0 stale.
`check-probe.py --no-tree`: 0 faults. `codegraph.py dups`: no new finding; no
baseline line removed (no copy was in it).

New dependency edges: `pod-harness -> crc32fast`, `pod-egress -> crc32fast`
(feature `vmess`), `pod-turn -> crc32fast` (feature `stun`, so `pod-proxy`
takes it through `pod-turn`). `crc32fast` 1.5 is in `Cargo.lock` already
(flate2 and `pod-term` take it). The hand-off: `pod_harness::zip::crc32` (public)
goes; a consumer takes `crc32fast::hash`. The copy of `pod-egress` was
private (`mod kdf`).

# T-1198: `pod-term`: the transfer codec loses the `KEPT` that ends a session, and the far sender's 20 s wait runs while a person answers the offer

**Source:** T-1144 (the design of PodUtils/podssh#346 at `PodUtils/podssh@1bb74cdb`, the section "The 7-bit envelope" of its document of the terminal); PodUtils/podssh#353 (COORD-143 of podssh, the answer to COORD-154, PodUtils/podcrates#259). Call C932.
**Category:** defect
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Two gaps of the design, which `pod_term::transfer` follows:

1. The receiver ends at `KEPT`. When the pty loses that frame, the sender sends `DONE` again (the frame in flight), but no session answers it: the near end shows the frame as text, or the far program has gone. After 20 s the sender stops with code 2, and its caller reports a failure for a file that the receiver kept.
2. A receiver at the near end gives `Offer`, and its caller asks a person about a name that is taken. The far sender waits at most 20 s for `TAKE` (it sends `OFFR` again each 1 to 5 s, which the near end drops while it waits for its caller). A person who answers after 20 s gets a session that the far end stopped.

## Premise

- Read: the design (the flow, steps 2, 5, 6 and 7; the limits) and `crates/pod-term/src/transfer/flow.rs`, `crates/pod-term/src/transfer.rs`, `crates/pod-term/src/transfer/wire.rs`.
- Read: the answer of podssh, PodUtils/podssh#353 (author Azathothas, `author_association` COLLABORATOR, so the message is acted on). podssh does not change its design. The codec closes both gaps, and podssh then changes its document of the terminal ("The 7-bit envelope") to match the codec, which is the one source. podssh asks for this: (1) a receiver keeps the verdict of each file for the id of the session, and answers a `DONE` that comes again with the same `KEPT`; a sender never reports a stop for a file that the receiver kept; (2) while a person answers the offer, the receiver sends a frame of waiting (each 5 s, "say"), and the sender counts its 20 s from the last frame of any kind; (3) both as table cases in the tests of the codec; podssh's `pty_envelope` test runs the vectors of the codec through a real pty.
- Read in the code: a `DONE` frame carries the size and the SHA-256 and no id (`Msg::Done`), so the verdict is the pair of these two values. The sender takes any valid frame as a sign of life (`wait_from` in `Session::frame`), so a frame of waiting needs no new timer in the sender. The sender sends `OFFR` again at `RESEND_MIN` (1 s) when no ack gives a time, and the receiver in the phase `Offered` drops it (`takes`). The receiver in the phase `Verify` (the caller renames the copy) drops a repeated `DONE` the same way, so a slow rename has the same gap (a finding, in this entry).
- Read: `Session` ends at `kept()` and `Transfer::finish` drops it, so no state of the verdict exists after the end. The far receiver's program has no way to keep reading its input after the end.
- Not measured: either case through tmux.

## Approach

The design, from the answer. Both gaps close in the codec. Each step has a table case in `crates/pod-term/tests/transfer.rs` (the next numbers after `x12`, with the design's byte vectors) and a case in `crates/pod-term/tests/transfer_pty.rs`.

1. A new kind `HOLD` (empty payload) in `Msg` (`wire.rs`), in `KINDS` and in `takes`: the sender takes it in the phase `AwaitTake` and in the phase `AwaitKept`. Raise `VERSION` to 2: a peer of version 1 then answers `Unsupported`, and does not stop at a kind that it does not know. The vectors of the design change with the version; podssh changes its document to match.
2. The receiver answers each repeated `OFFR` in the phase `Offered` with `HOLD`, and each repeated `DONE` in the phase `Verify` with `HOLD` (`answer_again` gets both phases; `takes` takes `OFFR` in `Offered` and `DONE` in `Verify`). The sender sets the next resend of its frame in flight to `RESEND_MAX` when a `HOLD` comes (it is not an ack and gives no time of the path), so a person who takes a minute makes about 12 frames of waiting and 12 of `OFFR`. The sender's `WAIT` of 20 s runs from the last frame of any kind, as it does now. The codec sets no cap on the time of the person: the caller of the receiver ends the wait with `skip` or `stop`, and Ctrl-C at the far end stops the sender.
3. The verdict. `Transfer` keeps `Kept { size, sha256, until }` after `kept()` (the near end and the far end), for `LINGER` (a new constant, `WAIT + RESEND_MAX`, 25 s): the sender's last sign of life is before the `KEPT`, so it sends `DONE` again for at most `WAIT` after the `KEPT`, and the frame in transit needs one more `RESEND_MAX`.
   - The far end: `feed` keeps a `Reader` on the input of the far end while the verdict is kept. A whole `DONE` frame with the kept size and SHA-256 gives the same `KEPT` frame again in `poll_output`. Any other frame, and any byte, is dropped (the far program is a receiver that ended). A new method `Transfer::lingers()` is true while the verdict is kept, and `deadline()` gives its end, so the far program reads its input until `lingers()` is false, and then it exits.
   - The near end: the `Scanner` (`trigger.rs`) holds a line that starts with `#DONE:` while the verdict is kept, as it holds a part of a trigger (`TRIGGER_HOLD`). It decides at the end of the line: a good frame (CRC) with the kept size and SHA-256 gives `KEPT` and does not show; any other line shows as text. A `DONE` frame after `LINGER` shows as text, and the verdict is gone.
   - A `DONE` of another size or SHA-256 is not answered with `KEPT`. A new session (a new `HELO`) or a new trigger clears the verdict.
4. The sender that gets no frame in `WAIT` in the phase `AwaitKept` ends with a new `Ended::Unconfirmed` (the file and its hash went; the verdict is not known), not with `Stopped` and `stop::OUT_OF_TIME`. It sends no `STOP`. The caller words it as "sent; the receiver did not confirm". With steps 2 and 3, a sender gets `Stopped` for a file that the receiver kept in no case where one frame of the path passes in `WAIT`.
5. Tests (a table case each): X13, a `KEPT` lost in a download (the near end answers the second `DONE` with the same `KEPT`, and the frame does not show); X14, the same in an upload (the far end lingers; `lingers()` is true until `LINGER` ends); X15, a `DONE` after `LINGER` shows as text; X16, a `DONE` with another SHA-256 is not answered; X17, a person who answers an offer after 60 s gets the file (the sender's `HOLD` count and no `OUT_OF_TIME`); X18, a rename that takes 60 s in `Verify` ends with `Done` at the sender; X19, no frame in `AwaitKept` for `WAIT` ends with `Unconfirmed`; X20, `HOLD` of a peer of version 1 gives `Unsupported`. A property test: for any loss of the frames of one session, a sender ends with `Done` or `Unconfirmed`, never with `Stopped` while the receiver kept the file. `transfer_pty.rs` runs a download and an upload through the stand-in pty with the first `KEPT` lost.
6. The README of `pod-term` (the row `transfer`, and the line of the adoption map for podssh): the codec's frame table and waits are the source, and podssh's document follows it. The doc of `Ended` and of `Transfer::lingers` says what a caller does. The entry's commit lists the changes in `docs/HANDOFF.md` for podssh's take (`VERSION` is 2, and `Ended::Unconfirmed` and `Transfer::lingers` are new).

## Prove

```sh
cargo test -p pod-term --all-features --test transfer
cargo test -p pod-term --all-features --test transfer_pty
cargo clippy -p pod-term --all-targets --all-features -- -D warnings
```
## Done

2026-11-24, the commit of this Done section. `pod_term::transfer` closes both gaps, by podssh's answer (PodUtils/podssh#353) and call C932:

- The wire is version 2 (`VERSION`; the trigger `#PODSSH-TX2:` and the version byte of `HELO`). A new kind `HOLD` with an empty payload (`#HOLD:!464f8be9`) is in the table. The receiver answers an `OFFR` that comes again while its caller holds the offer (the phase `Offered`), and a `DONE` that comes again while its caller renames the copy (the phase `Verify`, the finding of the Premise), with `HOLD` (`crates/pod-term/src/transfer/flow/receiver.rs`). The sender takes `HOLD` while it waits for `TAKE` or `KEPT`: it is a sign of life (the 20 s `WAIT` runs from the last frame of any kind), and its frame in flight goes again `RESEND_MAX` after it, so a person who takes a minute costs about 12 frames each way. The codec sets no limit on the time of the person.
- The verdict: `Transfer::kept` keeps the size, the SHA-256 and the bytes of `KEPT` for the new constant `LINGER` (`WAIT + RESEND_MAX`, 25 s) from the hand-over of `KEPT` in `poll_output` (`crates/pod-term/src/transfer/linger.rs`). The far end reads its input with a frame reader while the verdict is kept: the `DONE` of the kept file gets the same `KEPT`, and each other frame and byte is dropped. The near end's `Scanner` holds a line that starts with `#DONE:` and decides at the CRC of the frame (its frame reader drops a repaint and a wrap): the `DONE` of the kept file gets the same `KEPT` and does not show; each other line shows. A `DONE` of another size or SHA-256 gets no `KEPT`; a new trigger clears the verdict, and so does the end of `LINGER` (`tick` at `deadline()`). `Transfer::lingers()` is true while the verdict is kept: the far program reads its input until `active()` and `lingers()` are both false.
- A sender with no frame in `WAIT` after `DONE` ends with the new `Ended::Unconfirmed` and sends no `STOP`. A `HELO` of another version stops the far end with `stop::UNSUPPORTED` and the reason "HELO of version 1; this end takes version 2", where version 1 gave `stop::PROTOCOL`.
- `crates/pod-term/src/transfer/flow.rs` was at 457 lines: the receiver's half went to `flow/receiver.rs`, as the sender's half is in `flow/sender.rs`.

How a version 1 end and a version 2 end meet: they do not start a session. A near end of version 2 shows the trigger of a far end of version 1 and gives `Event::Unsupported { version: 1 }`; a near end of version 1 does the same with `version: 2` (the row T6 of version 1). A far end of version 2 that reads a `HELO` of version 1 sends `STOP` with `stop::UNSUPPORTED`. So a peer of version 1 never reads `HOLD`, a kind that it does not know.

Tests: the vectors of the rows T1 to T9, F1 and the exchanges are at version 2 (the trigger `#PODSSH-TX2:S:0123456789abcdef:f9541cc2`, `#PODSSH-TX2:R:0123456789abcdef:1606aa23`, `HELO` `#HELO:AgEjRWeJq83vAACAAA!9c5e7795`); T6 gives `Unsupported` for a trigger of version 1 and of version 3. New: `transfer::tests::f14_hold_is_a_frame_with_an_empty_payload`; in `crates/pod-term/tests/transfer.rs` the table cases `x13_a_kept_lost_in_a_download_goes_again_and_the_done_does_not_show` (also cut by a read and repainted), `x14_a_kept_lost_in_an_upload_the_far_end_lingers_and_sends_it_again`, `x15_a_done_after_the_linger_shows_as_text`, `x16_a_done_of_another_sha256_gets_no_kept` (and a new trigger clears the verdict), `x17_a_person_who_answers_an_offer_after_60_s_gets_the_file`, `x18_a_rename_that_takes_60_s_ends_with_done_at_the_sender`, `x19_no_frame_after_done_for_20_s_ends_unconfirmed_with_no_stop` and `x20_a_peer_of_version_1_gets_unsupported`; in `crates/pod-term/tests/transfer_pty.rs` `a_transfer_whose_first_kept_is_lost_ends_with_done_at_both_ends` (a download and an upload through the stand-in with the first read that holds `KEPT` lost; no `#DONE:` shows at the near end), `x17_x18_a_person_who_takes_a_minute_gets_the_file` (each direction, an answer or a rename of 60 s: both ends `Done`, 11 to 13 `HOLD` frames), and the property `a_sender_never_reports_a_stop_for_a_file_that_the_receiver_kept` (128 cases: any loss of the reads of each direction; when the receiver kept the file the sender ends with `Done` or `Unconfirmed`, and `Done` only when the receiver kept it; proptest's failing input of the code before is in `crates/pod-term/tests/transfer_pty.proptest-regressions`). The tests ran first on the code before with the new items as stubs (`VERSION` 2, the kind `HOLD` in the table with no act, `Ended::Unconfirmed`, `LINGER`, `lingers()` false): X13, X14, X15, X17, X18, X19 and X20 failed (X20: the `HELO` of version 1 gave `stop::PROTOCOL`), X16 passed (it guards the change), and in `transfer_pty` the three new tests failed: the far sender stopped with code 2, "no answer from the peer in time", for a file that the receiver kept (left: `(Some(Done), Some(Stopped { code: 2, .. }))`), a person who took a minute got code 2 at both ends, and proptest's smallest failing input was an upload with the sixth read down (the `KEPT`) lost. After the change: `cargo test -p pod-term --all-features` and `cargo test -p pod-term` pass each target (24 in `transfer`, 7 in `transfer_pty`, and the 17 unit tests of `transfer::tests` among the 107 of the library); the targets `transfer` and `transfer_pty` ran 10 times in a loop with no failure. `cargo clippy -p pod-term --all-targets` with and without `--all-features` and `-D warnings`, `cargo doc -p pod-term --no-deps --all-features` with `RUSTDOCFLAGS="-D warnings"` and `cargo fmt --all --check`: each exits 0.

Plants: `term-transfer-count` and `term-transfer-verify` patch `flow/receiver.rs` now, and `term-transfer-resend` takes the new lines of `flow.rs`; `sh scripts/plant-each.sh --apply` reports 0 stale. The new `scripts/plants/term-transfer-linger.plant` drops the verdict at the end of the session: `x14_a_kept_lost_in_an_upload_the_far_end_lingers_and_sends_it_again` fails with it and passes without it. The RUN of each of the six plants `term-transfer-*` fails with its patch and passes without it.

For the hand-off: the wire version is 2, so a podssh of the codec of version 1 and one of version 2 do not meet (above). New items: `Ended::Unconfirmed` (the caller says "sent; the receiver did not confirm"), `Transfer::lingers`, `LINGER`, the frame `HOLD`, and the code `stop::UNSUPPORTED` at a `HELO` of another version. A far program that receives exits when `active()` and `lingers()` are both false. podssh changes its document of the terminal (`PodUtils/podssh:docs/terminal.md`, "The 7-bit envelope") to match the codec: the frame table with `HOLD`, the version 2 vectors, and the waits. Not measured: either case through a real tmux.

# T-1390: `pod-term`: the transfer codec keeps each frame within the rows of the pane, with a floor of the chunk under 1 KiB and a resend at the floor (PodUtils/podssh#358)

**Source:** PodUtils/podssh#358 (COORD-148 of podssh; author COLLABORATOR), finding 2. Item 1 of the issue (the codec is wired at podssh `97cebe6`, its T-831) closes COORD-153 (#258).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh measured the codec of `v0.84.0` (version 2) through tmux 3.4 in a
pane of 23 rows by 120 columns. When the client of tmux falls behind, tmux
paints only the last screen: the lines that scroll off are never painted.
A `DATA` frame of 2 KiB (about 23 rows) arrived with its `#DATA:` head cut
off, and its resend (the same bytes, `resend` of `flow.rs`) was cut the
same way; the near end stopped with "no frame in 64 KiB of output". A file
of 500 bytes passed and one of 3,000 bytes failed. `CHUNK_MIN` (1 KiB) is
also too tall for a narrow pane: at 48 columns, 1 KiB is about 30 rows.
podssh writes each frame in parts of half its pane with 40 ms between the
parts (1 MiB in 52 s); a codec that keeps a frame within the pane needs no
pause.

The ask: `set_size(cols, rows)` (or `set_rows`) beside `set_width`; a cap
of the chunk so that the wrapped lines of a frame stay within the pane (for
example `rows - 2`), sent to the peer in the chunk of `HELO` (the far end
knows its pane, the near end does not); a floor under 1 KiB (for example
256 B); and a resend after a loss that builds the frame again at the floor,
not the same bytes.

## Premise

- Read: the body of PodUtils/podssh#358; `crates/pod-term/src/transfer.rs`
  (`CHUNK_MIN` = 1024, `set_width`).
- Read: the frame layout (`wire::frame`: `#KIND:`, the base64 with no
  padding, `!` and 8 hex digits of the CRC; a line breaks at the width,
  and the CRC goes on a new line when it does not fit). A `DATA` of `n`
  bytes takes `(6 + ceil(4 * (8 + n) / 3) + 9) / width` lines, rounded up.
- Read: `HELO` is `version` (1 byte), `id` (8), `chunk` (4, big-endian).
  `Msg::decode` refuses bytes after the last field (`Bad::Field`, a stop
  with `stop::PROTOCOL`). `on_hello` of version 2 sets
  `cap = min(CHUNK_MAX, chunk)`, starts the chunk at `min(CHUNK_MIN,
  cap)`, and the receiver stops at a `DATA` longer than `cap`. Each end
  sent `CHUNK_MAX`.
- Read: the vectors (`src/transfer/tests.rs`, rows T and F;
  `tests/transfer.rs`, the exchanges and the faults X; 
  `PodUtils/podssh:docs/terminal.md`, "The 7-bit envelope", follows them); the resend
  (`resend` of `flow.rs`: `flight.bytes` again, chunk to `CHUNK_MIN`);
  the far program of podssh (`PodUtils/podssh:crates/podssh-ssh/src/zmodem/far.rs`:
  `set_width` from the size at the start, and `put` writes a poll in parts
  of half the pane with 40 ms between them).

## Approach

1. Compute the rows of a frame from its bytes and the width (the wrapped
   lines). Add `set_size(cols, rows)`; `set_width` stays.
2. Cap the chunk so that a frame takes at most `rows - 2` rows; carry the
   cap of the far end in `HELO`, and let the near end take the smaller of
   the two caps.
3. A floor of 256 B under `CHUNK_MIN` when the pane is narrow or short.
4. A resend after a loss builds the frame again at the floor.
5. Decide version 3 or a compatible field of version 2 from the code;
   change the vectors and `docs/` of the codec; give podssh the step in the
   hand-off.
6. Tests: a pane of 23 by 120 and of 23 by 48 keeps each frame within the
   rows; a resend is at the floor; a version mismatch is refused, as now.

## Decision

The cap goes in the field `chunk` of `HELO` of version 2; there is no
version 3. A new field would break the pair: a version 2 end refuses
bytes after the last field of `HELO` (`Bad::Field`). The field `chunk`
is already a cap in version 2: each end takes `min(CHUNK_MAX, chunk)`,
sends no larger `DATA`, and refuses a larger one. Thus a far end that
sends the cap of its pane pairs with a near end of `v0.84.0`, and the
near end of this change pairs with a far end of `v0.84.0` (which sends
`CHUNK_MAX`, as before). A `DATA` sent again with fewer bytes is a valid
`DATA` of version 2 (the receiver skips the bytes it has). The wire
bytes of the vectors do not change: with no `set_size`, `HELO` carries
`CHUNK_MAX`.

## Prove

```sh
cargo test -p pod-term --all-features transfer
sh scripts/plant-each.sh term-transfer-pane-cap term-transfer-resend-floor term-transfer-helo-cap
```

## Done

2026-11-26. Commit: see `git log` for T-1390.

Result: `Transfer::set_size(cols, rows)` beside `set_width`, and
`Transfer::pane_chunk(cols, rows)`; the constants `CHUNK_FLOOR` (256 B)
and `SPARE_ROWS` (2). The cap of a pane is the largest chunk whose `DATA`
frame takes at most `rows - SPARE_ROWS` lines at `cols - 1` bytes, not
under `CHUNK_FLOOR` and not over `CHUNK_MAX` (1855 B at 23 by 120, 721 B
at 23 by 48; a size of 0 gives no cap). Each end sends the cap of its
pane in `HELO` and takes the smaller of the two caps; a resize during a
session can lower the chunk, never raise it past the cap of `HELO`. A
`DATA` lost (no ack in time, or an ack that does not advance) goes again
with its first `CHUNK_FLOOR` bytes, built again at the width of now, and
the chunk falls to `CHUNK_FLOOR` (it fell to `CHUNK_MIN`). The sender
hashes each byte when it is first supplied, and takes an ack that counts
past the frame in flight up to the bytes supplied: a longer frame of the
same offset that came late is no fault. An `OFFR` carries the last
component of the name only (the receiver keeps only it; a path made the
frame taller). The doc of the module named the trigger `#PODSSH-TX1:`; it
is `#PODSSH-TX2:`.

Tests: `tests/transfer_pane.rs`, a model of a tmux pane that paints only
the last screen of each read:
`a_download_through_a_pane_keeps_each_read_within_its_rows` (23 by 120
and 23 by 48: each read within 21 rows, no line cut, the chunk grows to
the cap and not past it),
`the_cap_of_the_far_end_in_helo_lowers_the_chunk_of_the_near_end` (an
upload: the near end's largest chunk is the far cap),
`a_data_cut_by_a_narrower_pane_goes_again_at_the_floor_and_arrives` (the
pane falls from 120 to 48 columns after a `DATA` at the cap: the frame is
cut, and the resend at the floor arrives),
`the_cap_of_a_pane_keeps_a_data_frame_within_its_rows_with_a_floor`. In
`src/transfer/tests.rs`: `the_lines_of_a_frame_are_those_that_wire_breaks`,
`each_chunk_up_to_the_cap_of_a_pane_stays_within_its_rows` (each chunk
from 1 to the cap, and the cap is the largest that fits),
`a_data_lost_goes_again_at_the_floor_and_a_late_ack_of_the_first_counts`
(the resent frame differs, carries 256 B, and the `DONE` has the SHA-256
of the file), `an_ack_past_the_bytes_supplied_stops_the_session`,
`an_offer_names_the_last_component_only`. The vectors pass unchanged,
except `x1_a_lost_ack_sends_the_same_data_again_and_the_chunk_falls`: the
chunk after the loss is `CHUNK_FLOOR`, not 1024 (the 6 bytes are under
the floor, so the frame sent again is the same). `cargo test -p pod-term
--all-features`: each target passed (`transfer` 24, `transfer_pty` 7,
`transfer_pane` 4, the unit tests 112).

Plants: `scripts/plants/term-transfer-pane-cap.plant` (no cap from the
rows), `scripts/plants/term-transfer-resend-floor.plant` (the resend
repeats the same bytes), `scripts/plants/term-transfer-helo-cap.plant`
(the near end ignores the cap of `HELO`): each caught. The patches of
`term-transfer-chunk` and `term-transfer-resend` follow the changed
lines; both caught.

The step for podssh: take the next tag; in the far program
(`PodUtils/podssh:crates/podssh-ssh/src/zmodem/far.rs`) call `codec.set_size(cols, rows)`
in place of `set_width`, at the start and at each resize, and write each
`poll_output` at once (drop `PACE` and the parts of `put`). The near end
needs no call: it learns the cap from `HELO`. The vectors of
`PodUtils/podssh:crates/podssh-ssh/tests/pty_envelope.rs` keep their bytes when no size is
set; a far end with a size sends its cap in `HELO` (for example
`chunk = 721` at 23 by 48). `PodUtils/podssh:docs/terminal.md` names the cap of
`HELO`, `CHUNK_FLOOR` and the resend at the floor. Not verified here: a
run through tmux (the gate `pty.envelope.*` of podssh, the files of 3,000
bytes and 1 MiB with no pause).

# T-1392: `pod-dns`: the line of a name that does not resolve is cut inside the text of a cause, and it names the cause of one group of resolvers only (PodUtils/podnet#753)

**Source:** PodUtils/podnet#753 (COORD-123 of podnet, PodUtils/podnet@T-575; author COLLABORATOR)
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet `0.4.0-beta.19` on podcrates `v0.84.0` (`bench`, `connect`,
`tunnel`, `relay connect`, `forward`) prints:

```text
could not resolve nothing.invalid: system resolver: failed to lookup address information: Name does not resolve; DNS over HTTPS: 8 resolvers failed, 4 with: TLS: invalid peer certificate: cert...
could not resolve example.com: system resolver: failed to lookup address information: Try again; DNS over HTTPS: 8 resolvers failed, 4 with: could not connect: Address family not supported...
```

`order::fit` cuts the joined failures of the sources at `LINE` (160
bytes) with `pod_core::text::clip`, so the cut falls inside the text of a
cause. `lookup::fold` names only the cause of the largest group of
resolvers: the line does not give the cause of the other 4. The cut hides
the cause that the user must act on (a TLS middlebox answers DNS over
HTTPS: `UnknownIssuer`).

The ask:

1. A cut never falls inside the text of a cause. To fit the bound, drop
   the detail of a cause at a part boundary (`: `) and keep its head
   (`TLS: invalid peer certificate: UnknownIssuer` keeps the issuer word),
   or name the cause by its class.
2. `fold` names each group of one cause once:
   `8 resolvers failed: 4 with CAUSE-A; 4 with CAUSE-B`. A group of one
   resolver names it.
3. The bound stays (podnet pins 300 bytes for each error line,
   `PodUtils/podnet:tests/error_words.rs`).
4. A test with the two lines above as rows: no `...` inside a cause, and
   each group of resolvers has its cause.

## Premise

- Read: the body of PodUtils/podnet#753; `crates/pod-dns/src/order.rs`
  (`resolve_in`, `fit`, `LINE`); `crates/pod-dns/src/lookup.rs` (`over`,
  `groups`, `fold`, `each`); `crates/pod-dns/src/way.rs` (`Way::lookup`
  gives a `String`, and podssh and `pod-services-watch` read it);
  `crates/pod-dns/src/resolver.rs` (`system` puts `system resolver: `
  before the error); `pod_core::text::clip`.
- Read: the text of a TLS failure comes from `pod_proxy::Missed::tls`:
  `TLS: ` and the words of `pod_tls::handshake_failure`, with a hint after
  `; ` for an unknown issuer.
- Read: `PodUtils/podnet:tests/error_words.rs` (each error line under 300
  bytes, with the words of podnet before the line of the dialer).
- Measured: the two rows with each cause whole and the form of ask 2 need
  217 and 233 bytes, more than `LINE`. So the cause of a row loses words at
  a part boundary to fit the bound.
- Not measured: the lines of podnet in its lab after the fix.

## Approach

1. `fold` gives `N resolvers failed: K with CAUSE; K with CAUSE`, each
   group once, the largest first; a group of one resolver is `1 with
   CAUSE`; a failure of no resolver (`out of time`) comes last, with no
   count. The one-group forms stay.
2. The failure of each source keeps its parts: its lead (the source and
   the count) and its causes. The DNS over HTTPS lookup gives this form to
   `resolve_in` in the crate; `Way::lookup` keeps its `String`.
3. `fit` makes the causes brief in steps until the line fits, the longest
   cause first in each step: (a) drop what follows the first `; ` (a
   hint, a list of names); (b) drop the middle parts between `: `, keep
   the head and the last part (`TLS: UnknownIssuer`); (c) keep the last
   part (the words of the system); (d) keep the head, the class of the
   cause (`TLS`). A lead and a source name stay. Only a line whose leads
   and classes do not fit is cut inside a cause, as the last resort.
4. `LINE` stays 160 bytes.
5. Tests: the two rows of the issue, with no `...` and each group with
   its cause; a plant that brings back the cut inside a cause.

## Prove

```sh
cargo test -p pod-dns --all-features --lib
cargo clippy -p pod-dns --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh dns-cause-cut-inside
```

## Done

2026-11-25. Commit: see `git log` for T-1392.

- `lookup::fold` gives `N resolvers failed: K with CAUSE; K with CAUSE`: each group of one cause once, the largest first (groups of one size in the order of the asking), a group of one resolver as `1 with CAUSE`, and a failure of no resolver (`out of time`) last with no count. One resolver in all is `1 resolver failed`. The one-group forms (`each of N resolvers failed: CAUSE`, `ADDRESS: CAUSE`, `CAUSE`) stay. Ask 2 reads "a group of one resolver names it" as the cause of that group: the address of a resolver stays out of the line (PodUtils/podnet#698).
- The new `crates/pod-dns/src/line.rs`: `Phrase` keeps the lead of a source (`system resolver: `, `DNS over HTTPS: 8 resolvers failed: `) apart from each cause and the lead of its group (`4 with `). `fit` moved there from `order.rs`, and it makes the causes brief in four steps at part boundaries (the Approach, step 3), the longest cause first in each step. `LINE` stays 160 bytes. `Way::lookup` and `Way::lookup_with` keep their `String`; the new crate-private `Way::lookup_in` gives the parts to `resolve_in`. `resolve_in` puts `system resolver: ` before the failure of the system resolver (before, `Resolver::system` did); the text is the same.
- The lines now: `could not resolve nothing.invalid: system resolver: Name does not resolve; DNS over HTTPS: 8 resolvers failed: 4 with TLS: UnknownIssuer; 4 with Address family not supported by protocol` (185 bytes) and `could not resolve example.com: system resolver: Try again; DNS over HTTPS: 8 resolvers failed: 4 with Address family not supported by protocol; 4 with Network is unreachable` (173 bytes). Ask 1 asks that `could not connect: Address family not supported by protocol` stays whole: with each cause whole, the failures of the first line have 233 bytes (the bound is 160), so the bound keeps the words of the system and drops `could not connect: `. A proxy that re-signs TLS for another name gives `4 with TLS` (its class): the words of the name do not fit.
- Tests in `crates/pod-dns/src/line/tests.rs`: `each_group_of_resolvers_keeps_its_cause_whole_in_the_bound` (the two lines of the issue as rows, with the words of `pod_proxy::Missed::tls` for `UnknownIssuer`, and a third row for a certificate of another name: the exact line, no `...`, under 200 bytes, two groups each with its cause), `a_cause_becomes_brief_at_a_part_boundary` and `the_leads_stay_and_only_a_cause_with_no_boundary_is_cut`. Changed for the new form: `the_failures_that_read_alike_are_said_once`, `a_name_that_does_not_resolve_gives_one_short_line` and `literals_and_pins_ask_nothing_and_a_failure_names_each_source`.
- `cargo test -p pod-dns --all-features`: 61 passed in the library, and each test target passes (live tests ignored). `cargo clippy -p pod-dns --all-targets` with and without `--all-features` and `-D warnings`, `cargo doc -p pod-dns --no-deps --all-features` with `RUSTDOCFLAGS="-D warnings"` and `cargo fmt --all --check`: each exits 0. `grep -rn "resolvers failed" crates/` finds `crates/pod-dns` only.
- Plants: the new `scripts/plants/dns-cause-cut-inside.plant` skips the brief steps, so the last resort cuts inside a cause: `each_group_of_resolvers_keeps_its_cause_whole_in_the_bound` fails with it. `dns-each-resolver-said-alone` and `dns-nxdomain-ends-the-lookup` take the new lines. `sh scripts/plant-each.sh --apply`: 0 stale. `sh scripts/plant-each.sh dns-cause-cut-inside dns-each-resolver-said-alone dns-nxdomain-ends-the-lookup`: 3 caught.
- Not measured: the lines of podnet in its lab.

# T-1393: `pod-proxy`: a proxy at a command that does not exist floods the stderr of the process, gives a wrong cause and is started again for each dial (PodUtils/podnet#754)

**Source:** PodUtils/podnet#754 (COORD-124 of podnet, PodUtils/podnet@T-580; author COLLABORATOR)
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podnet measured a proxy at a command that does not exist with podcrates
`v0.84.0`:

```
$ podnet bench --duration 1 --proxy "http+exec:/nonexist/prog" https://example.com/
sh: 1: /nonexist/prog: not found
... (2430 lines of the same text in 1 s)
podnet: bench: no request worked: GET https://example.com/: example.com:443 through the proxy <hidden> ...: the proxy exec:<hidden> ... did not answer as its protocol says: the connection closed before the response ended
```

- `ChildIo::spawn` gives the command the stderr of the process
  (`Stdio::inherit`), so each try writes the line of `sh` to the terminal.
- A command that exits before its first byte gives "did not answer as its
  protocol says: the connection closed before the response ended". The
  cause (the command is not found, exit 127) is not in the failure.
- `Proxy::secret_parts` of an exec spec gives the whole command, so a
  consumer that hides each secret part hides the program word that the
  label shows (`exec:WORD ...`).

The ask:

1. `ChildIo` takes the stderr of the command through a pipe and keeps its
   last bytes (a bound, for example 512). The stderr does not reach the
   stderr of the process.
2. A command that exits before it writes a byte gives a failure at the
   stage `Proxy`, class `Unavailable`: `the proxy command WORD exited
   STATUS before it answered: LAST-STDERR-LINE`. Exit 126 and 127 of `sh`
   are named (cannot run, not found).
3. A command that exited 126 or 127 is not started again for each
   connection: the next dials of the same `Proxy` within a short time (or
   for the process) give the same failure at once.
4. `secret_parts` of an exec spec gives the words after the program word
   (and each word with `=` or `@`), not the program word, so
   `exec:/nonexist/prog ...` stays readable. A program word with `@` or
   `=` stays secret.
5. A test with `http+exec:/nonexist/prog`: one failure with the cause, no
   line on the stderr of the process, and one start of the command for
   many dials.

## Premise

- Read: the body of PodUtils/podnet#754;
  `crates/pod-proxy/src/stream.rs` (`ChildIo`, `open_proxy`),
  `crates/pod-proxy/src/connect.rs` (`connect_via`, `exchange`),
  `crates/pod-proxy/src/socks5.rs` (`attempt`, `failure`),
  `crates/pod-proxy/src/proxy.rs` (`command_word`, `carrier_text`),
  `crates/pod-proxy/src/proxy/parse.rs` (`secret_parts`),
  `crates/pod-proxy/src/error.rs` (`DialError`).
- Read: the HTTP and SOCKS5 dials open the stream with `open_proxy` and
  then read the answer; an exec command that exits closes its stdout, and
  the read of the answer ends early. No code reads the exit of the command
  after a failed exchange.
- Read: `codegraph.py similar` finds no bounded tail of a stream in a
  shared crate (`pod-core::process` keeps the whole output of a run, and
  `pod-term::grammar::ring::Ring` keeps the bytes from a boundary of the
  terminal grammar).
- T-441 (GitHub #120, podswarm) asks for `ChildIo::spawn_args` with no
  shell, a stderr pipe, `take_stderr` and a wait future. This entry adds
  the stderr pipe with a kept tail only, for each `ChildIo`; `spawn_args`,
  `take_stderr` and the public wait future stay in T-441. T-441 then
  builds on the pipe of this entry: `take_stderr` gives the pipe to the
  caller in place of the tail.
- Not measured: a run of podnet with the fix; a run on Windows
  (`cmd.exe` gives 9009 for a command that it does not find).

## Approach

1. `ChildIo` pipes the stderr of the command. A task of the runtime reads
   it and keeps its last `STDERR_KEPT` (512) bytes. A flag records the
   first byte on stdout.
2. After a failed exchange on a `Stream::Exec` (HTTP and SOCKS5), when the
   command gave no byte, wait a short bound for its exit and the end of
   its stderr. A command that exited gives the new `DialError::ProxyExited`
   (stage `Proxy`, class `Unavailable`): `the proxy command WORD exited
   STATUS before it answered: LINE`, with 126 "cannot run" and 127 "not
   found" (9009 "not found" on Windows), and the last line of its stderr
   made safe with `one_line`.
3. A command that exited 126 or 127 is held for a time (`EXEC_HOLD`)
   by its command line in a map of the process: each `open_proxy` of the
   same command in the hold gives the same failure and starts no process.
4. `secret_parts` of an exec spec: the text after the program word, and
   each word with `=` or `@`; the whole command and spec when no program
   word shows (`command_word` gives none).
5. Move `ChildIo` to its own file (`stream.rs` grows past 300 lines).
6. Tests: a dial of `http+exec:/nonexist/prog` gives the failure with the
   cause and the stage and class; a test that runs itself again as a child
   process finds no byte on the stderr of that child; a command that counts
   its starts runs one time for 20 dials; a `ChildIo` keeps only the last
   bytes of a long stderr; the secret parts. A plant brings back the
   inherited stderr and the start for each dial.

## Prove

```sh
cargo test -p pod-proxy --all-features
cargo test -p pod-proxy --all-features --test exec_exit
cargo clippy -p pod-proxy --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh proxy-exec-stderr-inherited proxy-exec-started-each-dial proxy-exec-assignment-shown
```
## Done

2026-11-25. Commit: see `git log` for T-1393. Each ask of PodUtils/podnet#754 is in `pod-proxy`:

1. `ChildIo` moved to `crates/pod-proxy/src/child.rs` (`pod_proxy::ChildIo` and `pod_proxy::stream::ChildIo` stay). It pipes the stderr of the command; a task of the runtime reads it and keeps its last `STDERR_KEPT` (512) bytes (`ChildIo::stderr_tail`). Nothing reaches the stderr of the process. `ChildIo::answered` is true after the first byte on the stdout. `spawn` outside a tokio runtime is an error of I/O.
2. A failed HTTP or SOCKS5 exchange on a command that wrote no byte waits at most 2 s (and not past the deadline of the dial) for its exit and the end of its stderr. A command that exited gives the new `DialError::ProxyExited { word, status, said }`, stage `Proxy`, class `Unavailable`: "the proxy command /nonexist/prog exited 127 (not found) before it answered: sh: 1: /nonexist/prog: not found". 126 is "cannot run", 127 "not found", 9009 "not found" on Windows, a signal "by signal N"; `said` is the last line of the kept stderr that is not blank, made safe with `one_line`. A command that does not exit keeps the error of the exchange.
3. A command that exited 126 or 127 (9009 on Windows) is held by its command line for `EXEC_HOLD` (10 s) in a map of the process: each `open_proxy` of the same command in the hold gives the same failure and starts no process.
4. `Proxy::secret_parts` of an exec spec gives the text after the word that the label shows and each word with `=` or `@`; the whole command and the spec when the label shows no word (a program word with `@`). `http+exec:/nonexist/prog` has no secret part.

How this relates to T-441 (GitHub #120, podswarm): this entry adds the stderr pipe with a kept tail to each `ChildIo`, and a private wait for the exit. `spawn_args` (no shell), `take_stderr` and a public wait future stay in T-441; `take_stderr` can give the pipe of this entry to the caller in place of the tail.

Tests: the new target `crates/pod-proxy/tests/exec_exit.rs` (7 tests): `a_command_that_is_not_found_gives_its_cause` (`http+exec:/nonexist/prog`: the variant, the text, the stage and class, the same failure for the next dial), `a_socks5_command_that_is_not_found_gives_its_cause`, `a_command_that_exits_gives_the_last_line_of_its_stderr` (300 lines on stderr, exit 3, no hold), `a_command_that_is_not_found_starts_once_for_many_dials` (20 dials, 1 start), `the_stderr_of_a_command_does_not_reach_the_process` (the test binary runs itself again with `exec_exit_child`, 6 dials of commands that write to stderr, and its stderr holds none of their lines), and `a_child_keeps_the_last_bytes_of_its_stderr`. Unit tests: `child::tests::the_tail_keeps_the_last_bytes_only`, `child::tests::an_exit_of_the_shell_is_named`; `error::tests::each_error_has_its_stage_and_class_and_stays_the_cause` and `proxy::tests::the_secret_parts_of_a_url` take the new cases. On the code before, the target does not compile (no `ProxyExited`, `STDERR_KEPT`); the plants prove each behavior.

Plants: `scripts/plants/proxy-exec-stderr-inherited.plant` (the stderr inherited again: `the_stderr_of_a_command_does_not_reach_the_process` fails) and `scripts/plants/proxy-exec-started-each-dial.plant` (`EXEC_HOLD` zero: `a_command_that_is_not_found_starts_once_for_many_dials` fails); `scripts/plants/proxy-exec-assignment-shown.patch` takes the `pub(crate)` of `command_word`. `sh scripts/plant-each.sh proxy-exec-stderr-inherited proxy-exec-started-each-dial proxy-exec-assignment-shown`: 3 caught, 0 missed or stale; `sh scripts/plant-each.sh --apply`: 0 stale.

Commands: `cargo test -p pod-proxy --all-features` passes (27 targets, 238 tests); the target `exec_exit` ran 5 times with no failure. `cargo clippy -p pod-proxy --all-targets --all-features -- -D warnings`, `cargo fmt --all --check` and `cargo doc -p pod-proxy --no-deps --all-features` with `RUSTDOCFLAGS="-D warnings"` exit 0. The crates that name `DialError` (`pod-broker`, `pod-cloudflare`, `pod-dns`, `pod-egress`, `pod-relay`, `pod-services-watch`, `pod-warp`, `pod-ws`) pass `cargo check --all-targets --all-features`; `cargo test -p pod-egress -p pod-ws --all-features` passes (415 tests); `quick_tunnel_standin_goes_through_an_exec_proxy` of `pod-cloudflare` (an exec proxy) passes. No crate of the workspace but `pod-proxy` calls `secret_parts` or `ChildIo`.

For the hand-off to podnet: the new `DialError::ProxyExited`, `ChildIo::{stderr_tail, answered}`, `STDERR_KEPT`, `EXEC_HOLD`; `secret_parts` of an exec spec no longer hides the program word. The last line of the stderr can hold words of the command: podnet hides `secret_parts` in it, as in each line. Not measured: a run of podnet with the fix, and a run on Windows.

# T-1396: `pod-ws`: `ConnectError::Ended`, a final end of a stream with no relay and no HTTP, shown in its own words (PodUtils/podssh#359)

**Source:** PodUtils/podssh#359 (COORD-149 of podssh, PodUtils/podssh@T-905; author MEMBER)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

On a carrier road of podssh there is no relay. When the stream of a
carrier ends and cannot start again, the glue of podssh returns
`ConnectError::Refused { status: 410, body }`, so that the end is final
and no new leg is tried (PodUtils/podssh:crates/podssh-relay/src/serve/reverse/carrier.rs).
The `Display` of `Refused` then says "the relay refused the session: HTTP
410: the carrier dns:FILE ended, and a stream that this end did not start
has one life". No relay and no HTTP took part, so the line is not true.
podssh saw it in its test of `--carrier dns:FILE` over DNS over HTTPS; the
line of the carrier before it named the real cause ("the handshake with
t.example:53 took more than 20s").

The ask: a variant of `ConnectError` that is final as `Refused { 404 |
410 }` is, with a class that keeps the exit code 69 (the end of a stream
is out of reach); that is not retried where a `Dial` error is; and whose
`Display` is its own words alone (for example `Ended(String)`). podssh
then returns it from `start_again` of its carrier, and its test checks
that the line has no word of a relay or of HTTP.

## Premise

- Read: the body of PodUtils/podssh#359; `crates/pod-ws/src/client.rs`
  (`ConnectError`, its `Display` and `stage_and_class`);
  `crates/pod-core/src/failure.rs` (`Class::exit_code`: `NotFound` is 66,
  `Unavailable` is 69); each reader of `ConnectError` in the workspace
  (`grep -rn ConnectError crates/`).
- `ConnectError` is not `non_exhaustive`. The exhaustive matches of the
  workspace: `Display` and `stage_and_class` (`pod-ws`),
  `OpenError::another_host_may_help` (`crates/pod-relay/src/open.rs`)
  and `failures::reason` (`crates/pod-relay/src/failures.rs`).
- The decisions of a new try that read a `ConnectError`:
  `another_host_may_help`, `refused_for_good` of the forward layer
  (`crates/pod-relay/src/forward_layer/client.rs`), `decisive` of the
  QUIC road (`crates/pod-relay/src/quic_road/mod.rs`) and the loop of a
  node (`crates/pod-relay/src/reverse/node.rs`).
- The consumers (shallow clones of `main`): podssh and podnet match
  `ConnectError` with a wildcard arm at each site (podssh:
  `failed` of `keys_url.rs` and of `shadowsocks/subscription.rs`,
  `masked_error` of `podssh-ws/src/access.rs`, `is_final` of
  `layered.rs`; podnet: `failed` of `src/ws.rs`, `connect_error` and
  `way_refused` of `src/relay_reverse.rs`, `next` of
  `src/relay_reverse/resume.rs`). podvm does not name `ConnectError`. A
  new variant breaks no build of a consumer.
- Not measured: a run of podssh with the new variant.

## Approach

1. Add `ConnectError::Ended(String)`: `Display` is the string alone;
   `stage_and_class` is `(Stage::Session, Class::Unavailable)`, exit code
   69 in `pod-core` and in the table of podssh; `cut` is none.
2. `Extra::masked` masks its words, as the words of the other variants.
3. Each decision of a new try in `pod-relay` takes it as final: no other
   host, no new link of the forward layer, the end of the race of the
   QUIC road, and `Exit::Unusable` of a node, where a `Dial` error tries
   again.
4. Tests: the line has the words alone (no "relay", no "HTTP"), the
   stage and the class, and each decision is final. A plant makes the
   variant a word of a relay and a try again, and a test fails.
5. The README of `pod-ws` names the variant.

## Prove

```sh
cargo test -p pod-ws --all-features
cargo test -p pod-relay --all-features
sh scripts/plant-each.sh ws-ended-shown-as-a-refusal relay-ended-tried-at-another-host relay-node-ended-connects-again
```

## Done

2026-11-25. Commit: see `git log` for T-1396.

Result: `ConnectError::Ended(String)` of `pod-ws`. Its `Display` is the
words alone; `stage_and_class` is `(Stage::Session,
Class::Unavailable)`, exit code 69 (`Class::NotFound` is 66 in
`pod-core`, so it does not keep 69 there); `cut` is none;
`Extra::masked` masks its words. In `pod-relay`:
`another_host_may_help` is false and `failures::reason` is none;
`refused_for_good` of the forward layer and `decisive` of the QUIC road
take it; a node ends with `Exit::Unusable(words)` and opens no second
socket. The README of `pod-ws` names the variant, its test and its
plant, and the step of podssh in its adoption map.

Tests: `client::ended_tests::an_ended_stream_is_shown_in_its_own_words`
(no "relay", no "HTTP", no "410"),
`client::ended_tests::an_ended_stream_is_out_of_reach_with_exit_code_69`,
the mask in `headers::tests::a_value_quoted_back_is_masked_and_the_status_stays`
(`pod-ws`); `open::tests::an_ended_stream_stops_the_failover` (a dial
tries the next host, `Ended` does not),
`forward_layer::client::tests::a_refusal_that_a_new_link_gets_again_ends_the_session`,
`quic_road::tests::only_the_relay_s_answer_ends_the_race`, and `tests/reverse_ended.rs`
(`an_ended_stream_ends_the_node_with_its_own_words_and_no_second_socket`:
a carrier's door that gives `Ended` is opened one time).

Plants: `scripts/plants/ws-ended-shown-as-a-refusal.plant` (the words
of a relay and of HTTP 410), `scripts/plants/relay-ended-tried-at-another-host.plant`
(`another_host_may_help` true) and
`scripts/plants/relay-node-ended-connects-again.plant` (the arm of the
node removed): 3 caught, 0 missed or stale. The patch of
`scripts/plants/relay-t643-426-reconnects.plant` is made again on the
new `node.rs`; `sh scripts/plant-each.sh --apply`: 0 stale.

Commands: `cargo test -p pod-ws --all-features` passes (18 targets, 170
tests); `cargo test -p pod-relay --all-features` passes (55 targets,
517 tests); `cargo clippy -p pod-ws -p pod-relay -p pod-egress -p
pod-piping -p pod-iroh -p pod-services-watch --all-targets
--all-features -- -D warnings` and `cargo fmt --all --check` exit 0.

For the hand-off: `ConnectError` is not `non_exhaustive`, and podssh and
podnet match it with a wildcard arm at each site; podvm does not name
it. No build of a consumer breaks. podssh returns `Ended(body)` from
`start_again` of its carrier and adds `ConnectError::Ended(_)` to
`is_final` of `layered.rs`; its `masked_error` (`podssh-ws/src/access.rs`)
can mask the words too. podnet's `dial_again` and `next` of
`relay_reverse/resume.rs` try `Ended` again, but no road of podnet makes
one. Not measured: a run of podssh with the variant.

# T-1409: `pod-tls`: a refused certificate reaches the user in rustls's `Debug` names (`Other(OtherError(CaUsedAsEndEntity))`)

**Source:** PodUtils/podssh#362 (COORD-152 of podssh), ask 4; PodUtils/podssh@T-944; author MEMBER
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The ask of podssh: "`pod-tls` `src/hint.rs` (`handshake_failure`, `cause`). Keep one table of plain words for each rustls `CertificateError` and each webpki `Error`. Today `CaUsedAsEndEntity` reaches the user as `Other(OtherError(CaUsedAsEndEntity))`. podssh keeps such a table in `PodUtils/podssh:crates/podssh-ws/src/tls_words.rs` for now."

rustls's `Display` of a `CertificateError` writes each variant with no fields as its `Debug` name, and each error of rustls-webpki that it does not map as `Other(OtherError(NAME))`. `handshake_failure` and `cause` pass that text to the user.

## Premise

- Read: PodUtils/podssh#362; podssh's `PodUtils/podssh:crates/podssh-ws/src/tls_words.rs` at `ec33fd8b`; `crates/pod-tls/src/hint.rs`; `CertificateError` of rustls 0.23.46 (`src/error.rs`, its `Display`) and `Error` of rustls-webpki 0.103.16 (`src/error.rs`), and rustls's `pki_error`, which maps some webpki errors to its own and gives the others in `Other`. Both enums are `non_exhaustive`.
- Not measured: the line of podssh with its table removed.

## Approach

1. `pod_tls::CERTIFICATE_WORDS`: each `Debug` name of the two enums at the versions of `Cargo.lock`, and its words. `certificate_name_words(name)`.
2. `certificate_words(&CertificateError)`: the table's words of the name, or of the webpki name in `Other`; rustls's own words of a variant with fields (a name, a time); the words of another error in `Other` (a refusal of `peer`); only a name that the table does not know is said by its name, the last resort.
3. `plain_certificate(text)`: the `Debug` name after "invalid peer certificate: " in words, with its fields, for a wrapper that hides the type.
4. `handshake_failure` and `handshake_error` take the type first, then the text; `cause` and `handshake_hint` read the names and the words.
5. Tests: each variant of the two enums that can be built (all of them at these versions) is in the table and is said with no `Debug` name, by type and by text.

## Prove

```sh
cargo test -p pod-tls --all-features
sh scripts/plant-each.sh tls-certificate-words-debug-name
```

## Done

2026-11-26. `pod_tls::CERTIFICATE_WORDS` gives words to each `Debug` name of rustls 0.23.46's `CertificateError` and of rustls-webpki 0.103.16's `Error`; `certificate_name_words`, `certificate_words(&CertificateError)` (the webpki name in `Other` too; rustls's own words of a variant with fields; the words of another error in `Other`, as a refusal of `peer`; a name that the table does not know is said by its name, the last resort) and `plain_certificate(text)` (`src/cert_words.rs`). `handshake_failure` and `handshake_error` take the type first, then the text; `cause` and `handshake_hint` read the names and the words. `CaUsedAsEndEntity` is now "the certificate of a CA, served as the server's own: the server must serve a certificate that its CA signed"; `UnknownIssuer` is "a certificate that no trusted CA signed". Tests: `cert_words::tests::each_certificate_error_of_rustls_is_said_in_words` and `cert_words::tests::each_error_of_webpki_is_said_in_words` (each variant at these versions, all of which can be built), `cert_words::tests::a_ca_used_as_the_server_s_certificate_is_said_in_words`, `cert_words::tests::fields_go_and_an_unknown_name_is_kept`, `hint::tests::a_refused_certificate_is_said_in_words_by_type_and_by_text` (before the fix the text held `Other(OtherError(CaUsedAsEndEntity))`). The tests of `pod-tls` and `pod-dns` that read `UnknownIssuer` read the words. `cargo test -p pod-identity -p pod-iroh -p pod-tls --all-features`: 298 passed, 0 failed, 7 ignored; `cargo test -p pod-dns -p pod-proxy --all-features`: 323 passed, 0 failed, 5 ignored; `cargo clippy` of the three with `--all-targets --all-features -- -D warnings`: 0; plant `tls-certificate-words-debug-name`: caught. Commit: see `git log` for T-1409.

# T-1474: `pod-dns`: after the plain certificate words of T-1409, the line of a name that does not resolve shortens the second cause to "could not connect"

**Source:** T-1409 (a finding of its merge); PodUtils/podnet#753 (T-1392).
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

T-1409 gives a refused certificate plain words in `pod-tls` ("a
certificate that no trusted CA signed", 39 bytes, where the line of T-1392
had "TLS: UnknownIssuer", 18 bytes). The failures of the sources of
`pod-dns` must fit `order::LINE` (160 bytes), so the first row of the
test `line::tests::each_group_of_resolvers_keeps_its_cause_whole_in_the_bound`
now reads "4 with a certificate that no trusted CA signed; 4 with could not
connect": the cause of the second group lost the words that podnet asked
to keep ("Address family not supported by protocol", PodUtils/podnet#753,
ask 1). podnet pins 300 bytes for each error line of its own.

## Premise

- Read: `crates/pod-dns/src/line/tests.rs` (the rows), `order::LINE`.
- Not read: the longest prefix that the line of podnet adds before the text
  of `pod-dns` ("could not resolve NAME: "; a name has at most 253 bytes);
  whether another consumer pins the length of the line.

## Approach

1. Measure the head of the line of each consumer of `pod-dns` (podnet,
   podssh).
2. Either raise `LINE` so that the two causes of the first row fit whole
   (about 200 bytes) while the line of podnet stays within its 300 bytes
   for a name of usual length, or give the shortening steps of `line::fit`
   a step that keeps the last part of each cause before it keeps the head
   ("could not connect: Address family not supported by protocol" keeps
   "Address family not supported by protocol").
3. The row test asks for each cause in its own words again.

## Prove

```sh
cargo test -p pod-dns --all-features line
```

## Done

2026-11-26. Commit: see `git log` for T-1474.

- Measured heads (podnet at `8b5e7d01`, read, not run): `connect` writes `podnet: connecting to HOST:PORT: ` before the line of the dialer (`src/egress.rs`, `failed`), 28 bytes and the name for the port 443; `bench` writes `podnet: bench: no request worked: GET http://HOST/: connecting to HOST:80: ` (podnet's T-575), 67 bytes and the name two times. podssh writes `could not resolve HOST: ` before the failures and pins no length.
- The bound counts the name (call C973): the line of the dialer (`could not resolve HOST: ` and the failures) has at most 206 bytes (`order::LINE`), and the failures keep at least 112 bytes (`order::LEAST`, the leads and the classes of the causes). `resolve_in` takes the host; `order::most(host)` gives the bound of `fit`. The shortening steps of `line::fit` do not change: they keep the last part of a cause before its head already; the first row lost its words to the bytes.
- The two rows of PodUtils/podnet#753 now:
  - `could not resolve nothing.invalid: system resolver: Name does not resolve; DNS over HTTPS: 8 resolvers failed: 4 with a certificate that no trusted CA signed; 4 with Address family not supported by protocol` (206 bytes)
  - `could not resolve example.com: system resolver: Try again; DNS over HTTPS: 8 resolvers failed: 4 with Address family not supported by protocol; 4 with could not connect: Network is unreachable` (192 bytes)
- A name of 63 bytes with the failures of the first row: `could not resolve NAME: system resolver: Name does not resolve; DNS over HTTPS: 8 resolvers failed: 4 with TLS; 4 with could not connect` (195 bytes); with podnet's words of `connect` and a port of 5 digits, 288 bytes.
- For podnet (the hand-off): the `bench` line names the host three times, so with the failures at the bound a name of 15 bytes gives 303 bytes; `connecting to HOST:PORT: ` before `could not resolve HOST` says the host again and can go at the stage `dns`.
- Tests: `line::tests::each_group_of_resolvers_keeps_its_cause_whole_in_the_bound` (four rows: each cause whole, the bound, podnet's line under 300 bytes), `line::tests::a_longer_name_leaves_fewer_bytes_to_the_failures`; `lookup::tests::a_name_that_does_not_resolve_gives_one_short_line` measures against `order::LINE`.
- Plants: the new `dns-bound-ignores-the-name` gives each name the bound of an empty name, and the row test fails; `dns-cause-cut-inside` applies with no change.
- README of `pod-dns`: the bound, and the step of the head in plain words.

# T-1504: `live.yml` 45797952128: the upload of temp.sh answered HTTP 500

**Source:** the scheduled run 45797952128 of `live.yml` at `85dbecc` (2026-11-26, job `live`).
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`crates/pod-services-watch/tests/file_host_live.rs`
(`a_file_goes_up_and_down_through_each_file_host`) failed: "the file hosts
that failed: ["temp-sh"]"; "temp-sh: the upload answered HTTP 500" (an
nginx page, `nginx/1.30.7`); "file hosts: 2 ran, 1 failed". The other host
held. A 5xx is an answer of the host, not a failure of the client, and the
record has no earlier 500 of temp.sh (T-1034: 429 of the watch from a
runner; the live runs of 2026-11-13 held).

## Premise

- Read: the log of the failed step of the job `live`.
- Not read: the next scheduled `live.yml` run; whether the upload of
  temp.sh answers 500 to each client or to a runner of GitHub alone.

## Approach

1. Read the next scheduled `live.yml` run. When temp.sh holds, the 500 was
   a fault of the host at that time: close this entry with the run.
2. When it answers 5xx again, measure one upload from a runner by a
   dispatch of `live.yml`, read the page of the host, and decide by the
   rules of the live calls (`docs/live-calls.md`): the host leaves the
   list of the live test, or the test takes a 5xx of a host as a skip
   with its words (as a watch takes a first no answer, call C153).

## Prove

```sh
cargo test -p pod-services-watch --all-features
```

# T-1431: `pod-proxy`: a proxy of the scheme `https`, TLS to the proxy with the caller's trust and then CONNECT, in `Dialer` and in each dial (PodUtils/podnet#779, ask 1)

**Source:** PodUtils/podnet#779 (COORD-134 of podnet), ask 1; PodUtils/podnet@T-126; author MEMBER
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podnet takes `https://[USER@]HOST[:PORT]` and `wstunnel:` as networks of
its registry, through `pod_egress::via` and `pod_egress::wstunnel`. The
proxy of the process (`--proxy https://HOST`, `HTTPS_PROXY=https://HOST`)
is still refused: that dialer is `pod_proxy::Dialer`, and its `Proxy` has
no TLS hop to the proxy itself. The connection to the proxy is cleartext;
TLS starts only after the CONNECT. `Proxy::parse` refuses the scheme:
"https:// proxies (TLS to the proxy) are not supported".

The ask: a `Proxy` of the scheme `https`
(`https://[USER[:PASS]@]HOST[:PORT]`, the port 443 by default): TLS to the
proxy with the caller's trust, then CONNECT inside that TLS, with the Basic
of the URL as for `http`; in `Dialer` and in each dial, so that each road
of a consumer (podnet's tunnel, relay, WARP, update) takes an HTTPS proxy
of the process. podnet takes it with the next tag (PodUtils/podnet@T-614).

## Premise

- Read: `crates/pod-proxy/src/proxy/parse.rs` (the schemes, the refusal of
  `https`, `secret_parts`), `crates/pod-proxy/src/env.rs` (the readers take
  `Proxy::parse`), `crates/pod-proxy/src/stream.rs` (`open_proxy` by the
  carrier), `crates/pod-proxy/src/connect.rs` (the CONNECT, Basic, Digest
  on a new connection, the errors at the stage `Proxy`),
  `crates/pod-proxy/src/dial.rs` and `crates/pod-proxy/src/blocking.rs`.
- Read: `pod_egress::via::Client::tls` (`crates/pod-egress/src/via/mod.rs`)
  makes a TLS hop to a proxy: the configuration of the trust in the
  caller's `pod_tls::Context`, the ALPN, the SNI of the proxy host, the
  bound, and the refusal as `ProxyUnreachable` with the words of
  `pod_tls::handshake_failure`. `pod-egress` depends on `pod-proxy`, so the
  lowest crate of both is `pod-proxy`.
- Read: `pod_proxy::Stream` and `pod_proxy::blocking::Stream` are enums
  that are not `non_exhaustive`; `ProxyKind` too. A new variant breaks a
  consumer's exhaustive match.
- A `Dialer` has no TLS context: the provider and the roots are the
  caller's (`pod_tls::Context`).
- Not measured: a run of podnet with an HTTPS proxy.

## Approach

1. `ProxyKind::Https`: the scheme `https`, the default port `HTTPS_PORT`
   (443). `https+unix:` and `https+exec:` are refused: TLS checks the name
   of the host, and a socket or a command has none.
2. `pod_proxy::hop::tls`: the TLS hop to a proxy over a stream that the
   caller holds, moved from `pod_egress::via::Client::tls`; `via` calls it.
   A refused handshake is `ProxyUnreachable` (stage `Proxy`) with the words
   of `pod-tls`; a time out is a `Timeout` at the stage `Proxy`.
3. `Dialer::with_proxy_tls(context, trust)`: the TLS of an `https` proxy.
   With none, an `https` proxy is a `BadProxy` that says so. `open_proxy`
   makes TCP and then the hop, offering `http/1.1`; the CONNECT and its
   Basic or Digest go inside. `Stream::Tls` and
   `blocking::Stream::Tls` carry the stream.
4. Tests against a stand-in TLS forward proxy on the loopback with a test
   CA: a dial through it, a wrong certificate refused with its words, Basic
   inside the TLS only (a recorder of the bytes between the dialer and the
   proxy), `HTTPS_PROXY=https://...` read by the env reader. A plant makes
   the hop cleartext.

## Prove

```sh
cargo test -p pod-proxy --all-features
cargo test -p pod-proxy --all-features --test https_proxy
cargo test -p pod-egress --all-features --test via
cargo clippy -p pod-proxy -p pod-egress --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh proxy-https-hop-cleartext
```

## Done

2026-11-26. Commit: see `git log` for T-1431.

- `ProxyKind::Https` (scheme and name `https`, request `CONNECT`) and
  `proxy::HTTPS_PORT` (443): `Proxy::parse` takes
  `https://[USER[:PASS]@]HOST[:PORT]`; `https+unix:` and `https+exec:` are
  refused ("an https:// proxy is on TCP alone: TLS checks the name of its
  host, and a Unix socket or a command has none; ..."). Each reader of a
  spec takes it: `Environment::read` (`HTTPS_PROXY=https://...`), `detect`,
  `parse_trusted`. The words of an unknown scheme name `http:// or https://`.
- `pod_proxy::hop::tls` (`crates/pod-proxy/src/tls_hop.rs`) and
  `ProxyTls { context, trust }`: the TLS hop to a proxy, moved from
  `pod_egress::via::Client::tls`, which now calls it (one copy). A
  configuration that the trust cannot give is `BadProxy`; a time out is
  `Timeout` at the stage `Proxy`; the alert `no_application_protocol` is
  `ProxyProtocol` ("it did not choose HTTP/2 (h2) by ALPN, which was asked
  for: ..."); each other refusal is `ProxyUnreachable` with `TLS: ` and the
  words of `pod_tls::handshake_failure`.
- `Dialer::with_proxy_tls(context, trust)`: `open_proxy` makes TCP, then the
  hop for the proxy's host with ALPN `http/1.1`; the CONNECT with its Basic
  (and a Digest answer on a new connection) goes inside the TLS. With no TLS
  given, a dial through an `https` proxy is `BadProxy`: "https://HOST:PORT is
  reached over TLS, and this dial has no TLS context for a proxy". New
  `Stream::Tls` and `blocking::Stream::Tls` (`blocking::TlsStream`: the
  session of rustls over the standard socket, with each byte it holds);
  `Dialer::tcp` refuses it ("... is reached over TLS (https://), and this
  caller takes a plain TCP connection only"). The decision word of an
  observer is `https`; `names_inside` is true.
- Tests: `crates/pod-proxy/tests/https_proxy.rs` against the stand-in of
  T-1432 (`pod_egress::standin::via`, a path-only dev-dependency of
  `pod-proxy` with the feature `standin`; `scripts/check-publish-order.py`
  finds no cycle): `a_dial_through_an_https_proxy_carries_the_target`,
  `a_wrong_certificate_is_refused_with_the_words_of_pod_tls`,
  `the_basic_of_an_https_proxy_goes_inside_the_tls_only` (a recorder of the
  bytes in the open: the first is 0x16, and no CONNECT, header, Basic or
  password), `https_proxy_of_the_environment_is_an_https_proxy`,
  `the_blocking_face_carries_a_stream_through_an_https_proxy`; the unit
  tests `proxy::tests::the_schemes` and
  `tls_hop::tests::a_protocol_of_alpn_is_named_with_its_version`.
- Plant: `scripts/plants/proxy-https-hop-cleartext.plant` (the hop stays
  cleartext when TLS is given; the test of the bytes in the open fails):
  `sh scripts/plant-each.sh proxy-https-hop-cleartext`: 1 caught.
- Commands: `cargo test -p pod-proxy -p pod-egress --all-features`: 491
  passed, 0 failed. `cargo clippy -p pod-proxy -p pod-egress --all-targets
  --all-features -- -D warnings` and `cargo fmt --all --check`: no finding.
  `sh scripts/plant-each.sh --apply`: 0 stale.
- Findings: T-1433 (`pod-iroh` gives iroh an `https` proxy by its address)
  and T-1434 (`pod-relay` dials a reverse target with `Dialer::tcp` only).
- For the consumers: a consumer that dials through the proxy of a user or
  of an environment calls `Dialer::with_proxy_tls` with its TLS context and
  trust; a match of `pod_proxy::Stream`, `blocking::Stream` or `ProxyKind`
  takes the new variants. Not measured: a run of a consumer through a real
  HTTPS proxy.

# T-1680: `pod-proxy`: a TLS peer that says nothing gives `Stage::Connect` in place of `Stage::Tls` (PodUtils/podnet#800, ask 1)

**Source:** PodUtils/podnet#800 (COORD-142 of podnet, from its QA of v0.4.0-beta.21, PodUtils/podnet@T-625 and PodUtils/podnet#791), ask 1.
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

In `crates/pod-proxy/src/client.rs`, `within()` and `open_tls()` use the
same `request.timeout`. After the TCP connect, the outer `within()` ends
before `pod_tls::tls_over`, so a TLS peer that says nothing gives
`Stage::Connect` in place of `Stage::Tls`. The ask: track the step that
runs, or bound `tls_over` inside `within()`, so that `Client::send` gives
`Stage::Tls` and `Class::Timeout`. podnet keeps a local fix.

## Premise

- Read: the body of PodUtils/podnet#800.
- Not read: `crates/pod-proxy/src/client.rs`.

## Approach

A test with a TCP peer that accepts and says nothing: the stage is `Tls`.
Fix the bound. Answer PodUtils/podnet#800 with the tag.

## Prove

```sh
cargo test -p pod-proxy --all-features
```

## Done

2026-12-02, commit a034a99 (and the next commit of `pod-proxy`: a
limit under one second says its milliseconds). `Client::send` and
`Client::send_streamed` keep a record of the step that runs
(`client/step.rs`: a task-local stage, and a dial that marks `Tls` after it
connected, also inside `pod_tls::ech::open`). When the time limit of the
request ends, the failure takes that stage: a TLS peer that says nothing
gives `Stage::Tls`, `Class::Timeout` and "METHOD URL: the TLS handshake did
not end in N s"; the dial and the exchange keep `Stage::Connect` and "no
answer in N s". Test `a_silent_tls_peer_ends_at_the_stage_of_tls`
(`crates/pod-proxy/tests/fetch.rs`): before the fix it failed with
`left: (Connect, Timeout), right: (Tls, Timeout)`. Plant
`proxy-silent-tls-at-connect` is caught (run by hand).
`cargo test -p pod-proxy --all-features`: each target passed.

# T-1686: `pod-services`: a service and a watch of the kind `irc` (PodUtils/podnet#803, ask 1)

**Source:** PodUtils/podnet#803 (COORD-145 of podnet, PodUtils/podnet@T-368 and PodUtils/podnet#489), ask 1.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet reads the verified dates of the third-party roads from
`pod-services` (`shiftr-mqtt`, `syncthing-relay`, `ppng-piping`,
`magic-wormhole-transit`), with no host name of its own. `irc` has no
entry. The ask: a service and a watch of `kind = "irc"`.

## Premise

- Read: the body of PodUtils/podnet#803.
- Not read: the IRC servers that podnet uses; a watch kind that fits IRC.

## Approach

Ask podnet for its IRC servers when the body does not name them; add the
service files and a watch kind that reads the banner of an IRC server.
Answer PodUtils/podnet#803 with the tag.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

2026-12-02, commit `00bf951`. `pod-services`: the service `ergo-testnet` of
the kind `irc` (`services/ergo-testnet.toml`): `plain` (`tcp`,
`testnet.ergo.chat:6667`, the endpoint that podnet's `irc://` dials) and
`tls` (port 6697); the facts `network` (`ErgoTestnet`), `use`,
`road-traffic` (false) and `logs-traffic` (true), each from the page of the
testnet or its `ircd.yaml`, read 2026-12-02. `pod-services-watch`: the watch
kind `irc-welcome` (`src/irc.rs`): `NICK` and `USER` of a random nick, a
`PONG` for each `PING`, `001`, and with `fact` the `NETWORK=` of `005`;
`ERROR`, a numeric of 400 to 599 before `001`, or a close is a failure; then
`QUIT`. The table of the service kind `irc` (`schema::kind_facts`) needs
`plain`, `network`, `use` and `road-traffic`. Not Libera.Chat: its policy
refuses a relay of data between bots (call C1067). The approach asked
podnet for its servers: podnet names none (the user gives
`irc://HOST:PORT/CHANNEL`), so no question went. Tests:
`cargo test -p pod-services --all-features` (new `tests/irc.rs`, 2 passed),
`cargo test -p pod-services-watch --all-features` (74 passed; new
`tests/watches/irc.rs`: a server that wants its `PONG`, over TCP and TLS,
a network that moved, a ban `465`, `ERROR`, a close, the scheme `wss`).
Plant `services-irc-network-not-compared` caught. Not verified: the watch
`irc-welcome` against the live testnet (the HTTPS proxy of this host refuses
TCP to 6667 and 6697); the page and `ircd.yaml` watches held from this host.
The first run of `services.yml` proves it.

# T-1687: `pod-services-watch`: the watch of the third-party roads from more than one network, with new verified dates for five kinds (PodUtils/podnet#803, ask 2)

**Source:** PodUtils/podnet#803 (COORD-145 of podnet), ask 2.
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** partial

## Problem

The ask: run the scheduled watch of the third-party roads from more than
one network, and publish new verified dates for `irc`, `mqtt-broker`,
`syncthing-relay`, `piping` and `transit`.

## Premise

- Read: the body of PodUtils/podnet#803; `docs/live-calls.md` (the
  runners of GitHub are one network of AWS and Azure).
- Not read: a second network that CI can reach.

## Approach

Find a second network for the watch (a runner of another kind, or a host
of the owner), and give each result its network. Until then the dates
come from the runners alone.

## Prove

```sh
cargo test -p pod-services-watch --all-features
```

## Done

2026-12-02, commits `2657971` and `1b248d3` (partial). The runner names
the network of its run: `--network LABEL`, else the public address that
the first STUN server of the catalog maps (`public_address(stuns, net)`);
the count line ends with `network: ...` (test
`dns::the_network_of_a_run_is_the_address_that_a_stun_server_maps`; plant
`services-network-first-stun-only` caught). The watches of the five kinds
ran from two networks: the scheduled run `services` 46724439663 on a
runner of GitHub (2026-12-01), and this cloud session through its HTTPS
proxy (2026-12-02, `--service` of each service of the kinds). From both,
`ppng-piping`, `onrender-piping`, `serv00-piping` (`http-status`),
`shiftr-mqtt` (its three watches), `syncthing-relay` (`http-json`) and the
`github-file` of `magic-wormhole-transit` held; `transit-relay` held on
the runner alone (the proxy of this host refuses port 4001), and
`leastauthority-transit` held here alone (the runner failed TLS: T-1741).
New `read` dates, 2026-12-02, after a new read of each source: the
endpoints of the three piping services, `shiftr-mqtt` `broker`, and
`magic-wormhole-transit` `relay` (its source at `e2c3f35`, HEAD of
magic-wormhole). `irc`: `ergo-testnet` (T-1686), its documents read
2026-12-02; its `irc-welcome` runs first on the next scheduled run.
What stays: `syncthing-relay` keeps its dates, because 8 of its 24 relays
are under the 7 days of call C104 (T-1915); a second network in
`services.yml` and a run on a test machine of the operator's fleet
(COORD-161), which this entry needs for the rule "more than one network"
of PodUtils/podnet#489 (T-1916; the workflow is outside the files of this
work). `cargo test -p pod-services-watch --all-features`: 74 passed.

# T-1693: `pod-dns`: the cause of each source of a name that does not resolve as a kind, not as one joined line (PodUtils/podssh#368, ask 3)

**Source:** PodUtils/podssh#368 (COORD-155 of podssh; PodUtils/podssh@T-1054), ask 3.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A name that does not resolve gives one joined line of the failure of each
source ("... DNS over HTTPS: each of 6 resolvers failed: TLS: invalid
peer certificate: ..."), which podssh parses for "DNS over HTTPS: ". The
ask: the cause of each source as a kind (the resolver of the system said
X; DNS over HTTPS cannot be reached; no address), so that a consumer
words it with no read of the text.

## Premise

- Read: the body of PodUtils/podssh#368; T-1474 shortens the line.
- Not read: the error type of `pod-dns`.

## Approach

Add a typed cause for each source to the error of `pod-dns`, and keep
the line. A test for each kind. Answer PodUtils/podssh#368 with the tag.

## Prove

```sh
cargo test -p pod-dns --all-features
```

## Done

2026-12-02. Commits: see `git log` for T-1693.

- API: `pod_dns::Unresolved` (`causes`, `cause(source)`, `line`; its
  `Display` is the line; `From<Unresolved> for String`), `Cause { source,
  kind, words }`, `Kind` (`NoAddress`, `Said`, `Unreachable`, `Timeout`,
  `Unreadable`, `NotAsked`; `name`), and `Resolver::lookup(host, port,
  deadline, after) -> Result<Found, Unresolved>`. `Resolver::find` and
  `Resolver::ips` keep the line as a `String`, so `pod-cloudflare` and
  podnet build as they are. The words of the line do not change.
- `Resolve::resolve_from` of `Resolver` gives `Failure::caused(Stage::Dns,
  class, line, unresolved)`: `Failure::into_root` and a downcast give the
  kinds, and `Failure::chain` says the line once.
- The kind of DNS over HTTPS comes from the kind of each resolver
  (`ask_kept`: NXDOMAIN or an answer with no address is `NoAddress`, a DNS
  status is `Said`, an answer of another form is `Unreadable`, a failure
  of the way is `Unreachable`, no answer in time is `Timeout`): an answer
  comes before a way that failed (`Kind::over`). The system resolver: its
  error is `Said` with its words, an empty list `NoAddress`, its bound
  `Timeout` (call C1046).
- Tests: `cause::tests`, the kinds in `order::tests`, the downcast in
  `resolver::tests`, and `each_source_of_a_name_that_does_not_resolve_has_a_kind`
  (`tests/doh_json.rs`: NXDOMAIN, an empty answer, status 2, an answer
  that is not JSON, a way that refuses each target).
- Plant `dns-t1693-no-address-under-a-failed-way`: run by hand, caught.
- `cargo test -p pod-dns --all-features`: 0 failed. `cargo clippy -p
  pod-dns --all-targets --all-features -- -D warnings` and `cargo fmt
  --all --check`: clean.
- Not done here: a consumer that dials through `pod_proxy::Dialer` does
  not get the kinds: `race.rs` makes `DialError::Resolve { host, detail:
  e.chain() }` and drops the cause. T-1840 holds it. podssh's
  `podssh-ws/src/resolve.rs` calls `Resolver::find`, and `lookup` gives
  it the kinds now.

# T-1830: `pod-ws`: `ConnectError` has no cause, so a reader of the chain of a failure does not find its `DialError` or its error of I/O

**Source:** T-1681 (a finding of its work).
**Category:** defect
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`impl std::error::Error for ConnectError {}` (`crates/pod-ws/src/client.rs`)
gives no `source`. A `Failure` whose cause is a `ConnectError` (the dial of
`pod_derp::dial::tls`, each `Way::open_tls` of a caller) hides the
`DialError` of `ConnectError::Dial` from each reader that walks the chain:
`pod_proxy::Cut::of_failure`, `pod_proxy::DialError::of_failure`, and a
consumer that downcasts a refusal of a proxy. `pod_derp::servers::at_proxy`
reads `ConnectError::Dial` by name as a work-around (T-1681).

## Premise

- Read: `crates/pod-ws/src/client.rs` (`ConnectError`, its `Display`, no
  `source`), `crates/pod-derp/src/dial.rs` (`tls`),
  `crates/pod-proxy/src/cut.rs` (`Cut::of_failure`).
- Not measured: the readers of the chain of a `ConnectError` in the
  consumers.

## Approach

Give `ConnectError::Dial` the `DialError` as its source, and make its
text a step, so that a reader that joins the chain says the words of the
dial once (`docs/design.md`, section 1, rule 9); move each reader of
`Display` of `ConnectError::Dial` to the chain. Then remove the arm of
`ConnectError` in `pod_derp::servers::at_proxy`. A test: `Cut::of_failure`
and `DialError::of_failure` of a failure caused by a `ConnectError::Dial`
find the dial.

## Prove

```sh
cargo test -p pod-ws -p pod-derp --all-features
```

## Done

2026-12-02, commit 5008540. `ConnectError::source` gives the `DialError` of `ConnectError::Dial` (C1061). `Display` stays: `Failure::chain` does not repeat a cause whose text is in the text before it. Test: `a_dial_error_is_the_source_of_the_connect_error` (`crates/pod-ws/src/client/cut_tests.rs`): `Cut::of_failure` and `DialError::of_failure` find the dial. Left: the arm of `ConnectError` in `pod_derp::servers::at_proxy` is redundant now; the file is outside this work.

# T-1862: `pod-tls`: the key exchange group secp384r1 in the provider, for the wormhole servers of Least Authority (PodUtils/podssh#376)

**Source:** PodUtils/podssh#376 (COORD-157 of podssh; author of the team; podssh T-1089 is blocked on it, and podssh's gate job `box` is red).
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Since 2026-12-02 the magic-wormhole servers of Least Authority
(`relay.mw.leastauthority.com`, `mailbox.mw.leastauthority.com`) complete
TLS 1.3 with `secp384r1` alone. `pod-tls` offers X25519 and secp256r1
(`ALL_KX_GROUPS`), so each client of `pod-tls` fails there
("HandshakeFailure"). This is also the cause of T-1741.

## Premise

- Read: PodUtils/podssh#376 (a read with OpenSSL 3.5.9's `s_client`).
- `p384` is an optional dependency of `pod-tls` already.

## Approach

1. A `SECP384R1` `SupportedKxGroup` in `crates/pod-tls/src/crypto/kx.rs`
   over the ECDH of `p384`, as `SECP256R1` over `p256`; append it to
   `ALL_KX_GROUPS` (X25519 stays first in the key share; a server that
   wants P-384 sends a HelloRetryRequest).
2. A handshake test against OpenSSL `s_server -groups secp384r1`, and a
   test of the HelloRetryRequest path.
3. Close T-1741 when the next `services.yml` run passes the two services.

## Prove

```sh
cargo test -p pod-tls --all-features
```

## Done

2026-12-02, `27bfb05` and the next commit. `crypto::kx::SECP384R1` over
`p384`'s ECDH (feature `p384/ecdh` in `pure`; `p384` is pure Rust, and
`cargo tree` of `pure` shows no `cc`, `cmake` or `-sys` crate). One generic
`EcExchange` serves P-256 and P-384, and its secret takes as many drawn
bytes as the field has (32 or 48). `ALL_KX_GROUPS` is X25519, secp256r1,
secp384r1. Tests (`cargo test -p pod-tls --all-features`, all pass, with
`POD_TLS_TEST_OPENSSL=1` and OpenSSL 3.0.13):
`tests/tls12.rs` `a_tls13_server_that_takes_secp384r1_alone_gets_it_after_a_retry`
(`s_server -tls1_3 -groups secp384r1`: secp384r1 after a HelloRetryRequest)
and `a_tls12_server_that_takes_secp384r1_alone_gets_it`;
`tests/tls_group.rs` `a_server_that_takes_p384_alone_completes_after_a_retry`
(a rustls server, on ring and on the pure provider: the retry, the group
24 kept, then no retry); `tests/random_source.rs`
`p384_agrees_with_the_secret_keys_of_p384`,
`a_nist_curve_draws_again_when_a_draw_is_out_of_range`; `tests/crypto_vectors.rs`
(the 97-byte share, malformed P-384 shares, the order of the groups). The
plant `tls-t1862-p384-not-offered` fails the test of `tls_group.rs` and the
two of `tls12.rs`. A read of `relay.mw.leastauthority.com:443` through the
HTTPS proxy of the host by `openssl s_client -groups secp384r1`: TLS 1.3,
"Server Temp Key: ECDH, secp384r1", issuer Let's Encrypt (the proxy does
not intercept it). Not done: a live read by the client of `pod-tls`, and
step 3 (T-1741 closes when a `services.yml` run after the tag passes the
two services).

# T-1863: `pod-netstack`: a TUN pump and ICMP echo as a flow (PodUtils/podssh#378, ask 1)

**Source:** PodUtils/podssh#378 (COORD-159 of podssh; author of the team; from evil8io/tailjump).
**Category:** feature
**Milestone:** M2
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

podssh asks whether `pod-netstack` will pump a TUN descriptor to its
stack and carry ICMP echo as a flow beside TCP and UDP, for an opt-in L3
road (podnet's virtual networks first). Ask 2 (lanes for each protocol
in the stream mux) is a notice: podssh sends its numbers first.

## Premise

- Read: PodUtils/podssh#378; `crates/pod-netstack/README.md`.
- Not read: the plan of T-197 (`pod-netstack`).

## Approach

1. Answer with the interface: a pump between a TUN fd that the caller
   opened and the stack, and ICMP echo as a flow.
2. Write it after T-197, when podnet asks for its virtual networks.

## Prove

```sh
cargo test -p pod-netstack --all-features
```

# T-1900: `pod-derp`: `at_proxy` reads `ConnectError::Dial` by name, and the chain holds the dial now

**Source:** T-1830 (a finding of its work).
**Category:** defect
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_derp::servers::at_proxy` has an arm for `pod_ws::ConnectError::Dial`
(T-1681). `ConnectError::source` gives the `DialError` (T-1830), so the arm
is dead code.

## Premise

- Read: `crates/pod-derp/src/servers.rs` (`at_proxy`).
- Not measured: a test of `at_proxy` with a `ConnectError::Dial` cause.

## Approach

Remove the arm. Keep a test that a failure caused by a `ConnectError::Dial`
with `ProxyRefused` gives true.

## Prove

```sh
cargo test -p pod-derp --all-features
```

## Done

2026-12-02, commit `46b123f`. `servers::at_proxy` is
`pod_proxy::DialError::of_failure(failure).is_some_and(DialError::at_proxy)`:
the arm of `pod_ws::ConnectError::Dial` is gone, and the shared reader of
the chain does the walk. The Approach named `ProxyRefused` as a failure at
the proxy; `DialError::at_proxy` holds it false (a refusal of one target),
so the test `a_failure_of_the_proxy_under_a_connect_error_of_pod_ws_is_at_the_proxy`
holds `ProxyUnreachable` under `ConnectError::Dial` (and alone) true, and
`ProxyRefused`, `Connect` and a failure with no cause false.
`cargo test -p pod-derp --all-features`: 33 unit tests and each target
passed; clippy clean.

# T-1840: `pod-proxy`: `DialError::Resolve` keeps the line of the resolver and drops its typed cause, so the kinds of `pod_dns::Unresolved` do not reach a consumer that dials

**Source:** T-1693 (PodUtils/podssh#368, ask 3), a finding.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

T-1693 gives the failure of `pod_dns::Resolver::resolve_from` the cause
`pod_dns::Unresolved` (the kind of each source). The dial of `pod-proxy`
makes `DialError::Resolve { host, detail: e.chain() }` of that failure
(`crates/pod-proxy/src/race.rs`, `resolve_error`), and the cause goes. A
consumer that dials through `pod_proxy::Dialer` (podssh's relay roads,
podnet's egress) gets the line alone, so podssh still reads the text
"DNS over HTTPS: " for its words (`podssh-ws/src/text.rs`, `unresolved`).

## Premise

- Read: `crates/pod-proxy/src/race.rs` (`resolve_error`),
  `crates/pod-proxy/src/error.rs` (`DialError` derives `Clone`,
  `PartialEq` and `Eq`; `From<DialError> for Failure` keeps the error as
  the cause).
- Not read: each place that matches `DialError::Resolve` in podssh and
  podnet.

## Approach

Keep the cause of the resolver in `DialError::Resolve` (for example a
field `cause: Option<Arc<dyn Error + Send + Sync>>` with `PartialEq` by
the line, or the `Failure` of the resolver), and give it as the `source`
of the error, so that `Failure::into_root` and a downcast to
`pod_dns::Unresolved` read the kinds through the dial. The line stays.
A test: a dial with the resolver of `pod-dns` and no way to DNS over
HTTPS downcasts the kind `NotAsked`. A plant.

## Prove

```sh
cargo test -p pod-proxy --all-features
cargo test -p pod-dns --all-features
```

## Done

2026-12-02, commit fbc8fa3. `pod-proxy`: `DialError::Resolve` has the field `cause: Option<TypedCause>`; `DialError::resolve(host, failure)` keeps the chain of the failure as the line and its innermost typed cause (`Failure::into_root`); `DialError::cause()` gives it. The dial (`race.rs`) and the two resolutions of `socks5://` call it. `TypedCause` is an `Arc` of the error (`get`, `downcast_ref`), equal by its words, so `DialError` stays `Clone`, `PartialEq` and `Eq`. The cause is not the `source` of the error (C1069): the line holds its words, and a join of the chain says them once. `pod-dns`: `Unresolved::of_error(error)` finds the kinds in a chain, also through the cause of a `DialError`. `pod-ws`: `dial_error` and `plain::loopback_tcp` keep the typed cause. The `Display` does not change.
Tests: `error::tests::a_resolve_error_keeps_the_typed_cause_of_the_resolver` (`pod-proxy`, the error of I/O of the system resolver); `resolver::tests::a_dial_keeps_the_kinds_of_a_name_that_did_not_resolve` (`pod-dns`: a dial of `pod_proxy::Dialer` with the resolver of `pod-dns` and no DNS over HTTPS downcasts the kind `NotAsked`; `Unresolved::of_error` of `Failure::from(err)` finds it; the join says the line once). Plant `proxy-resolve-drops-its-cause`: caught (run by hand). `cargo test -p pod-proxy -p pod-dns -p pod-ws --all-features`: 0 failed. `cargo clippy -p pod-proxy -p pod-dns -p pod-ws --all-targets --all-features -- -D warnings`: clean. podssh and podnet construct no `DialError::Resolve` and match none (their clones at the newest commit); podssh can read `Unresolved::of_error` in place of the text "DNS over HTTPS: " of `podssh-ws/src/text.rs`.

# T-2042: `pod-proxy`: a check of each resolved address before the connect of a `Dialer` (PodUtils/podnet#816, ask 2)

**Source:** PodUtils/podnet#816 (COORD-148 of podnet, ask 2, podnet@T-654; author COLLABORATOR).
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

With `dns: fake`, a flow of a podnet guest goes out by its name. A network that resolves on this host can resolve the name to `127.0.0.1` or to another blocked address, and the dial goes there: a guest reaches a service of the host. `pod-broker` checks each resolved address before its connect. The ask: the same check as a dial option of `pod_proxy::Dialer` (or a wrapper of `pod_core::Resolve`), with a deny list (T-2041), so that each consumer takes it. podnet@T-654 is open on this ask.

## Premise

- Read: the ask; `crates/pod-proxy/src/dial.rs` (`Settings`, `Dialer::new`, `with_proxy_resolver`, `with_observer`: no check of an address); `crates/pod-broker/src/serve.rs:310` says "if let Some(rule) = self.denies(lease).find_map(|d| d.check_ip(addr.ip())) {" (the check of the broker after its one resolve).
- A direct dial resolves and races the addresses in `pod-proxy` (`race.rs`); a dial through a proxy gives the name to the proxy, and this host sees no address.
- Not measured: podnet's guest wire.

## Approach

1. A trait `pod_core::dial::Screen` (`fn check(&self, ip: IpAddr) -> Option<String>`, the rule that denies), and `Dialer::with_screen(Arc<dyn Screen>)`. `pod_core::deny::DenyList` of T-2041 implements it; a caller can give its own.
2. The direct dial checks each address of each answer of the resolver before the race; a denied address does not go to the race. When each address is denied, the dial fails with `Class::Policy`, the stage `Dns`, the name and the rule. A dial through a proxy is not checked (the proxy resolves), and the documentation says so.
3. A test with a stand-in resolver that answers `127.0.0.1` and a public address: the dial connects only to the allowed one; with `127.0.0.1` alone it fails with the rule. A plant that skips the check.

## Prove

```sh
cargo test -p pod-proxy --all-features screen
```

## Done

2026-12-03, `1440dd90`, `a40982c4` and `04678f92` (the plant). `pod_proxy::Screen`
(`fn check(&self, ip: IpAddr) -> Option<String>`, the rule that denies; a
closure of that shape is one) and `Dialer::with_screen(Arc<dyn Screen>)`
(`crates/pod-proxy/src/screen.rs`). The direct dial checks each address
of each source before the race; a source whose addresses are each denied
hands the dial to the next source when it says that more follow.
`socks5://` checks the addresses that it resolves here; an address target
is checked on each path, also through a proxy; `Dial::dial_addrs` checks
the addresses of the caller. An IPv4-mapped address is checked in its
IPv4 form too. Each address denied gives `DialError::Denied` (the stage
`dns`, the class `policy`) with each address and its rule. A name that a
proxy resolves and the proxy's own host are not checked. The trait stays
in `pod-proxy` (call C1145): T-2041 gives its `DenyList` as a closure, or
moves the trait to `pod_core::dial` with a re-export. Tests:
`tests/screen.rs` (`screen_a_denied_address_does_not_go_to_the_race`,
`screen_each_address_denied_fails_with_the_rule`,
`screen_an_ipv4_mapped_address_is_checked_as_its_ipv4_address`,
`screen_a_source_of_denied_addresses_hands_the_dial_to_the_next`,
`screen_holds_for_the_dial_of_a_name_and_of_addresses`,
`screen_an_address_through_a_proxy_is_checked_and_a_name_is_not`,
`screen_holds_for_the_names_that_socks5_resolves_here`,
`screen_a_closure_is_a_check_and_no_screen_allows_each_address`) and
`screen::tests::screen_keeps_the_order_and_names_each_denied_address`.
`cargo test -p pod-proxy --all-features screen`: 9 passed. The plant
`proxy-screen-skipped` (the race takes no screen) fails 6 of the 8
tests of `tests/screen.rs`.

# T-2100: `pod-tls`: the hybrid group X25519MLKEM768 first in the pure provider (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), step 2 of T-1977.
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

#294: "Add `X25519MLKEM768` (`NamedGroup::X25519MLKEM768`) as the first/preferred group in `crypto/kx.rs` & `ALL_KX_GROUPS` using `ml-kem 0.3` (`zeroize`) + `x25519-dalek`". A TLS 1.3 or QUIC connection of the pure provider that an attacker records today is open to a later break of X25519: the provider has no post-quantum group.

## Premise

- Read: `crates/pod-tls/src/crypto/kx.rs` (X25519, secp256r1 and secp384r1) and `crates/pod-tls/src/crypto/suites.rs` (`ALL_KX_GROUPS` is X25519, secp256r1, secp384r1). rustls 0.23.46 names `NamedGroup::X25519MLKEM768` (0x11ec) and has the trait methods `ActiveKeyExchange::hybrid_component` and `complete_hybrid_component`; its ring provider has no hybrid group, its aws-lc-rs provider has one. `Cargo.lock` has ml-kem 0.3.4 (Apache-2.0 OR MIT, pure Rust) through russh 0.65.4 only; x25519-dalek 3.0.0 is in the pure provider.
- Not measured: the time of a hybrid handshake on each target; the size of the ClientHello with the two shares.

## Approach

1. `ml-kem = { version = "0.3", default-features = false, features = ["zeroize"] }` in the workspace, in the feature `pure` of `pod-tls`.
2. `X25519MLKEM768` in `kx.rs` (draft-ietf-tls-ecdhe-mlkem): the client share is the ML-KEM-768 encapsulation key (1184 bytes) then the X25519 key (32 bytes); the server share is the ciphertext (1088 bytes) then the X25519 key; the secret is the ML-KEM secret then the X25519 secret. The client and the server side, with `hybrid_component` so that rustls sends one X25519 share for both groups. Each secret wipes on drop, with a `ZeroizeOnDrop` assertion as for `StaticSecret`.
3. `ALL_KX_GROUPS` is X25519MLKEM768, X25519, secp256r1, secp384r1. A server that does not know the hybrid group takes the X25519 share with no retry.
4. Tests: the vectors of the draft; a handshake of the pure provider with itself and with rustls on aws-lc-rs (a dev-dependency) in each direction; a handshake with OpenSSL 3.5 `s_server -groups X25519MLKEM768` where the host has it; a test of the size of the ClientHello. A live check against a Cloudflare host in `live.yml` names the group that the server took.
5. The doc of the crate and `docs/research/post-quantum.md` (table 1) say the new state.

## Prove

```sh
cargo test -p pod-tls --all-features hybrid
cargo test -p pod-tls --all-features --test tls_group
```

## Done

2026-12-03, the commit of this entry. `crates/pod-tls/src/crypto/hybrid.rs`
has X25519MLKEM768 (ml-kem 0.3.4 with `zeroize`, x25519-dalek; feature
`hybrid`, which `pure` turns on), with `hybrid_component` so that the first
hello holds the hybrid share and the X25519 share (1458 bytes with no
ALPN). `ALL_KX_GROUPS` is X25519MLKEM768, X25519, secp256r1, secp384r1. The
draft and the aws-lc-rs provider of rustls 0.23.46 agree on the order: the
ML-KEM part first in each share and in the secret. The vectors come from
Go 1.24 `crypto/mlkem` and `crypto/ecdh` (`tests/go/vectors/main.go`), not
from the draft, which has none; the foreign stack is Go, not aws-lc-rs
(call C1155). `cargo test -p pod-tls --all-features --lib --test tls_hybrid
--test tls_group --test crypto_vectors --test random_source --test tls12`:
81, 7, 4, 18, 7 and 12 passed. The tests:
`crypto::hybrid::tests::the_hybrid_shares_and_secret_are_the_vectors_of_go`,
`a_hybrid_share_of_another_length_is_refused`,
`a_hybrid_encapsulation_key_out_of_range_is_refused`,
`a_hybrid_share_with_a_low_order_x25519_point_is_refused`,
`the_hybrid_component_is_the_x25519_part`,
`the_hybrid_group_is_for_tls13_alone`,
`two_hybrid_exchanges_draw_different_keys`; `tests/tls_hybrid.rs`:
`a_pure_client_and_a_pure_server_take_the_hybrid_group`,
`a_server_that_does_not_know_the_hybrid_group_takes_x25519_with_no_retry`,
`a_client_that_does_not_know_the_hybrid_group_gets_x25519_from_a_hybrid_server`,
`a_hybrid_server_asks_for_the_hybrid_group_by_a_retry`,
`the_first_hello_holds_the_hybrid_share_and_the_x25519_share`,
`go_takes_the_hybrid_group_of_the_pure_client` and
`the_pure_server_takes_the_hybrid_group_of_go` (Go 1.24.7 here; the CI step
"pod-tls against Go's crypto/tls with X25519MLKEM768" runs them with
`POD_TLS_TEST_GO=1` on Go 1.26.11); `tests/tls12.rs`:
`an_openssl_server_that_takes_the_hybrid_group_alone_gets_it` (it did not
run here: OpenSSL 3.0.13). The plant `scripts/plants/tls-hybrid-secret-order.plant`
puts the X25519 secret first. Not run here: the live tests of
`tests/live_handshake.rs` (`live.yml`), which now require that the relay
behind Cloudflare takes X25519MLKEM768.

# T-2101: `pod-tls`: a function that puts X25519MLKEM768 first in any provider, a kept hint that does not put a classical group first, and the name of the group taken (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), step 2 of T-1977.
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

#294: podnet, podvm and podrunner use rustls's ring provider, "Zero PQ TLS/QUIC"; it asks for "a diagnostics helper reporting whether negotiated TLS group was PQ-hybrid". A consumer that keeps ring for its suites must get the hybrid group with one call. The group hint of `pod-tls` can also keep a classical group first: `crates/pod-tls/src/store.rs` gives rustls the group that a server took on an earlier run, for 30 days (`crates/pod-tls/src/groups.rs`), and rustls then offers only that share first. A server that took X25519 from a binary of today gets an X25519 share first from the binary with the hybrid group, and can take it.

## Premise

- Read: `crates/pod-tls/src/store.rs` (`kx_hint` gives the hint of this process, then the kept one); `crates/pod-tls/src/groups.rs` (`HEADER` "pod-tls groups 1", `MAX_AGE_MS` 30 days); the Cargo files of podnet (rustls with `ring`), podvm (rustls with `ring`) and podrunner (`ring` 0.17) through the forge mirror.
- Not measured: the answer of Cloudflare, Google and OpenSSL 3.5 servers to an X25519 first share from a client that also offers the hybrid group.

## Approach

1. `pod_tls::crypto::hybrid_first(provider: CryptoProvider) -> CryptoProvider` (feature `pure` or a smaller feature with only `ml-kem` and `x25519-dalek`): it puts the group of T-2100 first and keeps the other groups and the suites of the caller.
2. The hint: when the provider has a hybrid group, a hint of a classical group is not given to rustls (the server then answers the hybrid share, or a HelloRetryRequest that costs one round trip). The header of the kept file goes to "pod-tls groups 2", so that each hint of a binary of today is dropped.
3. `pod_tls::groups::is_post_quantum(NamedGroup) -> bool` and the group of a connection in the diagnostics of `Context`, so that `podssh doctor`, `podnet doctor` and `podstat-probe` can say "hybrid" or "classical"; a TLS 1.2 connection is classical.
4. Tests: a ring provider through `hybrid_first` completes a hybrid handshake with the pure provider; a kept X25519 hint gives a hybrid first share; a file of version 1 reads as empty.

## Prove

```sh
cargo test -p pod-tls --all-features hybrid_first
cargo test -p pod-tls --all-features groups
```

## Done

2026-12-03, the commit of this entry. `pod_tls::crypto::hybrid_first`
(feature `hybrid`: ml-kem, x25519-dalek, rand and zeroize, no suite) puts
X25519MLKEM768 first in any provider, its own group where it has one. The
store gives rustls no hint that is the classical part of a first hybrid
group (X25519), and keeps a P-256 or P-384 hint (call C1156); the header is
`pod-tls groups 2`, and a file of version 1 reads as empty with no note.
`pod_tls::groups::{is_post_quantum, classical_part, group_name, Taken}`,
`Kept::taken` and `Context::group_taken` name the exchange of a connection
(`X25519MLKEM768 (hybrid)`, `X25519 (classical)`; TLS 1.2 is classical);
`Context::connect_over_alpn` writes it at the debug level. `POD_TLS_TEST_GO=1
cargo test -p pod-tls --all-features`: 87 unit and each integration target
passed (`tls_hybrid` 8, `tls_group` 5), clippy clean with all features and
with `hybrid` alone. The tests:
`crypto::hybrid::tests::hybrid_first_puts_the_hybrid_group_first_and_keeps_the_rest`,
`hybrid_first_gives_a_ring_provider_the_hybrid_group` (`tests/tls_hybrid.rs`),
`store::tests::the_kept_groups_give_no_x25519_hint_before_the_hybrid_group`,
`the_kept_groups_give_a_hybrid_first_share_after_an_x25519_hint`
(`tests/tls_group.rs`), `groups::tests::a_groups_file_of_version_1_reads_as_empty`,
`groups::tests::the_post_quantum_groups_and_their_classical_part`,
`groups::tests::the_group_taken_is_named_hybrid_or_classical`,
`groups::tests::the_groups_of_this_run_name_the_group_taken`. The plant
`scripts/plants/tls-hybrid-hint-x25519-first.plant` gives the X25519 hint
again. Not measured: the answer of Cloudflare, Google and OpenSSL 3.5
servers to a hello with a P-256 hint and the hybrid group in the list.

# T-2109: `pod-identity` v2: a hybrid Ed25519 and ML-DSA-65 identity from the same seed (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), with T-1977.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

#294: "Derive deterministic ML-DSA-65 signing keypair (and optional ML-KEM-768 static keypair) from the 32-byte master seed via domain-separated HKDF-SHA-256"; keep "PublicKey fingerprints hash-based (SHA256: over canonical hybrid pubkey blob)"; "Support dual verification (Ed25519 && ML-DSA-65)". Each identity of PodUtils is Ed25519 alone.

## Premise

- Read: `crates/pod-identity/src/lib.rs` (Ed25519 from a 32-byte seed with ed25519-dalek 2.2.0, the Noise X25519 key from the seed by HKDF). crates.io has ml-dsa 0.1.2 (Apache-2.0 OR MIT, pure Rust, a key from a 32-byte seed `xi` in FIPS 204).
- Not measured: the time of an ML-DSA-65 key from a seed, a signature and a check on the slowest target (armv7 musl); the size of a key file.

## Approach

1. The ML-DSA-65 key from the seed: `xi = HKDF-SHA256(seed, "podutils identity v2 ml-dsa-65")`, FIPS 204 `ML-DSA.KeyGen_internal(xi)`. No new key file: the seed of today gives both keys.
2. `PublicKey` v2: the Ed25519 key and the ML-DSA-65 key (1952 bytes); the fingerprint is SHA256 of a canonical form of both, so `KeyName`, the allowlists and the pins keep their form. A hybrid signature is both signatures over the same message with a domain label; a check needs both.
3. The display form, the OpenSSH form of the Ed25519 half (`crates/pod-identity/src/openssh.rs`) for the tools of other parties, and the rotation (`crates/pod-identity/src/rotate.rs`) with the new key.
4. Tests: vectors of FIPS 204 for `KeyGen_internal`; the same seed gives the same key; a signature with one half changed fails.

## Prove

```sh
cargo test -p pod-identity --all-features
```

# T-2114: `pod-tls`: the TLS 1.3 suite ChaCha20-Poly1305 in the pure provider and its QUIC header protection (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), with T-1977.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

#294: "Add `TLS13_CHACHA20_POLY1305_SHA256` to `ALL_CIPHER_SUITES` (keep 256-bit suites ahead of `AES_128_GCM`)". A host with no AES instructions runs AES in software in TLS 1.3, and the pure provider has no 256-bit suite other than AES-256-GCM.

## Premise

- Read: `crates/pod-tls/src/crypto/suites.rs` (TLS 1.3: AES-256-GCM, then AES-128-GCM; TLS 1.2 has ChaCha20-Poly1305) and `crates/pod-tls/src/crypto/quic.rs` ("No suite offers ChaCha20-Poly1305 for TLS 1.3 here"; no header protection of RFC 9001, section 5.4.4).
- Not measured: the speed of each suite on armv7, riscv64 and i686.

## Approach

1. `TLS13_CHACHA20_POLY1305_SHA256` with the AEAD of `crates/pod-tls/src/crypto/aead.rs`. The order: AES-256-GCM, ChaCha20-Poly1305, AES-128-GCM.
2. The QUIC keys of the suite: the packet key and the ChaCha20 header protection of RFC 9001, section 5.4.4, with the vectors of RFC 9001, appendix A.5.
3. A handshake with rustls on ring that offers ChaCha20 alone; a QUIC handshake through `pod-quic` with the suite.

## Prove

```sh
cargo test -p pod-tls --all-features chacha
cargo test -p pod-quic --all-features chacha
```

# T-2115: `pod-tls::peer` and `pod-cover`: a hybrid proof of the key of each end (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), with T-1977.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

#294: "Extend `pod-tls::peer` (or pair with `pod-e2e` v2) for hybrid PQ peer auth once `pod-identity` v2 lands"; `pod-link` "Add hybrid PQ peer auth via `pod-tls::peer` v2". The mutual TLS of `peer` and the delegated credential of `pod-cover` are Ed25519 alone.

## Premise

- Read: `crates/pod-tls/src/peer.rs` (TLS 1.3, the scheme Ed25519 only, self-signed certificates of pinned keys); `crates/pod-cover/src/credential.rs` (an Ed25519 credential, bound to the exporter when the issuer asks).
- Not read: a TLS signature scheme of ML-DSA in rustls 0.23.46.

## Approach

1. After the handshake of `peer`, each end sends the ML-DSA-65 signature (T-2109) of the TLS exporter under a label; the pins check the hybrid fingerprint. No change of the TLS handshake: rustls has no ML-DSA scheme.
2. The credential of `pod-cover` takes the hybrid signature of T-2109.
3. Tests: an end with the Ed25519 half alone is refused; a signature of another exporter is refused.

## Prove

```sh
cargo test -p pod-tls --all-features peer
cargo test -p pod-cover --all-features credential
```

## Start condition

T-2109 is done.

# T-2121: `pod-tls`: the hybrid groups SecP256r1MLKEM768 and SecP384r1MLKEM1024 for servers that take NIST curves alone (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), with T-1977.
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

#294: "optional `SecP384r1MLKEM1024` (`0x11ed`, CNSA 2.0)". A server under FIPS rules takes a NIST curve alone; with X25519MLKEM768 alone, it stays classical.

## Premise

- Read: rustls 0.23.46 names `secp256r1MLKEM768` (0x11eb) and not 0x11ed; `crates/pod-tls/src/groups.rs` says that some proxies under FIPS rules take P-256 alone. crates.io has ml-kem 0.3.4 with ML-KEM-1024.
- Not measured: a server that offers either group.

## Approach

1. After T-2100: SecP256r1MLKEM768 and SecP384r1MLKEM1024 (`NamedGroup::Unknown(0x11ed)`) in `kx.rs`, after the classical groups in the order, so that only a server that asks for one gets it by a HelloRetryRequest.
2. Tests with rustls on aws-lc-rs for 0x11eb, and with OpenSSL 3.5 where the host has it.

## Prove

```sh
cargo test -p pod-tls --all-features secp256r1mlkem768
```

## Start condition

T-2100 is done.

# T-2122: `pod-tls` ECH: a post-quantum HPKE KEM (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), with T-1977.
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

#294: "Add PQ-HPKE (`X-Wing` / `ML-KEM-768` HPKE) to `crypto/hpke.rs` as ECH servers adopt it". The sealed ClientHello of ECH uses DHKEM(X25519): a recorded hello shows its inner name after a break of X25519.

## Premise

- Read: `crates/pod-tls/src/crypto/hpke.rs` (DHKEM(X25519, HKDF-SHA256) with AES-128-GCM first, then ChaCha20-Poly1305). crates.io has x-wing 0.1.1 and hpke 0.15.2. The server selects the KEM in its ECH configuration.
- Not measured: an ECH configuration of a public server with a post-quantum KEM.

## Approach

1. The KEM of draft-ietf-hpke-pq (X-Wing, or ML-KEM-768) in `hpke.rs`, from `x-wing` or from the parts of T-2100, with the vectors of the draft.
2. The client takes the post-quantum suite when the configuration offers it; the AEAD order puts ChaCha20-Poly1305 or AES-256-GCM before AES-128-GCM.

## Prove

```sh
cargo test -p pod-tls --all-features hpke
```

## Start condition

A public server (Cloudflare) publishes an ECH configuration with a post-quantum KEM.

# T-2345: `pod-dns`: `without_address` puts its placeholder inside a quoted name of the TLS library (PodUtils/podssh#389, ask 2)

**Source:** PodUtils/podssh#389 (COORD-166 of podssh, ask 2; author COLLABORATOR).
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`crates/pod-dns/src/lookup.rs` `without_address` replaces each address of a resolver with "the address of the resolver", also inside the quoted name of the TLS library. `podssh ssh --direct nohost.invalid` said `certificate not valid for name "the address of the resolver"`.

## Premise

- Read: the ask; the code that it names at `ccfca29`.
- Not read: each caller of the changed function in the other crates.

## Approach

1. A quoted address (`name "ADDRESS"`) is replaced as a whole, with no quotes: `for the address of the resolver`; an address that is not quoted is replaced as today.
2. Tests: the TLS line of a DoT resolver and a plain line; a plant that keeps the old replace.

## Prove

```sh
cargo test -p pod-dns --all-features without_address
```

## Done

2026-12-04, commits fab73f66 and 6d116e4b (branch `w-lines`).
`without_address` replaces a quoted address (`name "A"`) as a whole, so
the TLS line says "not valid for the address of the resolver" with no
quotes. Test `lookup::tests::without_address_takes_a_quoted_name_as_a_whole`;
plant `dns-quoted-address-in-the-name` caught.
`cargo test -p pod-dns --all-features without_address`: 1 passed.

# T-2999: `pod-dns`: the race of two operators asks the second operator after an NXDOMAIN of the first

**Source:** ci run 48083187023 (job `test` 147536459393, commit `fb4ed0d`).
**Category:** defect
**Milestone:** M1
**Priority:** P0
**Effort:** S
**Status:** done

## Problem

`crates/pod-dns/tests/doh_coredns.rs::coredns_nxdomain_ends_the_lookup_at_the_first_answer`
failed in CI: "the second was asked". `lookup::over` (T-3015, C1748) starts
two hosts of two operators at once. The second operator gets a connection
and the name also when the first answers NXDOMAIN at once. The rule of the
test and of the plant `dns-nxdomain-ends-the-lookup`: an NXDOMAIN of the
zone ends the lookup at the first answer, and the name goes to no other
operator without need.

## Premise

- Read: `crates/pod-dns/src/lookup.rs` (`over`, `landed`), `way.rs`
  (`lookup_in`), `settings.rs`, the tests of T-3015
  (`crates/pod-dns/src/tests/step.rs`), C1746 to C1748.
- `scripts/ci/coredns-tests.sh` fetches CoreDNS 1.15.0 by its SHA-256; the
  test runs on this host with it.

## Approach

1. A head start of the first host, as happy eyeballs (RFC 8305):
   `Settings::stagger`, default `STAGGER` (250 ms; C1777). A host starts
   beside one in flight only after the head start, or at once when a host
   fails. An answer in the head start ends the step with no connection to
   the second operator. The bound `Settings::step` holds.
2. Tests: a fast NXDOMAIN of the first gives the second no connection; a
   silent first lets the second start after the head start; a failure of
   the first starts the next at once. The test of six silent resolvers
   keeps two connections inside its bound.

## Prove

```sh
cargo test -p pod-dns --all-features
sh scripts/ci/coredns-tests.sh
```

## Done

2026-12-08, commit `30c93029a`. `lookup::over` starts a host beside one in
flight only after the head start `Settings::stagger` (default `STAGGER`,
250 ms; C1777), or at once when a host fails. A fast answer of the first
operator ends the step with no connection to the second; the bound
`Settings::step` holds. Tests:
`crates/pod-dns/tests/doh_coredns.rs::coredns_nxdomain_ends_the_lookup_at_the_first_answer`
(CoreDNS 1.15.0 by `scripts/ci/coredns-tests.sh`: passes; with no head
start, "the second was asked");
`crates/pod-dns/tests/doh_json.rs::a_fast_nxdomain_of_the_first_operator_gives_the_second_no_connection`
(TLS stand-ins: a fast NXDOMAIN gives the second no connection; a silent
first lets the second start after `STAGGER`);
`crates/pod-dns/src/lookup.rs::the_second_operator_starts_after_the_head_start_of_the_first`
(a failure of the first starts the next at once);
`crates/pod-dns/src/tests/step.rs::a_step_of_silent_resolvers_ends_in_its_one_bound`
(two connections inside the bound of 400 ms). The plant
`dns-nxdomain-ends-the-lookup` is refreshed and caught.

# T-3015: `pod-dns`: the hosts file before the system resolver, and one bound for the whole step of DNS over HTTPS (PodUtils/podssh#403, ask 1)

**Source:** PodUtils/podssh#403 (COORD-167 of podssh, ask 1; author COLLABORATOR).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh `1.1.0-beta.3` on a host with no working resolver: the first
connect took 5727 ms; with a pre-seeded `relay-addresses.json`, 670 ms.
"`/etc/hosts` is not consulted first, and six DoH resolvers are tried
serially. Required: the host file first; one bounded DoH attempt (about
1 s); the cause as a kind. Acceptance: first connect under 1.5 s with no
resolver and no pin."

## Premise

- Read: `crates/pod-dns/src/order.rs` (`Source::ORDER`: literal, pin,
  system, cache, DoH, old cache; `resolve_in` asks each source in turn),
  `crates/pod-dns/src/settings.rs` (`EACH` 5 s for each resolver,
  `CONNECT` 3 s, `system` default the deadline of the lookup) and
  `crates/pod-dns/src/resolver.rs` (the system step is
  `tokio::net::lookup_host`).
- The cause as a kind exists: `pod_dns::cause::Kind` and
  `Unresolved::causes` (`Resolver::lookup`).
- The crate reads no file unless the caller asks. No source reads a hosts
  file; `getaddrinfo` reads it, but only after the libc's own wait in
  some cases.
- Not measured: the split of the 5727 ms between the system step and the
  DoH step.

## Approach

1. Measure first: a test host with no resolver (a namespace with an empty
   `resolv.conf` or an address that drops), and the time of each step.
2. A source `Hosts` after `Pin`: the caller gives the path (default none;
   podssh gives `/etc/hosts`), the crate parses it once for each lookup,
   with a size bound.
3. `Settings::doh_total`: one bound for the whole DoH step. Inside it,
   the first two operators race (each by its address), and the next
   operator starts only if both fail before the bound.
4. Tests with the stand-ins of the crate: a hosts entry answers with no
   network; six resolvers that drop end in the total bound.

## Prove

```sh
cargo test -p pod-dns --all-features
```

## Done

2026-12-08, commit `4499d6d4b`. `Settings::hosts` names a hosts file; the
source `Source::Hosts` reads it after the pins and before the system
resolver, and a name in it ends the order (C1746). `Settings::step` bounds
the whole step of DNS over HTTPS of a `Resolver` (default `STEP`, 1 s;
C1747). Two operators race in the step, and the hosts of one operator take
turns (`lookup::over`, `RACE`; C1748). `pod-relay` keeps no address of the
hosts file in its record (`addresses::worth_keeping`). Tests:
`crates/pod-dns/src/tests/step.rs::a_name_in_the_hosts_file_resolves_before_the_network`
(a name of `tests/fixtures/hosts` with six resolvers that never answer: no
connection, the file wins, a pin wins over the file);
`crates/pod-dns/src/tests/step.rs::a_step_of_silent_resolvers_ends_in_its_one_bound`
(six silent resolvers of three operators: the step ends in its bound of
400 ms, two connections, one cause `Timeout`, each cause once);
`crates/pod-dns/src/hosts.rs::a_hosts_file_gives_each_address_of_a_name_once`;
`crates/pod-relay/src/addresses.rs::an_address_of_the_user_s_own_sources_is_not_kept`.
Not measured: the first connect of podssh with no resolver (the
acceptance of the ask); podssh sets `hosts: Some("/etc/hosts")`.

# T-3051: `pod-proxy`: a screen for one dial, so that each guest flow of podnet has its own policy and a server of a road is not screened (PodUtils/podnet#908)

**Source:** PodUtils/podnet#908 (COORD-179 of podnet, from #816 ask 2 and podnet@T-747; author COLLABORATOR).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`Dialer::with_screen` (T-2042) sets one screen for each dialer. podnet has one process dialer. In the task of a guest flow of `podnet route`, the same dialer also dials the servers of a network (the relay, TURN, the hosts of a road). The policy of a guest differs for each guest. A screen on the process dialer refuses a server of a network on a private net, and it cannot hold the policy of each guest. The ask: a screen for one dial (for example `Dialer::tcp_screened(host, port, timeout, &dyn Screen)`), or a task-scoped screen that applies only to the target of that dial and never to a server that a layered dial reaches first. Then podnet removes its guard of podnet@T-654, which resolves and checks the addresses itself.

## Premise

- Read: the ask; `crates/pod-proxy/src/dial.rs` (`with_screen`, `leg`, `open`: the screen is a field of the `Dialer`, and `Leg::screen` carries it to the race and to `socks5://`); `crates/pod-proxy/src/screen.rs`.
- Not read: how a road of `pod-egress` dials its servers through the dialer of the caller; the guard of podnet.

## Approach

1. `Dialer::stream_screened(host, port, timeout, &dyn Screen)` and `tcp_screened`: the screen of the call replaces the screen of the dialer for that dial alone (the same checks as `with_screen`).
2. A layered dial: a road of `pod-egress` that reaches its own server first takes no screen for that server, and gives the screen of the call to the dial of the target where the road resolves the target. Write which roads can apply it (a road whose far end resolves the name cannot).
3. Tests: one dialer, two calls with two screens; a denied target, and a server of a road on a private address that the screen of the call does not refuse.

## Prove

```sh
cargo test -p pod-proxy --all-features screen
```

## Done

2026-12-09, commit `ade3edb91`. `Dialer::tcp_screened` and
`Dialer::stream_screened` take a `&dyn Screen` for one dial; it replaces
the screen of the dialer for that dial, on each path that `with_screen`
checks. `Dialer::screened` gives a `Screened`, a `Dial` that keeps its own
screen for `dial`, `dial_http` and `dial_addrs`. `with_screen` stays the
default. The roads of `pod-egress` send the name to the far end, which
resolves it, so no road can check the addresses of a name near; they take
an address target or a `Screened` over `dial_addrs` (C1955). A road dials
its own server with the dialer of the caller, which has no screen of the
guest. Tests: `crates/pod-proxy/tests/screen_call.rs::screen_call_two_dials_with_two_screens_have_two_verdicts`,
`screen_call_a_server_keeps_the_screen_of_the_dialer_and_a_guest_has_its_own`,
`screen_call_a_screened_dial_holds_for_a_name_and_for_addresses`; plant
`proxy-screen-call-ignored`. Hand-off for podnet: take `tcp_screened` or
`screened(&screen)` for the dial of a guest flow, keep the process dialer
for the servers of a network, and drop the guard of podnet@T-654.

# T-3390: `pod-dns`: the reason of a resolver whose dial failed repeats the lead "opening the connection" of the dial of the target (PodUtils/podnet#994)

**Source:** PodUtils/podnet#994 (COORD-190 of podnet; author COLLABORATOR).
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The release gate of podnet (`gate.yml` 48057186592, row `connect-no-name`)
gave a line that names one part two times: `TCP to nowhere.invalid:
opening the connection: could not resolve nowhere.invalid: ...; DNS over
HTTPS: each of 8 resolvers failed: opening the connection: could not
connect: Network unreachable`. `get::open` writes the reason of a resolver
as `failure.chain()` of its dial. The dialer of `pod-proxy` gives a
`Failure` with the lead "opening the connection" and the `DialError` as
its cause; the resolve failure of the target has the same lead.

## Premise

- Read: the ask; `crates/pod-dns/src/get.rs` (`open`);
  `crates/pod-proxy/src/error.rs` (`From<DialError> for Failure`);
  `pod_core::failure::chain_of`.
- Not read: podnet's `network::Worded` (T-820), which podnet removes after
  the take.

## Approach

1. `get::dial_words`: when the direct cause of the failure of the dial is a
   `DialError`, the reason is the words of that error, with no lead; else
   the chain as before.
2. A test of the line: each part of 12 bytes or more comes once (the rule of
   the lab script of the errors of podnet).

## Prove

```sh
cargo test -p pod-dns --all-features --test doh_json the_line
```

## Done

2026-12-08, commit `3ab841af2`. `get::dial_words` gives the words of the
`DialError` of a failed dial of a resolver, with no lead; another failure
keeps its chain. Test
`crates/pod-dns/tests/doh_json.rs::the_line_of_a_failed_dial_of_each_resolver_says_each_part_once`
(the line of the dial of the target says each part of 12 bytes or more
once; with the old `failure.chain()` it said "opening the connection" two
times). podnet can remove `network::Worded` after the take.

# T-3854: `pod-devtunnel`: the line of a refused locator names the host that was asked, not the global host (PodUtils/podssh#408)

**Source:** PodUtils/podssh#408 (COORD-171 of podssh, note 1; PodUtils/podssh@T-1177; author COLLABORATOR)
**Category:** defect
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** partial

## Problem

`Management::connect_info` (`crates/pod-devtunnel/src/management.rs`) builds the `shown` host of the line from `self.base.host` (the global host) for each locator, but `url` sends a locator of id and cluster to `cluster_host(cluster)`. A 404 or a 401 for `ID.CLUSTER` then names the global host, not the cluster host that answered. The line is true (the locator names the cluster) but not exact. To reproduce: ask a locator `ID.CLUSTER` of a stand-in that answers 404 and read the line. Note 2 of the issue: the words of `standin.rs` `refused_words("none", _)` ("no token, and the tunnel has no anonymous access") are the stand-in's. The live service's title for a refused create is "Anonymous does not have 'create' access scope". What a read with no token gives waits for podssh's live run (PodUtils/podssh@T-899). Nothing to change for note 2 until that run.

## Premise

- Read: the issue; lines 128 and 129 of `management.rs` (`shown` for `Locator::Name` and `Locator::Id`).
- Not read: the rest of `connect_info`; the live words (PodUtils/podssh@T-899, not run).

## Approach

1. `shown` is the host that `url` asks, for each locator.
2. A test: a refused locator of id and cluster names the cluster host.
3. Note 2: when podssh's live run (PodUtils/podssh@T-899) gives other words for a read with no token, change `refused_words` of the stand-in to match. Until then the entry stays `partial` after step 2.

Done so far (2026-12-09, steps 1 and 2): `Management::origin` (`crates/pod-devtunnel/src/management.rs`) gives the host of a request for a locator (the cluster host for an id); `url` and the `shown` text of `connect_info` both take it. Test: `a_refused_locator_of_an_id_names_the_cluster_host` (`crates/pod-devtunnel/tests/management.rs`; the names of the service resolve to the stand-in by pins; a 404 for `other.usw2` names `usw2.rel.tunnels.api.visualstudio.com`). `cargo test -p pod-devtunnel --all-features`: all pass; `cargo clippy -p pod-devtunnel --all-targets --all-features -- -D warnings`: clean. Step 3 waits for the live run of podssh (PodUtils/podssh@T-899).

## Prove

```sh
cargo test -p pod-devtunnel --all-features
```

# T-3857: `pod-netstack`: a filter of the frames of a guest that drops the packets to the loopback and to the addresses of the host on a user-mode network (PodUtils/podvm#796)

**Source:** PodUtils/podvm#796 (COORD-321 of podvm, PodUtils/podvm@T-2283; author COLLABORATOR)
**Category:** feature
**Milestone:** M2
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

A guest of a podvm machine on the user-mode network of QEMU (libslirp) reaches the services of the host: on `127.0.0.1` through the gateway `10.0.2.2`, and on the addresses of the host itself (on a Google Colab runtime, an unauthenticated Jupyter server at the container address). A user-mode network connects each flow from the stack of the host, so neither libslirp nor passt can refuse the addresses of the host, and podvm has no firewall of the host (no root). COORD-320 asks podos for the option of libslirp that stops the loopback map. podnet and podssh carry user-space networks too, so this is shared code. The ask: a filter of the frames between a QEMU guest and a user-mode network (a `-netdev stream` or `dgram` peer that links libslirp or the network of podnet). It drops each IPv4 and IPv6 packet of the guest whose destination is the gateway, `127.0.0.0/8`, `::1`, or an address of the host (from `pod_hostprobe` `net`), except the DNS of the network. The caller opens the host again with one option. It answers DNS for a host whose resolver is on loopback. Tests: a table of the destinations, and a listener on loopback and on an address of the host. The ask also says: say whether podnet already has the stack for it.

## Premise

- Read: the ask.
- Not read: `pod-netstack` (`stack.rs`, `device.rs`) and `pod-proxy` for a frame pump that a filter can sit on; the user-mode network of podnet.
- Answer to give: whether podnet has the stack (search with `python3 -I scripts/codegraph.py similar frame filter guest loopback`). Answer podvm#796 with a COORD issue.

## Approach

1. Read `pod-netstack` and the stream peer of QEMU in `pod-guest`/`pod-proxy`. Write the answer to the question of podvm.
2. A pure function `verdict(frame, &HostAddrs, &Options) -> Pass|Drop|Dns` over Ethernet frames (IPv4, IPv6; the gateway, `127.0.0.0/8`, `::1`, host addresses; the network's DNS passes).
3. A peer over the stream or dgram netdev that applies it, with one option that opens the host again, and a DNS answer for a resolver on loopback.
4. Tests: the table of the destinations; a listener on loopback and one on a host address are not reachable from the guest side.

## Decision

**Does podnet have the stack for it?** Partly. podnet's `podnet pod` (the crate `podnet-netns` of PodUtils/podnet, read at its `main`) runs the stack of `pod-netstack` over a TUN or a veth wire in a user namespace (its TUN module and `pod_hold::netns::veth`: the wire answers ARP for its gateway and moves IP packets), dials each flow through an upstream (SOCKS5, HTTP, a tailnet) or the host, and has a resolver (its fake DNS, and a second path for a loopback `nameserver`). It has no peer of a QEMU netdev (no stream framing, no DHCP or NDP for a guest NIC, no Ethernet medium in the stack), and its own flows leave from the stack of the host too, so it needs the same guard at its admit. libslirp in QEMU stays the network of a podvm machine; the guard sits in front of it.

**Facts of libslirp** (`src/socket.c` `sotranslate_out`, `src/slirp.c` `get_dns_addr_resolv_conf`, `src/tcp_input.c`, the GitHub mirror `qemu/libslirp`): each address of the IPv4 prefix (`10.0.2.0/24`) and of the IPv6 prefix (`fec0::/64`) that is not the resolver goes to the loopback of the host, not only the gateway. The resolver (`10.0.2.3`, `fec0::3`) goes to the first `nameserver` of `/etc/resolv.conf` (a loopback one too) on the port of the guest, so TCP to `10.0.2.3:8888` reaches `127.0.0.53:8888`. A TCP segment for which libslirp has no socket opens one only when its flags are SYN alone. A guest of slirp on `127.0.0.53` DNS thus works: the guard needs no resolver of its own.

**Design** (calls C2410 to C2413):

1. `pod_netstack::guard::verdict(frame, &HostAddrs, &Options) -> Verdict` (`Pass`, `Dns`, `Drop(Reason)`) over one Ethernet frame, and `verdict_ip` over one IP packet (a TUN of podnet). No state. ARP passes; another EtherType (also VLAN) drops. The table is in `crates/pod-netstack/README.md`, "The guard".
2. `guard::stream::{read_frame, write_frame, pump, serve}`: QEMU's frames on a stream (a 4-byte length in network order, then the frame). The wiring with the QEMU of podos is a `filter-redirector` on the netdev of libslirp, not a second netdev:

```text
-netdev user,id=net0,host-loopback=off,hostfwd=...
-device virtio-net-pci,netdev=net0
-chardev socket,id=guard-out,path=RUN/guard-out.sock
-chardev socket,id=guard-in,path=RUN/guard-in.sock
-object filter-redirector,id=guard,netdev=net0,queue=rx,outdev=guard-out,indev=guard-in
```

   The caller binds the two unix listeners before it starts QEMU and runs `serve` on a thread. `queue=rx` takes the frames that the guest sends to the netdev; `outdev` takes them from QEMU, `indev` gives the frames that pass back after the filter. A stopped pump leaves the guest with no network.
3. `pod_hostprobe::net::{local_v4, local_v6, FIB_TRIE, IF_INET6}`: the addresses of the host.

Left to podvm: the argv above in its machine tier, the `forwards` of its `hostfwd` list in `Options`, a check that the QEMU of podos has `filter-redirector` (`-object help`), and the guest test (a listener of the host on `127.0.0.1` and on an address of the host that the guest cannot reach, and DNS through `10.0.2.3` with a loopback resolver). Left to podnet: `verdict_ip` at its admit of a flow, if it wants the guard.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib guard
cargo test -p pod-hostprobe --all-features --lib net::local
```

## Done

2026-12-10, the commits of T-3857 on the branch `w-guestfilter`. `pod_netstack::guard` (`verdict`, `verdict_ip`, `HostAddrs`, `Network::slirp`, `Options`, `Forward`, `Reason`) and `guard::stream` (`read_frame`, `write_frame`, `pump`, `serve`); `pod_hostprobe::net::{local_v4, local_v6}`; the README section "The guard"; the plant `netstack-guard-host-address-passes`. Tests: 17 of `guard` (the tables `the_table_of_the_ipv4_destinations` and `the_table_of_the_ipv6_destinations`, ARP and NDP, the fragments of IPv4 and IPv6, the extension headers, `the_option_opens_the_host`, the replies of a forward, `allow`, another plan over a TUN packet, `the_host_addresses_of_this_machine_drop`, and over two socket pairs and two unix listeners `the_pump_forwards_the_frames_that_pass_over_two_socket_pairs` and `serve_takes_the_two_chardevs_of_qemu_on_two_listeners`) and 2 of `net::local`. On the test machine of 4 vCPU: each stage of `scripts/agent/check.sh` but the tests passed at `532894ae`; the disk of the machine did not hold the target of the whole test stage, so `cargo test --all-features --no-fail-fast` ran in four groups of packages: 2200, 2159 (at `532894ae`, with T-4365), 2025 and 1806 tests passed, 0 failed. Not measured: a guest of QEMU behind the guard (podvm).

# T-3862: `pod-tls`: `server` takes a P-384 key, or a helper makes a key that it takes (PodUtils/podssh#413, finding 2)

**Source:** PodUtils/podssh#413 (COORD-175 of podssh, finding 2; podcrates T-3231, T-3232; author COLLABORATOR)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod_tls::server` takes a P-256 key only. `crates/pod-tls/src/server.rs` refuses any other curve: "the key's curve is not P-256 (prime256v1), the one that the server takes" (the PKCS #8 check in `server.rs`), and `P256Key` signs `ECDSA_NISTP256_SHA256` only. With rcgen 0.14.11 (T-3232) `rcgen::KeyPair::generate()` makes a P-384 key. A consumer test that makes its own leaf with rcgen's default then fails at the handshake. podssh found it by reading the code. The ask: make `pod_tls::server` take P-384, or give a helper that makes a key it takes (`PKCS_ECDSA_P256_SHA256`).

## Premise

- Read: the issue; `crates/pod-tls/src/server.rs` (the curve check and `P256Key`); the claim is true at this tree.
- Not read: whether a P-384 signer from the `p384` crate is already in the lock; the cost in binary size; T-3231 and T-3232 (they set rcgen's default).

## Approach

1. Prefer the helper: `pod_tls::server::generate_key()` (and a leaf maker) that returns a P-256 key and its PKCS #8 DER. It adds no code to the binary.
2. The error line of the curve check names the helper.
3. Decide whether P-384 is worth its size (ECDSA P-384 signer, `ECDSA_NISTP384_SHA384`); record the call in `docs/decisions.md`.
4. Tests: the helper's key passes the check and a handshake; a P-384 key gives the new line.

## Prove

```sh
cargo test -p pod-tls --all-features server
```

## Done

2026-12-09, the commit of this entry. `pod_tls::server::generate_key()`
makes a P-256 key as PKCS #8 DER (`Zeroizing<Vec<u8>>`) from the entropy of
`pod-core`. It adds no crate that the server lacks, except that `zeroize` is
no longer optional (it is in the tree of rustls). A binary that does not call
it drops the function. The line of the curve check ends with "make a key with
pod_tls::server::generate_key()". `pod_acme::key::Key::generate` calls it, so
one copy of the PKCS #8 head stays. No P-384 signer: call C2075. Tests:
`crates/pod-tls/tests/generate_key.rs` (the key passes the check, a
handshake, a P-384 key gives the new line).

# T-3980: `pod-dns`: the cache of fresh addresses before the system resolver, or beside it (PodUtils/podssh#415, ask 1)

**Source:** PodUtils/podssh#415 (COORD-177 of podssh, ask 1; author COLLABORATOR).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

On a host with no resolver, `pod_dns` asks the system resolver before its
cache. podssh bounds the system resolver at 1 s (`Settings::system`) and
gives the hosts file (`Settings::hosts`), so a first connect with no
resolver and no pin takes about 1 s more than it must. The ask: "the cache
of addresses younger than `FRESH` before the system resolver, or the system
resolver asked beside the cache with the first answer taken."

Confirmed: `Source::ORDER` in `crates/pod-dns/src/order.rs:30` is literal,
pin, hosts, system, cache, DoH, old cache. `resolve_in`
(`crates/pod-dns/src/order.rs:147`) awaits the system step first, and
`Resolver::system` (`crates/pod-dns/src/resolver.rs:177`) waits up to
`Settings::system` or the deadline. The fresh addresses (`Known::fresh`,
`crates/pod-dns/src/resolver.rs:146`) wait behind it.

## Premise

- Read: the files above. `FRESH` is 7 days (`crates/pod-dns/src/memory.rs:29`).
- `Source::falls_back` (`order.rs`) lets a dial ask the later sources when a
  cached address does not connect, so a fresh cache before the system
  resolver keeps a path to the system answer.
- `Source::core` ranks are those of `pod-proxy`; a change of the order
  must keep the ranks of the first sources.
- The rule that the system answer wins over the cache is in the comment of
  `crates/pod-dns/src/lib.rs` (step 5 is the cache). A change of the order
  changes a rule of this crate: the owner decides nothing here, but podnet
  takes the same order, so ask its session (COORD) before the change.
- podnet is asked by COORD-181 (#326): "pod-dns asks the system resolver
  before its cache; may a setting ask the fresh cache beside it". The change
  waits for its answer.
- Not measured: the time of a first connect with no resolver after the
  change.

## Approach

1. Choose one: (a) move `Source::Cache` before `Source::System` in
   `ORDER`, with `falls_back` true for the cache so that a failed dial asks
   the system resolver; (b) a setting `Settings::beside` that races the
   system step with the cache and takes the first answer. Prefer (b) with
   default off, so podnet keeps its order; podssh turns it on.
2. Keep `Source::core` ranks; add no rank.
3. Update the order text in `crates/pod-dns/src/lib.rs`.
4. Tests with the stand-ins of `resolve_in`: a fresh address answers while
   the system step is silent; with no fresh address the system step still
   answers; a stale address stays last.

## Prove

```sh
cargo test -p pod-dns --all-features order
```

```sh
cargo test -p pod-dns --all-features
```

# T-3981: `pod-dns`: a typed hint in `Unresolved` (PodUtils/podssh#415, ask 2)

**Source:** PodUtils/podssh#415 (COORD-177 of podssh, ask 2, optional; author COLLABORATOR).
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The ask: a typed hint in `Unresolved`, for example "give the relay's
address with --relay-addr", so that the words are the crate's for each
consumer. podssh keeps a constant (`PIN_HINT`) meanwhile.

Confirmed: `Unresolved` (`crates/pod-dns/src/cause.rs:103`) holds `causes`
and `line` only. `Unresolved::new` (`cause.rs:85`) takes no hint. The
line of `resolve_in` (`crates/pod-dns/src/order.rs:197`) says what each
source answered and nothing about a pin or the hosts file.

## Premise

- Read: the files above. The hint names an option of one command line; the
  crate must not hold the name of a flag of a consumer.
- Not measured: how podnet words its own line today.

## Approach

1. A type `Hint` (an enum: `Pin`, `HostsFile`) in `cause.rs`, and
   `Unresolved::hints()`, set when no source gave an address and the
   settings allow a pin (`Settings::pins`) or a hosts file
   (`Settings::hosts`). The table of pins is always open to the caller
   (`Resolver::set_pins`), so `Pin` is set for a name that is safe in a
   query; `HostsFile` is set when no hosts file is read or the one set is
   absent.
2. The words of a hint are generic ("a pinned address lets this run skip
   the resolver"). A consumer maps the variant to its own option, or uses
   the words. No flag name in the crate.
3. The `Display` of `Unresolved` stays the same; the hint is not in `line`.
4. Tests: a failed lookup with pins allowed carries `Hint::Pin`; a lookup
   with a literal address carries none.

## Prove

```sh
cargo test -p pod-dns --all-features hint
```

## Done

2026-12-09, the commit of this entry. `Hint` (`Pin`, `HostsFile`, with
`Hint::words`) and `Unresolved::hints()` in `cause.rs`; `Resolver::hints`
sets them in `Known`. The `Display` and the `line` are the same. Test:
`a_failed_lookup_carries_the_hints_and_the_line_stays`.

# T-3991: `pod-ws`: a connection that a server ends under a shape other than `existing` gets one `existing` connection before HTTP/1.1 (PodUtils/podssh#416, ask 2)

**Source:** PodUtils/podssh#416 (COORD-178 of podssh, ask 2; PodUtils/podssh@T-1173; author COLLABORATOR)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`crates/pod-ws/src/h2_road/mod.rs`, `connect_link_with`: the loop `for _ in 0..2` takes the same `shape` in both turns. When `open_on` returns `Carry::Connection` (a GOAWAY, an I/O end, or a refused stream; `Carry::of` at `crates/pod-ws/src/h2_road/mod.rs:155`), the arm retires the connection and the second turn calls `pool.place(config, after, shape)` with the same shape. After two ends the road falls back to HTTP/1.1 with the words "two connections of HTTP/2 ended under the CONNECT, the last: ...". A relay that refuses the browser shape (it ends the connection on the browser SETTINGS) so loses HTTP/2 for a session that `existing` would have carried.

Ask of the source: the second turn uses `Shape::existing()` when the first used another shape, and the words of the road say so (for example "the server ended the browser shape; existing carried it"), so that a client's `-v` line can show it. Acceptance: a stand-in h2 server that sends GOAWAY on the browser SETTINGS gets one `existing` connection, then a session on h2.

## Premise

- Read: `crates/pod-ws/src/h2_road/mod.rs:212` (the loop and its `Carry::Connection` arm, to 275), `Carry` (`crates/pod-ws/src/h2_road/mod.rs:141` to 160), `crates/pod-ws/src/h2_road/shape.rs` (`Shape` is `Copy` and `PartialEq`; `Shape::words`), and `crates/pod-ws/src/h2_road/fallback.rs:64` (`Fallback::words`) and `crates/pod-ws/src/h2_road/dial.rs:127` (`Road::words`), which carry the words of the road.
- The pool keys its connections by host and shape or not: read `Pool::place` before the change. A connection that the pool made under `browser` must not serve the `existing` turn.
- Not measured: a real relay that ends the browser shape.

## Approach

1. In the loop, keep `turn_shape`: the first turn takes `*shape`; after a `Carry::Connection` under a shape that is not `Shape::existing()`, the second turn takes `Shape::existing()`. A first turn under `existing` keeps the present behaviour (same shape twice).
2. Say it in the words: a success on the second turn under a changed shape gives a `Road::Stream` whose `words()` names "the server ended the shape X; existing carried it". Add the field or the variant that `Road` needs, and keep the line short (ASD-STE100).
3. When both turns end, the fallback words name both shapes.
4. A test in `crates/pod-ws/tests/h2_road.rs`: a stand-in h2 server that sends GOAWAY on a connection whose SETTINGS equal the browser's, and serves a connection with the settings of `existing`. `connect_with(.., &Shape::browser())` gives a session on h2, the server counts one connection of each shape, and `road.words()` has the sentence of step 2. A second test: the shape `existing` that the server ends twice falls back to HTTP/1.1 as before.

## Prove

```sh
cargo test -p pod-ws --all-features --test h2_road
cargo test -p pod-relay --all-features h2
```

## Done

2026-12-09, the commit of this entry (T-3991 in its message). `connect_link_with` keeps `turn`: after an end under a shape other than `existing`, the second turn takes `Shape::existing()`; a first turn under `existing` takes it twice, as before. `Road::Reshaped { shared, ended }` carries the result; its words end with "the server ended the browser shape; the existing shape carried the session". After two ends, the words of the fallback name the shapes: "(the shapes: browser, then existing)". `Shape::name` gives `existing`, `browser`, `firefox` or `custom`. `Pool::place` took a connection of any shape: `Conn` now holds its shape, and a session takes only a connection of its own shape. Tests in `crates/pod-ws/tests/h2_road.rs`: `a_connection_ended_under_the_browser_shape_is_followed_by_one_of_the_existing_shape` (a stand-in that sends GOAWAY on the first CONNECT of a connection whose SETTINGS carry MAX_CONCURRENT_STREAMS: two connections, the SETTINGS of the browser then of `existing`, a session on h2), `the_existing_shape_that_a_server_ends_twice_falls_back_to_http1` and `a_connection_of_one_shape_serves_no_session_of_another_shape`; the unit test `each_road_has_its_words`. Checks on the test machine: `cargo test -p pod-ws --all-features` and `cargo test -p pod-relay --all-features` pass; `cargo clippy -p pod-ws -p pod-relay --all-targets --all-features -- -D warnings`, `cargo check --workspace --all-features --all-targets` and `cargo fmt --all --check` are clean. Not measured: a real relay that ends the browser shape. The hand-off line for podssh is in `docs/HANDOFF.md`.

# T-3992: `pod-tls`: a store hook on the ECH `Cache` loads and saves the hits and the misses with their time to live (PodUtils/podssh#416, ask 3)

**Source:** PodUtils/podssh#416 (COORD-178 of podssh, ask 3, optional; PodUtils/podssh@T-1173; author COLLABORATOR)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The ECH `Cache` of `crates/pod-tls/src/ech/cache.rs` (the struct at `crates/pod-tls/src/ech/cache.rs:75`) keeps its names in memory only (`State::names`, with `Entry { found, until }`, and the cooled names). `Cache::lookup` reads the DNS HTTPS record once for a name and keeps the result for `kept_for(ttl)`, or `MISS` (30 s, `crates/pod-tls/src/ech/cache.rs:29`) for a name with no list. A new process starts with an empty cache. podssh's ECH `auto` (PodUtils/podssh@T-1173) reads the record of each relay host once for each process, bounded by podssh at 1.5 s, so each process pays the read again for a host that publishes no list.

Ask of the source: a store hook on `Cache` (load and save of hits and misses with their time to live), so that a consumer can keep them in its own cache directory.

## Premise

- Read: `crates/pod-tls/src/ech/cache.rs` (`Cache`, `State`, `Entry`, `lookup`, `kept_for`, `MISS`, `Lookup`, `Why`) and `Published` in `crates/pod-tls/src/ech/mod.rs:97`.
- The cache uses a `Clock` (`Cache::with_clock`) with `Instant`; a stored entry needs a wall-clock expiry. The hook must convert, and must not trust a stored time that is in the future by more than the ceiling.
- A stored list is data that a local user can change: a consumer that stores it keeps it in a private file (`pod_core::files`), and the hook gives a refused file the same result as no entry. Decide whether a miss that lasts `MISS` (30 s) is worth a store; the entry may store hits and `NoRecord` misses with a longer floor.
- Not measured: the cost of the read for a host with no list, on a real network.

## Approach

1. A trait `Store` (or two closures) with `load(&self, name) -> Option<(Lookup, Duration)>` and `save(&self, name, &Lookup, Duration)`, given to `Cache::with_store`. With no store the behaviour stays.
2. `lookup` asks the store after the memory and before `ask`; `keep` saves what it keeps. A failed load or save is not an error of the lookup.
3. A text form of `Lookup` for a consumer, in a function of the crate, so that each consumer does not write its own (search with `codegraph.py similar` first).
4. Tests with a fake store and a fake clock: a hit survives a new `Cache`; an entry past its time to live is not used; a miss is stored with its time.

## Prove

```sh
cargo test -p pod-tls --all-features ech::cache
```

## Done

2026-12-09, the commit of this entry. `crates/pod-tls/src/ech/store.rs` adds the trait `Store` (`load(&self, name) -> Option<(Lookup, Duration)>`, `save(&self, name, &Lookup, Duration)`, `forget(&self, name)` with a default that does nothing), `Cache::with_store(self, Box<dyn Store>) -> Cache`, `Lookup::to_text() -> Option<String>` and `Lookup::from_text(&str) -> Option<Lookup>` (`list BASE64` or `none`; a failed read and a cooled name have no text; base64 is the one codec of the crate), and the wall-clock helpers `expires_at(now, ttl) -> u64` and `left_until(expires, now) -> Option<Duration>`, which refuses an expiry that has passed or is more than `CEILING` ahead. The store gives the time that is left, so the cache holds no wall clock. `lookup` asks the store after the memory and before `ask`; a load of a failure or of a time over `CEILING` is no entry; `keep` saves a list with its time and a miss with at least `NO_TTL`; a failed read is not saved; `refused` calls `forget`. With no store the behaviour is the same. Tests in `crates/pod-tls/src/ech/cache_store_tests.rs`. No release notes draft is open. Commands: `cargo fmt --all --check`, `cargo clippy -p pod-tls --all-targets --all-features -- -D warnings`, `cargo test -p pod-tls --all-features`: green.

# T-4216: `pod-dns`: `txt::Answer` keeps the type of each record that it does not read (PodUtils/podssh#349, ask 9)

**Source:** PodUtils/podssh#349 (COORD-139 of podssh, ask 9, an open ask at `v0.88.0`; author COLLABORATOR).
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

"`pod_dns::txt::Answer` keeps the type of each record that it does not
read, so a caller sees an address in the answer to a TXT question." A
resolver or a captive network can answer a TXT question with an `A`
record. The reader skips it, so the caller sees an empty answer and
cannot tell it from a name with no TXT record.

## Premise

- Read: `read` of `crates/pod-dns/src/txt.rs` pushes `Record::Txt` and
  `Record::Cname` for the class IN records of the answer section and
  passes over each other record in the arm `_ => {}`. `Record` has two
  variants and is not `non_exhaustive`; `Answer` has `txt()` and
  `cnames()`.
- Not read: the callers of `Record` in podssh and podnet (a new variant
  breaks a `match` that has no other arm; a public API can change in any
  version).

## Approach

1. Add `Record::Other(u16)`: the type of a class IN record of the answer
   section that the reader does not decode. Its data is not kept.
2. Add `Answer::others() -> Vec<u16>` (the types, in order). Document that
   `txt()` and `cnames()` do not change.
3. Fix the callers in this repository (`pod-link`, `pod-dns`) and the notes
   of the release ("Breaking changes": a new variant of `Record`).
4. Tests: an answer to a TXT question with an `A` record and a TXT record
   gives `others() == [1]` and the TXT bytes; an answer with an `AAAA`
   record alone gives `others() == [28]` and no TXT.

## Prove

```sh
cargo test -p pod-dns --all-features txt
```

## Done

2026-12-09, the commit of this entry. `Record::Other(u16)` in `crates/pod-dns/src/txt.rs` holds the type of a class IN record of the answer section that `read` does not decode; `Answer::others() -> Vec<u16>` gives the types in order. `txt()` and `cnames()` do not change. `Record` is not `non_exhaustive`, so the new variant is a breaking change for a `match` with no other arm: the hand-off line says it. No caller in this repository matches `Record`. Tests: `an_answer_keeps_the_type_of_a_record_that_it_does_not_read` and `an_answer_gives_its_txt_strings_its_cnames_and_its_opt_record` (`crates/pod-dns/src/txt/tests.rs`).

# T-4366: `pod-netstack`: the guard of the host passes an IPv4 fragment with IP options, DHCP to the IPv6 gateway and the addresses that the host gets later

**Source:** the security review of T-3857 (`git diff 7af2aed0 w-guestfilter`)
**Category:** defect
**Milestone:** M2
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The review of `pod_netstack::guard` against the source of libslirp (`src/ip_input.c`, `src/udp.c`, `src/tcp_input.c`, `src/socket.c` of `qemu/libslirp`) and of QEMU (`net/net.c`, `net/filter-mirror.c` of `qemu/qemu`) found these ways around the guard:

1. P1. `ip_input` gives `tcp_input` and `udp_input` the header length of the fragment that completes a datagram, but the datagram keeps the header of its first fragment. A first fragment to the resolver `10.0.2.3` with 40 bytes of IP options and UDP port 53 after them passes as `Verdict::Dns`; a last fragment with no options passes as a later fragment to the resolver. libslirp then reads the UDP or TCP header in the options: a SYN to `10.0.2.3:8888` opens `127.0.0.53:8888` on the host, and each service of the host on the wildcard address answers there.
2. P3. UDP port 67 to the IPv6 gateway `fec0::2` passed as DHCP. libslirp has no DHCP on IPv6: it sends the datagram to `[::1]:67`.
3. P2. `HostAddrs` is one read at the start. An address that the host gets later (DHCP, a new bridge, an IPv6 privacy address) passes.
4. P3. A NAT64 (`64:ff9b::/96`) or 6to4 (`2002::/16`) address with an IPv4 address of the host, the loopback or the metadata server passed; a translator can send it back to the host.
5. P3. A frame with the EtherType of IPv4 and an IPv6 packet (or the reverse) was read by its version nibble. libslirp drops it (`ip_v` check), so it was no way around the guard, but the guard read another packet than the network.

## Premise

- Read: `crates/pod-netstack/src/guard.rs`, `guard/packet.rs`, `guard/stream.rs`, `crates/pod-hostprobe/src/net/local.rs`; libslirp `src/ip_input.c` (`ip_input`, `ip_reass`, `ip_stripoptions`), `src/udp.c` (`udp_input`), `src/tcp_input.c` (the SYN check of a new socket), `src/socket.c` (`sotranslate_out`), `src/ip6_input.c` (no extension header, no reassembly); QEMU `net/net.c` (`qemu_send_packet_async_with_flags`), `net/filter.c`, `net/filter-mirror.c`.

## Approach

1. `guard/packet.rs`: an IPv4 fragment (more fragments or an offset) with a header longer than 20 bytes is malformed.
2. `verdict`: the IP version must be that of the EtherType. DHCP passes to an IPv4 gateway or to the broadcast address only.
3. `class`: an IPv4 address in a NAT64 or a 6to4 address has the class of that IPv4 address.
4. `guard::HostWatch`: the addresses of the host, read again when the last read is older than an interval; `pod_hostprobe::net::local_addrs` gives the addresses from the two texts.
5. Calls C2414 and C2415.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib guard
cargo test -p pod-hostprobe --all-features --lib net::local
sh scripts/plant-each.sh netstack-guard-fragment-options-pass
```

## Done

2026-12-10, the commit of T-4366 on the branch `w-guardrev`. Tests in `crates/pod-netstack/src/guard/tests/bypass.rs`: `a_fragment_with_ip_options_drops` (fails with the fix out: the plant `netstack-guard-fragment-options-pass`), `dhcp_to_the_ipv6_gateway_drops`, `a_packet_of_the_other_ip_version_drops`, `an_ipv4_address_in_nat64_or_6to4_keeps_its_class`, `an_address_that_the_host_gets_later_drops`. The direction of `queue=rx` is correct: `net/net.c` gives a frame that the NIC sends to the filters of its peer with `NET_FILTER_DIRECTION_RX` (`filter_receive(sender->peer, NET_FILTER_DIRECTION_RX, ...)`), so a filter with `queue=rx` on the netdev of `-netdev user` sees each frame from the guest to libslirp. Residual risks: C2415.

# T-4370: `pod-identity`: `net` serves a caller that writes the document and words its own refusals (PodUtils/podssh#428, COORD-189)

**Source:** PodUtils/podssh#428 (COORD-189 of podssh; entries 1242 and 1249 of podssh; author COLLABORATOR).
**Category:** feature
**Milestone:** M2
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh keeps its own reader of a net's document because `pod_identity::net` cannot replace it. Four asks (ask 5, `Member::ranges` and `TICKETS`, is not an ask: they stay in podssh):

1. The refusals of the form and of `requires` use the words "which this program does not read; update it" and "update it, then take the document again". podssh words them with its own name and update command, and its tests pin those words. Ask: a typed error, or the program name and the update command as parameters.
2. The owner's side: podssh writes on the document, so it needs `Doc::new`, `to_bytes`, `next`, `next_whole` and `member_value`, or `from_value` and the whole object public.
3. `net::sign::check_owner` must refuse a signature made with a certificate with its own cause ("is signed with a certificate; a net's owner signs with a plain key"); now `SshSig::from_pem` gives the words of ssh-key.
4. The policy of a node: the `Want`s of a node, a route, an exit and a range beside `Want::Relay`, with the words of `from` and `to`, and the owner's strict `checked`; or the `Policy` and `Rule` of the crate with the rule of podssh as free functions over them.

## Premise

- Read: the issue; `crates/pod-identity/src/net.rs`, `net/policy.rs`, `net/sign.rs`; podssh's `crates/podssh-cli/src/net/{doc,sign,policy,policy_words}.rs` on `main`.
- podssh's route word takes `check_node_name` (`pod_core::names`), and its range is `pod_relay_core::ssh::ranges::Range`. `pod-relay-core` links no `pod-core` (call C1773), and it takes `pod-identity` as an option, so the crate reads a range with `pod_core::deny::Net`, which has the same reading.

## Approach

1. Read the files above and the reader of podssh; write the exact shape of each ask in this entry.
2. Ask 1: a typed refusal with the program name and the update command as data. Ask 2: the owner's side as public methods. Ask 3: the own cause in `check_owner`. Ask 4: the `Want`s and the strict `checked`.
3. A test for each ask; a draft line for podssh in `docs/HANDOFF.md`.

## Prove

```sh
cargo test -p pod-identity --all-features net
```

## Done

2026-12-10, the commit of T-4370 on the branch `w-netdoc`. The API is call C2419. Ask 1: `net::Program { name, update, clear }` and `net::PROGRAM`; `Doc::parse_as`, `sign::verify_as` and `sign::verify_signed_as` word the refusals of the form and of `requires` as "which this NAME does not read; UPDATE" and "UPDATE, then take it again"; a `Doc` keeps its program for the next document and for `policy::checked`. Ask 2: `Doc::new` (with a `Program`), `Doc::to_bytes`, `Doc::next`, `Doc::next_whole`, `Doc::program` and `net::member_value` are public. Ask 3: `sign::check_owner` reads the type of the signer's key from the armour, and refuses a certificate with "WHAT is signed with a certificate; a net's owner signs with a plain key"; before, ssh-key read the certificate as another key, and the refusal named a wrong key. Ask 4: `policy::Want` has `Node`, `AnyOf`, `Exit`, `Egress` and `Addr` beside `Relay`, with podssh's words; `Src` and `Dest` (`net::policy_words`) read each word of podssh; `policy::checked`, `FROM_FORMS` and `TO_FORMS` are public. Fix in place: `pod_core::deny::Net::parse` refused no sign in the prefix (`10.0.0.0/+8`); it takes digits alone now, as `Range::parse` does. Tests: `crates/pod-identity/src/net/owner_tests.rs` (`the_refusals_of_the_form_and_of_requires_name_the_caller_s_program`, `the_owner_writes_the_next_document_and_keeps_each_field_it_does_not_know`, `a_signature_made_with_a_certificate_is_refused_with_its_own_cause`), `crates/pod-identity/src/net/policy_tests.rs` (`a_node_a_route_an_exit_and_a_range_are_reached_by_their_words`, `the_owner_s_check_refuses_each_word_that_it_does_not_read_in_the_caller_s_words`), `a_net_clears_its_host_bits_and_holds_its_range` (`crates/pod-core/src/deny/tests.rs`). The plant `identity-net-signed-with-a-certificate` lets a certificate through, and the test of ask 3 fails. Ask 5 stays podssh's (`Member::ranges`, `TICKETS`).

# T-4528: `pod-ws`: `watch_liveness` counts a client that nobody reads as silent, and the default `bridge` cuts its raw stream at a Close

**Source:** the work of T-4522.
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

1. `RelaySession::watch_liveness` counts an interval with no frame as a missed answer, also while its caller does not call `read_frame`. A caller that waits in a write to a stalled target reads nothing, so after the permitted intervals the watch ends a session whose far end answers each Ping.
2. `bridge` and `bridge_observing` (`Copying::linger` is none) drop the raw stream at once after a Close of the far end. A TCP socket that closes with unread bytes is reset, and its peer can lose bytes that it did not read.
3. With no linger, the bridge waits with no bound for the answer to its own Close. A session with no idle bound and a far end that never answers hold the bridge and its raw stream for ever.

## Premise

- Read: `crates/pod-ws/src/session.rs`, `crates/pod-ws/src/bridge.rs`, and the callers `crates/pod-cloudflare/src/ws.rs`, `crates/pod-devtunnel/src/live.rs` and `crates/pod-relay/src/stream.rs`. The watch has callers in `pod-egress`, `pod-relay`, `pod-relay-serve`, `pod-session`, `pod-transit` and `pod-wormhole`.
- Read: `crates/pod-cloudflare/src/ws.rs` bridges a session with no idle bound to a TCP or Unix socket, so parts 2 and 3 reach it. `crates/pod-relay/src/stream.rs` bridges to memory, which has no reset: a linger makes only its end later there.
- A watch that does not count while nobody reads finds a dead link later: a caller whose target stalls on a dead link then waits for the retransmission limit of TCP, in place of the permitted intervals. That caller gets a worse behaviour, so the change is not safe for each present caller.
- Not measured: how often a caller stalls past the permitted intervals.

## Approach

1. Keep the time when a read last waited for the socket. Count an interval as missed only when a read waited for the whole interval. Give the watch a second bound for a session that nobody reads, so that a dead link still ends.
2. Move `crates/pod-cloudflare/src/ws.rs` and `crates/pod-devtunnel/src/live.rs` to `bridge_with` with a linger and `holding_close_answer`. Keep the default for the callers that bridge to memory.
3. Bound the wait for the answer to a Close in the default too, with a time that is longer than a slow far end needs.
4. A test for each part that fails on the present code, and the tests of each caller.

## Prove

```sh
cargo test -p pod-ws --all-features
cargo test -p pod-cloudflare --all-features
cargo test -p pod-relay --all-features
```

## Correction

2026-12-25, a fourth part (T-2049). `watch_liveness` ends no session before
the first Pong, so a link that dies before it is never found by the watch.
The node of the reverse road has its own watch since then
(`crates/pod-relay/src/reverse/watch.rs`). The other callers, by reading:

- `crates/pod-relay/src/reverse/operator.rs`: no idle bound, so a plain
  session on such a link waits until TCP gives up. A session of the
  resumable layer finds it by the `PING` of the layer.
- `crates/pod-relay-serve/src/ssh/reverse/operator.rs`: no idle bound, so an
  operator that went away keeps its place at the node until TCP gives up or
  the pair ends.
- `crates/pod-relay-serve/src/ssh/reverse/node.rs`, a carrier: the watch
  waits by intent, as the stream of the user can be slow.
- `crates/pod-session/src/ws_link.rs`: the dead time of the layer (30 s) ends
  the link.
- `crates/pod-wormhole/src/mailbox.rs`,
  `crates/pod-wormhole/src/mqtt/broker.rs`,
  `crates/pod-wormhole/src/nostr/relay.rs` and
  `crates/pod-wormhole/src/tracker/link.rs`: the watch starts again at each
  message, and they dial with no idle bound. A deadline of the caller bounds
  each wait for an answer, so the exchange ends late, and it does end.
- `crates/pod-egress/src/carry.rs`, `crates/pod-egress/src/vless/ws.rs`,
  `crates/pod-egress/src/wisp/mux.rs` and `crates/pod-transit/src/meet.rs`:
  the idle bound of 90 s ends the session, where the caller keeps the
  default.
- `crates/pod-portal/src/carry.rs`: it counts no missed answer by intent, and
  the idle bound of its read finds a dead client.

The first two need the repair: end a session with no first Pong after a
longer time, as the node does. Decide it with part 1, as both change the
count of the same function.

# T-4533: `pod-netstack`: the data to the app goes in pieces of 4 KiB, and a read gives one piece

**Source:** podnet's measurement of `podnet route` against `passt` (PodUtils/podnet@T-961).
**Category:** defect
**Milestone:** M2
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

One stream out of a guest of `podnet route` has 0.26 of the speed of `passt` and uses 7.4 times its CPU for each GB. For
one frame of 64 KiB, podnet makes 15.9 sends of 4 KiB to the client; `passt` makes 0.29.

## Premise

- Read: `move_to_app` in `crates/pod-netstack/src/stack/service.rs` gives the app events of at most 4096 bytes
  (`APP_CHUNK`), each in a new `Vec`. `poll_read` in `stack/socket.rs` gives the bytes of one event for each call. The
  copy loop of a consumer then makes one write for each 4 KiB.
- Read: the bound of a slow reader is the 64 places of the channel, so it is 256 KiB only while an event has 4 KiB.

## Approach

1. An event holds at most 64 KiB. The bound of what the app holds is 256 KiB, counted in bytes, in the channel and in
   the stream (`stack/held.rs`).
2. A read fills its buffer from the events that are there. It waits only when it has no byte. An end behind the bytes
   goes to the next read.
3. The stack ends a connection after the socket has no byte: with a bound in bytes, the channel can have a place for the
   end while bytes wait in the socket.
4. A stream gives its buffer back after the last byte of it.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib held
cargo test -p pod-netstack -p pod-warp -p pod-wg -p pod-hold --all-features
sh scripts/plant-each.sh netstack-slow-reader-has-no-bound netstack-read-gives-one-event
sh scripts/plant-each.sh netstack-end-before-the-bytes-of-the-socket netstack-receive-with-no-room
```

## Done

2026-12-25, the commit of T-4533. Tests in `crates/pod-netstack/src/stack/tests/held.rs`:
`an_app_that_reads_nothing_holds_a_bound_of_bytes_in_few_events`,
`a_read_takes_what_is_there_and_an_idle_stream_keeps_no_buffer`, `the_end_comes_in_the_read_after_the_bytes`. The four
plants of the Prove are caught.

Measured with podnet on one machine with 4 CPUs (a UML guest), a TAP as the guest, 9 rounds in alternation: the program
before, the program after, and `passt`. A rank test of the 9 and 9 samples gives p < 0.05 for four lines: the
speed of one stream out of the guest at both MTUs, its CPU at the MTU of 1500, and the speed of the stream that the guest
opened (p = 0.03). The CPU at the MTU of 65520 has p = 0.19. It gives no other difference, also in the lines that are not here. The echo has
the same median.

| line | unit | n | before: p50 | p95 | after: p50 | p95 | after / before | `passt`: p50 |
|---|---|---|---|---|---|---|---|---|
| echo 1 B, published port | us | 27000 | 267 | 1630 | 267 | 1800 | 1.00 | 283 |
| 1 stream into the guest, MTU 65520 | MB/s | 9 | 270 | 297 | 271 | 305 | 1.00 | 512 |
| 1 stream out of the guest, MTU 65520 | MB/s | 9 | 92.6 | 106 | 109 | 121 | 1.17 | 318 |
| CPU of the router for 1 GB out of the guest, MTU 65520 | s | 9 | 14.4 | 19.2 | 13.5 | 16.5 | 0.94 | 1.46 |
| 8 streams out of the guest, MTU 65520 | MB/s | 9 | 107 | 119 | 111 | 122 | 1.03 | 314 |
| 1 stream out of the guest, MTU 1500 | MB/s | 9 | 35.9 | 40.1 | 40.7 | 49.0 | 1.13 | 122 |
| CPU of the router for 1 GB out of the guest, MTU 1500 | s | 9 | 28.4 | 35.3 | 18.3 | 20.0 | 0.64 | 6.07 |
| 1 stream out of the guest, opened by the guest, MTU 65520 | MB/s | 9 | 85.1 | 104 | 105 | 118 | 1.24 | 168 |

System calls of podnet for one 64 KiB out of the guest (`strace`, one run): 15.8 sends to the client before, 1.00 after.
The time for each GB at the MTU of 65520 stays high: the sends were not the main cost there.

# T-4551: `pod-netstack`: the events of a stack stay in memory when nobody reads them

**Source:** podnet, 2026-12-25: `podnet route` after 40,000 short connections and 75 s of rest, three times in one process, holds 10.4, 17.1 and 23.8 MiB.
**Category:** defect
**Milestone:** M1
**Priority:** P0
**Effort:** S
**Status:** partial

## Problem

`NetStack::new` makes an unbounded channel of `StackEvent` and keeps its receiver for `take_events`. Each connection sends two events, and each datagram of a program sends one. No consumer takes them, so they stay for as long as the stack runs.

## Premise

- Measured by podnet: about 175 bytes stay for each connection.
- Read: `udp_service.rs` sends `StackEvent::Datagram` for each datagram. Measured by podnet with 100,000 datagrams a step on two hosts: 85.4 to 85.8 bytes stay for each datagram into a guest, and 79 for each one from a guest over WARP. With this repair the line of WARP is 0.
- Read: no crate of this workspace calls `take_events` but one test. podnet says the same of its code and of podssh's.

## Approach

The channel is made when the caller takes the stream (`stack/events.rs`), and a stack with no taker sends nothing. The stream has the events from the call on, and ends with the reactor.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib events
```

podnet repeats its 40,000 connections with the tag.

# T-4570: `pod-warp`: `route::set_dns` in a network namespace can change the resolver of the host

**Source:** podnet (PodUtils/podnet@T-974), 2026-12-26: `podnet warp up --tun` inside a network namespace.
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`set_dns` writes the resolver file, or asks `systemd-resolved`, of the mount namespace that it sees. A process in a network namespace of its own often shares both with the host. The host then gets the resolver of the tunnel, and the namespace gets none.

## Premise

Measured by podnet on a test machine: the resolver of the host changed for one to two minutes. podnet has a repair of its own and calls this function no more.

## Approach

Change a resolver only when it belongs to the same network namespace, and say what to do when that is not proven. podnet's rules: the listening socket of `systemd-resolved` is in this namespace; process 1 has the same network namespace, or the same network devices; a file that `systemd-resolved` of the host writes stays as it is.

## Prove

```sh
cargo test -p pod-warp --all-features --lib route
sh scripts/ci/root-resolver-tests.sh
sh scripts/plant-each.sh warp-resolver-of-the-host
```

A test in a network namespace (it needs root) finds the file of the host as it was.

## Done

2026-12-26, the commit of this entry. `crates/pod-warp/src/route/place.rs`: `set_dns` and `reconcile` ask it. A file of a namespace has a record and a lock of its own. A refused `set_dns` is `Unavailable`. Tests: `route::place::tests::a_namespace_with_the_file_of_the_host_changes_nothing` and `a_network_namespace_leaves_the_file_of_the_host` (`crates/pod-warp/tests/resolver_namespace.rs`, as root). Each plant is caught.

# T-4571: `pod-proxy`: a refused CONNECT with no length waits for its body

**Source:** podnet (PodUtils/podnet@T-975), 2026-12-26.
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A proxy can refuse a CONNECT with `403` or `503`, give no `Content-Length`, and keep its connection open. The client then waits for a body that does not come: podnet measured 2.0 to 2.9 s for each dial. A program that has another way loses this time each time.

## Premise

Read: `connect.rs` reads the body of a refusal for its reason, with a bound of its own.

## Approach

The status decides the refusal at once. Read a body only when a length or chunks announce one, or when bytes are there already.

## Prove

```sh
cargo test -p pod-proxy --all-features connect
sh scripts/plant-each.sh proxy-refusal-waits-for-a-body
```

A proxy that refuses with no length and stays open: the dial ends in less than 100 ms, with the status in its words.

## Done

2026-12-26, the commit of this entry. A refusal with no length looks 20 ms for bytes. An announced body has 2 s in all, where each read had 2 s before. The first line of a chunked body is its text now, and not the size of its first chunk. Tests: `connect::tests::a_refusal_with_no_length_waits_for_no_body` and `connect::tests::an_announced_body_has_its_time`. Each plant is caught.

# T-4563: `pod-netstack`: a segment behind the receive buffer stops the reactor

**Source:** a report on `pod-netstack`, 2026-12-25.
**Category:** defect
**Milestone:** M1
**Priority:** P0
**Effort:** S
**Status:** done

## Problem

A hostile TCP peer could stop a stack: one segment behind the receive buffer, before the first ACK of the stack, makes smoltcp panic later. Each connection of the stack then ends.

## Premise

- Read: smoltcp 0.14.0 counts the window of its SYN and of its SYN-ACK with the scale of the receive buffer. On the wire that window has no scale. For most sizes over 65535 bytes the counted window ends behind the buffer.
- Proven by the test, when the stack listens and when it connects.

## Approach

The fork `pod-smoltcp` (`vendor/patches/smoltcp/0002-window-of-a-syn.patch`) keeps the scale with which the peer reads the last window. `tcp_buffer` stays what the caller asked. The fork asks for `heapless` 0.9.4: the versions before it have RUSTSEC-2026-0574 to RUSTSEC-2026-0578, and smoltcp reaches none of them. It builds alone with its default features, as `scripts/ci/each-crate.sh` asks of each member.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib hostile
python3 -I scripts/check-vendor.py
sh scripts/plant-each.sh netstack-syn-window-is-scaled
```

## Done

2026-12-26, the commit of this entry. Tests: `stack::tests::hostile::a_segment_behind_the_receive_buffer_stops_no_stack` and `stack::tests::storm::random_segments_stop_no_stack`. `cargo test --all-features` of `pod-netstack`, `pod-warp`, `pod-wg` and `pod-hold` passes, and each plant is caught. A fuzzer of the patched TCP core sent 42 million packets with no panic.

# T-4564: `pod-netstack`: a SYN of the peer before the own SYN left stops the reactor

**Source:** a review of the TCP core of smoltcp 0.14, 2026-12-26.
**Category:** defect
**Milestone:** M1
**Priority:** P0
**Effort:** S
**Status:** done

## Problem

The own SYN of a connect waits while the outbound queue is full. A SYN of the peer with no ACK that comes first makes smoltcp panic. The peer must know or guess the local port.

## Premise

- Read: `last_scaled_window` subtracts the next number from a window that the stack did not tell yet.
- Proven by the test.

## Approach

`vendor/patches/smoltcp/0003-no-window-told.patch` compares first. Two SYNs that cross still open a connection.

The way to this panic has a second lock since T-4568: while the link is full, the reactor does not ask smoltcp for the next poll. The patch stays necessary, as another user of the interface asks, and the fuzzer does. The plant opens both locks: with one open, the test passes.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib presyn
cargo test -p pod-netstack --all-features --test hostile_fuzz
sh scripts/plant-each.sh netstack-window-before-the-own-syn
```

## Done

2026-12-26, the commit of this entry. Tests: `stack::tests::presyn::a_syn_of_the_peer_before_the_own_syn_stops_no_stack`, `stack::tests::presyn::two_syns_that_cross_give_a_connection` and `no_packet_of_a_hostile_peer_panics`. `cargo test --all-features` of `pod-netstack`, `pod-warp`, `pod-wg` and `pod-hold` passes, and each plant is caught. A fuzzer of the patched TCP core sent 42 million packets with no panic.

# T-4565: `pod-netstack`: a RST in a window that does not exist stops the reactor

**Source:** a review of the TCP core of smoltcp 0.14, 2026-12-26.
**Category:** defect
**Milestone:** M1
**Priority:** P0
**Effort:** S
**Status:** done

## Problem

Each peer that reaches a listener could stop a stack, with the default settings and no guess. A socket that a RST sends back to LISTEN keeps the window of the last peer, and a FIN at the last byte of a window leaves a window that ends before its start. A RST half the sequence space away passes the check of such a window, and smoltcp panics.

## Premise

- Read: the comparison of two sequence numbers half the space apart says "before" for each order.
- The kept scale also took the window scaling from the next peer.
- Both ways are proven by tests.

## Approach

`vendor/patches/smoltcp/0004-listen-again.patch` resets the socket. `vendor/patches/smoltcp/0005-window-end-before-its-start.patch` puts the end of a window at its start or behind it.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib across
cargo test -p pod-netstack --all-features --lib presyn
cargo test -p pod-netstack --all-features --test hostile_fuzz
sh scripts/plant-each.sh netstack-listens-again-with-the-old-window netstack-window-ends-before-its-start
```

## Done

2026-12-26, the commit of this entry. Tests: `stack::tests::across::a_reset_before_the_syn_ack_meets_no_window_of_the_last_peer`, `stack::tests::across::a_reset_after_a_fin_at_the_end_of_the_window_stops_no_stack` and `stack::tests::presyn::a_listen_socket_keeps_nothing_of_a_handshake_that_a_reset_ended`. `cargo test --all-features` of `pod-netstack`, `pod-warp`, `pod-wg` and `pod-hold` passes, and each plant is caught. A fuzzer of the patched TCP core sent 42 million packets with no panic.

# T-4566: `pod-netstack`: a panic in smoltcp ends one socket, and not the stack

**Source:** T-4563 to T-4565, 2026-12-26: three packets of a hostile peer could each stop a stack.
**Category:** feature
**Milestone:** M1
**Priority:** P0
**Effort:** S
**Status:** partial

## Problem

A panic in smoltcp ends the reactor, and with it each connection of the stack. The next fault of this kind would stop a router again.

## Premise

- Read and tested: after a panic with unwinding, nobody waits for ever. A read, a write, a handshake and a UDP receive end with `ConnectionReset` and the cause, a new command and an accept with `BrokenPipe`. `NetStack::stop_reason` and `NetStack::stopped` give the cause. Before this entry, an accept did not name it.
- Read: with `panic = "abort"`, a panic ends the process. `PodUtils/podssh`, `PodUtils/podvm` and `PodUtils/podrunner` build so, and `PodUtils/podnet` does not.
- Read in smoltcp: one call works on one packet, on the interface and on one socket at a time. The marker of the fork (`Interface::socket_at_work`) names that socket.

## Approach

1. `Core::caught` in `crates/pod-netstack/src/stack/net.rs` runs the work on one inbound packet, one poll of the outbound packets and the look at the timers, and catches a panic.
2. After a panic, each part that can be half changed goes away: the packet, the socket at work and the interface with its fragments. The app of a TCP socket reads a reset with its cause, and the peer gets a RST. A UDP socket loses its datagrams and keeps its port.
3. `NetStats::panics` counts each one. The log tells the place, the protocol and the sizes, never the bytes.
4. The stack stops in the way of the Premise after 1000 panics in a minute, or after 16 for which neither a packet nor a TCP socket went away.
5. `panic_is_caught` tells a panic hook that the net catches this panic.
6. A test of a hostile segment asks for zero caught panics: the net hides them.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib net::
sh scripts/plant-each.sh netstack-net-catches-nothing netstack-net-keeps-the-socket
sh scripts/plant-each.sh netstack-broken-socket-gives-its-memory-back
```

The cost on the fast path is under 1 % of the CPU: two builds, one with the net and one without it, in alternation.

# T-4567: `pod-netstack`: the first sequence numbers of smoltcp follow from some of them

**Source:** a review of the TCP core of smoltcp 0.14, 2026-12-26.
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

smoltcp takes each first sequence number from a small generator. A peer that sees some of them can compute the next ones, and can then forge segments of another connection.

## Premise

- Read: the seed is `StackConfig::random_seed`, the time by default. The ephemeral port gives bits of the same seed.
- Not measured: how many numbers a peer needs.

## Approach

RFC 6528: a keyed hash of the four-tuple and a clock, with a key from the random source of the host.

## Prove

```sh
cargo test -p pod-netstack --all-features --test sequence
sh scripts/plant-each.sh netstack-sequence-key-is-the-seed netstack-sequence-is-a-clock
sh scripts/plant-each.sh netstack-port-tells-another-one
```

## Done

2026-12-26, the commit of this entry. `vendor/patches/smoltcp/0010-first-sequence-numbers.patch` and `drawn_key` in `crates/pod-netstack/src/stack/net.rs`. Tests: `the_numbers_of_the_same_two_ends_rise` and `the_numbers_of_other_ends_follow_from_nothing` (`crates/pod-netstack/tests/sequence.rs`). Each plant is caught.

The hash is `siphasher` 1.0, which `Cargo.lock` had already and which needs no `std`. Its own tests have the 64 vectors of the paper, so the fork has no code of its own that keeps the key.

The ephemeral ports have a key of the system too (`ephemeral_port` in `crates/pod-netstack/src/stack/reactor.rs`, RFC 6056, algorithm 3). A port gave the low 14 bits of the seed, and with them each other port. Test: `a_port_does_not_tell_another_one`. `random_seed` gives the numbers of the IPv4 fragments only.

# T-4568: `pod-netstack`: a full outbound queue stops the timers of the sockets behind the first one

**Source:** podnet: flows live past their time limit; and a reading of smoltcp 0.14, 2026-12-26.
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The egress of smoltcp stops at the first socket that finds no room, always from the first slot. The time limits, the keepalives and the ends of the sockets behind it do not run while the outbound queue is full.

## Premise

- Read: `socket_egress` leaves its loop at a full device.
- Measured with a patch that goes on with the loop: no app sees its time limit while the link has no room. The stack tells an app the end of a socket only after smoltcp sent the RST (`close_and_check`), and the RST finds no room.
- Read: the first slot also takes each free place first, so a busy first socket can hold the others for as long as it has data.

## Approach

1. Go on with the loop, with no second ask of the device in one pass.
2. Tell the app the end of a socket at its time limit, and keep the socket until its RST left.
3. Start each pass at another socket: the first one that found no room in the pass before.
4. Do not ask smoltcp for the next poll while the link has no room: each socket with data answers "now", and the reactor runs about 1000 times in a second. Look at the time limits each 100 ms, and wake when a quarter of the queue is free.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib no_room
sh scripts/plant-each.sh netstack-full-link-stops-the-timers netstack-first-socket-takes-the-link
sh scripts/plant-each.sh netstack-full-link-makes-a-loop netstack-end-waits-for-a-full-link
```

## Done

2026-12-26, the commit of this entry. Tests in `crates/pod-netstack/src/stack/tests/no_room.rs`: `a_full_link_stops_no_time_limit`, `a_full_link_makes_no_loop_and_room_wakes_the_stack`, `the_sockets_take_the_room_in_turn`. Each of the four plants undoes one step and is caught. The patch of the fork is `vendor/patches/smoltcp/0008-egress-goes-on.patch`.

# T-4572: `pod-netstack`: a full outbound queue loses a fast retransmit, and the connection hangs

**Source:** a reading of smoltcp 0.14, 2026-12-26.
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Three ACKs of one number ask for a segment again. When the outbound queue is full at that time, smoltcp forgets the request. Its timer is off then, so nothing sends the segment, and the connection hangs.

## Premise

- Read: `dispatch` clears `pending_fast_retransmit` before the send.
- Proven by the test, which fails with no patch.

## Approach

`vendor/patches/smoltcp/0007-fast-retransmit-with-no-room.patch` sets the request again when the send fails.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib no_room
sh scripts/plant-each.sh netstack-fast-retransmit-lost
```

## Done

2026-12-26, the commit of this entry. Test: `stack::tests::no_room::a_fast_retransmit_that_finds_no_room_goes_later`. The tests of `pod-netstack` pass, and the plant is caught.

# T-4538: `pod-core`: a UDP server on Windows ends at a client that closes its port before the answer

**Source:** the first run of the tests on a Windows machine, and a reading of each receive loop.
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Windows fails the next receive of a UDP socket with `WSAECONNRESET` (10054) when a datagram that it sent came to a closed
port, also on a socket that is not connected. A datagram larger than the buffer gives `WSAEMSGSIZE` (10040). The socket is
good. These loops ended at it, with no line in the log: the DNS forwarder (`Proxy::serve_dns`) and the UDP ASSOCIATE of
`pod-warp`, the listener of the ntp carrier, the reader of the dns carrier, the sockets of `pod-natprobe`, the WireGuard
tunnel and the UDP client of `pod-turn`. The listeners of the udp and the dns carrier waited 50 ms (T-3427).

## Premise

- Measured on Windows Server 2022 with the standard library alone: a reply to a closed port, then the receive gives
  10054, and the receive after it gives the datagram of the next client. 17 bytes into a buffer of 8 give 10040.
- Read: Linux gives an ICMP error to a connected UDP socket alone. The connected sockets of this repository are the
  probes, the dials (`reach.rs`), the ntp client and the flows of `pod-session`: each has one peer, and its refusal is
  the answer that the caller needs.

## Approach

1. `pod_core::datagrams::of_one_datagram` names the errors of one datagram: 10040, 10052, and 10054 on a socket that is
   not connected. `SystemDatagrams` and `recv_from_socket` go on after them. Each loop uses one of the two.
2. Not `SIO_UDP_CONNRESET`: it does not stop 10040, the caller binds many of the sockets, and `reach.rs` needs the error.
3. A socket that fails ends its loop with a line that names the cause.

## Prove

```sh
cargo test -p pod-core --all-features datagrams
cargo test -p pod-warp --all-features --test proxy
cargo test -p pod-link --all-features --test ntp --test udp
```

## Done

2026-12-26, `e38bc158`. On Windows Server 2022, `x86_64-pc-windows-gnu`, these fail with the receive of before and pass now:
`a_closed_port_or_a_large_datagram_does_not_end_the_receives` (`pod-core`), `the_dns_forwarder_gives_the_answer` and
`a_udp_association_survives_a_closed_port_of_its_client` (`pod-warp`), and `a_listener_takes_a_peer_and_the_bytes_up`
(`pod-link`). The tests of `pod-warp` and `pod-link` pass 10 runs of 10.

# T-4541: `pod-link`: the dns carrier over HTTPS opens connection after connection when an open takes more than 2 s

**Source:** the nightly run 51759701831 at `4cc78b26`, two tests of `dns_doh.rs` in the job `cross (riscv64gc, 3 of 4)`: 5 and 8 connections in place of 1.
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The time limit of one query (2 s) also held the open of the shared connection. A query that ended at its limit dropped
the open, and the next query began a new one. Behind a proxy or a resolver that needs more than 2 s, no link came.

## Premise

- Read: `client.rs` (`query`), `doh.rs` (`Https::ask`), and `Pipe::send` of `pod-dns`.
- Measured on Windows Server 2022, with a resolver that waits 1.5 s before its TLS handshake and queries of 500 ms: no link
  after 20 s, and 52 connections.
- The slow open is the likely cause of the two failures in the emulator. The logs do not show when each connection
  began. After the change `dns_doh` passes 3 runs of 3 under qemu for riscv64.

## Approach

1. `Pipe::connect` opens the connection, its handshake too, within the time of a connection of the settings (3 s). The
   query has its limit after it.
2. The stand-in of the tests gives an open the limit of the test: the tests count connections, not time.

## Prove

```sh
cargo test -p pod-link --all-features --test dns_doh
cargo test -p pod-dns --all-features
```

## Done

2026-12-26, `c9a949ee` and `d6641e22`. On Windows Server 2022, `x86_64-pc-windows-gnu`:
`a_connection_slower_than_a_query_opens_once` fails before (no link, 52 connections) and passes now, 10 runs of 10. `a_silent_handshake_ends_at_the_time_of_a_connection` holds the new bound.

# T-4559: `pod-netstack`: a reset and a timeout after the end of the read side are invisible

**Source:** podnet, 2026-12-25: a flow of its router stays after the RST of the guest.
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The peer sends its FIN, and the app reads the end. Then the peer sends a RST, or it goes away and `tcp_timeout` passes. The stack ends the connection, and the stream tells it to a read and to a write only. A relay has neither: its copy read the end, and its other side is silent. It waits for ever, with its sockets and buffers.

## Premise

- Read: `poll_read` in `crates/pod-netstack/src/stack/socket.rs` gives the end with no look at the channel after it read one time the end.
- Read: `tokio::io::copy_bidirectional` holds the stream as `&mut` and does not read again after the end. Thus a wait for the end of the connection must borrow nothing.
- The test of a relay with this copy waits for ever with the plant of this entry.

## Approach

1. `TcpStream::closed()` gives a future of `Closed::Reset`, `Closed::TimedOut` or `Closed::Done`. It holds a latch that the reactor and the stream share, and no part of the stream.
2. The reactor sets the latch at the pass that sees the end, before the RST of a timeout found room on the link. The first value stays.
3. Our own drop, close and abort set `Done` at once.
4. The drop of the state of a connection sets the latch too. Thus each future ends, also at a reset of the stack, at its stop and at a panic.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib closed::
sh scripts/plant-each.sh netstack-end-is-not-told
```

## Done


2026-12-29. Commits `e069d480f`, `1db96ed00`. Tests: `a_clean_end_is_done_also_for_a_later_call`, `an_end_after_the_end_of_the_read_side_ends_a_relay`. The `ci` run `52509039347` on `33fb09fc5` (v0.99.0) passed. The `plants` run `52509039256` caught the plant `netstack-end-is-not-told`.

# T-4560: `pod-netstack`: each packet and each closed connection costs new memory

**Source:** podnet, 2026-12-25, with a patch.
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** M
**Status:** partial

## Problem

A new buffer for each packet costs more than the work on the packet. The allocator of musl maps, faults in and unmaps each large block. A connection with a large `tcp_buffer` costs the zeros of its whole buffers, also when it carries some bytes.

## Premise

- Measured by podnet on a user-mode kernel, with the allocator of musl and the pool in its pump, p50 of 7 to 12 rounds in rotated order, before and after the patch:

| line | before | after |
|---|---|---|
| 1 stream out of a guest, MTU 65520 | 115 MB/s | 270 MB/s |
| its CPU for 1 GB | 11.6 s | 2.5 s |
| 1 stream out of a guest, MTU 1500 | 38 MB/s | 46 MB/s |
| its CPU for 1 GB | 18.1 s | 10.8 s |
| 1 stream into a guest, MTU 65520 | 257 MB/s | 266 MB/s |
| its CPU for 1 GB | 3.4 s | 2.8 s |
| 8 streams each way, CPU for 1 GB | 7.6 s | 4.6 s |
| new connections in one second | 703 | 1066 |

- Read: in the first form of the patch, a socket held its range by a slice with a static lifetime. The socket set, a map from the socket to its memory and the order of the fields kept it right. Each path that removes a socket dropped it before its range. A move of a socket to another set needs the same care by hand, and the net under the reactor (T-4566) makes such a move.
- Tried on that form: the tests of the crate with no access to each free range (`mprotect`) found no use after the end. Miri found no fault in the use of the ranges, and reported a planted second slice of one range.
- Not measured: the gain with mimalloc, and the memory of 1,000 open connections in podnet.

## Approach

1. `Buffers`: one pool for the packets, the events to the app and the bytes of its writes, at most 2 MiB, empty after two seconds with no use.
2. On Linux, each buffer of a TCP socket from 128 KiB up is a range of its own. A page costs memory at its first use. A closed connection leaves its ranges for the next one: at most 16 MiB, for at most 3 s.
3. The buffer of a socket owns its range (`vendor/patches/smoltcp/0009-owned-ring-storage.patch`), and each slice borrows it. The unsafe code is the private module `map` of `crates/pod-netstack/src/stack/ring.rs`. No caller keeps a rule for it.
4. A socket that a panic left gives its range to the kernel, and never to another socket.

5. Further work of this entry is on a local branch, not merged. T-4557 has its numbers and what it waits for.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib ring::
cargo test -p pod-netstack --all-features --lib the_memory_of_a_socket_that_a_panic_left_is_not_used_again
MIRIFLAGS=-Zmiri-disable-isolation cargo +nightly miri test -p pod-netstack --lib -- ring::a_buffer_owns ring::the_free
sh scripts/plant-each.sh netstack-ranges-have-no-bound netstack-pool-has-no-bound
sh scripts/plant-each.sh netstack-packet-buffer-not-given-back netstack-broken-socket-gives-its-memory-back
```

## Done

2027-01-01 (partial), commits `98ab67dc0`, `485e4f0b3`, `c82effa54` and `c76afdbdc`. The loopback takes its packets from the pool, and a closed socket gives its heap rings of 65,535 bytes and more to the same pool. Measured for 1 GiB on the loopback: 890.70 allocations and 1,088,890 bytes asked for each MiB, now 41.15 and 6,573. The 1,000 open sockets of the consumer show no saving of resident memory. On Linux, at the code of `cd1625c49`, the tests of `pod-netstack` pass. What is open: the Miri command and the plants of the Prove on the code of the release.

# T-4574: `pod-netstack`: an abort, a close and the wake of a write can get lost

**Source:** a reading of the crate for T-4559, 2026-12-26.
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

1. An abort and a close of a stream go to the reactor through a queue of 16 places. A full queue loses them with no error: the connection stays open.
2. A write that finds the channel to the reactor full leaves its waker after that look. A reactor on another thread can empty the channel between the two. It wakes nobody then, and nothing wakes the write later: it waits for ever.
3. The reads, the accepts and the UDP receives have the same gap. The next look of the reactor heals it, after at most `max_poll_interval`.

## Premise

- Read: `TcpStream::abort`, `shutdown` and the drop ignored the result of `try_send`.
- Read: the reactor wakes a write only after it took bytes of the app. From an empty channel it takes none.
- Proven on the code of v0.98.1 (`31f38137`), with the two tests of this entry and no other change of the stack: "the write waits for a channel that is empty", and "the Rst is lost". Thus v0.98.1 has both faults, and so has each version before it with this code.
- The gap of the write needs a reactor on another thread and a short moment. The test puts the work of the reactor at that place. No program was seen in this wait.

## Approach

1. The asks of the app are bits that it shares with the reactor (`crates/pod-netstack/src/stack/held.rs`). An ask needs no place. The last one of two asks about Nagle stays.
2. A write looks at the channel again after it left its waker.
3. The reactor looks again after each mark that it found a channel full.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib asks::
sh scripts/plant-each.sh netstack-ask-behind-another-is-lost netstack-write-waits-for-an-empty-channel
```

## Done


2026-12-29. Commit `18da5d605`. Tests: `an_abort_and_a_close_behind_many_asks_are_not_lost`, `a_write_does_not_wait_for_a_channel_that_is_empty`. The `ci` run `52509039347` on `33fb09fc5` (v0.99.0) passed. The `plants` run `52509039256` caught the plants `netstack-ask-behind-another-is-lost`, `netstack-write-waits-for-an-empty-channel`.

# T-4577: `pod-netstack`: a packet, a datagram, a write or a FIN waits for the tick or for ever

**Source:** a review of the crate with tests, 2026-12-26.
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

1. The reactor receives, serves its sockets, then receives and sends again. What the second receive brings waits for the next tick.
2. A connection that the peer reset stays while the app has unread bytes. Its writes go to a channel that nobody reads: the first 64 get lost with no error, and the next one waits for ever.
3. A write after the own shutdown ends the same way.
4. The FIN of a shutdown waits until the app read each byte. A peer that waits for this FIN before it ends waits too.
5. A full channel to an app, a full accept queue and a full UDP channel leave a mark, and the reactor looks again after it (T-4574). The order of the two was a release and an acquire. A processor can do the look first, and then both sides miss each other.
6. The end of a burst of large datagrams goes in small parts, one for each tick.
7. A pass receives for as long as packets come.

## Premise

- Measured on x86-64, on the code before this entry, with a tick of 3 s: a RST and a FIN in the second receive reach the app after 3 s. Data comes after 12 ms, with the timer of its ACK.
- Measured: write 65 waits for ever after a reset, and after the own shutdown. No FIN goes in 3 s with 70 unread events.
- Measured: 157 and 751 marks of 3,000,000 get lost with the old order, in two runs. 0 get lost with the fences.
- Measured: 6 of 64 datagrams of 20,000 bytes leave in 300 ms, then 3 at each tick.
- Measured: a link with a thread of its own held one pass for 156 ms, about 360,000 packets.
- v0.98.1 (`31f38137`) has 3 and 6, measured: write 65 waits for ever, and 6 of 64 datagrams leave in 300 ms. By reading, it has the others too.
- Read: `AtomicWaker` has no such gap. Its two sides change one variable, so each sees the change of the other. Its test is `a_waker_and_the_room_do_not_miss_each_other`.

## Approach

1. The send after the service receives nothing (`Core::poll_egress` in `crates/pod-netstack/src/stack/pass.rs`).
2. The end of a connection closes the channel from the app and wakes its write.
3. The stream itself refuses a write after its own shutdown. A closed channel is not enough: the reactor closes it some time later.
4. Unread bytes do not hold the FIN.
5. `Mark` in `crates/pod-netstack/src/stack/mark.rs` has a fence on each side. Each of the three places uses it.
6. The next pass comes at once while a datagram waits and the link has room.
7. A pass receives at most 512 packets, as many as the outbound queue of a link holds, so that the answers of one pass find room. The other tasks have a turn between two such passes.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib -- passes:: ends:: marks::
sh scripts/plant-each.sh netstack-packet-behind-the-service-waits netstack-datagrams-wait-for-the-tick
sh scripts/plant-each.sh netstack-pass-has-no-bound netstack-mark-has-no-fence netstack-fin-waits-for-the-reader
sh scripts/plant-each.sh netstack-write-after-a-reset-waits netstack-write-after-the-shutdown-is-taken
MIRIFLAGS='-Zmiri-disable-isolation -Zmiri-many-seeds=0..16' cargo +nightly miri test -p pod-netstack --lib -- marks::
```

## Correction

2026-12-29: the plant `netstack-mark-has-no-fence` was not caught on two kinds of processor (EPYC 9V74 and 9V45), 0 of 6 runs, and with
no fence on both sides 0 of 8. The test now stores to cold memory before the mark, so that the mark goes out late.

## Done

2026-12-26, the commit of this entry. Tests in `crates/pod-netstack/src/stack/tests/`: `a_packet_during_the_service_does_not_wait_for_the_tick`, `a_burst_of_large_datagrams_does_not_wait_for_the_tick` and `a_pass_takes_a_bound_of_packets` in `passes.rs`; `a_write_after_a_reset_fails_with_unread_bytes`, `a_write_after_the_own_shutdown_fails` and `unread_bytes_do_not_hold_the_fin_and_are_not_lost` in `ends.rs`; `a_mark_and_the_room_do_not_miss_each_other` in `marks.rs`. Each plant is caught.

2027-01-01, commit `548e006ec`: the plant `netstack-mark-has-no-fence` runs with a fixed schedule of Miri (T-4660).

# T-4578: `pod-netstack`: the RST of a timed-out connection is lost with the address of its listener

**Source:** a review of the crate with tests, 2026-12-26.
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A listener can make the stack own one more address. The listener closes, and a connection to that address reaches its time limit while the link has no room. The app gets the end, and the socket stays for its RST (T-4568). The stack gives the address back at once, and smoltcp drops a socket whose address the interface does not have. The peer never gets the RST.

## Premise

- Measured: the RST from the first address of the stack goes, and the RST from the address of a listener does not go in 2 s.
- No release has this fault: it came with the sockets that wait for their RST.

## Approach

`release_addresses` in `crates/pod-netstack/src/stack/listen.rs` keeps the address of each socket that waits for its RST. The stack gives it back after the RST left.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib the_address_of_a_listener_stays_for_a_reset
sh scripts/plant-each.sh netstack-address-of-a-reset-goes-first
```

## Done

2026-12-26, the commit of this entry. Test: `the_address_of_a_listener_stays_for_a_reset` in `crates/pod-netstack/src/stack/tests/no_room.rs`. The plant is caught.

# T-4582: `pod-netstack`: a reader that is slower than 10 s after the end of the peer loses the last bytes and reads a clean end

**Source:** podnet (PodUtils/podnet@T-1008), 2026-12-26: 9 to 12 of 72 downloads of a guest lost bytes.
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The app ends its write side first. The peer sends its last bytes and its FIN, and the stack acknowledges them. The app does not take
them all within 10 s. It then gets only the part that was in its channel, and a clean end. Each release of `pod-netstack` has the fault.

## Premise

- Read: `dispatch` of smoltcp calls `reset()` at the end of its TIME-WAIT timer (10 s), and `reset()` clears the receive buffer.
- Read: the removal of a connection waits while `can_recv()` is true (T-4533). After the reset it is false.
- Measured by podnet with a real guest, `v0.97.0` and `719cabc0` side by side: with stalls of 5 s and 8 s no loss in 48 downloads each, with
  13 s and 20 s in 9 and in 20 of 48, with 150 s in 51 and in 36 of 72. A slow reader with no stall lost bytes in 2 of 27. The largest loss of
  one download at `719cabc0` is 64,329 bytes. Some of the losses at `v0.97.0` are larger, and come from a fault of podnet itself.
- Measured with a test of the crate and a stall of 12 s: 64 of 20,100 bytes arrive at `v0.97.0`, `v0.98.0` and `719cabc0`.

## Approach

`vendor/patches/smoltcp/0011-time-wait-keeps-unread-bytes.patch`: the timer starts again while the receive buffer has bytes. A dropped stream
does not hold the socket: the reactor discards its bytes.

The other calls of `reset()` lose nothing that an app can read: they start a new connection, go back to LISTEN before the handshake
ends, or need an address that the stack keeps for each connection.

## Prove

```sh
cargo test -p pod-netstack --all-features --test tail
sh scripts/plant-each.sh netstack-time-wait-drops-unread-bytes
python3 -I scripts/check-vendor.py
```

## Done


2026-12-29. Commit `c2f720fdb`. Tests: `a_reader_that_stands_still_past_time_wait_loses_no_byte`. The `ci` run 51953414186 on `94f32ef08` (v0.98.1) passed. The `plants` run 51953414259 caught the plant `netstack-time-wait-drops-unread-bytes`. This run includes `scripts/check-vendor.py`.

# T-4583: `pod-netstack`: a bound on the packets of a pass makes several streams fall to 1 % of their rate

**Source:** the measure of v0.99.0 against v0.98.1 before its release, 2026-12-26.
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Eight streams of one link with an MTU of 1500 and buffers of 1 MiB do not end: 5 MB/s and less in place of 220 MB/s. One stream is not
slower. No release has the fault: T-4577 brought it in, on the way to v0.99.0.

## Premise

- Measured: the receiver drops 12,112 of 56,768 packets in its inbound queue (`rx_dropped`), and 0 with the code before T-4577. The
  senders then wait for their timers.
- Read: T-4577 bounds a pass to 512 packets, as many as the outbound queue holds. The pump of the link brings more in one turn of the
  runtime, and the inbound queue holds 4096.
- Measured with bounds of 1024, 2048 and 4096: no packet is dropped, with 8 and with 32 streams, and the rate is that of before.

## Approach

A pass takes at most as many packets as the inbound queue of a link holds. The bound of T-4577 stays: a link with a thread of its own does
not hold the reactor.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib passes::
sh scripts/plant-each.sh netstack-pass-takes-less-than-the-queue netstack-pass-has-no-bound
```

## Done


2026-12-29. Commit `4586a9ec0`. Tests: `eight_streams_lose_no_packet_in_the_queue_of_the_receiver`. The `ci` run `52509039347` on `33fb09fc5` (v0.99.0) passed. The `plants` run `52509039256` caught the plants `netstack-pass-takes-less-than-the-queue`, `netstack-pass-has-no-bound`.

# T-4584: `pod-netstack`: a pump that gives no packet back costs more CPU than before the pool

**Source:** the measure of v0.99.0 against v0.98.1 before its release, 2026-12-26.
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A program that takes `v0.99.0` and changes nothing pays more for each packet: 40 to 62 % more CPU for a stream with an MTU of 1280 on
musl. No release has the fault: the pool of T-4560 brought it in.

## Premise

- Measured with the allocator of musl, one stream, MTU 1280, 64 KiB: 2.43 s of CPU for each GB at `v0.98.1`, 3.93 with the pool, 2.66 when
  a packet asks for its own size, and 0.95 when the pump gives each packet back.
- Counted for 200 MB: 50,502 calls of `mmap` at `v0.98.1`, 82,890 with the pool, 50,426 with packets of their own size, and 109 with a
  pump that gives them back.
- Read: an empty pool asked for the size of the class, 2048 bytes for a packet of 1280.

## Approach

`Buffers::packet` gives a packet its own size until the pump gave the first one back with `Buffers::give`. The stack gives its own buffers
back with `Buffers::keep`, which says nothing of the pump.

### Release notes

- `pod-netstack`: a pump that gives each packet of `link_out` back with `NetStack::buffers().give(packet)`, and takes the buffer of an
  inbound packet from the same pool, needs less than half of the CPU.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib buffers::
cargo test -p pod-netstack --all-features --lib a_transfer_uses_its_buffers_again_and_gives_them_back
sh scripts/plant-each.sh netstack-packet-larger-than-asked netstack-packet-buffer-not-given-back
```

## Done


2026-12-29. Commit `e578c7de9`. Tests: `a_packet_has_its_own_size_until_the_pump_gives_one_back`, `a_transfer_uses_its_buffers_again_and_gives_them_back`. The `ci` run `52509039347` on `33fb09fc5` (v0.99.0) passed. The `plants` run `52509039256` caught the plants `netstack-packet-larger-than-asked`, `netstack-packet-buffer-not-given-back`.

# T-4585: `pod-netstack`: a reset after the end of the peer is an error for the reader, and a copy then drops its last bytes

**Source:** podnet and ToolKit, 2026-12-26: uploads out of a guest whose last KB were missing.
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A peer sends all, ends its side and forgets the connection. A later segment of the stack then gets a RST, which is right. The app reads each
byte, and then `ConnectionReset` in place of the end. A copy that stops at an error, as the one of tokio does, drops what it did not write yet.

## Premise

- Measured by podnet with a Linux guest and a slow reader: 89 of 90 uploads lost 1.7 to 18 KB at `e3675855`, with a RST at 0.1 to 1 s after the
  ACK of the FIN, and 0 of 60 with none.
- Read: `close_and_check` makes a reset of each socket that a RST closed, also in CLOSE-WAIT.
- Read: Linux gives such a reader the bytes and then 0 (`tcp_fin` sets `SOCK_DONE`), and a write `EPIPE`.

## Approach

`vendor/patches/smoltcp/0012-fin-received.patch`: `Socket::fin_received` stays true after a RST. A RST of the peer after its FIN is the end for
the reader. A TCP timeout stays an error: the bytes of the app did not arrive.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib fin_reset::
sh scripts/plant-each.sh netstack-reset-after-the-end-is-an-error
python3 -I scripts/check-vendor.py
```

## Done


2026-12-29. Commit `8467a3edf`. Tests: `a_reset_after_the_fin_of_the_peer_is_an_end_for_the_reader`. The `ci` run 51953414186 on `94f32ef08` (v0.98.1) passed. The `plants` run 51953414259 caught the plant `netstack-reset-after-the-end-is-an-error`. This run includes `scripts/check-vendor.py`.

# T-4594: `pod-netstack`: a reset that goes after the last byte is acknowledged

**Source:** podnet (PodUtils/podnet@T-1011), 2026-12-29.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A program behind a router of podnet aborts in the middle of an upload. The far side must get every byte that the program had sent, and then a
reset, so that a cut file is seen as cut. The stack has no such end: `TcpStream::abort` drops what waits, and a drop of the stream sends a FIN.

## Premise

- Read: an abort of smoltcp sends the RST at its next dispatch and forgets the peer. The bytes in its send buffer, in `Conn::pending` and in
  the channel from the app are lost.
- Read: `Socket::send_queue` of smoltcp counts each byte that the peer did not acknowledge. With `pending` and the channel, the reactor knows
  all that waits. The close of a dropped stream uses the same three. No change of `pod-smoltcp` is necessary.
- Read: a count of the unacknowledged bytes for the app needs a watch from the reactor, a loop in each consumer, and a stream that stays until
  the end. The call is smaller, and the limits of a dropped stream hold for it.
- Read: podnet dials WARP through `pod_core::Dial`, whose stream is a `BoxedIo`. A method of the stream is not reachable there.
- Read: `pod-wg` has no stream. It gives packets, and the stack of its caller has the streams.

## Approach

1. `TcpStream::reset_when_sent(&self)`, with the receiver of `abort` and `shutdown`: an ask to the reactor (`ASK_RESET`). The reactor sends the
   RST at the pass that finds no byte of the app, and no FIN.
2. The watch of a dropped stream starts at the call, also when the app keeps the stream: `linger` and `tcp_timeout` end the wait. The bytes
   that come in are discarded, so that a peer that sends before it reads goes on.
3. `TcpStream::closed()` tells `Done` when the peer acknowledged each byte, else `Reset` or `TimedOut`.
4. `TcpStream::reset_handle()` gives a `StreamReset` for a stream that a box or a copy holds. `pod_core::Connected::reset` carries the call,
   and `pod-warp` sets it for each stream of a session.
5. A copy can write in one task while another task calls the handle. A write that began before the call has its place in the channel. The
   reactor closes the channel and looks for such a place before the RST, so no write that gave `Ok` is lost behind a `Done`.

### Release notes

- `pod-netstack`: `TcpStream::reset_when_sent()` sends each byte that waits, and then a RST in place of the FIN. `TcpStream::reset_handle()`
  gives the same call without the stream.
- `pod-core`: `Connected` has the field `reset`. Make a `Connected` with `Connected { peer, local, ..Connected::new(io) }`.
- `pod-warp`: `Connected::reset` of a stream through a session is set.

## Prove

```sh
cargo test -p pod-netstack --all-features --lib sent::
cargo test -p pod-warp --all-features --test stack a_stream_of_a_session_ends_with_a_reset_after_its_bytes
sh scripts/plant-each.sh netstack-reset-does-not-wait-for-the-bytes netstack-reset-comes-after-a-fin netstack-reset-cuts-a-write-that-began
```

## Done

2026-12-30, commits `f5321956b`, `7ef2dd64b` and `2928de529`. Tests: `a_write_that_began_before_the_call_goes_before_the_reset`, `a_stream_of_a_session_ends_with_a_reset_after_its_bytes`. The plants of the Prove are caught.

# T-4665: `pod-warp`: the second session says nothing

**Source:** podnet, the coordinator, 2026-12-31.
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

The second session of `pod-warp` says nothing.

## Premise

- Reported by podnet. Not measured here.

## Approach

Reproduce it, then let the second session give its lines.

## Prove

```sh
cargo test -p pod-warp --all-features
```

## Done

2027-01-01 (partial), commits `0d6ede680`, `5d5e25e2f`, `da5d53a78`, `a6b4c56c1`, `b9959317d`, `97efeaecf`, `29acadd7a` and `c474ada3a`. The end of a carried network ends both sessions, only a silent data path is tried again, and a check has one time limit. Tests with a stand-in prove this. What is open: a capture of two sessions from podnet, which saw the silent session.

# T-4742: `pod-tls`: rustls 0.23.49 with the group of the fast handshake

**Source:** GitHub #369 and the full check of it, 2027-01-02.
**Category:** feature
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

rustls 0.23.49 changes the choice of the key exchange. A server takes P-384 before X25519, also when the client sent a share for X25519 alone, and a client sends its classical share for P-384. The handshake then has one more round trip (`HelloRetryRequest`). Five tests of `pod-tls` fail for it.

## Premise

- Read: the notes of the release name the change, and say that it costs speed. They name no vulnerability.
- Measured: `tls_hybrid` and `tls_resume` see `FullWithHelloRetryRequest` with `secp384r1` in place of `Full` with X25519.
- `Cargo.toml` holds rustls below 0.23.49 until this entry is done.

## Approach

Give `ClientConfig::kx_selector` a selector of `pod-tls`: the hybrid group and X25519, as today. A server of this workspace offers its groups so that the shares that came are taken with no retry. Compare the bytes of the hello with the one of before. Name for the consumers what they must do with their own configurations.

## Prove

```sh
cargo test -p pod-tls --all-features
```
