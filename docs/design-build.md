# Build and release

See [Design](design.md) for sections 1 to 6.

## 7. Targets and the static check

| Targets | Consumer | Build |
| --- | --- | --- |
| `x86_64`, `aarch64`, `riscv64gc`, `i686`, `loongarch64`, `powerpc64le` `-unknown-linux-musl`; `armv7-unknown-linux-musleabihf`; `arm-unknown-linux-musleabihf` | podnet (podssh: four of them) | cargo-zigbuild on Linux |
| `x86_64-unknown-linux-gnu`, `aarch64-unknown-linux-gnu` | podssh | Linux runners |
| `x86_64-apple-darwin`, `aarch64-apple-darwin` | podssh | macOS runners |
| `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc` | podssh | Windows runners (zig cannot target MSVC) |
| the targets of podssh | podvm (C16) | |
| `wasm32-unknown-unknown`: the Worker class, the crates of `scripts/wasm-class.txt` (call C1684) | the Workers of the relays | `cargo build` on Linux; tests on `wasm32-wasip1` under wasmtime |

The check:

* `examples/static-probe` depends on each crate with each feature and
  calls one function of each (`fuzzing` is out). The static job also
  builds `podlab` of `pod-lab`, `pod-fake-github` and `pod-fake-githome` of
  `pod-testkit`, `pod-release` of `pod-release`, `podportal` of `pod-portal`
  and `pod-trial` of `pod-trial` on each Linux target and checks them; `scripts/agent/check.sh` checks `pod-release` on x86_64. `examples/static-probe-lean`
  builds the crates that need no tokio (pod-core and pod-tls with no
  default feature, pod-wg, pod-confine, the STUN codec of pod-turn,
  pod-udf, pod-beneath, pod-control, pod-unit, pod-tpm, pod-relay-core).
  `scripts/check-probe.py` checks that each feature of a library crate is in
  a probe or in its allowance list, and that tokio is not in the tree of the
  lean probe. CI builds it in release on each target on
  each push (with a cache), and `scripts/check-static.sh` checks it
  (`readelf` on Linux, `otool -L` on macOS, `dumpbin /dependents` on
  Windows, each against its list of system libraries). A plant links a
  library dynamically and must fail the check.
* The Worker class (call C1684). A Worker loads one module, and the shell
  of the Worker gives each binding to the platform. Thus the static rule
  for this class is:
  * The module imports nothing. It uses no WASI.
  * The module stays under the budget of its crate.
  * The code gets the time and the random bytes from the caller. A crate
    does not read `SystemTime::now` and does not use `getrandom`. If a
    dependency needs `getrandom` on wasm32, the crate enables its
    `wasm_js` backend for that target only, and the list admits only the
    imports of that backend.

  `scripts/wasm-class.txt` lists each crate with its budget in bytes.
  `examples/wasm-probe` is a cdylib with one feature and one exported
  function `probe_NAME` for each crate: an rlib has no import section, and
  a cdylib of the crate itself exports nothing, so the linker removes its
  code. `scripts/check-wasm.sh` builds the module of each crate in
  release, and `scripts/check-wasm.py` checks its imports, its export and
  its size. Then wasmtime runs `probe_NAME`, which must return 1: a read
  of the clock or of random bytes with no source traps. The tests of the
  crate run on `wasm32-wasip1` under the same pinned wasmtime. The job
  `wasm` of `ci.yml` runs this on each push. The plants `wasm-import` and
  `wasm-clock` must fail the check. A new crate of the class adds its line
  to the list, and its feature and its function to the probe.
* The release profile. The pure provider of `pod-tls` seals AES-GCM at
  30 to 38 MiB/s for each core at `opt-level = "z"`, and at 1390 MiB/s at
  `opt-level = 3` (each block is a call to the `memcpy` of musl). The root
  `[profile.release]` sets `opt-level = 3`. A binary that sets `"s"` or
  `"z"` in a profile also sets `opt-level = 3` in
  `[profile.NAME.package.CRATE]` for `pod-tls`, `aes`, `aes-gcm`, `ctr`,
  `ghash`, `polyval`, `chacha20`, `poly1305`, `chacha20poly1305`, `cipher`,
  `universal-hash`, `aead`, `inout`, `crypto-common` and `hybrid-array`.
  `scripts/check-release-profile.py` checks each manifest of the repository.
  A consumer copies the same lines into its own manifest.
* The tests run on Linux x86_64 on each push. The tests on macOS,
  Windows and the other Linux targets (QEMU user mode, as podnet
  `scripts/binfmt.sh`) run each night and before a release.
* Known risks, proved or fixed in the study entry of the crate:
  aws-lc-sys on i686, arm, loongarch64 and powerpc64le musl (unproven;
  prefer ring where the upstream allows it); the SQLite of arti on
  loongarch64 and powerpc64le; iroh and netwatch on the targets that only
  zig builds. A crate that cannot link static on a target of a consumer
  is a blocked entry with a question for the owner.


## 8. The procedure for one crate

Each crate is one record entry, or more for a large merge. Its commits:

1. **Import.** Copy the source files with no change. The message names
   each source: `pod-session: import podssh crates/podssh-relay/src/session at COMMIT`.
   Write `SOURCES` (section 9). The import commit is pushed together
   with the next ones, so that each push is green. Run the scans of the
   workspace (the tests of `pod-tls`, among them `no_permissive_verifier`,
   and the scripts `check-*.py`) on the crate before it lands: an imported
   file can break a rule of another crate.
2. **Edition.** `cargo fix --edition` to 2024, in its own commit, then a
   review of the risky changes: the drop order of tail expressions and
   of `if let` in async code (the order of locks and guards), the
   capture of lifetimes by `impl Trait`, `unsafe_op_in_unsafe_fn`,
   `unsafe extern`, `static_mut_refs`, `env::set_var` in tests, `gen` as
   a name.
3. **Adapt.** Make the crate follow section 1: the paths, `pod-core`,
   the dialer and the provider, the settings, the events, the typed
   failures, no globals, the size limit (split the files), rustfmt.
   Remove dated history from the comments, and keep each technical fact.
   Write in ASD-STE100.
4. **Tests.** Move the tests, the plants and the fuzz targets of the
   source (each crate gets a `fuzzing` feature, as podnet
   `src/fuzzing.rs`). Each test keeps its name. A test that fails shows a
   defect of the adaptation: repair the code, never the test.
5. **Merge** (two sources). Add each capability of the other source,
   with its tests, behind a feature when it changes a behaviour. Write the
   parity list; tick each line. Known differences, with the choice:
   * `socks5://` resolves the name locally and `socks5h://` sends it (the
     rule of curl, and podnet now); podssh sends the name for both, and
     changes.
   * DoH: both forms (JSON, RFC 8484 wire); the timeouts are settings.
   * WebSocket limits: settings; the default is podssh's.
   * The race of addresses (250 ms, both) is in `pod-proxy`; the race of
     the legs of the tunnel (podnet `race.rs`, 2 s) is in
     `pod-cloudflare`.
   * The reverse road: podssh's (the layer, e2e) is the base; podnet's
     plain mode is ported last, as a mode of the same API.
6. **Document.** The crate README: purpose, API, features, settings,
   the parity list, the adoption map (each old path, variable and
   `.cargo/config.toml` line of each consumer to its new form).
7. **Adoption trial.** `adoption.yml` runs in CI: a checkout of a
   consumer and its `target/` do not fit the disk of a session. It
   checks out the consumer at the commit of `adoption/CONSUMER/commit`
   (or of `adoption/CONSUMER/CRATE.commit`, for a patch on a later commit),
   applies `adoption/CONSUMER/pod-X.patch` (the glue: the paths, the
   settings, the events), points the git source of podcrates to the
   checkout of the push (each crate, and each fork of `vendor/` that a
   `[patch]` of the consumer names), and runs: the tests of the replaced module; the
   consumer's integration tests that use it (podssh
   `crates/podssh-cli/tests`; podnet `tests/egress.rs`, `tests/tls.rs`,
   `tests/relay_reverse.rs` and the exit codes of `tests/cli.rs`); the
   static check of the consumer binary on its targets; a build with the
   consumer's features (feature unification, one provider). The patch is
   the hand-off to the consumer session. The trials of podvm are T-040.
8. **Check, close, release.** `sh scripts/agent/check.sh`; the CI of the
   push is green; write the Done section (date, commits, test counts,
   CI runs, the trial run); release (section 10).

Agents that work in parallel use local worktrees under
`.claude/worktrees/`, one crate each. At most one cargo build runs at a
time (load `. ./scripts/cloud-env.sh`). The main session merges, builds, tests and
pushes. No worktree branch is pushed.


## 9. Checks, plants, drift and workflows

* `scripts/agent/check.sh`: `cargo fmt --all --check`, `cargo clippy
  --workspace --all-targets --all-features -- -D warnings`, `cargo test
  --workspace --all-features`, `cargo todo check`, `cargo doc`, the lint
  scripts of `ci.yml` (among them `check-size.py`, `check-history.py` and
  `codegraph.py dups`), `plant-each.sh --apply`, shellcheck of the
  installer, the static probe for `x86_64-unknown-linux-musl`, and the
  hint of `codegraph.py new`.
* The paused-clock tests of `pod-ways` check road order, greetings, rescue, the return to a better road, the last word, the rest of a refused road or door, health and the number of ready providers. The continuity test carries 600 lines and 16 MiB during three cuts and one recovery. `login.rs` counts the round trips of a login, with the channel above the layer and with none. `ways_doors.rs` and `ways_roads.rs` of `pod-relay-serve` check its relay and DERP roads: a session goes from one to the other and back in the middle of 64 MiB each way. The whole run needs `--ignored`, and as root it cuts real paths in network namespaces with iptables.
* Repeated work: `scripts/codegraph.py dups` fails on a new clone of a
  function body, a new twin of an entry, a paragraph in two documents and
  a row of section 4 whose pod dependencies differ from its `Cargo.toml`.
  `scripts/dups-baseline.txt` holds each known finding with the entry that
  removes it; a key that no longer occurs fails the check too.
* Plants (the podssh model): `scripts/plants/NAME.plant` names a check
  and its expected failure; `NAME.patch` is the defect;
  `scripts/plant-each.sh` applies each one to a scratch copy and fails
  when its check passes. A new check, and a test that guards a fix, is
  trusted only after its plant fails it.
* Drift: `crates/pod-X/SOURCES` lists each imported directory and file:
  the repository, the path, the commit, the git blob id (SHA-1, 40 hex digits) at that commit, and
  the local paths that the file became. `git ls-tree COMMIT -- PATH` in
  the source repository gives the blob id of a file. `scripts/check-sources.py` reads
  each directory of a source at the default branch of its repository
  (`main`, `master` or another name; through `forge.web.pkgforge.dev`,
  or a shallow clone when that fails) and
  prints each changed, new, removed or renamed file, with its commits. A
  change becomes a record entry "port". The port uses a 3-way merge from
  the imported blob. The lines of a consumer leave `SOURCES` at its
  adoption.

| Workflow | When | What |
| --- | --- | --- |
| `ci.yml` (with `ci-lint.yml` and `ci-test.yml`) | each push | the jobs that the change can touch (`scripts/ci/select.py`; the green run at the base proves the others; a run by hand has each job, and `release.yml` and `publish.yml` need such a run, `scripts/ci/full-ci.sh`): fmt, clippy, tests (Linux x86_64; the netns tests of `pod-hold` also as root, `scripts/root-netns-tests.sh`; the tests of `pod-extract` and `pod-rootfs` with a worker of uid 1000 as root, `scripts/ci/root-uid1000-tests.sh`; `pod-wormhole` against Eclipse Mosquitto, `scripts/ci/mosquitto-tests.sh`; `pod-wormhole` against webtorrent/bittorrent-tracker, `scripts/ci/tracker-tests.sh`; `pod-wormhole` against ntfy, `scripts/ci/ntfy-tests.sh`; `pod-piping` against nwtgck's Piping Servers, `scripts/ci/piping-tests.sh`; `pod-dns` against CoreDNS, `scripts/ci/coredns-tests.sh`; `pod-link` against SeaweedFS, `scripts/ci/s3-tests.sh`; `pod-turn` and `pod-proxy` against coturn, `scripts/ci/turn-tests.sh`), the stable test of the fuzz targets (the job `fuzz-test`), `cargo todo check`, size, the static probes on each target, the job `check-os` (`cargo check --locked --workspace --all-targets --all-features` on `macos-15` and `windows-2025`, no test: a compile break there fails the push), the Worker class (the job `wasm`, `scripts/check-wasm.sh`), `cargo doc`, `scripts/check-probe.py`, `scripts/check-workflows.py`, `scripts/check-wire-vectors.py`; the installer core in each shell and in the labs of `pod-lab` (`scripts/install/test.sh --strict`) |
| `nightly.yml` (with `nightly-cross.yml`) | each night, before a release | tests on macOS, Windows and the other Linux targets (QEMU; one build for each target, its tests in parts); the compile check of macOS and Windows runs in `ci.yml` too (the job `check-os`); the installer core on macOS and Windows (the job `install-os`, `scripts/install/test.sh --strict`) |
| `live.yml` | each day (01:53 UTC), by hand | the ignored live tests: `live_handshake` of `pod-tls`, `mptcp` of `pod-proxy`, `live` of `pod-oci`, `modloop_live` of `pod-guest` (the modloop of Alpine 3.22); the tests of `pod-wormhole` and `pair_code` of `pod-relay` against magic-wormhole's own mailbox server; on Thursdays and by hand, `live_doh` of `pod-dns` (with `scripts/names-proxy.py`), `live` of `pod-wormhole` and `pair_code_live` of `pod-relay` (the public mailboxes, ntfy servers, Nostr relays, WebTorrent trackers and MQTT brokers); `piping_live` of `pod-piping` (a session through ppng.io; the rates through each public Piping Server by hand); `opentunnel_live` of `pod-opentunnel` (a tunnel of opentunnel.xyz); `live` of `pod-natprobe` (a fast probe of the NAT of the runner against the STUN servers of `pod-services`, on Thursdays and by hand); by hand (the job `relay`, its input `relay`), one live test of the relay client of `pod-relay` |
| `services.yml` | each day (02:17 UTC), by hand (a service, a kind, or a measurement; with neither, no `forward-url`: call C89) | `pod-services-watch`: each `[[watch]]` of the data of `pod-services`; a fact that moved fails the run with the file, the value, the new value and the source. The measurements of `scripts/services/` (`edge-facts.sh`) |
| `deny.yml`, `secrets.yml` | each push, each day | licences, advisories, sources; secret scan |
| `plants.yml` | each push that changes a check, by hand | `scripts/plant-each.sh`, in eight shards (`scripts/plant-shard.py`); a push of plants alone runs the shards that hold them (`scripts/ci/plant-plan.py`) |
| `bot-queue.yml` | four times a day, by hand | `scripts/ci/bot-queue.sh`: starts the `ci` run of a bot again that ended because a release ran |
| `adoption.yml` | each push that changes a crate with a trial, by hand | section 8, step 7 |
| `release.yml` | when a crate is done, by hand; then on the tag | section 10; a dry run with no input; the assets of `podlab` (static musl for x86_64 and aarch64, `podlab-install.sh` with its pins, the offline bundle), the same assets of `podrelay` of `pod-relay-serve` (`podrelay-TARGET`, `podrelay-install.sh`, `podrelay-VERSION.tar.gz`; `docs/install.md`; the daemon has no image), the same assets of `podportal` of `pod-portal`, the release index `release-index.json` of `pod-release`, `SHA256SUMS`; `docs/install.md`), the vectors of the token of `pod-relay-core` (`pod-relay-core-tokens.json`, in `SHA256SUMS` and the index) and of `pod-fake-github` and `pod-fake-githome` of `pod-testkit` and `pod-release` of `pod-release` (static musl for x86_64 and aarch64, in `SHA256SUMS`), also in the dry run, and `pod-release sums --all dist` over them; the job `image` builds an image of `podlab`, `pod-fake-github`, `pod-fake-githome` and `pod-release` for `linux/amd64` and `linux/arm64` from these files (`images/release/Dockerfile`), and compares each binary with its asset, also in the dry run; with a version it makes the tag and starts itself on the tag, which signs `SHA256SUMS` (cosign, keyless), checks it with `pod-release verify --all` (a changed file and another tag give 77) and makes the release; on the tag, the job `image` pushes one index for each binary to `ghcr.io/podutils/NAME:TAG`, compares each pulled platform with its asset and attests the provenance of the index in the registry, and the job `notes` adds the digests to the body of the release (call C789) |
| `upstream.yml` | each day | `check-sources.py`; `check-zig-mirrors.py`; the job `cloudflared`: `crates/pod-cloudflare/tools/check-upstream.py` (the pin of cloudflared, with a planted sum) and `crates/pod-cloudflare/tools/check-header-oracle.sh` (the header encoding against cloudflared's Go code) |
| `tor.yml` | each push of `crates/pod-tor`, each Tuesday, by hand | the road through Tor of `pod-tor` and an onion service against a private Tor network of C tor (chutney, `scripts/tor-net.sh`) on the runner |
| `record-issues.yml` | each day | `TODO/github.txt` against GitHub |
| `issue-sync.yml` | each push to `main`, each day, by hand (the input `dry_run`); each project calls it at a tag | `scripts/issue-sync.py`: the dry run, then the status block of each issue, its close and its open from the record |
| `fuzz.yml` | each week | the fuzz targets |
| `guest.yml` | each week, by hand | the tests of `pod-guest` with a real QEMU (TCG; KVM where `/dev/kvm` opens), one guest at a time, and a check that no emulator stays |
| `opentunnel-interop.yml` | each push that changes `pod-opentunnel`, by hand | the OpenTunnel carrier of `pod-opentunnel` against OpenTunnel's own server at v0.6.1, built from its source, with MySQL 8 and its local CA, through squid; then a planted CSR that must fail |
| `forwarder-live.yml` | each day (04:17 UTC), by hand | the built-in forwarders of `pod-egress`, live: GitHub's version line through each, one at a time (podssh's rulings Q56 and Q65), then a planted host that must fail; first the Wisp client against wisp-server-python on the loopback. podssh's `via` and `wstunnel` interop drive its binary and stay in podssh |
| `vmess-interop.yml` | each day (05:23 UTC), each push that changes the VMess road of `pod-egress`, by hand | the VMess road of `pod-egress` against Xray-core of the pinned release (its SHA-256 checked) on the loopback, over a WebSocket and TLS: each cipher, a pipe, a clock 5 minutes off, another ID, another path. podssh's `vless`, `trojan` and `outline` interop and `proxy-nodes-live` drive its binary and stay in podssh |
| `guest-windows.yml` | by hand | the keep-alive mode of `pod-guest` on a real Windows Server 2019 guest under KVM: an unattended install from the evaluation ISO of `microsoft-windows-eval`, six cold boots of `run` with the evidence of each one that times out (T-640), two next commands on new mailbox media through QMP, two controls (T-602) |
| the other live and interop workflows of the moved code | each day, by hand | podssh's `relay-live`, `relay-layer-live`, `warp-live`, `quick-tunnel-*`, `transit-live`, `pair-code`, `tor-live`, `ts-headscale`, `acme-interop`, `reverse-drops`; podnet's live steps of WARP and of the edge. Each moves with its crate |


## 10. Versions and releases

The consumers take the crates by a git tag (Q1).

* One version for the workspace, from `0.1.0`. The tag `vX.Y.Z` releases
  each crate. A consumer writes
  `pod-tls = { git = "https://github.com/PodUtils/podcrates", tag = "v0.3.0" }`,
  adds `https://github.com/PodUtils/podcrates` to `allow-git` in its
  `deny.toml`, and its `Cargo.lock` holds the commit.
* A fork in `vendor/` is a path dependency inside the repository, and
  cargo follows it through the git dependency. A `[patch]` of podcrates
  does not reach a consumer; a `[patch.crates-io]` of a consumer reaches
  the crates.io dependencies of podcrates.
* `release.yml` tags when a crate is done and `main` is green, and
  writes `docs/releases/vX.Y.Z.md`: the crates that changed and each
  breaking change. A release is unattended. A change of a public API or
  of a wire format raises the minor version (0.x).
* Each `pod-*` dependency has `path` and `version`, so that a publish to
  crates.io works. The owner reserved the names on crates.io (0.0.0
  placeholders).
* `publish.yml` is the publish to crates.io, apart from `release.yml`
  (the ruling "publish.yml everywhere"). crates.io trusts this file name
  in the environment `crates-io` (only a tag `v*` deploys to it): no
  token is stored, and `rust-lang/crates-io-auth-action` gets a token for
  30 minutes. A tag push starts it, and `release.yml` dispatches it on its
  tag (a push with `GITHUB_TOKEN` starts no workflow). Each run does the
  dry run (`cargo publish --workspace --dry-run`); the publish runs only
  when the switch `crates-io` of `[workspace.metadata.podcrates]` in
  `Cargo.toml` is true at the tag. It stays false while Q1 stands.
* A crate that needs a patch of `vendor/` has `publish = false` until the
  fork has a crate name of its own: a package builds with no `[patch]`.
  `pod-iroh` (the fork `vendor/iroh-relay`: `QuicAdmit`, SOCKS5) and
  `pod-relay-serve` (it turns on the feature `server` of `pod-iroh`) are
  such crates (T-4350). `cargo publish --workspace` skips a crate with
  `publish = false`, so `publish.yml` needs no exclude list.
* A new crate name is reserved by the owner on crates.io before its first
  publish; trusted publishing does not work for a name that is not
  reserved. `pod-*` names are of podcrates only.
