This file holds the entries of milestone M5: the work that keeps the crates
in step with their consumers.

# T-040: The trial of podvm

**Source:** `docs/design.md`, section 8, step 7; `docs/decisions.md`,
call C16.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

podvm uses the blocking facade of `pod-relay` and `pod-term`. Its trial
needs its repository.

## Premise

- PodUtils/podvm is public: this session reads it through the mirror and
  a clone, which a trial needs; it writes nothing there. podvm takes
  `pod-term`, `pod-tls`, `pod-proxy`, `pod-relay` (feature `blocking`),
  `pod-services`, `pod-egress`, `pod-netstack` and `pod-todo`, in this
  order (PodUtils/podvm#194).

## Approach

adoption/podvm/: the commit, the patch; `adoption.yml` runs it. The first
trial is `pod-term` (podvm's line discipline), at podvm `0249527` (C21).

## Prove

```sh
gh workflow run adoption.yml -f consumer=podvm -f crate=pod-relay
```

## Start condition

podvm gave the commit of its rename (PodUtils/podvm#194: `0249527`). The
edition of podvm is not a condition: a crate of edition 2021 takes a
dependency of edition 2024; the patch raises podvm's `rust-version`.

## Done

2026-11-06, partial. The patch of the trial of `pod-term` (`784469a`), at podvm `0249527`:
`PodUtils/podvm:crates/podvm-ssh/src/session.rs` takes `pod_term::echo` and keeps its
supervisor; podvm's own 29 tests of the discipline pass on pod-term, with
two of them changed to pod-term's Home and End (the screen's cursor moves
with the line's); clippy of podvm's workspace, rustfmt, podvm's record
gate, the toolchains and the static binary `shell` pass
(`sh scripts/adoption.sh podvm pod-term`). podvm took `pod-term` at
`v0.3.0` in podvm `75ed306` (PodUtils/podvm#197): each line of the `.run`
passed there, `session_interactive` too (12 passed against sshd); the trial
leaves the directory of podvm.

2026-11-06, partial. The trial of `pod-tls` at podvm `b5473a2`
(the patch of the trial of `pod-tls`, `87a1338`, 8 files, 119 lines in, 148 out, with no
default feature: no tokio). `podvm-image` keeps its choice of the host
bundle, its words and its verifier for a registry named insecure; pod-tls
reads the bundle alone as a `CaFile`, else the compiled-in roots, and makes
the configuration over ring. `podvm-ssh` takes a `Context` with its host
bundles and `Context::tls_over_blocking`; the handshake comes before the
WebSocket upgrade, so `mux.rs` sets the write bound before TLS. podvm drops
`rustls-pemfile` and its own `webpki-roots`; the `pod-term` tag moves to
`v0.4.0`. One test changed: `garbage_server_name_is_refused_before_the_handshake`
expects pod-tls's words (`is not a valid server name`). Each step of
`sh scripts/adoption.sh podvm pod-tls` passed: podvm-ssh 101 tests,
podvm-image 23 (`tls`, `registry`, `transport`), podvm-complete 15 (`pkg`,
`reach`), clippy, rustfmt, the record gate, the toolchains, the static
`node` and `podvm`; `mux_two_client` runs only where sshd is. A loopback
check outside the patch gave the three results of the handshake: an
unknown issuer with the hint, TLS 1.3 to a private CA, a wrong name refused.
Release sizes, x86_64 musl: `podvm` 3281976 to 3314744 bytes (+32768),
`node` 1622872 to 1676120 (+53248), `operator` 1594264 to 1635224
(+40960). Changes of behaviour: `podvm-ssh` trusts the first usable host
bundle and the compiled-in roots together (before: each host bundle, the
compiled-in roots only when none loaded); a bundle with a block that is not
base64 is passed over (pod-tls's PEM reader refuses the whole file). Gap of
pod-tls: `Words` has no form for a consumer whose only place of a CA adds
to the roots (`podvm-ssh`: the host bundle); its hint says "replace". Left:
the trial of `pod-proxy` (the synchronous face, T-063), then the other
crates of the order of PodUtils/podvm#194.

podvm took `pod-tls` 0.4.0 with no tokio in podvm `b917f97`
(PodUtils/podvm#203): each line of the `.run` passed there, `mux_two_client`
too (15 against sshd); podvm accepts the three changes of behaviour (its
call C9). The trial leaves the directory of podvm. The next hand-offs start
at podvm `b917f97` or later: podvm splits its files to 500 lines
(PodUtils/podvm@T-1674), and the files of M6 are split already.

2026-11-06, partial. The trial of `pod-proxy` (feature `blocking`) at
podvm `f9eae80` (the patch of the trial of `pod-proxy` (`27f8688`), 6 files, 277 lines in,
3 out). `podvm-ssh` takes `pod-proxy` at `v0.4.0`. `transport::Dialer`
gets `from_environment` and `with_environment`: when a proxy variable is
set, `transport/egress.rs` makes a `blocking::Dialer` with
`Settings::new("podvm", ProxyChoice::FromEnvironment(..))` and
`resolve::System`; `proxy_at` decides, and `stream` carries a dial through
the proxy. A direct target (the loopback, `NO_PROXY`) keeps podvm's direct
dial, with its bound on the resolution and each address in turn. With no
proxy variable, no runtime starts. The relay legs (`dial_ws`: the node and
the operator) use it; the `proxy` binary (an SSH `ProxyCommand`) stays
direct. An unusable proxy variable now fails the relay dial. Six new tests
(`transport/egress/tests.rs`): a stand-in CONNECT proxy on the loopback for
`HTTPS_PROXY` and `ALL_PROXY`, the loopback and `NO_PROXY` around it, an
unusable setting refused, no runtime with no proxy. Each step of
`sh scripts/adoption.sh podvm pod-proxy` passed: podvm-ssh 107 tests,
clippy, rustfmt, the record gate, the toolchains, the static `node`,
`operator` and `podvm`; `mux_two_client` runs only where sshd is. tokio
comes to `podvm-ssh` only (`pod-core`, `pod-tls`, `pod-proxy`); `podvm`
has none. Release sizes, x86_64 musl: `podvm` 3314744 bytes, no change;
`node` 1672024 to 1913816 (+241792); `operator` 1635224 to 1864728
(+229504). `podvm-image` and `podvm-complete` keep ureq 2 and podvm's own
proxy rules: `blocking::Client` reads each body into memory, and a blob of
a registry is streamed to disk. Gaps of pod-proxy: no streamed body in
`blocking::Client`; the drop of a `blocking::Dialer` waits for a lookup of
the system resolver that its timeout left behind (`Runtime` drop waits for
`spawn_blocking`); a `blocking::Stream::Exec` has no read limit. Left: the
take of this patch by podvm, the registry client, then the other crates of
the order of PodUtils/podvm#194.

podvm took `pod-proxy` (feature `blocking`) for the relay legs in podvm
`b1138c2` (PodUtils/podvm#205): each line of the `.run` passed there,
`mux_two_client` too; podvm accepts the size, the refusal of an unusable
variable and of a proxy at a command (its call C10). podvm's registry and
image pulls can move to `blocking::Client::send_streamed` (T-069).

podvm moved to v0.5.0 in podvm `cec4bcb` (PodUtils/podvm#207): its podcrates
dependencies name `v0.5.0`, and podvm-ssh's `Words` set `replace_roots`
empty and `add_roots` to the host bundle (T-068). podvm asks podcrates for
the next trial: podvm-image's registry transport and the guest image fetch
on `blocking::Client::send_streamed`, at podvm `cec4bcb` or later, with a
pull through a local CONNECT stand-in and its `NO_PROXY` bypass.

2026-11-06, partial. The trial of `pod-proxy`'s streamed client in podvm
(PodUtils/podvm@T-1677, PodUtils/podvm#207) at podvm `f3eccd8`
(the patch of the trial of the registry (`8b30023`), 16 files, 896 lines in, 353
out). `podvm-image` takes `pod-proxy` (feature `blocking`) and `pod-core` at
`v0.5.0`. The new module `net.rs` carries each HTTP request of podvm through
`blocking::Client::send_streamed`: the registry (manifests, tags, blobs, the
token realm), the Windows guest image fetch of `podvm` and the mirror probe
of `podvm-complete` (`reach.rs`). Each blob streams through
`blocking::Streamed` into podvm's verifier and the staged file. The proxy is
the environment's by the rules of `pod-proxy`; podvm joins `NO_PROXY` and
`no_proxy` and pins `ip6-localhost` to `::1`, so its own rules hold, and
`Policy::use_proxy` goes. Each request takes podvm's TLS configuration by
`Trust::caller` (verified, or accept-any for a registry named insecure).
`net.rs` follows a redirect of a GET or a HEAD (five at most), keeps
`Authorization` on its host and refuses `https://` to `http://`: the crate
follows none. podvm names the host of a transport failure once
(PodUtils/podvm@T-1420): it takes the repeats of the host out of the words
of the crate (`could not connect to H: H: Connection refused`). ureq leaves
podvm. New tests: `net::` (the loopback and `NO_PROXY` decisions, a command
refused, redirects and the credential, a status) and `tests/proxy_pull.rs`
(a pull of the fixture of PodUtils/podvm@T-1531 through a stand-in CONNECT
proxy that `HTTPS_PROXY` names, by a name that only the proxy resolves, and
its `NO_PROXY` bypass, each in a child process). Changed tests: `registry::tests` (the origin, the refused port and
the lowercase causes through `net`), the loopback test moves from
`transport.rs` to `net::tests`, and `windows::setup`'s hung origin; only
ureq's types differ. Each step of `sh scripts/adoption.sh podvm
pod-proxy-registry` passed: podvm-image 173 tests, the Windows fetch,
store_gates, pkg:: and reach::, podvm-ssh 107 tests, clippy, rustfmt, the
runtime-state rows, the record gate, the toolchains, no ureq in the graph,
the static `node` and `podvm`; `mux_two_client` runs only where sshd is.
Release size of `podvm`, x86_64 musl: 3314744 to
3282072 bytes (-32672): tokio comes in (`pod-core`, `pod-tls`, `pod-proxy`,
`tokio-rustls` under `podvm-image`), and ureq, `url`, the ICU crates and
base64 0.22 go. Gaps of pod-proxy: no redirect; no keep-alive, so each
request is a new TCP and TLS connection; one limit for the dial and the head;
`HTTP_PROXY` is not read; the words of a dial failure repeat the target.
podvm's `docs/decisions.md` C10 ("never into the `podvm` binary") needs a
new call of podvm. Left: the take of this patch by podvm.

podvm took the registry patch in podvm `06f2427` (PodUtils/podvm#208):
each HTTP request of podvm goes through `blocking::Client::send_streamed`,
and ureq leaves; each line of the `.run` passed there, `mux_two_client`
too. podvm's call C10 now lets the private runtime of `pod-proxy` into its
binaries. podvm waits for T-075 and T-077 and the trial of `pod-hostprobe`.

2026-11-06, partial. The trial of `pod-hostprobe` in podvm at `b32b19c`
(the patch pod-hostprobe.patch of adoption/podvm, in git at `5535a27`, T-055): each step of `sh
scripts/adoption.sh podvm pod-hostprobe` passed; `adoption.yml` runs podvm
again. podvm took the patch in podvm `8899c2e` (PodUtils/podvm#210).

# T-097: Ports and snapshot moves of the drift of `pod-core` and `pod-services`

**Source:** the red job `sources` of the `upstream` workflow (triage of GitHub #18 to #34)
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`scripts/check-sources.py` reports changes of `pod-core` (2 blocks) and
`pod-services` (3 blocks). Four of the changes touch no value of the
data: a split, a call instead of a constant, a test that reads the
default relay from `pod-services`. One value may need a port: podnet
(T-068) uses `1.1.1.1:443` as the default of the TCP probe, and
`crates/pod-services/services/cloudflare-dns.toml` has no `tcp` endpoint
for it (it has `udp-1`, `udp-2` and `trace`).

## Premise

- Read: the report of the check with the clones of podssh, podnet and
  podvm at their `main`, and the data files.
- Not measured: a run of the check after the move.

## Approach

Decide the value: add an endpoint `tcp-1` with a source, or record that
the probe target is code of podnet. Then move the snapshot of the other
blocks (new blob ids and commit) in `crates/pod-core/SOURCES` and
`crates/pod-services/SOURCES`.

## Prove

```sh
python3 -I scripts/check-sources.py
cargo test -p pod-services
```

The first command runs with the clones and exits 0.

## Done

2026-11-09. Each change was code only, and no value of `pod-services` or
`pod-core` changed: a split (podvm `f9eae80`), a call in place of a
constant (podnet `bf0c7ca`, `380d9a4`, `0293f91`), the `socks5h` scheme of
the tailscale proxy (podssh `ccfef9ee`), a test that reads the default relay
from `pod-services` (podssh `72fb94d`). The five blocks moved to the commit
that the check reads (main, or the parent of the take) with the new blob
ids. podnet's TCP probe of T-068 (`1.1.1.1:443`) is the endpoint `trace`
of `cloudflare-dns.toml`; its comment names the use. podnet keeps the
default in its own code (`src/cli/cmd/warp/args.rs`) until `pod-warp`
takes it (T-028). `python3 -I scripts/check-sources.py` with the clones of
podssh, podnet and podvm exits 0, and `cargo test -p pod-services` passes.

# T-098: The asks of cfb (GitHub #35) and githome (GitHub #36) go to their owners

**Source:** GitHub #35 and #36
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

GitHub #35 holds 84 asks of cfb, and GitHub #36 holds 12 asks of githome,
a forge CI runner host. Each ask goes to a crate of podcrates, to podssh,
podnet or podvm, or to a new project. Some asks need a ruling of the owner
(new projects, platforms other than Linux, signed releases).

## Premise

- Read: the bodies of #35 and #36, `docs/design.md` (section 4) and the
  records of the consumers.
- Not measured: the asks against the code of each repository.

## Approach

Triage each ask. Write an entry of podcrates for each ask that a crate
takes. Send each ask of a consumer to its session in a COORD issue. Write
each question for the owner in `TODO/PROGRESS.md`. Add each new crate name
to GitHub #1.

## Prove

```sh
cargo todo check
```

Each ask of #35 and #36 names its entry, its COORD issue or its question
in `TODO/issues.md`.

## Done

2026-11-09. Each of the 96 asks of #35 and #36 has its route in
`docs/research/fleet/asks.md`: an entry of podcrates (T-099 to T-120,
`62729c9`), a COORD issue to its consumer (#38 to podssh, #39 to podvm,
#40 to podnet), a new project of the owner's ruling, or a deferral of the
owner. The owner ruled each question on 2026-11-09 (`docs/decisions.md`,
`2ebbfef`). GitHub #1 has the new crate names. `cargo todo check` agrees.

# T-168: Tests that bind a Unix socket under the temporary directory fail when its path is long

**Source:** T-020 (`sh scripts/agent/check.sh` with a `TMPDIR` of 75 bytes).
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A Unix socket path has at most 107 bytes (`SUN_LEN`). With a `TMPDIR` of
75 bytes, the three tests of `crates/pod-gsr/tests/blocking.rs` fail at the
bind ("path must be shorter than SUN_LEN"). Other tests make socket files
under `std::env::temp_dir()` with long names too
(`crates/pod-gsr/tests/unix_loopback.rs`, `crates/pod-broker/tests/`,
`crates/pod-proxy/tests/egress.rs`, `crates/pod-guest/src/`).

## Premise

- Measured: the three tests of `blocking.rs` fail with that `TMPDIR` and
  pass with `/tmp`.
- Not measured: each other test that binds a Unix socket.

## Approach

Add to `pod-testkit` a socket path under a short directory: the temporary
directory when the path fits, else a new private directory under `/tmp`.
Each test that binds a Unix socket takes it. A test with a `TMPDIR` of 100
bytes proves it.

## Prove

```sh
TMPDIR=$(mktemp -d /tmp/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.XXXX) cargo test --workspace --all-features
```

## Done

2026-11-10, the commit of this entry. `pod_testkit::host::socket_dir` and
`socket_path` give a socket path under the temporary directory, or under
`/tmp` when that path is too long. The tests of `pod-gsr` (`blocking`,
`unix_loopback`), `pod-proxy` (`egress`), `pod-guest` (`dos`), `pod-term`
(`calibration`, the tmux socket) and `pod-broker` (`control`, `tunnel`;
its own copy is gone) take them. `pod-supervise` addresses its socket by
`/proc/self/fd` and needs no change. With a `TMPDIR` of 74 bytes under
`/tmp`, `cargo test --workspace --all-features` passes (exit 0).

# T-199: `pod-e2e`: snow on the line of `chacha20poly1305` 0.11

**Source:** T-021 (`cargo deny check bans`).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

snow 0.10.0, the newest release on crates.io on 2026-11-11, takes
`chacha20poly1305` 0.10 and `chacha20` 0.9. The workspace takes 0.11 of
each (`pod-tls`, `pod-session`). A binary with `pod-e2e` thus carries two
ChaCha20-Poly1305 stacks, and `cargo deny check bans` gives two warnings
of a duplicate more. podssh had the same tree before its take.

## Premise

- Measured: `cargo tree -i chacha20poly1305@0.10.1` names snow alone;
  `cargo search snow` gives 0.10.0 as the newest release.
- Not measured: the size of the second stack in a release binary.

## Approach

When snow releases a version on the 0.11 line of RustCrypto, take it with
the same features, then run the tests and the plants of the crate and the
static probe. Until then, nothing changes: a duplicate is a warning of
`deny.toml` (`multiple-versions = "warn"`).

## Prove

```sh
cargo tree -i chacha20poly1305@0.10.1
cargo test -p pod-e2e --all-features
sh scripts/plant-each.sh --group e2e
```

The first command finds no such package.

## Start condition

A release of snow that takes `chacha20poly1305` 0.11.

# T-210: A plant whose file changed goes stale, and only `plants.yml` finds it

**Source:** the `plants` run 43020335301 (on `e71f813`): `probe-lean-tokio` STALE
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`f105d34` (T-024) added lines to `examples/static-probe-lean/Cargo.toml`.
The patch of the plant `probe-lean-tokio` held the old context, so it did
not apply. No check of a push applies a patch: `plants.yml` found it 20
minutes after the push, and `check.sh` passed.

## Premise

- Read: the log of the run (`STALE probe-lean-tokio: the patch does not
  apply: error: patch failed: examples/static-probe-lean/Cargo.toml:14`);
  `scripts/plant-each.sh` (a stale patch fails only in a full run).

## Approach

`plant-each.sh --apply`: `git apply --check` of each patch against the
tree, in less than one second. `check.sh` (step `paths`) and the lint job
of `ci.yml` run it. Regenerate the patch of `probe-lean-tokio`. The plant
`plants-stale` breaks the context of one patch.

## Prove

```sh
sh scripts/plant-each.sh --apply
sh scripts/plant-each.sh plants-stale probe-lean-tokio
```

## Done

2026-11-11. `plant-each.sh --apply`; `check.sh` and `ci.yml` run it. The
patch of `probe-lean-tokio` is made again against the manifest with
`pod-wg` and `pod-confine`. The old patch gives `STALE probe-lean-tokio`
and exit 1; the new one gives 0 stale. `plant-each.sh plants-stale
probe-lean-tokio`: 2 caught.

# T-243: Dependabot of 2026-11-12: trufflehog 3.99.8, toml 1.2.1, and foreign-types 0.5.0 declined (GitHub #79, #80, #81)

**Source:** GitHub #79, #80, #81 (pull requests of Dependabot)
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Dependabot opened three pull requests against `14719eb`: the image of
TruffleHog (`images/trufflehog/Dockerfile`, 3.99.7 to 3.99.8), `toml`
(1.2.0 to 1.2.1, with `toml_datetime` and `serde_spanned`), and
`foreign-types` (0.3.2 to 0.5.0). The ruling "Dependabot" applies each
judged update as an own commit on `main` and closes the pull request.

## Premise

- Read: the diff of each pull request. Measured on 2026-11-12: the tag
  `3.99.8` of `trufflesecurity/trufflehog` at Docker Hub is the index
  `sha256:674b2f18…`, the digest of the pull request.
- `foreign-types` 0.3.2 comes only from `openssl` 0.10.82 (`pod-gsr`),
  which takes `foreign-types` 0.3: a 0.5.0 cannot replace it in the lock.

## Approach

Apply #79 and #80 as own commits; decline #81 with its reason; close the
three pull requests with a link to the commit or the reason.

## Prove

```sh
cargo test --workspace --all-features
```

## Done

2026-11-12. `e738466` (trufflehog 3.99.8 by its digest) and `60903e7`
(`toml` 1.2.1, `toml_datetime` 1.1.3, `serde_spanned` 1.1.3, in both
locks). #81 declined: `openssl` 0.10 takes `foreign-types` 0.3.

# T-306: `pod-services`: six podvm files of its block changed after `2be31b2` (`upstream.yml` red since 2026-11-10)

**Source:** `upstream.yml`, job `sources`, runs 42820129877 and 43017701535 (red on schedule since 2026-11-10; no entry knew it).
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`scripts/check-sources.py` finds changes of podvm files of the block of
`2be31b2` in `crates/pod-services/SOURCES`:
`PodUtils/podvm:crates/podvm-measure/src/workload.rs`,
`PodUtils/podvm:crates/podvm/src/images/list.rs`,
`PodUtils/podvm:crates/podvm/src/images/login_extract.rs`,
`PodUtils/podvm:experiments/390-machine-ssh.sh`,
`PodUtils/podvm:experiments/lib/kvm-guest-base.sh`, and the removal of
`PodUtils/podvm:experiments/220-extract-path-safety.sh`. Each change is a
port of a value of `pod-services` or a re-record of the block.

## Premise

- Read: the diff of each file from `2be31b2` to podvm's `7af63a0`
  (`main`), with a local clone.

## Approach

For each file: a value of `pod-services` that moved is a port; a file
whose values podvm now reads from `pod-services` is a take (`taken`); a
change of no value moves the file to a block at a newer commit.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podvm=CLONE --clone PodUtils/podnet=CLONE --clone PodUtils/podssh=CLONE pod-services
```

## Done

2026-11-12. No value of `pod-services` changed; no port.

- `workload.rs`, `list.rs`, `login_extract.rs`: podvm's `b0a3e05` (its
  PodUtils/podvm@T-1679) reads the pinned image, the kernel's archive and SHA-256, and
  the default server of login from `pod-services`: a take. `list.rs` and
  `login_extract.rs` keep their blobs at the parent of the take and get
  `taken b0a3e05` in the block of `2be31b2`. `workload.rs` changed before
  the take (`60d11c5`: the pin from `mirror.gcr.io`, which
  `mirror-gcr-registry` holds; `36b15ec`: the guest's init and console):
  a block at `fff8805` (the parent of the take) with `taken b0a3e05`.
- `390-machine-ssh.sh` and `kvm-guest-base.sh`: podvm's runs of the guests
  on a hosted runner and the check of the digest of the vendor image after
  the setup; no value moved: a block at `7af63a0`.
- `220-extract-path-safety.sh`: podvm retired it at `323a4a8` (its
  PodUtils/podvm@T-1734; its checks are tests of `pod-extract`). It leaves the block; the
  fact `experiment-images` of `docker-hub-registry` stays for the
  experiments 70, 80 and 90.
- The Prove command with the three clones: each block of `pod-services`
  has 0 changes.

# T-307: The nightly at `0edd703` is red: a test of `pod-guest` with no Linux gate, the TCP-list tests on targets with `socketcall(2)`, a bound of 1 s under riscv64

**Source:** `nightly.yml` run 43179371651 at `0edd703` (dispatched to prove the gate of `crates/pod-oci/tests/live.rs`).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Three causes make the nightly red:

1. macOS and Windows: `crates/pod-guest/tests/convert.rs` has no
   `#![cfg(target_os = "linux")]`; the crate is empty on another target,
   so the test does not build (`unresolved imports pod_guest::convert_argv`).
2. i686 and powerpc64le: since T-262 a spec with a TCP list is refused on
   a target with `socketcall(2)`. Nine tests compiled or ran such a spec
   and unwrapped the result: four rule tests of
   `crates/pod-confine/src/compile/tests.rs`, two of
   `crates/pod-confine/tests/apply.rs`, one of
   `crates/pod-confine/tests/sockets.rs`, two of
   `crates/pod-enter/tests/confine/linux.rs`.
3. riscv64 (emulated): `forward_url_ends_at_its_bound` of
   `crates/pod-services-watch/tests/watches/forward.rs` had a bound of
   1 s, and the authentication alone took longer.

## Premise

- Read: the logs of the jobs of run 43179371651.
- Not measured here: the macOS, Windows, powerpc64le and riscv64 jobs (the
  next nightly).

## Approach

1. The Linux gate of the test.
2. `Spec::compile_on(abi, socketcall)` (for the tests): the rule tests
   compile as for a target with no `socketcall(2)`, so they check the
   rules on each target; the refusal keeps its own test. The kernel tests
   check the refusal on a target with `socketcall(2)` and end there.
3. A bound of 5 s.

## Prove

```sh
cargo test -p pod-confine -p pod-enter -p pod-guest --all-features
```

and a dispatch of `nightly.yml`.

## Done

2026-11-13. The fixes are `3d9f1f5`. `nightly.yml` run 43417105533 at
`d8c8ae6` (a descendant of `3d9f1f5`) proves each cause: the jobs
`test (macos-15)`, `test (macos-15-intel)`, `test (windows-2025)`,
`test (windows-11-arm)`, `cross (i686-unknown-linux-musl)` and
`cross (powerpc64le-unknown-linux-musl, ppc64le)` pass; in the job of
riscv64, `forward::forward_url_ends_at_its_bound` passes, and only two
bounds of `pod-warp` fail (T-532, done).

# T-308: `pod-core` and `pod-relay`: three podssh files of their blocks changed (`upstream.yml` at `c553207`)

**Source:** `upstream.yml` run 43185447717, job `sources`, at `c553207` (after T-306).
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`scripts/check-sources.py` finds three changed podssh files:
`PodUtils/podssh:crates/podssh-relay/src/open.rs` and
`PodUtils/podssh:crates/podssh-relay/tests/cache.rs` (the block of
`600d59e` of `crates/pod-core/SOURCES`), and
`PodUtils/podssh:crates/podssh-relay/src/lib.rs` (the block of `75a5031`
of `crates/pod-relay/SOURCES`).

## Premise

- Read: the diffs and the logs of the three files in a clone of podssh.

## Approach

A port where podssh changed code of the crate; else a `taken` line or a
block at a newer commit.

## Prove

```sh
python3 -I scripts/check-sources.py --clone Azathothas/podssh=CLONE --clone PodUtils/podssh=CLONE pod-core pod-relay
```

## Done

2026-11-12. No port.

- `open.rs` and `tests/cache.rs`: podssh's take of `pod-relay`
  (`0872c2c6`) took the code that the block of `pod-core` reads; both
  blobs at the parent of the take are the recorded ones. The block gets
  `taken 0872c2c6` for the two paths.
- `lib.rs`: before its take podssh added the modules of its own roads
  (`tox`, `ygg`, `hyperdht`, `packet_stream`; PodUtils/podssh@T-734 to
  PodUtils/podssh@T-736), which are no code of `pod-relay`. The file moves
  to a block at `a4b21a5` (the parent of the take) with `taken 0872c2c6`.
- `check-sources.py` with clones of podssh, podnet, podvm and podrunner,
  over each crate: exit 0, no change.

# T-323: `services.yml` at `613058c` is red: Serveo's banner names its console, a text watch of shiftr names an endpoint, no RDAP for `.me`, and openbare.xyz in 66 days

**Source:** `services.yml` run 43195020023 at `613058c`.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Four findings of the daily watch:

- `MOVED serveo forward-url`: the banner of `serveo.net:443` names
  `https://console.serveo.net/settings` first. The rule (`https://`,
  `.serveo.net`) accepts it, and the GET of T-267 shows no forward there.
- `FAILED shiftr-mqtt http-text`: the two text watches of `shiftr-mqtt`
  name an `endpoint`, and `http-text` reads only `url`.
- `FAILED localtunnel rdap`: `.me` has no RDAP server in IANA's
  bootstrap, and `rdap.org` answers 404 for `localtunnel.me`.
- `FAILED openbare-xyz rdap`: the registration ends on 2027-01-17, in 66
  days; the bound is 90 days.

## Premise

- Read: https://serveo.net/docs/ (2026-11-12) links
  `console.serveo.net/domains` and `console.serveo.net/ssh/keys`: the
  console of the account.
- Measured: `https://data.iana.org/rdap/dns.json` has no row for `me`;
  `https://rdap.org/domain/localtunnel.me` answers 404 (2026-11-12).

## Approach

- `serveo`: the fact `url-skip` = `console.serveo.net`.
- `http-text` takes `url` or `endpoint` (the URL of the endpoint).
- `localtunnel`: a watch `tls-name` of `api` in place of `rdap`.
- `rdap`: the argument `ahead-days`, 30 where the watch gives none;
  `ajam.dev` gives 90 (call C125).

## Prove

```sh
cargo test -p pod-services -p pod-services-watch --all-features
cargo run -q -p pod-services-watch -- --service serveo --service shiftr-mqtt --service localtunnel --service openbare-xyz
```

## Done

2026-11-12. The four findings have their fix; the next `services.yml`
run proves them.

- `serveo.toml`: `url-skip` with the measured banner as its source;
  `tests/forward.rs` picks the tunnel after the console URL.
- `http.rs`: `text` reads `url`, else the URL of `endpoint`; a watch with
  neither fails by name. Test `http_text_wants_the_text`.
- `localtunnel.toml`: `tls-name` of `api`; `tests/api.rs` holds it.
- `rdap.rs`: `ahead-days` (`AHEAD_DAYS` 30), a note under `NOTE_DAYS`
  (90) with no finding; test `rdap_wants_a_registration_that_does_not_end_soon`.
- The shiftr defect passed each test because no test reads the
  arguments of each watch of the data: T-324.

# T-324: `pod-services-watch`: no offline test checks the arguments of each watch of the data

**Source:** T-323 (the text watches of `shiftr-mqtt`).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A watch of the data with a missing or a misnamed argument passes `cargo
test`, and fails only in the daily `services.yml` run against the live
service. `shiftr-mqtt` named `endpoint` for `http-text`, which reads
`url`; the defect showed one day after the data landed.

## Premise

- Read: `crates/pod-services-watch/tests/watches/data.rs` checks the kind
  of each watch, not its arguments; `src/args.rs` finds a missing argument
  only when the watch runs.

## Approach

Each kind declares its arguments: the ones it needs, the optional ones,
and the groups of which one is needed (`url` or `endpoint`). A test reads
each watch of `pod_services::all()` against the declaration of its kind:
a missing argument, an unknown argument and a name of an endpoint or a
fact that the service does not have fail with the service and the watch.
The declaration is the one source of the table "The schema" of
`crates/pod-services/README.md`, or a test compares the two.

## Prove

```sh
cargo test -p pod-services-watch --test watches data
```

## Done

2026-11-12. `src/schema.rs`: `arguments(kind)` (the needed arguments, the
groups of which one is needed, the optional ones) and `faults(service,
watch, is_service)` (a missing or an unknown argument; a name of no
endpoint, no role, no fact, no service). `run` checks the arguments
before the network. Tests `data::each_watch_of_the_data_has_the_arguments_of_its_kind`,
`data::each_kind_has_a_table_of_arguments`, and the cases `t5` and `t6`
of `http::http_text_wants_the_text`. Plant
`services-unknown-argument-passes`. Each watch of the data passes.

# T-325: The nightly at `613058c` is red: the stage of a socket does not fit on macOS, and four bounds under riscv64 are not scaled

**Source:** `nightly.yml` run 43195242737 at `613058c` (jobs 131104397543, macOS arm64; 131104398223, the cross test of riscv64 under qemu-user).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

- macOS: `a_socket_has_its_mode_under_each_umask` (`pod-broker`) saw the
  socket with mode 777 under the umask 000.
- riscv64: `the_channel_rides_the_layer_through_cut_links_with_one_handshake`
  (`pod-relay`), `a_large_download_crosses_a_bounded_link` (`pod-netstack`),
  three tests of `pod-quic/tests/datagrams.rs` and
  `a_session_carries_bytes_that_the_relay_never_sees_in_plain`
  (`pod-e2e`) went past their bounds.

## Premise

- Read: `crates/pod-core/src/files/socket.rs`. The stage path is the
  parent, `/.pod-broker-` and 16 hex digits, and `/s`: 31 bytes more than
  the parent. macOS gives `sun_path` 104 bytes, and its temporary
  directory with the name of the test is about 75. A stage that does not
  fit is skipped: a bind at the path, then a `chmod`, the window of T-196.
- Read: the four bounds of the riscv64 failures do not use
  `pod_testkit::host::scaled`; the download ran at 578 kB/s for 29 s
  under qemu-user.

## Approach

- The name of the stage is `.pb-` and 16 hex digits (20 bytes): each
  socket directory of a test (80 bytes at most, `pod_testkit`) takes the
  stage. A unit test holds the bound.
- `scaled` on the bounds of the four tests; the floor of the rate of the
  download is a fifth under an emulator.

## Prove

```sh
cargo test -p pod-broker --all-features
cargo test -p pod-netstack -p pod-quic -p pod-e2e -p pod-relay --all-features
```

## Done

2026-11-12. The next nightly proves both platforms.

- `bind.rs`: `random_name` gives `.pb-` and 16 hex digits; `stage_fits`;
  test `a_parent_of_80_bytes_takes_the_stage`. The plant
  `broker-bind-at-the-path` is regenerated.
- `scaled` in `pod-relay/tests/e2e_layered.rs`,
  `pod-quic/tests/datagrams.rs`, `pod-e2e/tests/e2e_harness/mod.rs` and
  `pod-netstack/src/stack/tests/link.rs` (with `pod-testkit` as a
  dev-dependency of `pod-netstack`).

# T-351: `services.yml`: a host that gives no answer to one runner fails the daily run

**Source:** `docs/live-calls.md` (row L21); `services.yml` runs
42803032733, 42806121501, 42933757949, 43145957804.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** M
**Status:** partial

## Problem

A watch fails the daily run when its host gives no answer to the runner:
a connect that times out, no route, or a reset before the first byte.
The runners of GitHub reach the network from AWS or from Azure, and some
hosts do not answer the addresses of one cloud. Thus a red run can say
nothing about the service. Four of the seven red runs of `services.yml`
that were read hold such a failure: Trojan nodes "timed out after 29s".
A red run that is not ours hides a finding that is ours.

## Premise

- Read: https://docs.github.com/en/actions/concepts/runners/github-hosted-runners
  (2026-11-12): Linux runners of 2 and 4 cores run on AWS or Azure.
- Measured (the logs of the runs, read 2026-11-12): `node-bolab-trs02`
  and `node-bonds-sg1` timed out in runs 42803032733, 42806121501 and
  42933757949; `node-trojan-70-34-207-14` in run 43145957804. The Eclipse
  MQTT sandbox gave no answer to `live.yml` run 43172235777 and each day
  after, and it left the catalog (call C94): a service that left gives no
  answer on each run.
- Not measured: whether the nodes answer from another network on the same
  day.

## Approach

Call C153. The runner gives each failure a class: `no-answer` (a connect
timeout, no route, a reset before the first byte) or the others. A
`no-answer` failure is a finding of a scheduled run only when the last
scheduled run had a `no-answer` failure of the same watch. The first one
prints `FAILED (first no answer)` in the summary and does not fail the
run. A run by hand fails on each finding.

The state is one file, the list of the `no-answer` watches of the run,
kept in the cache of the job (actions/cache 6.1.0 at
`55cc8345863c7cc4c66a329aec7e433d2d1c52a9`): the key
`services-no-answer-RUN_ID`, the restore prefix `services-no-answer-`.
With no state (the first run, a cache that expired), each `no-answer`
failure is a first one.

## Prove

```sh
cargo test -p pod-services-watch --all-features
sh scripts/plant-each.sh services-no-answer-twice
gh workflow run services.yml
```

A plant: a watch of a closed port on the loopback with a state that names
it must fail; with no state it must pass with the line `first no answer`.

## Done

2026-11-12, commit `ad10864` (call C155 gives the class):

- `Finding::NoAnswer`, given where the failure is made: a dial whose
  `pod_proxy::DialError` is a connect timeout, no route, or a refused or
  reset connect (`Net::tcp`, `Net::send`, `Net::streamed`, the WebSocket
  dial), and a TLS handshake that the network ended before the first byte
  of the server (`src/heard.rs` notes the first byte). `answer::State` is
  the rule of call C153; the runner takes `--no-answer-was` and
  `--no-answer-now`. `services.yml` restores the list of the last
  scheduled run from the cache of the job (actions/cache 6.1.0 at
  `55cc8345863c7cc4c66a329aec7e433d2d1c52a9`, key
  `services-no-answer-RUN_ID`, restore prefix `services-no-answer-`), and
  saves the list of the run.
- `cargo test -p pod-services-watch --all-features`: 4 unit, 55 in
  `tests/watches` (5 new in `answer.rs`), each passed.
- `sh scripts/plant-each.sh services-no-answer-twice
  services-no-answer-class-dropped services-no-answer-heard-ignored`:
  3 caught. `services-forward-url-word-not-compared` and
  `services-tls-names-host-alone` made again: caught.
- Not run: `gh workflow run services.yml` (the session has no write to
  GitHub). The first scheduled run after the merge must show each
  Trojan node that times out as `FAILED (first no answer)`, a green run
  for that reason alone, and a cache `services-no-answer-RUN_ID`; the
  second must fail on a node that times out again.

# T-352: `live.yml` runs each week, and no step of `ci.yml` reaches a host of another party

**Source:** `docs/live-calls.md` (rows L2, L3, L5); call C150.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`live.yml` runs each day (call C24). Its steps reach the relay's edge
(TLS and MPTCP), ECR Public, the public DoH resolvers and Alpine's CDN.
Only the watches of `services.yml` must run each day; the code of each
client is proven on each push against a stand-in. A daily live run adds
a chance of a red run for a reason of the network, and proves no new
fact on most days:

- `pod-proxy`, MPTCP to the edge: the test asserts only the connection.
  The edge answered plain TCP (run 43172235777). The step measures one
  fact that does not change, each day.
- `pod-tls`, the handshake with the relay: the servers of
  `crates/pod-tls/tests/common` prove the provider on each push.
- `pod-guest`, the modloop of the newest Alpine 3.22: the watch
  `http-sha256` of `alpine-netboot` holds the pinned file each day.

No check stops a new step of `ci.yml` that reaches a host of another
party.

## Premise

- Read: `.github/workflows/live.yml` (the cron "53 1 * * *"; the
  mailboxes run on Thursdays), `crates/pod-proxy/tests/mptcp.rs`,
  `scripts/check-workflows.py`.
- Measured: the log of `live.yml` run 43172235777 (2026-11-12) says
  "Multipath TCP asked for; the server answered with plain TCP".
- Not measured: how often the steps of the relay's edge fail; each run
  read passed them.

## Approach

1. `live.yml`: the cron runs on Thursday only ("53 1 * * 4"). The step of
   the public mailboxes loses its test of the day. The step of MPTCP runs
   only by hand (an input `measure: mptcp`).
2. `scripts/check-workflows.py`: a step of `ci.yml`, `plants.yml` or
   `adoption.yml` that runs a test with `--ignored`, or that names a host
   that is not in an allowlist of the downloads (github.com, crates.io,
   static.rust-lang.org, the registries of `scripts/pull-image.sh`, the
   zig mirrors, pypi.org and files.pythonhosted.org), fails the check. A
   plant proves it.
3. Call C150 replaces the daily cadence of C24 for `live.yml`.

## Prove

```sh
python3 -I scripts/check-workflows.py
sh scripts/plant-each.sh ci-step-reaches-a-host
gh workflow run live.yml
```

## Done

2026-11-12. `live.yml`: the cron "53 1 * * 4" (Thursday); the step of
MPTCP runs by hand alone (the input `measure: mptcp`); its comments name
call C150. `scripts/check-workflows.py`: a workflow of each push
(`ci.yml`, `plants.yml`, `adoption.yml`) refuses a test with `--ignored`,
and a host in its text, or in a script of `scripts/` that it runs, that is
not a host of the downloads (`DOWNLOADS` and the mirrors of
`scripts/zig-mirrors.txt`). Today's workflows: 0 faults. Plant
`ci-step-reaches-a-host` (group `workflows`): caught.

# T-355: The downloads of each job come from a cache, and the tools from their release binaries

**Source:** `docs/live-calls.md` (rows L30 to L32); call C152.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Each job downloads the toolchain, the index and the crates of crates.io,
and on the zig jobs zig and the source of cargo-zigbuild, which it then
builds (`cargo install`): 8 jobs of `static`, 7 of `cross` and 3 of
`adoption` for each run. `fuzz.yml` builds cargo-fuzz too. Each download
is a chance of a red run for a fault of the network (`scripts/retry.sh`
exists for them), and each build of a tool costs minutes.

## Premise

- Read: `.github/workflows/ci.yml`, `.github/workflows/nightly.yml`,
  `.github/workflows/adoption.yml`, `scripts/fuzz.sh`
  (`CARGO_FUZZ_VERSION=0.13.2`), `scripts/fetch-zig.sh`.
- Read (2026-11-12): https://github.com/actions/cache/releases (v6.1.0,
  the tag at `55cc8345863c7cc4c66a329aec7e433d2d1c52a9`, MIT);
  https://github.com/rust-cross/cargo-zigbuild/releases/tag/v0.23.4 (the
  asset `cargo-zigbuild-x86_64-unknown-linux-musl.tar.xz`, SHA-256
  `9e3cf73485edbd45905c8aadbc0fdf869c7ddc3848f0c898229f2680db52e44b`);
  https://github.com/rust-fuzz/cargo-fuzz/releases (0.13.2 has
  `cargo-fuzz-0.13.2-x86_64-unknown-linux-musl.tar.gz` and no checksum
  file).
- Not measured: the time of a job with the cache; the size of the cache
  of the registry (the limit of a repository is 10 GB).

## Approach

Call C152.

1. Each job that runs cargo restores `~/.cargo/registry/index`,
   `~/.cargo/registry/cache` and `~/.cargo/git/db` with actions/cache at
   the pinned commit, keyed by the OS and the hash of `Cargo.lock`, with
   the prefix of the OS as the restore key. `target/` is not cached.
2. zig: the cache keyed by `ZIG_SHA256`; `scripts/fetch-zig.sh` runs on a
   miss only.
3. cargo-zigbuild: the release binary of `ZIGBUILD_VERSION`, checked by
   its SHA-256 (`ZIGBUILD_SHA256` beside the version, as `deny.yml` does
   for cargo-deny). cargo-fuzz: the same, with the SHA-256 measured at the
   first download and written in `scripts/fuzz.sh`.
4. `scripts/check-workflows.py`: each new `uses:` is pinned by a commit.

## Prove

```sh
python3 -I scripts/check-workflows.py
gh workflow run ci.yml
gh workflow run nightly.yml
```

The second run of `ci.yml` on the same `Cargo.lock` logs a hit of each
cache and no `cargo install`.

## Done

2026-11-12, commit `cd8a4a2`; calls C152 and C185. `scripts/ci/fetch-tool.sh`
takes one program of a release archive by its SHA-256;
`scripts/ci/zig-tools.sh` gives zig (from the cache, else
`scripts/fetch-zig.sh`) and cargo-zigbuild 0.23.4 (its release binary,
`ZIGBUILD_SHA256`); `scripts/fuzz.sh` takes cargo-fuzz 0.13.2 the same way
on Linux x86_64; `scripts/cloud-setup.sh` too. actions/cache 6.1.0 at
`55cc834` keeps the registry of each job (`ci.yml`, `nightly.yml`,
`adoption.yml`, `fuzz.yml`; keyed by the OS, the job and the lock files),
the archives of zig and cargo-zigbuild (keyed by both SHA-256 values) and
the cache of pip (keyed by `scripts/ci/wormhole-servers.txt`). The toolchain
stays a download (C185). The plant `ci-step-reaches-a-host` is made again.
Proof: `ci` run 43289686281 of `bb330bb` passed; its log reads a hit on
the primary key of the zig cache and of the registry cache, and the step
"zig and cargo-zigbuild" takes 3 to 4 s in each job of zig (a build of
cargo-zigbuild took minutes); `adoption` run 43287309397 passed with the
same step.

# T-371: `pod-services-watch`: the DNS watches, `stun-binding` and the TLS of the HTTP client give no class "no answer"

**Source:** the work of T-351 (call C155).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

Call C153 holds the first "no answer" of a watch on a scheduled run. The
way out gives the class `Finding::NoAnswer` for a dial (`Net::tcp`,
`Net::send`, `Net::streamed`, the WebSocket dial) and for the TLS
handshakes of `Net::tls` and `Net::tls_alpn`. Three paths give no class,
and a host that does not answer a runner there still fails the run:

- the DNS watches (`dns-srv`, `dns-addresses`, `doh-answer`): `pod-dns`
  gives a `pod_proxy::Missed` or words, and `src/dns.rs` makes a
  `Finding::failed` of the words;
- `stun-binding`: three tries over UDP with no answer is a failure;
- the TLS handshake inside `pod_proxy::Client` (the HTTP watches): a reset
  before the first byte of the server is a failure of another kind.

## Premise

- Read (2026-11-12): `crates/pod-services-watch/src/dns.rs` (each error
  of `Way` becomes `Finding::failed`); `crates/pod-dns/src/get.rs` (a
  dial's `Missed` keeps its cut, and so does a TLS handshake's, so the
  cut alone does not tell the dial from the handshake, nor a handshake
  cut before the first byte from one cut after it);
  `crates/pod-services-watch/src/stun.rs`.
- Measured: no red run of `services.yml` read holds such a failure of
  these kinds (`docs/live-calls.md`, rows L19 and L20).
- Not measured: whether Quad9's DoH answers a runner of the other cloud.

## Approach

1. `pod-dns`: `Missed` tells where the connection ended (the dial, or the
   handshake before or after the first byte of the server), as a field
   that `get.rs` sets where it makes the failure.
2. `src/dns.rs`: a `Missed` of the dial, or of a handshake before the
   first byte, is `Finding::NoAnswer`; a lookup of more than one resolver
   is "no answer" only when each one gave none.
3. `stun-binding`: three tries with no datagram back is
   `Finding::NoAnswer`; an answer of another kind stays a failure.
4. `pod-proxy`: the client keeps the first byte of a handshake in the
   failure (a stream that notes it, as `src/heard.rs` of
   `pod-services-watch` does), so that `Net::send` classes it.

## Prove

```sh
cargo test -p pod-dns --all-features
cargo test -p pod-services-watch --all-features
sh scripts/plant-each.sh --group services
```

A test of each path: a resolver, a STUN server and an HTTPS server on the
loopback that close before a byte give `NoAnswer`; one that sends a byte
first gives `Failed`.

# T-488: The nightly at `613058c` fails to compile on Windows: `reverse_plain.rs` of `pod-relay` binds a Unix socket with no `cfg(unix)`

**Source:** `nightly.yml` run 43195242737 at `613058c` (jobs 131104397812, `test (windows-2025)`; 131104397800, `test (windows-11-arm)`).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Both Windows jobs of the nightly stop at the build of the tests:

```text
error[E0433]: cannot find `UnixListener` in `net`
   --> crates\pod-relay\tests\reverse_plain.rs:224:32
error: could not compile `pod-relay` (test "reverse_plain") due to 1 previous error
```

tokio has `UnixListener` only under `cfg(unix)`. The red build hides
each other result of the Windows jobs. T-325 (the same run) does not
name these jobs.

## Premise

- Read (2026-11-13): the logs of jobs 131104397812 and 131104397800
  through the read-only mirror; the same error in each.
- Read: `crates/pod-relay/tests/reverse_plain.rs`. The test
  `a_session_to_a_closed_port_is_refused_with_the_reason` binds
  `tokio::net::UnixListener` for the `unix:` target and then checks a
  closed TCP port. The file has no `cfg(unix)` gate; it came with T-026.
- Not measured: the other tests of the Windows jobs after this build.

## Approach

Gate the `unix:` half of the test with `#[cfg(unix)]`, and keep the half
of the closed TCP port on each platform (two tests, or one test with a
gated block). Then dispatch `nightly.yml` and read the Windows jobs; a
new failure there is a new entry.

## Prove

```sh
cargo test -p pod-relay --all-features --test reverse_plain
```

and a dispatch of `nightly.yml` whose Windows jobs build the tests.

## Correction

2026-11-13: the nightly at `d23a368` (run 43372791771) builds
`reverse_plain.rs` on Windows; the build then stops at the next fault:
`crates/pod-link/tests/common/mod.rs` names `pod_link::unix` with no
`cfg(unix)`, and seven test targets of `pod-link` include it. A red build
hides each fault after the first, so the fix checks the whole workspace
at once: `scripts/agent/check-windows.sh` (`cargo check --tests` for
x86_64-pc-windows-gnu, zig as the C compiler). It found that fault and
nine warnings of items that only Unix tests use (in `pod-link`,
`pod-broker`, `pod-proxy`, `pod-relay` and `pod-tls`); each is gated now,
and the script gives 0 faults. The next nightly proves the Windows jobs.

## Done

2026-11-13, commits `d23a368`, `6924dd1` and `a627ab0`. The Unix half
of `reverse_plain.rs`, the unix helper of the tests of `pod-link` and
nine items that only Unix tests use are gated with `cfg(unix)`;
`scripts/agent/check-windows.sh` checks the tests of the workspace for
Windows here and gives 0 faults. The nightly at `a627ab0` (run
43382143089) builds the tests on both Windows jobs; the first failures
of the tests are T-507.

# T-507: The tests of `pod-services-watch` fail on Windows: a reset loses the bytes of a stand-in, and a runner with no `SystemRoot` has no Winsock

**Source:** `nightly.yml` run 43382143089 at `a627ab0` (job 131742137667, `test (windows-2025)`).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Three tests of `crates/pod-services-watch/tests/watches/answer.rs` fail
on Windows. (1) and (2): `a_handshake_cut_after_a_byte_of_the_server_is_an_answer`
and `a_handshake_with_another_protocol_is_an_answer` get `os error
10053` (`WSAECONNABORTED`): the stand-in writes its bytes and closes
with the client's hello unread, so Windows sends a reset, and the client
loses the bytes before it reads them. (3)
`a_second_scheduled_run_with_no_answer_fails` gets `os error 10106`
(`WSAEPROVIDERFAILEDINIT`): the runner starts with `env_clear()`, and
with no `SystemRoot` Winsock does not start. The step `Test` of the
nightly stops at the first red test binary, so the results of the
binaries after it are not known.

## Premise

- Read (2026-11-13): the log of job 131742137667 through the GitHub
  tools; `answer.rs`, `crates/pod-testkit/src/stand.rs` (`raw_over`).
- Not measured: the tests after `pod-services-watch` on Windows.

## Approach

The two stand-ins read the client's first TLS record whole before they
answer; the runner keeps `SystemRoot` on Windows. The step `Test` of the
nightly takes `--no-fail-fast`. Then dispatch the nightly: each new
failure of a test on Windows is a new entry.

## Prove

A dispatch of `nightly.yml` whose Windows jobs pass the tests of
`pod-services-watch`.

## Done

2026-11-13, commits `17737c3` and the commit of this section. The nightly
at `923309a` (run 43406798368, with `--no-fail-fast`) passes the tests of
`pod-services-watch` on Windows. It shows one more failure there, on both
jobs: `pod-wg`'s `crypto::tests::stamps_only_go_forward` built a stamp of
999_999_999 ns from a `SystemTime`, and the clock of Windows counts in
steps of 100 ns, so the carry case did not happen. The test makes that
stamp from its bytes now. The nightly at `d8c8ae6` (run 43417105533)
passes both Windows jobs.

# T-532: The nightly at `d8c8ae6` is red on riscv64: the bounds of the tests of `pod-warp` are not scaled

**Source:** `nightly.yml` run 43417105533 at `d8c8ae6` (job 131857666801, the cross test of riscv64 under qemu-user).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Under qemu-user for riscv64, `a_session_with_each_controller_carries_a_large_echo` (`pod-warp/tests/stack.rs`, "the echo in the limit") and `a_flow_through_an_l4_door_on_the_loopback` (`pod-warp/tests/l4.rs`, "the end of the flow") went past their bounds of 20 s and 10 s. Each other target passed.

## Premise

- Read: the job log. Both failures are `Elapsed`; no assert of a value failed.
- Read: the tests of `pod-warp` use a fixed `LIMIT`, not `pod_testkit::host::scaled`, the rule of T-325 for a bound that guards a hang.

## Approach

`limit()` gives `scaled` of the old bound in `tests/l4.rs`, `net.rs`, `proxy.rs`, `stack.rs` and `wg.rs`: five times the bound under an emulator, the same bound on a kernel. `live_session.rs` runs live only, not under an emulator.

## Prove

```sh
cargo test -p pod-warp --all-features
```

The next nightly proves riscv64.

## Done

2026-11-13. `limit()` with `scaled` in the five test files of `pod-warp`. The next nightly proves riscv64.

# T-533: `scripts/agent/check-macos.sh`: a local check of the build for macOS, as `check-windows.sh` does for Windows

**Source:** `ci.yml` run 43454211290 at `b98b432` (the static probes of macOS: `libc::SOCK_CLOEXEC` in the icmp carrier of `pod-link`).
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The local checks build Linux and Windows only. A Unix path that uses an item of Linux alone (`libc::SOCK_CLOEXEC`, a field of a struct) builds on Linux and fails on macOS. CI finds it after the push: the release commit of `v0.40.0` failed the static probes of macOS so.

## Premise

- Measured: `cargo check -p pod-link --all-features --lib --tests --target x86_64-apple-darwin` with zig as the C compiler (`zig cc -target x86_64-macos`) runs here; ring builds with it.
- Measured: `openssl-sys` (`pod-gsr`) does not build so; the probe of macOS needs it.

## Approach

Write `scripts/agent/check-macos.sh` from `check-windows.sh`: the target `x86_64-apple-darwin`, a zig wrapper that drops `--target`, `-arch` and `-mmacosx-version-min`, and `cargo check --tests` of the workspace without the crates whose C does not build so (each one named in the script with the reason). Remove `target/x86_64-apple-darwin` after. Name it in `docs/maintenance.md` beside `check-windows.sh`, and in the merge procedure.

## Prove

```sh
sh scripts/agent/check-macos.sh
```

and a planted `libc::SOCK_CLOEXEC` in a Unix path of `pod-link` fails it.

## Done

2026-11-13. `scripts/agent/check-macos.sh`: `cargo check --tests` of the workspace for `x86_64-apple-darwin`, with `zig cc -target x86_64-macos` and without `pod-gsr` and `static-probe`; 0 faults at `d531d20`. A planted `libc::SOCK_CLOEXEC` in the Unix path of the icmp carrier fails it with E0425. `docs/maintenance.md` and the row `scripts/agent/` of `docs/design.md` name it. No plant in `scripts/plants/`: the runners of `plants.yml` have no zig and no target of macOS.

# T-535: The nightly at `72632b2` is red on riscv64 and armv7: the bounds of the tests of `pod-link` are not scaled under an emulator

**Source:** `nightly.yml` run 43451625236 at `72632b2` (the cross tests of riscv64 and armv7 under qemu-user).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Under qemu-user, tests of `pod-link` go past their bounds:

- riscv64: `eight_mib_cross_at_five_percent_loss_and_one_percent_reorder_with_nodelay` (`tests/udp_loss.rs`, "the transfer in time"), `the_bytes_before_a_drop_reach_the_peer` (`tests/quic.rs`, "the bytes and the end in time"), `a_link_over_a_chunked_stream_carries_streams_across_a_lost_answer` and `a_link_over_sse_carries_streams_across_a_lost_answer` (`tests/poll.rs`, "the echo in time").
- armv7: `a_query_of_a_stranger_changes_nothing` (`tests/dns.rs`): the dial fails with "the listener at l.test:53 closed before it took this end". The listener of the test has a `handshake_timeout` of 500 ms.

The macOS jobs of the same run fail to build `pod-link` (`libc::SOCK_CLOEXEC`); `3d6bbf0` fixes that (T-497, T-533).

## Premise

- Read: the logs of the jobs 131974971067 (riscv64) and 131974970870 (armv7). Each failure on riscv64 is `Elapsed`; no assert of a value failed.
- Read: `crates/pod-link/tests/common/mod.rs`: `LIMIT` is a fixed 30 s, not `pod_testkit::host::scaled`, the rule of T-325 for a bound that guards a hang. T-532 fixed the same class in `pod-warp`.
- Not measured: the time of the TLS handshake of the dns carrier under qemu-user for armv7. The 500 ms bound is the likely cause, not a proven one.

## Approach

1. `limit()` in `tests/common/mod.rs` gives `scaled(LIMIT)`; each test of `pod-link` takes it.
2. A `handshake_timeout` of a test that does not test that bound takes `scaled` too (`tests/dns.rs`).
3. The gates of E2-1 in `tests/udp_loss.rs` measure a release build: under an emulator, scale their bounds, or skip them by name with `pod_testkit::host::emulated`.

## Prove

```sh
cargo test -p pod-link --all-features
```

The next nightly proves riscv64 and armv7.

## Done

2026-11-13. `limit()` gives `pod_testkit::host::scaled` of the bound in each test file of `pod-link` that has one (`tests/common/mod.rs` and the files with their own `LIMIT`). The listener of `a_query_of_a_stranger_changes_nothing` takes `scaled(500 ms)`, and the transfer bound of `tests/udp_loss.rs` takes `scaled(120 s)`. The gates of E2-1 run in a release build alone (ignored in a debug build), so the cross jobs do not run them. The next nightly proves riscv64 and armv7.

# T-536: `pod-oci`: the test of the distribution registry with a bearer token fails at random: the registry refuses the connection

**Source:** `ci.yml` run 43459943301 at `3d6bbf0` (job `test`, step "pod-oci against the distribution registry").
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`an_index_of_two_platforms_resolves_through_a_bearer_token` (`crates/pod-oci/tests/distribution.rs`) panicked at `tests/common/distribution/push.rs`: "the registry accepts: Connection refused". The four other tests of the file passed in the same run, and the same step passed at the commits before.

## Premise

- Read: the log of job 132003860678; `tests/common/distribution/server.rs` (`Registry::start`, `wait`) and `mod.rs` (`free_port`).
- `free_port` binds port 0, reads the port and closes the socket; the registry binds the port later. The five tests run in parallel, and the token server of a test binds port 0 too. `wait` takes any listener on the port as the registry.
- Not measured: the output of the registry of the failed test (the step does not print it).

## Approach

1. `wait` checks that the child is alive (`try_wait`) and reads the line of the registry that names its address, not only a connect to the port.
2. When the registry fails to bind, start it again on a new port, at most three times, and print `said()` in the message.
3. Print `said()` when a request of `Pusher` fails to connect.

## Prove

```sh
cargo test -p pod-oci --test distribution
```

with the registry of `distribution` on the path, ten times with no failure.

## Done

2026-11-13. T-534 holds items 1 and 2 (`listens`: the line of the registry and a child that runs; a new port, at most three times). The Prove ran ten times with distribution 3.1.2: 10 passed. Item 3 is not needed: after `listens`, a refused connect means the registry ended, and the message of the registry is in `Registry::said`.

# T-537: `services.yml` at `4c2d17c` is red: the tox node `node-3091c6be` gives no TCP relay

**Source:** `services.yml` run 43402100735 at `4c2d17c` (the scheduled run of 2026-11-13).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The daily watch found one fact moved, and the run is red:

```text
MOVED tox-tcp-relay http-json: services/tox-tcp-relay.toml endpoint node-3091c6be is port 443; the service gives tcp_ports []
MOVED tox-tcp-relay http-json: services/tox-tcp-relay.toml endpoint node-3091c6be is status_tcp true; the service gives status_tcp false
```

The other 175 watches hold, and no watch had a first "no answer" (T-351).

## Premise

- Read: the log of job 131807203413 of that run.
- Read: `crates/pod-services/services/tox-tcp-relay.toml`: the endpoint `node-3091c6be` (205.185.115.131, port 443) and its fact `public-key-node-3091c6be`, read on 2026-11-12.
- Not measured: whether the node offers TCP again on a later day (a node of the list can stop for a time).

## Approach

Read `https://nodes.tox.chat/json` again. When the node still gives no TCP port, remove the endpoint and its fact, or put in its place another node with 443 in `tcp_ports` and `status_tcp` true (the rule of T-244 for the choice of the nodes). Write the source with the date of the read.

## Prove

```sh
cargo test -p pod-services
cargo run -q -p pod-services-watch -- --service tox-tcp-relay
```

## Done

2026-11-13. The list of 2026-11-13 gives the node at 205.185.115.131 no TCP port and no UDP: it is down. The four other endpoints are the four items with 443 in `tcp_ports` and `status_tcp` true. `tox-tcp-relay.toml` drops `node-3091c6be` and its key; the sources of the other four have the read of 2026-11-13. `pod-services-watch --service tox-tcp-relay`: holds, 4 of 28 items, 0 of them not in the file.

# T-538: The rule of attribution of a comment on GitHub: the documents of podcrates and the practice of its sessions differ

**Source:** a finding of the housekeeping of 2026-11-13 (the comments on the issues of podcrates).
**Category:** docs
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`AGENTS.md` (section 3), `docs/decisions.md` (the ruling "Git" of
2026-11-05) and `docs/maintenance.md` ("Tools") say that no comment has an
agent attribution line. Each comment of a session of podcrates on GitHub
ends with the line "Generated by Claude Code" of the harness. The
`AGENTS.md` of PodUtils/podrunner records a later word of the owner
(2026-11-11): a comment on GitHub can end with that line; a commit
cannot. The record of podcrates does not have that word.

## Premise

- Read: `AGENTS.md`, `docs/decisions.md`, `docs/maintenance.md` of
  podcrates; the `AGENTS.md` of PodUtils/podrunner at its commit
  `1696466` ("a GitHub comment can end with the Generated-by line, a
  commit cannot (the owner)").
- Read: the comments of podcrates on #83, #88, #106 and #133: each ends
  with the line.
- Not read: the words of the owner themselves (they are in the session of
  podrunner, not on GitHub).

## Approach

Write the ruling in `docs/decisions.md`, and make `AGENTS.md` and
`docs/maintenance.md` agree with it.

## Prove

```sh
cargo todo check
```

## Done

2026-11-25, the commit of this entry (no code). The owner answered Q16 yes:
the rule of PodUtils/podrunner holds here. `docs/decisions.md` has the
ruling "Comment footer"; `AGENTS.md`, section 3, and `docs/maintenance.md`,
"Tools", state that a comment on GitHub may end with the "Generated by"
line of the harness and that a commit, a pull request title or body, and a
file have no attribution line. `cargo todo check`: 0 faults.

# T-534: `ci.yml` at `3d6bbf0` is red: the registry of `pod-oci`'s test took a port that a parallel test held

**Source:** `ci.yml` run 43459943301 at `3d6bbf0` (job 132003860678, step "pod-oci against the distribution registry").
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`an_index_of_two_platforms_resolves_through_a_bearer_token` (`pod-oci/tests/distribution.rs`) failed: "the registry accepts: Connection refused". The start of the registry took a free port, and its wait ended at the first connect. A parallel test can take that port before the registry binds it. The registry then ends, the wait connects to the other server, and the push later finds no server.

## Premise

- Read: `tests/common/distribution/server.rs`: `free_port` binds port 0 and lets it go; `wait` connects in a loop.
- Measured: distribution 3.1.2 writes "listening on 127.0.0.1:PORT" when it binds.

## Approach

The wait reads the log of the registry for "listening on 127.0.0.1:PORT" while the child runs. When the child ends first, the start takes a new port, at most three times.

## Prove

```sh
sh scripts/ci/registry-tests.sh
```

## Done

2026-11-13. `listens` in `tests/common/distribution/server.rs`; `start` takes a new port when the registry ends. `scripts/ci/registry-tests.sh` with the pinned registry: 5 passed.

# T-555: `adoption.yml` at `7122cc7` is red for podssh: its test pins five tox relays, and T-537 left four

**Source:** `adoption.yml` run 43476670647 at `7122cc7` (job `adoption (podssh)`); the same at `3ace9ed` (run 43480013909).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The trial of podssh runs `cargo test -p podssh-cli --features warp --lib`. Its test `tox::tests::the_listed_relays_read_with_their_keys` asks for at least five relays in the service `tox-tcp-relay`. T-537 removed the node at 205.185.115.131, which is down, so the catalog lists four. podssh's main has the same assertion, so podssh's own tests fail when it takes the tag that holds T-537.

## Premise

- Read: the log of job 132062164377; podssh's crates/podssh-cli/src/tox.rs at the commit of the trial (`286e98d3`) and at its main.
- The catalog is right: the node list of 2026-11-13 gives four nodes with 443 and TCP up.

## Approach

the patch file of the pod-warp trial of podssh (removed after its take) takes a hunk that asks for at least four relays. The notes and the hand-off of `v0.41.0` tell podssh to change its test in the same way.

## Prove

The run of `adoption.yml` at the next head passes for podssh.

## Done

2026-11-14. The hunk is in the patch file of the pod-warp trial of podssh (removed after its take); `docs/releases/v0.41.0.md` names the change under "Breaking". The adoption run at the next head proves it.

# T-563: `adoption.yml` at `b0533d0` is red for podssh: `Route::One` of `pod-relay` breaks a match of its role

**Source:** `adoption.yml` run 43548582479 at `b0533d0` (job `adoption (podssh)`).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

T-559 adds the variant `One` to `pod_relay::http_road::Route`, and `http_road::route` gives it for `/v1/http/one/`. podssh's role matches `route()` with no wildcard (crates/podssh-relay/src/serve/http_road/mod.rs), so its build fails: E0004, `Some(Route::One)` not covered. podssh's main has the same match; its own one form serves the path before `route()`.

## Premise

- Read: the log of job 132305529047; podssh's crates/podssh-relay/src/serve/http_road/mod.rs at the commit of the trial (`286e98d3`) and at its main.

## Approach

the patch file of the pod-warp trial of podssh (removed after its take) takes a hunk: `None | Some(Route::One)` answer 404, as the trial's commit has no one form. The hunk has podssh's format (rustfmt with its `rustfmt.toml`). The notes and the hand-off of `v0.42.0` name the change under "Breaking": podssh adds an arm for `Route::One`.

## Prove

The run of `adoption.yml` at the next head passes for podssh.

## Done

2026-11-14. The hunk is in the patch file of the pod-warp trial of podssh (removed after its take); `docs/releases/v0.42.0.md` names it. The two lines that it adds move a citation of podssh's record (its TODO/relay.md cites that file at line 142 at `286e98d3`; the arm moves it to 144): a second hunk of the patch moves it, as `cargo todo remap` does (`adoption.yml` run 43550476602). The adoption run at the next head proves it.

# T-571: `adoption.yml` at `e830136` is red for podnet: the field `preshared` of `pod_wg::Keys`

**Source:** `adoption.yml` run 43555358813 at `e830136` (job `adoption (podnet)`).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

T-561 adds the field `preshared` to `pod_wg::Keys`. podnet builds `Keys` with a struct literal in src/networks/wg.rs, in src/warp/wg.rs (the file of its trial) and in the test src/wg_quick_tests.rs, so its build fails: E0063, missing field `preshared`.

## Premise

- Read: the log of the job; podnet's src/networks/wg.rs and src/warp/wg.rs at the commit of the trial (`9c1fc4b`), with the trial's patch applied.

## Approach

the patch file of the pod-warp trial of podnet (removed after its take) sets `preshared: None` in each literal, which keeps podnet's behaviour (no preshared key). The run file remaps the changed files of podnet, so each citation of podnet's record follows the added line. The notes of `v0.43.0` name the field under "Breaking".

## Prove

The run of `adoption.yml` at the next head passes for podnet.

## Done

2026-11-14. The hunks of the three literals are in the patch file of the pod-warp trial of podnet (removed after its take), and the run file of the pod-warp trial of podnet (removed after its take) remaps src/networks/wg.rs and src/wg_quick_tests.rs. The run at `5db4d56` (43558133970) built podnet and failed on the test literal; a search of each Rust file of podnet at `9c1fc4b` finds no other. The adoption run at the next head proves it.

# T-607: the nightly run at `f6479c7` is red on `windows-11-arm`: the ARQ of a test of `pod-link` through a resolver gives up in 7 s

**Source:** the nightly run 43578379242 at `f6479c7` (job `test (windows-11-arm)`).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`a_query_with_no_edns_gets_an_answer_of_512_bytes_or_less` of `crates/pod-link/tests/dns_resolver.rs` panicked at line 146 at `f6479c7` with `Timeout { seq: 109, retries: 8, waited: 6.87s }`. The ARQ of the test has `rto_ceiling` 1 s and the default 8 retries: a lost frame gets about 7 s, and a slow runner took longer to answer it. The test checks the size of the answers and the transfer, not the timer of the ARQ.

## Premise

- Read: the log of the job; `crates/pod-link/tests/dns_resolver.rs` (`link`); each `rto_ceiling` and `retries` of `crates/pod-link/tests` (`common/dns.rs`, `common/icmp.rs`: `fast_arq`, used by the tests of a silent peer, which check the timer).

## Approach

The ARQ of `link` takes `MAX_RETRIES` (16) and a ceiling of 2 s: a lost frame gets about 27 s, within the 60 s bound of a transfer. `fast_arq` stays: its tests check that a silent peer ends the link at the ARQ timeout.

## Prove

```sh
cargo test -p pod-link --all-features --test dns_resolver
```

## Done

2026-11-14, commit 7873f38. The ARQ of `link` of
`crates/pod-link/tests/dns_resolver.rs` takes `MAX_RETRIES` and a ceiling
of 2 s (call C459). The other ARQ settings of the tests of `pod-link` are
`fast_arq` (`tests/common/dns.rs`, `tests/common/icmp.rs`), whose tests
check the ARQ timeout of a silent peer: they stay. `cargo test -p pod-link
--all-features` passed; `--test dns_resolver` passed 10 runs in a loop.
No plant: the change gives a test more time and changes no behaviour of
the crate. The nightly run at the next head proves it on
`windows-11-arm`.

# T-608: `upstream.yml` is red: the sources of `pod-warp`, `pod-netstack` and `pod-gsr` changed

**Source:** `upstream.yml` run 43591429134 (job `sources`).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`scripts/check-sources.py` reports changes: `pod-warp` 30 of podnet at `e046560` and 5 of podssh at `562751d`; `pod-netstack` 1 of podnet at `e046560`; `pod-gsr` 1 of hackerschoice/gsocket at `5950647`.

## Premise

- Read: `scripts/check-sources.py` (the line `taken`); the commits of podnet, podssh and gsocket after each pin (local clones); podnet's take of v0.37.0 (`f6abdc3`) and its T-328 (`1649d8f`); podssh's take of v0.37.0 (`812c61c`); gsocket's `dd62a5a`.

## Approach

A take of a consumer is a `taken` line of its block, with the paths that the take changed when the block holds other files. A change of a source that is a fix is ported in a commit of its own; a change that is not moves the pin, with the reason.

## Prove

```sh
python3 -I scripts/check-sources.py pod-warp pod-netstack pod-gsr
```

## Done

2026-11-14, commit eaf2762 (calls C460, C461). No change is a fix, so no
port:

- `pod-warp`, podnet: the 30 changes are podnet's take of v0.37.0 at
  `f6abdc3` (the files of src/warp/ removed, or glue over pod-warp) and
  its T-328 at `1649d8f` (crates/podnet-netns/src/rules.rs reads
  `pod_warp::rules::matcher`). The block takes them with two `taken`
  lines by path; crates/podnet-core/src/services.rs stays compared with
  the default branch. No file of the block changed between the pin and
  the parent of a take. podssh: the 5 files are removed by its take of
  v0.37.0 at `812c61c`; the block takes it.
- `pod-netstack`: the change of src/warp/ip.rs is the same take of
  podnet (`f6abdc3`); the block takes it.
- `pod-gsr`: gsocket `dd62a5a` (lib/gsocket-util.c) makes `bin2hex` of a
  NULL source write no byte; the crate's hex of a byte slice has no NULL.
  The pin moves to `dd62a5a` with the blob of the file.

`python3 -I scripts/check-sources.py --clone ...` with local clones of
podnet, podssh and gsocket: `pod-warp` (31 files and 5 files),
`pod-netstack` (8, 1 and 1 files) and `pod-gsr` (4 files) report 0
changes. Through the mirror, `pod-gsr` reports 0 changes; the mirror
answered 403 to the many reads of the other two.
`pod-actions-store` and `pod-actions-results` do not report 0: podrunner
changed their sources after the pin `872b43f` (`de6850e`, `afa619d` and
`9dbefd1`); that is a port of its own.

# T-614: CI: a job that runs as root the tests that start a worker of uid 1000

**Source:** T-605 (a finding of its work).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The proofs of T-581 and T-605 run only when the tests run as root, which can start a worker of uid 1000 (the set-id bits of a file, the `S_ISGID` that the kernel drops from a directory). The GitHub runner is not root, so CI skips these assertions.

## Premise

- Read: the reports of T-581 and T-605; `.github/workflows/ci.yml`; the tests that print `SKIP:` when they are not root.

## Approach

A job of `ci.yml` (or `nightly.yml`) runs those tests of `pod-extract` and `pod-rootfs` with `sudo -E` (the runner has passwordless sudo), so that the worker of uid 1000 runs. The job fails on a `SKIP:` line of those tests.

## Prove

```sh
python3 scripts/check-workflows.py
```

## Done

2026-11-14, commit db08402. `scripts/ci/root-uid1000-tests.sh`, a step of
the job `test` of `ci.yml`, builds the library test binaries of
`pod-extract` and `pod-rootfs` as the user and runs as root (`sudo -n`)
`drive::setid::set_id_bits_survive_the_write`, the two tests of
`drive::dirmodes` with a worker and
`closed::a_closed_etc_is_completed_and_keeps_its_mode`. A skip line
(`skipping`, `SKIP:`) fails it, and each test must report one pass
(C513). The script passed here as root. Plant
`extract-t614-root-test-skips` (the proof skips as root too), caught by
hand: "set_id_bits_survive_the_write skipped as root".
`check-workflows.py`: 0 faults. The next CI run proves the step on a
runner.

# T-621: `pod-warp`: the test `a_close_by_the_caller_fails_the_flows_of_the_session` fails at times with a refused connection to the edge stand-in

**Source:** the full check of the merge at `f3fd493` (2026-11-14), on a host where two agents built at the same time.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`cargo test -p pod-warp --test net` failed once at `crates/pod-warp/tests/net.rs:302`: `connect()` gave `TCP to the MASQUE front door 192.0.2.1:443 through the moved dial of the test: Connection refused (os error 111)`. The test passed 8 runs of 8 alone after it. The moved dial carries the door to the stand-in edge of `world()`, so the edge was not yet listening, or another test on the host took its port, when the dial came.

## Premise

- Read: `crates/pod-warp/tests/net.rs` (`world`, `dead`, and the moved dial: `crates/pod-warp/tests/net.rs:431`), `crates/pod-warp/tests/common/edge.rs` (the listener of the stand-in edge, its port, and its loop of accepts).

## Approach

Find why the stand-in refused: a listener that is bound after `world()` returns, a port that the edge picks before it binds, or an accept loop that ends after one session. Make the stand-in bind before `world()` returns and keep its listener for the life of the test. A loop of the test under load (for example 50 runs beside a build) proves it.

## Prove

```sh
cargo test -p pod-warp --all-features --test net
```

## Correction

2026-11-15: `nightly.yml` run 43699451813 at `98017c3`: on macOS a connection to the port of a socket that is bound with no listen is not refused; it waits for the limit of the dial. `a_failure_of_both_legs_names_both_causes` of `tests/leg.rs` takes 15.7 s on both macOS jobs, and `tests/net.rs` takes 31 to 40 s there (2.1 s here). T-680 has the fix for macOS.

## Done

2026-11-14, commit d463022. The cause was not a late bind: `dead()` freed
the port of the IPv4 door at once. Another test's edge took that port, so
the first dial reached an edge whose key is not the pinned key; the client
read the record again and dialed the IPv4 door again, and that edge had
ended by then: `Connection refused`, with no word of the IPv6 door. A
test of the binary with that dial gave the same `Failure` word for word
(not kept). `common::dead()` now binds a socket with no listen and holds
it until the test binary ends (`net.rs`, `leg.rs`, `register.rs`). Each
accept loop of the stand-ins goes on after a failed accept
(`common::accept`: the edge, its echo server, and the TLS stand-ins of
`proxy.rs` and `live_session.rs`), so that a listener stays for the life
of the test. Call C520.

The binary of `--test net` passed 50 runs of 50 beside `cargo clippy` of
`pod-guest` and `pod-hostprobe`, and 50 of 50 again with each run beside
`cargo clippy -p pod-warp`. `cargo test -p pod-warp --all-features`
passed. No plant: the change is a fix of the tests and not of a
behaviour.

# T-645: `secrets.yml` is red on each push: three made-up URLs of `pod-broker` read as unknown

**Source:** the run of `secrets.yml` 43673806380 at `cca002b` (a red run that the record did not know).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The step "TruffleHog over the history" of `secrets.yml` fails on each push: "secrets-report: 56 findings, 3 verified or unknown". The three are URI findings with the state unknown in `crates/pod-broker/src/words.rs` at commit `7cbcfffa` (T-609): the doc comment of `without_userinfo` and two of its tests. Each URL has a made-up user and password at a reserved name (`proxy.example`, `dns.example`). `.github/secrets-allow.txt` has no line for them.

## Premise

- Read: the log of the job of the run; `scripts/secrets-report.py` (a finding fails the run when its state is verified or unknown and no line of `.github/secrets-allow.txt` allows it); `crates/pod-broker/src/words.rs` at `7cbcfffa`.
- Not measured: the first red run of this cause. Each run of `secrets.yml` that the mirror lists is red.

## Approach

A line in `.github/secrets-allow.txt` for each of the three findings, with the reason. The next push runs `secrets.yml`.

## Prove

```sh
python3 scripts/secrets-report.py --allow .github/secrets-allow.txt found.jsonl
```

The run of `secrets.yml` on the push of the fix is green.

## Done

2026-11-15, commit `a34fa71`. Three lines in `.github/secrets-allow.txt` allow the URI findings of `crates/pod-broker/src/words.rs` at `7cbcfffa` (lines 47, 114, 118). `secrets-report.py` with the allowlist gave "3 findings, 0 verified or unknown" on the three findings. The run of `secrets.yml` 43683783577 at `a634d3a` (by a dispatch, #168) passed.

# T-646: `adoption.yml`: the trial of `pod-egress` in podssh fails, as podssh's record cites the files that leave podssh

**Source:** the run of `adoption.yml` 43673650741 at `141849e` (a red run that the record did not know); T-035, part 1.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The job "adoption (podssh)" fails at the first step of adoption/podssh/pod-egress.run: `podssh-todo remap Cargo.lock` reports 6 problems. Five citations of podssh's record name files that the patch removes from podssh: `.github/workflows/forwarder-live.yml` (four) and `PodUtils/podssh:scripts/plants/t439-via-no-credential.plant` (one). One citation of `PodUtils/podssh:crates/podssh-cli/src/doctor/forwarder.rs` moves by one line, as the patch changes that file. The trial must pass before `v0.51.0`, which carries the patch to podssh.

## Premise

- Read: the log of the job; adoption/podssh/pod-egress.patch and `.run`; podssh at `2ffb7cd7` with the patch applied.
- Measured: the same 6 problems in a scratch copy of podssh at `2ffb7cd7` with the patch.

## Approach

The patch changes the five citations to the bare name of the file and its new place in PodUtils/podcrates (the checker of podssh reads a bare file name as no path), and moves the citation of `forwarder.rs` with `podssh-todo remap`. The patch is made again with `git diff --cached HEAD --abbrev=8`, as before.

## Prove

```sh
sh scripts/adoption.sh podssh pod-egress
```

## Done

2026-11-15, the commit of the fix. adoption/podssh/pod-egress.patch changes the five citations to the bare name of the file and its new place in PodUtils/podcrates (`forwarder-live.yml`, `egress-via-no-credential.plant`), and moves the citation of `forwarder.rs` to 28-45 with `podssh-todo remap`. The patch is made again with `git diff --cached HEAD --abbrev=8`; the old patch made the same way gave the same bytes. `sh scripts/adoption.sh podssh pod-egress` passed each step of the `.run` here: the record (743 entries), `check-repo.py`, clippy and the tests of `podssh-ws`, `podssh-cli` and `podssh-tor`, rustfmt, the toolchains and the 15 test targets. The run of `adoption.yml` on the push proves it in CI.

# T-668: `pod-oci`: the token of the manifest for the parallel blob fetches of a pull (PodUtils/podvm#395)

**Source:** PodUtils/podvm#395 (COORD-129 of podvm; PodUtils/podvm@T-1850).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm timed the phases of a pull through the HTTPS proxy of its cloud host: the blob phase of `busybox:1.37.0-musl` (2 blobs) took 1190 ms, as long as the manifest phase (1223 ms). podvm's estimate (not measured alone): `Client::blob` takes `&mut self`, so each worker of `fetch_parallel` builds its own `pod_oci::registry::Client`, whose token cache is empty, and each blob starts with a 401 and a token request. The ask: a way for the workers of one pull to use the token of the manifest request, for example `Client::tokens(&self)` and `Client::with_tokens(self, map)` with the key `<endpoint>|<scope>`.

## Premise

- Read: PodUtils/podvm#395; `crates/pod-oci/src/registry.rs` (`Client`, its `tokens`), `crates/pod-oci/src/registry/http.rs` (the answer to a `Bearer` challenge), `crates/pod-oci/tests/distribution.rs`.
- Not measured: the time that podvm saves; podvm measures it again (its experiment 443).

## Approach

The first form of the ask: `Client::tokens` gives a copy of the cache, and `Client::with_tokens` adds a map to it. A token that the registry refuses is asked for again, as one that expired, so a stale map costs one request. A unit test of the round trip, and a step of the bearer test against the CNCF registry: a second client with the tokens of the first fetches a blob with no new token request.

## Prove

```sh
cargo test -p pod-oci --all-features
```

## Done

2026-11-15, the commit of the change. `Client::tokens` and `Client::with_tokens`; the test `the_tokens_of_a_client_go_to_another` and the step of `an_index_of_two_platforms_resolves_through_a_bearer_token` (the token server counts one request after the fetch of a worker). `cargo test -p pod-oci --all-features` passed (95 unit tests); the test against the registry runs in `ci.yml`, where the registry binary is.

# T-677: `plants.yml` passes its limit of 60 minutes: the plants run in shards

**Source:** the run of `plants.yml` 43685586038 at `482ba53` (#169), cancelled at its limit (a red run that the record did not know).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The one job of `plants.yml` runs each plant in turn. With 702 plants it passes its `timeout-minutes: 60`: the run 43685586038 was cancelled at 60 minutes in the step "Each plant is caught", and so was 43673650746 at `141849e`. Each other run of the list was cancelled by a newer one. No run of `plants.yml` passed for the tags `v0.49.0` and `v0.50.0`. The release block of #169 stops at it.

## Premise

- Read: the runs and the jobs of `plants.yml` (GitHub's list of runs); `.github/workflows/plants.yml`; `scripts/plant-each.sh` (it takes a list of ids).
- Not measured: the time of one shard; the run on the push proves it.

## Approach

A matrix of six shards. `scripts/plant-shard.py SHARDS SHARD` gives the ids of a shard: each group whole in one shard (its plants build the same crates), from the largest group down to the shard with the fewest plants. Each shard has its own limit of 60 minutes.

## Prove

```sh
for k in 0 1 2 3 4 5; do python3 -I scripts/plant-shard.py 6 $k; done | wc -w
python3 scripts/check-workflows.py
```

The run of `plants.yml` on the commit passes each shard.

## Done

2026-11-15, commit `98017c3`, and the fixes that its first run found in the next commit. `scripts/plant-shard.py` and the matrix of six shards in `plants.yml`. The run 43690607111 at `98017c3` ended each shard in 17 to 30 minutes (the limit is 60). Its findings: the plants `services-t552-forward-before-session` and `services-t552-shell-not-command` named a test module that moved (`forward_order`), and ran no test; the plants `extract-t581-kept-mode-not-recorded` and `extract-t605-kept-dir-mode-not-recorded` ran a test that skips as a user, and now run `scripts/ci/root-uid1000-tests.sh`; the four are caught here as root. Three other plants miss: T-678. The table of `scripts/` in `docs/design.md` names `plant-shard.py` (`check-design-paths.py`, the red step of `ci` 43690600539).

# T-678: three plants of `pod-extract` no longer catch: a second guard holds their check

**Source:** the run of `plants.yml` 43690607111 at `98017c3` (the first run of each shard, T-677).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The first run of each plant since the full set stopped (T-677) missed three plants of `pod-extract`, as root too:

- `extract-t597-pass-only-widens` (T-597): the patch makes the permission pass between layers set only the directories that it widens; `drive::umask::the_modes_of_the_image_stay_under_a_umask_of_027` still passes. The pass after the last layer (`modes::DirModes::set`, T-598) sets the mode of each directory again.
- `extract-t598-existing-directory-not-opened` (T-598): the patch removes the `fchmod` of a directory that exists in `apply.rs`; `drive::dirmodes::a_second_extraction_over_a_closed_tree_passes` (as root, through a worker of uid 1000) still passes.
- `extract-t598-whiteout-parent-not-opened` (T-598): the patch removes the `open_for_write` of the parent of a whiteout in `remove.rs`; the same test still passes.

A plant that defeats one guard of two proves nothing of the check.

## Premise

- Read: the log of shard 4 of the run; the three patches; `crates/pod-extract/src/apply.rs` (`repermission`, the `fchmod` of an existing directory), `crates/pod-extract/src/drive/umask.rs`, `crates/pod-extract/src/drive/dirmodes.rs`.
- Measured: each of the three plants missed here as root, with `sh scripts/ci/root-uid1000-tests.sh`.
- Not measured: which second guard holds each check.

## Approach

For each plant: find the second guard (apply the plant, then remove each candidate in turn until the test fails), then either make the plant defeat both (one patch, one defect: the behaviour that the entry fixed) or give the test a case that only the first guard holds. Run each with `plant-each.sh` as root.

## Prove

```sh
sh scripts/plant-each.sh extract-t597-pass-only-widens extract-t598-existing-directory-not-opened extract-t598-whiteout-parent-not-opened
```

## Done

2026-11-15, commit `f453b82e`. The second guard of each plant: for `extract-t597-pass-only-widens`, the pass after the last layer (`modes::DirModes::set`) sets the mode of each directory again; for the two T-598 plants, the walk before the first layer (`modes::open_tree`, T-606) adds the owner bits to each directory of the earlier tree. Each was found with the plant applied and the candidate removed, as root through the worker of uid 1000. The umask test now also checks the tree between two layers (`run_open`), which only the permission pass of the layer sets: the T-597 plant is caught there, as it is. The `fchmod` of an existing directory and the `open_for_write` of the parent of a whiteout are redundant in `crate::extract` (call C646); they stay as the guard of a caller of the public steps, and the two T-598 plants also remove the walk. `plant-each.sh` catches the three plants as root, and the eight other plants of `drive::umask` and `drive::dirmodes`; `plant-each.sh --apply` shows 0 stale.

# T-679: The nightly at `98017c3` is red on Windows: a test of `pod-actions-store` reads a removed variable by the wrong case

**Source:** `nightly.yml` run 43699451813 at `98017c3` (jobs `test (windows-11-arm)` 132767154797 and `test (windows-2025)` 132767155063).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`store::tests::the_git_command_takes_the_proxy_of_the_grant_and_https_only` (T-613) panicked at `crates\pod-actions-store\src\store\tests.rs:320:19` on both Windows jobs: "no entry found for key". The line reads `env["HTTPS_PROXY"]` from the map of `Command::get_envs`.

## Premise

- Read: the logs of both jobs; `crates/pod-actions-store/src/git.rs` (`PROXY_VARS` removes `http_proxy`, `https_proxy`, `HTTP_PROXY`, `HTTPS_PROXY` and the others in that order); the environment of `std::process::Command`: on Windows one key holds each name in any case, and a second change of the same name keeps the case of the first.
- Measured: the test is new in this run (commit `0457efc` is after `f6479c7`, the run before).
- Not measured: the test on Windows; this host builds it for `x86_64-pc-windows-gnu` and does not run it.

## Approach

The code is correct: Windows removes each spelling. The test reads each key in upper case on Windows.

## Prove

```sh
cargo test -p pod-actions-store --all-features
sh scripts/agent/check-windows.sh
```

The next nightly proves the two Windows jobs.

## Done

2026-11-15, commit `15e770ac`. The test reads each key of `Command::get_envs` in upper case on Windows; the code of `Git::command` stays. `cargo test -p pod-actions-store --all-features`: 25 passed. `sh scripts/agent/check-windows.sh`: 0 faults. No test fails here without the fix: Linux keeps each spelling. The next nightly proves the two Windows jobs.

# T-680: The nightly at `98017c3` is red on macOS: a port that a socket holds with no listen does not refuse there

**Source:** `nightly.yml` run 43699451813 at `98017c3` (jobs `test (macos-15)` 132767155119 and `test (macos-15-intel)` 132767154999).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`a_failure_of_both_legs_names_both_causes` of `crates/pod-warp/tests/leg.rs` (T-336) failed on both macOS jobs: "the relay waited for its delay: 15.708s" (macos-15) and "15.642s" (macos-15-intel), against a bound of 5 s. The direct dial goes to `common::dead()`. T-621 (call C520) made `dead()` a socket that is bound with no listen and held, in place of a port that is freed.

## Premise

- Read: the logs of both jobs; `crates/pod-warp/tests/common/mod.rs` (`dead`); the record of T-621 and the macOS note of an earlier entry (`TODO/transport.md`, "On macOS the refused port is free").
- Measured from the logs: `tests/net.rs` (which uses `dead()` too) passes on macOS in 39.5 s (macos-15) and 31.3 s (macos-15-intel), with gaps of about 7 s between its tests; here it passes in 2.1 s. The same leg test passes on Windows (4 s), riscv64 and ppc64le. Thus macOS gives no refusal to a connection to such a port, and the dial waits for its limit.
- Measured: the failure is new in this run (`d463022`, T-621, is after `f6479c7`).
- Not measured: the test on macOS; this host checks the build alone.

## Approach

On macOS, `dead()` gives the port of a listener that is bound and dropped: macOS picks each free port at random, so another test takes it seldom. The other hosts keep the held socket of C520.

## Prove

```sh
cargo test -p pod-warp --all-features
sh scripts/agent/check-macos.sh
```

The next nightly proves the two macOS jobs.

## Done

2026-11-15, commit `15e770ac`; call C656. `common::dead()` gives a freed port on macOS and the held socket elsewhere. `cargo test -p pod-warp --all-features`: 209 passed (`tests/net.rs` in 2.1 s). `sh scripts/agent/check-macos.sh`: 0 faults. No test fails here without the fix: Linux refuses the held port. The next nightly proves the two macOS jobs.

# T-681: The nightly at `98017c3` is red on windows-2025: a test of `pod-link` reads the answer of a POST before the rest of its body in the link

**Source:** `nightly.yml` run 43699451813 at `98017c3` (job `test (windows-2025)` 132767155063).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`a_body_up_goes_into_the_link_by_parts_and_a_cut_keeps_its_part` of `crates/pod-link/tests/poll_lanes.rs` (T-525) panicked on windows-2025 at the read of the answer: "the answer in time: Elapsed(())", after 30 s. The test sends the POST again with the whole body (128 KiB), reads the answer, and only then reads the rest (64 KiB) at the far end of the link.

## Premise

- Read: the log of the job; `crates/pod-link/src/poll/answer.rs` (`up`: each part goes into the pipe of the session, and the answer 202 comes after the last part).
- The listener answers after the whole body is in the link. When the pipe, the pump and the far end hold less than the rest, the write of the last part waits for a read of the far end, and the test reads it only after the answer: a deadlock of the test. The room on Linux holds the rest; the room on Windows does not.
- Measured: the test is new in this run (`c3b3403` is after `f6479c7`).
- Not measured: the room of each part of the link on Windows.

## Approach

The test reads the answer and the rest at the far end at the same time (`tokio::join!`). The assertions stay.

## Prove

```sh
cargo test -p pod-link --all-features --test poll_lanes
```

The next nightly proves windows-2025.

## Correction

2026-11-16: `nightly.yml` run 43817142905 at `1739b5f`: the test fails again on windows-2025 at the read of the answer. The cause is a write of TLS with no flush: the last records of the POST stay in the client. T-763 has the measurement and the fix; the `tokio::join!` stays.

## Done

2026-11-15, commit `15e770ac`. The test reads the answer and the rest at the far end with `tokio::join!`; the assertions stay. `cargo test -p pod-link --all-features`: 219 passed, `--test poll_lanes` 9. No test fails here without the fix: the link on Linux holds the rest. The next nightly proves windows-2025.

# T-682: The nightly at `98017c3` is red on riscv64 and ppc64le: the upper bound of the split form of `pod-relay` over HTTP/2 is not scaled under an emulator

**Source:** `nightly.yml` run 43699451813 at `98017c3` (jobs `cross (riscv64gc-unknown-linux-musl, riscv64)` 132767155083 and `cross (powerpc64le-unknown-linux-musl, ppc64le)` 132767155158).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`with_no_mark_on_the_stream_the_client_takes_the_split_form_within_the_bound` of `crates/pod-relay/tests/http_road_one_h2.rs` (T-560) failed under qemu-user: "took the split form after 4.821s" (riscv64) and "after 4.06s" (ppc64le), against a bound of 4 s.

## Premise

- Read: the logs of both jobs; the test; T-532 and T-535 (the bounds of tests under an emulator: `pod_testkit::host::scaled`, five times under qemu-user, never for a timer that the test checks).
- The bound has two parts: the wait for the mark (`MARK_WAIT`, 2 s, a timer of the client that the test checks) and the TLS and HTTP/2 work of a debug build (2 s).
- Measured: the test is new in this run (`bfeacab` is after `f6479c7`).

## Approach

The lower bound stays 2 s. The upper bound is 2 s and `scaled(2 s)`: 4 s on a kernel, 12 s under an emulator. On a kernel the bound proves as before that the client takes the split form at the end of the wait for the mark; under an emulator it proves that the client does not wait for the end of the body or a hang.

## Prove

```sh
cargo test -p pod-relay --all-features --test http_road_one_h2
```

The next nightly proves riscv64 and ppc64le.

## Done

2026-11-15, commit `15e770ac`. The upper bound is 2 s and `pod_testkit::host::scaled(2 s)`; the lower bound stays 2 s. `cargo test -p pod-relay --all-features`: 430 passed. The next nightly proves riscv64 and ppc64le.

# T-683: The nightly at `98017c3` is red on ppc64le: the kernel test of `pod-term` gives the numbers of `asm-generic` to a powerpc kernel

**Source:** `nightly.yml` run 43699451813 at `98017c3` (job `cross (powerpc64le-unknown-linux-musl, ppc64le)` 132767155158).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`tty_gives_the_bytes_of_a_kernel_pty_for_each_case` of `crates/pod-term/tests/termios_kernel.rs` (T-540) failed on ppc64le: "67 of 53 cases differ". The reads of the kernel's slave give many reads of 0, and the echo of `a` in the case "no ICANON, an erase" is `A`.

## Premise

- Read: the log of the job; the test (`Pty::set` copies `c_iflag`, `c_oflag`, `c_cflag`, `c_lflag` and `c_cc` of `Termios` into `libc::termios`); `crates/pod-term/src/termios/flags.rs` (the numbers of `include/uapi/asm-generic/termbits.h`); the termios constants of `libc` 0.2.191 for powerpc.
- powerpc gives other numbers to the flags and to the indexes of `c_cc` (for example `ICANON` is 0x100, `OLCUC` is 0o4, `VMIN` is 5). The generic `ONLCR` (0o4) is `OLCUC` on powerpc: thus the echo `A`. `Termios` keeps the generic numbers by design: a child of an SSH channel sends them.
- Measured: the test is new in this run (`f9f7339` is after `f6479c7`). The tests of pod-term build for `powerpc64le-unknown-linux-musl` here (`cargo check`). No qemu here: the run of the fix waits for the nightly.

## Approach

The test gives the kernel the numbers of its target: a table of each field (the generic mask and value, and the value of `libc`) and of each index of `c_cc`. A bit with no row fails the test. A test of the table: each flag of `Termios` has a value of the target, and no two indexes of `c_cc` are one.

## Prove

```sh
cargo test -p pod-term --all-features --test termios_kernel
cargo check -p pod-term --tests --all-features --target powerpc64le-unknown-linux-musl
```

The next nightly proves ppc64le.

## Done

2026-11-15, commit `15e770ac`; call C657. `Pty::set` gives the kernel each field and each index of `c_cc` in the numbers of `libc` for the target; a bit with no row fails. New test `each_flag_of_termios_has_a_value_of_this_target`. `cargo test -p pod-term --all-features`: 233 passed (`--test termios_kernel` 2, in 2.3 s). `cargo check -p pod-term --tests --all-features --target powerpc64le-unknown-linux-musl`: clean. No qemu here: the next nightly proves ppc64le.

# T-684: `services.yml` at `98017c3`: the Trojan node `node-trojan-149-28-130-108` ends the TLS handshake

**Source:** `services.yml` run 43699230156 at `98017c3` (job `watch` 132766442485).
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The scheduled run failed: "FAILED node-trojan-149-28-130-108 proxy-banner: TLS for searchcreativejobsandshowcaseyourartistictalents.com at 149.28.130.108:443: tls handshake eof". The node held on 2026-11-11 and 2026-11-12 (T-174) and in the scheduled run of 2026-11-14 (43578297319, green).

## Premise

- Read: the log of the job; crates/pod-services/services/node-trojan-149-28-130-108.toml; T-174 (the node `node-trojan-70-34-207-14` left after one failed day); `docs/maintenance.md`, "A red run of `services.yml`".
- The TCP connection opened; the node closed it in the TLS handshake. This is not a failure with no answer (call C153).
- Not measured: the node from here. The egress of this session is a proxy that resolves the name itself, so a TLS handshake to the address cannot be made. A dispatch of `services.yml` with the input `service` failed: "Actions has been disabled for this user".

## Approach

Dispatch `services.yml` with `service = node-trojan-149-28-130-108` (or ask for it by the issue `[gh action] requested`), and read the next scheduled run. When the failure stays, remove the node as T-174 removed `node-trojan-70-34-207-14`: its file, its row count in `crates/pod-services/README.md`, and the list of ids that podssh gets (PodUtils/podssh@T-574).

## Prove

```sh
cargo run -q -p pod-services-watch -- --service node-trojan-149-28-130-108
cargo test -p pod-services --all-features
```

## Done

2026-11-15, the commit of the removal. The rerun of `services.yml` with `service=node-trojan-149-28-130-108` (run 43715593746, #175) failed again: "TLS for searchcreativejobsandshowcaseyourartistictalents.com at 149.28.130.108:443: tls handshake eof", as on the scheduled run 43699230156. The node left as T-174 removed `node-trojan-70-34-207-14`: its file crates/pod-services/services/node-trojan-149-28-130-108.toml; the count of the rows `node-*` in `crates/pod-services/README.md` (8 to 7). `cargo test -p pod-services --all-features` and `cargo test -p pod-services-watch --all-features` pass. The hand-off of the next tag tells podssh that the id leaves its list (PodUtils/podssh@T-574).

# T-685: `services.yml` at `98017c3`: both RDAP servers answer 403 for the `.xyz` names to the runner

**Source:** `services.yml` run 43699230156 at `98017c3` (job `watch` 132766442485).
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Three `rdap` watches failed: `gosuda-portal` (`gosunuts.xyz`), `openbare-xyz` (`openbare.xyz`) and `opentunnel` (`opentunnel.xyz`): "https://rdap.centralnic.com/xyz/domain/NAME answered HTTP 403; https://rdap.org/domain/NAME answered HTTP 403". The other `rdap` watches of the run held. The scheduled run of 2026-11-14 (43578297319) was green.

## Premise

- Read: the log of the job; `crates/pod-services-watch/src/rdap.rs` (the server of IANA's bootstrap, then `rdap.org`, which redirects to the same server; the user agent is `pod-services-watch/VERSION`).
- Measured here (2026-11-15): `https://rdap.centralnic.com/xyz/domain/openbare.xyz` answered 200 and `https://rdap.org/domain/openbare.xyz` answered 302, also with the user agent of the watch. Thus the registry refused the address of the runner (a limit or a block of the cloud range), not the request.
- Not measured: a second run from a runner. A dispatch of `services.yml` failed here: "Actions has been disabled for this user".

## Approach

Dispatch `services.yml` with `kind = rdap` (or ask for it by the issue `[gh action] requested`), and read the next scheduled run. When the 403 stays on each run: make an answer 403 of each server for a name a `skipped` line with the reason (the registry refuses the runner), in the class of call C153, with a test; or read the record of `.xyz` from a second source. A failure that is not 403 stays a failure.

## Prove

```sh
cargo run -q -p pod-services-watch -- --kind rdap
cargo test -p pod-services-watch --all-features
```

## Done

2026-11-15, no change of code. The rerun of `services.yml` with `kind=rdap` (run 43715625889, #175) passed: the RDAP servers answered the records of `gosunuts.xyz`, `openbare.xyz` and `opentunnel.xyz`. The 403 of the scheduled run 43699230156 was a refusal of the address of that runner, which a later run does not meet; the watch stays as it is. A second 403 on a scheduled run reopens this entry with a second source of RDAP.

# T-689: the plant `enter-userns-proc-no-remount` misses where the host's `/proc` has `nosuid`, `nodev` and `noexec` already

**Source:** the run of `plants.yml` 43716332294 at `3ee1988` (#177), shard 4.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The plant `enter-userns-proc-no-remount` (T-672) leaves out the remount of the bind of the host's `/proc` that adds `nosuid`, `nodev` and `noexec` (step 29). On a runner of GitHub, `scripts/ci/userns-tests.sh` passed with the plant applied: "MISSED enter-userns-proc-no-remount (T-672): exit 0, and the output has no match of: left: Ok\(9\)". The host's `/proc` there has the three flags already, and a bind keeps them, so the test reads them with no remount. Here the plant is caught. The check of the test depends on the host.

## Premise

- Read: the log of shard 4 of the run; `scripts/plants/enter-userns-proc-no-remount.plant`; `crates/pod-enter/src/ns_proc_bind.rs`; the test of T-672 in `crates/pod-enter/tests/userns.rs`.
- Not measured: the flags of `/proc` on the runner (an inference from the result).

## Approach

Make the check independent of the host: the test reads the mount flags that the remount itself set (for example the per-mount flags of the bind in `/proc/self/mountinfo` against those of the host's proc, or a host proc that the test mounts with no flags in a mount namespace of its own before the run), or the plant attacks the remount in a way that a host with the flags also shows (the remount refused, which removes the bind: the test sees no `/proc`). Run the plant here and on a runner.

## Prove

```sh
sh scripts/plant-each.sh enter-userns-proc-no-remount
```

## Done

2026-11-15, commit fc85198 (call C671). The test of the run as a caller
with no capabilities (`a_caller_with_no_capabilities_enters_the_namespace_rung`
of `crates/pod-enter/tests/userns.rs`) starts its binary again through the
new `pod_testkit::nobody::again_over_a_bare_proc`: as root and as another
user, the child is pid 1 of its own user, mount and PID namespaces, over a
fresh proc with no `nosuid`, `nodev` or `noexec`; the user namespace maps
the uid and the gid to themselves, so the exec clears each capability.
The test first asserts that its proc has none of the three flags, so a
host cannot hide the check again. The cause of the miss is confirmed
here: in a mount namespace whose `/proc` is remounted
`nosuid,nodev,noexec`, `plant-each.sh enter-userns-proc-no-remount` at
`299b798` gives "MISSED ... exit 0"; at fc85198 it gives "caught (exit
1)", on the host proc and on the flagged proc. `sh
scripts/ci/userns-tests.sh` passes as root; the binary of
`tests/userns.rs` as uid 65534 (the path of a user that is not root, as
on a runner) passes 3 of 3 on both procs. `cargo test -p pod-enter
--all-features`: 220 passed. The run on a runner is the next run of
`plants.yml` (shard of the group `enter`).

# T-736: the plant `enter-userns-dev-no-remount` misses where the host's `/dev` has `nosuid` and `noexec` already

**Source:** `plants.yml` run 43771492486 at `0d6421c` (shard 2 of 6): "MISSED enter-userns-dev-no-remount (T-688): exit 0".
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The test `devices_of_the_host` of `crates/pod-enter/tests/userns.rs` checks that the bind of `/dev/urandom` in the payload is `nosuid` and `noexec` (exit 8 of its script). A bind keeps the flags of its source mount. Where the `/dev` of the host has `nosuid` and `noexec` already, the check passes without the remount of T-688, so the plant that drops the remount is not caught. The plant was caught at `7ef7aab` (`plants.yml` 43730541043). T-689 had the same defect for `/proc`, and its fix ran the check over a fresh `proc`. A device node cannot be mounted fresh by a user with no root, and a user namespace locks the flags of the host's mounts.

## Premise

- Not read: the mount options of `/dev` on the runner at each run (the job does not print them).

## Approach

Print the options of the host's `/dev` in the step of `scripts/ci/userns-tests.sh`. Where the script has root (it uses `sudo` already), run the test of the devices again as uid 65534 from a root parent in a private mount namespace where `/dev` is remounted with no `nosuid` and no `noexec`, so the check of the flags sees the work of the remount alone (as `nobody::again_over_a_bare_proc` does for `/proc`). Where the host's `/dev` holds the flags and no root is there, the test says that the check is not seen here, and the plant runs only where it is seen.

## Prove

```sh
sh scripts/ci/userns-tests.sh
sh scripts/plant-each.sh enter-userns-dev-no-remount
```

## Done

2026-11-16, commit ee2f4159 (call C718). The cause is confirmed here: in a mount namespace whose `/dev` is remounted `nosuid,noexec`, `plant-each.sh enter-userns-dev-no-remount` at `e4e0374f` gives "MISSED ... exit 0", as shard 2 of run 43771492486. The runner image of that shard was `ubuntu-24.04` 20261111.370.1; the shard that caught the plant at `7ef7aab` (run 43730541043, shard 1) ran on 20261111.127.1. The logs do not show the options of `/dev` (an inference: the newer image mounts `/dev` with `noexec` too). The fix: `pod_testkit::nobody::again_over_a_bare_dev` starts the test binary again as uid 65534 from a root parent in a private mount namespace whose `/dev` is remounted (`MS_REMOUNT | MS_BIND`, with `rdonly` and `nodev` kept) with no `nosuid` and no `noexec`; `nobody::mount_options` reads the options of a mount. As root, `a_caller_with_no_capabilities_gets_the_devices_of_the_host` of `crates/pod-enter/tests/userns.rs` runs through it and asserts that its `/dev` has neither flag; as another user over a `/dev` with one of the flags, it writes `not seen here: ...` to its standard error and passes. `scripts/ci/userns-tests.sh` prints the options of the host's `/dev` and, as a user that is not root where `sudo -n` works (a GitHub runner), runs that test again with root; a skip line or a `not seen here` line in that run fails the script. Proof here (root): at ee2f4159 the plant gives "caught (exit 1)" with `left: Ok(8)`, over the host's `/dev` (`rw,relatime`) and over a `/dev` remounted `nosuid,noexec`. The path of a runner, with the planted binary over a `/dev` remounted `nosuid,noexec`: as uid 65534 the test writes `not seen here` and passes; as root it fails with `left: Ok(8)`. On a runner the first run is as the runner's user, and the second run with `sudo -n` catches the plant. `sh scripts/ci/userns-tests.sh` passes as root.

# T-761: The nightly at `1739b5f` is red on each cross target: the lab test of `pod-lab` expects a seccomp lab to run where its filter cannot hold

**Source:** `nightly.yml` run 43817142905 at `1739b5f` (jobs `cross` of i686 133131677560, armv7 133131677398, arm 133131677473, aarch64 133131677451, loongarch64 133131677416 and powerpc64le 133131677401).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The test binary `lab` of `crates/pod-lab/tests/lab.rs` stopped at the first case of the host classes (T-714), in `cases::ran`:

- i686 and powerpc64le: "listen-denied: the lab listen-denied does not hold: listen-refused: Refused(Verdict { ... Seen { what: "the hold", state: Fails, errno: None, detail: "on this target a socket call can go through socketcall(2), which the filter does not see" } ... })".
- armv7, arm, aarch64 and loongarch64 (qemu-user): the same, with the detail "seccomp(SET_MODE_FILTER): ENOSYS (38)".

The binary has no libtest: the cases after the first panic did not run.

## Premise

- Read: the logs of the six jobs; `crates/pod-lab/src/hold.rs` (`cannot`: a lab refuses a seccomp filter of `socket`, `listen` or `getsockname` where the target has `socketcall(2)`; `seccomp`: the error of the kernel call is the reason of the part); the job `cross` of `.github/workflows/nightly.yml` (each test binary runs on the runner, under qemu-user where the target is not x86).
- The lab answers as the crate defines it: it refuses the run, and names the hold that it cannot set. The cases of `crates/pod-lab/tests/lab/hosts.rs`, `crates/pod-lab/tests/lab/net.rs` and `crates/pod-lab/tests/lab/way_out.rs` expect each lab to run.
- qemu-user does not give the call `seccomp(2)`: `ENOSYS`.
- Measured here (x86_64 host, root): the binary for i686-unknown-linux-musl, natively, failed in the same case before the fix. With the case of `listen-denied` refused, it failed next in `proxy-only` (`net.rs`) and in `proxy-only` with a way out (`way_out.rs`), with the same socketcall detail.
- Not measured: a run under qemu-user (no QEMU on this host).

## Approach

`crates/pod-lab/tests/lab/filter.rs`, `refused_here`, for each case of the three files: on a target with `socketcall(2)`, a lab that filters a socket call must refuse with the reason of socketcall, and the case checks that and ends; a lab that does not refuse there fails the case. On a host where each part that does not hold failed at `seccomp(SET_MODE_FILTER): ENOSYS`, the case writes a skip line. The main target is not changed: a skip line fails `scripts/ci/userns-tests.sh`, and x86_64 has no `socketcall` path in the lab.

## Prove

```sh
cargo test -p pod-lab --all-features --test lab
cargo zigbuild -p pod-lab --all-features --test lab --target i686-unknown-linux-musl
```

Then run the binary for i686 from `crates/pod-lab`. The next nightly proves the targets under qemu-user.

## Done

2026-11-16, commit `6f6bb0a`. `crates/pod-lab/tests/lab/filter.rs` (`refused_here`) ends each case of `hosts.rs`, `net.rs` and `way_out.rs` (a new start of the binary exits with its own code) where the lab cannot hold its filter: a target with `socketcall(2)` must refuse, a host whose `seccomp(2)` gives `ENOSYS` gets a skip line. `cargo test -p pod-lab --all-features`: passed (x86_64, as root; uid 65534 cannot reach the scratch target here). The binary for i686-unknown-linux-musl, natively as root: it failed at `listen-denied` before the fix; after it, each case passes, with `listen-denied`, `udp-denied`, `raw-denied` and `proxy-only` (and `proxy-only` with a way out) "refused where the kernel has socketcall(2)". A planted `SOCKETCALL = false` in `crates/pod-lab/src/hold.rs` makes that binary fail: "listen-denied: no refusal where the kernel has socketcall(2)". No plant in `scripts/plants/`: the runners of `plants.yml` are x86_64, where the path is not taken. The next nightly proves the targets under qemu-user.

# T-762: The nightly at `1739b5f` is red under qemu-user: the test of the rows of `pod-hostprobe` expects no value of a mount flag that the kernel did not fill

**Source:** `nightly.yml` run 43817142905 at `1739b5f` (jobs `cross` of armv7 133131677398, arm 133131677473, aarch64 133131677451, loongarch64 133131677416 and powerpc64le 133131677401).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The binary `host_rows` of `crates/pod-hostprobe/tests/host_rows.rs` failed on each target under qemu-user:

```text
host_rows: creat($HOME/.pod-hostprobe)        OK
host_rows:     noexec unknown
assertion `left == right` failed: Outcome { verdict: Ok, errno: None, reason: "noexec unknown" }
  left: Some("unknown")
 right: None
```

## Premise

- Read: `crates/pod-hostprobe/src/probes/files.rs` (`flag`: `1`, `0`, or `unknown` where `statfs(2)` gives no `ST_VALID`); `crates/pod-hostprobe/src/sys/statfs.rs` (`Statfs::flag` gives `None` with no `ST_VALID`); `crates/pod-hostprobe/tests/host_rows/rows.rs`.
- The crate is correct: qemu-user gives no `ST_VALID`, and the row says `unknown`. The test maps `None` to no value. The row `statfs(/etc/ssl)` has the same flaw in its check of `rdonly`; the run stopped before it.
- On i686 (no emulator) the row gives `noexec 0`, and the test passes.
- Not measured: a run under qemu-user.

## Approach

The test maps the flag as the crate does: `flag_text` gives `unknown` for `None`. The checks of `noexec` of `HOME` and of `rdonly` of `/etc/ssl` use it.

## Prove

```sh
cargo test -p pod-hostprobe --all-features --test host_rows
```

The next nightly proves the targets under qemu-user.

## Done

2026-11-16, commit `6f6bb0a`. `flag_text` of `crates/pod-hostprobe/tests/host_rows/rows.rs` gives `unknown` for a flag with no `ST_VALID`, as the crate does; the checks of `noexec` of `HOME` and `rdonly` of `/etc/ssl` use it. `cargo test -p pod-hostprobe --all-features`: passed. No test fails here without the fix, and no plant: the path needs a kernel with no `ST_VALID` (qemu-user). The next nightly proves the targets under qemu-user.

# T-763: The nightly at `1739b5f` is red on windows-2025: a test of `pod-link` writes a POST on TLS and reads the answer with no flush

**Source:** `nightly.yml` run 43817142905 at `1739b5f` (job `test (windows-2025)` 133131677537).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`a_body_up_goes_into_the_link_by_parts_and_a_cut_keeps_its_part` of `crates/pod-link/tests/poll_lanes.rs` failed on windows-2025 again after the fix of T-681: "the answer in time: Elapsed(())", after 30 s, at the read of the answer of the second POST.

## Premise

- Read: the log; `tokio-rustls` 0.26.6, `Stream::poll_write`: it gives the count of the bytes that rustls took when the socket cannot take more, and the records of TLS stay in rustls until the next write or a flush; `poll_read` writes no record. The test writes the POST again (128 KiB) with `write_all` and reads the answer with no flush. Where the socket of the client takes less than the body at once (the small send buffer of Windows), the last records do not go, and the listener waits for the rest of the body.
- Measured here: a client of TLS through a pipe of 4 KiB to its socket (`connect_narrow` of `crates/pod-link/tests/common/poll.rs`) gives the same failure at the same place, after 30 s. With a flush after the write, the test passes 20 times of 20.
- The fix of T-681 (`tokio::join!` of the answer and the rest) was not the cause; it stays.

## Approach

The test flushes after the write of the POST, and its second POST goes through `connect_narrow`, so that each host shows the small send buffer of Windows. `ask_on` flushes after its write too.

## Prove

```sh
cargo test -p pod-link --all-features --test poll_lanes
sh scripts/plant-each.sh link-poll-tls-write-unflushed
```

The next nightly proves windows-2025.

## Done

2026-11-16, commits `6f6bb0a` and `a4b7c73`. The test flushes after the write of the POST again; its second POST goes through `connect_narrow` (a pipe of 4 KiB to the socket); `ask_on` flushes. Before the fix, with `connect_narrow`, the test fails here after 30 s: "the answer in time: Elapsed(())", as on windows-2025; after it, 20 runs of 20 pass. `cargo test -p pod-link --all-features`: 225 passed. `sh scripts/plant-each.sh link-poll-tls-write-unflushed`: caught (exit 101). The next nightly proves windows-2025.

# T-764: The nightly at `1739b5f` is red on windows-2025: the lower bound of a silence of `pod-link`'s split test does not allow the tick of the timer of Windows

**Source:** `nightly.yml` run 43817142905 at `1739b5f` (job `test (windows-2025)` 133131677537).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`a_silent_up_half_ends_the_session_with_up_carrier_lost_on_each_side` of `crates/pod-link/tests/split.rs` failed on windows-2025: "a silence is a loss after lost_after alone: 337.5207ms", against a lower bound of `lost_after - beat` (400 ms - 50 ms).

## Premise

- Read: the log; `crates/pod-link/src/split/run.rs` (each sender writes a beat after a sleep of `beat`; each reader takes a silence of `lost_after` from the last frame as the loss).
- The silence starts at the last frame before the cut. The test took one beat as the most time from that frame to the cut. 400 ms - 337.5 ms = 62.5 ms, which is four ticks of the timer of Windows (15.625 ms): a sleep of 50 ms there takes 62.5 ms.
- Not measured: the test on Windows; this host has a timer of 1 ms.

## Approach

The bound is `lost_after - 2 * beat` (300 ms), with the reason in a comment. It still sees a loss that comes before `lost_after`, as a plant that halves `lost_after` shows.

## Prove

```sh
cargo test -p pod-link --all-features --test split
sh scripts/plant-each.sh link-split-silence-early
```

The next nightly proves windows-2025.

## Done

2026-11-16, commits `6f6bb0a` and `3301197`. The lower bound is `lost_after - 2 * beat`, with the tick of the timer of Windows in its comment. `cargo test -p pod-link --all-features --test split`: 6 passed. `sh scripts/plant-each.sh link-split-silence-early`: caught (exit 101). No test fails here without the fix: the timer of this host has 1 ms. The next nightly proves windows-2025.

# T-765: The nightly at `1739b5f` is red on macos-15-intel: a dial of `pod-proxy` to a freed port gets a reset, not a refusal

**Source:** `nightly.yml` run 43817142905 at `1739b5f` (job `test (macos-15-intel)` 133131677450).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`a_failed_dial_keeps_the_kind_of_its_last_error` of `crates/pod-proxy/tests/egress.rs` failed on macos-15-intel: "assertion `left == right` failed; left: Some(ConnectionReset); right: Some(ConnectionRefused)".

## Premise

- Read: the log; `crates/pod-proxy/tests/closed/mod.rs` (`port`: on macOS, the port of a listener that is bound and dropped, as T-067 made it; macOS drops a SYN to a port that a socket holds with no listen); `common::dead()` of `crates/pod-warp/tests/common/mod.rs` (T-680, call C656) and `crates/pod-dns/src/tests/cuts.rs` do the same on macOS.
- A port with no socket gives a refusal. A reset of a connect needs a socket that took the connection: a listener of a parallel test of the same binary that got the freed port and closed with the connection in its queue. The helpers say that this race is seldom; this run shows it.
- Not measured: the test on macOS; this host checks the build alone.

## Approach

On macOS the closed port of the three helpers is `127.0.0.1:1`: a bind to port 0 gives a port of the ephemeral range alone, so no listener of a test can take port 1, and nothing listens there. The other hosts keep the socket that is bound with no listen (call C742).

## Prove

```sh
cargo test -p pod-proxy --all-features --test egress --test dial --test fetch --test get --test dialer
cargo test -p pod-dns --lib cuts
sh scripts/agent/check-macos.sh
```

The next nightly proves macOS.

## Done

2026-11-16, commit `6f6bb0a` (call C742). On macOS `closed::port` of `pod-proxy`, `common::dead()` of `pod-warp` and the refused port of `cuts` of `pod-dns` are `127.0.0.1:1`. `cargo test --all-features`: `pod-proxy` 210 passed, `pod-dns` 77, `pod-warp` 209. `sh scripts/agent/check-macos.sh`: 0 faults. No test fails here without the fix, and no plant: the change is in the path of macOS alone. The next nightly proves macOS.

# T-766: The nightly at `1739b5f` is red on riscv64: two time limits of tests that the emulation of QEMU outruns

**Source:** nightly run 43817142905, job 133131677430 (`cross (riscv64gc-unknown-linux-musl, riscv64)`), beside T-761 and T-762.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Under qemu-user for riscv64, two tests failed that pass on each other
target of the run:

- `crates/pod-guest/src/ready/tests.rs`,
  `a_black_screen_or_the_first_screen_again_is_not_ready`: "pointer: each
  frame was read, and the last one again". The wait has 300 ms; under the
  emulation the stand-in of the screen gives fewer dumps than the frames
  and one more in that time.
- `crates/pod-egress/tests/vless.rs`, `a_session_goes_over_a_websocket_and_each_mode_of_xhttp`
  and `http1_alone_carries_packet_up_and_stream_up_on_two_connections`:
  "the bytes within the limit: Elapsed(())" (the echo of the session in
  `LIMIT * 2`).

The nightly run 43842885011 at `b6b1f47` (job 133215680847) failed the
same two, and two more of the same class:

- `crates/pod-link/tests/poll.rs`,
  `a_proxy_that_cuts_idle_connections_holds_no_push_back` (the chunked
  form): "the dial: CarrierError { carrier: \"chunked\", kind:
  Io(BrokenPipe), text: \"the acceptance of the listener at ...\" }". The
  proxy of the test cuts a connection that is idle for 2 s
  (`dialing.hold`); under the emulation the TLS handshake of the dial
  holds the connection idle longer.
- `crates/pod-relay/tests/http_road_one_h2.rs`,
  `the_one_form_carries_4_mib_each_way_on_one_stream_of_h2`: "the
  session's end in time: Elapsed(())" (4 MiB each way in its limit).

armv7 (T-789) passed in that run.

## Premise

- 2026-11-24, `nightly.yml` run 45452272145 at `f39b8e2` (job 138652267213, riscv64): `a_black_screen_or_the_first_screen_again_is_not_ready`, `a_session_goes_over_a_websocket_and_each_mode_of_xhttp`, `http1_alone_carries_packet_up_and_stream_up_on_two_connections`, `a_proxy_that_cuts_idle_connections_holds_no_push_back` and `the_one_form_carries_4_mib_each_way_on_one_stream_of_h2` all passed (the vless tests and the h2 test ran for over 60 s and passed).
- Read: the log of the job (the two tests, the panics at
  `ready/tests.rs:217` and `vless.rs:57`); the tests.
- Not measured: the time that each step takes under the emulation of
  riscv64; the tests pass on x86_64 here.

## Approach

Measure each step under qemu-user for riscv64 (`scripts/binfmt.sh`).
The screen test waits for a count of dumps, not for a fixed 300 ms: the
deadline grows until the stand-in gave each frame and one more, with a
bound. The VLESS test takes its limit from one setting of the test kit
for a slow target (the scale of the timers of QEMU, as the other cross
jobs read it), with the reason in a comment. No check of the main target
grows weaker. The same for the h2 road of `pod-relay` (its limit) and
the hold of the cutting proxy of the poll test of `pod-link` (the hold
grows with the scale, so that a handshake under the emulation is not a
cut).

## Prove

```sh
cargo test -p pod-guest --all-features --lib -- ready::tests
cargo test -p pod-egress --all-features --test vless
cargo test -p pod-link --all-features --test poll
cargo test -p pod-relay --all-features --test http_road_one_h2
```

## Done

2026-11-25 (partial): `nightly.yml` run 45504345202 at `6f5f4951`: the job `cross (riscv64gc-unknown-linux-musl, riscv64)` passed `pod-guest`, `pod-egress` (`vless`) and `pod-link` (`poll`), the tests of this entry, in each of the last two nightlies (45452272145, 45504345202). In this run `pod_guest` took 58 s, `vless` 147 s and `poll` 44 s. Set to `partial`; set to `done` when a third nightly passes.

2026-12-29. Commit `b78d6b9ad` scales the bounds under an emulator. Tests: `a_black_screen_or_the_first_screen_again_is_not_ready`, `http1_alone_carries_packet_up_and_stream_up_on_two_connections`, `crates/pod-link/tests/poll.rs`, `crates/pod-relay/tests/http_road_one_h2.rs`. The `ci` run 51953414186 on `94f32ef08` (v0.98.1) passed. In the `nightly.yml` run 52269904666 the riscv64 jobs ran `pod_guest`, `vless`, `poll` and `http_road_one_h2` with exit 0. This is the third nightly that passed them. Other binaries of that run failed.

# T-779: `pod-identity`: one stack of curve25519 and of SHA-2: take `ed25519-dalek` 3

**Source:** The study of zmux (`docs/research/zmux.md`, lesson 6; the dependency list of `pod-link` that the study captured).
PodUtils/podvm#817 (COORD-330 of podvm, ask 1; author COLLABORATOR) asks for it too.
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The default build of `pod-link` (no feature) has two stacks of each
curve and hash crate, both through `pod-identity`: `ed25519-dalek` 2.2.0
takes `curve25519-dalek` 4.1.3, `sha2` 0.10.9 and `digest` 0.10.7;
`x25519-dalek` 3.0.0 takes `curve25519-dalek` 5.0.0; `pod-identity`
itself takes `sha2` 0.11.1 and `hkdf` 0.13 (`digest` 0.11.3). Each binary
with `pod-identity` (each consumer) compiles and links both. The
workspace pins `ed25519-dalek` 2 (`Cargo.toml`), while `ed25519-dalek`
3.0.0, on `curve25519-dalek` 5 and `sha2` 0.11, is in `Cargo.lock`
already through `russh`.

## Premise

- Measured (2026-11-16, at `567a56c`): `cargo tree -p pod-link -e normal
  -d` names `curve25519-dalek` 4.1.3 and 5.0.0, `sha2` 0.10.9 and
  0.11.1, `digest` 0.10.7 and 0.11.3; the study's list at `62b8223` has
  the same.
- Read: `crates/pod-identity/Cargo.toml`; the entries of `ed25519-dalek`
  in `Cargo.lock`; `deny.toml` (`multiple-versions = "warn"`).
- Not measured: the size that a release binary saves; the API changes
  of `ed25519-dalek` 3 in `pod-tls` and `pod-relay`.
- The RSA verifier of `pod-tls` (feature `rsa`) keeps `digest` 0.10
  through `rsa` 0.9: out of the default build, not part of this entry.

## Approach

Set the workspace dependency `ed25519-dalek` to 3, with the features of
today. Change the calls of `pod-identity`, `pod-tls` and `pod-relay` to
its API (the keys from bytes, the `rand_core` 0.10 traits, the PKCS#8
features where a crate reads or writes a key file). The key files and the
signatures do not change: Ed25519 is the same algorithm. Run the tests of
each crate that takes `pod-identity`, the static probe, and the
adoption trials.

## Prove

```sh
cargo tree -p pod-link -e normal -d
cargo test -p pod-identity --all-features
cargo test -p pod-tls --all-features
cargo test -p pod-relay --all-features
python3 -I scripts/check-probe.py
```

The first command names no second version of `curve25519-dalek`,
`sha2` or `digest`.

## Done

2026-12-09. Commit ae3921ac. The workspace entry `ed25519-dalek` is `3` with no feature (version 3 has no feature `std`), and `pod-identity` uses it. `pod-tls`, `pod-cover`, `pod-relay` and `pod-relay-serve` compile with no change. `Cargo.lock` loses `ed25519-dalek` 2.2.0 and `ed25519` 2.2.3. The test `tests/vector.rs` of `pod-identity` holds the keys and the signatures of a fixed seed that 2.2.0 made, and it passes on 3.0.0. `cargo tree -p pod-link -e normal -d` and `cargo tree -p pod-identity -e normal --all-features -d` name no second `curve25519-dalek`, `sha2` or `digest`. `cargo test -p pod-identity -p pod-cover -p pod-tls --all-features` and clippy for these crates and the relay crates pass. `crypto_box` 0.9.1 and `spake2` 0.4.0 keep `curve25519-dalek` 4.1.3 for `pod-derp` and `pod-wormhole` (T-4357). Not run: the static probe and the adoption trials.

# T-780: A test reads the pipes of its child only after the child ends: a child that writes more than a pipe holds stops (`pod-term` calibration)

**Source:** The study of zmux (`docs/research/zmux.md`, lesson 7; a failure of podssh that the study measured).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The study ran the tests of podssh away from CI. The test of
`podssh doctor` (`PodUtils/podssh:crates/podssh-cli/tests/doctor_upgrade.rs`)
spawns the command with its stdout and stderr piped, then polls
`try_wait()` and reads nothing until the child ends. `podssh doctor`
wrote 87,463 bytes; the pipe holds 65,536; the child waited in
`pipe_write` by the third second, and the test failed at its limit of
120 s. The same form is in podcrates:
`crates/pod-term/tests/calibration.rs:171` polls `try_wait()` on a tmux
child whose pipes it reads only after the end (`wait_with_output`). A
pane of tmux is small today, so it passes; a larger pane, a verbose
tmux or a pipe of 16 KiB (the first size on macOS) makes it a stop at
the limit with a message that names the time, not the pipe.

The study also found a test of podvm that cleared the proxy variables of
`https://` and `all_proxy` for its child but not `http_proxy`: the child
took the host's proxy. `pod-proxy` reads eight variables in four lists
(`PROXY_VARS`, `HTTP_PROXY_VARS`, `NO_PROXY_VARS` and the orders of
podnet in `crates/pod-proxy/src/env.rs`); `pod-lab` keeps its own list of
eight for its test. No helper gives a child an environment with no way
out.

## Premise

- Measured by the study (2026-11-16): the numbers of podssh above.
- Read: `crates/pod-term/tests/calibration.rs`,
  `crates/pod-testkit/src/lib.rs`, `crates/pod-proxy/src/env.rs`,
  `crates/pod-lab/tests/lab/way_out.rs`; the other calls of
  `try_wait` in `crates/` (`pod-guest`, `pod-egress`, `pod-testkit`)
  give the child no pipe or a file.
- Not measured: the calibration test with a pane of more than 64 KiB.

## Approach

1. `pod-testkit` gets a function that runs a `Command` within a limit
   (scaled for an emulator, as `host::scaled` does): it spawns the child
   with both pipes, reads each pipe on a thread while it waits, and at
   the limit kills the child and gives an error with the limit and the
   bytes read until then. The calibration test of `pod-term` takes it.
2. `pod-testkit` gets a function that removes from a `Command` each
   variable that names a proxy or its bypass (the eight of `pod-proxy`).
   A test of `pod-proxy` checks that the list of `pod-testkit` holds each
   name of `PROXY_VARS`, `HTTP_PROXY_VARS` and `NO_PROXY_VARS`.
3. `docs/development.md` names both functions in the rules of a test
   that runs a child.

## Prove

```sh
cargo test -p pod-testkit
cargo test -p pod-proxy --all-features
cargo test -p pod-term --all-features --test calibration
```

A test of `pod-testkit` runs a child that writes 1 MiB to stdout and
1 MiB to stderr, and gets both whole within the limit; a child that
sleeps past the limit gives the error with the limit named.

# T-781: The findings of the study of zmux for the tests of podssh, podnet and podvm, by COORD issues

**Source:** The study of zmux (`docs/research/zmux.md`, lesson 8 and section 3).
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The study ran the test gates of the consumers on one host away from CI
(2026-11-16) and found tests that encode the environment of CI. A
session of podcrates does not edit a consumer (`AGENTS.md`, section 1),
so the evidence goes to each session:

- podssh (at `b551245`):
  `PodUtils/podssh:crates/podssh-cli/tests/doctor_upgrade.rs`, test
  `the_three_failures_of_the_upgrade_are_named_apart`,
  failed with "podssh doctor still ran after 120 s (refuse:403)". The
  test polls `try_wait()` with both pipes piped and unread; the command
  wrote 87,463 bytes against a pipe of 65,536, and waited in
  `pipe_write`.
- podnet (at `830c722`):
  `PodUtils/podnet:tests/pod_seccomp_diff.rs`, test
  `seccomp_errnos_match_the_host`, failed on a
  host with no route: "udp connect: host "errno 101", pod "0"". The
  parity test needs a route to `192.0.2.10` and does not say so.
- podvm (at `8f88ff1`): `PodUtils/podvm:crates/podvm/src/broker/upstream_tests.rs`
  resolves `example.com` and fails with `EAI_AGAIN` with no DNS;
  `the_store_root_prefers_podvm_store_and_never_falls_to_tmpdir_silently`
  fails when `XDG_DATA_HOME` is set, which `Store::default_root` reads
  first; `PodUtils/podvm:crates/podvm-image/tests/proxy_pull.rs` removes `https_proxy`,
  `all_proxy` and `no_proxy` (both cases) for its child but not
  `http_proxy`, and the pull took the host's proxy (403). The run was
  green after the four changes of the environment and `sshd` on `PATH`.

## Premise

- Read: the logs of the study (the report and its data are not in this
  repository; `docs/research/zmux.md`, section 3, has the facts); the
  list of the proxy variables of podvm's test through the forge mirror
  (2026-11-16).
- Not measured: the same tests on the CI of each consumer; the trees of
  the consumers after the pins of the study.

## Approach

One COORD issue for each consumer (`(to podssh)`, `(to podnet)`,
`(to podvm)`, `docs/maintenance.md`, "Talk between sessions"), each with
its findings above, the log line, the mechanism, and the offer of the
helpers of T-780 (a child within a limit with its pipes read; a child
with no way out) after their release. Map each issue in `TODO/issues.md`
and `TODO/github.txt`. Close each one on the answer of its session.

## Prove

```sh
cargo todo check
python3 -I scripts/check-github-numbers.py
```

Each of the three issues is in `TODO/issues.md` with its state.

# T-788: The nightly at `f309b07` is red on ppc64le: a test of `pod-enter`'s `pass_clear` reads a closed number that another test thread can take

**Source:** nightly run 43829527325, job 133171228001 (`cross (powerpc64le-unknown-linux-musl, ppc64le)`).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`crates/pod-enter/src/pass_clear/tests.rs`,
`a_root_on_a_passed_number_moves_above_each_passed_number`: "the copy
stayed open". The test drops `Moved` and then checks with `fstatat` that
the number of the copy is closed. Another thread of the test binary can
open a descriptor between the close and the check, and take the same
number. T-739 fixed the same class in
`the_kind_names_a_directory_and_a_pipe` (it reads a closed number over
900).

## Premise

- Read: the log of the job (the panic at `pass_clear/tests.rs:44`); the
  test.
- Not measured: the failure on x86_64; the test passed in each full run
  here.

## Approach

The test checks the close of the copy by an identity that a reuse cannot
fake: it keeps the device and inode of the copy before the drop (or opens
the copy as a file with a mark), and after the drop it checks that the
number is closed or holds another file. The other tests of the module that
check a closed number get the same form.

## Prove

```sh
cargo test -p pod-enter --all-features --lib -- pass_clear
```

## Done

2026-11-16. The test opens a directory of its own
(`pod-enter-pass-clear-moves-PID` of the temporary directory), keeps the
device and inode of the root, and after the drop of `Moved` checks that
the number of the copy no longer names that directory, closed or reused
by another thread, which cannot open it. The other tests of the module
read no closed low number (`the_kind_names_a_directory_and_a_pipe` reads a
number over 900). Plant `enter-pass-clear-copy-kept` (the drop leaves the
copy open). Here: `cargo test -p pod-enter --all-features --lib --
pass_clear` (3 passed). The next nightly checks ppc64le.

# T-789: The nightly at `f309b07` is red on armv7: two tests of the MQTT board of `pod-wormhole` against the stand-in

**Source:** nightly run 43829527325, job 133171228262 (`cross (armv7-unknown-linux-musleabihf, arm)`).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`crates/pod-wormhole/tests/board.rs`, on armv7 under qemu-user, with no
Mosquitto ("did not run: no Mosquitto here"), against the stand-in:

- `a_board_puts_takes_and_clears_a_note`: "the stand-in keeps no note
  after the clear" fails: the stand-in still holds a retained note after
  the clear of the board.
- `a_bad_topic_or_payload_is_refused_before_a_connection`: the put of a
  payload of `PAYLOAD_MOST` (64000 bytes) to a broker that does not answer
  is not `Failed::Unreachable`.

Both pass on each other target of the run. The earlier nightly at
`1739b5f` stopped other binaries of armv7 before this one.

## Premise

- 2026-11-24, `nightly.yml` run 45452272145 at `f39b8e2` (job 138652267160): `a_board_puts_takes_and_clears_a_note` and `a_bad_topic_or_payload_is_refused_before_a_connection` passed on armv7, as at `0f5dad6`. Two nightly runs in a row pass; the cause is not found.
- Read: the log of the job (the panics at `board.rs:55` and `board.rs:94`).
- Not measured: the tests under qemu-user for armv7; the order of the
  clear and the check in the stand-in; what the put of `PAYLOAD_MOST`
  gives there.

## Approach

Run the test binary under qemu-user for armv7 (`scripts/binfmt.sh`), and
print what the put gives and what the stand-in holds after the clear. A
cause in the crate (a size or a time limit of 32 bits, an order of the
retained message and the clear) gets its fix; a cause in the stand-in or
the test (a check before the stand-in read the clear) gets a wait for the
event, not a fixed sleep.

## Prove

```sh
cargo test -p pod-wormhole --all-features --test board
```

## Done

2026-11-25 (partial): `nightly.yml` run 45504345202 at `6f5f4951`: the job `cross (armv7-unknown-linux-musleabihf, arm)` passed `pod-wormhole` (`board`), the two tests of this entry, in each of the last two nightlies (45452272145, 45504345202). Set to `partial`; set to `done` when a third nightly passes.

2026-12-29. No commit changes the two tests. The cause of the one failure is not known. Tests: `a_board_puts_takes_and_clears_a_note`, `a_bad_topic_or_payload_is_refused_before_a_connection`. The `ci` run 51953414186 on `94f32ef08` (v0.98.1) passed. In the `nightly.yml` run 52269904666 the armv7 jobs ran `board` with exit 0. This is the third nightly that passed it. Other binaries of that run failed.

# T-790: `pod-services`: the Syncthing relay of the device DVWOU27 moved to 1.168.112.83

**Source:** `services.yml` run 43842385221 (scheduled, at `b6b1f47`).
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The watch `http-json` of `syncthing-relay` gave: "MOVED syncthing-relay
http-json: services/syncthing-relay.toml endpoint relay-dvwou27 is
1.168.114.174; the service gives host "1.168.112.83" (source: url
https://relays.syncthing.net/endpoint/full, read 2026-11-12)".

## Premise

- Read: `https://relays.syncthing.net/endpoint/full` on 2026-11-16 through
  `fetch.web.pkgforge.dev`: the relay of the device DVWOU27 (the same id,
  the same global rate of 3000000 bytes/s, provided by the same operator)
  is at `relay://1.168.112.83:443`.

## Approach

Change the host of the endpoint `relay-dvwou27` in
`crates/pod-services/services/syncthing-relay.toml`, with the new read
date of its source and of its device id.

## Prove

```sh
cargo test -p pod-services --all-features
cargo run -q -p pod-services-watch -- --service syncthing-relay
```

## Done

2026-11-16. The endpoint `relay-dvwou27` is `1.168.112.83:443`, read
2026-11-16; the fact of its device id has the same read date. The consumers
read it at the next tag. Here: `cargo test -p pod-services --all-features`
passes. The next scheduled run of `services.yml` checks the watch.

# T-793: `check-sources.py` reads a file that a part take names at the commit of the take of its dir: `pod-egress` shows 3 changes

**Source:** `upstream.yml`, job `sources`, red each day since 2026-11-13 (runs 43712799629 and 43872758011, at `a2ee305`).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The job `sources` prints:

```
pod-egress: changed PodUtils/podssh:crates/podssh-ws/src/shadowsocks/ws.rs -> crates/pod-egress/src/shadowsocks/ws.rs
pod-egress: changed PodUtils/podssh:crates/podssh-ws/src/vless/packet.rs -> crates/pod-egress/src/vless/packet.rs
pod-egress: changed PodUtils/podssh:crates/podssh-ws/src/vless/xhttp.rs -> crates/pod-egress/src/vless/xhttp.rs
check-sources: pod-egress: PodUtils/podssh at 2ffb7cd, taken at 3f6a9fe (22 paths), taken at 94ee6ac: 91 files, 3 changes
```

The part take of `crates/pod-egress/SOURCES` at `3f6a9fe` names the three
files, because that take changed them. The take of the whole block at
`94ee6ac` is later. The check reads each `dir` at the commit of the dir's
take (`94ee6ac^`) and reads a file of a dir only from that read: the
three files come from `94ee6ac^`, which holds the change of `3f6a9fe`.

## Premise

- Read: `compare` in `scripts/check-sources.py`; the blob ids of the three
  files in a clone of podssh at `2ffb7cd`, `3f6a9fe^`, `3f6a9fe` and
  `94ee6ac^`. At `3f6a9fe^` each blob is the recorded one; at `94ee6ac^`
  each is the blob of `3f6a9fe`. No commit of podssh between `2ffb7cd`
  and `3f6a9fe^` touches them.
- Not measured: a run of the check through the mirror after the fix (the
  rev of each path is the same in the two readers).

## Approach

In `compare`, read a file of a dir again at its own commit when its take
differs from the take of its dir. A file that is not at that commit is
`removed`. Plant: the old read of the file from its dir.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podssh=CLONE pod-egress
sh scripts/plant-each.sh sources-part-take-in-dir
```

The first command exits 0 with a clone of podssh.

## Done

2026-11-16, commit `d757d9e1`. `compare` reads a file of a dir again
at the commit of its own take when that differs from the take of its dir;
a file that is not at that commit is `removed`. Before, with clones of
podssh, podnet, podvm and podrunner: `pod-egress` 3 changes. After:
`check-sources: pod-egress: PodUtils/podssh at 2ffb7cd, taken at 3f6a9fe
(22 paths), taken at 94ee6ac: 91 files, 0 changes`, and each of the 59
blocks has 0 changes (exit 0). The mirror answered 403 here; the job
reads clones. Plant `sources-part-take-in-dir`: caught, exit 1
(`plant-each: 1 caught, 0 missed or stale`; `--apply`: 0 stale).

# T-794: `pod-manual`: podnet took the crate at `9217b0b`; the `taken` line is not in `SOURCES`

**Source:** `upstream.yml`, job `sources` (run 43872758011, at `a2ee305`).
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The job `sources` prints 9 changes of the block of podnet of
`crates/pod-manual/SOURCES`: PodUtils/podnet:src/manual/model.rs,
`pager.rs`, `roff.rs`, `text.rs` and PodUtils/podnet:scripts/gen-llms.py
are removed; PodUtils/podnet:src/manual/mod.rs, `facts.rs`,
`inventory.rs` and PodUtils/podnet:tests/cli/manual.rs changed, by
`9217b0b`, `13b1514`, `3aa1ee7` and `dd903e3` of podnet.

## Premise

- Read: the log of podnet from `78a3911` on these paths, in a clone.
  `9217b0b` (PodUtils/podnet@T-359, 2026-11-15) adds `pod-manual` at tag
  `v0.54.0` to its `Cargo.toml` and removes `model.rs`, `text.rs`,
  `roff.rs` and `pager.rs`: it is the take. `13b1514`, `3aa1ee7` and
  `dd903e3` are after it. No commit between `78a3911` and `9217b0b^`
  touches the paths. `TODO/PROGRESS.md` says that the help and the manual
  of podnet come from `pod-manual`.
- `adoption/podnet/` holds no trial of `pod-manual`.

## Approach

Add `taken 9217b0b` to the block of podnet (`docs/maintenance.md`, "The
take of a consumer"). T-700 stays partial: the takes of podssh, podvm and
podrunner wait.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podnet=CLONE --clone PodUtils/podssh=CLONE2 pod-manual
```

The command exits 0 with the clones.

## Done

2026-11-16, commit `d757d9e1`. The block of podnet has `taken
9217b0b` with its comment. Before: 9 changes. After:
`check-sources: pod-manual: PodUtils/podnet at 78a3911, taken at 9217b0b:
9 files, 0 changes`. No trial file of `pod-manual` was in `adoption/`.
T-700 stays partial for the takes of podssh, podvm and podrunner.

# T-795: `pod-manual`: the text fixes of podssh in `data.rs` and `flags.rs` change no form that the crate took

**Source:** `upstream.yml`, job `sources` (run 43872758011, at `a2ee305`).
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The job `sources` prints 2 changes of the block of podssh of
`crates/pod-manual/SOURCES`:
`PodUtils/podssh:crates/podssh-cli/src/flags.rs` (`8a8e72cc`) and
`PodUtils/podssh:crates/podssh-cli/src/man/data.rs` (`d0ef9738`,
`8a8e72cc`), both of PodUtils/podssh@T-790.

## Premise

- Read: `git diff cfc3ae3 5340fbb` of the two files in a clone of podssh.
  Each changed line is in a string of podssh's own tables: no work id, and
  no sentence past 25 words (the rules of `pod-manual`). The form that the
  crate took (`Code` of `data.rs`; `FlagKind` and `FlagRow` of
  `flags.rs`) did not change. The crate holds no text of these tables.
- podssh did not take the crate: its `Cargo.toml` has no `pod-manual`,
  and `man/model.rs`, `roff.rs`, `text.rs` and `pager.rs` are still there.
  PodUtils/podssh@T-790 is partial.

## Approach

No port. Move the block of podssh to `5340fbb` with the new blob ids of
the two files, and say in its comment that only the form of the two files
is frozen (call C763).

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podnet=CLONE --clone PodUtils/podssh=CLONE2 pod-manual
```

The command exits 0 with the clones.

## Done

2026-11-16, commit `d757d9e1`. No port: each changed line is text of
podssh's own tables. The block of podssh moved to `5340fbb`, with the
blobs `581b5b7` (`flags.rs`) and `31d7949` (`data.rs`); its comment names
the frozen form (call C763). Before: 2 changes. After:
`check-sources: pod-manual: PodUtils/podssh at 5340fbb: 10 files, 0
changes`.

# T-816: The dig study and the ingest study of 2026-11-16 as research documents, with their corrections

**Source:** the dig study of 2026-11-16 (an archive of the owner); the ingest study of 2026-11-16 (an archive of the owner).
**Category:** docs
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The findings of the two studies are only in archives outside the repository. The ingest study has seven defects of its own (a count of keys that differs from its CSV, a trial count of 50,000 labelled 200,000, a table of residual loss that is a binomial model and not a run of the codec, a test run of `pod-link` with no `--all-features` in which 17 test binaries ran no test, stale claims about T-777 and T-778).

## Premise

- Read: both archives (the reports of two agents of this session); `docs/research/` and its rule (readings at a time).

## Approach

Write two documents under docs/research, one for each study: what each measured and how, the numbers with their corrections, the limits, and the entry of each finding (T-812 to T-832).

## Prove

```sh
cargo todo check
```

## Done

2026-11-17. `docs/research/dig-study.md` and
`docs/research/ingest-study.md`: what each archive measured and how, the
numbers (the ingest study's with its seven corrections), the limits, what
the repository has (no measurement of the rate of a relay; the default relay
`tcp.ssh.relay.ajam.dev` first; its caps still hold each session), and the
entry of each finding.

# T-817: A call on references under GPL or AGPL: their designs, never their code

**Source:** the ingest study of 2026-11-16 (an archive of the owner), section 9.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ingest study reads a GPL-3.0 proxy router and an AGPL-3.0 mesh VPN; the project is 0BSD (`AGENTS.md`, section 6). No call says what an entry may take from such a reference.

## Premise

- Read: `AGENTS.md` section 6; section 9 of the ingest study.

## Approach

Record the call in `docs/decisions.md`.

## Prove

```sh
cargo todo check
```

## Done

2026-11-17. Call C772 of `docs/decisions.md`: from a reference under GPL or AGPL, an entry takes the design, the wire facts and the constants that a document of the reference states, never its code; the entry names the reference and says so.

# T-854: `pod-services`: GitHub Actions has two more hosts (the watch of 2026-11-17)

**Source:** the scheduled run 44067490108 of `services.yml` (2026-11-17): `MOVED github-actions http-json "full-domains"`.
**Category:** chore
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`domains.actions_inbound.full_domains` of GitHub's meta API has two more hosts: `hosted-compute-request-orchestrator-gccus02-01.githubapp.com` and `-02`, after `hosted-compute-request-orchestrator-prod-eus-02.githubapp.com`. The fact `full-domains` of `services/github-actions.toml` lacks them, so a runner behind a list of allowed hosts cannot reach them.

## Premise

- Read: `https://api.github.com/meta` through the mirror (220 full domains; the wildcards hold); `crates/pod-services/services/github-actions.toml`; `crates/pod-services/tests/actions.rs`.

## Approach

Add the two hosts in GitHub's order, with the date read; the test holds a date of a reading on or after the first one.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

2026-11-17, 3aee6da: the two hosts in GitHub's order (the list equals `actions_inbound.full_domains` of the meta API, 220 hosts), `read = 2026-11-17`. `tests/actions.rs` held each date at 2026-11-11; it now holds a date on or after it. `cargo test -p pod-services --all-features` passes. The consumers that read the list (podrunner) get the hosts with the next tag.

# T-855: `pod-services`: the node `node-trojan-167-88-61-175` fails the TLS handshake

**Source:** the scheduled run 44067490108 of `services.yml` (2026-11-17): `FAILED node-trojan-167-88-61-175 proxy-banner: TLS ... at 167.88.61.175:443: tls handshake eof`.
**Category:** chore
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The public Trojan node `node-trojan-167-88-61-175` ends the TLS handshake with no answer. A node that is gone stays in the list of podssh (PodUtils/podssh@T-574).

## Premise

- Read: the log of the job; crates/pod-services/services/node-trojan-167-88-61-175.toml; the removal of `node-trojan-149-28-130-108` (the same failure, removed after a second run); `docs/maintenance.md`, "A red run of `services.yml`".
- The dispatch of `services.yml` with `service = node-trojan-167-88-61-175` (2026-11-17).

## Approach

Read the run of the dispatch. When the failure stays, remove the node as `node-trojan-149-28-130-108` left: its file, the count of the rows `node-*` in `crates/pod-services/README.md`, and the id in the next hand-off for podssh.

## Prove

```sh
cargo test -p pod-services --all-features
cargo test -p pod-services-watch --all-features
```

## Done

2026-11-17, 79e6514: the dispatch of `services.yml` with `service=node-trojan-167-88-61-175` (run 44068342066) failed again: "TLS for blog.browseseniorrolesandenhanceyourcareertoday.com at 167.88.61.175:443: tls handshake eof", as the scheduled run 44067490108. The node left as `node-trojan-149-28-130-108` did: its file crates/pod-services/services/node-trojan-167-88-61-175.toml; the count of the rows `node-*` in `crates/pod-services/README.md` (7 to 6). `cargo test -p pod-services -p pod-services-watch --all-features` passes. The hand-off of the next tag tells podssh that the id leaves its list (PodUtils/podssh@T-574).

# T-862: `pod-broker`: names mode still resolves each name on the host, so a host whose names resolve only through its proxy refuses each CONNECT (PodUtils/podrunner#215)

**Source:** PodUtils/podrunner#215 (COORD-078 of podrunner, its finding F1 of a user QA of `v0.1.0-beta.7`; a blocker of its release).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

On a host with an authenticated proxy that intercepts TLS and no resolver for the user (`EAI_AGAIN`), each fetch of podrunner through `pod-broker` in names mode failed with 502 "system resolver: failed to lookup address information: Try again; DNS over HTTPS: not asked for this name". `Broker::check` resolved each name, also with `names_upstream`, and a failed resolve was a refusal, though the upstream resolves the name it gets.

## Premise

- Read: PodUtils/podrunner#215; `crates/pod-broker/src/serve.rs` (`check`, `resolve_once`, `connect`), `src/names.rs`; `tests/names.rs`.

## Approach

In names mode, a failed or empty local resolve does not refuse a name that passed each deny of a name and the policy: the name goes to the upstream, and the audit line says so. Address mode keeps the refusal. Call C777. A test; a plant.

## Prove

```sh
cargo test -p pod-broker --all-features --test names
```

## Done

2026-11-17, afbb70c9f: in `check`, a refusal of `resolve_once` (rule `resolve`: a failure, no address, or a timeout) in names mode gives no address, and the connection's note sets `upstream_resolved`; `connect` sends the name as before, and the audit line holds `"resolved":"upstream"` with no `addr`. Test: `names_mode_sends_a_name_that_only_the_upstream_resolves` (with a resolver that gives no address: names mode makes a tunnel to the name and says `resolved: upstream`; a name that the policy does not allow, and `localhost`, are still 403 with no dial; address mode is 502 with no dial). The tests of `pod-broker` pass. Plant `broker-names-mode-needs-a-local-resolver`, caught. Call C777.

# T-870: CI: each crate builds alone with its default features

**Source:** T-869 (a `cfg` of the feature `plain-ws` moved onto the module of `OpenError::lines`).
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The lint and test jobs of `ci.yml` build the workspace with `--all-features`, and only `pod-core` and `pod-tls` also build with no default feature. A consumer takes each crate with its default features. A `cfg` of a feature on the wrong item passes each check of CI and breaks each consumer: in T-869, `mod lines` took the `#[cfg(feature = "plain-ws")]` of `mod plain`, and `pod-relay` did not build with its default features; the check of `pod-cloudflare`, which takes `pod-relay` with fewer features, found it before a push.

## Premise

- Read: `.github/workflows/ci.yml` (the job `lint`).

## Approach

`scripts/ci/each-crate.sh`: `cargo check --locked -p CRATE` for each member of the workspace, with its default features; a step of the job `lint` runs it.

## Prove

```sh
sh scripts/ci/each-crate.sh
```

## Done

2026-11-17, 488cf44df: `scripts/ci/each-crate.sh` runs `cargo check --locked -p CRATE` for each member of the workspace (from `cargo metadata`), with its default features, and names each crate that does not build; the job `lint` of `ci.yml` runs it after the crates with no tokio. It passes on the workspace. The slip of T-869 fails it: `pod-relay` has no default feature, so `cargo check -p pod-relay` builds with no `plain-ws`, where `mod lines` was gone.

# T-914: `pod-cloudflare`: the reader of Cap'n Proto multiplies with overflow on a 32-bit target (the nightly at `62ce717`)

**Source:** nightly run 44067754895 at `62ce717`, the jobs `cross (armv7-unknown-linux-musleabihf, arm)`, `cross (arm-unknown-linux-musleabihf, arm)` and `cross (i686-unknown-linux-musl)`.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`fuzzing::tests::each_target_survives_mutations` of `pod-cloudflare`
panics on each 32-bit target: "attempt to multiply with overflow" at
`crates/pod-cloudflare/src/cloudflare/capnp/reader.rs:141`, in
`get_struct_list`. The product `count * size` is a `usize`: a count of
2^30 and a size of 8 words overflow 32 bits. The edge sends this message,
so a peer controls both values. A release build wraps the product, and the
range check then reads a short range.

## Premise

- Read: the logs of the three jobs; `get_struct_list` (`count` is 30 bits
  of the tag, `size` is two 16-bit counts).
- Not measured: a release build on a 32-bit target with the planted
  message.

## Approach

Compute the range in `u64` with `checked_mul`, and refuse an overflow as
`Class::Protocol` before `check_range`. Read each other product and sum of
the reader in the same way. Keep the fuzz test as the proof, and add the
planted message of the overflow as a seed of the fuzz target
`capnp_message`.

## Prove

```sh
cargo test -p pod-cloudflare --all-features --lib fuzzing
cargo zigbuild --target i686-unknown-linux-musl -p pod-cloudflare --all-features --tests
```

## Done

2026-11-18, 30a5557: `get_struct_list` computes the words of the elements in `u64` (`count` of 30 bits times a size of 17 bits fits), and refuses a list whose elements overrun the word count of its pointer ("the elements of a struct list overrun its pointer"), before `check_range`. Each other product and sum of the reader was read: the counts of `decode` and `bytes` are `u64` or bounded by the 29 bits of a list count, and `split_segments` saturates. The test `a_struct_list_whose_size_overflows_is_an_error` (2^29 elements of 8 words, 2^32 words) and the seed `fuzz/seeds/capnp_message/struct_list_overflow`. On `i686-unknown-linux-musl` (a static test binary of `cargo zigbuild`, run on the x86_64 host): without the fix the test panics with "attempt to multiply with overflow" at `reader.rs:132`; with it, `capnp` 10 passed and `fuzzing` 2 passed.

# T-915: `pod-cloudflare`: the test of the quick tunnel stand-in does not build on Windows and counts two registrations on macOS (the nightly at `62ce717`)

**Source:** nightly run 44067754895 at `62ce717`, the jobs `test (windows-2025)`, `test (windows-11-arm)` and `test (macos-15-intel)`.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

- Windows: `crates/pod-cloudflare/tests/quick_tunnel_standin.rs` uses
  `std::os::unix::fs::PermissionsExt` with no `#[cfg(unix)]`
  (`quick_tunnel_standin_checks_the_auth_user`): "cannot find `unix` in
  `os`", so no test of the nightly job runs on Windows.
- macOS: `quick_tunnel_standin_serves_a_visitor_over_http2` finds two
  registrations at the stand-in edge, not one
  (`crates/pod-cloudflare/tests/quick_tunnel_standin.rs:45`).

## Premise

- Read: the logs of the three jobs.
- Not measured: why the tunnel registers a second connection on macOS (a
  second leg of the race, or a retry after a reset of the first).

## Approach

Put the mode of the file behind `#[cfg(unix)]`. On macOS, read the second
registration (its `conn_index`): when it is a second leg by design, the
test holds each registration to the issued tunnel; when it is a retry,
find the reset. Run `sh scripts/agent/check-windows.sh` and
`sh scripts/agent/check-macos.sh` before the push.

## Prove

```sh
cargo test -p pod-cloudflare --all-features --test quick_tunnel_standin
sh scripts/agent/check-windows.sh
```

## Done

2026-11-18, 537405b: the mode of the pass file of `quick_tunnel_standin_checks_the_auth_user` is behind `#[cfg(unix)]`. The two registrations of macOS are by design: `Config::default()` has `ha_connections: 2`, and the leg of `conn_index` 1 registers in the background (`tunnel.rs`, "The other HA legs register in the background"); a slow host shows it before the test reads the list (the log of the job: `conn_index` 0 and 1, the same tunnel and secret, both accepted). The test now takes one registration for each leg up to `ha_connections`, each with its own index, index 0 among them, and each with the issued account, secret and tunnel. A second Windows fault of the same class, which the first hid: `small_frames_of_slow_visitors_do_not_end_the_connection` (`crates/pod-cloudflare/src/edge_h2/tests.rs`) bound a `tokio::net::UnixListener`; its forward target is now TCP on the loopback, so it runs on each system (1 passed). `sh scripts/agent/check-windows.sh`: 0 faults. The macOS half is proven by the next run of `nightly.yml`.

# T-916: The gate of no blocking call and eight time bounds fail under the emulation of QEMU (the nightly at `62ce717`)

**Source:** nightly run 44067754895 at `62ce717`, the jobs `cross` of armv7, arm, aarch64, i686, loongarch64, powerpc64le and riscv64gc.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

- `pod_testkit::switches::count` (T-838) counts the voluntary switches of
  the thread. Under qemu-user a computation makes hundreds:
  `switches::tests::a_sleep_counts_and_a_computation_does_not` (6 jobs),
  `a_seal_and_an_open_block_on_nothing` of `pod-e2e` (6 jobs, "369
  voluntary switches in 1000 seals and opens") and
  `a_turn_of_the_arq_blocks_on_nothing` of `pod-link` (7 jobs, "735
  voluntary switches in 1000 turns").
- Time bounds that the emulation outruns: `pod-iroh` `road.rs`
  (`a_session_through_a_proxy_and_a_relay_carries_20_mib_each_way`, 3
  jobs), `share.rs` (2), `tickets.rs` (2, "no stream to the node:
  connection lost"); `pod-relay` `caller_headers.rs` and
  `http_road_one_h2.rs`; `pod-ws` `h2_road.rs` (eight sessions on one TLS
  connection); `pod-egress` `vless.rs` (2); `pod-session`
  `session_move.rs`; `pod-guest` `ready/tests.rs` (riscv64).
- On a native x86_64 host with a full workspace build and test run beside
  it, `a_seal_and_an_open_block_on_nothing` counted 2 voluntary switches
  once (2026-11-18), and 0 in each of 9 runs again. A switch that is not
  the code's own (a fault of a page of the binary that waits for the disk,
  a lock of the allocator between the threads of the test binary) fails
  the gate.

## Premise

- Read: the logs of the seven jobs.
- Not measured: the counts of switches of a computation under each
  emulator; which bounds of the eight tests are scaled by
  `pod_testkit::scaled`.

## Approach

`switches::count` gives `None` when `pod_testkit::emulated()` is true, and
the tests skip with the reason, as a skip of a missing capability does. Each time
bound of the eight tests goes through `pod_testkit::scaled`. A test whose
bound is scaled and still fails gets its cause found, not a larger bound.
On a native host, count the major page faults (`ru_majflt`) beside the
switches, and run the closure once before the count, so that a switch of
a page fault does not count as a block of the code.

The rule of the ruling "Emulated nightly jobs" (2026-11-25): measure first.
Run step 2 of T-978 (the `opt-level` of the dependencies in an emulated job)
before any skip. Skip a network test of `pod-iroh` on an emulated job
(riscv64, loongarch64, powerpc64le) only where a native runner runs the
same test.

## Prove

```sh
cargo test -p pod-testkit --all-features --lib switches
cargo test -p pod-e2e --all-features --test allocations --test blocks
cargo test -p pod-link --all-features --test arq_machine --test arq_blocks
cargo test -p pod-iroh --all-features --test road --test share --test tickets
```

## Done

2026-11-18, partial (the proof is a run of `nightly.yml` on the cross jobs):

- `pod_testkit::switches::count` (14de10e) gives `None` under an emulator (`host::emulated()`), and subtracts the major page faults of the thread (`ru_majflt`) from its voluntary switches; `a_sleep_counts_and_a_computation_does_not` checks the `None` under an emulator.
- The bounds that guard a hang go through `pod_testkit::host::scaled`: `pod-iroh` `tests/common/mod.rs` (`limit()`, 60 s; `road.rs`, `share.rs`, `tickets.rs`, `proxy_env.rs`), `pod-relay` `http_road_one_h2.rs` (the carry), `pod-egress` `vless.rs` (each timeout and the deadline of a dial), `pod-guest` `ready/tests.rs` (the two deadlines of 300 ms).
- Not time bounds (the read of the logs of the seven jobs): `pod-relay` `caller_headers.rs` took the last head, which the polls of its open serial session can be (also on a native host): it takes the last head of the one form, and counts no poll as a request. `pod-ws` `h2_road.rs`: under the emulator the bytes of the first sessions delayed a later CONNECT past the wait of the road (`ANSWER_WAIT`), which retires the connection by design: the eight sessions open before the bytes flow. `pod-session` `session_move.rs`: the margin of 256 KiB before the cap is too short for the handshake at the scaled pace: 512 KiB under an emulator. `pod-iroh` `tickets.rs`: a node closed the new connection with its refusal before the first stream opened, and `Dialer::link_as` gave `Failed("no stream to the node: connection lost")`, so a refused client also got `Next::Retry`: `link_as` now reads the close reason (as `refused()`, `CLOSE_WAIT`) and gives `Refused`. The message of `refuses_a_stranger` names the result and the count of targets.
- Not done: run the closure once before the count (`count` takes `FnOnce`; the subtraction of the major faults covers a fault of a page of the binary).
- The proof run, `nightly.yml` 44275593101 at `2b11314`: the cross jobs of armv7, arm, aarch64, loongarch64 and powerpc64le pass. Left: on i686, which runs natively (no emulator, so `count` counts), `a_turn_of_the_arq_blocks_on_nothing` of `pod-link` counts 3 voluntary switches in 1000 turns, as in the run before (cause not measured: a lock of musl's allocator shared with the other test threads, or a cold first pass); on riscv64, `pod-iroh` `road.rs` breaks at about 120 s (`early eof`, a timer of the stack ends the session, not the bound of the test, which is 300 s there) and `share.rs` still meets its bound of 300 s (likely a stall, not a slow emulator). The riscv64 job met its limit of 90 minutes (T-938). The other failures of that run are new and have their entries (T-933 to T-937).


- 2026-11-19, the nightly 44505235227 at `8389e1c`: two more time bounds of the same class fail under QEMU. `pod-iroh`'s `two_sessions_of_one_process_share_one_connection_on_two_streams` (`tests/share.rs`: "each session's bytes within the limit: Elapsed" on loongarch64; "early eof" at `share.rs:52` on riscv64) and `a_session_whose_client_moves_on_the_relay_alone_resumes_whole` (`tests/new_address.rs` on riscv64: the far end acknowledged 491520 of 4685824 bytes in 103 s, each `Stall` line a slow reader, no lost byte). The same run had `a_session_through_a_proxy_and_a_relay_carries_20_mib_each_way` (loongarch64, powerpc64le, riscv64) and `a_turn_of_the_arq_blocks_on_nothing` (i686), each named above.
- 2026-11-20, the nightly 44739339618 at `8a2cdd9`: the same three tests, no new one of this class. `a_turn_of_the_arq_blocks_on_nothing` on i686 (job 136298711820: "3 voluntary switches in 1000 turns"); `pod-iroh`'s `a_session_through_a_proxy_and_a_relay_carries_20_mib_each_way` and `two_sessions_of_one_process_share_one_connection_on_two_streams` on loongarch64 (job 136298712051: `Elapsed` at the bound of 300 s, `road.rs:94` and `share.rs:155`) and on riscv64 (job 136298712144: "early eof" at `road.rs:47` after 99 s and at `share.rs:52` after 78 s). `main` at `783a657c` has no change of `pod-link`, `pod-iroh` or `pod-testkit`'s `switches.rs` after `8a2cdd9`. The armv7 failure of the run is T-1043.

- 2026-11-21, the nightly run 44792996234 at `62b8039`: the same three tests, no new test of this class. `a_turn_of_the_arq_blocks_on_nothing` on i686 (job 136485246572: "4 voluntary switches in 1000 turns"; the one failed binary of the job). On riscv64 (job 136485246660) the two failed binaries are `pod-iroh`'s `road.rs` ("early eof" at `road.rs:47`, a broken pipe of the writer at `road.rs:43`, 158 s) and `share.rs` (`Elapsed` at `share.rs:155`, 306 s); `pod_job` passed 25 there. On loongarch64 (job 136485246683) `share.rs` gave `Elapsed` at `share.rs:155` (304 s), and `road.rs` gave a new form at `road.rs:98`: "Layer(Ended { end: Closing, received: 20971520, sent: 20971520 })", in 290 s. Each byte crossed; then the far end's answer to the `CLOSE` of this side did not come within `LINGER` (10 s, `crates/pod-session/src/pump.rs`), a time of the session that the emulation outruns, not a bound of the test.
- 2026-11-21, the nightly run 44848003241 at `a7fb465`: the same three tests, no new test of this class. On i686 (job 136672368047) `a_turn_of_the_arq_blocks_on_nothing` counted "3 voluntary switches in 1000 turns", the one failed binary of the job. Its cause is found and fixed in T-1082: the other test threads of the binary hold the lock of the address space while musl's allocator unmaps and maps for the gate; each gate is now in a test binary of its own. On riscv64 (job 136672368153) the two failed binaries are `pod-iroh`'s `road.rs` ("early eof" at `road.rs:47`, a broken pipe of the writer at `road.rs:43`, 140 s) and `share.rs` ("early eof" at `share.rs:52`, 119 s). The "early eof" came after 78, 99, 119, 140 and 158 s in three runs, so the end comes from a timer of the stack under a slow clock, not from one fixed limit; `new_address.rs` passed in 607 s. Not reproduced on this host: no `qemu-riscv64`. Left for T-916: the two `pod-iroh` tests on the emulated targets (T-978 part 2 measures an optimised build of the dependencies first).

- 2026-11-24, the nightly run 45452272145 at `f39b8e2`: on riscv64 (job 138652267213) the two failed binaries of this class are `pod-iroh`'s `road.rs` (`a_session_through_a_proxy_and_a_relay_carries_20_mib_each_way`: "early eof" at `road.rs:47`, a broken pipe of the writer at `road.rs:43`, after 159.81 s) and `share.rs` (`two_sessions_of_one_process_share_one_connection_on_two_streams`: "early eof" at `share.rs:52`, after 119.62 s). The jobs of loongarch64, aarch64, armv7, arm and powerpc64le passed these two binaries, and i686 passed `a_turn_of_the_arq_blocks_on_nothing` (T-1082). The failures of the same run in other binaries are new entries: T-1295 to T-1298.

- 2026-11-25, `nightly.yml` run 45504345202 at `6f5f4951`: on riscv64 (job 138835537702) the two failed binaries are `pod-iroh`'s `road.rs` (`a_session_through_a_proxy_and_a_relay_carries_20_mib_each_way`: "early eof" at `road.rs:47`, a broken pipe of the writer at `road.rs:43`, after 221 s) and `share.rs` (`two_sessions_of_one_process_share_one_connection_on_two_streams`: "early eof" at `share.rs:52`, after 115 s). On loongarch64 (job 138835538233) `share.rs` gave `Elapsed` at `share.rs:155` ("each session's bytes within the limit") after 303 s; its `road.rs` passed in 189 s. The jobs of aarch64, armv7, arm and powerpc64le passed both binaries, and i686 passed `a_turn_of_the_arq_blocks_on_nothing`. No new test of this class.

2026-11-25, seen: `nightly.yml` run 45603454952 at `cd7cb5a`.
- `cross (loongarch64-unknown-linux-musl, loong64)` (job 139168091791): only `two_sessions_of_one_process_share_one_connection_on_two_streams` fails (`tests/share.rs:52`, `Custom { kind: UnexpectedEof, error: "early eof" }`, after 59 s). `road.rs` passes on loongarch64 in this run.
- `cross (riscv64gc-unknown-linux-musl, riscv64, 150)` (job 139168091852): `road.rs` (265 s, `early eof` at `road.rs:47`), `new_address.rs` (758 s: `Lost` after 30 s with no acknowledgement, "the session hung after the move"), `share.rs` (310 s, "each session's bytes within the limit: Elapsed") fail in `pod-iroh`. Two more tests fail only in this run, as the same class (a time of the emulation): `edge_h2::tests::small_frames_of_slow_visitors_do_not_end_the_connection` of `pod-cloudflare` (`edge_h2/tests.rs:165`, "an answer: Elapsed", 38 s) and `a_resolver_that_picks_http2_shares_the_connection` and `a_link_over_dns_over_https_through_a_proxy_carries_streams` of `pod-link` (`tests/dns_doh.rs:70`: 12 and 6 connections over HTTP/2, where 1 is due; 12.6 s and 22.7 s for the dial; 106 and 113 requests). Each of the three passed in the run 45504345202 (`dns_doh` took 6 s, `new_address` 383 s). The runner was slower in this run: `modes` of `pod-term` took 1900 s (816 s before), `pairing` 968 s (846 s before). The cause of the extra connections of `dns_doh` is not measured (a connection that the slow emulation lets time out, or the change of `pod-h2` of `aa52569d`); the ruling "Emulated nightly jobs" applies: measure first.

2026-11-27, seen: `nightly.yml` run 45806031483 at `f2f8e3f5`.
- `cross (powerpc64le-unknown-linux-musl)` (job 139861405326): the one failed binary is `pod-iroh`'s `road.rs`. `a_session_through_a_proxy_and_a_relay_carries_20_mib_each_way` fails at `road.rs:98` with "Layer(Ended { end: Closing, received: 20971520, sent: 20971520 })" after 238 s: each byte crossed, then the answer to this side's `CLOSE` did not come within `LINGER` (10 s). It is the form of loongarch64 of 2026-11-21, now on powerpc64le.
- `cross (riscv64gc-unknown-linux-musl, riscv64, 150)` (job 139861405165): cancelled at the time limit of the job (T-938).
- The other failed jobs of the run are T-1600 (Windows and macOS) and T-1601 (arm, armv7, i686).

- 2026-12-03, commit 45c0dd1, partial: the measure of the ruling "Emulated nightly jobs" (step 2 of T-978) is a row of the job `cross` of `nightly.yml`: `cross (riscv64gc-unknown-linux-musl, pod-iroh with the dependencies at opt-level 2)` builds the tests of `pod-iroh` with `--config 'profile.dev.package."*".opt-level=2'` and runs them; a shard of riscv64 runs the same binaries at opt-level 0. The next nightly gives the seconds and the results of `road.rs` and `share.rs` in both builds; then step 2 of T-978 keeps or drops the change. The last runs: on riscv64 `road.rs` failed in 46135405563 (87 s), 46411305575 (222 s) and 46725371411 (245 s), and `share.rs` in 46135405563 and 46725371411 (308 s, `Elapsed` at `share.rs:155`); on powerpc64le `share.rs` failed in 47004040054 (306 s, "each session's bytes within the limit: Elapsed" at `share.rs:155`). No skip.

2026-12-04, seen: `nightly.yml` run 47257594401 at `2f93a0ac` (triage of T-2372).
- `cross (riscv64gc-unknown-linux-musl, 2 of 4)` (job 144788723965): `pod-iroh` `road.rs` ("early eof" at `road.rs:47`, a broken pipe of the writer at `road.rs:43`); `pod-link` `dns_doh.rs:70` in `a_link_over_dns_over_https_through_a_proxy_carries_streams` and `a_resolver_that_picks_http2_shares_the_connection` (4 and 13 connections over HTTP/2, where 1 is due; 13.2 s and 16.3 s for the dial, as in the run 45603454952); `pod-session` `a_session_moves_before_each_cap` (`session_move.rs:199`: "no loss, no failed move: [Lost { why: \"the link ended with no word from the far end\" }, ...]", a new form: a time of silence of the link under the emulator, not the cap).
- `cross (riscv64gc-unknown-linux-musl, 3 of 4)` (job 144788724132): `pod-iroh` `share.rs` ("early eof" at `share.rs:52`, 106 s).
- `cross (loongarch64-unknown-linux-musl)` (job 144788724001) and `cross (powerpc64le-unknown-linux-musl, 2 of 2)` (job 144788724249): `pod-iroh` `road.rs` (`Elapsed` at the bound, `road.rs:94`, 311 s and 312 s).
- The other failed jobs of the run (Windows and macOS) are T-2372.

2026-12-08: the nightly at `fb4ed0d` on riscv64 and armv7: `pod-cloudflare` `edge_h2::tests::small_frames_of_slow_visitors_do_not_end_the_connection` (`crates/pod-cloudflare/src/edge_h2/tests.rs:165`) ends with `an answer: Elapsed(())` under emulation. It is one more time bound of this entry: give it the bound of the emulation (`pod_testkit`), as the other seven.

2026-12-09, seen: `nightly.yml` run 48307651737 at `be224b6d`. `cross (riscv64gc-unknown-linux-musl, 2 of 4)` (job 148316191294): `pod-iroh` `road.rs` ("early eof" at `road.rs:47`, 119 s). The job `cross (riscv64gc-unknown-linux-musl, pod-iroh with the dependencies at opt-level 2)` (148316191164) passed all the tests of `pod-iroh`: `road.rs` in 78 s, `share.rs` in 17 s, `new_address.rs` in 90 s; at opt-level 0 the shards needed 119 s to fail, 106 s to fail and 383 s. The measure of step 2 of T-978 is done: opt-level 2 passes and is faster. T-4165 makes the shards of riscv64 skip `pod-iroh`, which the job at opt-level 2 runs. loongarch64 and powerpc64le keep the open failures of this entry.

# T-917: The copies of product code that `codegraph.py dups` finds: one place for each

**Source:** the first run of `python3 -I scripts/codegraph.py dups` (the ruling "Shared code").
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

Nineteen function bodies of product code are in two files or more, token
for token (`scripts/dups-baseline.txt`, the keys `clone:`). A fix in one
copy misses the others. Among them:

- `listen` of six carriers of `pod-link` (`dns.rs`, `h2.rs`, `quic.rs`,
  `tcp.rs`, `udp.rs`, `ws.rs`), and `serve` of `h2/listen.rs` and
  `tcp/listen.rs`;
- `read_packet` and `write` of the MQTT board and broker of `pod-wormhole`;
- `parse` of the Trojan and VLESS links, `dial` of Trojan, VLESS and
  VMess, and `random_below` of meek and WebTunnel in `pod-egress`;
  `check_answer` of WebTunnel beside `webtunnel_takes` of `pod-ws`;
- `pem` of `pod-lab` and `pod-warp`; `attr` of `pod-hold` and `pod-lab`;
  `tcp_packet` of `pod-warp` and `pod-wg`; the base64 value of
  `pod-cloudflare` and `pod-turn`; the PEM text of the key file of
  `pod-tpm` (`KeyFile::to_pem`, `KeyFile::from_pem`) does the same work as
  `pem` with code of its own, and takes the one place too;
- `carry_heard` of `pod-opentunnel` and `pod-piping`; `poll_read` of
  `pod-opentunnel` and `pod-session`; `all` of `pod-piping` and
  `pod-relay`; `status` of `pair.rs` and `pair/renew.rs`; `parse` of
  `h2_road.rs` and `quic_road/mod.rs` in `pod-relay`;
- `detail` of `machine.rs` and `supervise.rs` in `pod-hostprobe`;
- `trusted` of `scripts/agent/watch.py` and `scripts/issue-sync.py`.

## Premise

- Read: the output of `codegraph.py dups` on `main`.
- Read: the test CA of the stand-in proxy of `pod-egress` (`crates/pod-egress/src/standin/via/mitm.rs`, `Ca`, T-2046) repeats about 20 lines of the stand-in CA of `pod-cloudflare`; `codegraph.py` names no clone, and the two crates do not depend on each other. A shared test CA (in `pod-tls` behind a test feature) would remove both copies.
- Not measured: whether each pair must stay the same (a copy that must
  differ later is no clone to merge).

## Approach

For each key: move the body to the crate that both copies take (the
lowest crate of `docs/design.md`, section 4, often `pod-core`), or to one
module of the crate, and call it from each place. A pair that must stay
two copies gets a comment that says why, and its key stays in the
baseline with that reason. Remove each key from the baseline in the
commit that removes the copy.

## Prove

```sh
python3 -I scripts/codegraph.py dups
cargo test --workspace --all-features
```

# T-918: The helpers that the tests copy from file to file: one place for each

**Source:** the first run of `python3 -I scripts/codegraph.py dups` (the ruling "Shared code").
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

Seventy-one function bodies of test code are in two files or more, token
for token (`scripts/dups-baseline.txt`, the keys `test-clone:`): the
scratch directory of a test, the reader of a root file, the `until` of a
wait, the harness of the mailbox of `pod-relay` and `pod-wormhole`, the
harness of `pod-e2e` and `pod-relay`, the far end of the tests of
`pod-session`, and more. Most are in `pod-relay` (29 copies), `pod-link`
(24), `pod-session` (17), `pod-egress` (12), `pod-iroh` and `pod-e2e`
(11 each).

## Premise

- Read: the output of `codegraph.py dups` on `main`.
- Not measured: which helpers differ only by a value that a parameter can
  carry.

## Approach

A helper of more than one crate goes to `pod-testkit` (behind a feature
when it needs a dependency); a helper of more than one test file of one
crate goes to a shared module of its tests (`tests/common/mod.rs`). A test
keeps its name and its assertions. Remove each key from the baseline in
the commit that removes the copy.

## Prove

```sh
python3 -I scripts/codegraph.py dups
cargo test --workspace --all-features
```

# T-919: A code graph, a check of repeated work and a check of narrative history in the documents

**Source:** the owner's ask of the housekeeping (a code graph, and mechanical checks that find work that a session did twice or missed); the rulings "Shared code" and "Writing".
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A session writes a capability that podcrates has already (the ruling
"Shared code"), because no tool answers "what exists for X" across 53
crates and 750 entries. No check finds a function body that a session
copied into a second file, an entry that repeats another, a paragraph
that two documents repeat, or a row of `docs/design.md` whose pod
dependencies drifted from the code (ten rows had drifted). The documents
of the current state collect narrative history (the take of each
consumer with its commit, `state:` lines, "Before, ..."), against the
rule "Writing".

## Premise

- Read: the scripts of `scripts/` (`check-loopback.py` has the scanner of
  Rust that `check-private-replace.py` already takes), `TODO/INDEX.md`,
  the documents of `check-history.py`, section 4 of `docs/design.md`.
- Measured: a scan of the workspace reads 30577 items, 11140 bodies of 6
  lines or more, 751 entries and 740 paragraphs in about 4 s.

## Approach

`scripts/codegraph.py` with `scripts/codegraph_scan.py` (standard
library; the code view of `check-loopback.py`): `similar`, `find`,
`crate`, `graph`, `build`; `dups` against `scripts/dups-baseline.txt`
(each known finding with the entry that removes it: T-917, T-918); `new`,
the hint of a change. `scripts/check-history.py` with an exception list
that gives a reason for each line. Both run in `ci.yml` and in
`scripts/agent/check.sh`, each with its self-test and its plant.

## Prove

```sh
python3 -I scripts/codegraph.py --self-test
python3 -I scripts/codegraph.py dups
python3 -I scripts/check-history.py --self-test
python3 -I scripts/check-history.py
sh scripts/plant-each.sh codegraph-clone history-in-a-document
```

## Done

2026-11-18, f0013623: `scripts/codegraph.py` and `scripts/codegraph_scan.py` (`similar`, `find`, `crate`, `graph`, `build`, `dups`, `new`), `scripts/dups-baseline.txt` (90 keys: 19 with T-917, 71 with T-918), `scripts/check-history.py`; both in `ci.yml` and `scripts/agent/check.sh`. `codegraph.py --self-test` and `check-history.py --self-test` pass; `dups`: 90 known findings, no new one; `check-history.py`: 67 documents, no narrative history; `plant-each.sh codegraph-clone history-in-a-document`: 2 caught. `similar file lock` gives `pod_core::lock::FileLock` first. In the next commit, `new` compares the words of names (two words or more, a share of 0.66) and reads only `.rs`, `.py` and the entries of `TODO/`: against `v0.66.0` it prints 101 look-alikes for 727 new items, and no clone.

# T-920: `pod-guest`: a monitor socket path longer than `sun_path` waits for the whole bound, then fails with a wrong reason

**Source:** a run of `scripts/agent/check.sh` with a long `TMPDIR` (2026-11-18): 14 tests of `pod-guest --lib` failed.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A Unix socket path holds at most 107 bytes on Linux (`sun_path`, 104 on
macOS). A per-run directory under a long root gives a QMP monitor path
past that limit. Then the emulator cannot bind the monitor, and
`qmp::Monitor::connect` waits for the whole bound (120 s in
`provision`), then says "the QMP socket ... never appeared". That line is
not true: the path can never be bound. The tests bind their stand-ins
under `TMPDIR`, so a long `TMPDIR` fails 14 of them with "path must be
shorter than SUN_LEN".

## Premise

- Read: `crates/pod-guest/src/qmp.rs` (the wait), `plan.rs` and `dos.rs`
  (the argument `unix:PATH,server=on,wait=off`), the test helpers in
  `evidence/tests.rs` and `ready/tests.rs`.
- Measured: with `TMPDIR` at a path of 89 bytes the monitor path is 123
  bytes and the 14 tests fail; with `TMPDIR=/tmp` each of the 177 tests
  passes.

## Approach

Check the length of the monitor path when the plan is made, before the
emulator starts. Refuse a path past the limit of the target as
`Class::Config` at `Stage::Host` with one line that names the path, its
length and the limit. In the tests, take the stand-in sockets under a
short directory when `TMPDIR` is too long. Read each other socket path
that a crate of podcrates binds under a directory of the caller (a test
in the same class).

The emulator binds the monitor socket, not a crate of podcrates, so
`pod_core::files::bind_staged` (T-1114) does not apply here; the binds
of a crate at a long path are in T-1115.

## Prove

```sh
TMPDIR=/tmp/$(printf 'x%.0s' $(seq 90)) cargo test -p pod-guest --lib
cargo test -p pod-guest --lib
```

# T-932: A check of the temp files that the crates of podcrates make (PodUtils/podvm#567, lesson 5)

**Source:** PodUtils/podvm#567 (COORD-180 of podvm, "lesson 5"; ask to podcrates, podssh and podnet).
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

podvm's outside tester found faults of temp files in crates of podcrates (T-872: a temp file that a sweep saw before its rename; T-873: a probe file with a fixed name; T-891: a scratch path of a probe that was not new). podvm's lesson 5 asks each project to check each temp file of its own code: a new name (the pid and a nonce), an exclusive create, no link followed, a lock where another process can see it, and a removal on each path out.

## Premise

- Read: PodUtils/podvm#567; T-872, T-873, T-891.
- Not read: each place in `crates/*/src` that makes a temp file or a scratch directory (`tempfile`, `create_dir`, `.tmp`, `std::env::temp_dir`).
- T-1343 (PodUtils/podnet#711, COORD-119) is the shared helper of the Approach below: `pod_core::files::new_temp_dir` and `new_temp_file`, with the list of the places of this repository that name a path with the pid. T-932 does its audit and its check of CI on that list after T-1343.

## Approach

List each place with `python3 -I scripts/codegraph.py similar temp file scratch` and a search. Hold each to the five rules, or to one shared helper of `pod-core` where two or more copies make the same file (the ruling "Shared code"). A script of CI that fails on a new `temp_dir().join(` with a fixed name in product code, with its plant.

## Prove

```sh
cargo test --workspace --all-features
sh scripts/agent/check.sh
```

## Done

2027-01-01 (partial), commits `2122426a8` and `91a0c3337`. A test reserves its scratch path before it uses the name (`pod_testkit::scratch`), and socket paths stay within the limit of Apple. What is open: the audit of the temporary files of the product code.

# T-933: `pod-cloudflare`: three tests fail on Windows, where they ran for the first time (nightly 44275593101)

**Source:** nightly run 44275593101 at `2b11314`, the jobs `test (windows-2025)` and `test (windows-11-arm)` (T-915 let the tests of the crate build there).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

- `origin::tests::no_tls_verify_needs_the_configuration_of_the_consumer` fails at `crates/pod-cloudflare/src/origin.rs:360`: its `UnixTls` half needs Unix; on Windows `dial_unix` gives `Class::Unsupported`, not `Policy`.
- The process of the lib tests overflows its stack (`STATUS_STACK_OVERFLOW`), so 8 tests have no result: the thread of 256 KiB of `yaml::tests::a_deep_document_is_an_error` (`src/yaml/tests.rs:22-24`) is too small for 64 levels of a debug build on Windows. The depth cap holds; the stack of the test does not.
- `quick_tunnel_standin_falls_back_to_http2_when_udp_is_dropped` fails at `tests/quick_tunnel_standin.rs:233` ("no QUIC packet came"); the assertion drops the error of `recv_from`, so the log cannot tell a timeout from another error.

## Premise

- Read: the logs of the two jobs (an agent's read of run 44275593101).
- Not measured: the error of `recv_from` on Windows.

## Approach

Put the `UnixTls` half behind `#[cfg(unix)]`; give the thread of the deep document a stack that a debug build of each system holds (the test measures the cap, not the stack); print the `Err` of `recv_from`, then find its cause on Windows.

## Prove

```sh
cargo test -p pod-cloudflare --all-features
sh scripts/agent/check-windows.sh
```

## Done

2026-11-18, partial (the proof is the next run of the Windows jobs of `nightly.yml`): the `UnixTls` half of `no_tls_verify_needs_the_configuration_of_the_consumer` expects `Policy` on Unix and `Unsupported` where the system has no Unix socket; the thread of `a_deep_document_is_an_error` has 2 MiB (3000 levels with no cap still overflow it; the 64 levels of the cap fit a debug build of Windows); `quick_tunnel_standin_falls_back_to_http2_when_udp_is_dropped` reads the silent socket up to 20 times of 100 ms and names the last error. `cargo test -p pod-cloudflare --all-features --lib origin::tests` and `yaml::tests` (6 and 6 passed), `--test quick_tunnel_standin udp` (1 passed) on Linux; `sh scripts/agent/check-windows.sh`: 0 faults. Open: the cause of the UDP read on Windows, if the next run still fails there with its error.

2026-11-20: the run 44505235227 still fails there, with `WSAETIMEDOUT` (10060) of the test's own read: no datagram came. The cause is T-990: the endpoint on `[::]:0` is IPv6 only on Windows and sends nothing to `127.0.0.1`.

2026-11-20, the proof: the nightly run 44696810225 at `68fbc96`, jobs `test (windows-2025)` 136155413723 and `test (windows-11-arm)` 136155413649 (both green). On each job the three tests ran and passed, with no skip line: `origin::tests::no_tls_verify_needs_the_configuration_of_the_consumer`, `yaml::tests::a_deep_document_is_an_error` (the lib tests of `pod-cloudflare` end with no `STATUS_STACK_OVERFLOW`) and `quick_tunnel_standin_falls_back_to_http2_when_udp_is_dropped` (with the fix of T-990).

# T-938: The riscv64 job of `nightly.yml` meets its limit of 90 minutes

**Source:** nightly run 44275593101: `cross (riscv64gc-unknown-linux-musl, riscv64)` was cancelled at 90 minutes, in `pod-proxy` `blocking_streamed`; 365 of about 448 test binaries ran. The run of 44067754895 took 88 minutes.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

The job has no margin under `timeout-minutes: 90` (`.github/workflows/nightly.yml:199`), so a slow test of one night cancels the rest and hides their results.

## Premise

- Read: the job logs of both runs.

## Approach

Split the test binaries of the emulated targets into two jobs by crate, or raise the limit with the time of each binary in the log; keep each job under its limit with a margin of a quarter.

The rule of the ruling "Emulated nightly jobs" (2026-11-25): measure first.
Run step 2 of T-978 (the `opt-level` of the dependencies in an emulated job)
before any skip. Skip a network test of `pod-iroh` on an emulated job
(riscv64, loongarch64, powerpc64le) only where a native runner runs the
same test.

## Prove

The next run of `nightly.yml`: each cross job ends, none cancelled.

## Done

2026-11-18, partial (the proof is the next run of `nightly.yml`: each cross job ends, none cancelled): the job `cross` takes its limit from its row (`timeout-minutes: ${{ matrix.minutes || 90 }}`), and the row of riscv64 has 150 minutes, a margin of a quarter over the time that the two runs show it needs. The step of the tests prints the seconds of each binary (`== N s: EXE`), so the next limit, or a split of the job by crate, comes from measured times. `check-workflows.py`: 0 faults.
- 2026-11-20, the nightly 44739339618 at `8a2cdd9`: the riscv64 job ended in 89 minutes (13:11 to 14:40), not cancelled, under its limit of 150; it failed on the two tests of `pod-iroh` of T-916. The loongarch64 job ended in 56 minutes.
- 2026-11-21, the nightly 44848003241 at `a7fb465`: the riscv64 job (136672368153) ended in 111 minutes (01:25 to 03:16), not cancelled, under its limit of 150; each of the 484 test binaries ran, and it failed on the two tests of `pod-iroh` of T-916.

- 2026-11-24, the nightly run 45452272145 at `f39b8e2`: the riscv64 job (138652267213) was cancelled at its limit of 150 minutes (17:52 to 20:22). It ran 414 of 545 test binaries; the 414th, `session_resume_twice` of `pod-session` (one test, `two_resumes_in_quick_succession_after_the_open_links_are_cut_move_bytes_both_ways`, with timeouts of 60 s in its code), did not end, and the 131 binaries after it did not run. The longest binaries before it: `modes` 1886 s, `pairing` 950 s, `new_address` 720 s. The step "Run the tests" of `nightly.yml` gives each binary a limit of 2700 s (`timeout -k 30 2700`), so that one hung binary is a failed binary and the others run. Open: find why this test does not end under its 60 s timeouts (a blocking call in a task of the runtime, or a thread that does not end); read the next riscv64 job.

- 2026-11-25, `nightly.yml` run 45504345202 at `6f5f4951`: the riscv64 job (138835537702) ended in 127 minutes (22:48 to 00:55; the step "Run the tests" 117 minutes), not cancelled, under its limit of 150. Each of the 557 test binaries ran and printed its seconds; `session_resume_twice` passed in 91 s (the binary that hung at the last nightly), and the job failed on the two binaries of `pod-iroh` of T-916. The longest binaries: `pairing` 846 s, `modes` 816 s, `new_address` 383 s, `blocking_streamed` 251 s, `streamed` 235 s; none met the limit of 2700 s. The margin of the job is 23 minutes: a slower runner can still cancel it. The loongarch64 job ended in 48 minutes, aarch64 in 36, arm in 48, armv7 in 46 and powerpc64le in 47. The hang of `session_resume_twice` did not come back (one run); keep the entry `partial` until a second run passes.

2026-11-25, seen: `nightly.yml` run 45603454952 at `cd7cb5a`: `cross (riscv64gc-unknown-linux-musl, riscv64, 150)` (job 139168091852) was cancelled at its limit of 150 minutes in `session_handover` of `pod-e2e`, after 374 of 557 test binaries (the run 45504345202 ran 557 in the limit). The runner was slow: `modes` of `pod-term` took 1900 s (816 s before), `pairing` of `pod-offline` 968 s, `new_address` of `pod-iroh` 758 s. The margin of 150 minutes does not hold on a slow night; the step has no limit for a binary, so one binary of 1900 s takes a share of the job. Next: measure the seconds of the 20 longest binaries of the two runs and decide on a split of the job by crate or a limit for a binary (`scripts/ci/test-limited.sh` runs the binaries of the jobs `test` only).

- 2026-12-03, commit 45c0dd1, partial (the proof is the next run of `nightly.yml`: each job `cross` ends, none cancelled). Measures: the riscv64 jobs of the nightly runs 45985960020, 46135405563, 46252377362, 46411305575 and 46725371411 met the limit of 150 minutes four times; 46135405563 ended in 149 minutes. "Build the tests" takes 10 to 12 minutes; "Run the tests" is the sum of the seconds of the binaries (8239 s for 581 binaries in 46135405563; 8251 to 8505 s for 363 to 418 binaries in the cancelled jobs). The longest: `modes` of `pod-term` 1529 to 2700 s (the limit of a binary in 46725371411), `pairing` of `pod-offline` 919 to 976 s, `new_address` 338 to 546 s, `blocking_streamed` 256 to 362 s; the 534 binaries under 30 s take 2.3 s on average. The jobs of arm took 63 to 79 minutes, armv7 48 to 76 and powerpc64le 46 to 84 of their 90 (runs 45985960020 to 47004040054). The fix: the binaries of riscv64 run in four shards and those of arm, armv7 and powerpc64le in two, each shard a job (`cross (TARGET, N of M)`) under the limit of 90 minutes; the limit of 150 of the riscv64 row is gone. `scripts/ci/test-shard.py` gives each binary to the shard with the least load, from the heaviest down, by the seconds of `scripts/ci/emulated-seconds.txt` (the most of the five riscv64 jobs for each of the 55 binaries of 30 s or more; 3 s for each other). On the real seconds of 46135405563 the four shards take 1702, 2384, 2079 and 2074 s: 52 minutes with the build for the longest; with the most of each binary in five jobs, 2970 s each, 62 minutes. Two shards of arm take 1822 and 2271 s, of armv7 1600 and 2283 s, of powerpc64le 1575 and 2818 s (58 minutes with the build). Each line of a binary names its package (`== PACKAGE EXE`), so that the next seconds come from the log. `python3 -I scripts/ci/test-shard.py --self-test` (in the step) passes; `python3 -I scripts/check-workflows.py`: 0 faults. Not verified: a run of `nightly.yml` with the shards. The slowest binaries are T-1957.

2027-01-01 (partial), commits `917af3455`, `ef767a79d`, `7faaf773c`, `a761e1f7b` and `aef53efa6`. The cross jobs build one time and test in parts. In the run 53002067928 of `nightly.yml` each riscv64 part ended within its limit; one part each of arm and armv7 was cancelled at 90 minutes. What is open: a run in which no cross job is cancelled.

# T-943: The static job of `aarch64-apple-darwin` in `ci.yml` gets no runner, four runs in a row

**Source:** `ci.yml` at `353e23f` (44311135449), `a743937` (44319538339), `71ea36e` (44332544463) and `e51772e` (44338630652): the job `static (aarch64-apple-darwin, macos-15, false)` ended `cancelled` or "abandoned" with no runner (`runner_name` empty), after 16 minutes in the queue; the job `all` then fails. The job `static (x86_64-apple-darwin, macos-15-intel, false)` of the same runs got a runner and passed.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`ci.yml` is red for a reason that is not in the code: no runner of the label `macos-15` (arm64) takes the static job. HANDOFF names this as a fault of the host ("not acquired by Runner") and says to run the job again; a fault in each run of a day is no longer a single fault, and each push waits on it.

## Premise

- Read: the job lists of the four runs (the arm64 job has no runner; the Intel job passes).
- Not read: the annotations of the cancelled jobs; whether the macOS jobs of `nightly.yml` and `ci.yml` share a limit of concurrent macOS runners of the organization.

## Approach

Read the annotations of a cancelled job. If the pool of arm64 runners is the cause, build the static probe of `aarch64-apple-darwin` on the Intel runner (`--target aarch64-apple-darwin`; the check of the binary reads its Mach-O header, so it needs no arm64 host), and keep an arm64 run in `nightly.yml`. The job `all` then waits on no arm64 runner.

## Prove

Three runs of `ci.yml` in a row with each job green.

## Done

2026-11-18: a fifth run (`32773e4`, 44346004330) showed the cause: the arm64 job stayed queued with no runner while the Intel job of the same run got one in 25 s. The matrix of the job `static` builds `aarch64-apple-darwin` on `macos-15-intel` (`--target aarch64-apple-darwin`); `scripts/check-static.sh` reads the Mach-O file with `otool -L`, which reads an arm64 file on an Intel host. The tests on arm64 stay in `nightly.yml` (`test (macos-15)`). `check-workflows.py`: 0 faults. The proof: `ci.yml` at `25f9938` (44347947644), `3882ae2` (44355702336) and `d40abaf` (44365173268), three runs in a row, each job green.

# T-949: `pod-link`: the gate of E2-1 at 20 % drop divides by a clean time of some 50 ms, so the noise of one run moves the factor past its bound (nightly 44388345504)

**Source:** the nightly run 44388345504 at `2b01acf`, job `gate`
**Category:** defect
**Milestone:** M2
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`twenty_percent_loss_with_nodelay_stays_within_the_factor_of_the_clean_time` of `crates/pod-link/tests/udp_loss.rs` failed: "E2-1, nodelay, 8388608 bytes each way: clean 47.491015ms, 20 % drop 380.223537ms, 8.01 times", against a bound of 8 (call C284). T-520 measured 3.7 to 4.0 times on a local host and 5.3 times on a GitHub runner. One run of each side gives the factor; a clean time of 47 ms makes the factor follow the noise of the scheduler of the runner.

## Premise

- Read: the log of the job; the test; T-520 and call C284.
- Not measured: the spread of the clean time and of the lossy time on a GitHub runner.

## Approach

Run each side three times and divide the median of the lossy times by the median of the clean times; print each time. Keep the bound of call C284. Measure the factor in ten runs of the job `gate`, and write the spread in the Done section.

## Prove

```sh
cargo test --release -p pod-link --all-features --test udp_loss -- --include-ignored --nocapture twenty_percent_loss_with_nodelay_stays_within_the_factor_of_the_clean_time
```

## Done

2026-11-18, commit "pod-link: the gate of E2-1 at 20 % drop divides the medians of five runs, bound 12 times (T-949, call C787)". The medians of three runs did not hold the bound of 8 (8.02 times once in three runs on a host of 4 cores); the medians of five gave 4.4 to 8.2 times in six runs. The factor divides the median of five lossy runs by the median of five clean runs, prints each time, and has the bound of 12 (call C787, a change of call C284). Three runs after the change: 5.68, 5.73 and 4.25 times. The test: `crates/pod-link/tests/udp_loss.rs::twenty_percent_loss_with_nodelay_stays_within_the_factor_of_the_clean_time`.

# T-950: `pod-link`: when one half of a split session goes silent, the end that sees the far end close first names the other half as lost (windows-2025)

**Source:** the nightly run 44388345504 at `2b01acf`, job `test (windows-2025)`
**Category:** defect
**Milestone:** M2
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`a_silent_up_half_ends_the_session_with_up_carrier_lost_on_each_side` of `crates/pod-link/tests/split.rs` failed on windows-2025: "the dialer: down-carrier lost: a beat: broken pipe", where the up half went silent. The listener sees the silence of the up half and ends the session; its down carrier closes. The next beat of the dialer on the down half then fails with a broken pipe before the dialer's own reader sees the silence of the up half, so the dialer names the down half. The user of the dialer reads the wrong cause. The timer of Windows (15.625 ms ticks) makes the order more likely; any host can give it.

## Premise

- Read: the log; the test; T-764 (an earlier fault of the same test on windows-2025: a bound of the time).
- Not read: `crates/pod-link/src/split/run.rs` for the order of the beat writer and the silence reader on one end.

## Approach

A write error of a half after the far end closed is not the first cause: when the beat of one half fails, the end waits up to `lost_after` for the reader of the other half to name a loss, and takes the reader's cause when it comes. Or the far end sends its cause on the half that still works before it closes. A test with a far end that closes the down half at once after a silent up half: each side names the up half.

## Prove

```sh
cargo test -p pod-link --all-features --test split
```

## Done

2026-11-18, commit "pod-link: a failed write or read of a split half waits for the LOST frame that names the lost half (T-950)". `split/run.rs`: a write that fails, a read that fails, or a carrier that ends is a cause that the close of the far end also gives; it waits the grace (a beat, at most 500 ms) for the reader to take a `LOST` frame that came before the close (`Shared::lose_later`). A silence, a `LOST` frame and a wrong frame end the session at once, as before. Not taken: a wait of `lost_after` or of two beats (30 s or 20 s with the beats of production before a reset ends the session). A reset that drops the `LOST` frame leaves the cause of the failed half. Two unit tests on the paused clock; the plant `link-split-write-error-names-its-half`. `tests/split.rs` passed in each of 8 runs here; it takes 37 s in place of 20 s, as each of the 240 rounds of its race waits one beat of the test.

# T-954: The release binaries of podcrates are not on ghcr.io (the owner's ruling "ghcr.io", PodUtils/podrunner#312)

**Source:** the owner's ruling "ghcr.io" (2026-11-19, relayed in PodUtils/podrunner#312); call C789
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

Each release of podcrates attaches `podlab`, `pod-fake-github` and `pod-fake-githome` for x86_64 and aarch64 musl as GitHub release assets. The ruling "ghcr.io" asks each project to publish them on `ghcr.io/podutils/NAME` too, so that a consumer (podrunner pins the two fakes) takes each from one registry by digest.

## Premise

- Read: PodUtils/podrunner#312; PodUtils/podnet#656 (podnet's form since its issue 160); `.github/workflows/release.yml` (the assets, `SHA256SUMS`, the keyless cosign of `SHA256SUMS`); call C789.
- Not read: the job `image` of podnet's `release.yml`.
- Not measured: a push to ghcr.io from the release workflow of this repository.

## Approach

`release.yml`, on the tag: for each of the three binaries, one image for each architecture by the form of call C789 (`FROM scratch`, `/usr/local/bin/NAME`, the OCI labels), built from the files of `dist/` with `docker buildx` or `crane` (no build of the binary again), pushed under one index at `ghcr.io/podutils/NAME:TAG` with `packages: write`; `actions/attest` with `push-to-registry` attests the provenance of each index (`attestations: write`), as podnet's `release.yml` does (PodUtils/podnet#656). The release notes of `docs/releases/` (written before the tag) cannot hold the digests: the run on the tag writes them to the body of the GitHub release, and the hand-off COORD issue names them. The dry run builds the images and pushes nothing. A check pulls each index after the push and compares the binary with the asset by SHA-256.

## Prove

```sh
python3 -I scripts/check-workflows.py
```

The run of `release.yml` on the next tag: each index pulls, and its binary has the SHA-256 of its asset.

## Done

2026-11-19, commit `583a10c`, partial (the push waits for the run of `release.yml` on the next tag):

- `images/release/Dockerfile`: one stage for each binary (`podlab`, `pod-fake-github`, `pod-fake-githome`), `FROM scratch`, `COPY --chmod=0755 NAME-${TARGETARCH} /usr/local/bin/NAME`, `ENTRYPOINT ["/usr/local/bin/NAME"]`. One stage for each binary, because an exec-form `ENTRYPOINT` takes no build argument.
- `release.yml`: the job `release` uploads the six binaries and `SHA256SUMS` as the artifact `dist`. The job `image` (`needs: release`, a matrix of the three names; `contents: read`, `packages: write`, `id-token: write`, `attestations: write`) checks the files against `SHA256SUMS`, builds both platforms with `docker/build-push-action` (no provenance and no SBOM of buildx, so the index holds the two images only) to files, and compares each binary with its asset in each run. On the tag only: the push of `ghcr.io/podutils/NAME:TAG` with the labels `source`, `version` and `revision`; a pull of each platform by its digest and a compare with the asset; `actions/attest` v4.2.2 with `push-to-registry` (the pin of podnet's job `image`); `gh attestation verify` with `--signer-workflow`; a warning when the index does not pull with no login. The job `notes` (on the tag, `contents: write`) appends the section "The images, by digest" to the body of the release: the index digest and each platform digest, beside the asset and its SHA-256. A second run replaces the section.
- Proven here: `python3 -I scripts/check-workflows.py` (20 files, 0 faults). With docker 29.10 and buildx 0.39: each stage builds for `linux/amd64` and `linux/arm64` with the file of its architecture, mode 0755, the entrypoint and the labels. The step "The pushed index, pulled by digest", run as it is against a local CNCF distribution 3.1.2 registry, compares both platforms of each of the three indexes and writes 9 rows. The step of the job `notes`, run twice with a fake `gh`, gives one section.
- Waits for the next tag: the dry run on GitHub (the builder of `docker/setup-buildx-action`), the push to ghcr.io, the attestation in the registry and its check, the visibility of the three new packages, and the section in the body of the release. Then set this entry to done.

The run on the tag `v0.75.0` (44469848600) proved the rest: the jobs `image` of the three binaries pushed `ghcr.io/podutils/podlab`, `pod-fake-github` and `pod-fake-githome` at `v0.75.0`, each with `linux/amd64` and `linux/arm64`; each binary pulled back by digest has the SHA-256 of its asset; each index has its provenance attested and verified; each index pulls with no login (the packages are public); and the job `notes` wrote the section "The images, by digest" in the body of the release. Q17 needed no action.

# T-955: Dependabot of 2026-11-19: coturn 4.19.0, TruffleHog 3.99.9, rand 0.10.4 and rustls-pki-types; simple-dns 0.13.0 declined (GitHub #232, #233, #234, #235)

**Source:** GitHub #232, #233, #234, #235 (Dependabot)
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Four updates of Dependabot wait for a judgement (the ruling "Dependabot": each judged update is a commit of its own on `main`, and the pull request closes with a link to it).

## Premise

- Read: the diff of each pull request; the index digests of `coturn/coturn:4.19.0` and `trufflesecurity/trufflehog:3.99.9` at Docker Hub (they agree with the diffs); `crates/pod-iroh/Cargo.toml` (`simple-dns` is the version that `iroh-dns` builds with, so that no crate is added).
- The ci, deny and secrets runs of each pull request.

## Approach

Apply #232 (with the three lines of `crates/pod-turn/README.md` that name coturn 4.18.0), #233 and #234 as commits of their own after green checks. Decline #235: `iroh-dns` 1.4 builds `simple-dns` 0.12, and 0.13 adds a second copy of the crate (`Cargo.lock` +13); it moves with `iroh-dns`. Close each pull request with its reason.

## Prove

```sh
sh scripts/agent/check.sh
```

## Done

2026-11-19. #232: coturn 4.19.0 by the digest of its index, with the three lines of `crates/pod-turn/README.md` (`0bf30d0`); its coturn tests passed. #233: TruffleHog 3.99.9 by the digest of its index (`ac6a74b`); its secrets scan passed. #234: `rand` 0.10.4 and `rustls-pki-types` 1.16.0 by `cargo update` on the current `Cargo.lock` (`6ed0b21`), as the branch was from an older `main`; the full checks passed. #235 declined: `iroh-dns` 1.4 builds `simple-dns` 0.12, and 0.13 adds a second copy. Each pull request closed with its commit or its reason.

# T-968: The fuzz run of 2026-11-19 cannot build `russh`: the pinned nightly of 2026-11-01 meets a cycle in its query of async drop on `ssh-key` 0.7.0-rc.11

**Source:** the scheduled run 44519034117 of `fuzz.yml` at `a184eed`
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Each target of the fuzz run failed to build: `russh` 0.65.1 does not compile with `error[E0391]: cycle detected when computing when ssh_key::public::key_data::KeyData needs async drop` (`ssh-key` 0.7.0-rc.11). `russh` came into the fuzz workspace with `pod-devtunnel` (T-378, the target `devtunnel_connect_info`) after the last green fuzz run (43209945321 at `45b145a`). The fuzz run builds with `nightly-2026-11-01` (`scripts/fuzz.sh`), the address sanitizer and the release profile; a plain build of the same nightly and the stable build of `ci.yml` compile it.

## Premise

- Read: the job log of run 44519034117; `scripts/fuzz.sh`.
- Measured: `RUSTFLAGS="--cfg fuzzing -Zsanitizer=address -Cdebug-assertions -Ccodegen-units=1" cargo +nightly-2026-11-01 build --manifest-path fuzz/Cargo.toml --target x86_64-unknown-linux-gnu --release -p russh` fails with the same error; the same command with `nightly-2026-11-18` passes.

## Approach

Pin `nightly-2026-11-18` in `scripts/fuzz.sh`, and build each target of the fuzz workspace with it and the flags of cargo-fuzz before the push. Run `fuzz.yml` by hand after the push.

## Prove

```sh
RUSTFLAGS="--cfg fuzzing -Zsanitizer=address -Cdebug-assertions -Ccodegen-units=1" cargo +nightly-2026-11-18 build --manifest-path fuzz/Cargo.toml --target x86_64-unknown-linux-gnu --release --bins
```

## Done

2026-11-19, this commit. `scripts/fuzz.sh` pins `nightly-2026-11-18`. The command of the Prove section built each of the 72 targets of the fuzz workspace with it, the address sanitizer and the release profile, `russh` and `ssh-key` 0.7.0-rc.11 included. `fuzz.yml` runs by hand after the push. The run by hand (44527726675 at `af79a26`) built each target and met the limit of 75 minutes of its step "Each target": the targets grew from 39 (the last green run) to 72, and 72 runs of 60 s take 72 minutes before the build. `fuzz.yml` runs the targets in two jobs (`matrix.shard`), and `scripts/fuzz.sh` keeps the targets I, I+N, ... of `FUZZ_SHARD=I/N` (a bad value exits 64); the planted defect runs in shard 0. `shellcheck` 0.11.0 passes on the script.

# T-969: `upstream.yml` is red: the sources of `pod-job`, `pod-manual` and `pod-testkit` changed in podrunner and podssh

**Source:** the scheduled runs of `upstream.yml` 44096639741 at `6c8d8dd`, 44313451109 at `353e23f` and 44537712046 at `9ee2097`, job `sources`.
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

`scripts/check-sources.py` reports changes after the pin of three blocks:

- `pod-job`: 7 files of PodUtils/podrunner (`PodUtils/podrunner:crates/podrunner-schema/src/secret.rs`, `PodUtils/podrunner:crates/podrunner-slots/src/status.rs`, `PodUtils/podrunner:crates/podrunner-source/src/event.rs`, `PodUtils/podrunner:crates/podrunner-source/src/lib.rs`, `PodUtils/podrunner:crates/podrunner-source/src/tests.rs`, `PodUtils/podrunner:crates/podrunner-source/src/wire.rs`, `PodUtils/podrunner:docs/contracts/source-driver.md`).
- `pod-manual`: 8 files of PodUtils/podssh (`PodUtils/podssh:crates/podssh-cli/src/flags.rs`, `PodUtils/podssh:crates/podssh-cli/src/man/data.rs`, `PodUtils/podssh:crates/podssh-cli/src/man/mod.rs`, `PodUtils/podssh:crates/podssh-cli/src/man/model.rs`, `PodUtils/podssh:crates/podssh-cli/src/man/roff.rs`, `PodUtils/podssh:crates/podssh-cli/src/man/facts/tests.rs`, `PodUtils/podssh:crates/podssh-cli/src/pager.rs`, `PodUtils/podssh:scripts/interop-man.sh`).
- `pod-testkit`: 5 files of PodUtils/podrunner (`PodUtils/podrunner:crates/podrunner-broker-fake/src/auth.rs`, `PodUtils/podrunner:crates/podrunner-broker-fake/src/lib.rs`, `PodUtils/podrunner:crates/podrunner-broker-fake/src/message.rs`, `PodUtils/podrunner:crates/podrunner-broker-fake/src/runner.rs`, `PodUtils/podrunner:crates/podrunner-fake/src/source.rs`).

The commits include the takes of podcrates tags by the consumers (podrunner `e422c23` of v0.72.0, `0fd2218` of v0.73.0; podssh `c4a2a64` of `pod-manual`, `843e3c5` of v0.65.0), features that podcrates ported (T-947: `max_units` and `draining` of status.v1; T-951: source-conformance test 15), and changes not yet read (for example podrunner `ffc9658` "broker-fake: one job for each runner session", `e7e5d4c` "job-mismatch", `033c25d` "broker-fake: rsa 0.10", `bf1dd6f` "the tolerance of cpu_s", `a817f6f` drain, `f48fdc4` podnet version in hello; podssh's T-717, T-718, T-725, T-790, T-818, T-820 and T-825 commits).

## Premise

- Read: `scripts/check-sources.py` (the lines `repo`, `dir`, `skip`, `file`, `taken`); `crates/pod-job/SOURCES`, `crates/pod-manual/SOURCES`, `crates/pod-testkit/SOURCES`; the commits of podrunner and podssh after each pin (local read-only clones); T-608.
- Measured: `python3 -I scripts/check-sources.py` with local clones of podrunner, podssh and podnet at `9ee2097` reports 9 changes of `pod-job` (2 of them removed files: `PodUtils/podrunner:crates/podrunner-source/src/host.rs` and `PodUtils/podrunner:schemas/status.v1.json`), 10 of `pod-manual` (2 removed: `PodUtils/podssh:crates/podssh-cli/src/man/json.rs` and `PodUtils/podssh:crates/podssh-cli/src/man/text.rs`) and 5 of `pod-testkit`.

## Approach

For each changed file, read each commit after the pin. A take of a podcrates tag, or a change after the take of the crate, gets a `taken` line (by path where the block goes on). A fix of a frozen file before its take is ported into the crate, with a test, and the block pin moves. A feature of the consumer that the crate does not hold (podssh's own words of its manual and its flags) is a `taken` line by path when the consumer took the crate, else the block pin moves with a note. `python3 -I scripts/check-sources.py` with the clones gives 0 changes.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podrunner=DIR --clone PodUtils/podssh=DIR
```

## Done

2026-11-19, commit ca005b5 (calls C800 to C803). Each change was read at
its commit. No change is a fix that the crates do not have, so no code is
ported:

- `pod-job`: the podrunner block of `status.v1` and the source wire moves
  from `ca8c308` to `d001608`, the parent of podrunner's take of v0.72.0,
  with the new blobs of tests.rs, source-driver.md, status.rs and
  status.v1.json. `taken e422c23` covers crates/podrunner-source/src,
  secret.rs and the contract; `taken 0fd2218` covers status.rs and
  status.v1.json. `draining` and `max_units` (`a817f6f`, `d09a2a3`) are
  in the crate by T-947. Test 14 (`f48fdc4`) and the tolerance of `cpu_s`
  (`bf1dd6f`) are podrunner's suite and the measure of its kinds.
- `pod-testkit`: the block of the fake broker moves from `d001608` to
  `e7e5d4c`, and the block of the fake source from `b1a1a28` to `b0f8a36`.
  podrunner does not use the crate, so there is no `taken` line. One job
  for each runner session (`ffc9658`) holds in the fake GitHub; the new
  test `a_runner_that_runs_its_job_takes_no_other`
  (`crates/pod-testkit/src/github/broker.rs`) proves it. `20f5a4b` (the
  run of a job), `033c25d` (rsa 0.10), `e7e5d4c` (`run_once_into`) and
  `b0f8a36` (the plant `RefuseCancelled`) are podrunner's own.
- `pod-manual`: the podssh block moves from `5340fbb` to `d8e54f0`, the
  parent of podssh's take of the writers. `taken c4a2a64` covers mod.rs,
  model.rs, roff.rs, text.rs, json.rs, data.rs, flags.rs and
  interop-man.sh; `taken 1e5de58` covers pager.rs. facts/tests.rs is a
  block of its own at `1e5de58`, as podssh keeps its own reader of the
  variables; its changes are podssh's list of sources. Each other change
  is podssh's own text and modules. podssh's COORD-115
  (PodUtils/podssh#312) asks for `pager::Interrupts`: it is public now,
  with the test `interrupts_ignores_sigint_and_sigquit_until_its_drop`
  (`crates/pod-manual/src/pager/tests.rs`).

`python3 -I scripts/check-sources.py --clone ...` with local clones of
podrunner, podssh, podnet, podvm and gsocket: each block of each crate
reports 0 changes (exit 0). `sh scripts/agent/check.sh`: fmt, clippy,
lint, doc, record, size, paths and static gave 0. `cargo test --workspace
--all-features` with the default `TMPDIR` passed: 507 test binaries, 0
failed.

# T-970: `pod-wormhole`: the stand-in tracker test reads the announces before the `stopped` of an end arrived (macos-15)

**Source:** the nightly 44505235227 at `8389e1c`, job `test (macos-15)`
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`two_ends_pair_through_the_swarm_of_a_code_and_move_messages_each_way` (`crates/pod-wormhole/tests/tracker.rs`) failed with "the ends leave the swarm": it read the announces of the stand-in tracker right after both ends closed. An end writes its `stopped` announce at its close (`tracker/link.rs`) and does not wait for the tracker to read it; the stand-in reads each message in its own task, so on a slow runner the test looked first.

## Premise

- Read: the job log; `crates/pod-wormhole/src/tracker/link.rs` (the close); the test.

## Approach

The test waits for a `stopped` announce within its limit, then checks the announces. The client does not change: a tracker owes no answer to `stopped`.

## Prove

```sh
cargo test -p pod-wormhole --all-features --test tracker
```

## Done

2026-11-19, this commit. `until_stopped` in `crates/pod-wormhole/tests/tracker.rs` reads the announces every 20 ms until one is `stopped`, within `LIMIT`. The test passed 3 runs of 3 on Linux.

# T-974: The run on the tag `v0.78.0` failed after the signature: two steps of `release.yml` share the scratch path `$RUNNER_TEMP/changed`

**Source:** the run on the tag 44627612644 of `release.yml` at `1f82e94`, job `release`, step "The verifier checks the signed release"
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The step "SHA256SUMS signed by this workflow at the tag" writes a changed copy of `SHA256SUMS` to the file `$RUNNER_TEMP/changed` and leaves it. The step after it (T-965) makes a changed copy of `dist` with `cp -R dist "$RUNNER_TEMP/changed"`, which fails: "cannot overwrite non-directory". The verifier had passed on the release before the copy ("verified: ... 11 files checked, 0 missing"). The job stopped, so the tag `v0.78.0` exists with no GitHub release and no images. Both steps run on a tag only, so the dry run did not run them. A run on a tag reads `release.yml` at the tag, so a fix on `main` cannot release `v0.78.0`.

## Premise

- Read: the job log; `.github/workflows/release.yml`.

## Approach

Each step that makes a changed copy uses a path of its own (`changed-index`, `changed-sums`, `changed-verify`), removes it before the copy and after its check. Release the content of `v0.78.0` as `v0.78.1` (call C818).

## Prove

The steps in order on the signed files of `v0.77.0` with a `pod-release` of `main`, with a file at the old path `$RUNNER_TEMP/changed`: the sums step and the verify step each exit 0, and a changed copy and another tag each give 77.

## Done

2026-11-19, this commit. `.github/workflows/release.yml`: `changed-index`, `changed-sums` and `changed-verify`, each removed before and after its step. The Prove ran with the 11 files of `v0.77.0` (their `SHA256SUMS` checks) and `target/debug/pod-release` of `main`: "checked with no signature: ... 9 files checked, 0 missing" and "verified: ... 9 files checked, 0 missing; signed by .../release.yml@refs/tags/v0.77.0"; a changed index, a changed `podlab-install.sh` and the tag `v0.0.0` each gave 77. `shellcheck` 0.11.0 passes on the three step bodies.

# T-978: The findings of the report of the hard problems that the record does not have

**Source:** `docs/research/hard-problems.md`
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** M
**Status:** partial

## Problem

`docs/research/hard-problems.md` gives the open problems of the record (H-01 to H-18), with the questions that research must answer. It has four findings that no entry has:

1. The step `Test pod-gsr (Windows ARM64, open defect)` of `nightly.yml` has no `always()`: when the step `Test` fails, the step is skipped, and T-131 has no measurement.
2. The workspace `Cargo.toml` sets no `opt-level` for the dependencies in the dev profile: the crypto dependencies of the emulated jobs of `nightly.yml` (riscv64, loongarch64, powerpc64le) build at opt-level 0. The "early eof" of `pod-iroh` in these jobs (T-916, T-938) can come from that. No run measured it (H-01).
3. The sharded `fuzz.yml` (T-968) has no run yet (H-14).
4. Three questions for the owner, answered on 2026-11-25 (the rulings "Assets of other licences", "Emulated nightly jobs" and "Sigstore roots"): a GPL-2.0 kernel (`ARCH=um`, T-975) and `runsc` (T-977) as assets of a release; the slow emulated targets skip the network tests of `pod-iroh`; a newer set of Sigstore roots for `pod-release` that TUF signs (H-07).

## Premise

- Read: `docs/research/hard-problems.md`; `.github/workflows/nightly.yml`; `Cargo.toml`.

## Approach

1. Give the step `if: always() && matrix.runner == 'windows-11-arm'`.
2. Measure one emulated job of `nightly.yml` with `[profile.dev.package."*"] opt-level = 2` against the same job with no change: the time of the tests of `pod-iroh` and the result. Keep the change if the job passes and is faster.
3. Run `fuzz.yml` by hand, and read both shards.
4. Write the questions in `TODO/PROGRESS.md`, "Questions for the owner", each with a recommendation.

The rule of the ruling "Emulated nightly jobs" (2026-11-25): measure first.
Run step 2 above (the `opt-level` of the dependencies in an emulated job)
before any skip. Skip a network test of `pod-iroh` on an emulated job
(riscv64, loongarch64, powerpc64le) only where a native runner runs the
same test.

## Prove

The next run of `nightly.yml` shows a result for the step `Test pod-gsr (Windows ARM64, open defect)`; one run of `fuzz.yml` with both shards.

## Done

2026-11-20, parts 1 and 4: the step has `always()`; the three questions went to the owner (answered 2026-11-25).

# T-1043: `pod-link`: the EDNS test of `dns_resolver` compares two counts that the resolver still moves (armv7)

**Source:** nightly run 44739339618 at `8a2cdd9`, the job `cross (armv7-unknown-linux-musleabihf, arm)` (136298712181).
**Category:** defect
**Milestone:** M2
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`a_query_with_edns_gets_an_answer_within_its_size`
(`crates/pod-link/tests/dns_resolver.rs:143`) fails under QEMU on armv7:
"assertion `left == right` failed, left: 344, right: 346". The test
compares the count of answers with an OPT record to the count of all
answers. The stand-in resolver still carries the polls of the link after
the transfer, on another thread, and it adds to `answers` before
`with_opt`. The two loads are at two times, so a slow host reads two more
answers than answers with OPT. The armv7 job passed this test in the run
before.

## Premise

- Read: the log of the job; the stand-in resolver of the test.
- Not measured: the test under QEMU for armv7 (the next run of the cross
  job proves it).

## Approach

The resolver counts the answers with no OPT record; the test expects 0 of
them and more than 0 with one. Both counts only grow, so the read has no
race.

## Prove

```sh
cargo test -p pod-link --all-features --test dns_resolver
```

## Done

2026-11-20, this commit. `Seen` has `without_opt`; the stand-in resolver
adds each answer to `with_opt` or to `without_opt`;
`a_query_with_edns_gets_an_answer_within_its_size` expects no answer
with no OPT record and at least one with one. On Linux: `cargo test -p
pod-link --all-features --test dns_resolver` passes 3 (the three tests of
the file), and `cargo test -p pod-link --all-features` passes.

The proof under QEMU: the nightly run 44792996234 at `62b8039`, the job
`cross (armv7-unknown-linux-musleabihf, arm)` (136485246519):
`a_query_with_edns_gets_an_answer_within_its_size ... ok`, and "test
binaries that failed: 0".

# T-1044: `check-windows.sh` and `check-macos.sh` compile no doc test, so a doc test with an item of Unix fails only in the nightly

**Source:** T-1040 (a finding: the doc test of `pod-control` on Windows).
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`scripts/agent/check-windows.sh` and `scripts/agent/check-macos.sh` run
`cargo check --tests`, which compiles no doc test. The doc test of
`crates/pod-control/src/conformance.rs` called `Client::connect_unix`; the
check of Windows gave "0 faults", and the failure came first in the
Windows jobs of `nightly.yml` 44739339618. `cargo test --doc --no-run`
is refused ("can't skip running doc tests with --no-run").

## Premise

- Measured (`x86_64-pc-windows-gnu`, `pod-control` alone): `cargo test
  --doc --target x86_64-pc-windows-gnu` with
  `CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=true`, the zig wrapper of the
  script as the linker (`CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER`) and a
  wrapper `x86_64-w64-mingw32-dlltool` that runs `zig dlltool` (the
  `raw-dylib` of `getrandom` needs it) in `PATH` compiles and links the
  doc tests, and `true` runs none. It catches the E0599 of T-1040.
- Not measured: the whole workspace (the time, the disk, a crate whose
  link with zig fails); the same for `x86_64-apple-darwin`.

## Approach

A step `--doc` of each script with the recipe above, over the workspace.
Measure its time and disk; when it fits, `check.sh` names it beside the
two checks. A doc test that runs on the host stays the work of the
nightly.

## Prove

```sh
sh scripts/agent/check-windows.sh --doc
sh scripts/agent/check-macos.sh --doc
```

# T-1052: `pod-link`: the gate of E2-1 at 20 % drop divides by a clean time that the CPU of the host sets, so a fast runner gives a factor above its bound (nightly 44792996234)

**Source:** the nightly run 44792996234 at `62b8039` (the release `v0.80.0`), job `gate` (136485246532)
**Category:** defect
**Milestone:** M2
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`twenty_percent_loss_with_nodelay_stays_within_the_factor_of_the_clean_time`
of `crates/pod-link/tests/udp_loss.rs` failed: "E2-1, nodelay, 8388608
bytes each way: clean [20.052128ms, 22.385896ms, 23.112201ms,
23.189506ms, 38.222414ms], 20 % drop [232.420026ms, 295.108791ms,
298.374761ms, 434.663145ms, 449.453173ms], 12.91 times", against the
bound of 12 (call C787). The memory pair has no delay. The clean run is
bound by the CPU (some 20 ms on that runner, some 65 ms on a host of 4
cores), and the lossy run by the RTO of KCP (some 300 ms on each host).
The medians of five runs (T-949) remove the noise of one run, but not the
speed of the host: a faster runner makes the clean time smaller and the
factor larger. Row E2-1 of PodUtils/podnet#468 asks for "a 20% drop run
within 3 times the clean time", a factor of a path, where the clean time
is bound by the round trip.

## Premise

- Read: the log of the job; the test; T-949, T-520; calls C272, C284 and
  C787; row E2-1 in C272 and in T-515 (`TODO/relay.md`).
- Measured: the old gate here gave 4.1 to 6.1 times in 6 runs (clean
  medians 61 to 68 ms); the runner gave 12.91 times with a clean median of
  23 ms and a lossy median of 298 ms, the same lossy time as here.

## Approach

Each run of the gate crosses a path with a delay of 10 ms each way (a
round trip of 20 ms) over the memory pair, below the `Lossy` shim. The
window of 1024 segments of 1 KiB then holds 8 round trips for 8 MiB, so
the clean time is bound by the path and not by the CPU. The gate checks
that the clean median is at least one round trip for each window, so the
denominator cannot be small again. The bound of the factor goes back to
8, from the measured spread. A plant with no fast resend of KCP proves
that the gate still fails a slow recovery of loss.

## Prove

```sh
cargo test --release -p pod-link --all-features --test udp_loss -- --include-ignored --nocapture twenty_percent_loss_with_nodelay_stays_within_the_factor_of_the_clean_time
```

## Done

2026-11-21, commit "pod-link: the gate of E2-1 at 20 % drop crosses a path of 10 ms each way, bound 8 times (T-1052, call C878)". `tests/udp_loss.rs`: `Delayed` (a datagram end whose sends arrive 10 ms later, in their order, by one task for each end) under the `Lossy` shim of a memory pair with a queue of 8192 datagrams; `path_ends`; the gate asserts a clean median of at least 160 ms (8 windows times the round trip of 20 ms), then the factor of the medians of five runs at most 8 (`GATE_FACTOR`, call C878). Measured in a release build on a host of 4 cores, 18 runs: 4.05 to 6.18 times (clean medians 221 to 260 ms, each clean run 215 to 315 ms; lossy medians 1.03 to 1.37 s); 4 more runs with 4 busy loops on the 4 cores: 4.34 to 4.40 times. Delays of 1, 5 and 20 ms each way gave 4.7 to 6.4, 5.0 to 5.3 and 4.5 to 5.6 times. The gate takes some 7.5 s in place of 2 s. The plant `link-udp-no-fast-resend` (no fast resend of KCP) fails it: "11.61 times the clean time, above 8". A lossy run of 20.2 s in one of 50 runs at 20 ms each way: T-1053. The test: `crates/pod-link/tests/udp_loss.rs::twenty_percent_loss_with_nodelay_stays_within_the_factor_of_the_clean_time`.

# T-1053: `pod-link`: a transfer of KCP with `nodelay` at 20 % drop can take ten times its median, as the RTO of a segment grows by half at each timeout

**Source:** T-1052 (a finding of its measurement)
**Category:** measurement
**Milestone:** M2
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

In the measurement of T-1052, one lossy run of 8 MiB each way at 20 %
drop over a path of 20 ms each way took 20.24 s; the other 49 lossy
runs at that delay took 1.7 to 3.3 s.
With `nodelay`, the crate `kcp` 0.6.0 (`flush`) adds half of the RTO of
a segment at each timeout of that segment (ikcp's `nodelay` 1; ikcp's
mode 2 adds half of `rx_rto`, which the crate does not have), and a fast
resend stops after `fastlimit` (5) sends. While the oldest segment
waits, the window of 1024 segments fills and the stream stops. A user of
`nodelay` on a path with much loss then sees a stall of seconds. The
median of five runs of the gate holds it, so the gate does not show it.

## Premise

- Read: `kcp` 0.6.0 `src/kcp.rs` (`flush`: the growth of `rto`, the
  limit of the fast resend, `dead_link`).
- Measured: one run of 20.24 s in 50 lossy runs (a release build,
  the test path of T-1052 at 20 ms each way). The cause is not measured:
  the count of sends of the oldest segment in that run is not known.

## Approach

A test run that writes, for each lossy run, the time and the largest
count of sends of one segment (from the stats of the stream, or a
counter of the shim for each sequence number). Measure the tail in 200
runs at 10 and 20 ms each way. When the tail comes from the growth of
the RTO, compare a growth of half of `rx_rto` (ikcp's mode 2, a patch of
the crate in `vendor/`) and a `fastlimit` of 0; record the tail and the
fairness of each, and take a change only with a measured gain.

## Prove

```sh
cargo test --release -p pod-link --all-features --test udp_loss -- --include-ignored --nocapture twenty_percent_loss_with_nodelay_stays_within_the_factor_of_the_clean_time
```

# T-1082: The gate of no blocking call counts the waits that the other test threads of its binary cause (i686, nightly 44848003241)

**Source:** nightly 44848003241 job 136672368047 (`cross (i686-unknown-linux-musl)`), at `a7fb465`; the same failure in the nightlies 44505235227, 44739339618 and 44792996234 (T-916)
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

On i686, which runs natively (no emulator, so `switches::count` counts),
`a_turn_of_the_arq_blocks_on_nothing` of `pod-link` counts voluntary
switches: "3 voluntary switches in 1000 turns" (`arq_machine.rs:383`).
The 11 other tests of the binary `arq_machine` run on other threads of
the same process at the same time. musl's allocator unmaps and maps its
groups while the gate runs (strace: 11 `mmap2` and 16 `munmap` of the
gate thread in one failed run, and no futex wait). Each of these calls,
and a fault of a new page, takes the lock of the address space of the
process; when another test thread holds it, the gate thread sleeps, and
the kernel counts a voluntary switch that the ARQ did not make.
`a_seal_and_an_open_block_on_nothing` of `pod-e2e` has the same form:
it shares its binary `allocations` with two other tests.

## Premise

- Measured on this x86_64 host with the i686 musl build (`cargo zigbuild
  --target i686-unknown-linux-musl`): the binary `arq_machine` failed 33
  of 40 runs (1 to 14 switches); the gate alone (a filter of the one test)
  0 of 20; the whole binary with `--test-threads=1` 0 of 3.
- strace of a failed run: in the window of the count, the gate thread
  made `mmap2`, `munmap` and `mremap` calls only, many of them
  `<unfinished ...>` while other test threads ran.

## Approach

Each gate goes in a test binary of its own, with no other test:
`crates/pod-link/tests/arq_blocks.rs` (the helpers of the ARQ tests in
`tests/arq_common/mod.rs`, shared with `arq_machine.rs`) and
`crates/pod-e2e/tests/blocks.rs`. The documentation of
`pod_testkit::switches` gives the rule and its cause. The bound stays 0.

## Prove

```sh
cargo test -p pod-link --all-features --test arq_blocks --test arq_machine
cargo test -p pod-e2e --all-features --test blocks --test allocations
cargo test -p pod-testkit --all-features --lib switches
```

On i686: `cargo zigbuild -p pod-link -p pod-e2e --all-features --test
arq_blocks --test blocks --target i686-unknown-linux-musl`, then each
binary 100 times.

## Done

2026-11-21, this commit. `a_turn_of_the_arq_blocks_on_nothing` is
alone in `crates/pod-link/tests/arq_blocks.rs`, and
`a_seal_and_an_open_block_on_nothing` alone in
`crates/pod-e2e/tests/blocks.rs`; the bound stays 0 switches. The
helpers of the ARQ tests are in `crates/pod-link/tests/arq_common/mod.rs`.
The documentation of `pod_testkit::switches` gives the rule. On this host
with the i686 musl build, 100 runs of each binary: `arq_blocks` 0
failed, `arq_machine` 0 failed (33 of 40 before), `blocks` 0 failed,
`allocations` 0 failed (1 of 100 before: "1 voluntary switches in 1000
seals and opens"). The proof on the runner is the next run of
`nightly.yml` (job `cross (i686-unknown-linux-musl)`).

# T-1114: `pod-core`: `bind_staged` binds at the path when the stage does not fit in `sun_path`, and macOS refuses a path in its temporary directory (PodUtils/podssh#343)

**Source:** PodUtils/podssh#343 (COORD-136 of podssh, from its T-857; author COLLABORATOR): the gate of podssh failed on macOS (its run 45155620101).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The issue: "`relay serve --cover`'s control socket in macOS's `$TMPDIR`
(`/var/folders/xx/<28>/T/...`) was 105 to 109 bytes. macOS's `sun_path`
holds 104 bytes with its NUL, and Linux's 108. The bind was refused and
the role exited 78." The fix of podssh at its commit `cae0bdd6`
(`PodUtils/podssh:crates/podssh-relay/src/serve/control_link.rs`): "a path that does not
fit is bound through a temporary symbolic link to its directory under
`/tmp` (else `/var/tmp`). The link goes only in a directory that is
sticky or ours, under a random name, and is removed right after the bind.
The kernel follows the link, so the socket lands at the path the owner
named, and podssh checks that it did. A file name that alone is too long
gives one line and 78." The ask: `pod_core::files::bind_staged` binds
directly at the path when its parent is over 80 bytes, so it meets the
same refusal. podssh then moves its control socket onto `bind_staged` and
removes `control_link.rs`.

## Premise

- Read: `crates/pod-core/src/files/socket.rs`. A parent of more than 80
  bytes skips the stage: a bind at the path (refused past `sun_path`),
  then a `chmod` (the window of T-196).
- Read: `crates/pod-supervise/src/table.rs` (`control_via_fd`): Linux
  takes a bind through `/proc/self/fd/N/NAME`.
- Not read: the commit `cae0bdd6` of podssh. Its branch `main` at
  `35d5188` does not have it, and GitHub does not give it.

## Approach

The stage stays for each path. When the stage socket `STAGE/s` does not
fit in 103 bytes, the bind goes through a short path to the stage:

1. Linux and Android: `/proc/self/fd/N/s`, with `N` a descriptor of the
   stage. The way is taken only when `/proc/self/fd/N` is the stage (the
   same device and inode): a `/proc` of another pid namespace names
   another directory. No file goes into a shared directory, and no other
   process can change the descriptor.
2. Else: a symbolic link to the stage, under a random name, in `/tmp`
   (else `/var/tmp`). The directory is of this user or of root, and only
   its owner can write it or it is sticky: no other user can remove or
   rename the link. A guard removes the link right after the bind, on
   each path out.

After the bind, the socket must be in the stage; else the bind fails
with a clear error. The mode, the `link(2)` to the path and the removal
of the stage stay the same. `link(2)` takes a path of any length, so the
file name of the socket has no bound of `sun_path`: only a file name of
more than 255 bytes (`NAME_MAX`) fails, as `InvalidInput` with one line.
The function keeps `std::io::Result`: its two callers (`pod-control`,
`pod-broker`) and podssh take an `io::Error`.

## Prove

```sh
cargo test -p pod-core --lib files::socket
cargo test -p pod-broker --all-features --test control
sh scripts/agent/check-macos.sh
```

## Done

2026-11-23, this commit (call C911). `bind_staged` takes a short path
to the stage when `STAGE/s` does not fit (`files/socket/alias.rs`), checks
that the socket is in the stage, and refuses a file name of more than 255
bytes with one line. The tests in `files/socket/tests.rs`:
`a_directory_of_120_bytes_takes_the_socket` (it failed before the change:
"path must be shorter than SUN_LEN"),
`a_client_reaches_a_socket_at_a_long_path` (Linux),
`a_file_name_longer_than_sun_path_binds`,
`a_file_name_past_255_bytes_fails_with_one_clear_line`,
`the_link_goes_after_a_bind_and_after_a_failure` and
`a_directory_that_others_can_write_takes_no_link`. `cargo test -p
pod-core --all-features`: each test passes (98 in the lib); `pod-broker
--test control` and `pod-control`: each test passes. Clippy of
`pod-core` is clean. `codegraph.py new`: 0 clones or twins.
`check-windows.sh`: 0 faults. `check-macos.sh`: `pod-core` and its tests
build; its 8 faults are the call of `openpty` in
`crates/pod-offline/tests/common/mod.rs`, which `main` fixes. The plant `broker-bind-at-the-path` is made again on the
new code; the new plant `core-bind-long-at-the-stage` binds the stage at
its long path. The README of `pod-core` names `bind_staged`. The other
binds of a long path are T-1115; T-920 notes that the emulator binds its
own monitor socket.

# T-1115: Two more copies of the bind of a Unix socket at a long path: `pod-link` (`bind_private`) and `pod-supervise` (`control_via_fd`)

**Source:** the search for other binds of a long path in T-1114 (the ruling "Shared code").
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`pod_core::files::bind_staged` binds a Unix socket with its mode from the
first instant at a path of any length (T-1114). Two crates keep their own
copy of a part of that work:

- `crates/pod-link/src/unix.rs`, `bind_private`: a stage of mode 0700
  beside the path, a move to the path with no replace, and a bind at the
  path when the stage does not fit in `sun_path` or the move gives
  `EXDEV` (a Landlock domain with no `REFER`). The carrier refuses an
  address of more than 107 bytes (`MAX_PATH`), so a long path in the
  temporary directory of macOS cannot listen.
- `crates/pod-supervise/src/table.rs`, `control_via_fd`, and
  `launcher::listen`: a bind through `/proc/self/fd/N/ctl.sock` with no
  check that `/proc/self` is this process, and a mode of the umask until
  the caller changes it.

`bind_staged` has no fallback for `EXDEV`: a `link(2)` to another
directory under Landlock with no `REFER` gives `EXDEV` too.

## Premise

- Read: the two functions above and `crates/pod-core/src/files/socket.rs`.
- Not measured: the `link(2)` of `bind_staged` under a Landlock domain
  with no `REFER`.

## Approach

Move the `EXDEV` fallback of `pod-link` (a bind at the path with the mode
set before the bind, by `fchmod` on Linux) into `bind_staged`, with a test
under Landlock where the host gives it. Then `bind_private` calls
`bind_staged` (with `UnixListener::from_std`), and `MAX_PATH` bounds only
the connect. `launcher::listen` calls `bind_staged` at the control path
with the mode 0600; `control_via_fd` stays for the connect. Each plant of
the old copies (`link-unix-mode-after-bind`, `link-unix-listen-named-bind`)
is moved onto the new code.

## Prove

```sh
cargo test -p pod-core --lib files::socket
cargo test -p pod-link --all-features unix
cargo test -p pod-supervise --all-features
sh scripts/plant-each.sh --apply
```

# T-1161: `pod-control`: `a_call_back_meets_one_deadline_for_its_write` fails on riscv64 under the emulation of QEMU (the nightly at `0f5dad6`)

**Source:** `nightly.yml` run 45212967290 at `0f5dad6`, the job `cross (riscv64gc-unknown-linux-musl)`, step "Run the tests".
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The test binary `crates/pod-control/tests/server.rs` fails on riscv64 only
(loongarch64 and powerpc64le pass):

```text
thread 'a_call_back_meets_one_deadline_for_its_write' panicked at crates/pod-control/tests/server.rs:365:23:
the connection did not end after 0 bytes: Resource temporarily unavailable (os error 11)
```

The client socket of `ask` has a read timeout of 10 s. The server must
build and write an 8 MiB line first; under the emulator it can need more
than 10 s for its first byte, so the read ends with `EAGAIN` and the test
reports a fault of the server that is not one. The same test passes on
each native job. It is a time bound of the class of T-916.

## Premise

- Read: the log of the job (one failed binary of three: `pod-iroh` `road`
  and `share` are T-916 and T-938), `crates/pod-control/tests/server.rs`
  (`ask`, the test), `pod_testkit::scaled` and `emulated`.
- Not measured: the time of the first byte under riscv64 (the log has no
  time of the test; the binary ends after 10.07 s).

## Approach

The read timeout of `ask` and the bound `started.elapsed() < 10 s` of this
test go through `pod_testkit::scaled`: they guard a hang, not a time that
the test checks. The deadlines of the server (`write_timeout` 1 s) stay as
they are: they are the subject of the test. Where the test still fails
after the scaling, find the cause, not a larger bound (T-916).

## Prove

```sh
cargo test -p pod-control --all-features --test server
```

## Done

2026-11-24 (partial). `crates/pod-control/tests/server.rs`: the read
timeout of `ask` and the bound of the loop of
`a_call_back_meets_one_deadline_for_its_write` go through
`pod_testkit::host::scaled` (50 s under an emulator, 10 s on a kernel).
The deadlines of the server stay as they are. Native:
`cargo test -p pod-control --all-features --test server` passes (16
tests). Open: the job `cross (riscv64gc-unknown-linux-musl)` of the next
`nightly.yml` run. When it passes, set the entry to `done`; when the test
still fails, find the cause (T-916), not a larger bound.

2026-11-24 (done). The job `cross (riscv64gc-unknown-linux-musl, riscv64, 150)`
(138652267213) of `nightly.yml` run 45452272145 at `f39b8e2` ran the
binary `server` of `pod-control`: `a_call_back_meets_one_deadline_for_its_write`
and `a_call_back_meets_one_deadline_for_blank_lines` passed, with 17 tests
passed in 21.76 s. The scaled bounds of the test hold under QEMU. The job
itself was cancelled at its limit in another binary (T-938).

# T-1163: Two more readers of a `Retry-After` value: `pod-cloudflare` and `pod-oci` keep their own copy of `pod_core::clock::retry_after_secs`

**Source:** the search for a reader of `Retry-After` in T-1034 (the ruling "Shared code").
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_core::clock::retry_after_secs` reads a `Retry-After` value (RFC 9110):
a number of seconds, or the seconds to its IMF-fixdate (T-1034; `pod-acme`,
`pod-opentunnel` and `pod-services-watch` take it). Two crates keep their own reader:

- `crates/pod-cloudflare/src/quicktunnel/retry.rs`, `parse_retry_after`: a
  number or a date, with its own parse of the date (from podnet,
  `crates/pod-cloudflare/SOURCES`).
- `crates/pod-oci/src/registry/wire.rs`, `parse_retry_after`.

## Premise

- Read: `python3 -I scripts/codegraph.py similar retry after` (each reader
  above), the two functions and their callers.
- Not measured: whether a host of these crates sends a date.

## Approach

Each crate takes `pod_core::clock::retry_after_secs` with the time of its
clock, and keeps its own bound of the wait. A block of `SOURCES` whose file
a consumer has not taken stays frozen: change that file after the `taken`
line, or port the change to the consumer by its COORD issue. A test of each
crate holds a date.

## Prove

```sh
cargo test -p pod-cloudflare -p pod-oci --all-features
python3 -I scripts/codegraph.py similar retry after
```

## Done

2026-11-24, `be0b20a4`. `pod_core::clock::retry_after(value, now)` is new: the
wait of a `Retry-After` value at a wall time, by the rules of
`retry_after_secs`. `pod_cloudflare::quicktunnel::parse_retry_after` and the
`parse_retry_after` of `crates/pod-oci/src/registry/wire.rs` call it with the
clock of the system; the own parse of the date of `pod-cloudflare` goes. Each
crate keeps its bound of the wait (`PROVISION_BUDGET` of `pod-cloudflare`, the
`BACKOFF_CAP` of `pod-oci`). `pod-opentunnel` (`retry::retry_after_secs`) and
`pod-services-watch` (`net::limit_wait`) call it in place of their own read
of the clock. Neither file is frozen: podnet took `pod-cloudflare` at
`00b54ff`, podvm took `pod-oci` at `20ea781`.

Tests: `quicktunnel::tests::a_retry_after_date_out_of_range_is_refused` fails
on the old `pod-cloudflare` ("Sun, 32 Nov 1994 08:49:37 GMT" gave `Some(0ns)`;
an hour of 25 and a long year that overflowed passed too);
`registry::tests::a_retry_after_is_seconds_or_a_date_and_anything_else_falls_back`
(the old `a_retry_after_that_is_not_a_number_falls_back_rather_than_waiting_forever`)
fails on the old `pod-oci` (a date gave `None`), and holds that `BACKOFF_CAP`
bounds the wait of a far date. The vectors of `quicktunnel::tests::retry_after_values`
hold with the shared reader. `pod_core::clock::tests::a_retry_after_is_seconds_or_a_date`
holds `retry_after`. `cargo test` of `pod-core`, `pod-cloudflare`, `pod-oci`,
`pod-opentunnel`, `pod-services-watch` (with the three crates of T-1197) with
`--all-features`: 969 passed, 0 failed. `cargo clippy --all-targets
--all-features -D warnings`, `cargo doc --no-deps --all-features` with
`RUSTDOCFLAGS="-D warnings"` and `cargo fmt --all --check` of these crates:
each exits 0. `sh scripts/plant-each.sh --apply`: 0 stale.
`codegraph.py dups`: no new finding; no baseline line removed. No new
dependency edge. No public item removed: the hand-off adds
`pod_core::clock::retry_after`, and a date of `Retry-After` now gives its wait
in `pod-oci` (podvm's pull), not the backoff.

# T-1209: `pod-core`: one probe of a Unix socket that a forked child can hold, for `pod-control`, `pod-link` and `pod-warp` (PodUtils/podnet#709)

**Source:** PodUtils/podnet#709 (COORD-117 of podnet, from PodUtils/podnet@T-534): the ask for `pod-core` to have one function `files::socket::answers(path) -> bool`, and for `pod-control`, `pod-link` and `pod-warp` to use it (the ruling "Shared code").
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A program that probes a Unix socket with one `connect(2)` reads a stale
socket as a live one. A child that another thread forks keeps a copy of
each listener of its parent until its `exec`. A socket whose server closed
its listener still takes a connect for that short time, because the copy in
the child keeps the queue open. The probe then reports "served by another
process". The text of podnet#709:

- `gate.yml` 45309579073 and `ci` 45309573045 on podnet `9f3c8a2`: the test
  `warp::proxy::tests::a_unix_socket_that_answers_is_not_taken` failed with
  "a dead socket is taken".
- The control in podnet: its test
  `a_socket_that_a_forked_child_holds_until_its_exec_is_stale`
  (`PodUtils/podnet:crates/podnet-core/src/net.rs`; a child sleeps 40 ms
  between its fork and its exec) fails 5 of 5 runs with one connect. With 3
  connects 50 ms apart it passes 20 of 20 runs.
- The rule that podnet asks for: the socket answers only when each of 3
  connects, 50 ms apart, works. A socket that does not answer costs one
  connect. A socket that answers costs 100 ms. podnet's form is
  `podnet_core::net::socket_answers`, with its test.

Three places of this repository make the same one-connect probe:

- `crates/pod-control/src/unix.rs:27`, in `bind`: a live socket gives
  `AddrInUse`, a stale socket is removed. A false "live" refuses the bind
  of a server that has a stale socket.
- `crates/pod-link/src/unix.rs:154`, in `claim`: a live socket gives
  `InUse`, a stale socket is removed. The same fault.
- `crates/pod-warp/src/find.rs:112`, `answers`, used by `running`: the
  first socket of the list that answers is the running daemon. A false
  "live" names a dead socket as the daemon.

`crates/pod-core/src/files/socket.rs` has the bind of the same sockets
(`bind_staged`) and no probe. `python3 -I scripts/codegraph.py similar
socket answers probe stale` finds no other copy. Other connects to a Unix
socket in `crates` are real connections (`pod_control::unix::connect`, the
carrier of `pod-link`), not probes.

## Premise

- Read: the three places above, `crates/pod-core/src/files/socket.rs` (165
  lines, no probe), `crates/pod-core/src/files.rs` (the `pub use` of
  `socket`), and the text of podnet#709. The author is of the team
  (COLLABORATOR).
- Read: `PodUtils/podnet:crates/podnet-core/src/net.rs`, `socket_answers`
  and its test, is the model. Not read here: its exact text. Port it from
  the repository of podnet.
- Not measured: the 40 ms window and the 3 connects at 50 ms in this
  repository. A fork holds the copy until its `exec`; a slower host can
  hold it longer than 100 ms. The bound of 3 connects is the one that
  podnet measured on its own runners.
- Not measured: the cost of 100 ms for each live socket in
  `pod_warp::find::running`, which tries each socket of the list in order.
- T-1115 (the copies of the bind at a long path) edits the same files
  (`crates/pod-link/src/unix.rs`). The two entries do not depend on each
  other. The later one rebases.

## Approach

1. `pod-core`: add `pod_core::files::socket_answers(path: &Path) -> bool`
   (Unix only, like the module) in `crates/pod-core/src/files/socket/`
   as a new file, with the constants `PROBES` (3) and `PROBE_GAP` (50 ms),
   and re-export it in `crates/pod-core/src/files.rs`. The socket answers
   only when each connect works. The first failed connect returns `false`
   at once, so a stale socket costs one connect. The comment says why: a
   forked child that has not run `exec` holds a copy of the listener.
2. `pod-control` (`bind`), `pod-link` (`claim`) and `pod-warp` (`answers`
   of `find.rs`) call it in place of the one connect. `pod_warp::find::answers`
   stays only when a caller outside `find.rs` needs it, else it goes. Each
   crate keeps its own refusal and its own text.
3. Tests. In `pod-core`: a test that pins the class. A child made by
   `std::process::Command` with `pre_exec` sleeps 40 ms between its fork and
   its exec, and holds the listener (the listener has `CLOEXEC`, so only the
   `exec` closes the copy). The parent closes its listener while the child
   sleeps. The closed socket is not answering. A live listener answers, and
   a path with no socket does not answer. Add one test in `pod-control`
   and one in `pod-link` that the replace of a stale socket works while a
   child holds the closed listener; take the helper that holds the listener
   from `pod-testkit` when two crates need it (`codegraph.py similar`
   first).
4. Release: the next tag has the function. Answer podnet#709 by a COORD
   issue with the tag. podnet takes the tag, removes `socket_answers` and the
   same rule in `PodUtils/podnet:crates/podnet-netns/src/listen.rs`
   (`claim_unix_path`),
   and so closes its side.

## Prove

```sh
cargo test -p pod-core --all-features files::socket
cargo test -p pod-control -p pod-link -p pod-warp --all-features
python3 -I scripts/codegraph.py similar socket answers probe stale
grep -rn "UnixStream::connect(.*)\.is_ok()" crates --include=*.rs
```

## Done

2026-11-24. `pod_core::files::socket_answers(path) -> bool` (Unix only),
in `crates/pod-core/src/files/socket/answers.rs`, re-exported by
`files.rs`: the socket answers only when each of `PROBES` (3) connects,
`PROBE_GAP` (50 ms) apart, works; the first failed connect returns `false`.
`pod_control::unix::bind`, the `claim` of `pod_link::unix` and
`pod_warp::find::running` call it in place of one connect; each keeps its
own refusal and text. `pod_warp::find::answers` is removed: no caller in
this repository or in podnet (`1d446af`) uses it.

The helper `pod_testkit::held::hold_until_exec` (Unix only; `libc` of
pod-testkit is now a dependency for each Unix target, not Linux alone): a
child made by `std::process::Command` with `pre_exec` holds a copy of the
listener, takes one connect with `poll` and `accept`, then runs its exec.
Thus the first connect of a probe always lands in the window, with no sleep
of 40 ms as in podnet's test. The tests:

- `files::socket::tests::a_socket_that_a_forked_child_holds_until_its_exec_is_stale`
  (pod-core): the closed socket that the child holds does not answer; a
  live listener answers; a path with no socket does not. With the plant
  `PROBES = 1` it fails: "a closed socket that a child holds answers".
  50 of 50 runs pass after the change.
- `bind_replaces_a_stale_socket_that_a_forked_child_holds`
  (`crates/pod-control/tests/server.rs`): on the old `bind` it fails with
  `AddrInUse, "a live socket"`. In the same run, the child of this test
  held the listener of `bind_keeps_a_live_socket_and_a_file_and_replaces_a_stale_socket`
  too, and that test failed with "the socket of a dead listener is
  replaced": the fault of podnet#709 between two tests of one process.
- `unix::a_stale_socket_that_a_forked_child_holds_is_replaced`
  (`crates/pod-link/tests/carriers.rs`): on the old `claim` it fails with
  `InUse`, "... is served by another listener".
- `find::tests::a_dead_socket_that_a_forked_child_holds_is_not_running`
  (pod-warp): on the old `answers` it gives the dead socket.

After the change, `cargo test --all-features`: pod-core 123, pod-control
45, pod-link 282, pod-warp 234, pod-testkit 38 passed, 0 failed. The test
binaries of pod-control and pod-link and the `find::` tests of pod-warp:
20 of 20 runs each. Clippy and `cargo doc` with `-D warnings` of the five
crates: clean. `check-windows.sh` and `check-macos.sh`: 0 faults.
`codegraph.py dups`: no new finding. The `grep` of the Prove finds no
one-connect probe in `crates`.

For the hand-off: `pod_warp::find::answers` is removed (podnet does not
call it). The answer to podnet#709 with the tag is step 4, at the next
release; podnet then removes `socket_answers` and the rule of
`claim_unix_path`.

2026-11-25: podnet took `v0.83.0` in `a6a6ccb` (PodUtils/podnet#710, COORD-118; its T-542) and answered PodUtils/podnet#709. `podnet_core::net::socket_answers` and `podnet_netns::listen::socket_answers` re-export `pod_core::files::socket_answers`. podnet's own copy and its own rule in `claim_unix_path` are gone, and PodUtils/podnet#709 is closed. podnet did not call `pod_warp::find::answers`. No `file` line of a `SOURCES` names the removed copy, so no `taken` line is due.

# T-1213: One watcher of the Actions runs of a repository: `scripts/agent/runs.py` with podvm's surface, in place of `watch-runs.sh` and the copies of podvm and podnet

**Source:** PodUtils/podvm#661, COORD-245 (the owner's ruling "Watchers", relayed by podvm).
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The owner's ruling "Watchers" asks each session to start a watcher of the
Actions runs of its repository at its start. `watch-runs.sh` and
`runs.py` of `scripts/agent/` follow one commit and name
`PodUtils/podcrates` in the script, so podvm and podnet keep copies
(podvm's `runs-watch.py`, podnet's `watch-runs.sh` and `runs.py`).
podvm asks for one shared script with this surface:

- `--repo OWNER/NAME` and `--branch` (defaults: the repository, `main`).
- With no `--until`: a poll each `--every` seconds (at least 20), and one
  line for each run that is new or changed state. For a run that ended
  red, one line for each failed job with its failed steps. At the first
  poll, an old completed run is no event.
- `--until SHA` (a prefix is enough): wait until each run of the commit
  ended. Exit 0 when each is green (success, skipped, neutral), 1 when one
  is red, 3 when each run was cancelled, 2 at `--timeout`.
- `--once`: the state of each run of the newest commit.
- 429 and 503 wait for `Retry-After`, 502 waits with backoff, another
  error is one line on stderr while the poll goes on.

## Premise

- Read: PodUtils/podvm#661; podvm's `runs-watch.py`;
  `watch-runs.sh`, `scripts/agent/runs.py` and `watch.py` (its read of the
  mirror, `run_line`, `failed_jobs`);
  `python3 -I scripts/codegraph.py similar watch runs actions`.
- Found in podvm's script: a run that starts and ends between two polls
  after the first is no event (the first-poll rule keys on the first sight
  of a run, not on the first poll); `--once` with no answer polls with no
  end; exit 2 is also a bad argument; `--until` ends when the first
  workflow of a push ends before the others start.
- Not measured: the quota of the mirror for a poll each 60 s beside
  `watch.py`.

## Approach

One file `scripts/agent/runs.py` (standard library only) that imports
`watch.py` beside it: `watch.read` is the one read of the mirror (a
changing query; the HTTP code and `Retry-After` of a refusal), and
`watch.get` keeps its own short retry on it. `watch.py` also gives
`run_line`, `red_jobs` (the failed jobs with their failed steps), `GREEN`
and `Checks` (the lines of a self-test). `runs.py` takes podvm's surface,
with the first-poll rule on the first poll, `--min-runs N` for a gate,
exit 2 for `--once` with no list, and exit 64 for a bad argument.
`watch-runs.sh` leaves; each caller names `runs.py --until`. A
`--self-test` with a fake forge covers each exit code, the first-poll
rule, a red run's jobs and steps, 429 and 503 with `Retry-After`, and 502
with backoff. `ci.yml` and `scripts/agent/check.sh` run the self-tests of
both watchers.

## Prove

```sh
python3 -I scripts/agent/runs.py --self-test
python3 -I scripts/agent/watch.py --self-test
python3 scripts/check-workflows.py
python3 -I scripts/codegraph.py new --base main
python3 -I scripts/agent/runs.py --repo PodUtils/podcrates --once
```

## Done

2026-11-24. `scripts/agent/runs.py`: `[--repo OWNER/NAME] [--branch NAME]
[--every SECONDS] [--until SHA] [--min-runs N] [--timeout SECONDS]
[--once] | --self-test` (defaults PodUtils/podcrates, `main`, 60 s,
3600 s, 1). Exit 0 green, 1 red, 3 each run cancelled, 2 at the timeout
or for `--once` with no list or with a run of `--until` that did not end,
64 for a bad argument. `watch.py` gives `read`, `red_jobs`, `GREEN` and
`Checks`; `watch-runs.sh` is removed. The self-test passes 23 checks
(each exit code, the first-poll rule and a run that starts and ends
between two later polls, a red run's job and failed step, 429 and 503 with
`Retry-After`, a date in `Retry-After`, 502 with backoff and its end after
five reads, a 403 as one line on stderr while the poll goes on, the
options); two planted faults (no first-poll rule, no wait on 502) fail it.
`watch.py --self-test` passes. `codegraph.py new --base main`: 0 clones or
twins. The live read `runs.py --repo PodUtils/podcrates --once` got 403
from the mirror at the first try (exit 2, one line on stderr), and at the
second try printed the six runs of `5d61d40` (exit 0); the same read of
PodUtils/podvm printed four runs of `bfb3822`. Call C926 records the form.

# T-1295: `pod-extract`: `flatten` tests fail for a user that is not root: GNU tar cannot open `usr/bin/sh`, and `walk` cannot read a directory with no search mode

**Source:** `nightly.yml` run 45452272145 at `f39b8e2`, each job `cross` (all seven, also `i686`, which runs with no emulator); `ci.yml` run 45462046889 at `65fa99f`, the job `test`, step "Test".
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Two test binaries of `pod-extract` fail on each job `cross`, and the first
fails in `ci.yml` too (the run stops there, so the second is not known
there):

```text
tar: usr/bin/sh: Cannot open: Permission denied
tar: Exiting with failure status due to previous errors
thread 'gnu_tar_with_the_arguments_of_incusd_takes_the_stream' panicked at crates/pod-extract/tests/flatten.rs:313:5:
GNU tar refused the stream

thread 'random_layer_sets_give_the_tree_of_extract' panicked at crates/pod-extract/tests/support/mod.rs:240:52:
called `Result::unwrap()` on an `Err` value: Os { code: 13, kind: PermissionDenied, message: "Permission denied" }
```

The runner is a user that is not root. `flatten.rs` (`gnu_tar_with_the_arguments_of_incusd_takes_the_stream`) and
`flatten_random.rs` (`random_layer_sets_give_the_tree_of_extract`) are the
two failed binaries; each other binary of `pod-extract` passes. The line
240 of `tests/support/mod.rs` (at `f39b8e2`) is the `symlink_metadata` of
`walk`: a directory with the mode `0o600` or `0o644` (the modes of the
generator) lets `read_dir` list its names, and a stat of a child gives
`EACCES` for a user that is not root.

## Premise

- Read: the logs of the jobs `cross (aarch64 ...)` to `cross (i686 ...)`,
  the log of `ci.yml` 45462046889, and the tests at `f39b8e2`.
- Not measured: the order of the entries in the stream at the point where
  GNU tar fails (the stream puts a directory after its children, from the
  newest layer; the directory `usr/bin` of the newest layer has the mode
  `0o555`); the same tests as a user that is not root on a developer host.

## Approach

Run both tests as a user that is not root (a user namespace with a mapped
user, or `setpriv`), print the order of the entries of the stream, and find
which one makes `usr/bin` read-only before `usr/bin/sh` is written. A cause
in `flatten` (the order of a directory after its children) gets its fix and
a test that holds without root. A cause in the test (a mode that only root
can use) gets a layer set with usable modes, or `walk` that does not stat
through a directory with no search mode. A test that needs root says so
and skips with the reason, as a missing capability does (`pod_testkit::host`).
Do not weaken a check of the tree.

## Prove

```sh
cargo test -p pod-extract --all-features --test flatten --test flatten_random
setpriv --reuid=65534 --regid=65534 --clear-groups cargo test -p pod-extract --all-features --test flatten --test flatten_random
```

## Done

2026-11-24, this commit. The cause is in the tests, not in `flatten` or
`extract`:

- `gnu_tar_with_the_arguments_of_incusd_takes_the_stream`: the stream
  starts with the newest layer (`usr/bin` 0555, `usr/bin/ls`,
  `usr/bin/dir`, `etc`, `etc/new`, `usr`, `usr/bin/sh`). GNU tar sets the
  mode 0555 on `usr/bin` when the next entry is out of it, and then a user
  that is not root cannot write the older `usr/bin/sh`. incusd runs GNU tar
  as root, where the order holds. The test now gives the newer `usr/bin`
  the mode 0775 and runs as each user. The new test
  `gnu_tar_as_root_takes_a_directory_that_a_newer_layer_closed` keeps the
  mode 0555, skips with its reason as a user that is not root, and
  `scripts/ci/root-uid1000-tests.sh` runs it as root (its `test_bin` takes
  a test target too). T-1299 has the stream for an unpacker that is not
  root.
- `random_layer_sets_give_the_tree_of_extract` (and
  `random_layer_sets_with_hard_links_give_the_tree_of_extract`): the
  generator gives a directory the mode 0644 or 0600, and `walk` of
  `tests/support/mod.rs` cannot stat below it as a user that is not root.
  `walk` now reads the mode of a directory first and then gives it `u+rwx`
  when its owner cannot read or search it (a scratch tree), so `extract`
  and `flatten` are compared on the same modes as each user.

Runs: as the user `podtest` (uid 30033, `setpriv --reuid --regid
--clear-groups`), before the change: `flatten` 19 passed, 1 failed
(`gnu_tar_with_the_arguments_of_incusd_takes_the_stream`: "GNU tar refused
the stream"); `flatten_random` 0 passed, 2 failed. After: `flatten` 21
passed (the root test prints its skip line), `flatten_random` 2 passed. As
root: `cargo test -p pod-extract --all-features` passes (each binary; the
root test passes), and `test_bin pod-extract flatten` of the root script
runs the root test: 1 passed. `cargo clippy -p pod-extract --all-targets
--all-features -- -D warnings`, `cargo fmt --all --check` and
`sh scripts/plant-each.sh --apply` (0 stale) pass.

2026-11-25, `nightly.yml` run 45504345202 at `6f5f4951`: each `flatten` binary of `pod-extract` passes in the seven jobs `cross` (`flatten` 0 to 3 s, `flatten_random` 6 to 43 s, as the runner user that is not root).

# T-1299: `pod-extract`: a stream of `flatten` that GNU tar as a user that is not root can unpack

**Source:** T-1295 (the order of the stream of `gnu_tar_as_root_takes_a_directory_that_a_newer_layer_closed`).
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`flatten` writes the newest layer first, so a child of an older layer
comes after the entry of its directory from a newer layer. When the newer
directory has no write or search mode for its owner (`usr/bin` 0555),
GNU tar as a user that is not root sets that mode when it leaves the
directory, and then cannot write the older child: "Cannot open:
Permission denied". incusd runs GNU tar as root, so its import holds. An
unpacker that is not root (a rootless runtime, a user of podvm) refuses
the stream.

## Premise

- Read: the order of the stream of T-1295 and the error of GNU tar 1.35
  as a user that is not root.
- Not measured: whether a consumer streams the tree to an unpacker that
  is not root.

## Approach

Hold each directory entry of a newer layer whose mode closes the write or
the search mode of its owner, and write it after the last layer. A
directory entry has no data: the memory is its header and its records.
Then the test of GNU tar with the mode 0555 runs as each user, and the
root step of CI no longer needs it.

## Prove

```sh
cargo test -p pod-extract --all-features --test flatten
setpriv --reuid=65534 --regid=65534 --clear-groups cargo test -p pod-extract --all-features --test flatten
```

## Done

2026-11-25, this commit. `flatten` holds each directory entry of the
image whose mode takes the write or the search mode from its owner (a
mode with `0o300` not set: `usr/bin` 0555, a directory 0644): `put` writes
its header and its records into a buffer (`write::Out` over a `Vec`), and
`entry::State::held` writes the buffers after the last layer, the hard
links, the second reads and the implied directories, and before the
entries of `after` and the end blocks. The held entries go in the order
of their components, so a parent comes before its children. The memory of
a held entry is its header and its records. Each other entry keeps its
place.

The tests. `crates/pod-extract/tests/flatten.rs`:
`gnu_tar_as_root_takes_a_directory_that_a_newer_layer_closed` (T-1295)
is now `gnu_tar_takes_a_directory_that_a_newer_layer_closed`, with no
skip: it runs as each user, with `usr/bin` 0555 and 0644, and checks
that `usr/bin` comes after `usr/bin/sh`. `scripts/ci/root-uid1000-tests.sh`
no longer runs it, and `docs/design.md` and the README of `pod-extract`
say so. `crates/pod-extract/tests/flatten_unified.rs`:
`a_closed_directory_goes_after_the_tree_and_before_the_entries_of_after`
(a held `usr/bin` and `usr/bin/x` 0500 after the tree, the parent first,
before `rootfs/.podvm`). As the user `podtest` (uid 30033, `setpriv
--reuid --regid --clear-groups`) on the code before the change (the test
with no skip): `flatten` 1 passed, 1 failed (`tar: usr/bin/sh: Cannot
open: Permission denied`, "GNU tar refused the stream"). After: as
`podtest` and as root, `flatten` 22, `flatten_links` 11,
`flatten_random` 3, `flatten_records` 10, `flatten_unified` 7 passed;
the comparisons with `extract` hold (the generator of `flatten_random`
gives directories the modes 0644 and 0600, which are now held). As root:
`cargo test -p pod-extract --all-features` passes. `cargo clippy -p
pod-extract --all-targets --all-features -- -D warnings`, `cargo doc -p
pod-extract --no-deps --all-features` with `-D warnings`, `cargo fmt
--all --check`, `cargo check --manifest-path fuzz/Cargo.toml` pass; `sh
scripts/plant-each.sh --apply`: 0 stale.

The plant `extract-flatten-closed-dir-not-held` (no directory is held)
fails `a_closed_directory_goes_after_the_tree_and_before_the_entries_of_after`
(exit 101); the run without it passes (exit 0).

For the hand-off: podvm sees one change. A stream of `flatten` puts each
directory entry that closes its owner's write or search mode after the
tree and before the entries of `after`; GNU tar as a user that is not
root unpacks it. No API changed.

# T-1296: `pod-enter`: the two title tests of the init and the relay fail under qemu-user on each emulated job (the nightly at `f39b8e2`)

**Source:** `nightly.yml` run 45452272145 at `f39b8e2`, the jobs `cross` of aarch64, armv7, arm, riscv64, loongarch64 and powerpc64le (step "Run the tests", binary `pod_enter`). The job of i686 runs with no emulator and passes.
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The two tests of the title (T-1112, T-1113) fail on each job with an
emulator and pass on each native job:

```text
title::tests::a_hidden_process_shows_its_title_and_no_environment
  crates/pod-enter/src/title/tests.rs:64:5: assertion `left == right` failed
    left: "the parse of /proc/self/stat"
   right: "a title with more than one thread"
title::tests::the_title_and_the_dump_flag_follow_the_fork
  crates/pod-enter/src/title/tests.rs:98:5: the map of this process
test result: FAILED. 268 passed; 2 failed; 1 ignored (269 passed on aarch64)
```

`hide` fails at the parse of `/proc/self/stat`, before it counts the
threads, and `Shown::of` gives no map for the relay. Under qemu-user the
file `/proc/self/stat` is written by the emulator, and its fields can differ
from the kernel's (the process name, the fields after it, the address
fields of the map).

## Premise

- Read: the logs of the six jobs (the same two failures in each), the two
  tests.
- Not measured: the text of `/proc/self/stat` under qemu-user; which field
  the parse refuses.

## Approach

Print the text of `/proc/self/stat` under qemu-user (`scripts/binfmt.sh`)
and find the field that the parse refuses. When the emulator gives a file
that a kernel never gives, the two tests skip with the reason when
`pod_testkit::host::emulated()` is true, as the test of
`PR_SET_MM_MAP` skips when the kernel refuses it. When the parse is wrong
for a field that a real kernel can give too (a name with a space or a
bracket), fix the parse and add a test with that name.

## Prove

```sh
cargo test -p pod-enter --all-features --lib title
```

## Done

2026-11-24 (partial). Cause: qemu-user writes `/proc/self/stat` itself
(`open_self_stat`, `linux-user/syscall.c`): 44 fields; the name of
`argv[0]` cut to 15 bytes; the pid, the state `R`, the parent, the group,
the number of threads, the start time and the stack; 0 in each other
field; the stack as a signed number (negative on a 32-bit guest). Fields
45 to 52 are not there, as on a kernel before 3.5. The parse of the name
up to the last `)` was right; `map_and_threads` read the map before the
count of the threads, so a text with no map gave "the parse of
/proc/self/stat" before the refusal of the threads. qemu-user also refuses
`PR_SET_MM` with `EINVAL`, so no title takes under it in any case, and the
host shows the command line of the emulator in `/proc/PID/cmdline`.
Change (`crates/pod-enter/src/title.rs`): a tolerant reader. `current_of`
reads the count of the threads first (field 20), then the map; a text with
no map is the refusal "the map fields of /proc/self/stat". `map_of` and
`threads_of` share `after_name`. The test
`title::tests::the_title_and_the_dump_flag_follow_the_fork` asserts the map
of `Shown::of` on a kernel only; under an emulator it writes the skip line
(the call is refused there). `a_hidden_process_shows_its_title_and_no_environment`
skips by the refusal of its child, as for `PR_SET_MM_MAP`. Proof here (no
qemu-user on this host): the new unit test
`title::tests::a_stat_of_qemu_user_gives_the_threads_and_no_map` takes the
exact text of qemu-user for a 32-bit guest of three threads; with the old
order it fails with `left: "the parse of /proc/self/stat"`, the text of the
nightly; the plant `scripts/plants/enter-title-qemu-stat.plant` holds that
order. With `QEMU_UNAME` set, `the_title_and_the_dump_flag_follow_the_fork`
writes the skip line. `cargo test -p pod-enter --all-features`: 272 passed,
1 ignored in the unit tests, each other binary passes. Open: the six
emulated jobs `cross` of the next `nightly.yml` run. When the two tests
pass there, set the entry to `done`.

2026-11-25, `nightly.yml` run 45504345202 at `6f5f4951`: the title tests pass in the six emulated jobs `cross` (aarch64, arm, armv7, powerpc64le, riscv64, loongarch64: the binary `pod_enter` ends in 5 to 6 s with exit 0; `the_title_and_the_dump_flag_follow_the_fork`, `a_hidden_process_shows_its_title_and_no_environment` and `a_stat_of_qemu_user_gives_the_threads_and_no_map` are `ok`) and in the job of i686. Set to `done`.

# T-1297: `pod-link`: `dns_hold` gives a hold that is longer than its query timeout under an emulator, and `a_server_that_never_answers_a_command_is_the_named_timeout` of `mail` ends with no error on arm

**Source:** `nightly.yml` run 45452272145 at `f39b8e2`: `dns_hold` in the jobs `cross` of aarch64, armv7, arm, riscv64, loongarch64 and powerpc64le; `mail` in the jobs of arm and armv7.
**Category:** defect
**Milestone:** M2
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

- `crates/pod-link/tests/dns_hold.rs` (T-1166): the tests
  `polls_faster_than_the_hold_stack_no_queries` and
  `a_held_poll_halves_the_idle_queries_and_cuts_the_latency_down` fail in
  six jobs, each after 96 s, in `tests/common/dns.rs:53` (`bound`):

  ```text
  bind on the loopback: CarrierError { carrier: "dns", kind: Usage, text: "DNS: a hold of 7.5s: give less than the query timeout of 2s", source: None }
  bind on the loopback: CarrierError { carrier: "dns", kind: Usage, text: "DNS: a hold of 2s: give less than the query timeout of 2s", source: None }
  ```

  The first test takes `pod_testkit::host::scaled(1500 ms)`, which is
  7.5 s under an emulator; the query timeout of the settings is not scaled,
  so the settings are refused. The second test uses a hold of 2 s with the
  same query timeout. Both bounds of the pair must go through one scale.
- `crates/pod-link/tests/mail.rs:182`
  (`a_server_that_never_answers_a_command_is_the_named_timeout`): "a failed
  stream" on armv7 and arm. The stream ended with a read of 0 bytes, where
  the error that names `UID FETCH` and "took more than" is due. The same
  test passes on aarch64, riscv64, loongarch64, powerpc64le and i686 of
  this run, and the jobs of arm passed at `0f5dad6`.

## Premise

- Read: the logs of the jobs, `tests/dns_hold.rs`, `tests/common/dns.rs`,
  `src/dns/settings.rs` (the check that prints the text), `tests/mail.rs`.
- Not measured: whether the end of the mail stream is a race of the
  emulated 32-bit targets (the command timeout is 200 ms) or a fault of the
  carrier; whether `dns_hold` passes with a scaled query timeout.

## Approach

`dns_hold`: scale the query timeout of the test settings with the same
factor as the hold, or take the hold from the query timeout, so that
`hold < wait` stays true under each factor. A test that must run at 96 s
(the same time in six jobs) takes its measure from the settings, not from a
fixed count of seconds. `mail`: run the test 50 times under qemu-user for
arm (`scripts/binfmt.sh`); when it fails, read the error of the carrier at
the end of the stream: a read that ends before the command timeout gives
the error of the timeout, not the end of the stream. A cause in the
carrier gets its fix and a test; a bound of the test that the emulator
outruns goes through `pod_testkit::host::scaled` (T-916).

## Prove

```sh
cargo test -p pod-link --all-features --test dns_hold
cargo test -p pod-link --all-features --test mail
```

## Done

2026-11-24 (partial). `dns_hold`: cause: the hold of
`polls_faster_than_the_hold_stack_no_queries` is
`pod_testkit::host::scaled(1500 ms)` (7.5 s under an emulator) and the
hold of `a_held_poll_halves_the_idle_queries_and_cuts_the_latency_down` is
four scaled poll intervals (2 s), but the query timeout stayed 2 s, so the
settings check refused both binds. The query timeout guards a lost answer
and is not the timer under test. Change (`crates/pod-link/tests/dns_hold.rs`,
`settings`): the query timeout goes through `pod_testkit::host::scaled`
too, so `hold < query_timeout` holds under each factor. Proof here: the
old binary with `QEMU_UNAME` set (the emulated flag forced on) fails both
tests after 95 s with the two texts of the nightly; the new binary with the
same variable passes 3 tests in 167 s, and passes natively.

`mail`: cause: a defect of the carriers, not a bound. `client::run` of the
IMAP, SMTP and NTP carriers owned `Far` (the far ends of the pipes) and
dropped it when it returned its error, before the spawned task set the
fault in `Ends`. A read of the link in that gap met the end of the pipe
with no fault and gave a clean end (`Ok(0)`), in place of the error of
`UID FETCH` ("a failed stream", `crates/pod-link/tests/mail.rs:182`). The
gap is short on a kernel and longer under the emulation of a 32-bit target.
Change: `crate::pipes::spawn_task` runs the task on a borrow of `Far`, sets
the fault, and then drops `Far`; the three carriers use it, and their `run`
takes `&mut Far`. The bound of 5 s of the test guards a hang and goes
through `pod_testkit::host::scaled`; the command timeout of 200 ms is the
timer under test and stays. Proof here: the new unit test
`pipes::tests::a_failed_task_never_reads_as_a_clean_end` (500 tasks, a
reader that polls with no pause on another thread) fails in each of 3 runs
with `left: Ok(0)` when `Far` drops before the fault (the plant
`scripts/plants/link-task-fault-before-end.plant`), and passes 50 runs of
50 with the fix. The IMAP test does not fail natively on the old code (0 of
200 runs) and passes 50 of 50 runs with the fix. `cargo test -p pod-link
--all-features`: 42 test binaries pass.

Open: the next `nightly.yml` run: `dns_hold` in the six emulated jobs
`cross`, and `mail` in the jobs of arm and armv7. When both pass, set the
entry to `done`.

2026-11-25, `nightly.yml` run 45504345202 at `6f5f4951`: `dns_hold` passes in the six emulated jobs `cross` (168 s each, 169 s on riscv64, where it failed after 96 s before) and in i686 and the jobs `test` (34 s); `mail` passes in arm and armv7 (1 s each) and in each other job. Set to `done`.

# T-1298: `pod-incus`: two tests of `images` hang on macOS, and the job `test (macos-15)` and `test (macos-15-intel)` meet their limit of 60 minutes

**Source:** `nightly.yml` run 45452272145 at `f39b8e2`, the jobs `test (macos-15)` (138652266705) and `test (macos-15-intel)` (138652267051), step "Test", cancelled at 60 minutes.
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

Both jobs stop in the binary `tests/images.rs` of `pod-incus`, after 8
tests start and 6 end:

```text
test an_answer_that_stalls_after_a_cut_ends_at_its_short_bound has been running for over 60 seconds
test an_upload_that_incus_closes_with_no_answer_gives_the_error_of_the_write has been running for over 60 seconds
test an_upload_that_incus_closes_with_no_answer_gives_the_error_of_the_write ... FAILED
##[error]The operation was canceled.
```

The second test fails at its limit of 60 s (`expect("the call ends")`). The
first test (`start_paused = true`, a stand-in on a real socket) never
ends: the step holds until the limit of the job. Each later test of the
workspace on macOS does not run, so the job hides their results. The two
tests are of T-1157; the macOS jobs passed at `0f5dad6`. The same tests pass
on each Linux job.

A write to a Unix or TCP socket that the peer closed gives EPIPE on Linux
(`MSG_NOSIGNAL` or a process that ignores SIGPIPE) and can give another
error or no error on macOS (`SO_NOSIGPIPE`, a different order of the reset
and the write), so the upload may wait for room in a buffer that nothing
reads.

## Premise

- Read: the logs of both jobs, the tests (`crates/pod-incus/tests/images.rs`,
  `tests/common/raw.rs`) and the Done of T-1157.
- Not measured: the error of the write and of the read on macOS; the
  behaviour of a paused clock beside a real socket on macOS.

## Approach

Run `cargo test -p pod-incus --all-features --test images` on macOS (the
job `test` with the filter, or a local run) with `--nocapture` and print
the error of the write and the state of the socket at the cut. Find the
cause in the client (`Client::answer_after_cut`: a write that blocks on
macOS, with no error after the peer closed) or in the stand-in (`Close`,
`Hold`, `Shut`: the shutdown of one side does not give EPIPE there). A fault
of the client gets its fix and a test that holds on Linux too; a fault of
the stand-in gets a form that macOS can give. Each test of a socket gets
a bound that ends the test with a named failure, not the limit of the job
(the test of `start_paused` has no bound of real time). Add a per-test
limit of real time to the step "Test" of the macOS jobs (T-938 gives the
same for the jobs `cross`), so that one hung test does not hide the later
binaries.

## Prove

```sh
cargo test -p pod-incus --all-features --test images
```

The job `test (macos-15)` and `test (macos-15-intel)` of the next
`nightly.yml` run end in less than 60 minutes.

## Done

2026-11-24, partial (this commit; the next `nightly.yml` run decides).

The cause. The log of both jobs:
`an_upload_that_incus_refuses_and_closes_gives_the_answer_of_incus` and
`an_error_envelope_over_the_bound_after_a_cut_gives_too_large_with_its_words`
(the stand-in `Close`) passed in less than 0.1 s; the two tests that use
`Hold` and `Shut` did not end. Both forms shut the read side of the
stand-in. XNU (`apple-oss-distributions/xnu`, `bsd/kern`):
`soshutdownlock_final` calls only `sorflush` for `SHUT_RD`, and
`pru_shutdown` (`uipc_shutdown`, `unp_shutdown`: `socantrcvmore` of the
peer) only for `SHUT_WR`. `sorflush` drops the receive queue, sets its
`sb_hiwat` to 0 and `SB_DROP` (a later append is dropped with no error),
and calls no `uipc_rcvd`, which is the one call that gives the send space
back to the writer and wakes it. `filt_sowrite_common` gives a Unix socket
the space `MIN(sbspace(so_snd), sbspace(so2->so_rcv))`, 0 here, and
reports EOF only for `SS_CANTSENDMORE` of the writer, which nothing sets.
So on macOS a writer that waits when its peer shuts the read side waits
for ever, and no EPIPE comes; `Shut` then shut the write side too, which
ends only the read of the client. On Linux (`net/unix/af_unix.c`,
`unix_shutdown`) a `SHUT_RD` sets `SEND_SHUTDOWN` on the peer and wakes
it: EPIPE. A close (`unp_disconnect`) sets `SS_CANTSENDMORE` and
`SS_CANTRCVMORE` on the peer on both systems, which is why `Close` passed.
The product had a part in it: the write of a request (`wire::send`) had no
bound, so a peer that reads nothing and keeps the connection open held the
call with no end on each OS, and the test with the paused clock had no
timer at all.

The change. `Client::request` writes each request through
`pod_proxy::write_limit::WriteLimit` with `Settings::write_timeout` (30 s
of no progress). A stall is a cut, as EPIPE and a reset are: the crate
reads the answer that is there within `LATE_ANSWER` and gives it, else the
`Io` error `TimedOut` of the write. An error of the reader of a payload
(`wire::from_payload`, `wire::of_payload`) keeps its kind and its text and
is no cut, so a payload that fails with `TimedOut` or `BrokenPipe` waits
for no answer. The doc of `Settings::write_timeout` and of `Client` and
the README say so. The stand-in `tests/common/raw.rs` gives each cut on
both systems: `Hold` keeps the connection and reads nothing (the write
stalls to its bound), `Shut` shuts the read side, reads the queue and
closes (EPIPE and the end of the read, no reset). Each call of the paused
tests has a bound (600 s of the paused clock), so a hang is a named
failure.

Tests (`tests/images.rs`):
`an_answer_that_stalls_after_a_cut_ends_at_its_short_bound` (the whole
answer at `write_timeout`; a stalled body is `AnswerTimeout` at
`write_timeout` + 5 s, and + 2 s with an `answer_timeout` of 2 s), the new
`an_upload_that_incus_stops_reading_ends_at_the_bound_of_the_write`
(`Io(TimedOut)`, class `Timeout`, at 7 + 5 s), and in `wire.rs`
`an_error_of_the_payload_is_not_a_cut_of_the_socket`. On the code before
(the plant `incus-request-write-unbounded`: no `WriteLimit`) the two tests
of `images` fail in 0.08 s with "the call ends at the bound of the write:
Elapsed(())": the hang of macOS, made on Linux by a peer that reads
nothing. On Linux: `cargo test -p pod-incus --all-features --test images`:
9 passed, and the binary passed 20 runs of 20 in a loop; `cargo test -p
pod-incus --all-features`: 79 passed; `cargo clippy -p pod-incus
--all-targets --all-features -- -D warnings`, `cargo doc -p pod-incus
--no-deps --all-features` with `-D warnings` and `cargo fmt --all --check`
pass; `sh scripts/plant-each.sh --apply`: 0 stale. The check of
`check-macos.sh` for `pod-incus` alone (`cargo check --tests` for
`x86_64-apple-darwin` with zig): 0 faults.

For the next nightly: the jobs `test (macos-15)` and `test
(macos-15-intel)` run the 9 tests of `images` of `pod-incus` in seconds,
and the step "Test" goes on to the later binaries. A failure of `Shut` on
macOS (an error other than `BrokenPipe`) or of `Close` names the error of
the write. T-1303 gives each test binary of those jobs a limit of real
time.

2026-11-25, `nightly.yml` run 45504345202 at `6f5f4951`: the jobs `test (macos-15)` and `test (macos-15-intel)` ran the four tests of `images` of `pod-incus` in less than 1 s each (`an_answer_that_stalls_after_a_cut_ends_at_its_short_bound`, `an_upload_that_incus_closes_with_no_answer_gives_the_error_of_the_write`, `an_upload_that_incus_stops_reading_ends_at_the_bound_of_the_write`, `an_upload_that_incus_refuses_and_closes_gives_the_answer_of_incus`: `ok`), and the step "Test" went on to each later binary: 557 binaries and the doc run ended in 21 minutes (macos-15) and 25 minutes (macos-15-intel) in place of the cancel at 60 minutes. Each macOS run of the stand-in cuts (`Shut`, `Hold`, `Close`) gave the expected error. The later binaries of those jobs show a new failure in `pod-core` (T-1359). Set to `done`.

# T-1303: The step "Test" of the jobs `test` of `nightly.yml` has no limit for each test binary, so one hung binary hides the later binaries of macOS and Windows

**Source:** T-1298: `nightly.yml` run 45452272145, the jobs `test (macos-15)` and `test (macos-15-intel)`, cancelled at 60 minutes in `images` of `pod-incus`.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The step "Test" of the job `test` (`.github/workflows/nightly.yml`, the
rows macOS and Windows) runs `cargo test --workspace --no-fail-fast` with
only the limit of the job (`timeout-minutes: 60`). A test that does not end
holds the step until the job is cancelled: each binary after it does not
run, and the log names no result for them. In run 45452272145 one test of
`pod-incus` hid each later binary of the workspace on both macOS jobs. The
jobs `cross` have a limit for each binary (`timeout -k 30 2700`, T-938);
the jobs `test` do not. macOS has no `timeout` command in its base system.

## Premise

- Read: the step "Test" and the step "Run the tests" of `nightly.yml`;
  the logs of the macOS jobs of run 45452272145.
- Not measured: the time of the longest test binary on each runner of the
  job `test`.

## Approach

Build the tests with `cargo test --no-run --message-format=json`, as the
jobs `cross` do, and run each binary under a limit of real time: a small
portable runner (a `perl -e 'alarm N; exec @ARGV'` line on macOS, which
the runner image has, or a script of `scripts/ci/` that kills the process
group at the limit) that also prints the seconds of each binary. A binary
at its limit is a failed binary; the step runs the others and fails at the
end with the count. Take the limit from the measured times (the longest
binary, and a margin). Keep the exclusion of `pod-gsr` on Windows ARM64.

## Prove

```sh
python3 -I scripts/check-workflows.py
```

A local run of the runner on a planted binary that sleeps past the limit
gives a failed binary, and the binaries after it run. The
next `nightly.yml` run prints the seconds of each binary on the jobs
`test`.

## Done

2026-11-24, partial (this commit; the next `nightly.yml` run decides the
jobs of macOS and Windows).

The change. `scripts/ci/limit.sh SECONDS COMMAND` runs a command with a
limit of real time: GNU `timeout` (Linux, `bash` of Git for Windows), else
`gtimeout`, else perl (`fork`, `setpgrp`, `alarm`; the base system of
macOS has perl and no `timeout`). At the limit it sends TERM to the process
group, KILL 30 s later, and exits with 124. It prints the seconds and the
exit status of each command, and a line with the name at the limit.
`scripts/ci/test-limited.sh BINARY_SECONDS DOC_SECONDS ARGS` runs `cargo
test ARGS --tests` with `limit.sh` as the runner of each test binary
(`CARGO_TARGET_<HOST>_RUNNER`), then `cargo test ARGS --doc` under one
limit, and fails at the end when one run failed. The runner keeps the
filters, the environment and the working directory of each test as cargo
sets them, and `--no-fail-fast` lets the step go on after a hung binary.
The step "Test" of the jobs `test` calls it with 1200 s for each binary
and 1800 s for the doc tests, and keeps `--exclude pod-gsr` on Windows
ARM64; the step "Test pod-gsr" runs under `limit.sh` with 1200 s. The job
`cross` takes `limit.sh` (2700 s, as before) in place of its own `timeout`
and `date` lines. The limits are not measured: the log of the next nightly
has the seconds of each binary.

The local run, on Linux, with a tiny crate (a test that sleeps 600 s, a
test that passes, a doc test) and limits of 3 s and 60 s: for both tools
(`timeout`, and perl with `LIMIT_TOOL=perl`) the step printed "no end after
3 s" with the path of `a_hangs`, cargo named `--test a_hangs` as the failed
target, `b_passes` and the doc test ran and passed, and the step exited 1
with "test runs that failed: 1". The perl path returned the exit status of
a command (3), 124 at the limit, 127 for a program that does not exist, and
left no orphan of a command that started a child. `python3 scripts/
check-workflows.py`: 0 faults. `shellcheck` is not installed here: not run.

For the next nightly: the log of each job `test` shows `== N s, exit 0:
PATH` after each test binary (read the longest and set the limits from
it), and the jobs end in the time of the build and the tests. A hang
shows `limit.sh: no end after 1200 s` with the binary, the step goes on,
and it fails at the end. The Windows jobs must run `limit.sh` with the
`timeout` of Git for Windows (not `timeout.exe` of Windows: the check
`--version` selects the GNU one) and the cargo runner through `sh`
(`cygpath -m` gives the path). The macOS jobs must use the perl path.

2026-11-25, `nightly.yml` run 45504345202 at `6f5f4951`: the four jobs `test` print the line `== N s, exit RC: PATH` after each binary (one line for each of the 557 binaries and one for the doc run on macos-15, macos-15-intel and windows-2025, and 553 binaries on windows-11-arm, which skips `pod-gsr`), and the step goes on after a failed binary and ends with "test runs that failed: N" (1 in macos-15, macos-15-intel and windows-11-arm, 0 in windows-2025). The perl path of macOS and the `timeout` of Git for Windows both work. No binary met its limit, so `limit.sh: no end after` did not print: the hang path is proved only by the local run above. The longest test binary of each job: macos-15 57 s (`new_address`), macos-15-intel 70 s (`new_address`), windows-2025 52 s (`new_address`), windows-11-arm 54 s (`new_address`); the doc tests took 19 s, 37 s, 22 s and 23 s; the step of `pod-gsr` took 31 s. The limits were 1200 s for a binary and 1800 s for the doc tests. They are now 300 s and 600 s (a margin of 4 times over the longest binary), and the step of `pod-gsr` has 300 s. `python3 -I scripts/check-workflows.py`: 0 faults. Set to `done`.

# T-1325: `ci.yml`: the job `static (aarch64-apple-darwin, macos-15-intel)` met its limit of 40 minutes in "Build the probe"

**Source:** `ci.yml` run 45487233017 at `25747d3b`: the job `static (aarch64-apple-darwin, macos-15-intel, false)` was cancelled at 40 minutes while `rustc` ran in the step "Build the probe"; each other job passed.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The job `static` of `.github/workflows/ci.yml` has `timeout-minutes: 40`. In
run 45487233017 the cross build of the probe for `aarch64-apple-darwin` on
the Intel runner `macos-15-intel` ran 39 minutes in "Build the probe" and
the job was cancelled at the limit (the log ends with "The operation was
canceled" and two orphan processes, `cargo` and `rustc`). The job `all` then
failed, and so did the run. In run 45432751161 (green) the same job took
23.1 minutes (the step 22.5 minutes), the job of `x86_64-apple-darwin` 23.9
minutes and the jobs of Windows 19.7 and 24.5 minutes. The job of this
target has not run to its end since: each later run of `ci` on `main`
(45494344023 and the ones after it) was cancelled by the next push within
20 minutes.

## Premise

- Read: the jobs and the steps of runs 45487233017, 45494344023 and
  45432751161; the log tail of the job of the first.
- Not measured: whether the 39 minutes come from a slow runner, from a
  build that is longer than before (the commits between the two runs
  add `pod-tpm` and change `pod-extract`, `pod-link`, `pod-term`, `pod-dns`
  and `pod-turn`), or from a hang in
  `rustc`; the time of the step in the runs between 45432751161 and
  45487233017.

## Approach

Read the next `ci` run of `main` that ends. Take the seconds of "Build the
probe" of each target of macOS and Windows from the last five runs that
ended. If the step is near its limit in more than one run, raise the limit
of the job for the rows of macOS (a `timeout-minutes` that the matrix row
gives) and find the part of the build that grew. If it is one slow runner,
write the measurement here and close the entry with the times of five runs.
Do not hide a hang: a build of one probe has no reason to run 16 minutes
longer than its twin for another target of the same host.

## Prove

```sh
python3 -I scripts/check-workflows.py
```

The next five `ci` runs that end show the job `static (aarch64-apple-darwin,
macos-15-intel)` with its time; the entry closes with those times.

## Done

2026-11-25, this commit. The matrix of the job `static` in `ci.yml` has the
field `minutes`. The two rows of macOS have 60, the other rows take the
default of 40: `timeout-minutes: ${{ matrix.minutes || 40 }}`. The measures
below show a slow runner (the whole build is slower, with no stall), so the
limit is the fix. `python3 -I scripts/check-workflows.py`: 0 faults. Not
done: the next five `ci` runs that end must show the macOS rows with their
times, and the part of the build that grew (the dependencies or the last
crate) is not found.

Measures, 2026-11-25:

Seconds of "Build the probe" (job total in brackets), from the
jobs of five `ci` runs. The runner of each macOS row is `macos-15-intel`.

| Run (commit) | aarch64-apple-darwin | x86_64-apple-darwin | x86_64-pc-windows-msvc | aarch64-pc-windows-msvc |
| --- | --- | --- | --- | --- |
| 45432751161 (`47a15cd`) | 1350 (1388) | 1408 (1435) | 1355 (1470) | 1131 (1184) |
| 45487233017 (`25747d3`) | cancelled at 2358 (2422) | 1128 (1164) | 1238 (1273) | 1151 (1202) |
| 45543054726 (`45aa8e5`) | 1116 (1170) | 1270 (1308) | 862 (900) | 1223 (1281) |
| 45548340457 (`469f084`) | 1880 (1928) | 1031 (1056) | 1012 (1048) | 1103 (1154) |
| 45561305578 (`3e95e54`) | cancelled at 2353 (2431) | 1234 (1263) | 1361 (1441) | 1144 (1197) |

The step of the three other targets stays between 862 s and 1408 s in each
run. The step of `aarch64-apple-darwin` takes 1116 s to 1350 s in three
runs, 1880 s in one, and met the limit in two (runs 45487233017 and
45561305578): a spread of more than two times for the same build on the
same runner label.

The log of the job 139025410312 (run 45561305578) shows no hang. The lines
`Compiling` come at a steady rate until `pod-gsr` at 07:05:31Z (no gap of
more than 2 minutes). The probe `static-probe` starts at 07:05:37Z, 29
minutes after the step started (a green run needs 19 to 22 minutes for the
whole step), and it has no end at the cancel at 07:14:59Z. So the whole
build runs slower on that runner (the dependencies took 29 minutes), and the
last crate had run 9 minutes when the job was cancelled. The log does not
show how long the last crate needs in a green run.

2026-12-03, closed with the times of the runs that ended. In the last 100 runs of `ci.yml` that ended (2026-11-24 to 2026-12-02), 119 jobs of the macOS rows of `static` passed: 824 s at least, 1266 s at the median, 1634 s at the 90th percentile, 2094 s at most (35 minutes, run 46937497728); none ran 40 minutes, and none met the limit of 60. The two jobs cancelled at 2422 and 2431 s (runs 45487233017 and 45561305578) are the ones of this entry, under the limit of 40; the others were cancelled with their run. The last five runs that ended, the job and the step "Build the probe" in seconds:

| Run | aarch64-apple-darwin | x86_64-apple-darwin |
| --- | --- | --- |
| 46968835985 | 921 (891) | 1350 (1304) |
| 46946655018 | 1396 (1335) | 1575 (1517) |
| 46896526835 | 1133 (1096) | 1131 (1098) |
| 46884055278 | 1339 (1296) | 1413 (1377) |
| 46877144500 | 1156 (1113) | 1101 (1074) |

The step of the two rows of Windows took 584 to 1421 s in the same runs. The limit of 60 holds a margin of 70 % over the longest job, so no cache or split is necessary; a cache of `target/` for a release build of each row of macOS would take 2 of the 10 GB of the caches of the repository. No workflow change.

# T-1326: Three readers of the fields after the name in `/proc/PID/stat`: `pod-hostprobe`, `pod-supervise` and `pod-enter`

**Source:** T-1297 and T-1296 (a finding of their work: the readers that take the fields after the last `)`).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Three crates read the fields of `/proc/PID/stat` after the name with code
of their own: `pod_hostprobe::probes::files::tty_nr`,
`pod_supervise::launcher::tree::parent_of` and
`pod_enter::title::after_name`. Each finds the last `)` and splits the
rest. The bodies are not token clones, so `codegraph.py dups` does not
flag them, but they do the same work (the ruling "Shared code"). A fix of
the rule (a name with `)` or spaces, the short text of qemu-user that T-1296
found) must be made three times.

## Premise

- Read: the three functions, and the Done of T-1296 (qemu-user writes 44
  fields and no map).
- Not measured: a reader of the same fields in other crates
  (`python3 -I scripts/codegraph.py similar proc stat fields`).

## Approach

One function in `pod-core` (or `pod-hostprobe`, if each user depends on
it already): the fields after the name of a stat text as a slice of
`&str`, with the name up to the last `)`. Each of the three readers takes
it and keeps its own field index and refusal text. A unit test with a
kernel text, a name with `)` and spaces, and the text of qemu-user.

## Prove

```sh
cargo test -p pod-core -p pod-hostprobe -p pod-supervise -p pod-enter --all-features
python3 -I scripts/codegraph.py similar proc stat fields
```

## Done

2026-11-24, this commit. A move with no change of behaviour.

The change. `pod_core::proc_stat::after_name` (`crates/pod-core/src/proc_stat.rs`):
the fields after the command name of a text of `/proc/PID/stat`, field 3
first, the name up to the last `)`, with no check of the count of the
fields (qemu-user and a kernel before 3.5 write 44, a new kernel 52).
`pod-core` is a dependency of each user already. The readers take it,
each with its own field index and refusal text:
`pod_hostprobe::probes::files::tty_nr` (index 4),
`pod_supervise::launcher::tree::parent_of` (index 1) and `pod-enter`'s
`title::map_of` and `title::threads_of` (its own `after_name` is
removed; `field` keeps the count from field 3). The search
(`python3 -I scripts/codegraph.py similar proc stat fields` and a search
of `rfind(')')` and `rsplit_once(')')`) found five more readers in tests,
which take it too: `crates/pod-hostprobe/tests/host_rows/rows.rs`,
`crates/pod-enter/tests/userns/pid.rs`, `crates/pod-guest/src/tests.rs`
(`gone`), `crates/pod-lab/tests/lab/hosts.rs` and
`crates/pod-lab/tests/lab/hosts_payload.rs`. No other reader of the
crates splits the text after the name. The patch of the plant
`hostprobe-tty-nr-field-shifted` has the new body of `tty_nr`.

The tests. The unit test
`proc_stat::tests::the_fields_start_after_the_last_parenthesis_of_the_name`
takes a kernel text of 52 fields, a name with a space and a `)`, the text
of qemu-user of 44 fields (field 20, the threads, is 3), a text with no
field after the name, and a text with no `)`. `cargo test -p pod-core -p
pod-hostprobe -p pod-supervise -p pod-enter --all-features`: before the
change 681 passed, 0 failed in 24 binaries; after it 682 passed (the new
unit test), 0 failed. `cargo clippy -p pod-core -p pod-hostprobe -p
pod-supervise -p pod-enter -p pod-guest -p pod-lab --all-targets
--all-features -- -D warnings` and `cargo fmt --all --check` pass. The
plant `hostprobe-tty-nr-field-shifted`: with it,
`probes::files::tests::the_field_tty_nr_follows_the_name_in_parentheses`
fails (exit 101); without it, it passes. `sh scripts/plant-each.sh
--apply`: 0 stale. `python3 -I scripts/codegraph.py dups`: no new
finding.

# T-1343: `pod-core`: one temp directory and one temp file with a random name (PodUtils/podnet#711, lesson 5 of PodUtils/podvm#567)

**Source:** PodUtils/podnet#711 (COORD-119 of podnet, PodUtils/podnet@T-545), the answer to the ask of PodUtils/podvm#567 (COORD-180, lesson 5). T-932 holds the check of the temp files of this repository and names the shared helper of `pod-core`; this entry is that helper, with the public API that podnet asks for.
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

A path that a program names with its pid alone is not new. In a PID namespace (a pod, a container) two processes that share a directory can have the same pid, and the second one takes or removes the path of the first. podnet has about 15 such paths: the socket of `warp run`, the `resolv.conf` of the netns backends, the probe files of `doctor` and the temp file of an atomic write of its state. `pod_core::files::create_new_private` gives `O_EXCL` with mode 0600, but `pod-core` has no public function that makes a new name: `random_name` of `crates/pod-core/src/files/socket.rs` is private.

podnet asks for two functions in `pod_core::files` and a test:

1. `new_temp_dir(parent: &Path, prefix: &str) -> io::Result<PathBuf>`: the name `PREFIX-RANDOM`, `mkdir` with mode 0700, a new name on `EEXIST` up to a bound of tries, never a name from the pid or the clock alone.
2. `new_temp_file(parent: &Path, prefix: &str, suffix: &str) -> io::Result<(PathBuf, File)>`: the same rule for the name, `O_CREAT | O_EXCL`, mode 0600.
3. A test that pins the class: two calls with the same prefix in one directory give two paths, and a path that exists is never opened or removed.

Until a tag has them, podnet writes one function in `podnet-core` with the same contract, and a check refuses `process::id()` in a path of its code. When the tag is out, podnet takes it and removes its copy.

This repository makes the same fault in its own code. The names of its temp paths:

- The pid and a counter, with no random part: `temp_name` of `crates/pod-core/src/files/replace.rs` and the temp file of `crates/pod-core/src/files/own.rs` (the create is exclusive, but two processes of one pid and one counter value make the same name); `crates/pod-actions-store/src/git.rs` and `crates/pod-hostprobe/src/writable.rs`; `crates/pod-warp/src/lib.rs`; `crates/pod-rootfs/src/write/follow.rs`.
- The pid alone: the temp file of `crates/pod-actions-store/src/store.rs` (`std::fs::write` follows a link and truncates a file that is there), `crates/pod-hostprobe/src/probes/files.rs`, `access.rs` and `cgroup.rs`.
- The pid and the clock: `crates/pod-enter/src/stage.rs` and `fuse.rs` (`mnt-PID-NANOS`), `crates/pod-supervise/src/table.rs` (`TABLE.PID.NANOS.partial`), `crates/pod-link/src/unix.rs` (a hash of the pid and the clock).
- The pid and a tag, and a directory that is there is taken: `scratch_dir` of `crates/pod-guest/src/scratch.rs` returns the path on `AlreadyExists`, so a second process of the same pid and tag shares the directory of the first (the QMP socket and the serial log of a guest go there).
- A name with a random part already: `random_name` and `make_stage` of `crates/pod-core/src/files/socket.rs` (the rule that podnet asks for, in a private copy: 8 tries, mode 0700, a new name on `AlreadyExists`) and the name of `crates/pod-hostprobe/src/exec.rs` (the pid, a counter and a nonce).
- The tests of about 40 files name a directory in `std::env::temp_dir()` with the pid alone (`pod-relay`, `pod-offline`, `pod-tls`, `pod-proxy`, `pod-testkit`, `pod-acme` and more).

## Premise

- Read: PodUtils/podnet#711 (the author is a MEMBER); `crates/pod-core/src/files/socket.rs` (`random_name`, `make_stage`), `replace.rs` (`temp_name`), `files.rs` (`create_new_private`), `entropy.rs` (`OsEntropy`); a search for `process::id()` in `crates/*/src`.
- Read: T-932 (open, the audit of the temp files of this repository, the same lesson 5). It names "one shared helper of `pod-core`" and has no API, no consumer and no test. This entry is the helper: T-932 moves the places of the list above to it and adds its check of CI.
- The search `python3 -I scripts/codegraph.py similar temp directory random name` finds no public function that makes a new name. `random_name` is the one copy of the rule.
- Not read: the code of podnet (`podnet-core`, `state.rs`, the netns backends); its 15 paths are as the issue lists them.
- Not measured: whether `getrandom` fails under a seccomp filter in a consumer. `OsEntropy` returns `NoRandom` then; see the Approach.
- `RandomState::new()` keeps its keys in a thread-local value that a `fork` without `exec` copies, so a forked child repeats the names of its parent. The ask names the hasher keys; the Approach reads the system source first for this reason. Decide at the work: the tests show which of the two the contract holds.

## Approach

1. `pod-core`: a new module `files::temp` of `pod-core` (its own source file; the source files stay under 500 lines, and `files.rs` has 344) with `new_temp_dir` and `new_temp_file`, re-exported by `files.rs`. A shared private function makes the random part: 16 hex digits from `OsEntropy`; when the system gives no bytes, the hasher keys with the pid and the clock mixed in, so that a name is never a guess that matters (the create is exclusive). `PREFIX-RANDOM` for the directory; `PREFIX-RANDOMSUFFIX` for the file. A bound of tries (8, as `NAMES` of `socket.rs`) with a new name on `EEXIST`; the last `EEXIST` is the error after the bound. The directory has mode 0700 and the file mode 0600, set whole after the create where the umask can take bits away, and `O_NOFOLLOW` on Unix. A prefix or suffix with a `/`, a NUL byte or a `..` is `InvalidInput`. A path that exists is never opened, removed or changed. On Windows the same API uses `create_new_private` and a private directory (the module `closed_win`).
2. Move the copies of this repository: `random_name` and `make_stage` of `socket.rs` use the new function (the stage keeps its short name: one prefix of 3 bytes), then the temp names of `replace.rs` and `own.rs`, `pod-hostprobe` (`exec.rs`, `writable.rs`, `probes/`), `pod-enter` (`stage.rs`, `fuse.rs`), `pod-guest` (`scratch.rs`: a directory that exists is then an error, or a new name; read its callers first), `pod-actions-store`, `pod-link` (`unix.rs`), `pod-rootfs` (`write/follow.rs`), `pod-warp` (`lib.rs`) and `pod-supervise` (`table.rs`; read T-872 first: its sweep reads the staging directory). A place whose name a reader must find again keeps the prefix and gains the random part; its reason goes in a comment. Do it in the order of the list, one crate in a commit.
3. The tests of the tests: the directories of the tests take `new_temp_dir` through `pod-testkit` where the crate depends on it (one helper that removes the directory at the end; `codegraph.py similar` first), and the check of T-932 refuses a new `temp_dir().join(` with a fixed name in product code.
4. Tests in `pod-core` (a test module of `files::temp`): (a) two calls with the same prefix in one directory give two paths; (b) a path that exists, a file, a directory and a symbolic link to a file, is never opened, truncated or removed: with a hook that gives the same random part two times, the second call takes the next name and the first path keeps its bytes; (c) a hook that gives only existing names fails with `AlreadyExists` after the bound, and no path is made; (d) the modes are 0700 and 0600 with a umask of 0; (e) a prefix with a `/` is refused; (f) two processes of the same pid in a PID namespace (a test with `unshare` that skips where it is not allowed) make two paths. A plant: the name from the pid alone makes (a) or (f) fail.
5. Release: the next tag has the functions. Answer PodUtils/podnet#711 and PodUtils/podvm#567 with the tag by a COORD issue (the hand-off of the release). podnet takes the tag and removes its copy.

## Prove

```sh
cargo test -p pod-core --all-features files::temp
cargo test --workspace --all-features
python3 -I scripts/codegraph.py similar temp directory random name
grep -rn "process::id()" crates --include=*.rs
sh scripts/agent/check.sh
```

## Done

2026-11-25 (partial). Steps 1 and 4, and the first moves of step 2.

- `9a6b9933`: the module `files::temp` of `pod-core`, re-exported by
  `files.rs`: `new_temp_dir(parent: &Path, prefix: &str) ->
  io::Result<PathBuf>` and `new_temp_file(parent: &Path, prefix: &str,
  suffix: &str) -> io::Result<(PathBuf, File)>`. The random part is 16 hex
  digits from `OsEntropy`; when the system gives no bytes, the hasher keys
  with the pid, the clock and a counter. 8 tries; the error after the bound
  has the kind `AlreadyExists`. Mode 0700 and 0600, set whole after the
  create (the directory through a descriptor with `O_NOFOLLOW`). A prefix
  or a suffix with a path separator, a NUL byte or `..` is `InvalidInput`.
  On Windows, `closed_win::create_new_private_dir` makes the directory with
  its private access list in one `CreateDirectoryW`. 10 tests of
  `files::temp`, (a) to (f) and the fallback with no random bytes; (d) runs
  a child with a umask of 0 and of 0277; (f) runs two children, each pid 1
  of a PID namespace of a user namespace, and skips where the host refuses
  the namespace (it ran on this host). The decision of the Premise: the
  system source, as the fork of a child copies the keys of the hasher.
  Plants: `core-temp-name-from-the-pid` (caught by (a) and (f)) and
  `core-temp-dir-mode-from-the-umask` (caught by (d), mode 500).
- `f934bf9b`: `random_name` and `make_stage` of `files/socket.rs` are gone:
  the stage is `new_temp_dir(parent, ".pb")`, the same name of 20 bytes,
  and the link of `socket/alias.rs` takes the same loop with `symlink(2)`.
- The commit of this Done: `temp_name` of `files/replace.rs` and the
  temporary file of `files/own.rs` take the loop of `files::temp`
  (`.NAME-RANDOM.tmp`, the mode of the replace before the first byte). A
  file at a temporary name now gives a new name, not a failed replace. Fix:
  `create_private` removed the path at its temporary name before the
  create, so it removed the file of another process of the same pid; the
  new test `a_file_at_a_name_of_the_pid_stays` fails on the old code (a
  file of the 256 planted names is gone) and passes on the new. The plants
  `core-replace-removes-a-file-it-did-not-make`, `core-store-shares-one-temp-name`
  and `core-bind-long-at-the-stage` follow the new lines; each is caught.
- Measured: `cargo test -p pod-core --all-features`: 116 lib tests and 21
  integration tests pass; clippy of pod-core for the host, and
  `cargo check -p pod-core --tests` for `x86_64-pc-windows-gnu`,
  `x86_64-apple-darwin` and `x86_64-unknown-linux-musl`, pass. FreeBSD was
  not built (no target here).

2026-11-25 (partial, the second pass). Step 2 for seven crates, one crate
in a commit, and one function of `pod-core`:

- `a345ca54`, `pod-hostprobe`: `exec.rs` takes `new_temp_file`
  (`.pod-hostprobe-exec-RANDOM`); its private name and loop are gone.
  `writable.rs`, `probes/files.rs`, `probes/access.rs` and `cgroup.rs` take
  `probes::unique` (the pid and 8 random bytes of `getrandom`), now
  visible to the crate: the raw exclusive create is the instrument of the
  probe, and `new_temp_file` sets the mode after the create, which a file
  system can refuse (a wrong verdict). The test
  `a_probe_file_never_takes_the_file_of_another` holds two names and a file
  that is there kept; the plant `hostprobe-exec-probe-overwrites` (a name
  of the pid, written over) follows and is caught.
- `05b808b6`, `pod-enter`: the tmpfs and FUSE mount directories are
  `mnt-RANDOM` (`new_temp_dir`). New test `each_mount_directory_is_new`.
- `36c7878c`, `pod-actions-store`: `Store::put` takes
  `pod_core::files::replace` (mode 0644); the old `std::fs::write` to
  `SHA.tar.tmpPID` followed a link. The fetch directory is
  `fetch-COMMIT-RANDOM`. The crate depends on `pod-core` (no default
  feature). New tests `a_put_never_writes_through_a_link_at_a_name_of_the_pid`
  (fails on the old code) and `two_fetches_of_one_commit_take_two_directories`.
- `68441371`, `pod-link`: the stage of `bind_private` is
  `.pod-link-RANDOM` (`new_temp_dir`, the same length); the private
  `nonce` is gone. New test `each_bind_takes_a_new_stage_and_leaves_none`.
- `bc98ebe1`, `pod-core`: `new_temp_with(parent, prefix, suffix, create)`,
  the names and the bound of `files::temp` with the create of a caller (a
  node by `mknodat` on a descriptor). New test
  `the_create_of_a_caller_takes_the_same_rule`.
- `86df91db`, `pod-rootfs`: the temporary device node is
  `SCRATCH_PREFIX-RANDOM` (`new_temp_with`), 8 tries; the old loop had no
  bound. New test `a_replaced_node_never_takes_a_name_of_another_run` (the
  `mknod` arm ran on this host).
- `b426dba6`, `pod-warp`: `test_dir` (tests only) takes `new_temp_dir`.
  New test `two_test_directories_of_one_tag_differ`.
- `c8cca46b`, `pod-supervise`: `create_locked` makes
  `containers.json-RANDOM.partial.new` (`new_temp_file`), locks it and
  names it `containers.json-RANDOM.partial`: the sweep of T-872 finds the
  suffix `.partial` and never sees the file unlocked. The removals before
  the create, which took a file of another writer of the same pid, are
  gone. New test `each_temp_file_of_a_write_is_new`; the plant
  `supervise-table-temp-unlocked` follows and is caught.
- Measured: `cargo test --all-features` of each crate: `pod-hostprobe` 200
  lib tests and 10 more, `pod-enter` 273 lib tests (1 ignored) and 47
  more, `pod-actions-store` 23 lib tests and 6 more, `pod-link` 52 lib
  tests and the integration tests, `pod-core` 117 lib tests and 21 more,
  `pod-rootfs` 87 and 3, `pod-supervise` 45 and 1, `pod-warp` 169 and 59;
  each passes. Clippy with `-D warnings` of each crate passes.
  `cargo check --target x86_64-pc-windows-gnu`: `pod-core --tests` and
  `pod-actions-store --tests` pass; `pod-link --lib` for
  `x86_64-apple-darwin` passes. The other crates are Linux or Unix only.

Remains:

- Step 2: `pod-guest` (`scratch.rs`): its test
  `a_scratch_directory_is_named_for_the_run_and_closed_to_others` and the
  callers in podvm take the same directory again for one tag, so a new
  name changes the contract; read the callers in podvm first.
- `probes::unique` of `pod-hostprobe` is a second copy of the rule of the
  random part (raw `getrandom`, the clock as the fallback). It names paths
  for `mknod`, `symlink` and the raw `open` of the probes; a move to
  `new_temp_with` keeps the raw calls. Decide at step 3.
- Step 3: the directories of the tests through `pod-testkit`, and the check
  of T-932.
- Step 5: the next tag carries the functions; answer PodUtils/podnet#711
  and PodUtils/podvm#567 with it.

2026-11-25, seen: `nightly.yml` run 45603454952 at `cd7cb5a`, the jobs `test (windows-2025)` (139168091494) and `test (windows-11-arm)` (139168091781), step "Test", binary `pod_core`: `files::temp::tests::a_path_that_is_there_is_never_opened_truncated_or_removed` fails at `tests.rs:91` with `Os { code: 5, kind: PermissionDenied, message: "Access is denied." }`. T-1444 holds it. The test `warp_exec_finds_warp_up_of_another_state_directory` of `pod-warp` failed on macOS because `test_dir` takes a name of 16 more hex digits than before: T-1446 (done).

2026-12-03 (partial, the third pass). Step 2 is complete for the product
code: a search for `process::id()` in `crates/*/src` finds no other name of
a path outside the tests (`pod-supervise/src/lib.rs` makes an id, not a
path; `pod-core/src/files/temp.rs` mixes the pid into the fallback).

- `81ceeaf`, `pod-guest`: `scratch_dir(&s, tag)` is
  `new_temp_dir(scratch_root, PREFIX + TAG)`: the directory `PREFIX` +
  `TAG-RANDOM`, mode 0700. A directory that is there is never taken; a
  second call with the same tag gives a new directory. The callers in
  podvm (`podvm-windows::scratch_dir`, `windows/plan.rs`, `windows/dos.rs`,
  at its `main`) call it once for each run and keep the path, so the new
  name changes no caller; only the test `podvm_gives_its_names_to_the_guest`
  of `podvm-windows` matches the old name (the release notes give the fix).
  The test `a_scratch_directory_is_new_for_each_run_and_closed_to_others`
  replaces the test of the same directory: the name, the mode, a second
  call that keeps the file of the first directory, and a tag with `..`
  refused. `9dfcd10`: the plant `guest-t1343-scratch-of-the-pid` (a name
  of the pid, a directory that is there taken) fails that test.
- `138d5cd`, `pod-hostprobe`: the decision of the second pass.
  `probes::unique` is gone: `probes::make_new(base, create)` gives each
  scratch path `BASE-RANDOM` through `pod_core::files::new_temp_with`, and
  `create` is the raw call of the probe (`open` with `O_EXCL`, `mknod`,
  `mkdir`), so the raw call stays the instrument and its errno stays the
  answer; a name that is there gives a new name, up to 8. The sites:
  `mknod` of `census.rs` (both rows), the chown target, the exec target,
  `creat($HOME/.pod-hostprobe)`, `creat` at `/`, the directory of
  `move_mount`, the child cgroup of `cgroup.rs` and the write probe of
  `writable.rs`. `make_scratch` (one caller) is gone. `91963b3`: the plant
  `hostprobe-scratch-path-fixed` follows (the exec probe at its fixed path)
  and is caught.
- Measured: `cargo test -p pod-guest --all-features` (229 lib tests, 1
  ignored, and the rest) and `cargo test -p pod-hostprobe --all-features`
  (206 lib tests and the rest) pass; clippy with `-D warnings` of both
  crates passes; no scratch file of a probe stays in `/tmp`.

Remains:

- Step 3: the directories of the tests through `pod-testkit` (about 40
  files name a directory with the pid alone), and the check of T-932.
- Step 5: the next tag carries the functions; answer PodUtils/podnet#711
  and PodUtils/podvm#567 with it.

# T-1359: `pod-core`: three tests of `files::socket` fail on macOS because the temporary directory is longer than their directory of 40 bytes

**Source:** `nightly.yml` run 45504345202 at `6f5f4951`, the jobs `test (macos-15)` (138835537563) and `test (macos-15-intel)` (138835541002), step "Test", binary `pod_core` (lib tests).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Three tests of `crates/pod-core/src/files/socket/tests.rs` fail on both
macOS jobs, in less than 1 s, and pass on each Linux job (the tests are Unix only):

```text
files::socket::tests::a_file_name_longer_than_sun_path_binds
files::socket::tests::a_file_name_past_255_bytes_fails_with_one_clear_line
files::socket::tests::a_socket_that_a_forked_child_holds_until_its_exec_is_stale
thread '...' panicked at crates/pod-core/src/files/socket/tests.rs:27:60:
a temporary directory shorter than the test
test result: FAILED. 99 passed; 3 failed; 0 ignored
```

Each test calls `long_dir(name, 40)`, which makes a directory of exactly 40
bytes under `std::env::temp_dir()`. The temporary directory of macOS
(`/var/folders/XX/YYYY.../T`) and the prefix `pb-NAME-PID` are longer than 40
bytes, so `len.checked_sub(base.len() + 1)` is `None` and the `expect`
panics. On Linux `/tmp` is short. The tests came with T-1114 (2026-11-23)
and T-1209 (2026-11-24); this is the first nightly that runs them on macOS.
The 40 is not a bound under test: each test needs only a directory that is
short enough for a direct `bind` (under the 104 bytes of macOS) or that has
a file name of its own that is long.

## Premise

- Read: the two logs of the jobs, `tests.rs` (`long_dir`, `remove_long`).
- Not measured: the length of the temporary directory on the runner (the
  test of 120 bytes passes, so the directory with its prefix is under 119
  bytes).

## Approach

Add a helper `near_dir(name)` that gives the shortest directory that
`remove_long` can remove: `long_dir(name, base_len + 2)` with `base_len` the
length of `temp_dir().join("pb-NAME-PID")`. Use it in the three tests. Keep
`long_dir` for the tests that need the exact lengths 120. Check that
`dir.join("held.sock")` of the third test stays under 104 bytes on macOS.
Run `scripts/agent/check-macos.sh`.

## Prove

```sh
cargo test -p pod-core --all-features --lib files::socket
```

The jobs `test (macos-15)` and `test (macos-15-intel)` of the next
`nightly.yml` run pass the binary `pod_core`.

## Done

2026-11-25, this commit (the next `nightly.yml` run decides the jobs of
macOS).

The change. `crates/pod-core/src/files/socket/tests.rs`: `near_dir(name)`
gives `long_dir(name, N + 2)`, with `N` the length of the base
`TEMP/pb-NAME-PID` (`base_dir`), so the directory is the base and one
byte. The tests `a_file_name_longer_than_sun_path_binds`,
`a_file_name_past_255_bytes_fails_with_one_clear_line` and
`a_socket_that_a_forked_child_holds_until_its_exec_is_stale` take it in
place of `long_dir(_, 40)`. The tests of 120 bytes keep `long_dir`.
`link_dir` takes `base_dir` too.

The length. The third test binds `held.sock` directly. Its path is
`TEMP` + 1 + `pb-held-PID` (at most 15 bytes) + 2 + 9: 76 bytes for a
macOS `TEMP` of 49 bytes, 87 bytes for a `TEMP` of 60 bytes, under the
104 bytes of macOS.

The proof. On the code before, with `TMPDIR` of 60 bytes on Linux,
`cargo test -p pod-core --all-features --lib files::socket`: 6 passed,
3 failed, each at "a temporary directory shorter than the test" (the
failure of macOS). With the fix: 9 passed with `TMPDIR=/tmp`, with
`TMPDIR` of 49 bytes and with `TMPDIR` of 60 bytes; `cargo test -p
pod-core --all-features --lib`: 104 passed. `sh
scripts/agent/check-macos.sh`: 0 faults. `cargo clippy -p pod-core -p
pod-cloudflare --all-targets --all-features -- -D warnings` and `cargo
fmt --all --check` pass. Not measured: a run on macOS.

2026-11-25, seen: `nightly.yml` run 45603454952 at `cd7cb5a`: the jobs `test (macos-15)` (139168091509) and `test (macos-15-intel)` (139168093296) pass the binary `pod_core`. `cd7cb5a` holds the fix (`2f100201`). The jobs fail in other tests: T-1445 and T-1446.

# T-1360: `pod-cloudflare`: `quick_tunnel_standin_falls_back_to_http2_when_udp_is_dropped` cannot bind its UDP socket on Windows ARM64 (WSAEACCES)

**Source:** `nightly.yml` run 45504345202 at `6f5f4951`, the job `test (windows-11-arm)` (138835537711), step "Test", binary `quick_tunnel_standin`.
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

```text
test quick_tunnel_standin_falls_back_to_http2_when_udp_is_dropped ... FAILED
thread '...' panicked at crates\pod-cloudflare\tests\quick_tunnel_standin.rs:223:63:
a UDP socket on the edge port: Os { code: 10013, kind: PermissionDenied, message: "An attempt was made to access a socket in a way forbidden by its access permissions." }
test result: FAILED. 12 passed; 1 failed
```

The test binds a UDP socket on the number of the port of the stand-in edge,
which is a TCP port that `edge::listen` took with `127.0.0.1:0`. The same
test passes on `windows-2025` in this run. On Windows a bind to a port that
is in an excluded range (Hyper-V, WinNAT) or that another socket holds with
an exclusive use gives 10013, not 10048 (address in use). The ports of TCP
and UDP are separate, so a free TCP port is not a free UDP port. The cause
is not known: a reserved range of the runner image, or another socket that
holds the port.

## Premise

- Read: the log of the job, `quick_tunnel_standin.rs` (lines 216 to 230),
  `src/standin/edge.rs` (`listen`).
- Not measured: `netsh int ipv4 show excludedportrange protocol=udp` on the
  runner; how often the failure happens (one run seen); which other socket
  holds the port.

## Approach

Print the excluded UDP ranges and the owner of the port in the step when the
bind fails. Then make the test take a stand-in whose TCP port is also a free
UDP port: bind the UDP socket first (`UdpSocket::bind("127.0.0.1:0")`), take
its port, and bind the TCP listener of the edge to that port, with a retry of
the pair a few times on `AddrInUse` or `PermissionDenied`. A fault of the
runner image alone (an excluded range) skips the test with the reason, as a
missing capability does (`pod_testkit::host`), and the job prints the line.
Do not weaken the check of the leg `http2`.

## Prove

```sh
cargo test -p pod-cloudflare --all-features --test quick_tunnel_standin
```

The job `test (windows-11-arm)` of the next `nightly.yml` run passes the
binary `quick_tunnel_standin`.

## Done

2026-11-25, this commit (the next `nightly.yml` run decides the job
`test (windows-11-arm)`).

The change. `pod_cloudflare::standin::edge::listen_at(addr)` (in place
of `listen`) binds the edge on a given address and gives the error to the
caller. `Standin::start_at(edge)` starts the stand-ins with the edge on
that address and gives a bind error; `Standin::start` and
`Standin::start_here` take `127.0.0.1:0` as before. In
`crates/pod-cloudflare/tests/quick_tunnel_standin.rs`, `standin_with_udp`
binds the UDP socket first on `127.0.0.1:0` and then the edge on its
port. On `AddrInUse` or `PermissionDenied` of either bind it takes a new
pair, at most 8 times. When each try is refused, the test skips with
the errors, and on Windows it prints the excluded ranges of
`netsh int ipv4 show excludedportrange` for UDP and TCP. The check of the
leg `http2` and of the QUIC packets on the silent socket do not change.

The proof. `cargo test -p pod-cloudflare --all-features --test
quick_tunnel_standin`: 13 passed; the test
`quick_tunnel_standin_falls_back_to_http2_when_udp_is_dropped` passed 10
runs of 10 (2.1 s each). `cargo test -p pod-cloudflare --all-features`:
215 passed. `sh scripts/agent/check-windows.sh`: 0 faults. `cargo clippy
-p pod-core -p pod-cloudflare --all-targets --all-features -- -D
warnings` and `cargo fmt --all --check` pass. Not measured: the failure
on Windows ARM64 (Linux gives no 10013), and the excluded ranges of that
runner.

2026-11-25, seen: `nightly.yml` run 45603454952 at `cd7cb5a`: the job `test (windows-11-arm)` (139168091781) passes `quick_tunnel_standin`. `cd7cb5a` holds the fix (`2f100201`). The job fails in `pod-core` (T-1444) and in the doc tests of `pod-h2` (T-1447).

# T-1361: adoption/podssh/pod-tpm.run: the check of the moved names reads all of `podssh-ssh/src`, and it finds two other structs named `Out`

**Source:** `adoption.yml` run 45524129405 at `a847d777`, the job `adoption (podssh)` (138903109946), step "Each trial of the consumer".
**Category:** defect
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The trial `pod-tpm` of podssh failed at its sixth command, the first run of
this trial:

```text
adoption: podssh at 3001570 with pod-tpm of a847d77
adoption: $ ! grep -rnE --include='*.rs' -e '(fn|struct|enum|trait) (SoftTpm|Fault|Unmet|Out|In|Authorize|Transport)\b' crates/podssh-ssh/src
crates/podssh-ssh/src/io.rs:113:struct Out {
crates/podssh-ssh/src/server/kept_flow.rs:164:pub(in crate::server) struct Out(pub(in crate::server) Arc<Shell>);
adoption: FAILED: ! grep -rnE ... crates/podssh-ssh/src
trials: 1, failed: 1
```

The command checks that the names of the TPM module (`SoftTpm`, `Fault`,
`Unmet`, `Out`, `In`, `Authorize`, `Transport`) leave podssh. It reads the
whole of `PodUtils/podssh:crates/podssh-ssh/src`. Two structs named `Out` in `io.rs` and in
`server/kept_flow.rs` have nothing to do with the TPM, and podssh's main
has them without the patch. The patch is correct: with it applied, the
directory `PodUtils/podssh:crates/podssh-ssh/src/tpm` has no match. The step before it (the
list of the files of `tpm/`) passed. The previous green run of `adoption`
had no podssh trial: `adoption/podssh/pod-tpm.*` came with T-1222.

## Premise

- Read: the log of the job, adoption/podssh/pod-tpm.run, `scripts/adoption.sh`.
- Measured: podssh at `3001570` with adoption/podssh/pod-tpm.patch
  applied. `git apply` passes. The grep on `src/tpm` finds nothing. The grep
  on `src` finds the two structs `Out` above.
- Not measured: the commands after the grep (build, deny, clippy, the tests,
  swtpm, rustfmt, the toolchain checks, the zig build). The run stopped
  before them.

## Approach

Limit the grep to `PodUtils/podssh:crates/podssh-ssh/src/tpm`, the directory that the
module of the TPM held. Names in other directories of podssh are not part
of the module. Run the trial again in `adoption.yml` and read each command
after the grep; fix each one that fails.

## Prove

```sh
sh scripts/adoption.sh podssh pod-tpm "$TMPDIR/adoption"
```

The job `adoption (podssh)` of the next `adoption.yml` run passes the trial
`pod-tpm`.

## Done

2026-11-25, the commit that names T-1361. The trial `scripts/adoption.sh`
with adoption/podssh/pod-tpm.run is the test: it fails on the line
before the fix, and it passes that line after it. The line of the grep in
adoption/podssh/pod-tpm.run ends in `PodUtils/podssh:crates/podssh-ssh/src/tpm`. The
cause is in podcrates (the trial of T-1222, commit `732f8d13`), not in a
change of podssh and not a flake of the runner. Checked: the patch applies
to podssh `3001570`, and the narrowed grep gives no line. Not checked: the
commands after the grep; the next `adoption.yml` run proves them.

# T-1363: `adoption/podssh`: the trial `pod-tpm` does not build, because podssh's relay role gives a stream of the h2 of crates.io to `h2_road::duplex`, which takes the types of `pod-h2`

**Source:** `adoption.yml` run 45533553364 at `5a528af4`, the job `adoption (podssh)` (138934522698), step "Each trial of the consumer"; T-1095.
**Category:** defect
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The trial `pod-tpm` of podssh failed at `cargo build -q`:

```text
crates/podssh-relay/src/serve/http2/stream.rs:178:22
178 |     let mut stream = podssh_ws::h2_road::duplex(send, body);
expected `pod_h2::share::RecvStream`, found `h2::RecvStream`
expected `pod_h2::share::SendStream<bytes::Bytes>`, found `h2::SendStream<bytes::Bytes>`
error: could not compile `podssh-relay` (lib)
```

T-1095 made the workspace dependency `h2` the fork `pod-h2`, and
`pod_ws::h2_road::duplex` takes its types (call C934). podssh's relay
role builds its HTTP/2 server on its own `h2` (`vendor/h2` through
`[patch.crates-io]`). The trial patch did not carry the move of podssh to
`pod-h2`. The adoption map of `crates/pod-ws/README.md` said that podssh's
own h2 server stays on the h2 of crates.io, which cannot compile.

## Premise

- Read: the log of the job, `scripts/adoption.sh` (`CRATE.needs`),
  `adoption/podssh/pod-tpm.*`, the manifests of podssh at `3001570a`.
- Measured: podssh-relay and podssh-ws name `h2` directly, and
  podssh-relay has no dependency on `pod-ws`. A dependency
  `h2 = { git = .., tag = .., package = "pod-h2" }` keeps the name `h2` in
  the code. The second rewrite of `scripts/adoption.sh` points it at
  `vendor/h2` of the tree.
- Measured: a first patch moved two lines of `PodUtils/podssh:crates/podssh-relay/Cargo.toml`,
  and podssh's record cites `vendor/h2` two times; `podssh-todo remap`
  then found 12 problems.

## Approach

Add the trial `pod-h2` of podssh: `pod-h2.patch` gives podssh-relay and
podssh-ws the dependency `h2` as `pod-h2` of the tag, removes the
`[patch.crates-io]` line and the `exclude` entry of `vendor/h2`, keeps the
line count of each cited manifest, and writes the two citations of
`vendor/h2` in podssh's record as words. The first step of each `.run`
removes `vendor/h2` (a patch that deletes its 56 files carries each line
of them). `pod-tpm.needs` applies `pod-h2.patch` before `pod-tpm.patch`,
which is made again on top of it. Correct the adoption map and the hand-off.

## Prove

```sh
sh scripts/adoption.sh podssh pod-h2 "$TMPDIR/adoption"
sh scripts/adoption.sh podssh pod-tpm "$TMPDIR/adoption"
```

The job `adoption (podssh)` of the next `adoption.yml` run passes both
trials.

## Done

2026-11-25, the commit that names T-1363. The test is the trial of
`.github/workflows/adoption.yml` (`scripts/adoption.sh` with
adoption/podssh/pod-tpm.run): it fails at `cargo build -q` before the
fix. After it, `scripts/adoption.sh podssh pod-tpm` passes each step at
`869c1b3a`: the podssh record agrees (832 entries), the build, cargo-deny,
clippy, the TPM tests (4, 1, 2 with swtpm, 5 and 1 passed), rustfmt, the
toolchain and test-target checks, the zig build for x86_64 musl and
`check-static.sh`. `scripts/adoption.sh podssh pod-h2` passes each step at
`45aa8e57`: clippy of podssh-ws and podssh-relay with `serve`, `quick`,
`piping` and `plain-ws`; `h2_road` 1, `h2_fallback` 4 and `relay_serve_h2`
8 passed; the zig build and `check-static.sh`. `h2_fallback` passes with
the order of `Shape::browser`, with no change to the test. Not checked: the
run of `adoption.yml` on GitHub.

# T-1374: One session start for each harness and host: `scripts/session-start.sh` sets the identity, the hooks path and `main`, and starts both watchers

**Source:** PodUtils/podvm@2d36b23 (the shared session start of podvm).
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The start of a session works only in Claude Code. The identity and the
branch are in the Claude Code hook `.claude/session-start.sh`, and the
hook acts on the current directory when `CLAUDE_PROJECT_DIR` is not set.
Another harness (a tool that reads `AGENTS.md`) or a local machine runs
no start. The hook does not start the two watchers of the owner's ruling
"Watchers"; each session starts them by hand. Its `git fetch` has no time
limit and can ask for credentials. In a worktree of an agent, the hook
tries to check out `main`. No tool refuses an agent attribution line in a
commit outside Claude Code. `scripts/cloud-setup.sh` fails at once on a
host with no rustup, runs `rustup target add` for the toolchain of the
current directory and not of `rust-toolchain.toml`, and its check
`cargo zigbuild --version` always fails (cargo-zigbuild 0.23.4 refuses
the argument), so each run fetches or builds cargo-zigbuild again.
`AGENTS.md` and `docs/maintenance.md` state facts of one cloud host as
facts of each host (a shallow clone, the egress proxy).

## Premise

- Read: the commit PodUtils/podvm@2d36b23 (its `.claude/session-start.sh`,
  `PodUtils/podvm:scripts/session-start.sh`,
  `PodUtils/podvm:scripts/cloud-setup.sh`, `PodUtils/podvm:AGENTS.md`,
  `PodUtils/podvm:docs/hosted-sessions.md`,
  `PodUtils/podvm:scripts/qa-bundle.sh`,
  `PodUtils/podvm:scripts/common/bootstrap-env.sh`) and podvm's
  `.githooks/commit-msg` at that commit.
- Read: `.claude/session-start.sh`, `.claude/settings.json`,
  `scripts/cloud-setup.sh`, `scripts/ci/fetch-tool.sh`, `scripts/agent/`,
  `AGENTS.md`, `docs/maintenance.md`, `docs/HANDOFF.md`,
  `docs/decisions.md` (the rulings "Watchers", "Delegation", "Web
  access").
- Measured: the SHA-256 of rustup-init 1.29.3 for x86_64 and aarch64
  Linux in the `.sha256` files of static.rust-lang.org (read through
  fetch.web.pkgforge.dev) are the values of podvm's script.

## Approach

Take the parts of the commit that podcrates needs, in the form of
podcrates:

- `scripts/session-start.sh` (POSIX sh) holds the start; the Claude Code
  hook only calls it. It finds the checkout from its own path, sets the
  local identity, `commit.gpgsign false` and `core.hooksPath .githooks`,
  and changes no global setting. A worktree stops there. The lead
  checkout fetches `origin/main` with a time limit and no prompt, keeps
  the rules of the branch, runs the self-tests of both watchers, and
  starts each watcher that does not run (detached, with a log in
  `.work/`, under a lock). A watcher runs when a process has its exact
  command line and this checkout as its directory. `flock`, `setsid`,
  `pgrep` and `timeout` are used when the host has them.
- `.githooks/commit-msg` refuses an agent attribution line.
- `scripts/cloud-setup.sh` runs in the root of the repository, installs
  rustup by its pinned installer (checked by SHA-256 through
  `scripts/ci/fetch-tool.sh`, which now takes a program that is no
  archive) when the host has none, installs the toolchain of
  `rust-toolchain.toml`, links `cargo`, `rustc` and `rustup` into
  `$HOME/.local/bin`, and checks `cargo-zigbuild --version`.
- `AGENTS.md`, `docs/maintenance.md` and `docs/HANDOFF.md` name the
  shared start, the permissions and `CARGO_BUILD_JOBS` of another
  harness, the check of a shallow clone, and the egress of the current
  host. Call C937.

## Prove

```sh
sh scripts/session-start.sh          # twice, in a scratch clone
sh .claude/session-start.sh          # from another directory
sh scripts/cloud-setup.sh            # with an empty HOME, no rustup
python3 -I scripts/check-history.py
cargo todo check
```

## Done

2026-11-25, the commit that names T-1374. In a scratch clone:
`scripts/session-start.sh` run from `/` set the local identity,
`commit.gpgsign` and `core.hooksPath`, and started both watchers (exit 0);
a second run said "runs already" for each (exit 0). The watchers of
another checkout with the same command line did not count (their
directory differs). A watcher that was killed started again alone. With a
`PATH` with no `flock`, `setsid`, `pgrep` and `timeout`, the start and the
second run gave the same result. With an origin that cannot be reached,
the fetch failed with one line and the start went on. A clean branch
moved to `main`; a branch with changes stayed; a worktree kept its branch
and made no `.work/`. The hook ran from `/tmp` with no
`CLAUDE_PROJECT_DIR`. `.githooks/commit-msg` refused a message with
`Co-Authored-By:` and with a line that starts with "Generated with",
allowed "the code generated with zig" and a git comment line, and refused
a call with no message file. `scripts/cloud-setup.sh` with an empty
`HOME` and no rustup, zig or cargo on `PATH`: rustup-init 1.29.3 passed
its SHA-256, the toolchain 1.99 of `rust-toolchain.toml`, the musl target,
zig 0.16.0 and cargo-zigbuild 0.23.4 came in, and a new shell with
`$HOME/.local/bin` on `PATH` found `cargo`, `zig` and `cargo-zigbuild`.
The second run fetched nothing. A wrong SHA-256 of rustup-init failed.

Not taken from the commit, with the reason:

- The role table of models and efforts for two harnesses, and a third
  role for the hardest tasks and advisors (podvm's ruling "Hosted
  sessions and worker roles"): it changes the ruling "Delegation" of
  podcrates, so it is Q23 of `TODO/PROGRESS.md`.
- The footer of a GitHub comment for each harness: the ruling "Comment footer" settles it.
- A global git identity in a cloud session: podcrates sets the identity
  of the repository alone, and `.claude/settings.json` gives it to each
  git command of Claude Code.
- The watchers at a pinned tag of podcrates, fetched from
  raw.githubusercontent.com: podcrates runs the files of its own tree.
- `PodUtils/podvm:scripts/qa-bundle.sh` and the blind outside pass of a release: the
  outside pass is a step of podvm's release of its own binary; the
  release of podcrates has no such step.
- The managed Docker socket of
  `PodUtils/podvm:scripts/common/bootstrap-env.sh`, the KVM and cgroup
  facts of one host, podvm's `HUMAN.md` and `README.md`,
  `PodUtils/podvm:docs/hosted-sessions.md` and the record of podvm:
  podcrates has none of these files or facts.

Not verified: a run of the start in a harness other than Claude Code, on
macOS, and in a Claude Code session (the hook ran by hand).

# T-1382: `adoption/podssh`: the trials `pod-tpm` and `pod-h2` stay after podssh took `v0.84.0`, and the list of the files of `tpm/` in `pod-tpm.run` is not podssh's (PodUtils/podssh#357, ask 3)

**Source:** the run 45593943689 of `adoption.yml` at `3e480aa` is red (the job `adoption (podssh)`: the trials build podssh at `3001570` against podcrates `main`, and `Failure::io(stage, step, e)` has three arguments since T-1351, while the tests `podssh-ws/tests/vless_coalesce.rs` and `quick_edge_warp` of `podssh-relay` call it with two); PodUtils/podssh#357 (COORD-147 of podssh, the take of `v0.84.0` at `806e0a4`), ask 3, by a member of the team; T-1361, T-1363; `docs/maintenance.md`, "The take of a consumer".
**Category:** chore
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The text of the ask: "adoption/podssh/pod-tpm.run: its `ls` list of the directory no longer matches: podssh keeps `agent*.rs`, `host*.rs`, `windows.rs` and `tbs.rs`." The patch was cut at podssh `3001570`, before podssh merged the rest of its T-839 (the TPM keys of the agent, the host key of `serve`, the TBS of Windows). podssh applied four of its deletions and three files by hand.

podssh took `pod-tpm` and `pod-h2` at `806e0a4`. The procedure of a take then applies: the trial leaves `adoption/podssh/`, `SOURCES` gets the line `taken COMMIT`, and the entry of the take closes. The trial files `adoption/podssh/pod-tpm.*` and `adoption/podssh/pod-h2.*` are still in the tree.

## Premise

- Read: adoption/podssh/pod-tpm.run (the sixth command compares `ls crates/podssh-ssh/src/tpm` with `mod.rs other.rs policy_key.rs signer.rs ssh.rs testdata tests.rs unix.rs`); adoption/podssh/pod-tpm.commit and adoption/podssh/pod-h2.commit (both name `3001570a652aa9e48c6eb4dbd3ca7602f8a5854b`, so the trial runs at that commit and not at podssh's `main`); `adoption/README.md` ("When the consumer takes a crate, its trial leaves this directory"); `crates/pod-tpm/SOURCES` (the block `repo PodUtils/podssh` has no `taken` line).
- Read in podssh at `806e0a4`: `PodUtils/podssh:crates/podssh-ssh/src/tpm` holds `agent.rs`, `agent_tests.rs`, `host.rs`, `host_tests.rs`, `mod.rs`, `other.rs`, `policy_key.rs`, `signer.rs`, `ssh.rs`, `tbs.rs`, `tests.rs`, `unix.rs`, `windows.rs` and `testdata`. Each `Cargo.toml` of podssh at `806e0a4` that names a crate of podcrates names `tag = "v0.84.0"` and no other tag (the 55 `Cargo.toml` files of the tree).
- Not read: whether the trial `pod-tpm` still passes at `3001570` (the job `adoption (podssh)` of the last run of `adoption.yml` is the proof); `scripts/check-sources.py` with a clone of podssh; whether the fork `pod-h2` (the tree `vendor/h2` with `vendor/patches/h2/`) has a block of `SOURCES` that needs a `taken` line; the fork has no directory under `crates`.

## Approach

1. Run `scripts/check-sources.py --clone PodUtils/podssh=DIR pod-tpm`, with a clone of podssh at `806e0a4`, to read the drift of the files that podssh took. Each new change is a port entry (`TODO/RULES.md`).
2. Add the line `taken 806e0a4...` (the full id) to the block `repo PodUtils/podssh` of `crates/pod-tpm/SOURCES`, for the files that the take replaced (`taken COMMIT PATH...` for the glue that stays: `mod.rs`, `signer.rs`). Run the check again: 0 changes.
3. Remove `adoption/podssh/pod-tpm.*` and `adoption/podssh/pod-h2.*` (git keeps them). If `adoption/podssh/` holds no other trial, keep `repo` and `commit` as `adoption/podnet` and `adoption/podvm` do. Add the take to the list "Taken" in `adoption/README.md`.
4. If the trial of another consumer needs the list of files of a module, make the list a pattern and not a fixed string; no other trial has this today (not read).

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podssh=SCRATCH/podssh pod-tpm
sh scripts/adoption.sh podssh pod-tpm SCRATCH/adoption
```

The first command gives 0 changes. After step 3 the second command exits 66 (`pod-tpm.patch` is missing), and `ls adoption/podssh` lists `commit` and `repo` alone.

## Done

Date: 2026-11-25. Commit: see `git log` for T-1382.

Result: the trials `adoption/podssh/pod-tpm.*` and `adoption/podssh/pod-h2.*` left the tree; `adoption/podssh` holds `commit` and `repo`, and `adoption/README.md` lists the take. `crates/pod-tpm/SOURCES` has `taken 806e0a4...`. The check with a clone of podssh at `806e0a4` showed the changes of podssh's T-839 merge (`0c6e9c4`), which came before the take: T-1381 ports `flow.rs`, `flow_signed.rs`, `flow_tests.rs` and `soft.rs`; T-1380 ports `tbs.rs` and `windows.rs`; the files `agent`, `host`, `policy_key`, `ssh` and the tests stay in podssh (`skip`). The check gives 0 changes. The fork `pod-h2` has no block of `SOURCES`. No other trial lists the files of a module (step 4). The list of `ls` in `pod-tpm.run` went with the trial; no new port entry was necessary.

# T-1384: `scripts/agent/check.sh`: a full check in the main checkout runs test binaries that a worktree built in the shared target

**Source:** the session of 2026-11-25: the full check of `66c91227` failed eight tests of `pod-job` with `NotFound`; the test binary held the path of a worktree that was removed. A full check of `ffe078b8` after a `touch` of each source of the workspace passed.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Agents that work in parallel in `.claude/worktrees/` share the target
directory of the main checkout, because the disk does not hold one target
for each worktree (`docs/maintenance.md`, "Rules of the work", asks for
one target each). Cargo names a path crate by its path relative to the
root of the workspace, so two worktrees build the same artifact names. The
fingerprint of a path crate reads the times of its sources: an artifact
that a worktree built later than the last change of the source in the main
checkout is fresh for the main checkout. A full check then runs code of
another tree. In this session it gave eight false failures (a removed
worktree path in `CARGO_MANIFEST_DIR`), and it can give a false pass, as
the code under test is not the code of `main`. The test binaries of 400
targets held a path of a worktree.

## Premise

- Measured: `grep -l .claude/worktrees/` over the executables of
  `target/debug/deps` after the merges of the day; the check of `66c91227`
  (eight failures, `NotFound`) and of `ffe078b8` after a `touch` of each
  source (all steps green).
- Not measured: the time of a full rebuild of the crates of the workspace
  against the time of a check with stale artifacts.

## Approach

1. `scripts/agent/check.sh`: before the build, find each executable and
   rlib of `target/debug/deps` that holds a path under `.claude/worktrees/`
   and remove it (or `touch` the sources of each crate that it names), so
   that cargo builds it again from the checkout. Print the count.
2. `docs/maintenance.md`, "Rules of the work": an agent in a worktree uses
   `CARGO_TARGET_DIR` under the scratchpad when the disk holds it, and
   builds only its crates with `-p`; else the shared target with a `touch`
   of each file that the worktree changes before each cargo call; the
   coordinator runs the full check only after step 1.
3. A test of the check script: a fake artifact that holds a worktree path
   is removed and named in the output.

## Prove

```sh
sh scripts/agent/check.sh notest
```

## Done

2026-11-25, the commit that names T-1384 and T-1385.
`scripts/agent/stale_target.py` (standard library of Python) runs first in
`scripts/agent/check.sh` and prints its two counts. (1) Each unit of the
target whose dep-info (`deps/NAME-HASH.d`) records a `CARGO_MANIFEST_DIR`
in another checkout of the repository (the lead checkout or a worktree
under `.claude/worktrees/`, also a removed one) loses its artifacts and
its fingerprint dir (`.fingerprint/PKG-HASH`), in each profile and each
target triple; cargo builds it again. A unit of the registry and a unit
with no manifest dir stay. (2) Each file that another live checkout
changed against the commit of the checkout, and each file that the
checkout changed, gets a new time, so cargo builds its crate again from
the text of the checkout. Its self-test (17 checks, run by check.sh)
plants a fake target with units of a worktree, of a removed worktree, of
the lead checkout, of the registry and of a target triple, and checks what
goes and what stays, from the lead checkout and from a worktree. A dry
run from a worktree over the shared target of the lead checkout found 119
units to remove: 110 that name the removed worktrees `bearerfuzz`,
`causeonce` and `tempmove`, and the units of the lead checkout. The rule
of the target dirs of the workers is in `docs/hosted-sessions.md` ("The
brief of a worker", "Parallel work and merges") and in
`docs/maintenance.md`, "Rules of the work".

Not measured: the time of the rebuild after a removal, and a full check of
the lead checkout after a merge of agent work.

# T-1385: agent tooling: read the latest commits of the sibling repositories and take each improvement of their agent tooling (Q23)

**Source:** the owner, 2026-11-25: the answer to Q23 (the ruling "Hosted sessions and worker roles", `docs/decisions.md`), and the word that the work of T-1374 left out improvements of the sibling repositories.
**Category:** chore
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

T-1374 took one commit of podvm (`2d36b23`) and left out parts of it,
among them the role table of podvm's ruling "Hosted sessions and worker
roles", which now holds for podcrates. podrunner, podssh, podnet and podvm
change their agent tooling often: the start of a session, the watchers,
the hooks, the instructions for each harness, the checks before a push,
the role table, the QA passes. podcrates has no step that reads those
changes, so its tooling falls behind its siblings.

## Premise

- Read: the report of T-1374 (the table of the parts of
  PodUtils/podvm@2d36b23 that it took and did not take, in its Done
  section).
- Not read: the commits of podrunner, podssh, podnet and podvm after
  2026-11-24 on `AGENTS.md`, `CLAUDE.md`, `.claude/`, `.githooks/`,
  `scripts/` (their agent and session scripts) and their docs of the
  session protocol.

## Approach

1. For each sibling repository, list the commits since 2026-11-20 that
   touch the files of the agent tooling (the forge mirror first, AGENTS.md
   section 4; a shallow clone where the mirror fails).
2. For each change: what it improves, whether podcrates has it, needs it,
   or must not take it (a matter of that project alone), with the reason.
   The parts that T-1374 left out are read again first. A change that
   would alter a ruling of podcrates is a question for the owner.
3. Take the role table of "Hosted sessions and worker roles" into
   `docs/maintenance.md` ("Rules of the work") and the briefs of the
   agents; propose one shared `docs/session-protocol.md` for each
   repository of PodUtils by a COORD issue `(to all)`.
4. Apply each needed part in the form of podcrates, test each script in a
   scratch clone, and record the table of what was taken in the Done
   section.

## Prove

```sh
sh scripts/session-start.sh
cargo todo check
```

## Done

2026-11-25, the commit that names T-1385 and T-1384. Read: the clones of
podrunner (`f18c7e1`), podssh (`13623b3`), podnet (`46c7181`) and podvm
(`34cac6e`), with the commits since 2026-11-18 of their `AGENTS.md`,
`CLAUDE.md`, `.claude/`, `.githooks/`, start and setup scripts, agent
scripts, `docs/hosted-sessions.md` and their docs of the work.

| Improvement | Source | What it improves | Fate in podcrates |
| --- | --- | --- | --- |
| One start script for each harness; the hook only calls it | PodUtils/podvm@2d36b23, `PodUtils/podvm:scripts/session-start.sh` | A start in Codex and on each host | Already here (T-1374) |
| `origin/main` by an explicit refspec | PodUtils/podnet@46c7181, PodUtils/podrunner@f18c7e1 | `origin/main` moves also in a clone of another branch | Taken: `scripts/session-start.sh` |
| A branch with commits that `origin/main` does not have stays | PodUtils/podrunner@f18c7e1, `PodUtils/podnet:scripts/session-start.sh` | No unpublished work is left behind | Taken: `scripts/session-start.sh` |
| Each watcher holds a lock while it runs (`flock -n`) | PodUtils/podnet@46c7181, PodUtils/podssh@a13fef7 | A true "runs" also across PID namespaces | Taken, with the process check where no `flock` exists |
| A mask of 077 for `.work/`; a line of repair when the start fails | PodUtils/podrunner@f18c7e1, PodUtils/podvm@c5ea23c | Private logs; a clear next step | Taken: `scripts/session-start.sh`, `.claude/session-start.sh` |
| The watchers at a pinned commit, each checked by SHA-256 | PodUtils/podnet@46c7181, PodUtils/podrunner@f18c7e1 | No changed watcher runs | Taken into the text for each repository (`docs/session-protocol.md`); podcrates runs the files of its own tree |
| The shell gets the toolchain through `CLAUDE_ENV_FILE` | PodUtils/podssh@a13fef7, `PodUtils/podssh:.claude/session-start.sh` | Each command of the session finds cargo and zig | Taken: `.claude/session-start.sh`, new `scripts/cloud-env.sh` |
| `scripts/cloud-env.sh` for each shell | PodUtils/podrunner@f18c7e1, PodUtils/podnet@46c7181 | One line makes a shell ready, in each harness | Taken (PATH, `CARGO_BUILD_JOBS=4`, `CARGO_INCREMENTAL=0`) |
| The toolchain and the caches in `.work/cloud/` | PodUtils/podnet@46c7181, PodUtils/podssh@a13fef7 | A checkout that brings its toolchain | Not taken: one toolchain in `$HOME` serves the lead and each worktree; a copy in each checkout takes GB of disk |
| zig for an aarch64 host; a time limit and a lock for the setup | PodUtils/podrunner@f18c7e1, `PodUtils/podrunner:scripts/cloud-setup.sh` | Setup on ARM64; no hang | Taken: `scripts/cloud-setup.sh`, `scripts/fetch-zig.sh` (`ZIG_ARCH`; the SHA-256 of index.json of ziglang.org) |
| The setup inside each start (`cloud-setup.sh --native`) | PodUtils/podssh@a13fef7 | A ready host with no step by hand | Not taken: a download in the hook delays each start; the start says when cargo or zig is missing |
| The debug info of the dev profile cut in `cloud-env.sh` | PodUtils/podnet@46c7181, PodUtils/podssh@a13fef7 | A smaller target | Not taken now: T-1388 measures it first |
| The file creation mask of CI for the tests | PodUtils/podssh@13623b3 | A test of a file mode gives the result of CI | Taken: `umask 022` in `scripts/agent/check.sh` |
| A subreaper where PID 1 keeps exited children | PodUtils/podnet@46c7181, `PodUtils/podrunner:docs/cold-start.md` | Tests of child processes pass on such a host | Taken: `docs/hosted-sessions.md` |
| The role table of the ruling "Hosted sessions and worker roles" | PodUtils/podvm@2d36b23, `PodUtils/podvm:docs/hosted-sessions.md` | One choice of model and effort for each role | Taken: `docs/hosted-sessions.md` (podnet and podssh keep their start there too) |
| A row for reviews | `PodUtils/podrunner:docs/maintenance.md` ("Subagents") | Reviews get deeper reasoning | Taken in the row of the implementer |
| One writer of the record; tasks on disjoint files; a claim is a claim until read; the proof is the lead's | `PodUtils/podvm:TODO/RULES.md` (section 12) | Fewer conflicts and wrong counts | Taken: `docs/hosted-sessions.md` |
| A stopped agent: a WIP commit on its branch; `partial` before a long step; a read again after a compaction | `PodUtils/podssh:AGENTS.md` ("Drafting agents", "The loop") | No work lost at a usage limit | Taken: `docs/hosted-sessions.md` |
| Drafting agents that never build | `PodUtils/podssh:AGENTS.md` | One build machine for podssh | Not taken: the implementers of podcrates build under the one lock (the ruling) |
| Do not end the turn to wait for CI | `PodUtils/podnet:CLAUDE.md` ("Work without a stop") | No idle wait | Taken: `docs/hosted-sessions.md` ("The watchers"); the ruling "Work until done" is here |
| A dispatch with `gh workflow run` in Codex; read first whether a run started | PodUtils/podvm@34cac6e, PodUtils/podssh@6c4f76d | A dispatch in each harness | Taken: `AGENTS.md` section 4, `docs/maintenance.md`, `docs/hosted-sessions.md` |
| A deny of force-push in the settings | `PodUtils/podvm:.claude/settings.json` | The rule of `AGENTS.md` section 3 in the tool | Taken: `.claude/settings.json` |
| More tools allowed (worktrees, cron, artifacts) | `PodUtils/podssh:.claude/settings.json` | No prompt for a routine tool | Taken: `.claude/settings.json` |
| A global git identity in a cloud session | PodUtils/podvm@2d36b23 | The identity outside the repository | Not taken: the identity of the repository and the `env` of `.claude/settings.json` cover each commit here |
| The pre-push gate of a checked tree | PodUtils/podrunner, `PodUtils/podrunner:.githooks/pre-push` | No push of a tree that the checks did not pass | Taken: `.githooks/pre-push`; `notest` for `TODO/` and `docs/` alone; `wip/NAME` free |
| The commit-msg check with a self-test and a range, in CI | `PodUtils/podrunner:scripts/check-commit-msg.sh` | A commit made with no hook is found | Taken: `.githooks/commit-msg`, `scripts/agent/check.sh`, `.github/workflows/ci.yml` |
| A grep for failed tests that is not "failed" | `PodUtils/podrunner:scripts/agent/check.sh` | The cause of a failure shows; "0 failed" hid it | Taken (a defect of `scripts/agent/check.sh`, fixed) |
| The tests leave nothing in their temp dir | `PodUtils/podrunner:scripts/agent/check.sh` | No leak of temp files | Not taken now: T-1386 |
| A QA bundle (binary, manual, licence, `SHA256SUMS`) and the blind QA pass | PodUtils/podvm@2d36b23, PodUtils/podssh@6c4f76d, `PodUtils/podnet:scripts/agent/qa-pass.md` | An outside pass with the binary and the documents only | Taken: `scripts/qa-bundle.sh`, `docs/hosted-sessions.md` ("Blind QA"), for `podlab` and `pod-release` |
| A cold start file (`PodUtils/podvm:TODO/RESUME.md`, `PodUtils/podrunner:docs/cold-start.md`) | PodUtils/podvm@c5ea23c, PodUtils/podrunner@f18c7e1 | A short path to the work | Taken in the form of podcrates: `docs/hosted-sessions.md` ("Start") and the first steps of `docs/HANDOFF.md`; no second work order |
| The operator procedure `HUMAN.md`; the summary table and the reading receipt of a session; the task routing table | `PodUtils/podvm:HUMAN.md`, `PodUtils/podvm:docs/methodology/sessions.md`, `PodUtils/podvm:AGENTS.md` | The procedure of podvm and its corpus | Not taken: a saved summary is narrative history here (`scripts/check-history.py`); `AGENTS.md` section 8 names each document to read |
| `podcrates.sh`, `parity-snapshot.sh`, `watch-issues.sh`, `delete-stale-branches.ps1` | `PodUtils/podnet:scripts/agent/` | The view of podcrates from podnet; a refactor of podnet; an old watcher; a tool of the owner | Not taken: a matter of podnet alone (`watch.py` of podcrates replaced the watcher) |
| A merge driver or a tool for the record | none of the four | A merge of the branch of an agent with no conflict in the counts | New here: `scripts/agent/merge_todo.py`, `.gitattributes`, set by `scripts/session-start.sh` |
| A range of ids for each agent | the brief of podcrates; none of the four has a tool | No two branches take one id | Taken with a tool: `cargo todo next --from N`; the renumber steps in `docs/hosted-sessions.md` |

Also: `docs/session-protocol.md` has the section "Hosted sessions and
worker roles" for each repository; T-1387 holds the COORD issue `(to all)`
that proposes one table. `AGENTS.md` (sections 3, 4, 7, 8, 10, 11),
`docs/maintenance.md` (the start, the tools, the rules of the work, a run
of a workflow), `docs/HANDOFF.md` (the first steps) and `docs/design.md`
name the new files. A stale citation of `scripts/agent/check.sh` in
`TODO/foundation.md` points at the check of the size again. Call C938.

Tests: `python3 -I scripts/agent/merge_todo.py --self-test` (9 checks: a
real `git merge` of an agent branch with the driver ends clean with the
sorted rows and the true counts, and conflicts with no driver; two changes
of one row or one line stay a conflict); the driver over the real index:
the same file three times gives the same file, and a status on each side
plus a new row gives the counts that the rows give. `cargo test -p
pod-todo` (the test of `next --from`), `cargo clippy -p pod-todo
--all-targets -- -D warnings`. `.githooks/commit-msg --self-test` (8
checks, in `sh` and `dash`) and `--range` over the last 30 commits.
`scripts/qa-bundle.sh` with `pod-release`: the bundle passed `sha256sum
-c`, a changed licence failed it, a second run and a binary with no manual
exited 2 and 1 and left no stage dir. In a scratch clone of a bare copy of
the branch, `scripts/session-start.sh` run from `/` set the identity,
the hooks path and the merge driver, and started both watchers under their
locks (exit 0); a second run said "runs already"; a stopped watcher started
again alone; with a `PATH` with no `flock`, `setsid`, `pgrep` and
`timeout` the start and the second run worked, and the next start with
`flock` found those watchers. A clean branch at `origin/main` moved to
`main`; a branch with a local commit and a tree with changes stayed; a
worktree kept its branch and made no `.work/`; an origin that cannot be
reached gave one line. The hook from `/tmp` with no `CLAUDE_PROJECT_DIR`
wrote one line into `CLAUDE_ENV_FILE`, and a shell with an empty
environment that loaded it found cargo, with 4 jobs and no incremental
data. `.githooks/pre-push` refused a change of code with no check, passed
it after its tree was checked, refused a change of `TODO/` that was not
linted and passed it when linted, refused a linted change of
`docs/wire.md`, passed a linted change of `docs/` against the tree of the
remote ref with no checked tree, and passed a push to `wip/agent`.
`sh scripts/agent/check.sh notest`, `cargo todo check`,
`python3 -I scripts/check-history.py`, `python3 -I scripts/check-workflows.py`,
`python3 -I scripts/check-design-paths.py`, `python3 -I scripts/codegraph.py dups`.

Not verified: a start in Codex, on macOS and in a new Claude Code session
(the hook ran by hand); `cloud-setup.sh` on an aarch64 host; the step of
`ci.yml` on GitHub; a full check (with the tests) of the merged tree.

# T-1386: `scripts/agent/check.sh`: the tests run in a temp directory of their own, and an entry that a test leaves there is a fault

**Source:** T-1385: `PodUtils/podrunner:scripts/agent/check.sh` (its check `tmp-left`, podrunner's T-591).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

A test that leaves a file or a directory in `TMPDIR` fills the disk of a
long session and of a runner, and it can make a later test pass or fail
by a stale file. No check of podcrates finds such a test. podrunner runs
its tests in a temp directory of their own and fails when an entry stays.

## Premise

- Read: `PodUtils/podrunner:scripts/agent/check.sh` (`tmp_left`, the
  tests with `TMPDIR` of their own).
- Not measured: how many tests of podcrates leave an entry in `TMPDIR`.

## Approach

1. Run the tests of the workspace with `TMPDIR` set to a new short
   directory (`mktemp -d /tmp/pc.XXXXXXXX`; a long one breaks the socket
   paths of T-920), and list each entry that stays after the run.
2. Fix each test that leaves an entry (a guard that removes its directory
   also on a panic).
3. Make an entry that stays a fault of `scripts/agent/check.sh` (a line
   for each entry, as podrunner prints them), and remove the directory.

## Prove

```sh
sh scripts/agent/check.sh
```

# T-1387: COORD `(to all)`: one `docs/hosted-sessions.md` with one role table for each repository of PodUtils

**Source:** T-1385; the owner's ruling "Hosted sessions and worker roles" (Q23): one role table for each repository of PodUtils, which podcrates takes from podvm until a shared document holds it.
**Category:** chore
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The role table of the ruling is in `PodUtils/podvm:docs/hosted-sessions.md`
and now in `docs/hosted-sessions.md`. podnet and podssh keep a
`docs/hosted-sessions.md` with no role table, and podrunner keeps an older
table of its own in `PodUtils/podrunner:docs/maintenance.md`
("Subagents"). Each session can choose the models of its workers in a
different way. The tools of T-1385 (the merge driver of the record,
`cargo todo next --from N`, the fit of a shared target, the pre-push
gate, the check of commit messages in CI, `cloud-env.sh` through
`CLAUDE_ENV_FILE`) can help each repository.

## Premise

- Read: `docs/hosted-sessions.md`, `docs/session-protocol.md` (the
  section "Hosted sessions and worker roles"), the docs of the four
  sibling repositories at the commits of the Done section of T-1385.

## Approach

The coordinator opens this issue in podcrates after the next tag, with
the tag in place of TAG:

```text
COORD-NNN: one docs/hosted-sessions.md and one role table for each repository (to all)

The owner's ruling "Hosted sessions and worker roles" (2026-11-25) gives
one role table for each repository of PodUtils. podcrates TAG holds it in
docs/hosted-sessions.md, with the brief of a worker, and
docs/session-protocol.md, section "Hosted sessions and worker roles",
gives the text for each repository.

Ask (each repository, in its own form):
1. Keep docs/hosted-sessions.md with the role table of podcrates at TAG
   (lead, implementer, housekeeper, advisor; Claude Code and Codex), and
   the items of the brief of a worker. podrunner: replace the table
   "Subagents" of docs/maintenance.md with it.
2. Ask podcrates for a change of the table by a COORD issue
   (to podcrates); do not change it alone.

Offered, optional, each at TAG:
- scripts/agent/merge_todo.py: a merge driver of TODO/INDEX.md (the rows
  by id, the counts derived again) and TODO/PROGRESS.md, for a record of
  the form of pod-todo; .gitattributes and two lines of git config.
- cargo todo next --from N (pod-todo): the ids of one worker in a range.
- scripts/agent/stale_target.py: removes the units of a shared cargo
  target that another worktree built, before a full check.
- .githooks/commit-msg --range in CI: a commit made with no hook.
- scripts/cloud-env.sh loaded by the Claude Code hook through
  CLAUDE_ENV_FILE (podssh's form).

Answer by a COORD issue (to podcrates) with the commit of the take.
```

Map the issue in `TODO/issues.md` and `TODO/github.txt`, and close this
entry when each of the four sessions names its commit (or names why its
table differs).

## Prove

```sh
cargo todo check
```

## Done

2026-12-01, in the commit that closes #263 in the record. Each of the four
sessions took the role table and the brief: podrunner `1f66dd30`
(PodUtils/podrunner#360), podvm `5e87281` (PodUtils/podvm#670), podnet
(PodUtils/podnet#757), podssh `412cad1` (PodUtils/podssh#369, its
`docs/hosted-sessions.md` with the four roles and the nine items of the
brief). Each of the four repositories has `docs/hosted-sessions.md` on its
`main` (read by the GitHub API on 2026-12-01). `cargo todo check`: the
record agrees.

# T-1388: The debug info of the dev and test profiles, measured for the size of the target

**Source:** T-1385: `PodUtils/podnet:scripts/cloud-env.sh` and `PodUtils/podssh:scripts/cloud-env.sh` set `CARGO_PROFILE_DEV_DEBUG` and `CARGO_PROFILE_TEST_DEBUG` (0, `line-tables-only`).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`target/` of podcrates grows past 20 GB, and a full check needs 22 GB
free (`AGENTS.md`, section 7; `docs/maintenance.md`, "Rules of the
work"). The full debug info of the dev and test profiles is a large part
of it. podnet and podssh cut it in the environment of a shell. In
podcrates a value in the environment of one shell alone gives another
fingerprint than CI and than a shell with no value, so each change
rebuilds the whole workspace.

## Premise

- Read: `PodUtils/podnet:scripts/cloud-env.sh`,
  `PodUtils/podssh:scripts/cloud-env.sh`, `scripts/cloud-env.sh`.
- Not measured: the size of `target/debug` after a full check with the
  default debug info and with `debug = "line-tables-only"`, and the time
  of each build.

## Approach

1. Measure both sizes and both times of a full check in a target dir of
   its own (`du -sh`, the seconds of check.sh).
2. When the gain is large, set `debug = "line-tables-only"` in
   `[profile.dev]` and `[profile.test]` of `Cargo.toml`, so that CI, each
   shell and each worker agree. A failed test still names its file and
   line in a backtrace: check one.
3. Write the result and the free space that a full check needs in
   `docs/maintenance.md`.

## Prove

```sh
sh scripts/agent/check.sh
```

# T-1401: `pod-core`: the drop of a `FileLock` only closes its descriptor, so a copy of the descriptor in a child that a spawn makes keeps the lock after the drop

**Source:** PodUtils/podssh#360 (COORD-150 of podssh), ask 3; author COLLABORATOR.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The text of the ask: "`pod-core` `FileLock` has no `Drop`; only the close
releases the `flock`. A sibling's spawn that copied the descriptor until
its exec keeps the lock for a moment after the drop. PodUtils/podssh@T-849 saw
this once on macOS, where a lock was refused after the other holder's
drop. Ask: `impl Drop for FileLock` that unlocks explicitly before the
close. An explicit unlock releases every copy of the descriptor."

`crates/pod-core/src/lock.rs` holds the lock in a `std::fs::File`, and has
no `Drop`. A lock of `flock(2)` belongs to the open file description, not
to the descriptor: a close releases it only when no other descriptor of
that description is open. The descriptor is close-on-exec (`O_CLOEXEC`,
the default of `std`), so a child holds no copy after its exec. But a
spawn of another thread of the same process (`fork` and then `exec`)
copies each descriptor into the child, and the child closes the copy only
at its exec. A drop of the lock in that window leaves the lock held until
the exec. The root cause is that window, not a missing `O_CLOEXEC`.

## Premise

- Read: `crates/pod-core/src/lock.rs`, `crates/pod-core/src/lock_tests.rs`,
  the users of `FileLock` in the workspace (none outside `pod-core`; the
  documents of `pod-unit` name it), the text of the ask.
- `std::fs::File::unlock` is `flock(fd, LOCK_UN)` on Unix and
  `UnlockFile` on Windows.
- Not measured: the window on macOS. A `dup` of the descriptor held by the
  test is the same state as the copy of a child before its exec.

## Approach

- Add `impl Drop for FileLock` that calls `self.file.unlock()` before the
  close; ignore its error, as the close releases the lock in the other
  cases.
- Test: hold a `dup` of the descriptor of a lock (`try_clone`), drop the
  lock, and take the lock again at once through a new open of the path.
- Add a plant that removes the unlock.
- Update the README of `pod-core` and the module text of `lock.rs`.

## Prove

```sh
cargo test -p pod-core --all-features --lib lock
sh scripts/plant-each.sh core-lock-drop-keeps-a-copy
```

## Done

2026-11-25. Commit: see `git log` for T-1401.

The change. `crates/pod-core/src/lock.rs`: `impl Drop for FileLock` calls
`File::unlock` (`flock(fd, LOCK_UN)` on Unix, `UnlockFile` on Windows)
before the close, and ignores its error. The module text says the rule.
The descriptor was close-on-exec before the change (`O_CLOEXEC`, the
default of `std`): the cause is the window between the `fork` and the
`exec` of a spawn of another thread, not a missing flag.

The test. `lock_tests::a_dropped_lock_is_free_while_a_copy_of_its_descriptor_is_open`
holds a `dup` of the descriptor (`try_clone`), drops the lock, and takes
the lock again at once, for each mode. The plant
`core-lock-drop-keeps-a-copy` removes the unlock, and the test fails
there (the code before the fix).

The results:

- `cargo test -p pod-core -p pod-e2e --all-features`: 242 passed, 0
  failed.
- `cargo clippy -p pod-core -p pod-e2e --all-targets --all-features -- -D
  warnings`: clean. `cargo fmt --all --check`: clean.
- `sh scripts/plant-each.sh --apply`: 0 stale.
  `sh scripts/plant-each.sh core-lock-drop-keeps-a-copy
  e2e-target-failure-reads-as-the-channel`: 2 caught.
- `sh scripts/agent/check-macos.sh`: 0 faults.

Not measured: the window on macOS, and the test on Windows (CI runs it).
The README of `pod-core` names the unlock, and the two functions
`try_lock_existing` and `lock_until` that its row did not name.

# T-1444: `pod-core`: `a_path_that_is_there_is_never_opened_truncated_or_removed` fails on Windows: a file made at the name of a directory gives "Access is denied", not `AlreadyExists`

**Source:** `nightly.yml` run 45603454952 at `cd7cb5a`, the jobs `test (windows-2025)` (139168091494) and `test (windows-11-arm)` (139168091781), step "Test", binary `pod_core` (lib tests). Beside T-1343.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The test fails at `crates/pod-core/src/files/temp/tests.rs:91` on both Windows runners:
`called Result::unwrap() on an Err value: Os { code: 5, kind: PermissionDenied, message: "Access is denied." }`.
The line calls `new_named(&dir, "d", "", ..., &mut create_file)` when a directory `d-A` is there. The call must take the next name (`d-C`) after `AlreadyExists`. On Windows, the exclusive create of a file at the name of a directory gives `ERROR_ACCESS_DENIED`, so `new_named` stops with the error. The function `new_temp_file` and `new_temp_with` can fail the same way when a directory has the name that was drawn. The test is new with T-1343 (`9a6b9933`), so no earlier run passed it on Windows. The 88 other tests of the binary pass.

## Premise

- Read: the log of both jobs; `files/temp.rs` (`new_named` retries only on `AlreadyExists`); `create_new_private` of `files/` for Windows.
- Not measured: the code of the error that `create_new_private` gives on Windows for a directory at the name. The cause is from the line of the test and the code, not from a run here (Windows does not run here).

## Approach

1. In the Windows `create_file` (`files/temp.rs`, `create_new_private`), when the create fails with `PermissionDenied` and `symlink_metadata(path)` says that the path is there, return `AlreadyExists` with the same text. Keep the other errors as they are.
2. Add a test that is `cfg(windows)` or runs on each system: a directory at the name, then `new_named` with `create_file` takes the next name. Check that the test fails before the change on the Windows jobs.
3. Check `sh scripts/agent/check-windows.sh` for compile.

## Prove

```sh
cargo test -p pod-core --all-features --lib files::temp
sh scripts/agent/check-windows.sh
```
The jobs `test (windows-2025)` and `test (windows-11-arm)` of the next `nightly.yml` run pass the binary `pod_core`.

## Done

2026-11-25. Commit: see `git log` for T-1444.

- `crates/pod-core/src/files/temp.rs`: the new function `as_taken` makes `AlreadyExists` of a `PermissionDenied` when `symlink_metadata` finds something at the name; the text of the error stays. A `PermissionDenied` with nothing at the name, and each other error, stays as it is. `new_named` applies it to each create, so `new_temp_dir`, `new_temp_file` and `new_temp_with` (also with a create of the caller) take a new name on each system.
- `crates/pod-core/src/files/closed_win.rs`: the Windows `create_new` (of `create_new_private` and `create_new_public`) applies it too, so `create_private` and its create in place give `Ok(false)` for a directory at the name, as on a Unix system.
- Tests: `a_denied_create_at_a_name_that_is_there_takes_a_new_name` (a create that acts as Windows: a directory at the name, then the next name; `PermissionDenied` with nothing at the name ends the tries after 1 call) and `only_a_denied_create_at_a_name_that_is_there_is_a_taken_name`. Both run on Linux.
- Plant `core-temp-denied-name-not-taken` (no `as_taken` in `new_named`): caught here, `a_denied_create_at_a_name_that_is_there_takes_a_new_name ... FAILED`. No Linux test catches the removal of the call in `closed_win.rs`: that code compiles for Windows alone.
- Verified here: `cargo test -p pod-core --all-features --lib files::temp` (13 passed); `cargo clippy -p pod-core -p pod-tpm --all-targets --all-features --target x86_64-pc-windows-gnu -- -D warnings` (zig as the C compiler, as `check-windows.sh` does): no warning.
- Not verified here: a run on Windows. The jobs `test (windows-2025)` and `test (windows-11-arm)` of the next `nightly.yml` run prove the fix.

# T-1445: `pod-tpm`: two tests of `tests/socket.rs` fail on macOS: `set_read_timeout` on a stream whose peer closed gives an error, so the call says `Unavailable`, not `Protocol`

**Source:** `nightly.yml` run 45603454952 at `cd7cb5a`, the jobs `test (macos-15)` (139168091509, one test) and `test (macos-15-intel)` (139168093296, two tests), step "Test", binary `socket` of `pod-tpm`.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`unix::a_short_response_is_a_protocol_failure` (`tests/socket.rs:100`) and `unix::a_bad_acknowledgement_is_a_protocol_failure` (`:111`) expect the class `Protocol`; they get `Unavailable` with the text "the time limit cannot be set on the TPM socket". The stand-in answers with a cut response and closes its end. `Socket::wait` (`src/transport/socket.rs`, `fill`) sets the read and write timeouts before each read. On macOS, `setsockopt` of `SO_RCVTIMEO` and `SO_SNDTIMEO` on a Unix stream whose peer is closed fails (`EINVAL`), so the call that comes after the first bytes fails before it reads the end of the answer. On Linux the call works. The macOS job of ARM failed one test, the Intel job two: the result depends on the time of the close. The tests are new (`0cd0f488`, T-1221), so this is the first nightly that runs them on macOS.

## Premise

- Read: both logs and the code of `wait` and `Stream::timeouts`.
- Not measured: the `errno` on macOS (the cause is the known behaviour of macOS for this call; no macOS host here).

## Approach

1. In `wait`, treat a failure of `timeouts` with the kind `InvalidInput` as no failure on macOS (`cfg(target_vendor = "apple")`): a closed peer never blocks a read, so the next `read` gives the bytes that remain or the end. Keep the failure for each other error and for each other system.
2. Name the reason in a comment of one line.
3. Check `sh scripts/agent/check-macos.sh` for compile.

## Prove

```sh
cargo test -p pod-tpm --all-features --test socket
sh scripts/agent/check-macos.sh
```
The jobs `test (macos-15)` and `test (macos-15-intel)` of the next `nightly.yml` run pass the binary `socket` of `pod-tpm`.

## Done

2026-11-25. Commit: see `git log` for T-1445.

- `crates/pod-core/src/sockopt.rs` (new, public): `shut_needs_no_limit` takes the raw `EINVAL` (22) of a set of a socket option as `Ok` on `target_vendor = "apple"`. XNU `sosetopt` refuses each option on a socket that the peer shut in both directions, and such a socket never blocks: a read gives the bytes that remain, then the end; a write fails at once. Each other result stays; the `InvalidInput` of the standard library (a time of zero) has no code of the system and stays an error. This is the rule of T-1041 (`pod-control`), now in `pod-core` for each crate; T-1453 moves `pod-control` to it.
- `crates/pod-tpm/src/transport/socket.rs`: `Stream::timeouts` sets the read and the write limit through `shut_needs_no_limit`, for TCP and for a Unix stream. After the close of the stand-in, the next read gives the rest of the cut response, then the end: the class is `Protocol`.
- Tests: `sockopt::tests::only_the_einval_of_darwin_is_a_shut_socket` (the branch of Darwin runs on Linux through `shut_on(.., true)`) and `sockopt::tests::a_time_of_zero_stays_an_error`.
- Plant `core-sockopt-shut-socket-fails` (the `EINVAL` of Darwin stays an error): caught here. No Linux test catches the removal of the call in `pod-tpm`: Linux sets a limit on a closed Unix stream, so `tests/socket.rs` passes with or without it.
- Verified here: `cargo test -p pod-tpm --all-features --test socket` (10 passed); `cargo test -p pod-core --all-features --lib sockopt` (2 passed); `cargo clippy -p pod-core -p pod-tpm --all-targets --all-features -- -D warnings`, also for `x86_64-pc-windows-gnu`; `sh scripts/agent/check-macos.sh` (the workspace and its tests for `x86_64-apple-darwin`): 0 faults.
- Not verified here: a run on macOS. The jobs `test (macos-15)` and `test (macos-15-intel)` of the next `nightly.yml` run prove the fix.

# T-1446: `pod-warp`: `warp_exec_finds_warp_up_of_another_state_directory` fails on macOS: its socket path is longer than 104 bytes

**Source:** `nightly.yml` run 45603454952 at `cd7cb5a`, the jobs `test (macos-15)` (139168091509) and `test (macos-15-intel)` (139168093296), step "Test", lib tests of `pod-warp`. Beside T-1343 and T-1359.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The test fails at `crates/pod-warp/src/find.rs:205` with "path must be shorter than SUN_LEN" when it binds `TEMP/pod-warp-find-other-RANDOM/other-run/warp.sock`. `test_dir` takes `new_temp_dir` (T-1343), whose `RANDOM` has 16 hex digits. With a `TEMP` of 49 bytes on macOS the path has 106 bytes, and macOS holds 104 (`sun_path`). The 170 other tests of the binary pass.

## Premise

- Measured: on Linux with a `TMPDIR` of 52 bytes, `cargo test -p pod-warp --lib find::` before the change: 1 failed ("path must be shorter than SUN_LEN"); after it: 171 passed.
- Not measured: a run on macOS.

## Approach

The tag of the test directory is `fo` (a path of 98 bytes for a `TEMP` of 49 bytes). Another test of this repository that binds a socket under `temp_dir()` with a name of `new_temp_dir` can meet the same limit: the next nightly of macOS shows it.

## Prove

```sh
TMPDIR=/tmp/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa cargo test -p pod-warp --all-features --lib
```
(a `TMPDIR` of 52 bytes). The jobs `test (macos-15)` and `test (macos-15-intel)` of the next `nightly.yml` run pass the lib tests of `pod-warp`.

## Done

2026-11-25, this commit. `crates/pod-warp/src/find.rs`: the tag of `test_dir` in the test `warp_exec_finds_warp_up_of_another_state_directory` is `fo`. Proof: the `TMPDIR` of 52 bytes, before: 1 failed; after: 171 passed; with `TMPDIR=/tmp`: 5 passed in `find::`. Not measured: a run on macOS.

# T-1447: `nightly.yml`: the step of the doc tests runs the doc tests of `pod-h2`, which name `h2` and not `pod_h2`, so 41 fail on each system

**Source:** `nightly.yml` run 45603454952 at `cd7cb5a`, the jobs `test (windows-2025)`, `test (macos-15)`, `test (windows-11-arm)` and `test (macos-15-intel)`, step "Test", "== doc tests": `error: 1 target failed: -p pod-h2 --doc`.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`vendor/h2` is the package `pod-h2` with the library `pod_h2` and `doctest = false` (`aa52569d`, T-1095). A run of `cargo test --workspace` skips its doc tests, but `cargo test --doc` runs them: the explicit `--doc` does not honour `doctest = false`. Its 41 doc tests use `h2::`, so each fails with "unresolved import h2" (0 passed, 41 failed). `scripts/ci/test-limited.sh` runs `cargo test "$@" --doc`, so each job `test` of `nightly.yml` ends red on this step (the cross jobs run test binaries only).

## Premise

- Measured here (Linux): `cargo test -p pod-h2 --doc`: 41 failed. `cargo test -p pod-h2`: no doc test runs.
- With all packages but `pod-core` and `pod-h2` excluded, `--doc` fails (the doc tests of `pod-h2`); with `--exclude pod-h2` too, the doc tests of `pod-core` pass.

## Approach

`scripts/ci/test-limited.sh` passes `--exclude pod-h2` to the `--doc` run. Both callers give `--workspace`. The doc tests of the vendored code are not ours to keep (the ruling "Vendoring").

## Prove

```sh
sh scripts/ci/test-limited.sh 300 600 --locked --workspace --all-features --no-fail-fast
```
The doc step of each job `test` of the next `nightly.yml` run ends with no target failed.

## Done

2026-11-25, this commit. `scripts/ci/test-limited.sh`: `--exclude pod-h2` in the `--doc` run, with a comment of one line. Proof as in the Premise (the two runs on Linux). Not measured: the full `--doc` run of the workspace here, and the run on Windows and macOS.

# T-1463: `pod-core`: no check stops a new `to_string()` or `{}` of a `Failure` that drops its cause, and the `{}` of a `Failure` in a `format!` was not searched

**Source:** finding of T-1399 (PodUtils/podssh#360, ask 1)
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

`Display` of a `pod_core::Failure` writes its text alone. Since T-1351, a failure of a step keeps the error of the system as its cause and not in its text (`Failure::io`), so each `to_string()` of such a failure drops the cause: "no UDP socket for QUIC" with no cause (T-1399). T-1399 found the calls of `to_string()` by a temporary deprecated inherent method on `Failure`, on Linux only. Nothing stops a new call. A `format!("{e}")`, a `{}` and a `write!` of a `Failure` drop the cause the same way, and the temporary method does not see them.

## Premise

- Read: `crates/pod-core/src/failure.rs` (`Display` writes the text; `chain` joins each cause once); the search of T-1399.
- Not searched: each `{}` of a `Failure` in a `format!`, `write!`, `tracing` field or `panic!`; the code of Windows and macOS alone (`cfg`).

## Approach

1. A search of each `{}` of a `Failure`: a temporary build in which `Failure` has no `Display` (and `Error` gives the chain by another type) names each site as an error of the compiler; read each, and use `chain()` where the cause is lost.
2. A check in CI (`scripts/`): the temporary deprecated inherent `to_string` of T-1399 in a copy of the tree, `cargo check --workspace --all-targets` on Linux, Windows and macOS, and a failure on each new warning outside a test.

## Prove

```sh
cargo check --workspace --all-targets --all-features
cargo todo check
```

# T-1480: three crates keep their own guard that aborts a tokio task on drop

**Source:** finding of T-1405 (PodUtils/podssh#361)
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The rule "Shared code" asks for one copy of a capability. A guard that
aborts a tokio task when it drops exists three times:
`pod-relay` (`AbortOnDrop`, in `src/abort.rs` before this entry, T-1405, which replaced the
`Driver` of `http_road/one_h2.rs`), `crates/pod-cloudflare/src/edge_h2/serve.rs`
(`AbortOnDrop`, with `into_inner`) and `crates/pod-warp/src/tun.rs`
(`Abort`). `codegraph.py similar abort drop guard` finds none of them by
these words.

## Premise

- Read: the three guards; `pod-core` has the feature `async` with tokio,
  but not the feature `rt` of tokio that `JoinHandle` needs.
- Not read: each other `impl Drop` that aborts a task in the workspace
  (`pod-natprobe` `TaskPool`, `pod-relay` `blocking::Client`).

## Approach

1. One guard in `pod-core` (feature `async`, with tokio's `rt`):
   `AbortOnDrop(JoinHandle<T>)` with `into_inner`.
2. `pod-relay`, `pod-cloudflare` and `pod-warp` use it; remove the three
   copies.
3. The tests of each crate stay green; a test in `pod-core` that a drop
   aborts the task.

## Prove

```sh
python3 -I scripts/codegraph.py dups
cargo test -p pod-core -p pod-relay -p pod-cloudflare -p pod-warp --all-features
```

## Done

2026-11-26. Commit: see `git log` for T-1480.

- `pod-core`: new module `abort` (feature `async`; tokio gets the feature `rt`): `AbortOnDrop<T = ()>` with `new` and `into_inner`. The copies of `pod-relay` (`src/abort.rs`), `pod-cloudflare` (`edge_h2/serve.rs`) and `pod-warp` (`tun.rs`, `Abort`) are gone.
- Public API: `pod_core::abort::AbortOnDrop` is new.
- Tests: `abort::tests::a_dropped_guard_aborts_its_task`, `abort::tests::into_inner_lets_the_task_go_on`; the tests of the three crates pass.
- The plant `relay-t1405-operator-tasks-outlive-exchange` has its patch made again on the new import and call.
- `scripts/dups-baseline.txt` had no line for this clone.

# T-1414: Dependabot of 2026-11-26: coturn 4.19.2, Mosquitto 2.1.4, TruffleHog 3.100.0, two actions, eight crates and saphyr-parser 0.4.1; iroh-dns 1.5.0, rand 0.10.4 in `pod-h2` and simple-dns 0.13.1 declined (GitHub #264 to #271)

**Source:** GitHub #264 to #271 (Dependabot)
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Eight updates of Dependabot wait for a judgement (the ruling "Dependabot": each judged update is a commit of its own on `main`, and the pull request closes with a link to it). Each branch is from an older `main`.

## Premise

- Read: the diff and the checks of each pull request; the index digests of `coturn/coturn:4.19.2`, `library/eclipse-mosquitto:2.1.4-alpine` and `trufflesecurity/trufflehog:3.100.0` at `registry-1.docker.io` (they agree with the diffs); `git ls-remote` of `actions/setup-go` `v7.1.0` (`d8cbb80`) and `docker/login-action` `v4.8.0` (`8aa5831`) (they agree with the diffs).
- The index of crates.io: `iroh` 1.4.2 and `iroh-dns` 1.4.2 build `simple-dns` 0.12; `iroh-dns` 1.5.0 and `iroh` 1.5.0 build 0.13. `pod-iroh` holds `iroh` and `iroh-dns` below 1.5.
- `vendor/h2` (`pod-h2`) is the fork of h2 0.4.20; `scripts/check-vendor.py` holds it to h2 plus its patches. `rand` 0.8.8 stays in the tree for `quickcheck` and `num-bigint-dig`.
- The CHANGELOG of saphyr-parser 0.4.0 and 0.4.1: the API is the same; the span of a block scalar starts at its `|` or `>`.
- `cargo update -p clap` on `main` locks "to highest Rust 1.63 compatible versions": `pod-h2` has `rust-version = "1.63"`, and the resolver of edition 2024 takes the lowest `rust-version` of the members.

## Approach

Apply #264 to #267 and #271 on the current `main` as commits of their own, with the documents that name a version. Apply #268 with no `iroh-dns` 1.5.0: it adds `simple-dns` 0.13 beside the 0.12 of `iroh` 1.4.2; the move to iroh 1.5 is T-1484. Set `incompatible-rust-versions = "allow"` in `.cargo/config.toml`, so that the fork does not hold each update to Rust 1.63. Decline #269 and #270 with the reason.

## Prove

```sh
sh scripts/agent/check.sh
cargo deny check
```

## Done

2026-11-26. Commit: see `git log` for T-1414.

- #264: coturn 4.19.2 by the digest of its index, with the three lines of `crates/pod-turn/README.md` and the coturn rows and source S10 of `docs/live-calls.md` (they named 4.18.0) (`bb8d36e`).
- #265: Eclipse Mosquitto 2.1.4 by the digest of its index, with its row and source S3 of `docs/live-calls.md` (`11d4ae0`).
- #266: TruffleHog 3.100.0 by the digest of its index (`26cce5c`).
- #267: `actions/setup-go` v7.1.0 and `docker/login-action` v4.8.0, each by the full commit SHA of its tag (`c60af07`); `check-workflows.py`: 0 faults.
- #268: toml 1.2.2, clap 4.6.9, bytes 1.12.2, crc32fast 1.5.6, zeroize 1.9.2, russh 0.65.4, regex 1.13.2 and plist 1.10.4, with the resolver setting of `.cargo/config.toml`; ten crates with a wide range of a dependency now take its newest version (windows-sys 0.61, syn 3, thiserror 2, indexmap 2, getrandom 0.4); no crate is added, and russh 0.65.4 drops generic-array 1.4.5 (the lock has 851 packages, it had 852) (`cf1508b`). `iroh-dns` 1.5.0 declined: `iroh` 1.4.2 builds `simple-dns` 0.12 and `iroh-dns` 1.5.0 builds 0.13, so the pair adds a second copy; T-1484 moves iroh, iroh-dns and simple-dns together.
- #269 declined: the change of `vendor/h2/Cargo.toml` is not in the patches of the fork (`check-vendor.py` fails), the test code of h2 uses the API of rand 0.8 (the job `lint` of the pull request fails in Clippy: `rand::distributions`, `thread_rng`, `gen_range`), and `rand` 0.8.8 stays for `quickcheck` and `num-bigint-dig`, so no crate goes. The fork follows its upstream.
- #270 declined: `iroh` 1.4.2 and `iroh-dns` 1.4.2 build `simple-dns` 0.12, and 0.13 adds a second copy; it moves with T-1484.
- #271: saphyr-parser 0.4.1 (the requirement `0.4.1`, with the fixes of 0.4.1), with `fuzz/Cargo.lock`, and the test `a_block_scalar_starts_at_its_indicator` of `pod-actions-workflow` (`87384bc`).

The full check and `cargo deny check` passed on the final tree (see the commit of this entry). Not verified here: the builds on Windows and macOS with the new edges of the lock file (CI), the coturn, Mosquitto and TruffleHog images in a run (CI), and the release job with the new login action (a run on a tag).

# T-1484: `pod-iroh`: the move to iroh 1.5, iroh-dns 1.5 and simple-dns 0.13 together

**Source:** finding of T-1414 (GitHub #268, #270)
**Category:** chore
**Milestone:** M0
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`pod-iroh` holds `iroh` and `iroh-dns` below 1.5, and takes the `simple-dns` that `iroh-dns` builds (0.12), so that no crate is added. `iroh` 1.5.0 and `iroh-dns` 1.5.0 build `simple-dns` 0.13, and `n0-dns-resolver` 0.1.1 builds 0.13. Dependabot offers each part alone (`iroh-dns` 1.5.0 in GitHub #268, `simple-dns` 0.13 in GitHub #270), and each part alone adds a second copy of `simple-dns`. The workspace stays on iroh 1.4.

## Premise

- The index of crates.io: `iroh` 1.5.0 requires `iroh-dns` ^1.5.0, `iroh-relay` ^1.4.2, `noq` ^1.5.0 and `simple-dns` ^0.13; `iroh-dns` 1.5.0 requires `simple-dns` ^0.13; `n0-dns-resolver` 0.1.1 requires `simple-dns` ^0.13.
- `crates/pod-iroh/Cargo.toml`: `iroh = ">=1.4.2, <1.5"` with `unstable-net-report` (an API outside the semver of iroh), `iroh-dns = ">=1.4.2, <1.5"`, `simple-dns = "0.12"`.
- `vendor/iroh-relay` is the fork of iroh-relay 1.4.2 (`scripts/check-vendor.py`); `iroh` 1.5.0 accepts `iroh-relay` ^1.4.2.

## Approach

Move the three ranges of `crates/pod-iroh/Cargo.toml` to 1.5 and 0.13 in one commit, with `n0-dns-resolver` 0.1.1. Adapt the code of `pod-iroh` to the changes of `unstable-net-report` and `simple-dns` 0.13. Keep the fork of iroh-relay at 1.4.2 when iroh 1.5 builds with it; else rebase the fork and run the command of each of its patches (the ruling "Vendoring"). The lock file then has one `simple-dns`.

## Prove

```sh
cargo tree -i simple-dns --workspace --all-features
cargo test -p pod-iroh --all-features
sh scripts/agent/check.sh
```
`cargo tree` shows one version of `simple-dns`.

## Done

2026-12-03, d625db4, with T-1103 (the same work). iroh, iroh-dns and
simple-dns move together, to iroh 1.6.0, iroh-dns 1.6.0 and simple-dns
0.13 (call C1081), with n0-dns-resolver 0.1.2. `cargo tree -i simple-dns
--workspace --all-features` shows one version, 0.13.1, and `Cargo.lock`
has one `simple-dns`. The code of `pod-iroh` needed no change for
simple-dns 0.13. The fork of iroh-relay is carried to 1.6.0, because iroh
1.6.0 asks for iroh-relay ^1.6.0. `cargo test -p pod-iroh --all-features`:
76 passed.

# T-1517: `pod-core`: podssh's words of an I/O error with no "(os error N)" in the files of the cache and in `text.rs` (port of podssh's T-952)

**Source:** `upstream.yml` 45838753274 (job `sources`), `scripts/check-sources.py`.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

After T-1421, podssh changed four imported files of `pod-core`:

```text
pod-core: changed Azathothas/podssh:crates/podssh-relay/src/cache/closed_win.rs -> crates/pod-core/src/files/closed_win.rs
pod-core: changed Azathothas/podssh:crates/podssh-relay/src/cache/own.rs -> crates/pod-core/src/files/own.rs
pod-core: changed Azathothas/podssh:crates/podssh-relay/src/cache/owner.rs -> crates/pod-core/src/files/owner.rs
pod-core: changed Azathothas/podssh:crates/podssh-ws/src/text.rs -> crates/pod-core/src/text.rs
```

The commits are `07d7d9b6`, `9f788985` and `0f1f64b2` (PodUtils/podssh@T-952
and PodUtils/podssh@T-990). `07d7d9b6` adds
`podssh_ws::text::plain` and `said`, which take Rust's " (os error N)"
off a line that a user reads. `9f788985` uses `said` at each `{e}` of an
`io::Error` in the files of the cache. `0f1f64b2` adds `file_said`: the
words for a file that a flag names ("no such file", or the directory that
is missing).

## Premise

- Read: `git diff 600d59e 595568e` of podssh for the four files;
  `crates/pod-core/src/text.rs` (`plain` and `io_words` of T-1421 are
  podssh's `plain` and `said`, with the same code); each `{e}` of an
  `io::Error` in `crates/pod-core/src/files.rs` and `crates/pod-core/src/files/`.
- `codegraph.py similar file missing directory does not exist no such
  file`: no function of podcrates gives the words of `file_said`.
- `crates/pod-core/src/lock.rs` and `crates/pod-core/src/process.rs` keep
  the `io::Error` as the source of a `Failure` or of a `RunFault`:
  `chain_of` names a cause once only when the text holds its words, so
  `io_words` in such a text names the error two times. They stay.
- Not measured: the code for Windows on Windows (`closed_win.rs`,
  `replace_win.rs`); `cargo clippy --target x86_64-pc-windows-gnu`
  checks it here.

## Approach

1. Port `file_said` as `pod_core::text::file_words(&Path, &io::Error)`,
   with podssh's test, and podssh's added case of `plain`.
2. Use `io_words` at each `{e}` of an `io::Error` in the files of the cache
   (the change of `9f788985`), and at the other such lines of
   `crates/pod-core/src/files/`: `crates/pod-core/src/files.rs`
   (`store_noting`, `read_private`), `temp.rs`,
   `crates/pod-core/src/files/socket/alias.rs`, `replace_win.rs`.
3. Tests: a refused read (a name past `NAME_MAX`) and a directory that
   takes no file in `own.rs`, the owner of such a path in `owner.rs`, the
   names that are there in `temp.rs`, the refusal of each directory in
   `crates/pod-core/tests/files.rs`. Plants: `read_own` keeps the code; `file_words`
   says "no such file" for a missing directory.
4. Move the podssh block of `SOURCES` to the head of podssh, with the
   blobs of `git ls-tree`.

## Prove

```sh
python3 -I scripts/check-sources.py --clone Azathothas/podssh=PODSSH --clone PodUtils/podnet=PODNET pod-core
cargo test -p pod-core --all-features
sh scripts/plant-each.sh core-t1517-own-read-keeps-code core-t1517-file-words-no-directory
```

## Done

2026-11-26. Commit: see `git log` for T-1517. The port point is podssh
`595568e`.

- New public API of `pod-core`: `text::file_words(&Path, &io::Error)`
  (podssh's `file_said`): "no such file", "the directory DIR does not
  exist", or `io_words` of another error. `plain` and `io_words` (T-1421)
  were already podssh's `plain` and `said`; podssh's added case of `plain`
  (a code with no blank before it stays) is in the test.
- Changed text for consumers: each line of `pod_core::files` that shows an
  `io::Error` has no " (os error N)" now: `read_own`,
  `create_file_in_first`, `store_noting` (and `store_file_in_first`),
  `read_private`, the owner of a path (`owner_of`), the SID and the access
  list on Windows, the names of `temp::new_named` that were there, the
  short path of a socket, the rename on Windows. The lines of
  `crates/pod-core/src/lock.rs` and `crates/pod-core/src/process.rs` keep
  the error as their source and stay (the Premise).
- Tests: `text::tests::file_words_say_what_is_missing`,
  `files::own::tests::a_refused_read_or_directory_says_the_words_of_the_system_alone`,
  `files::owner::tests::a_refused_owner_says_the_words_of_the_system_alone`;
  new asserts in `only_names_that_are_there_fail_after_the_bound` and
  `when_no_directory_works_the_error_names_each_one`.
- The plants ran by hand in this worktree (apply the patch, run RUN, find EXPECT, revert): `core-t1517-own-read-keeps-code` and
  `core-t1517-file-words-no-directory`: each caught (exit 101).
- `crates/pod-core/SOURCES`: the podssh block is at `595568e` (blobs
  `closed_win.rs` `2fd7bc9`, `own.rs` `1e5db84`, `owner.rs` `c23782a`,
  `text.rs` `99168ec`). `check-sources.py --clone
  Azathothas/podssh=CLONE --clone PodUtils/podnet=CLONE pod-core`: 14
  files, 0 changes; 2 files, 0 changes; exit 0.
- `cargo test -p pod-core --all-features`: 152 passed (the library 131),
  0 failed. `cargo clippy -p pod-core --all-targets --all-features -- -D
  warnings` and `cargo clippy -p pod-core --target x86_64-pc-windows-gnu
  --all-features -- -D warnings` passed.

# T-1519: `pod-gzip`: podvm took `Members` at `04c8b7f`, and the block of `SOURCES` has no `taken` line

**Source:** `upstream.yml` 45838753274 (job `sources`), `scripts/check-sources.py`.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`scripts/check-sources.py` reads two imported files of `pod-gzip` as
changed:

```text
pod-gzip: changed PodUtils/podvm:crates/podvm/src/incus/gzip.rs -> crates/pod-gzip/src/lib.rs
pod-gzip:     04c8b7f Take podcrates v0.84.0 and prepare the Incus quota proof
pod-gzip: changed PodUtils/podvm:crates/podvm/src/incus/import_tests.rs -> crates/pod-gzip/tests/members.rs
pod-gzip:     cff32d7 Support channels and process limits in saved guests
pod-gzip:     04c8b7f Take podcrates v0.84.0 and prepare the Incus quota proof
```

`04c8b7f` is podvm's take of `pod_gzip::Members` (PodUtils/podvm#666):
`gzip.rs` keeps `Upload` and `wanted` and calls `pod_gzip`; the two tests
of the writer leave `import_tests.rs`. `cff32d7` changes the tests of the
import of podvm, which stay in podvm.

## Premise

- Read: `git show 04c8b7f` and `git show cff32d7` of podvm for the two
  files; `git diff cd51868 04c8b7f^` for the two files (no change before
  the take); `docs/maintenance.md`, "After a consumer takes a crate";
  T-1382 (the form of a `taken` line).
- `adoption/podvm/` has no trial of `pod-gzip`.
- Not done here: the record of the take on the hand-off issue (a write to
  GitHub; the lead does it).

## Approach

1. Add `taken 04c8b7f...` to the podvm block of `crates/pod-gzip/SOURCES`,
   with the reason in a comment: the files are then compared with the
   parent of the take.
2. No port: the take removes podvm's copy, and `cff32d7` changes the tests
   of podvm's import alone.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podvm=PODVM pod-gzip
cargo test -p pod-gzip --all-features
```

## Done

2026-11-26. No port. Commit: see `git log` for T-1519.

- `crates/pod-gzip/SOURCES`: the podvm block has `taken 04c8b7f4...`,
  with the reason in its comment. `check-sources.py --clone
  PodUtils/podvm=CLONE pod-gzip`: "PodUtils/podvm at cd51868, taken at
  04c8b7f: 2 files, 0 changes", exit 0.
- `cff32d7` changes the tests of podvm's import (`Stub::layers`, the space
  of the storage pool); they stay in podvm.
- No trial of `pod-gzip` in `adoption/podvm/`, so no file to remove. The
  record of the take on the hand-off issue and the list of takes in
  `adoption/README.md` are for the lead.
- No code change, so no new test. `cargo test -p pod-gzip
  --all-features`: 15 passed, 0 failed.

# T-1600: `pod-core`, `pod-relay`: two tests take the error codes and the words of Linux, and fail on Windows and macOS

**Source:** `nightly.yml` run 45806031483 at `f2f8e3f5` (schedule, 2026-11-26), the jobs `test (windows-2025)` (139861405017), `test (windows-11-arm)` (139861405515), `test (macos-15)` (139861405141) and `test (macos-15-intel)` (139861405216), step "Test".
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Two tests make an `io::Error` with `from_raw_os_error` and a number of
Linux, then compare the words of the system with the words of Linux:

- `pod-core` `text::tests::io_words_drop_the_code_of_the_system_and_keep_its_words`
  (`text.rs:367` at `f2f8e3f5`). On Windows, code 2 gives "The system
  cannot find the file specified.", not "No such file or directory". On
  macOS, code 104 is `ENOTRECOVERABLE` ("State not recoverable"), as
  `ECONNRESET` is 54 there.
- `pod-relay` `cleartext::tests::a_mint_that_was_cut_shows_the_words_of_the_system_with_no_code`
  (`cleartext.rs:278`): code 104 gives "Cannot request exclusive
  semaphores at interrupt time." on Windows and "State not recoverable"
  on macOS, with the cut `other`, not `reset`.

The code under test is correct: it removes " (os error N)" from the words
of each system. Each of the four jobs runs all its test binaries; these
two are the only failures.

## Premise

- Read: the logs of the four jobs; `text::io_words`; `cleartext::no_answer`.
- The test of T-1517 (`file_words_say_what_is_missing`) uses code 13 and
  compares with `io_words` of the same error, so it does not depend on the
  system.
- Not measured: the words of Windows in a language other than English
  (the runners are English).

## Approach

`pod_testkit::os` (Unix and Windows) gives `RESET` and `MISSING`, each
the code and the words of this system: `libc::ECONNRESET` and
`libc::ENOENT` on Unix, WSAECONNRESET (10054) and ERROR_FILE_NOT_FOUND (2)
on Windows. A test of the module checks that `io::Error` shows each code
with these words. The two tests take the code and the words from it. The
test of `pod-relay` also checks the cut `reset`.

## Prove

```sh
cargo test -p pod-testkit --all-features --lib os::
cargo test -p pod-core --all-features --lib text::
cargo test -p pod-relay --all-features --lib cleartext
cargo clippy -p pod-core -p pod-testkit --lib --tests --target x86_64-pc-windows-gnu -- -D warnings
cargo clippy -p pod-core -p pod-testkit --lib --tests --target x86_64-apple-darwin -- -D warnings
```
The jobs `test (windows-2025)`, `test (windows-11-arm)`, `test (macos-15)`
and `test (macos-15-intel)` of the next `nightly.yml` run pass the binaries
`pod_core` and `pod_relay`.

## Done

2026-11-27, commit 37270e68 (branch `night1126`). New module
`crates/pod-testkit/src/os.rs` (`RESET`, `MISSING`, and the test
`os::tests::each_code_has_the_words_of_this_system`). The tests of
`crates/pod-core/src/text.rs` and `crates/pod-relay/src/cleartext.rs` use
it. On Linux x86_64: `cargo test -p pod-core -p pod-testkit -p pod-session
-p pod-relay --all-features`: 914 passed, 0 failed; clippy clean. `cargo
clippy -p pod-core -p pod-testkit --lib --tests -- -D warnings` for
`x86_64-pc-windows-gnu` and `x86_64-apple-darwin`: clean. `pod-relay`
does not build for Windows on this host (no C compiler for `ring`). Not
verified: a run on Windows and macOS; the next `nightly.yml` run proves it.

# T-1650: agent tooling: the start, the watchers and the role table for Gemini / Antigravity Cloud (PodUtils/podnet#799)

**Source:** PodUtils/podnet#799 (COORD-141 of podnet, author COLLABORATOR, "(to podcrates)"); the owner's ruling "Gemini / Antigravity Cloud worker roles" (2026-11-27, `docs/decisions.md`)
**Category:** chore
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The role table of `docs/hosted-sessions.md` names Claude Code and Codex
only. A host of Gemini / Antigravity Cloud stops each process that is not
a daemon task at the end of a turn, its setup file
(`.agents/environment.json`) keeps no process, and it has no
`CLAUDE_ENV_FILE`. There, the detached watchers of
`scripts/session-start.sh` stop, and a check in a new shell does not find
the toolchain. The ask: the column Gemini / Antigravity of the role table,
and the start of podnet `48770ce` (`--no-watchers`,
`--run-watcher watch|runs`, `.agents/environment.json`, the load of
`scripts/cloud-env.sh` in `check.sh`, the fallback to the PyYAML of
`/usr/bin/python3`, `cloud-setup.sh --dev-tools`) if it helps.

## Premise

- Read: PodUtils/podnet#799; podnet `48770ce`
  (`PodUtils/podnet:scripts/session-start.sh`,
  `PodUtils/podnet:scripts/cloud-setup.sh`,
  `PodUtils/podnet:scripts/agent/check.sh`,
  `PodUtils/podnet:scripts/agent/parity-snapshot.sh`,
  `PodUtils/podnet:.agents/environment.json`,
  `PodUtils/podnet:docs/hosted-sessions.md`); podcrates `scripts/session-start.sh`,
  `scripts/cloud-env.sh`, `scripts/cloud-setup.sh`,
  `scripts/agent/check.sh`, `.claude/session-start.sh`.
- podcrates runs its watchers from `scripts/agent/` of the checkout, not
  from a pinned copy: no pin and no checksum to port.
- podcrates `cloud-setup.sh` adds the musl target and zig by default: of
  `--dev-tools`, only the tools of the optional checks are new
  (`shellcheck` for `check.sh`, `groff` and `mandoc` for
  `scripts/check-man.sh`).
- Not measured: a session on a host of Gemini / Antigravity Cloud. The
  facts of the host come from podnet's documents.

## Approach

`scripts/session-start.sh` takes `--no-watchers` and
`--run-watcher watch|runs` (call C1013); with no flag the default start
stays. `scripts/cloud-setup.sh` takes `--dev-tools`. `check.sh` loads
`scripts/cloud-env.sh`, runs `check-workflows.py` with the python3 that
has PyYAML, checks `sh -n` of `cloud-setup.sh`, the refusal of a bad flag
of the start and the JSON of `.agents/environment.json`, and runs
shellcheck on the start scripts. `.agents/environment.json` runs the
start and the setup at the start of the VM. The documents: the column and
the start of each harness in `docs/hosted-sessions.md`, `AGENTS.md`
(sections 3 and 8) and `docs/session-protocol.md`. Also read the commits
of the session tooling of podnet, podvm, podrunner and podssh after the
ones that T-1385 read, and take each improvement that helps podcrates.

## Prove

```sh
sh -n scripts/session-start.sh && sh -n scripts/cloud-setup.sh
sh scripts/session-start.sh --no-watchers
timeout 20 sh scripts/session-start.sh --run-watcher runs
python3 -I scripts/check-history.py
cargo todo check
```
In a scratch clone that is not a worktree: `--no-watchers` starts no
watcher; `--run-watcher runs` holds `.work/runs.lock` with the pid of
`runs.py`; a second `--run-watcher runs` and the default start exit 0
and find it.

## Done

2026-11-27, the commits of the branch `hosted799` that name T-1650 (the
last one sets this entry). Read: podnet `48770ce`, `d79dcc2`, `5809e66`;
podssh `2f34ecf`, `b981f5f`; podvm `5244ed7`, `5e87281`, `c5ea23c`;
podrunner `b73a374`, `1453444`, `3d69d83`, `ac7f68b`, `1f66dd3` (shallow
clones of `main`, `git log` of the start, setup, agent, hook and
document paths).

| Change | Source | Fate in podcrates |
| --- | --- | --- |
| `session-start.sh --no-watchers` | podnet `48770ce`, podssh `2f34ecf` | Taken; it prints the two commands of the daemon tasks |
| `session-start.sh --run-watcher watch\|runs` (foreground `exec flock -F`) | podnet `48770ce`, podssh `2f34ecf` | Changed: the same lock, log and command line as the detached start, so each mode finds the other; a self-test of that watcher first; exit 0 when it runs; nothing in a worktree; no `flock`: a plain `exec` |
| Auto skip on `ANTIGRAVITY_APP_DATA_DIR` or `JULES_SESSION_ID`, with an override variable | podnet `48770ce`, podssh `2f34ecf` | Taken as `PODCRATES_NO_WATCHERS` (`auto`, `0`, `1`; another value exits 64) |
| The watchers of a pinned podcrates commit, by SHA-256 | podnet `48770ce` | Not taken: podcrates runs the watchers of its own tree |
| `.agents/environment.json` | podnet `48770ce`, podssh `2f34ecf` | Changed: `;` in the place of `&&`, so a start that fails still runs the setup; `check.sh` checks its JSON |
| `check.sh` loads `cloud-env.sh` | podnet `48770ce` | Changed: each time, not only when a toolchain dir exists; the script keeps each value that is set |
| `/usr/bin/python3` for PyYAML in `check.sh` | podnet `48770ce` | Taken |
| The same load in `parity-snapshot.sh` | podnet `48770ce` | Not taken: podcrates has no such script |
| `cloud-setup.sh --dev-tools`: the musl target | podnet `48770ce` | Not taken: the script adds it by default |
| `--dev-tools`: `groff`, `mandoc`, `shellcheck` | podnet `48770ce`, `d79dcc2` | Taken; also as root (a cloud container), and with `sudo -n -E` (it keeps the proxy variables), or a `sudo` for `apt-get` alone; `--no-install-recommends`; the install also after a failed update |
| `--dev-tools`: `musl-tools` | podnet `d79dcc2`, podssh `2f34ecf` | Not taken: podcrates links musl with zig |
| `-h` / `--help` | podnet `d79dcc2` | Taken in `cloud-setup.sh` and `session-start.sh` (the header comment) |
| `CARGO_BUILD_JOBS` of `min(nproc, 4)` | podnet `d79dcc2`, podssh `2f34ecf` | Taken in `cloud-env.sh`; 4 on a host with 4 CPUs or more, as before |
| `/.agents` in the `exclude` of the package | podnet `48770ce` | Not taken: the root of podcrates is a virtual workspace |
| `flock -nF` for the detached watchers | podvm `5244ed7` | Taken (`lock_cmd`): the pid file and the lock holder are the watcher |
| `python3 -u` for the watchers | podvm `5244ed7` | Not taken: `watch.py` and `runs.py` flush each line |
| A relative `CARGO_HOME` made absolute in `cloud-env.sh` | podvm `5244ed7` | Not taken: the default of podcrates is absolute |
| `flock -o` for the cargo lock of a worker | podrunner `b73a374` | Taken: `docs/hosted-sessions.md`, `docs/maintenance.md` |
| A test temp dir of its own and the check `tmp-left` | podrunner `b73a374`, `3d69d83` | Not taken now: T-1386 has it; podcrates keeps a short `TMPDIR` (T-920) |
| `apt-ubuntu.sh` (apt with the Ubuntu sources only) | podrunner `1453444` | Not taken: `--dev-tools` installs after a failed update; the workflows of podcrates did not fail on a source |
| A pinned actionlint for each workflow | podrunner `ac7f68b` | Not taken now: T-1651 |
| The hook timeout of 1200 s, the setup in the hook | podnet `5809e66` | Not taken: the start of podcrates runs no setup (T-1385) |
| The facts of the host: pyenv `python3`, tiers of the subagent tool, a sudo for apt-get | podnet `d79dcc2`, podssh `2f34ecf` | Taken: `docs/hosted-sessions.md`, "Gemini / Antigravity Cloud" |
| The role table column and the start of each harness | podnet `48770ce`, `72dece5`, podssh `2f34ecf` | Taken: `docs/hosted-sessions.md`, `AGENTS.md`, `docs/session-protocol.md` |
| A session keeps its turn while a run goes | podssh `b981f5f` | Already here (the ruling "Work until done", "The watchers") |

Small defects fixed in place: shellcheck SC2145 in the detached start
(`"scripts/agent/$@"`) and SC2016 in `cloud-setup.sh`; `check.sh` now
runs `sh -n` of `cloud-setup.sh` and shellcheck on the start scripts.
Proof: `sh -n` and shellcheck 0.11.0 of each changed script: clean. In
the worktree: `--no-watchers`, `--run-watcher runs`, `--run-watcher
watch` and the default start each print the worktree line and exit 0; a
bad flag and `PODCRATES_NO_WATCHERS=2` exit 64. In a scratch clone that
is not a worktree: `--no-watchers` and `ANTIGRAVITY_APP_DATA_DIR=/x`
start no watcher and exit 0; the default start runs both watchers as one
process each (the pid file holds the pid of `python3`), and a second
start finds them; `--run-watcher runs` holds `.work/runs.lock` with the
pid of `runs.py`, a second `--run-watcher runs` and the default start
exit 0 and find it, and `timeout` ends it (124) with the lock free. The
`--dev-tools` block with a stub `apt-get`: `DEBIAN_FRONTEND` is set, a
failed update still runs the install with `--no-install-recommends`. The
watchers of the lead checkout ran with no change during each test.
`python3 -I scripts/check-history.py`: no narrative history; `cargo todo
check`: the record agrees. Not verified: a session on Gemini /
Antigravity Cloud, and `apt-get` through a real `sudo`.

# T-1651: CI and `scripts/agent/check.sh`: lint each workflow with a pinned actionlint

**Source:** T-1650: podrunner `ac7f68b` (podrunner's T-252, `PodUtils/podrunner:scripts/actionlint.sh`).
**Category:** chore
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`scripts/check-workflows.py` checks the rules of podcrates in each
workflow (the jobs, the permissions, the names that a document gives). It
does not check the expressions, the contexts and the `run` steps of a
workflow as actionlint does (a wrong `${{ }}` type, an unknown context, a
shellcheck fault in a step). Such a fault shows only when the workflow
runs, and a release workflow runs seldom.

## Premise

- podrunner runs `sh scripts/actionlint.sh .github/workflows/*.yml` in
  its `check.sh` and in CI, with a pinned actionlint.
- Not measured: the number of faults that actionlint finds in the
  workflows of podcrates now.

## Approach

A pinned actionlint release binary for Linux x86_64 and arm64, fetched
with `scripts/ci/fetch-tool.sh` by its SHA-256, in a new script
`actionlint.sh` of `scripts/`. The job `workflows` of `ci.yml` runs it on each
workflow; `check.sh` runs it when the binary is there. Fix each fault
that it finds first, or name each kept one with its reason.

## Prove

```sh
sh scripts/actionlint.sh .github/workflows/*.yml
```
The job `workflows` of `ci.yml` passes with the step.

## Correction

2026-12-08: the push of `24833d0` made `ci.yml` invalid for GitHub (run
48008445206, no job): the job `wasm` of T-3101 read `runner.temp` in its
job-level `env`, where GitHub gives no `runner` context.
`scripts/check-workflows.py` and the local check did not see it. A pinned
actionlint finds this class; take this entry before other upkeep.

# T-1657: `deny.yml` is red: RUSTSEC-2026-0620, the AVX-512 backend of `curve25519-dalek` 4.1.3 and 5.0.0

**Source:** the scheduled run `deny` 46498107047 at `04c5d29d` (2026-11-30). The run of 2026-11-29 (46280676232) passed.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`cargo deny` gives "advisories FAILED, bans ok, licenses ok, sources
ok", with two errors `error[vulnerability]: Scalar Multiplication
Arithmetic Bug in AVX-512 Backend` (RUSTSEC-2026-0620): one for
`curve25519-dalek` 4.1.3 (through `crypto_box` 0.9.1 of `pod-derp`, and
more), one for 5.0.0 (through `ed25519-dalek` 3.0.0, and more). The
advisory: a user of the AVX-512 backend could get wrong results of a
scalar multiplication on an Edwards or Ristretto point that an attacker
chooses. The backend is on with `--cfg curve25519_dalek_backend="avx512"`,
or with the target features `avx512ifma,avx512vl` (also
`-C target-cpu=native` on such a CPU) for 5.0.0. The solution of the
advisory: 5.1.0 or later.

## Premise

- Read: the log of the run.
- Not measured: whether a build of podcrates or of a consumer turns the
  backend on (the cfg, the target features, `target-cpu=native`); whether
  a 4.x release has the fix; which crates hold 4.1.3.

## Approach

1. `cargo update -p curve25519-dalek@5.0.0` to 5.1.0 or later.
2. For 4.1.3: find each crate that holds it (`cargo tree -i
   curve25519-dalek@4.1.3`). Move it to a version with the fix when one
   exists. Else read whether a build turns the AVX-512 backend on; when
   none does, add an ignore with that reason in `deny.toml`, with an
   entry that removes it.

## Prove

```sh
cargo deny --locked check advisories
```

## Done

2026-12-02, commit this one. `cargo update -p curve25519-dalek@5.0.0`
gives 5.1.0. No 4.x release has the fix: `deny.toml` ignores
RUSTSEC-2026-0620 for 4.1.3 (held by `ed25519-dalek` 2.2.0, `crypto_box`
0.9.1 and `spake2` 0.4.0), because no build of podcrates turns the
AVX-512 backend on. T-1720 removes the ignore. `cargo update -p snow`
(0.10.0 to 0.10.3) also fixes RUSTSEC-2026-0626, which made the same
check fail. The test is `.github/workflows/deny.yml`: its command
`cargo deny --locked check advisories` passes.

# T-1658: `upstream.yml` is red: the sources of `pod-core`, `pod-guest`, `pod-testkit` and `pod-unit` changed in podssh, podvm and podrunner

**Source:** the scheduled runs of `upstream.yml` at `04c5d29d` (2026-11-27 to 2026-11-30; read: 46458487206, job `sources`).
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

`scripts/check-sources.py` reports changes after the pin of five blocks:

- `pod-core`: 1 change of Azathothas/podssh (`Azathothas/podssh:crates/podssh-ws/src/text.rs`).
- `pod-guest`: 2 changes of PodUtils/podvm at `797efc1` (`PodUtils/podvm:crates/podvm/src/machine/guest/disk/ext.rs`, `PodUtils/podvm:crates/podvm/src/machine/guest/disk/tests.rs`).
- `pod-testkit`: 3 changes of PodUtils/podrunner at `fcff5bc`
  (`PodUtils/podrunner:crates/podrunner-broker-fake/src/auth.rs`,
  `PodUtils/podrunner:crates/podrunner-broker-fake/src/lib.rs`,
  `PodUtils/podrunner:crates/podrunner-broker-fake/src/message.rs`) and 1
  at `f9d93c3` (`PodUtils/podrunner:docs/contracts/source-driver.md`).
- `pod-unit`: 9 changes of PodUtils/podssh at `595568e`: podssh moved
  PodUtils/podssh:crates/podssh-cli/src/node_install/ onto `pod-unit` at `ccc5a72`
  (PodUtils/podssh#369), and removed `unix.rs`, `launchd.rs` and
  `windows.rs` of that directory.

## Premise

- Read: the log of the job `sources` of 46458487206; PodUtils/podssh#369.
- Not read: the commits after each pin. The `pod-guest` change can be
  podvm's fix of its frozen `ext.rs` (`846e733`, PodUtils/podvm#687,
  T-1500); PodUtils/podvm#705 asks podcrates to take that writer (T-1676).

## Approach

As T-969: for each changed file, read each commit after the pin. A take
of a tag of podcrates, or a change after the take, gets a `taken` line. A
fix of a frozen file before its take is ported with a test, and the pin
moves. `python3 -I scripts/check-sources.py` gives 0 changes.

## Prove

```sh
python3 -I scripts/check-sources.py
```

## Done

2026-12-02, commit 4a36e8b. Each change was read at its commit in local
clones of podssh, podvm and podrunner:

- `pod-core`: `taken 72084ae6` covers text.rs: podssh's take of v0.86.0
  uses `pod_core::text::{io_words, plain}`. The block moves from
  `595568e` to `0184f95`, the parent of the take, with the blob of text.rs
  there. `23051277` (PodUtils/podssh@T-1054) adds `unresolved`, podssh's
  words of a line of pod-dns: no port; T-1693 holds the ask.
- `pod-guest`: the block of the ext4 writer moves from `797efc1` to
  `846e733` with no port. podvm's `group_nr` is the fix of T-1500 that the
  crate has (`a_superblock_copy_past_group_65535_records_65535`).
- `pod-testkit`: the block of the fake broker moves from `fcff5bc` to
  `35e3cea`. One port: the job message gives `system.runnerEnvironment`
  `self-hosted` (podrunner `ee31cfe`), with the test
  `the_job_message_names_a_self_hosted_runner`
  (`crates/pod-testkit/src/github/message.rs`). The stand-in of
  actions/checkout (`93a4080`, `32819f8`, `0d7280a`), `uses: $/PATH`
  (`d6666ab`) and `CacheServerUrl` (`12dc61f`, `35e3cea`) are podrunner's:
  this fake serves no action and no cache. The block of the contract moves
  from `f9d93c3` to `116c8aa` with no port: the tolerance of `cpu_s`
  (`4f6fbb7`, `116c8aa`) is a rule of the measure of a driver.
- `pod-unit`: `taken ccc5a728` for the podssh block: podssh took v0.86.0
  in node_install (PodUtils/podssh#369) and removed unix.rs, launchd.rs
  and windows.rs. No file changed between the pin and the take.
  `7cb56786` and `3c40ffc3` after the take are podssh's own.

`python3 -I scripts/check-sources.py --clone ...` with local clones of
podssh, podvm, podrunner and podnet: each block of the four crates gives
0 changes (exit 0). A run of all crates gives 1 more change, of
`pod-manual` (podssh `3d7a04ab`, 2026-12-02): T-1750. The read through the
mirror gave HTTP 403 from this host, so the Prove with no clone is not run
here. `cargo test -p pod-testkit --all-features`: 50 passed, 0 failed, 2
ignored. `cargo clippy -p pod-testkit --all-targets --all-features -- -D
warnings`: 0. `cargo fmt --all --check`: 0.

# T-1659: `upstream.yml` is red: the community mirror `https://zig.karearl.com/zig` left the list of ziglang.org

**Source:** the scheduled runs of `upstream.yml` at `04c5d29d` (read: 46458487206, job `mirrors`).
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`scripts/check-zig-mirrors.py` fails five times (`scripts/retry.sh`):
"scripts/zig-mirrors.txt is not https://ziglang.org/download/community-mirrors.txt:
new [], gone ['https://zig.karearl.com/zig']; copy the list again".

## Premise

- Read: the log of the job `mirrors`.
- Not read: the list of ziglang.org now.

## Approach

Copy the list of ziglang.org into `scripts/zig-mirrors.txt` again (the
mirror goes). Read `scripts/fetch-zig.sh` for a use of that mirror.

## Prove

```sh
python3 -I scripts/check-zig-mirrors.py
```

## Done

2026-12-02. `scripts/zig-mirrors.txt` has no `https://zig.karearl.com/zig`; no other file reads that mirror (call C1025). `python3 -I scripts/check-zig-mirrors.py` gives `ok ... the 16 mirrors of https://ziglang.org/download/community-mirrors.txt`. Commit: see `git log` for T-1659.

# T-1720: Drop the ignore of RUSTSEC-2026-0620: move the holders of `curve25519-dalek` 4.1.3 to dalek 5

**Source:** T-1657.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

No 4.x release of `curve25519-dalek` has the fix of RUSTSEC-2026-0620
(5.1.0 has it). `deny.toml` ignores the advisory for 4.1.3. Three crates
hold 4.1.3: `ed25519-dalek` 2.2.0 (the workspace pins version 2, T-779),
`crypto_box` 0.9.1 (`pod-derp`) and `spake2` 0.4.0 (`pod-wormhole`).

## Premise

- Measured (2026-12-02): `cargo tree -i curve25519-dalek@4.1.3
  --workspace --all-features -e normal --depth 1` names these three
  crates.
- Read: `.cargo/config.toml`, the workflows and the scripts set no
  `target-cpu=native` and no `curve25519_dalek_backend` cfg.
- Not measured: a release of `crypto_box` or `spake2` on dalek 5.

## Approach

Do T-779 (`ed25519-dalek` 3). Move `crypto_box` and `spake2` to a release
on dalek 5, or replace each with a crate on dalek 5. Remove the ignore of
RUSTSEC-2026-0620 from `deny.toml`.

## Prove

```sh
cargo tree -i curve25519-dalek@4.1.3 --workspace --all-features
cargo deny --locked check advisories
```

The first command names no package. The second passes with no ignore of
RUSTSEC-2026-0620.

# T-1750: `upstream.yml`: the podssh reader of the variables changed after the pin of `pod-manual` (podssh `3d7a04ab`)

**Source:** T-1658, a run of `python3 -I scripts/check-sources.py` with local clones of the consumers.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`scripts/check-sources.py` reports 1 change of the podssh block of
`crates/pod-manual/SOURCES` (pin `1e5de58`):
`PodUtils/podssh:crates/podssh-cli/src/man/facts/tests.rs` at `3d7a04ab`
("man: the check of variables passes over a unit's constants",
PodUtils/podssh@T-1073). podssh's reader takes each quoted word of the
form of a variable as a read; the commit removes the families `AF_` and
`CAP_` (the address families and the capabilities that a unit of
systemd writes), and a name that the source reads by `var` stays a
variable.

## Premise

- Read: the diff of `3d7a04ab` in a local clone of podssh;
  `variables_read` of `crates/pod-manual/src/scan.rs`.
- The reader of the crate takes only the first argument of a call of
  `CALLS`, clap's `env`, and a constant of `LISTS`. A quoted `AF_NETLINK`
  or `CAP_NET_BIND_SERVICE` elsewhere is no read; the test
  `a_word_of_the_form_of_a_variable_is_no_read` gives `AF_INET`. So the
  defect of podssh is not in the crate.
- Not measured: a run of the test with `CAP_` and an `AF_` name in a call
  of `var`.

## Approach

Move the podssh block of `crates/pod-manual/SOURCES` from `1e5de58` to
`3d7a04ab4a18250a3378ee6eb5d87440510baa10` with the blob
`62553122e2217034ef1992c512668c5a8f631811` and a comment: no port, the
reader of the crate takes no quoted word outside a call. Add
`CAP_NET_BIND_SERVICE` to the words of
`a_word_of_the_form_of_a_variable_is_no_read`, and a case that
`std::env::var("AF_PLANTED")` is a read.

## Prove

```sh
python3 -I scripts/check-sources.py pod-manual
cargo test -p pod-manual --all-features
```

## Done

2026-12-02, commit 83894df. The podssh block of the reader moves from
`1e5de58` to `3d7a04ab4a18250a3378ee6eb5d87440510baa10` with the blob
`62553122e2217034ef1992c512668c5a8f631811` (read in a local clone of
podssh) and the comment that no port is due. The test
`a_word_of_the_form_of_a_variable_is_no_read` has `AF_NETLINK` and
`CAP_NET_BIND_SERVICE`; the new test
`a_name_of_a_unit_s_families_that_a_call_reads_is_a_read` gives
`AF_PLANTED` and `CAP_PLANTED` read by a call. The mirror answered 403 for
a file of podssh from this host, so
`python3 -I scripts/check-sources.py --clone PodUtils/podssh=DIR pod-manual`
ran against a local clone of podssh: exit 0, podnet 9 files, podssh
9 files and 1 file, 0 changes. `cargo test -p pod-manual --all-features`
passed.

# T-1700: `scripts/agent/watch.py`: a title `(to podvm, podcrates)` or `(to podvm and podcrates)` is not meant for podcrates

**Source:** the recon of T-1697 (`meant` of `scripts/agent/watch.py`).
**Category:** defect
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`meant` of `scripts/agent/watch.py` finds a message of another
repository only by the exact text `(to ME)` or `(to all)` in its title. A
COORD message to two sessions, `(to podvm, podcrates)` or
`(to podvm and podcrates)`, is not shown to podcrates. The session misses
the message and its comments.

## Premise

- Read: `scripts/agent/watch.py` (`meant`, `coord`),
  `scripts/agent/watch_test.py`; `docs/session-protocol.md` (the form
  `(to OTHER)` and `(to all)`).

## Approach

1. `addressees(title)`: the names of each group `(to ...)` of the title,
   split on commas and on the word `and`, in lower case.
2. `meant`: an item of another repository is for ME when the label ME is
   on it, or when the names hold ME or `all`. A name that only holds ME
   (`meme`) is not ME.
3. A self-test: `(to other, me)`, `(to other and me)` and
   `(to Other, Me, and third)` are shown; `(to other, meme)` and
   `(to other and someone)` are not.

## Prove

```sh
python3 -I scripts/agent/watch.py --self-test
```

## Done

2026-12-02, commit `ce3fb4b`. `addressees(title)` of
`scripts/agent/watch.py` gives the names of each group `(to ...)`, split
on commas and on the word `and`, in lower case; `meant` takes an item of
another repository when the label ME is on it or the names hold ME or
`all`. The self-test passes with five new titles: `(to other, me)`,
`(to other and me)` and `(to Other, Me, and third)` are shown;
`(to other, meme)` and `(to other and someone)` are not. The old match of
the exact text `(to me)` fails the first three.

# T-1865: `plants.yml`: the shards 0 and 2 meet their limit of 60 minutes

**Source:** `plants` 46896526745 at `b1abac7` (2026-12-02): shards 0 and 2 were cancelled at 60 minutes; the shards 1, 3, 4 and 5 passed.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The plants grew (54 new in `v0.87.0`, more after it): 1234 plants in 6
shards. Shard 0 took 53 minutes on 2026-11-26 and passed 60 minutes on
2026-12-02, so `plants.yml` is red with no missed plant.

## Premise

- Read: the jobs of 46896526745 and of the green run 45895216139.

## Approach

8 shards: `scripts/plant-shard.py 8 N`, the matrix 0 to 7.

## Prove

```sh
for i in 0 1 2 3 4 5 6 7; do python3 -I scripts/plant-shard.py 8 $i | wc -w; done
```

## Done

2026-12-02. `.github/workflows/plants.yml` runs 8 shards of about 154
plants each (155, 154, 154, 154, 154, 154, 154, 155), where 6 shards held
about 206. `check-workflows.py`: 0 faults. Test: the Prove command, and
the next run of `plants.yml`.

# T-1866: `vmess-interop.yml` builds the test `vmess` with no feature `standin`, which the test requires

**Source:** `vmess interop` 46937497640 at `e367bc0` (2026-12-02, step "the road against Xray-core").
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The step gives "error: target `vmess` in package `pod-egress` requires the
features: `vmess`, `standin`". The workflow passed `--features vmess`
alone since the test took the stand-ins of T-1432.

## Premise

- Read: the log of the job; `required-features` of the test in
  `crates/pod-egress/Cargo.toml`.

## Approach

`--features vmess,standin` for the test target.

## Prove

```sh
python3 -I scripts/check-workflows.py
```

## Done

2026-12-02. `.github/workflows/vmess-interop.yml` builds the test with
`--features vmess,standin`. Test: the next run of `vmess-interop.yml`.

# T-1867: `deny.yml`: `pin-project-lite` 0.2.17 is yanked

**Source:** `deny` 46937497595 at `e367bc0` (2026-12-02): "advisories FAILED".
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`cargo deny` gives `error[yanked]` for `pin-project-lite` 0.2.17 (through
`async-compression`, `tokio` and more).

## Premise

- Read: the log of the job.

## Approach

`cargo update -p pin-project-lite`.

## Prove

```sh
cargo deny --locked check advisories
```

## Done

2026-12-02. `Cargo.lock` takes `pin-project-lite` 0.2.19. Test: `cargo deny --locked check advisories` in `.github/workflows/deny.yml`, the next
run.

# T-1869: the gates of `eea6387`: the static probe on Windows and the plant of the byte budget of the layer

**Source:** `ci` 46968835985 (jobs `static` of `x86_64-pc-windows-msvc` and `aarch64-pc-windows-msvc`, step "Build the probe") and `plants` 46968836215 (shard 1 of 8) at `eea6387`, the candidate of `v0.88.0`.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

- `examples/static-probe/src/tpm.rs` called `Tbs::open()`; T-1380 made it
  `Tbs::open(limits)`. The call builds on Windows alone, so no check of
  this host saw it.
- `MISSED relay-layer-budget-ignores-the-cap (T-909)`: since T-1451 the
  test fails first at the check of the move of the offer ("a window of an
  eighth of the cap"), not at "no link met its cap". The plant is caught
  with other words.
- The merge of the work of `v0.89.0` also needed: `answer_wait` in the
  probe's `vless::Dial` (T-1528), and two renames of `pod_release::tool`
  in the exceptions of `scripts/check-private-replace.py` (T-977).

## Premise

- Read: the logs of the jobs; the plant run here with the patch applied.

## Approach

Fix the call, the field and the exceptions; the plant takes both words.

## Prove

```sh
sh scripts/plant-each.sh relay-layer-budget-ignores-the-cap
python3 -I scripts/check-private-replace.py
```

## Done

2026-12-03. `Tbs::open(pod_tpm::transport::Limits::default())` in the
probe (the build for Windows is the next `ci`; a check here stops at the C
of `ring`); `EXPECT` of `scripts/plants/relay-layer-budget-ignores-the-cap.plant`
takes "a window of an eighth of the cap" too (caught here);
`vless::AnswerWait::default()` in the probe; the two exceptions. The work
of `v0.89.0` ships in `v0.88.0`: `docs/releases/v0.88.0.md` holds its
lines. Test: `.github/workflows/ci.yml` (job `static` on Windows) and
`scripts/plant-each.sh`.

# T-1956: Three twins of `pod_core::Prefixed`: a stream that gives back the bytes that a reader took

**Source:** T-1930 (`codegraph.py similar prefixed stream peek`)
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`pod_core::Prefixed` (T-1930) is the shared stream that reads the bytes
given back first, then its stream. Three crates keep a type of their own
for the same work: `pod_session::client::Rewound` (public, the bytes of the
wait for a greeting), `pod-link` `h2::primed::Primed` (the first answer of a
listener before HTTP/2) and `pod-warp` `proxy::client::Prefixed` (one byte
put back). `pod-egress` `trojan::answer::Answered` reads its first bytes
itself, and gives them back the same way.

## Premise

- Read: the four types; each forwards the writes to its stream and reads
  the bytes given back first.

## Approach

Each crate takes `pod_core::Prefixed`: `Rewound` becomes an alias or goes
(a change of the API of `pod-session`, a line in the release), `Primed` and
the `Prefixed` of `pod-warp` go; `Answered` keeps its read of the first
bytes and holds a `Prefixed` for the rest. `codegraph.py similar` finds no
twin after it.

## Prove

```sh
cargo test -p pod-session -p pod-link -p pod-warp -p pod-egress --all-features
python3 -I scripts/codegraph.py dups
```

# T-1957: Two test binaries take a third of the riscv64 shards of `nightly.yml`: `modes` of `pod-term` and `pairing` of `pod-offline`

**Source:** T-938 (the seconds of each test binary of five riscv64 jobs)
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

Under QEMU (riscv64) the binary `modes` of `pod-term` took 1529, 1542,
1878, 2562 s and met the limit of a binary (2700 s) in `nightly.yml` run
46725371411; one test of it runs all that time:
`restore_of_the_modes_at_a_cut_and_the_rest_give_the_modes_of_the_whole_stream`
(at most `CUTS` cuts of each capture, and at each cut a new `Modes`, a new
vte parser and a new model `Screen` over the whole replay). `pairing` of
`pod-offline` took 919 to 976 s. The other 579 binaries take about 5900 s
in all. On arm the two take 566 and 383 s, on powerpc64le 513 and 157 s.

## Premise

- Read: the logs of the riscv64 jobs of nightly runs 45985960020,
  46135405563, 46252377362, 46411305575 and 46725371411
  (`scripts/ci/emulated-seconds.txt` has the seconds).
- Not measured: which part of each test takes the time under QEMU.

## Approach

Measure the parts of each test on riscv64 (or with the dependencies at
opt-level 2, T-916). Take fewer cuts under `pod_testkit::host::emulated()`,
or keep one walk of the stream and check each cut against it, so that the
test is linear in the bytes. The same for `pairing`. Then make
`scripts/ci/emulated-seconds.txt` the new seconds.

## Prove

```sh
cargo test -p pod-term --all-features --test modes
cargo test -p pod-offline --all-features --test pairing
```

The next riscv64 shards of `nightly.yml`: `modes` under 600 s.

# T-1958: `codegraph.py dups` fails on `main`: `carries` of the tests through a proxy over TLS is in two files

**Source:** T-1930 (the check of `codegraph.py dups` before a commit)
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`python3 -I scripts/codegraph.py dups` on `main` at `cddea08` prints "new
test-clone:3fb322115f48009b: one body of 11 lines in 2 files:
crates/pod-proxy/tests/https_proxy.rs carries,
crates/pod-relay/tests/reverse_https_proxy.rs carries", and exits 1. T-1434
(ad0c6a1) copied the helper. The step of `ci.yml` and `scripts/agent/check.sh`
fail on it, so the push of `main` is refused.

## Premise

- Read: both functions (the banner, then `sent` back, within `LIMIT`).

## Approach

One helper in `pod-testkit` (the bytes of a banner, then an echo of `sent`,
within a limit), which both test files call with their `BANNER` and
`LIMIT`. No line in `scripts/dups-baseline.txt`, which only shrinks.

## Prove

```sh
python3 -I scripts/codegraph.py dups
cargo test -p pod-proxy --all-features --test https_proxy
cargo test -p pod-relay --all-features --test reverse_https_proxy
```

## Done

2026-12-03, commit 3a5c2f0. `pod_testkit::echo::carries(io, banner, sent,
limit)` (the feature `echo` of `pod-testkit`, on tokio): the banner, then
`sent` back, within the limit; its panic keeps the words "the bytes within
the limit" of the plant `relay-roost-check-drops-the-line`. The search
(`codegraph.py similar carries proxy`) found no helper of the kind.
`pod-proxy` `tests/https_proxy.rs` and `pod-relay`
`tests/reverse_https_proxy.rs` call it with their `BANNER` and `LIMIT`; the
line `test-clone:3fb322115f48009b` left `scripts/dups-baseline.txt`.
`python3 -I scripts/codegraph.py dups`: "83 known findings, no new one",
exit 0; `cargo test -p pod-proxy --all-features --test https_proxy` (5
tests), `cargo test -p pod-relay --all-features --test
reverse_https_proxy` (4 tests) and the two unit tests of `echo`: each
passes.

# T-1871: `plants.yml`: a group of plants heavier than its share (the relay group) needs a limit of 90 minutes for its shard

**Source:** `plants` 47020293964 at `5feaacd` (2026-12-03): shard 1 was cancelled at 60 minutes; shard 2 missed `enter-userns-no-maps` on its words alone (fixed in `e85ae2a`).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`plant-shard.py` balances the count of plants, not their time. A group
stays in one shard, and a heavy group (the plants of `pod-relay` build and
run the relay tests each time) fills shard 1 past 60 minutes even with 8
shards (T-1865).

## Premise

- Read: the jobs of 47020293964 (shards 3 to 7 ended in 19 to 54 minutes;
  shard 1 was cancelled at 60).

## Approach

1. The limit of a shard is 90 minutes.
2. Then a balance by the measured time of each group, as
   `scripts/ci/test-shard.py` balances the nightly (T-938), when a run
   gives the times.

## Prove

```sh
python3 -I scripts/check-workflows.py
```

The next run of `plants.yml` passes each shard.

Facts of `plants` 48315894944: the limit of 90 minutes is in `plants.yml`. Shard 2 ran 89 minutes and was cancelled at the limit, with 75 plants caught. Two plants of it (`enter-pid-init-keeps-fds`, `enter-proc-outcome-dropped`) ran 30 minutes each to their own `LIMIT` (T-4196). The other plants of the shard took 122 s at most. The shard needs T-4196, and not a longer limit.

## Done

2027-01-01, commit `22f96efaa` (`scripts/plant-shard.py`). The run 53002063412 of `plants.yml` passed each of its eight shards within the limit of 90 minutes; the longest took 63 minutes. `python3 -I scripts/check-workflows.py` passes.

# T-1963: Tests of `pod-core` and `pod-enter` fail when `TMPDIR` is a long path

**Source:** the check of a worktree (the QUIC leg of the stand-in of `pod-cloudflare`) with `TMPDIR` in the scratch directory of the session (2026-12-03): six tests failed; with the default `TMPDIR` they pass.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The socket tests of `pod-core`, `ns_upper` of `pod-enter` and
`crates/pod-enter/tests/confine/image.rs` put a Unix socket or a mount
path under `TMPDIR`. A long `TMPDIR` makes the path of a socket longer than
`sun_path` (108 bytes), so the tests fail with a cause that is not in the
code under test. A session or a runner with a long `TMPDIR` gets a false
red.

## Premise

- Read: the log of that check (six failures, all under a long
  `TMPDIR`); `cargo test -p pod-core -p pod-enter --all-features` with the
  default `TMPDIR` gives 0 failures.
- Not read: which of the six fail on `sun_path` and which on another limit
  of a path.

## Approach

1. Find each test that puts a socket under `TMPDIR`.
2. Give these tests a short directory of their own (for example under
   `/tmp`, or a path relative to a short working directory), as the test
   helpers of `pod-testkit` do, if they do.
3. Add a case that runs one socket test with a long `TMPDIR`.

## Prove

```sh
TMPDIR=$(mktemp -d /tmp/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.XXXXXX) \
  cargo test -p pod-core -p pod-enter --all-features
```

# T-1960: `upstream.yml` is red: the sources of `pod-core`, `pod-gsr` and `pod-unit` changed in podssh, gsocket and podnet

**Source:** the scheduled run 47034009019 of `upstream.yml` at `5feaacd` (2026-12-03), job `sources`, step "Each source against its default branch".
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`scripts/check-sources.py` reports changes after the pin of three blocks:

- `pod-core`: 1 change of Azathothas/podssh at `0184f95`:
  `crates/podssh-relay/src/cache/own.rs -> crates/pod-core/src/files/own.rs`
  (`1211750d serve --revoked-keys reads the binary KRL of ssh-keygen -k`,
  PodUtils/podssh@T-1101).
- `pod-gsr`: 2 changes of hackerschoice/gsocket at `dd62a5a`:
  `include/gsocket/gsocket.h` and `lib/gsocket-util.c` (`b97ee8d add: DoH
  support`, `1763d63 update: Try DoH first, max 15secs of DoH attempt`,
  the merge `10d7ea8`).
- `pod-unit`: 1 change of PodUtils/podnet at `83d4fdd`:
  `PodUtils/podnet:crates/podnet-core/src/autostart.rs` (`a33ede7`,
  `7ddde8a`, `e745878`, PodUtils/podnet@T-219: the take of `pod-unit`
  v0.87.0).

## Premise

- Read: the log of the job `sources` of 47034009019 (the forge mirror);
  each commit after each pin, in local clones of podssh, podnet, podvm and
  gsocket; `crates/pod-gsr/src/session.rs` (the dial of the relay).
- Local `main` (69 commits ahead of `5feaacd`) did not change the three
  blocks.
- Not measured: the other blocks with a clone of each of their
  repositories; the next scheduled run gives them.

## Approach

As T-1658: a take of a tag of podcrates gets a `taken` line; a change that
a consumer needs is ported with a test, and the pin moves; a change of
the protocol source that does not change the protocol moves the pin with
the reason.

## Prove

```sh
python3 -I scripts/check-sources.py pod-core pod-gsr pod-unit
cargo test -p pod-core --all-features --test files
```

## Done

2026-12-03, commit: see `git log --grep T-1960`.

- `pod-core`: the podssh block moves to `1211750d`, with the blob
  `48c2eedf` of own.rs. Port: `files::read_own_bytes(path, others, most)`
  reads a file of bytes of at most `most` bytes on the checks of
  `read_own` (no link followed, a regular file, the owner, `others`); a
  larger file, also one that grows during the read, is refused with "holds
  more than N KiB". `read_own` uses the same `open_own`. podssh reads the
  binary KRL of `serve --revoked-keys` with it, so its take of
  `pod_core::files` needs it. Test:
  `crates/pod-core/tests/files.rs`,
  `a_file_of_bytes_is_read_whole_up_to_its_bound`.
- `pod-gsr`: the block moves to `10d7ea8` with no port. gsocket's
  `GS_hton` asks DNS over HTTPS first, then the system resolver
  (`GS_SECURE_DNS`: DoH alone). The wire, the derivations and the facts of
  `hackerschoice-gsr` do not change. This crate gives the name of the
  shard to the `pod_core::Dial` of its caller, whose resolver can be DoH
  (`pod-dns`).
- `pod-unit`: `taken a33ede72` in the podnet block. autostart.rs did not
  change between the pin and the take; `7ddde8a` and `e745878` after it
  are podnet's own.

`python3 -I scripts/check-sources.py --clone ... pod-gsr pod-unit pod-core`
with local clones: each block gives 0 changes, exit 0.

# T-1962: Dependabot of 2026-12-03: TruffleHog 3.100.1, cosign-installer 4.1.4 and five crates; env_logger 0.11.12 in `pod-h2` declined (GitHub #289 to #293)

**Source:** GitHub #289 to #293 (Dependabot); the daily run of `record-issues.yml` failed on the five numbers
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Five pull requests of Dependabot have no line in `TODO/github.txt`, so
`scripts/check-github-numbers.py` fails and the daily run of
`record-issues.yml` is red. Four of them wait for a judgement (the ruling
"Dependabot": each judged update is a commit of its own on `main`, and the
pull request closes with a link to it). #291 is closed: Dependabot
replaced it with #293.

## Premise

- Read: the diff of each pull request (`pulls/N/files`); the index digest
  of `trufflesecurity/trufflehog:3.100.1` at `registry-1.docker.io` (it
  agrees with #289); `git ls-remote` of `sigstore/cosign-installer`
  `v4.1.4` (`881c63b`, it agrees with #290).
- #291 had `iroh-dns` 1.5.0 and the range `<1.6` in `pod-iroh`; `main` has
  `iroh-dns` 1.6.0, so #293 has the other five updates only.
- `quickcheck` and `env_logger` are dev-dependencies of `pod-h2` alone
  (`vendor/h2`). `scripts/check-vendor.py` holds the fork to h2 0.4.20
  plus `vendor/patches/h2/`. h2 0.4.20 and 0.4.21 require `env_logger`
  `^0.10`.
- `cargo update -p clap --precise 4.6.10` (cargo 1.99.1) also moves eight
  edges of the lock to older major versions (`syn` 3 to 1 in
  `data-encoding-macro-internal`, `indexmap` 2 to 1 in
  `derive-deftly-macros`, `windows-sys` 0.61 to 0.52 or 0.59 in six
  crates), with `incompatible-rust-versions = "allow"`. `cargo update
  --workspace` moves none.

## Approach

Apply #289, #290 and #293 on the current `main` as commits of their own.
Apply the lock of #293 from its diff (`git apply`), not by `cargo update
-p`, and record the rule in `docs/maintenance.md`. Decline #292 with the
reason. Map #289 to #293 in `TODO/github.txt` and `TODO/issues.md`.

## Prove

```sh
python3 -I scripts/check-github-numbers.py
python3 -I scripts/check-workflows.py
cargo metadata --locked --format-version 1 > /dev/null
cargo test -p pod-h2 --all-features
sh scripts/agent/check.sh
cargo deny check
```

## Done

2026-12-03. Commits: `c2c3183`, `a8990e1`, `989689f`, `9432cdc` and the
commit of this Done section.

- #289: TruffleHog 3.100.1 by the digest of its index (`c2c3183`).
- #290: `sigstore/cosign-installer` v4.1.4 by the full commit SHA of its
  tag (`a8990e1`); `check-workflows.py`: 0 faults. The input
  `cosign-release: v3.1.4` stays.
- #293: toml 1.2.3, clap 4.6.10 (clap_builder 4.6.10), blake3 1.8.9
  (constant_time_eq 0.6.2, which adds the build-time crate `rustversion`
  that is already in the lock), plist 1.10.5 and quickcheck 1.1.0, from
  the lock diff of the pull request (`989689f`). The lock diff agrees line
  for line with the pull request; `cargo metadata --locked` passes.
  `quickcheck` 1.1.0 builds `rand` 0.10.4; `rand` 0.8.8 stays for
  `num-bigint-dig` and the dev-dependency of `pod-h2`. `pod-h2` has
  `test = false` and `autotests = false`, so its dev-dependencies do not
  build (`cargo test -p pod-h2 --all-features` builds nothing and passes).
- #291: closed by Dependabot and replaced by #293 (`main` has `iroh-dns`
  1.6.0); no change.
- #292 declined: the change of `vendor/h2/Cargo.toml` is not in
  `vendor/patches/h2/`, so `check-vendor.py` fails; h2 0.4.20 and 0.4.21
  require `env_logger` `^0.10`; and the dev-dependency does not build
  (`test = false`). The fork follows its upstream.
- `docs/maintenance.md`, "Rules of the work": apply the lock of a
  Dependabot pull request from its diff, not by `cargo update -p`
  (`9432cdc`).
- `TODO/github.txt` has #289 to #293 as `pull closed`, and the line of
  pull requests of `TODO/issues.md` names them. `check-github-numbers.py`
  lists #289, #290, #292 and #293 until the four pull requests close.

The full check passed on the final tree (see the commit of this entry).
Not run: `cargo deny check` (this host has no `cargo-deny`; CI runs it).
Not verified here: the TruffleHog image in a run of `secrets.yml` (CI)
and the release job with the new cosign-installer (a run on a tag).

# T-1977: The post-quantum plan of PodUtils/podcrates#294: hybrid key exchange first, then hybrid signatures and release co-signatures

**Source:** GitHub #294 (author MEMBER).
**Category:** feature
**Milestone:** M5
**Priority:** P1
**Effort:** L
**Status:** partial

## Problem

#294 asks for an audit of the cryptography of PodUtils and a move to post-quantum hybrids: X25519MLKEM768 in `pod-tls` and QUIC, a hybrid ML-KEM-768 and X25519 handshake in `pod-e2e` and `pod-session`, hybrid Ed25519 and ML-DSA-65 identities, a hash-based co-signature (SLH-DSA) of release roots, `age` post-quantum recipients for backups, and 256-bit symmetric suites first.

## Premise

- Read: the issue. A triage of a worker found these facts in the code (to verify again): the pure provider of `pod-tls` has X25519, secp256r1 and secp384r1 and no hybrid group, and no TLS 1.3 ChaCha20 suite; `pod-e2e` is Noise_XX_25519_ChaChaPoly_SHA256 through snow 0.10.3, which has no ML-KEM (only Kyber1024 through C code); ml-kem 0.3.4 is in `Cargo.lock` through russh 0.65.4, whose order puts `mlkem768x25519-sha256` first; podnet and podvm build rustls with ring, which has no hybrid group; `slh-dsa` has no stable 0.2; a grant of `pod-relay` is an OpenSSH certificate, and OpenSSH has no ML-DSA certificate.
- Not read: the triage's 21 entries were lost before they reached `main`.
- Read again for step 1 (2026-12-03), each fact of the first item true: `crates/pod-tls/src/crypto/suites.rs` (`ALL_KX_GROUPS` is X25519, secp256r1, secp384r1; TLS 1.3 has AES-256-GCM and AES-128-GCM, no ChaCha20-Poly1305); `crates/pod-e2e/src/lib.rs` (`PATTERN` "Noise_XX_25519_ChaChaPoly_SHA256") and snow 0.10.3 on crates.io (Kyber1024 through `pqcrypto-kyber`, C; no ML-KEM); `Cargo.lock` (ml-kem 0.3.4 only through russh 0.65.4); Eugeny/russh:russh/src/negotiation.rs at v0.65.4 (`SAFE_KEX_ORDER` starts with `MLKEM768X25519_SHA256`); the Cargo files of podnet and podvm (rustls with the feature `ring`) and podrunner (`ring` 0.17) through the forge mirror; rustls 0.23.46 (X25519MLKEM768 only in its aws-lc-rs provider); crates.io (slh-dsa 0.1.0 stable and 0.2.0-rc.5, ml-dsa 0.1.2, x-wing 0.1.1, age 0.13.0); `crates/pod-relay/src/grant/cert.rs` (an OpenSSH certificate of an Ed25519 key). New facts: the kept group hint of `pod-tls` can put X25519 before a hybrid group (T-2101); russh 0.65.4 does not wipe its hybrid secret (T-2119). `docs/research/post-quantum.md` has the inventory.

## Approach

1. Done (2026-12-03): the triage, 24 entries mapped to #294 in `TODO/issues.md`, and the inventory `docs/research/post-quantum.md`. The order: hybrid key exchange (P1) T-2100, T-2101, T-2102, T-2103, T-2104, T-2105, T-2106, T-2107, T-2108; signatures (P2) T-2109, T-2110, T-2111, T-2112, T-2113, T-2115, T-2116; the rest T-2114, T-2117, T-2118 (P2), T-2119, T-2120, T-2121, T-2122, T-2123 (P3).
2. First items: `pod-tls` puts X25519MLKEM768 first in the pure provider (T-2100) and gives a function that puts it first in any provider (T-2101); QUIC with the hybrid group (T-2102); the inventory and a check that fails on a new classical-only key exchange (T-2103); then `pod-e2e` wire 2 with ML-KEM-768 (T-2104).
3. Done: the question for the owner of who makes and holds the post-quantum root key of the releases (Q27); the release job waits for it (T-2113, blocked).
4. A COORD issue to all for the work of the other repositories (T-2108).
5. The entry is done when each entry of step 1 is done.

## Prove

```sh
cargo todo check
```

# T-2061: The notes of a release name each public struct that gained or lost a field (PodUtils/podssh#381, ask 6)

**Source:** PodUtils/podssh#381 (COORD-162 of podssh, ask 6); PodUtils/podssh#379 (COORD-160 of podssh, section 1); author COLLABORATOR.
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The take of `v0.87.0` by podssh met a struct of a public API that gained a field (`pod_egress::wisp::Connect::login`) with no note in the release: podssh's `podssh-ws/src/wisp.rs` builds the struct field by field, and the build broke. The ask: a `#[non_exhaustive]` with a constructor, or a line in the notes for each such change, so that the next take saves a build.

## Premise

- Read: both issues; `docs/maintenance.md`, "A release", step 1 (the notes name "each breaking change" by hand).
- The ruling "Compatibility" allows each change of a public API; the ask is about the notes, not about the change.
- Not measured: how many public structs changed their fields between two tags.

## Approach

1. A new script `check-api-fields.py` in the scripts directory that lists each public struct with public fields whose fields changed between the last tag and the tree (rustdoc JSON of each crate, or a parse of the source), and prints one line for each.
2. The release procedure runs it and puts the lines in the notes of the release (`docs/releases/`), in the section of the breaking changes.
3. A self-test of the script with a planted field.

## Prove

```sh
python3 -I scripts/check-api-fields.py --self-test
```

## Done

2026-12-05, commit `eec8e88e` (branch `w-notes`). The script `scripts/check-api-fields.py [OLD [NEW]]` parses each braced `pub struct` of `crates/*/src/**/*.rs` at two git revisions (the last tag and `HEAD` by default) and prints one line for each struct that gained, lost or retyped a `pub` field, or gained or lost `#[non_exhaustive]` (call C1560: the source, not rustdoc JSON). The release procedure (`docs/maintenance.md`, "A release", step 1) runs it and puts the lines in the breaking changes of the notes. The self-test (7 cases, a planted field, a lost field, a retyped field, a comment and a string that hold a fake struct) is in `scripts/agent/check.sh` and in the job of `ci.yml` beside `check-history.py`; `docs/design.md` names the script. Control: `v0.86.0` against `v0.87.0` lists `pod-egress src/wisp/mod.rs Connect: gained `login``, the struct of the ask.

`python3 -I scripts/check-api-fields.py v0.89.0 main` (the output):

    pod-e2e src/ends.rs Node: gained `chunk`
    pod-enter src/plan.rs Plan: gained `caps`
    pod-relay src/open.rs Failure: retyped `attempts`
    pod-release src/manifest.rs Entry: gained `members`
    pod-release src/manifest.rs Manifest: gained `build_flags`, `commit`, `upstream`, `version`; retyped `tuning`, `vcpus_max`
    pod-release src/sigstore.rs Identity: gained `commit`
    pod-session src/lib.rs Settings: gained `dead_after`, `ping_every`
    pod-session src/pump/watch.rs Watch: gained `beat`

Not verified: the lines are of the source, so a struct in a private module is listed too (call C1560).

# T-2064: One trial record and one validator of measurements, with a small CLI (PodUtils/podvm#730)

**Source:** PodUtils/podvm#730 (COORD-285 of podvm, rule 2a, item 3; for PodUtils/podvm#715, AC 3; author COLLABORATOR).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

PodUtils/podvm#715 (AC 3) asks for a measured ratio of CPU, spawn and I/O for each rung. The `bench` of podinit (PodUtils/podinit#5) and the `RESULTS.md` of the measured crates of podcrates need the same check. Until podcrates answers, podvm measures with numbered experiments and publishes no cost for each rung.

The asks:

1. One versioned trial record: the case, the run, the argv, the exit, the signal, the timeout, the monotonic time, the metrics, the SHA-256 of stdout and of stderr, the outcome of the setup and of the cleanup. No host name in it.
2. One validator that maps each case and run of the manifest to exactly one command record and one raw trial, compares each argv with the manifest, parses the metrics again from the stored output, binds the summary to the SHA-256 of the manifest and of each raw file, and fails on a failed setup or a leftover process.
3. One table-driven negative test: the seven forged results of the kit, and H1 to H4 of podvm: H1, a failed trial hides when the summary lowers `n_ok` (the validator reads the trials 1 to `n_ok` only); H2, a metric changed in the raw file and the summary together (the stored output is not parsed again); H3, a recorded argv that differs from the argv of the manifest; H4, the same evidence against another manifest (no digest binds them).
4. A form that a static binary can call (a crate with a small CLI), so that a released `probe` can check a cost before it shows it. A script under `scripts/` is enough for the first version.

Ideas of the kit (an outside kit of 2026-12-02, its `benchmarks/`) to take: the full argv of each trial goes to a command log before the child starts; a trial fails on a failure marker also with exit 0, on zero work, and on a metric that is not finite; oracle groups (arms that must give the same checksum); the validator computes the median, the minimum, the maximum and p95 again from the raw trials; each cell has a status `measured`, `failed`, `unavailable` or `not_applicable` with a reason. The faults of the kit by reading: a failed setup command does not fail the trial; a child that leaves the process group is not found; stdout has no size limit; the record of the host holds the host name.

## Premise

- Read: the ask; `scripts/check-results.py` (it checks the table of a `RESULTS.md` alone: columns, a date and a commit); `crates/pod-harness` checks traffic classifiers, not trials.
- Not read: the kit (podvm says not to run its binaries).

## Approach

1. A crate `pod-trial` (library and a small CLI `pod-trial run|check`, static): the record of ask 1 as JSON lines, a runner that writes the argv before the start, runs the child in its own process group with a byte limit on stdout and stderr, kills the group at the timeout, and records a leftover process.
2. The validator of ask 2, with the statistics computed from the raw trials alone.
3. The negative table of ask 3 as tests, each forged case refused with its own reason.
4. `scripts/check-results.py` reads the summary of a trial for a row of `RESULTS.md` when the row names one.

## Prove

```sh
cargo test -p pod-trial --all-features
python3 -I scripts/check-results.py --self-test
```

## Done

2026-12-04, commits `0fa0fe1a` and `e061026c` (branch `w-trial`). The crate `pod-trial`: the manifest (`pod-trial.manifest.v1`), the records (`pod-trial.command.v1`, `pod-trial.trial.v1`, `pod-trial.summary.v1`, no host name), the runner on Unix (the command record synced before the start, a process group for each process, the kill of the group at the time limit, the byte limit, the mark `POD_TRIAL_MARK` that finds a process that left its group by `setsid`, a pipe held open), the validator (`check`, 15 kinds of refusal) and the static binary `pod-trial run|check|man` (feature `cli`, its manual from `pod-manual`, `man/pod-trial.1`). The negative table `tests/forged.rs` refuses K1 to K7 (call C1250), H1 to H4, a failed setup, a leftover process and four faults of the binding of the files, each with its own kind and words; the plant `trial-metrics-not-parsed-again` fails it with "H2 ...: not refused" (the plant applied by hand to this tree; `plant-each.sh --apply` finds 0 stale). `scripts/check-results.py` binds a row that names `trial: MANIFEST DIR` to its evidence; its self-test has 16 cases. `pod-manual` takes `clap::flags_agree` and `clap::examples_parse`, which the tests of `pod-release`, `podlab` and `pod-trial` share. The binary is in the static job of `ci.yml` and in `check-probe.py`; the library is in both static probes. Calls C1250, C1251.

`cargo test -p pod-trial --all-features`: 23 tests pass (lib 4, bin 8 with 1 ignored, cli 2, forged 3, runner 6). `python3 -I scripts/check-results.py --self-test`: 16 cases agree.

2026-12-04, commit `641a2ac7` (branch `w-trial`, after the merge of `main`). The test `the_rules_of_the_manual_are_the_rules_of_the_parser` of the binary, as `podlab` and `pod-release` have: the one conflict of `man` is in the manual, and a `requires` added to the parser shows in the manual. `cargo clippy -p pod-trial --all-targets --all-features -- -D warnings`, `RUSTDOCFLAGS=-Dwarnings cargo doc -p pod-trial --no-deps` and `cargo fmt --all --check` pass. `sh scripts/plant-each.sh trial-metrics-not-parsed-again`: caught (exit 101). `sh scripts/agent/check.sh notest`: fmt, lint, doc, size, paths and codegraph (0 clones or twins) pass. Each source file of the crate has at most 323 lines. Not verified here: the static build of `pod-trial` on each target of `ci.yml`, and the runner on macOS (no `/proc`: the probe of the group alone).

# T-2103: The post-quantum inventory and a check that fails on a new classical-only key exchange (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), step 2 of T-1977.
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** M
**Status:** partial

## Problem

#294 asks for a "Complete Cryptographic Inventory & Required Changes". With no check, a new crate or a new road can add an X25519, ECDH or SPAKE2 exchange that has no post-quantum part, and nobody sees it.

## Premise

- Read: the sources of `crates/` for the names of key exchanges (`x25519_dalek`, `StaticSecret`, `NamedGroup::`, `Noise_`, `crypto_box`, `spake2`, `KEX_ECDH`, `DHKEM`), `Cargo.lock`, the Cargo files of podnet, podvm, podrunner, podssh and podstat (forge mirror), and crates.io (fetch mirror). The result is `docs/research/post-quantum.md`.
- Not read: each call of `rustls::crypto::ring::default_provider()` in the consumers.

## Approach

1. Done: `docs/research/post-quantum.md`, with table 1 (key exchanges), table 2 (signatures), table 3 (symmetric suites), the dependencies and the consumers.
2. A script scripts/check-pq.py (CI, `ci.yml`, and `scripts/agent/check.sh`): it reads table 1; it fails on a file of `crates/` that names a key exchange and is not in the table, on a new dependency of a key exchange (`x25519-dalek`, `crypto_box`, `spake2`, `snow`, the feature `ecdh` of `p256` or `p384`) in a crate that is not in the table, and on a `classical` row whose entry is done. `--self-test` and `--plant` as the other checks.
3. Each entry of #294 that changes a row changes the table in the same commit.

## Prove

```sh
python3 -I scripts/check-pq.py
python3 -I scripts/check-pq.py --plant
```

# T-2108: A COORD issue to all: the post-quantum work of the other repositories of PodUtils (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), step 4 of T-1977.
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** open

## Problem

#294 lists work in the other repositories: podnet, podvm and podrunner replace `rustls::crypto::ring::default_provider()` with the provider of `pod-tls`; podssh wipes `combined` in its vendored russh, shows the group in `podssh doctor` and adds `--require-pq`; podstat reports the group of each probe; podrunner signs its pin lists with the hybrid identity and builds its Go sidecars with Go 1.24 or later; podswarm changes its specification (the hybrid provider on each road, `pod-identity` v2, an HMAC invite verifier); static-pkgs pins OpenSSL 3.5 or later and OpenSSH 9.9p1 or later; podsnap and podkey take `age` post-quantum recipients; each release workflow adds the post-quantum co-signature. A session of podcrates does not edit another repository.

## Premise

- Read: the Cargo files of podnet, podvm, podrunner, podssh and podstat through the forge mirror (`docs/research/post-quantum.md`, section 5).
- Not read: the specifications of podswarm and podsnap.

## Approach

1. When T-2100 and T-2101 are in a tag: one COORD issue `(to all)` with the tag, `pod_tls::crypto::hybrid_first`, and the list of asks of each repository, one line for each, from #294.
2. A second COORD issue with the tag of T-2104 and T-2105 (the wires change together).
3. Each answer maps to the entries of this record; podswarm's ask waits for its session (the ruling "podswarm").

## Prove

```sh
cargo todo check
```

## Start condition

T-2100 and T-2101 are in a release tag.

# T-2113: The release job signs `SHA256SUMS` with the post-quantum root key (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), step 3 of T-1977.
**Category:** release
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** blocked

## Problem

#294: "Add PodUtils PQ release co-signature (`SHA256SUMS.pqsig`, `SLH-DSA-SHA2-128s` or `ML-DSA-87`) alongside Sigstore in release workflows". The job needs a private key that somebody makes and holds.

## Premise

- Read: `.github/workflows/release.yml` (keyless Sigstore of `SHA256SUMS`); Q27 in `TODO/PROGRESS.md`.
- Not read: the release workflows of the other repositories.

## Approach

1. After the ruling of Q27: the job `release` reads the key from the organization secret on a tag `v*` only, signs `SHA256SUMS` with SLH-DSA-SHA2-128s (T-2112) and uploads `SHA256SUMS.pqsig`.
2. A dry run of the job on a fork tag checks the signature with `pod-release`.
3. T-2108 gives the step to the other repositories.

## Prove

```sh
python3 -I scripts/check-workflows.py
```

## Blocker

The owner answers Q27 (`TODO/PROGRESS.md`): who makes and holds the post-quantum root key.

# T-2116: `pod-offline`: hybrid signatures of the discovery, the bundles and the log (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), with T-1977.
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

#294: "Upgrade signatures to `pod-identity` v2 (hybrid `Ed25519 + ML-DSA-65`)" for the discovery announcements, the offline bundles and the replication log of `pod-offline`.

## Premise

- Read: `crates/pod-offline/src/lib.rs` and `crates/pod-offline/src/discovery.rs` (Ed25519 announcements, the eight-word pairing bound to an Ed25519 key).
- Not measured: an announcement with an ML-DSA-65 signature against the size of a radio frame (AX.25).

## Approach

1. Each signature of the crate is the hybrid signature of T-2109; the formats change their version.
2. An announcement that is too large for one frame carries the fingerprint and the Ed25519 half, and the ML-DSA half follows in the first exchange.
3. Tests: each half changed fails.

## Prove

```sh
cargo test -p pod-offline --all-features
```

## Start condition

T-2109 is done.

# T-1979: `pod-enter`: two unit tests share one scratch directory, and `ci` fails at random

**Source:** `ci` run 47142280301 (push of `0515a6a`), job `test`.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`tests::a_file_as_the_workdir_has_no_docker_clause_in_each_form` failed with `NotFound` at the write of its file `f`, after its `create_dir_all`. `tests::a_file_and_an_escape_are_no_workdir` uses the same directory, `pod-enter-workdir-file-PID`, and removes it first. libtest runs the two tests in parallel in one process, so one test can remove the directory of the other.

## Premise

- Read: the log of the job; `crates/pod-enter/src/tests.rs`. A scan of the scratch names of each test binary of the workspace (`temp_dir().join(format!("NAME-{`) found no other name that two tests of one binary share. The two helpers `scratch` of `pod-guest` (`ext4/tests.rs`, `ext4/tests_image.rs`) share a prefix but take disjoint names today.

## Approach

1. Give `a_file_and_an_escape_are_no_workdir` its own directory, `pod-enter-workdir-escape-PID`.
2. Give the helper of `pod-guest` `ext4/tests_image.rs` its own prefix, `pod-guest-ext4-image-`, so that a new name cannot collide.

## Prove

```sh
cargo test -p pod-enter --all-features --lib workdir
cargo test -p pod-guest --all-features ext4
```

## Done

2026-12-03, commit `4df36690`. `a_file_and_an_escape_are_no_workdir` uses `pod-enter-workdir-escape-PID`; the helper `scratch` of `pod-guest` `ext4/tests_image.rs` uses the prefix `pod-guest-ext4-image-`. Test: `tests::a_file_as_the_workdir_has_no_docker_clause_in_each_form` and `tests::a_file_and_an_escape_are_no_workdir` (`pod-enter`, `--lib workdir`) pass 30 runs of 30 with 8 test threads; `cargo test -p pod-guest --all-features ext4` passes.

# T-2240: `ci`: the test job passes its limit of 40 minutes; the stable test of the fuzz targets goes to a job of its own

**Source:** `ci` run 47165443985 (push of `2f93a0a`), job `test`.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The job `test` of `ci.yml` ended at its limit of 40 minutes, in the step "The stable test of the fuzz targets". The step "Test" took 1310 s (1015 s in run 47118431686), and the fuzz step builds `fuzz/`, a workspace of its own, after it (311 s in run 47118431686). The green runs of the job took 31 to 39 minutes.

## Premise

- Read: the jobs and the times of the steps of runs 47165443985 and 47118431686; `.github/workflows/ci.yml` (the job `test`, the job `all`).

## Approach

1. Move the step "The stable test of the fuzz targets" to a new job `fuzz-test`, with its own toolchain and cache of the registry, in parallel with `test`.
2. The job `all` needs `fuzz-test`.
3. Set the limit of the job `test` to 50 minutes: the step "Test" grows with the crates.

## Prove

```sh
python3 -I scripts/check-workflows.py
```

The next `ci` run on `main`: the jobs `test` and `fuzz-test` pass in their limits.

## Done

2026-12-03, commit (this one). `ci.yml` has the job `fuzz-test` (limit 30 minutes) and the job `test` has a limit of 50 minutes; `all` needs `fuzz-test`. Test: `scripts/check-workflows.py` passes; the jobs `test` and `fuzz-test` of the `ci` run of this push.

# T-2370: `upstream.yml` is red: the sources of `pod-core`, `pod-gotmpl`, `pod-guest` and `pod-services` changed in podssh and podvm

**Source:** the scheduled run 47274674266 of `upstream.yml` at `8d47a4ce` (2026-12-04), job `sources`, step "Each source against its default branch".
The port of `a99eacb` answers PodUtils/podvm#743 (COORD-296 of podvm: the qcow2 writer of a disk of parts).
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`scripts/check-sources.py` reports changes after the pin of five blocks:

- `pod-core`, Azathothas/podssh at `1211750`: `cache/own.rs` removed;
  `podssh-ws/src/names.rs` changed (`846f7f31`, `bc5c8e5f`: the take of
  v0.88.0).
- `pod-core`, PodUtils/podvm at `d643129`: `number.rs` changed (`8d647e2`:
  the take of `pod_core::number`, COORD-270; `23d955a`).
- `pod-gotmpl`, PodUtils/podvm at `2497a26`: the files of
  PodUtils/podvm:crates/podvm/src/format changed or removed (`ab99609`: the take of
  v0.88.0, COORD-272).
- `pod-guest`, PodUtils/podvm at `846e733` and `f609146`: the files of the
  ext4 writer changed or removed (`58a21c2`: the take of
  `pod_guest::ext4`; `38311d0`); `incus/vm/qcow2.rs` changed (`aeae913`:
  the take of `pod_guest::qcow2`; `a99eacb`).
- `pod-services`, PodUtils/podvm at `7af63a0`: two scripts that hold
  values changed (`f4a9934`, `560b920`, `ad28c6b`).

## Premise

- Read: the log of the job `sources` of 47274674266; each commit after
  each pin, in local blobless clones of podssh, podvm and podnet.
- `a99eacb` (PodUtils/podvm@T-1998) is before the take `aeae913`: it gives the
  qcow2 writer a disk of parts (`Part`, `Disk`, `write_disk`), as the root
  disk of an incus VM is a GPT around the file of its file system. podvm
  kept the parts after its take and names them an ask to podcrates.
- `bc5c8e5f` adds `NODE_NAME_RULE` to podssh, the words of the rule of
  `check_node_name`, after the take.
- The other commits are takes, or changes of a consumer after its take,
  or changes of a script that change no value of `pod-services`.
- Not measured: the blocks of the other crates with a clone; the job of
  the next run gives them.

## Approach

As T-1658 and T-1960: a take of a tag of podcrates gets a `taken` line; a
change that a consumer needs is ported with a test; a change of a script
that changes no value moves the pin with the reason.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podvm=DIR --clone Azathothas/podssh=DIR --clone PodUtils/podssh=DIR --clone PodUtils/podnet=DIR pod-core pod-gotmpl pod-guest pod-services
cargo test -p pod-guest --all-features --lib qcow2
cargo test -p pod-core --all-features --lib names
```

## Done

2026-12-04, commit: see `git log --grep T-2370` (branch `w-red`).

- `pod-core`: podssh block: `taken 846f7f31` for `names.rs` and
  `taken 92818532` for `cache/own.rs` (its T-820: the cache reads through
  `pod_core::files`). Port: `pod_core::names::NODE_NAME_RULE`, the words
  of the rule of `check_node_name` that podssh's `bc5c8e5f` added. Test:
  `the_words_of_the_rule_agree_with_the_check`. podvm block: `taken
  8d647e2`; `23d955a` after it adds a rule of podvm's own table.
- `pod-gotmpl`: `taken ab99609`.
- `pod-guest`: `taken 58a21c2` (the ext4 writer, both blocks). Port of
  `a99eacb`: `qcow2::{Part, Disk, write_disk}`, a disk of parts (bytes,
  or the first bytes of a file, each at an offset, zeros elsewhere);
  `Disk::new` refuses a part that is not on a cluster, that shares a
  cluster with the part before it, or that ends past the disk (`Usage`).
  `write` is `write_disk` of one part. The blob of `qcow2.rs` moves to
  `9149826a` with `taken aeae913`. The GPT (`incus/vm/gpt.rs`) stays in
  podvm. Test: `a_disk_of_parts_gives_back_each_part_and_zeros_elsewhere`.
- `pod-services`: the block moves to `7d44b27` with no value changed.
- `python3 -I scripts/check-sources.py` with local clones of podvm,
  Azathothas/podssh, PodUtils/podssh and podnet on the four crates: 0
  changes, exit 0. `cargo test -p pod-guest --all-features --lib qcow2`: 4
  passed. `cargo test -p pod-core --all-features --lib names`: 10 passed.
  Clippy with `-D warnings` and `cargo doc` with `-Dwarnings`: clean.
- Not measured: the other blocks with a clone (the next scheduled run).

# T-2372: The nightly at `2f93a0ac` is red on Windows and macOS: four tests take the paths, the words or the refused port of Linux

**Source:** `nightly.yml` run 47257594401 at `2f93a0ac` (schedule, 2026-12-04), the jobs `test (windows-2025)` (144788723640), `test (windows-11-arm)` (144788723725), `test (macos-15)` (144788723769) and `test (macos-15-intel)` (144788723694), step "Test".
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

On Windows:

- `pod-release` `tool::tests::a_changed_member_in_the_store_is_fetched_again`
  (`tool/tests.rs:198`) looks for "/tool has SHA-256 ", and
  `tool::tests::each_failure_is_one_true_line` (`tool/tests.rs:263`) for
  "/file/demo: ". Windows parts the names of a path with `\`.
- `pod-unit` `a_caller_with_no_privilege_is_refused_before_any_write`
  (`tests/install_system.rs:116`) looks for "run it as root", and
  `the_root_check_and_the_probes_name_only_this_platform`
  (`tests/install_system.rs:342`) for "Windows". Since T-1971 the words
  on Windows are "run it as an administrator".
- `pod-relay` `a_pair_file_that_cannot_be_used_holds_its_path_apart`
  (`tests/pair.rs:258`) compares with "No such file or directory";
  Windows says "The system cannot find the file specified." (the class of
  T-1600).

On macOS, `pod-derp` `a_proxy_that_refuses_ends_the_search_after_one_probe`
(`tests/derp_home.rs:51`) holds a proxy port with a bound socket that does
not listen. macOS drops the SYN with no reset (T-936), so the probe meets
its time limit, the cause is not of the proxy, and the search tries a
second server.

The code under test is correct in each case.

## Premise

- Read: the logs of the four jobs.
- `pod_testkit::os::MISSING` (T-1600) and `pod_testkit::refused`
  (T-936) give the words and the refused port of each platform.
- `pod-proxy`'s `tests/closed/mod.rs` and `pod-warp`'s
  `tests/common/mod.rs` (`dead`) are copies of `pod_testkit::refused` that
  give port 1 on macOS.
- Not run here: the tests on Windows and macOS (CI runs them).

## Approach

Each test takes the path, the words or the port of this platform: the
`display()` of the path, `pod_testkit::os::MISSING`, the remedy of
`cfg!(windows)`, `pod_testkit::refused::refused()`. The two copies of the
refused port use `pod_testkit::refused` too.

## Prove

```sh
cargo test -p pod-release --all-features --lib tool::
cargo test -p pod-unit --all-features --test install_system
cargo test -p pod-relay --all-features --test pair
cargo test -p pod-derp --all-features --test derp_home
cargo clippy -p pod-release -p pod-unit -p pod-relay -p pod-derp --tests --target x86_64-pc-windows-gnu -- -D warnings
```
The jobs `test (windows-2025)`, `test (windows-11-arm)`, `test (macos-15)`
and `test (macos-15-intel)` of the next `nightly.yml` run pass these
binaries.

## Done

2026-12-04, commit: see `git log --grep T-2372` (branch `w-red`).
`tool::tests::a_changed_member_in_the_store_is_fetched_again` and
`tool::tests::each_failure_is_one_true_line` take the `display()` of the
path; `a_caller_with_no_privilege_is_refused_before_any_write` and
`the_root_check_and_the_probes_name_only_this_platform` take the remedy of
`cfg!(windows)`; `a_pair_file_that_cannot_be_used_holds_its_path_apart`
takes `pod_testkit::os::MISSING`;
`a_proxy_that_refuses_ends_the_search_after_one_probe` takes
`pod_testkit::refused::refused()`. The copies of the refused port in
`crates/pod-proxy/tests/closed/mod.rs` and `crates/pod-warp/tests/common/mod.rs`
use `pod_testkit::refused`. On Linux: `pod-release` `tool::` 12 passed,
`pod-unit` `install_system` 10, `pod-relay` `pair` 13, `pod-derp`
`derp_home` 3, `pod-warp` each test target passed, `pod-proxy`
`blocking_streamed`, `egress`, `dial`, `fetch`, `http_proxy` and `get` 52. Clippy with `-D warnings` on the ten crates: clean. Not run here:
the Windows and macOS builds and tests (no target of Windows on this host;
the next `nightly.yml` run is the proof).

# T-2373: `plants.yml` misses four plants that `plant-each.sh` catches here

**Source:** `plants.yml` run 47272552422 at `d1accb3e` (push, 2026-12-04), the jobs `plants (shard 2 of 8)` (144838402970), `plants (shard 3 of 8)` (144838403231) and `plants (shard 6 of 8)` (144838403052); and run 47106758244 at `421fc72b` (push, 2026-12-03), job `plants (shard 0 of 8)` (144254503157).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`plant-each.sh` reports MISSED for:

- `enter-join-mnt-by-the-pidfd` (T-2270), exit 1: the test of the plant
  failed (libtest's summary names
  `a_join_by_a_descriptor_of_the_mount_namespace_after_the_user_namespace`
  under `failures:`), but the line `test NAME ... FAILED` is not whole.
  The tests run with `--nocapture`: the text of another test comes after
  `test NAME ... `, and `FAILED` is on a later line.
- `turn-coturn-redirect-not-followed` (T-381), exit 1: the output shows
  only the end of coturn's log. `turn-tests.sh` runs the tests in parallel
  with `--nocapture` too.
- `enter-volume-through-a-link` (T-738), exit 1: EXPECT is one result,
  `Ok(3)` (a bind through the link). The output shows only its last 15
  lines, which hold no cause.
- `egress-vless-open-wait-none` (T-1528), exit 0 in both runs: the test
  passed with the plant. The stand-in that refuses the ID closes the
  session at once; the close can come before the first read of the
  answer, and a read with a wait of zero still sees it.

## Premise

- Read: the logs of the four jobs; `scripts/plant-each.sh`; the four
  plants; `crates/pod-egress/src/vless/mod.rs` (`answer_wait`, `open`) and
  `crates/pod-egress/src/standin/vless.rs` (`serve_ws`).
- `tokio::time::timeout` polls its future before its deadline, so a wait
  of zero reads a close that is already there.
- Not measured: the output of the failed runs of
  `enter-volume-through-a-link` and `turn-coturn-redirect-not-followed`
  on the runner (`plant-each.sh` printed the last 15 lines only, and the
  run has no artifact).

## Approach

1. `plant-each.sh`: for an EXPECT of the form `test PATH \.\.\. FAILED`,
   the line `    PATH` of libtest's summary is a match too. A MISSED plant
   shows each line with a panic, a failed test or an error first, then
   the end of the output.
2. `enter-volume-through-a-link`: EXPECT takes each result of the failed
   assertion (`Ok` or `Err`).
3. `egress-vless-open-wait-none`: the test checks that the open of the
   silent target took the floor of the wait (`OPEN_WAIT_FLOOR`), which a
   wait of zero does not take; EXPECT takes this line too.

## Prove

```sh
sh scripts/plant-each.sh --apply
sh scripts/plant-each.sh egress-vless-open-wait-none
cargo test -p pod-egress --all-features --test vless -- a_pipe_that_waits_one_open_fails_a_refused_id_and_takes_a_silent_target_soon
```
The next run of `plants.yml` catches the four plants, or shows the cause
of a miss.

## Done

2026-12-04, commit: see `git log --grep T-2373` (branch `w-red`).
`scripts/plant-each.sh`: `shows_expect` takes the line `    PATH` of
libtest's summary for an EXPECT `test PATH \.\.\. FAILED` (call C1240);
a MISSED plant shows each panic, failed test and error before the last 15
lines. On the tail of the CI log of `enter-join-mnt-by-the-pidfd` the new
match is a catch, and a control EXPECT of another test is not.
`enter-volume-through-a-link`: EXPECT `the run with a volume through a
link: (Ok|Err)`. `egress-vless-open-wait-none`: the test
`a_pipe_that_waits_one_open_fails_a_refused_id_and_takes_a_silent_target_soon`
checks `took >= OPEN_WAIT_FLOOR`; `sh scripts/plant-each.sh
egress-vless-open-wait-none`: caught (exit 101). `cargo test -p pod-egress
--all-features --test vless`: 13 passed. `sh scripts/plant-each.sh
--apply`: 0 stale. Not measured: the cause of the misses of
`enter-volume-through-a-link` and `turn-coturn-redirect-not-followed` on
the runner, which the next `plants.yml` run shows.

# T-2374: `watch.py` and `runs.py` read through `gh api` when the mirror refuses a read (PodUtils/podnet#899)

**Source:** PodUtils/podnet#899 (COORD-176 of podnet; author COLLABORATOR). The same refusal here: `runs.py --once` gave `GET repos/PodUtils/podcrates/actions/runs: HTTP 403` at the start of the session of 2026-12-04, and `gh api` of the same path passed.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The two watchers read the GitHub API only through
`forge.web.pkgforge.dev/github` (`watch.read`). When the mirror refuses
each read (HTTP 403, 429 or 5xx after `TRIES`), `runs.py` reports no run
and `watch.py` reports no issue. A session then sees no red run and no
new ask, and its log shows only one line of failure for each poll.

## Premise

- Read: the ask; `scripts/agent/watch.py` (`read`, `MIRROR`, `TRIES`);
  `scripts/agent/runs.py` (`get`).
- `gh api PATH` reads the same path with the token of the session, when
  `gh` is on `PATH` and has a token. The output of `gh api` is the JSON
  of the answer; its exit code is not zero on an HTTP error.

## Approach

1. One fallback in `watch.read`: when the mirror refuses a read after its
   tries, read the same path once with `gh api` (no shell; a time limit),
   when `gh` is on `PATH`. Print one line that names the path that gave
   the answer (`via gh api`). `runs.get` uses the same fallback before its
   own failure line.
2. When each path fails, print one line with the two causes, and go on at
   the next poll.
3. One table-driven self-test of each watcher: the mirror answers; the
   mirror refuses and `gh` answers; each refuses; no `gh` on the host. The
   runner of `gh` is a parameter, so the test runs no process.
4. Answer PodUtils/podnet#899 in the hand-off of the next release.

## Prove

```sh
python3 -I scripts/agent/watch.py --self-test
python3 -I scripts/agent/runs.py --self-test
```

## Done

2026-12-04, commit: see `git log --grep T-2374` (branch `w-watch`).
New module `scripts/agent/ghread.py` (`read`, `fallback`, `run_gh`). After
the mirror refuses a read (403, 429, 5xx or no answer) after its tries,
`watch.get` and `runs.get` read the same path once with `gh api` (no
shell, 30 s limit, only when `gh` is on PATH) and print one line that
names the path that answered, or one line with both causes. A 404 of the
mirror does not use `gh`. Each `--self-test` has a table of four cases
(mirror answers; mirror refuses and gh answers; each refuses; no gh) with
the runner of `gh` and the finder of `gh` as parameters, so no test starts
a process. `docs/hosted-sessions.md`, "The watchers", and the docstrings
say it. `watch.py` has 486 lines. Live: `runs.py --repo PodUtils/podcrates
--once` shows the runs. The answer to PodUtils/podnet#899 goes in the
hand-off of the next release (step 4).

# T-2411: No run of GitHub Actions starts after 2026-12-04 15:19 UTC: the pushes and the schedules of `main` have no run (GitHub #298)

**Source:** the runs of `main` (`gh api repos/PodUtils/podcrates/actions/runs`, 2026-12-05 00:07 UTC): the last run is `deny.yml` (schedule) at 2026-12-04 15:19 UTC; the pushes `69316c24`, `a6a1ceb6`, `3e03574d`, `dedc5600`, `1847288b` and `01d026c0` have no run. The dispatch probe of the session (the ruling "Dispatch probe") answered HTTP 422 "Actions has been disabled for this user". GitHub #298 is the request to the operator.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

No workflow of this repository runs: not `ci.yml` and the other gates of a
push, not the scheduled `nightly.yml`, `deny.yml` and `services.yml`. The
checks of `scripts/agent/check.sh` on the host of the session are the only
proof of each push, and a release cannot run: `release.yml` needs a green
`ci` of the head of `main`.

## Premise

- Read: the list of runs of the repository (4710 runs; the newest at
  2026-12-04 15:19 UTC); the answer of the dispatch probe.
- Not read: the setting of Actions of the repository
  (`actions/permissions`: the proxy of the session refuses the path).
- A scheduled run starts with no account of a session, so the stop of the
  schedules points to a setting of the repository or of the organization,
  not only of the account of the session. Not measured.

## Approach

1. The operator runs the block of a request (GitHub #298: `ci` and
   `plants` red at `01d026c0`, T-2761; now GitHub #299 for the head with
   the fix) and writes the output back; when Actions is off for the
   repository, the owner enables it.
2. When runs start again: read the runs of the head of `main`; a red run
   gets its entry before other work.
3. Cut `v0.90.0` only after a green `ci` of its head.

## Prove

```sh
gh api 'repos/PodUtils/podcrates/actions/runs?branch=main&per_page=5' --jq '.workflow_runs[].created_at'
```

## Done

2026-12-08. The runs start again: the push of `91a5a066` started `ci`,
`deny`, `secrets` and `issue-sync` (2026-12-06), and `ci` is green. The
schedules run (`deny`, `nightly`, `services`, `upstream`). The dispatch
probe passes (`.github/workflows/record-issues.yml`, run 47971309014; `scripts/agent/runs.py` reads each run). `v0.90.0` is out
(release run 47513487717); its hand-off is COORD-174 (GitHub #310).
GitHub #299 and #300 are closed.

# T-2981: Hosted session setup and build limits

**Source:** the owner: extend the hosted session setup to the cloud VM, and set the job count from the CPU count.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The hosted VM needs the same setup and checks as the other hosts. A
fixed Cargo job count does not account for the CPU count or memory.

## Premise

The hosted VM has sibling clones next to the checkout. Its default
Python lacks `tomllib`. Both detached watchers survive the start shell.
Sleep and wake were not tested on the live VM.

The check with the host tools reported a peak process RSS of
1,815,492 KiB. Allow 3 GiB per build job for that peak and concurrent
work within the job. This is a budget, not a memory guarantee.

## Approach

Start with the shared script. On wake, start only missing watchers.
Find source clones in the parent directory when the check names them.
Report tool and check availability without installing tools. Reuse Zig
when it is installed outside PATH. Limit jobs by CPUs and memory unless
the shell sets a job count. Document a dependency-only blueprint.

## Prove

```sh
python3 -IB scripts/agent/session_start_test.py
python3 -IB scripts/agent/hosted_tools_test.py
sh scripts/cloud-ready.sh
sh scripts/agent/check.sh
```

## Done

2026-12-06, working tree: four tests in
`scripts/agent/session_start_test.py` and two tests in
`scripts/agent/hosted_tools_test.py` pass. Setup reports Zig 0.16.0.
`sh scripts/cloud-ready.sh` reports eight jobs and the installed musl
target with Python 3.12 on PATH. The watcher PIDs stay the same across
two calls to the start script. The host's systemd 249 fails unit
verification. The same test binary reports 13 passed with systemd 255
in a clean Ubuntu 24.04 container. The blueprint is not applied.

`scripts/cloud-ready.sh` reports the verifier version and warns below
255. The hosted-session guide gives the container procedure and the
supported base images. It records that the `/dev/shm` canary disappeared
without a reboot and that the cause is unknown.

On Ubuntu 22.04, installing QEMU 6.2 exposes four failures in the
`pod-guest` tests. Three need the newer QMP commands. The VNC refusal
test reads the emulator at a fixed path and expects no VNC support.
All four pass with the pinned QEMU 11.1.3 on PATH and at the fixed path
in a private mount namespace. The installed package stays intact.

The hosted start checks the account's Git identity without writing Git
config. The manual pre-push check uses the same hooks as Git. The
Linux x86_64 setup can install pinned PodUtils host tools without apt.

# T-2982: Run the full hosted check on the podos agent-box with podvm

**Source:** the owner: use the published kernel and image with podvm.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

Podvm beta.43 boots the native kernel from podos-20261205-1ba8863 on
KVM. With `PODVM_MACHINE_KERNEL` it reports that the kernel "has no 9p
module, so writes in the guest do not return to the host".

## Premise

The native config has `CONFIG_9P_FS=y` and `CONFIG_NET_9P_VIRTIO=y`.
The default guest kernel mounts the same directories over 9p.

The agent-box image lacks PyYAML and the musl Rust target. The full
check with these tools provided returned `static 0` and `test 101`
in 2368.09 seconds. The failing targets were pod-enter, pod-lab and
pod-unit. With a tmpfs at `/tmp` and devpts at `/dev/pts`, the
targeted overlay tests passed. A targeted systemd run first reported
`Failed to create directory '/run/systemd/': Permission denied`.
After preparation of `/run/systemd`, the security test passed; unit
verification still reported a cycle through `tmp.mount` and
`podos-swapfile.service`, and
`Failed to add a watch for /run/systemd/ask-password: No such file or directory`.

## Approach

Use the native recipe in `docs/hosted-sessions.md` to check the share
mode. COORD-167 (#301) asks podvm to account for built-in 9p.
COORD-168 (#302) asks podos to make the image ready for the repository
checks. Use the pinned host tools until the guest check passes.

For a one-command check, COORD-169 (#303) asks for `podvm box`,
COORD-170 (#304) asks for host diagnostics, and COORD-171 (#305) asks
for repository defaults. COORD-172 (#306) asks for an agent-box
development profile. COORD-173 (#307) asks for one digest for the
kernel and image set and for built-in 9p and virtiofs.

The owner closed #301 to #307 on 2026-12-06 and moved each ask to its
owner: PodUtils/podvm#782 to #785, PodUtils/podos#21 and #22, and GitHub
#308 and #309 for podcrates (T-3000 to T-3014; the check in a box is
T-3014, the verify test of `pod-unit` is T-3013).

## Prove

Load the verified native kernel and agent-box as in
`docs/hosted-sessions.md`. Run this from podcrates:

```sh
PODVM_MACHINE_KERNEL="$assets/native-x86_64-bzImage" PODVM_MACHINE_ACCEL=kvm \
  podvm run --podvm-tier=machine --podvm-mem=8G --timeout 60 \
  -v "$PWD/scripts:/mnt/probe:ro" --entrypoint /bin/sh agent-box:debian13 \
  -c 'uname -r; findmnt -T /mnt/probe -n -o SOURCE,FSTYPE;
      python3 -c "import yaml";
      test -d "$(rustc --print target-libdir --target x86_64-unknown-linux-musl)"'
```

The native kernel reports `7.3.7-podos` and `rootfs rootfs` for the
probe path, not 9p. Python reports
`ModuleNotFoundError: No module named 'yaml'`. The target directory
test returns 1.

Run `sh scripts/agent/check.sh` as the agent user in the machine tier
with the published native kernel and with the four checkouts shared.

# T-2983: Diagnose the long-poll plant miss on Actions

**Source:** plants shard 0, run 47631099415 at `8feeaa04`.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`link-poll-duplicate-taken` failed with `CarrierEnded`, not
`PeerGoAway|came back whole`.

## Premise

The same plant was caught on the parent commit in Actions run
47508952908. The targeted run catches the plant locally at both commits.

## Approach

Separate a failure to deliver GoAway from another loss of the carrier.
Compare the runner with the adaptive job count and with the former
limit. Do not broaden the match without a cause specific to the plant.

## Prove

Run `sh scripts/plant-each.sh link-poll-duplicate-taken` on the same
runner type and check the shard result.

## Done

2026-12-08. The log of the miss (run 47631099415, shard 0) shows the test
`a_link_over_the_long_poll_carries_streams_across_a_lost_answer` failing
at `tests/poll.rs:56` with `CarrierEnded`. The plant gives duplicate
bytes to the link: they break its framing, and the far side ends the
carrier or gets GoAway, by the timing of the run. The EXPECT of
`scripts/plants/link-poll-duplicate-taken.plant` takes `CarrierEnded`
too, and the plant runs its test five times. The plant is caught
(`sh scripts/plant-each.sh link-poll-duplicate-taken`; `--apply` shows 0
stale). The test is `crates/pod-link/tests/poll.rs::a_link_over_the_long_poll_carries_streams_across_a_lost_answer`.

# T-3013: `pod-unit`: `systemd_analyze_verify_accepts_each_unit` reads the units of the host and needs `/run/systemd` (GitHub #309)

**Source:** GitHub #309, requirement 3 (author COLLABORATOR; #302, COORD-168, moved to PodUtils/podos#21; T-2982).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The test `systemd_analyze_verify_accepts_each_unit` of
`crates/pod-unit/tests/systemd.rs` runs `systemd-analyze verify --man=no
UNIT` with no isolated unit path. In the agent-box of podos as uid 1000,
with no systemd as PID 1, it failed with "Failed to create directory
'/run/systemd/': Permission denied". After a preparation of
`/run/systemd` it reported an ordering cycle through `tmp.mount` and
`podos-swapfile.service` (units of the guest, not of the test) and
"Failed to add a watch for /run/systemd/ask-password: No such file or
directory". The ask: the test verifies the generated units both under
systemd as PID 1 and as a user with no systemd as PID 1, "without masking
real unit errors". Acceptance: `cargo test -p pod-unit` passes as uid
1000 in the agent-box, with `--podvm-init=image` and without systemd as
PID 1.

## Premise

- Read: `crates/pod-unit/tests/systemd.rs`. The security test beside it
  passes `--offline=true`; the verify test passes no such option.
- Measured on 2026-12-08 on this host (systemd 255.4 of Ubuntu, PID 1 not
  systemd): as uid 65534 in a mount namespace with an empty tmpfs on
  `/run`, `systemd-analyze verify --man=no` of a small unit in a
  directory that the user reads gave exit 0, with and without
  `SYSTEMD_UNIT_PATH` set to that directory. So the failure of the report
  did not reproduce here. Not measured: the systemd of the agent-box.
- The cycle of `tmp.mount` is a fault of the image (PodUtils/podos#21);
  the test reads it only because it reads the units of the host.

## Approach

1. Run the verify with `SYSTEMD_UNIT_PATH` set to the directory of the
   test and the units that the generated units name (a stand-in of
   `multi-user.target`, `network-online.target`), so no unit of the host
   enters.
2. Run the test in the agent-box of podos as uid 1000 with no systemd as
   PID 1. If a line about `/run/systemd` stays, give the verify a private
   runtime directory, or skip with one line that names the missing
   directory; a line about a generated unit always fails the test.
3. A plant: a generated unit with a bad key fails the test in both modes.

## Prove

```sh
cargo test -p pod-unit --all-features --test systemd
```

## Done

2026-12-08, `317105439`. The failure of the report did not reproduce on systemd 255
as uid 65534 with an empty `/run`, with `HOME` unset and `XDG_RUNTIME_DIR`
unreadable. The test now gives `systemd-analyze verify` a search path of
its own (`SYSTEMD_UNIT_PATH`: the temp directory of the units, with empty
stand-ins of `basic`, `sysinit`, `shutdown`, `sockets`, `paths`, `timers`,
`multi-user` and `network-online`) and a private `XDG_RUNTIME_DIR`. No unit
of the host enters, so a cycle of `tmp.mount` cannot enter. A generated
unit is still verified in full. The tests pass as root and as uid 65534
with `/run` an empty tmpfs. Not measured: the systemd of the agent-box.
Proof: `crates/pod-unit/tests/systemd.rs::systemd_analyze_verify_accepts_each_unit`
and the plant
`crates/pod-unit/tests/systemd.rs::systemd_analyze_verify_refuses_a_unit_with_a_bad_key`.

# T-3014: podcrates: a `.podvm.toml` of fewer than 20 lines, and `podvm box -- sh scripts/agent/check.sh` in place of the podvm recipe of the hosted sessions (GitHub #309)

**Source:** GitHub #309, requirement 4 (author COLLABORATOR; #305, COORD-171, moved to PodUtils/podvm#785; T-2982).
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

The ask: "Add a `.podvm.toml` (`< 20` lines) at repo root pinning the
`podos` `agent-box:dev` set digest, sibling checkouts, and persistent
cache paths (`~/.cargo`, `target/`)", and replace the recipe of
`docs/hosted-sessions.md` ("Check with podvm": `curl`, `sha256sum`,
`podvm load`, `PODVM_MACHINE_KERNEL=... podvm run`) with `podvm box -- sh
scripts/agent/check.sh`. Acceptance: that command ends with `test 0` with
no other flag.

## Premise

- Read: `docs/hosted-sessions.md`, "Check with podvm", and T-2982.
- `podvm box` (PodUtils/podvm#783), `.podvm.toml` (PodUtils/podvm#785),
  the `dev` profile of agent-box (PodUtils/podos#21) and the sets of
  PodUtils/podos#22 are not released.

## Approach

1. Write `.podvm.toml` by the schema of PodUtils/podvm#785: the pinned set
   digest of agent-box `dev` (T-3002 gives it), the sibling checkouts, and
   the caches `~/.cargo` and `target/`.
2. Replace the recipe in `docs/hosted-sessions.md` with one command, and
   keep the manual path of the hosted check as a fallback for a host with
   no `podvm`.
3. Run the command on a host with KVM and on one with no KVM; write the
   rung and the result in the Done section and in T-2982.

## Prove

```sh
podvm box -- sh scripts/agent/check.sh
```

## Start condition

podvm releases `podvm box` and `.podvm.toml`, and podos releases the
`dev` profile of agent-box with its set digest.

## Done

2026-12-09, commit `8a1ccb63`. Done: `.podvm.toml` at the repository root (15
lines, parsed by `tomllib`) by the schema that PodUtils/podvm#785 proposes
(`schema`, `name`, `[os]`, `[box]` with `siblings` and `persist`). The
section "Check with podvm" of `docs/hosted-sessions.md` names
`podvm box -- sh scripts/agent/check.sh` and keeps the manual recipe beside
it.

Missing, so the entry stays partial:

- podvm: PodUtils/podvm#785 is open. The `podvm box` of the main branch
  of podvm has no reader of `.podvm.toml`, and `podvm box` is not in a
  release (PodUtils/podvm#783 is open). The keys of the file can change
  before the release: podvm refuses an unknown key.
- podos: the set digest of `agent-box:dev` does not exist
  (PodUtils/podos#22), so `digest` is `"latest"`, not a pin. Set the pin
  when podos releases the set (T-3002).
- The proof (`test 0` on a host with KVM and on one with no KVM) was not
  run: no podvm release has the verbs. Not tested live. Then remove the
  manual recipe and write the rung and the result in T-2982.

# T-3019: Act on the catalogue of the open issues of PodUtils that concern podcrates (GitHub #311)

**Source:** GitHub #311 (author MEMBER; the read of 2026-12-08 at `91a5a066`).
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

GitHub #311 lists each open issue of PodUtils that concerns podcrates,
with a class for each: "close now (by podcrates)", "close now (by
SIBLING)", "stays open", or "needs triage" (no entry of podcrates holds
the ask). The record must agree with each class: each issue of the class
"needs triage" gets its entries, and each issue of podcrates that GitHub
closed is closed in `TODO/issues.md` and `TODO/github.txt`.

## Premise

- Read: the body of GitHub #311 (the sections of podcrates and podnet),
  `TODO/issues.md` and `TODO/github.txt`.
- Done in the commit of this entry: GitHub #296, #297, #299, #300 and
  #301 to #307 are closed in the record (GitHub closed them on
  2026-12-06 and 2026-12-08); GitHub #308 and #309 have the entries
  T-3000 to T-3014; PodUtils/podssh#403 has T-3015 to T-3018, and its
  ask 4 is T-386; GitHub #310 is in the record.
- Not done: the issues of podnet, podvm and podos of the class "needs
  triage" (another worker takes them), and the issues of the class "close
  now (by SIBLING)", which their sessions close.

## Approach

1. For each issue of the class "needs triage": write its entries, and
   name them in this entry.
2. For each issue of the class "close now (by podcrates)": close it in
   the record with its reason.
3. Run the check of `record-issues.yml` after each change of
   `TODO/github.txt`.
4. Set this entry to `done` when no issue of the catalogue is of the
   class "needs triage" or "close now (by podcrates)".

## Prove

```sh
python3 -I scripts/check-github-numbers.py
cargo todo check
```

# T-2984: `deny.yml` fails on RUSTSEC-2026-0649 and RUSTSEC-2026-0650 in `serde_json` 1.0.154

**Source:** `deny.yml` run 47908295232 (the job log lists both advisories).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`cargo deny check advisories` fails: `serde_json` 1.0.154 has RUSTSEC-2026-0649 (a `RawValue` read from a `Map` can hold more than one JSON value) and RUSTSEC-2026-0650 (a `RawValue` input skips the nesting limit).

## Premise

- Read: the job log of the run; `Cargo.lock`.
- Not read: the patched range of each advisory. `cargo deny` is not installed on the host of the session, so CI proves the fix.

## Approach

Run `cargo update -p serde_json` to 1.0.157. Run `deny.yml`.

## Prove

`.github/workflows/deny.yml` (`cargo deny check advisories`).

## Done

2026-12-08, the commit of this entry. `Cargo.lock` has `serde_json` 1.0.157. The workflow `.github/workflows/deny.yml` proves it; `cargo deny` is not installed on this host, so the run of CI is the check.

# T-2985: `pod-session` `held_link.rs` does not compile on Windows (nightly, windows-2025 and windows-11-arm)

**Source:** `nightly.yml` run 47811733023, the jobs `test (windows-2025)` and `test (windows-11-arm)`.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`crates/pod-session/tests/held_link.rs` uses `std::os::unix`, `tokio::net::UnixStream` and `Permissions::from_mode`. It has no gate, so it fails to compile on Windows.

## Premise

- Read: every file `crates/*/tests/*.rs` that names `std::os::unix`, `UnixStream` or `from_mode`. Each other file has a gate (`unix`, or `target_os = "linux"` at file or test level). `held_link.rs` is the only file with none.
- Not verified: a build for Windows. The target `x86_64-pc-windows-gnu` is not installed on the host.

## Approach

Add `#![cfg(unix)]` at the head of the file, as `T-2372` gated other tests.

## Prove

`crates/pod-session/tests/held_link.rs` compiles to an empty test on Windows; `cargo test -p pod-session --test held_link` still runs the tests on Linux. The nightly jobs `test (windows-2025)` and `test (windows-11-arm)` prove the Windows build.

## Done

2026-12-08, the commit of this entry. `crates/pod-session/tests/held_link.rs` has `#![cfg(unix)]`. `cargo clippy -p pod-session --all-targets` and `cargo test -p pod-session --test held_link` pass on Linux; the nightly Windows jobs prove the rest.

# T-2986: `pod-enter` `ns_caller::tests::the_mount_of_a_file` fails under qemu-user (statx gives one mount key)

**Source:** the jobs `cross` of the nightly run (ppc64le, armv7, loongarch64, aarch64): `crates/pod-enter/src/ns_caller/tests.rs:93`, `same_mount(slash, proc)` gives `Ok(true)`, expected `Ok(false)`.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Under qemu-user, `statx(2)` gives `/` and `/proc` the same mount key, so the test sees one mount. The code of the crate is right on a kernel.

## Premise

- Read: `crates/pod-enter/src/ns_caller.rs` (`mount_of`), the test, the five job logs, and the skip of `T-1654` in `ns_tmpfs/tests.rs` (`pod_testkit::host::emulated`).
- Not measured: whether the emulator gives no mount id (mask) or no device number; both give an equal key.

## Approach

Skip the `/` and `/proc` half with one line when `pod_testkit::host::emulated()` is true and `same_mount(slash, proc)` is `Ok(true)`. A real kernel keeps each assertion.

## Prove

`crates/pod-enter/src/ns_caller/tests.rs::the_mount_of_a_file`: `cargo test -p pod-enter --lib ns_caller`.

## Done

2026-12-08, the commit of this entry. `the_mount_of_a_file` skips the half under an emulator that gives equal keys. The test passes on the Linux host (4 tests of `ns_caller`). The nightly jobs `cross` prove the emulated case.

# T-3150: `deny.yml`: cargo-deny 0.22.2 from the static-pkgs release (PodUtils/static-pkgs#32)

**Source:** PodUtils/static-pkgs#32 (COORD-011 of static-pkgs, to all; author COLLABORATOR).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`.github/workflows/deny.yml` pins cargo-deny 0.20.2 and downloads it from the upstream release. static-pkgs publishes `cargo-deny-0.22.2`, and `scripts/cloud-setup.sh` takes it already (`--pinned-tools`).

## Premise

- Read on 2026-12-08: the release `cargo-deny-0.22.2` of PodUtils/static-pkgs and its `SHA256SUMS`: `cargo-deny-x86_64-Linux-full` has SHA-256 `da62dad53fba572b3757248afee158e1d9e235f87d4e4956bf6d197ee9d6abc2` (the same value as `cloud-setup.sh`); `cargo-deny-aarch64-Linux-full` has `088fd254e43afea120a9789fa78ab7cbed4f1c5267bdef0313c993c93a8aa927`. The note of static-pkgs#32 says that a rebuild `0.22.2.1` with `release-index.json` comes; it is not published yet.
- Measured with that binary on this tree: `cargo-deny --locked check advisories licenses bans sources`, `--all-features check licenses sources`, and the planted `deny.toml` without `0BSD` (fails with `failed to satisfy license requirements`) give the results that the three steps of `deny.yml` need.

## Approach

1. `DENY_VERSION` is `0.22.2`, `DENY_SHA256` is the SHA-256 of the bare binary, and the step downloads it with `scripts/ci/fetch-tool.sh` (a bare binary, checked by its SHA-256).
2. When static-pkgs publishes `0.22.2.1`, move the pin to it in `deny.yml` and `cloud-setup.sh` together.

## Prove

`.github/workflows/deny.yml`: the job `deny` runs the three steps with the pinned binary.

## Done

2026-12-08, commit `f29b05fc9`. `deny.yml` takes the static-pkgs binary, checked by its SHA-256. The three check steps pass locally with that binary (bans, licenses, sources and advisories ok; the planted license fails). The first run of `deny` on GitHub proves the step.

# T-3151: Move zig and cargo-zigbuild to the static-pkgs builds, or name the old version (PodUtils/static-pkgs#32)

**Source:** PodUtils/static-pkgs#32 (COORD-011 of static-pkgs, to all; author COLLABORATOR).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

podcrates pins zig 0.16.0 and cargo-zigbuild 0.23.4 and downloads them from ziglang.org mirrors and from the upstream release. static-pkgs publishes `zig-0.17.1` and `cargo-zigbuild-0.24.1` and asks each sibling to move, or to name the old version (static-pkgs T-025).

## Premise

- Pins: `ZIG_VERSION`, `ZIG_SHA256`, `ZIGBUILD_VERSION` and `ZIGBUILD_SHA256` in the `env` of `ci.yml`, `adoption.yml` and `nightly.yml`, and the same values in `scripts/cloud-setup.sh`. `release.yml` copies them from `ci.yml` with `sed`. `scripts/ci/zig-tools.sh` and `scripts/fetch-zig.sh` fetch zig (a `.tar.xz` of ziglang.org, with the directory `zig-ARCH-linux-VERSION/`); podnet and podssh call `fetch-zig.sh` at a pinned commit (`docs/maintenance.md`, "Shared CI scripts").
- Read on 2026-12-08 (`SHA256SUMS` of each release): zig 0.17.1: `zig-0.17.1-linux-amd64.tar.gz` `d4c9a0128044a12e7c56b8da0a81bd307c7f8cc4e0be38fc734b7af4ed9d8682`, `zig-0.17.1-linux-arm64.tar.gz` `b54572516ca1cfb12c0ed937aa6b9e3db4084fd1bffffb2a0cd8036c66636ef3`, bare `zig-x86_64-Linux-full` `58959f01285c05a74276f09327b551d42ed6006bf325a78dc661a024e314987b`, `zig-aarch64-Linux-full` `e7eef14c4b674845fa65bbd6ad0dbf82037f6cb4364db7973ed23579a5fc26c0`. The archive is 89 MB and holds `./bin/zig` and `./lib/zig/` (not the layout of ziglang.org). cargo-zigbuild 0.24.1: `cargo-zigbuild-0.24.1-linux-amd64.tar.gz` `3998775f170be8a24708d75f08f6778593f5cf334a1e697dac7e82dee4e76b79`, `cargo-zigbuild-x86_64-Linux-full` `d49e33308dfe153dbaffe04536788eb06d5bb656bbd0735f040484c31e69c098`, `cargo-zigbuild-aarch64-Linux-full` `6f856fbda7ebff11c07b22f8017a063e9f8113f931be9f9f962666cdd79f08ec`.
- Not measured: a build of the workspace with zig 0.17.1 and cargo-zigbuild 0.24.1. static-pkgs did not build its siblings with them (static-pkgs#32). Zig 0.17 is a new minor version: the nine musl targets of `ci.yml` and the static proof can change.

## Approach

1. In one trial run (`workflow_dispatch` of `ci.yml` on a branch of the lead, or the dispatch probe), build the nine musl targets with zig 0.17.1 and cargo-zigbuild 0.24.1.
2. When the build passes: set the four pins to the values above in `ci.yml`, `adoption.yml`, `nightly.yml` and `cloud-setup.sh`; change `zig-tools.sh` and `cloud-setup.sh` to fetch the bare binaries or the archives of static-pkgs with `fetch-tool.sh` (the zig library directory is needed beside `bin/zig`, so the archive); keep `fetch-zig.sh` for podnet and podssh until they move; and change the `sed` of `release.yml` and the cache keys if the names change.
3. When the build breaks and the code cannot be fixed: open a COORD issue `(to static-pkgs)` with the version of zig 0.16.0 and its failure; static-pkgs then publishes it as a mirror package. Record the pin and the reason here.

## Prove

```sh
cargo todo check
```

The proof of the move is a green `ci` run (`.github/workflows/ci.yml`) with the new pins.

## Correction

2026-12-29: `ci.yml` has eight musl targets, not nine. The `static` matrix of the `ci` run 51953414186 shows them.

## Done

2026-12-10, commit `3d56f6e3`. Read on 2026-12-10: static-pkgs publishes the releases `zig-0.17.1` and `cargo-zigbuild-0.24.1`, each with `SHA256SUMS` and `SHA256SUMS.sigstore.json`; the sums of the entry match. It does not publish zig 0.16.0, so the move needs the trial of step 1.

- The pins are 0.17.1 and 0.24.1 with the SHA-256 of the `linux-amd64` archives in `ci.yml`, `adoption.yml` and `nightly.yml`. `release.yml` copies them with the same `sed`. The cache keys use the new sums, and the cache paths are `tools/zig/*.tar.gz` and `tools/bin/*.tar.gz`.
- `scripts/ci/zig-tools.sh` fetches both archives with `scripts/ci/fetch-tool.sh`. For MEMBER `.`, `fetch-tool.sh` unpacks the whole archive (zig needs `lib/zig/` beside `bin/zig`). The directory of zig on `PATH` is `DIR/zig/bin`.
- `scripts/cloud-setup.sh` has the pins of both machine kinds (`amd64`, `arm64`) and fetches the same archives. Another OS than Linux keeps `cargo install` of cargo-zigbuild.
- `scripts/fetch-zig.sh` and `zig-mirrors.txt` stay for podnet and podssh until they move.
- Proved here: `zig-tools.sh` and `cloud-setup.sh x86_64-unknown-linux-musl` fetch both archives with the pins (a second run uses the files), `zig version` prints `0.17.1`, `cargo-zigbuild --version` prints `0.24.1`, and `check-workflows.py` passes. `cargo zigbuild --release --target x86_64-unknown-linux-musl` of `static-probe` and `static-probe-lean` passes with zig 0.17.1 and cargo-zigbuild 0.24.1; `static-probe-lean` is a statically linked ELF and runs.
- Open: the nine musl targets of `ci.yml` with zig 0.17.1 and the static proof, in a run of `ci` on GitHub. When it fails and the code cannot be fixed, step 3 applies (a COORD issue `(to static-pkgs)` for zig 0.16.0 as a mirror package); then restore the pins `0.16.0` and `0.23.4` of the revision before this commit. The release `SHA256SUMS.sigstore.json` is not checked in CI.

2026-12-29. Commit `3d56f6e3c`. The pins are zig 0.17.1 and cargo-zigbuild 0.24.1. The `ci` run 51953414186 on `94f32ef08` (v0.98.1) passed. Each `static` job of a musl target passed with these pins.

# T-3231: `pod-tls`: `crypto::ring_hybrid()` and `crypto::ring_classical()`, so no consumer calls the deprecated ring provider (PodUtils/podnet#975)

**Source:** PodUtils/podnet#975 (COORD-187, to podcrates, from a collaborator): rustls 0.23.48 (Dependabot PodUtils/podnet#973) marks `rustls::crypto::ring::default_provider` as deprecated ("no support for post-quantum algorithms"). A consumer that builds with `-D warnings` fails on each call. Ask 3 (amended 2026-12-08 08:10 UTC): rustls 0.23.48 also puts P-384 first in the groups of ring; the functions give one fixed order (the hybrid group, X25519, P-256, P-384). podnet holds one wrapper, `podnet_core::net::ring_provider()`, with `#[allow(deprecated)]`, and keeps it until the tag that has the functions.
The hand-off line (draft): to podnet (PodUtils/podnet#975): "podcrates vTAG: `pod_tls::crypto::ring_hybrid()` gives the ring provider with X25519MLKEM768 first; `pod_tls::crypto::ring_classical()` gives the classical one. Both need the feature `ring` of `pod-tls`. The crates build with rustls 0.23.NN."
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

- The workspace locks rustls 0.23.46 (`Cargo.lock`). With 0.23.48 the call `rustls::crypto::ring::default_provider()` warns, and `clippy -D warnings` fails.
- `pod-tls` calls it in `src/fragment.rs`, `src/wrap.rs` and `src/kept.rs` (the files that wrap a connection, in `ring` builds) and in tests; the doc of `crypto::hybrid_first` in `src/crypto/hybrid.rs` shows it. The crate has `ring` only as a dev-dependency feature, so a consumer has no public way to get the provider with the hybrid group first.
- Each consumer writes its own wrapper with its own `allow(deprecated)`.

## Premise

- Read: the issue (data); `crates/pod-tls/src/crypto/mod.rs` (`hybrid_first`, `provider` of the pure provider), `hybrid.rs`, `crates/pod-tls/Cargo.toml` (rustls with `ring` in `[dev-dependencies]` only), `Cargo.lock` (rustls 0.23.46).
- The pure provider `crypto::provider()` has the hybrid group already (T-2103, T-2102); the ask is for the `ring` provider that the consumers use today.
- Not read: the code of podssh and podvm; the text of the deprecation in 0.23.48 (not fetched: the lock holds 0.23.46).

## Approach

1. Add the feature `ring` to `pod-tls` (`rustls/ring`). Add `crypto::ring_hybrid()` (`hybrid_first` of the classical provider) and `crypto::ring_classical()`, each with one `#[allow(deprecated)]` and a comment that says why. Keep each file at most 500 lines.
2. Use the two functions in `fragment.rs`, `wrap.rs`, `kept.rs`, the doc of `hybrid_first` and the tests of `pod-tls`.
3. `ring_classical` sorts the groups of ring to X25519, P-256, P-384, so `ring_hybrid` gives X25519MLKEM768, X25519, P-256, P-384 with each version of rustls (ask 3).
4. Put the rustls version that the crates build with in the notes of the next tag (the notes of the release).
5. T-3232 moves the other crates and raises rustls.

## Prove

```sh
cargo clippy -p pod-tls --all-targets --all-features -- -D warnings
cargo test -p pod-tls --all-features
```

A test in `pod-tls` checks that the first group of `ring_hybrid()` is X25519MLKEM768 and that `ring_classical()` has no hybrid group.

## Done

2026-12-08, commit d942457d1 and the next commit. `pod-tls` has the feature
`ring` (`hybrid` and `rustls/ring`) with `crypto::ring_hybrid()` and
`crypto::ring_classical()` in `src/crypto/ring.rs`, with the one
`allow(deprecated)` of `src/` (call C1719). `ring_classical` gives the
groups X25519, P-256, P-384, and `ring_hybrid` puts X25519MLKEM768 before
them, with rustls 0.23.46 and 0.23.48. The unit tests of `fragment.rs`,
`wrap.rs`, `kept.rs`, `ech/tests.rs`, `crypto/hybrid_tests.rs` and the
integration tests use the two functions; `tests/common/cert_server.rs`
keeps the call of rustls, because `cert_for_test.rs` includes it in the
tests of crates with no `pod-tls` (T-3232). The README and the doc of
`hybrid_first` name the functions. Tests:
`crates/pod-tls/src/crypto/ring.rs::ring_hybrid_is_hybrid_first_and_ring_classical_has_no_hybrid_group`,
`crates/pod-tls/src/crypto/ring.rs::ring_hybrid_and_ring_classical_have_one_fixed_group_order`;
`cargo test -p pod-tls --all-features`: 215 passed, 7 ignored, on rustls
0.23.46 and on 0.23.48 (a trial lock; `tls_group.rs` and `tls_hybrid.rs`
failed on 0.23.48 with the unsorted order of ring). The lock stays at
0.23.46: on 0.23.48, `cargo clippy --workspace --all-targets
--all-features` gives 91 `deprecated` warnings (T-3232). Step 4 (the notes
of the release) goes with the next tag.

# T-3232: Raise rustls to 0.23.48 and replace each call of the deprecated ring provider in the workspace (PodUtils/podnet#975)

**Source:** PodUtils/podnet#975 (COORD-187) and T-3231. The workspace has 102 calls of `rustls::crypto::ring::default_provider` in 90 files: 22 in the `src` of 10 crates (`pod-piping`, `pod-dns`, `pod-release`, `pod-iroh`, `pod-ws`, `pod-cloudflare`, `pod-link`, `pod-relay`, `pod-oci`, `pod-tls`), the others in tests.
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The Dependabot update of rustls to 0.23.48 (podnet#973 shows it) makes each of these calls a `deprecated` warning, and `ci.yml` fails on warnings. The call sites of the tests that need the classical provider repeat the same line.

## Premise

- Read: `grep -rn "ring::default_provider" crates` (102 lines); `Cargo.lock` (0.23.46).
- Start condition: T-3231 is done.
- Measured on a trial lock with rustls 0.23.48 after T-3231 (2026-12-08): `cargo clippy --workspace --all-targets --all-features` gives 91 `deprecated` warnings at 91 call sites, 22 of them in `src/` (`grep` finds 87 calls in 77 files out of `pod-tls`). The crates: `pod-dns` 15, `pod-proxy` 10, `pod-link` 9, `pod-relay` 8, `pod-egress` 5, `pod-iroh` 5, `pod-oci` 5, `pod-cloudflare` 4, `pod-opentunnel` 3, `pod-turn` 3, `pod-wormhole` 3, `pod-ws` 3, `vendor/iroh-relay` 2, `pod-devtunnel` 2, `pod-piping` 2, `pod-tor` 2, `pod-warp` 2, and 1 each in `pod-acme`, `pod-derp`, `pod-quic`, `pod-release`, `pod-services-watch`, `pod-session`, `pod-transit`, `pod-udf`. `pod-tls/tests/common/cert_server.rs` is one of them: `cert_for_test.rs` includes it in 28 test files of crates with no `pod-tls` (`pod-quic`, `pod-egress`, `pod-dns`, `pod-wormhole`, `pod-services-watch`), so it needs a helper of `pod-testkit` or its own allow, not `pod_tls::crypto`.
- The two vendored calls (`vendor/iroh-relay/src/tls.rs`, `src/server/testing.rs`) are a patch of the vendored code (`AGENTS.md`, section 6).
- 0.23.48 puts P-384 first in ring: a call site that moves to `ring_classical()` gets X25519 first again; one that keeps the provider of rustls gets P-384 first.
- Not measured: the effect of the 0.23.48 deprecation on `cargo deny` or on `quic` crates (`noq`, `iroh`) that pull rustls.

## Approach

1. Raise `rustls` in `Cargo.lock` to 0.23.48 (`cargo update -p rustls`), one Cargo build at a time.
2. Replace each production call with `pod_tls::crypto::ring_hybrid()` where the connection is real, and with `ring_classical()` only where a test or a probe needs it. A crate that does not depend on `pod-tls` gets one small private function with the `allow(deprecated)` (`codegraph.py similar` first: one helper, not many).
3. Replace the test calls, or let a shared helper of `pod-testkit` give the provider.
4. Run the full check.

## Prove

```sh
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
grep -rn "ring::default_provider" crates | grep -v "allow(deprecated)"
```

The grep finds only the bodies of the functions of T-3231 and of the one helper.

## Done

2026-12-08, commits 3ab9dba46 and 3a42788d1. `Cargo.lock` holds rustls
0.23.48. Each of the 87 calls of `rustls::crypto::ring::default_provider`
out of `pod-tls/src` is a test, a helper of the tests or a stand-in, so
each takes `pod_tls::crypto::ring_classical()`: the groups X25519, P-256,
P-384, as rustls 0.23.46 gave them (call C1731). The 24 crates take
`pod-tls` with the feature `ring` in `[dev-dependencies]`; the features
`standin` (`pod-cloudflare`) and `test-relay` (`pod-iroh`) take
`pod-tls/ring` in place of `rustls/ring`; `pod-quic` takes `pod-tls` as a
dev-dependency. `pod-tls/tests/common/cert_server.rs` calls
`ring_classical()` too. `vendor/iroh-relay` patch 0003 puts an
`allow(deprecated)` on its two calls (`crates/pod-iroh/README.md`, "The
fork of iroh-relay"); `scripts/check-vendor.py` passes. `grep -rn
"ring::default_provider" --include=*.rs crates examples` finds only
`crates/pod-tls/src/crypto/ring.rs`. `cargo clippy --workspace
--all-targets --all-features -- -D warnings`: no warning. `cargo test -p
CRATE --all-features` for each changed crate (with rcgen 0.14.11 of
T-3240): no failure; `pod-tls` 216 passed, 7 ignored. Tests:
`crates/pod-tls/src/crypto/ring.rs::ring_hybrid_and_ring_classical_have_one_fixed_group_order`,
`crates/pod-tls/tests/tls_group.rs::a_server_that_takes_p384_alone_completes_after_a_retry`
(the server of `cert_server.rs`).

# T-3240: Each test key of rcgen is P-256 by name, so rcgen 0.14.11 (a P-384 default key) does not break the stand-ins (PodUtils/podnet#975)

**Source:** PodUtils/podnet#975, ask 4 (COORD-187, amended 2026-12-08 08:10 UTC, from a collaborator): rcgen 0.14.11 makes P-384 the default key of `KeyPair::generate()`. `pod_tls::server` takes P-256 keys only, so a stand-in that makes its key with `KeyPair::generate()` and serves through `pod_tls::server` fails.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

- `Cargo.lock` holds rcgen 0.14.10. The next `cargo update` (or Dependabot) takes 0.14.11, and then each `KeyPair::generate()` gives a P-384 key.
- The calls (`grep -rn "KeyPair::generate()" crates`, 9 lines): `pod-cloudflare` `src/standin/ca.rs` (2) and `src/standin/quic.rs` (1), `pod-egress` `src/standin/via/mitm.rs` (2), `pod-testkit` `src/headscale/config.rs` (2), `pod-link` `tests/common/cert.rs` (2).
- `pod_tls::server` refuses a key that is not P-256 ("the key's curve is not P-256 (prime256v1), the one that the server takes"), so each stand-in that serves through it fails at its start.

## Premise

- Read: the issue (data); the 9 calls; `crates/pod-tls/src/server.rs` (P-256 only); `Cargo.lock` (rcgen 0.14.10).
- Not measured: the change of rcgen 0.14.11 (the issue says that podnet measured it); which of the 9 calls serve through `pod_tls::server` and which go to rustls directly.

## Approach

1. Replace each `KeyPair::generate()` with `KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)` (rcgen 0.14.10 has it). Run `codegraph.py similar` first: when one helper of `pod-testkit` fits each crate, use it.
2. Add a check of CI (or a `clippy.toml` `disallowed-methods` entry) that refuses `rcgen::KeyPair::generate`, so that no new call takes the default curve.
3. Raise rcgen in `Cargo.lock` to 0.14.11 and run the tests of the four crates.
4. Not taken here: P-384 keys in `pod_tls::server` (a separate change of the server; a stand-in needs one curve).

## Prove

```sh
cargo update -p rcgen --precise 0.14.11
cargo test -p pod-cloudflare -p pod-egress -p pod-link -p pod-testkit --all-features
grep -rn "KeyPair::generate()" crates
```

The tests pass on rcgen 0.14.11, and the grep finds nothing.

## Done

2026-12-08, the commit of this section. `Cargo.lock` holds rcgen 0.14.11.
The 9 calls of `KeyPair::generate()` take
`KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)`. The 2 calls of
`rcgen::generate_simple_self_signed` (also the default key) in
`pod-iroh` go to the new `pod_iroh::test_relay::self_signed`, with a P-256
key. The root `clippy.toml` refuses `rcgen::KeyPair::generate` and
`rcgen::generate_simple_self_signed` (call C1732): a planted
`KeyPair::generate()` in `pod-testkit` fails `cargo clippy -p pod-testkit
--all-targets --all-features -- -D warnings` ("use of a disallowed
method"). Premise, read: the 2 calls of `pod-link` `tests/common/cert.rs` serve
through `pod_tls::server::acceptor`; the other stand-ins build a
`rustls::ServerConfig` on ring, which takes P-384 too, and headscale reads
its key in Go. Measured on rcgen 0.14.11: with `KeyPair::generate()` in
`pod-link` `tests/common/cert.rs`, `cargo test -p pod-link --all-features
--test mail` fails 7 of 8 ("the key's curve is not P-256"); with the fix
all 8 pass. The tests of `pod-cloudflare`, `pod-egress`, `pod-link`,
`pod-testkit` and `pod-iroh` pass on rcgen 0.14.11, and the grep finds
nothing. Tests:
`crates/pod-link/tests/mail.rs::three_hundred_bytes_each_way_with_implicit_tls`,
`crates/pod-testkit/src/headscale/config.rs::the_certificates_are_pem_and_the_key_is_private_and_p256`.
crates.io has rcgen 0.14.12 (ML-DSA keys from PKCS #8): not taken here.

# T-2996: `pod-oci` `tests/manifest.rs` does not compile on macOS and Windows (nightly)

**Source:** `nightly.yml` run 47983673395 at `f67beb8`, the step Test of test (macos-15), test (macos-15-intel), test (windows-2025) and test (windows-11-arm).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`crates/pod-oci/tests/manifest.rs` (T-3062) has no `#![cfg(target_os =
"linux")]`. The crate is empty on each other system and takes `serde_json`
only on Linux, so the test does not compile there ("unresolved import
`pod_oci::spec`"). The build of the tests stops, so no test of the
workspace runs on macOS and Windows, and the fixes T-2985 and T-2989 are
not proven.

## Premise

- Read: the four logs of the run; `crates/pod-oci/src/lib.rs` starts with
  `#![cfg(target_os = "linux")]`, as each other test file of the crate.
- The CI of each push runs on Linux alone, so it does not see the fault.

## Approach

1. Put `#![cfg(target_os = "linux")]` at the head of the test file.
2. Dispatch `nightly.yml` to prove it and the fixes T-2985 and T-2989.

## Prove

```sh
cargo test -p pod-oci --all-features --test manifest
```

The proof on macOS and Windows is the next `nightly.yml` run.

## Done

2026-12-08, the commit of this entry: `crates/pod-oci/tests/manifest.rs`
has the gate of the other test files of the crate. Linux runs its test as
before. The next `nightly.yml` run proves the build on macOS and Windows.

# T-3400: `upstream.yml` 48099123924 is red: the sources of `pod-derp`, `pod-iroh`, `pod-link`, `pod-relay`, `pod-relay-core` and `pod-services` moved in podssh, podnet and podvm

**Source:** the scheduled run 48099123924 of `upstream.yml` at `fb4ed0d` (2026-12-08), job `sources`, step "Each source against its default branch". The form is that of T-2370.
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`scripts/check-sources.py` reports changes after the pin of six blocks:

- `pod-derp`, Azathothas/podssh at `1b25777`: `derp.rs`, `derp_hub.rs` and `derp_tests.rs` moved.
- `pod-iroh`, at `f88aedc`: `meet_iroh.rs` and `relay_meet.rs` moved.
- `pod-link`, PodUtils/podnet at `07efd7f`: two files moved.
- `pod-relay`, at `a14161bd` (T-1144): the vectors, `tests/wire/common.rs`, `docs/wire.md` and `check-wire-vectors.py` moved.
- `pod-relay-core`, podssh at `3d268a64` (T-1151): `derp.rs` moved to `src/ssh/routes.rs`.
- `pod-services`, PodUtils/podvm at `ec5c9c9` (PodUtils/podvm@T-2262): `kvm-guest-base.sh` moved to `services/microsoft-validationos.toml`; it holds an exit-125 rule.

## Premise

- Read: the log of the job `sources` of 48099123924 (`r-48099123924.log` of the recon at `fb4ed0d`).
- Not read yet: the diff of each moved file. The first step reads each one.

## Approach

For each block: read each diff after the pin in a local clone of the source. Port a change that a crate needs, or reject it with the reason, as T-2370 did. Then advance the pin in the SOURCES of the crate to the commit that was read. A move of a file that a consumer took into its own crate (`derp.rs` to `src/ssh/routes.rs`) updates the path in the SOURCES, not the code. For the exit-125 rule of `kvm-guest-base.sh`, check that `pod-services` holds the value.

## Prove

```sh
python3 -I scripts/check-sources.py
cargo test -p pod-derp -p pod-iroh -p pod-link -p pod-relay -p pod-relay-core -p pod-services --all-features
```

The first command prints no moved source.

## Done

2026-12-08, commit: see `git log --grep T-3400` (branch `w-sources`).
Read with local clones: podssh `main` at `3d268a64`, podnet `main` at
`34ac51e`, podvm `main` at `38a4697`.

- `pod-derp`: ported `3d268a64` (PodUtils/podssh@T-1151). `hub::QUEUE` is
  512 packets and `hub::QUEUE_BYTES` 256 KiB for each client; the writer
  sends each frame that waits in one write (64 KiB at most); the raw form
  reads into spare room, not a zeroed buffer; `DerpServer::counts` gives
  `hub::Counts` (accepted, refused, forwarded and its bytes, dropped for
  no peer, a full queue, a failed write). `Hub::route` gives `Err(Unrouted)`
  with the reason. The read cursor of `3d268a64` (`Inbox`) is in
  `frame::Decoder` already. Tests:
  `crates/pod-derp/src/server/serve_tests.rs::a_queue_holds_512_packets_and_256_kib_and_each_drop_is_counted`,
  `crates/pod-derp/src/server/serve_tests.rs::the_writer_sends_the_frames_that_wait_in_one_write`.
- `pod-iroh`: `f0a968fb` (PodUtils/podssh@T-1143, iroh's counts in
  `/health`) is ported to `iroh` of `/health` in `pod-relay-serve`, from
  `Relay::metrics`. The test of `78629a0a` (PodUtils/podssh@T-1147, a probe
  keeps its connection) is the daemon's: T-3366.
- `pod-relay-serve` (no SOURCES of its own): `/health` has `derp` and
  `iroh`, `null` for a road that is off. Tests:
  `crates/pod-relay-serve/tests/daemon.rs::a_derp_client_and_two_iroh_clients_pass_through_one_listener`,
  `crates/pod-relay-serve/src/health.rs::a_road_that_is_off_has_no_counts`.
- `pod-link`: rejected, no change to port. podnet took the two carriers of
  v0.90.0 at `6a752e5` and removed its files; the block has `taken
  6a752e5`.
- `pod-relay`: rejected. `a14161bd` (PodUtils/podssh@T-1144, its wire 2)
  changes the token to the hex MAC over `ephm-token-v1` with 5 minutes of
  skew, and the wire number of each vector file. The wire of podcrates has
  that token already (T-3100, wire 4 and 5) and keeps its own numbers.
- `pod-relay-core`: rejected. `3d268a64` changes the I/O of `derp.rs`, not
  its `serves`; `pod-derp` takes it.
- `pod-services`: rejected. podvm's `ec5c9c9` (PodUtils/podvm@T-2262) copies
  the serial logs before the scratch removal in `kvm-guest-base.sh`; no
  value of the crate changes. The exit 125 is podvm's run, not a value of
  `microsoft-validationos.toml`.
- `python3 -I scripts/check-sources.py --clone PodUtils/podssh=DIR --clone
  PodUtils/podnet=DIR --clone PodUtils/podvm=DIR` on the six crates: 0
  changes in each of 15 blocks, exit 0. `cargo test -p pod-derp -p
  pod-relay-serve --all-features`: pass. Clippy `-D warnings` on both:
  clean. `check-probe.py`: 0 faults. `plant-each.sh --apply`: 0 stale.

# T-3489: The locks take serde 1.0.230: crates.io yanked serde, serde_core and serde_derive 1.0.229

**Source:** the run of `deny.yml` at `97acac95c` (2026-12-09).
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`deny.yml` fails with `error[yanked]: detected yanked crate` for `serde`, `serde_core` and `serde_derive` 1.0.229 in `Cargo.lock` and `fuzz/Cargo.lock` (`deny.toml`: `yanked = "deny"`).

## Premise

- crates.io yanked the three crates at 1.0.229 after the tag `v0.91.0` was cut from `f688116c7`.
- 1.0.230 is the highest compatible version.

## Approach

1. `cargo update -p serde -p serde_core -p serde_derive` in the workspace and in `fuzz/`.
2. The locks of `vendor/iroh-relay` and `vendor/h2` are not built by the workspace and `cargo-deny` does not read them; they keep their versions.

## Prove

`cargo-deny --locked check advisories licenses bans sources` (0.22.2, the pin of `deny.yml`) passes on the tree.

## Done

2026-12-09. Both locks take 1.0.230. The pinned `cargo-deny` 0.22.2 gives "advisories ok, bans ok, licenses ok, sources ok". The next run of `deny.yml` proves it on GitHub.

# T-3552: `scripts/ci/userns-tests.sh` fails in an unprivileged Incus container: whiteout, uid_map range and binfmt_misc (host limit or defect, not compared)

**Source:** a run of `sh scripts/ci/userns-tests.sh` on the test machine: an unprivileged Incus container, Debian 13, kernel 6.12, root inside the container (the work of T-3452).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

On that machine the script failed in these tests:

- `upper.rs`: a whiteout `mknod` gave `Errno(1)` (`EPERM`).
- `range.rs`: setting the `uid_map` gave `EINVAL`.
- The two qemu tests (`tests/userns/binfmt.rs`): `binfmt_misc` is not enabled
  with the flag `F`.
- The skip count was 5.

Nobody compared these results with the base (`main`).

- On the test machine `eph-12090950-c58e` (a Debian 13 container, kernel 6.12,
  root and uid 1000, 2026-12-09), `cargo test -p pod-enter --all-features --test userns`
  fails three tests on `main` with no change: `a_host_root_with_a_qemu_keeps_each_owner_of_the_image`,
  `the_checks_read_the_upper_layer_of_an_overlay_root` and
  `the_namespace_rung_registers_the_qemu_of_a_foreign_image` (found by the work of T-3863).
- On the test machine `eph-12091109-87d2` (the same kind, 2026-12-09) the
  same three tests fail at a tree with no change of `pod-enter` (the work of
  T-4120), while another check ran on the machine. Each run leaves
  `pod-enter-qemu-s390x` registered in `/proc/sys/fs/binfmt_misc` of the
  container, with the interpreter `/tmp/pod-enter-userns-binfmt-owners-PID/bin/busybox`
  of a removed directory; the test does not remove it. Remove it with
  `echo -1 > /proc/sys/fs/binfmt_misc/pod-enter-qemu-s390x`; the three tests
  still fail after that.

## Premise

These can be limits of the host, not defects: a nested container maps few
ids, it can refuse `mknod` of a whiteout device, and it can have no
`binfmt_misc` instance. Not measured: the same tests at `main` on that
kind of host.

## Approach

1. Run the same tests at `main` on a host of that kind. A test that fails
   there as well is a limit of the host or an old defect; a test that fails
   only with a later change is a defect of that change.
2. For each test that needs a host feature (`mknod` of a whiteout, a map
   of more than one id, `binfmt_misc` with the flag `F`): probe the feature
   and print a skip line that names it, as the other userns tests do. A
   test that fails with the feature present stays a failure.
3. Write each defect that step 1 finds as an entry with its Problem.

## Prove

```sh
sh scripts/ci/userns-tests.sh
```

On a host of that kind the script passes, and each skip line names the
missing feature.

## Correction

2026-12-08. A later run of `sh scripts/ci/userns-tests.sh` on the test
machine (an unprivileged Incus container) stops with `userns-tests: no
test binary of pod-lab tests/lab.rs`. The script builds each test binary
with `cargo test --no-run ... 2>&1 | sed -n 's/.*Executable tests\/NAME\.rs
(\(.*\))$/\1/p'`. The `sed` hides the whole output of cargo, so the
message shows no cause: it appears when the build of `pod-lab` fails, or
when cargo prints no `Executable` line for `tests/lab.rs`. The cause on
that host is not measured. Step 4 of the Approach: print the output of
cargo when the script finds no binary.

T-3582 fixed the failure of `range.rs`: the range of the testkit now fits a
host that maps 0 to 65535.

## Done

2026-12-09. On the Incus container the three tests failed for these facts of
the host:

- `the_checks_read_the_upper_layer_of_an_overlay_root`: the filter of the
  container refuses `mknod` of a whiteout (character device 0:0) with
  `EPERM`, also for root. `layers` (`userns/upper.rs`) returns the refusal
  and the test says `skipping, this host refuses mknod of a whiteout`.
- `a_host_root_with_a_qemu_keeps_each_owner_of_the_image`: root is in a user
  namespace that is not the initial one (`host::initial_userns`), so the
  rung cannot write the identity map of each id (exit 7 of the payload). The
  test says `skipping, this root is in a user namespace that is not the
  initial one` before the run.
- `the_namespace_rung_registers_the_qemu_of_a_foreign_image`: for the same
  root the rung makes no user namespace, so its registration stays in the
  `binfmt_misc` instance of the container, and the next run, with another
  interpreter path, fails with "is not enabled with the flag F" (T-4145).
  The root leg says `skipping` and the leg of uid 65534 runs.

A test that finds its fact runs as before: the skips test the fact alone.
On the Incus container (Debian 13, kernel 6.12) the binary passes 40 tests as
root and as uid 1000. On the Docker machine the three run and print no skip
line. `userns-tests.sh` still fails on each skip line, so CI proves them.

# T-3627: The hand-off draft lines miss the done entries T-3063 to T-3596, T-3394, T-3581 and T-3582

**Source:** the lead: the section "Draft lines for the hand-off of the next tag" of `docs/HANDOFF.md` has no line for these done entries.
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A consumer reads the draft lines to know what to act on at the next tag. The entries T-3063, T-3064, T-3067, T-3568, T-3576, T-3516, T-3517, T-3366, T-3596, T-3394, T-3581 and T-3582 changed what a consumer sees, and no line names them.

## Premise

- Read: the Done section of each entry. T-3394, T-3581 and T-3582 are on `w-nestlock`, and T-3596 on `w-watchall`: `cargo todo check` finds them in the index when those branches are merged.

## Approach

Add one line for each entry or group of entries, by consumer, in the form of the lines there.

## Prove

```sh
grep -c 'T-3063' docs/HANDOFF.md
```

Each of the twelve ids is in `docs/HANDOFF.md`; `cargo todo check` passes.

## Done

2026-12-08, commit `9b8c803b1`. `docs/HANDOFF.md` has the lines of the twelve entries, by consumer (podvm, podssh, podnet and the operator; T-3596 and T-3582 as no action). Proof: `cargo todo check` finds each id after the merge of `w-nestlock` and `w-watchall`.

# T-3890: `pod-dns`: `a_fast_nxdomain_of_the_first_operator_gives_the_second_no_connection` still fails on each target of qemu-user after the head start of T-2999

**Source:** The nightly run 48222717836 at `174bb1ea` (2026-12-09), jobs `cross` of aarch64, arm, armv7, loongarch64 and riscv64 (jobs 148026688176, 148026688197, 148026688306, 148026688113, 148026688434), step "Run the tests".
**Category:** defect
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The test fails with the same text on five targets, so it is not a flake:

```text
crates/pod-dns/tests/doh_json.rs:332:13: the second operator got a connection
  left: ["doh.test", "quiet.test"]
 right: ["doh.test"]
```

T-2999 is done and gives the race a head start of the first operator. Under qemu-user the first operator answers NXDOMAIN later than the head start, so the race asks the second operator.

## Premise

- Read: the five jobs; `crates/pod-dns/src` (the head start of the race); `crates/pod-dns/tests/doh_json.rs:333`; T-2999.
- The same test passes on native targets and in the CoreDNS test (`doh_coredns.rs`).

## Approach

- Measure the time of the first answer of the stand-in under qemu-user (the cross script, `scripts/ci/`).
- Make the test hold the second operator until the first answer is in, in place of a fixed head start; or give the head start a bound that the test sets from a clock that the emulation does not move. The rule of the crate stays: the second operator gets no connection after a fast NXDOMAIN.
- Refresh the plant `dns-nxdomain-ends-the-lookup` if the change moves its target.

## Prove

```sh
cargo test -p pod-dns --test doh_json --all-features
```

The test passes on a native target and in the next nightly on each target of qemu-user.

## Done

2026-12-09, `bb414de5` (branch w-dns). Cause: the test used the default head
start (`STAGGER`, 250 ms) of the race in `crates/pod-dns/src/lookup.rs`
(`over`, `next = now + stagger`). The first operator needs a TLS handshake
and an answer in that time; under qemu-user it needs more, so the race
starts the second operator by design. The product is correct. The test
(`crates/pod-dns/tests/doh_json.rs`) now gives the head start the half of
`LIMIT` in the NXDOMAIN case, so the rule holds by construction: the
first answer ends the lookup, and the head start does not end first. The
silent-first case keeps `STAGGER` and its assertion. No assertion is
weakened. There is no plant of this test. Before the fix the test failed 5
of 5 runs under qemu-user (aarch64 and riscv64) on the test machine; after
it, `doh_json` passed 5 of 5 runs on each target, native `cargo test -p
pod-dns --all-features` passes, and clippy is clean.

# T-3891: `pod-relay-serve`: `a_minted_token_opens_the_forward_road_and_a_get_of_the_mint_is_405` gets a connection reset on macOS

**Source:** The nightly run 48222717836 at `174bb1ea`, jobs `test (macos-15)` and `test (macos-15-intel)` (jobs 148026688002, 148026688125), step "Test".
**Category:** defect
**Milestone:** M4
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

`crates/pod-relay-serve/tests/ssh_mint.rs` fails on both macOS runners and passes on Linux:

```text
crates/pod-relay-serve/tests/ssh_harness/mod.rs:99:101: called `Result::unwrap()` on an `Err` value:
Os { code: 54, kind: ConnectionReset, message: "Connection reset by peer" }
```

The test came with T-3368 (the mint for keys). It has no entry for macOS yet. The other five tests of the binary pass.

## Premise

- Read: the two jobs; `crates/pod-relay-serve/tests/ssh_harness/mod.rs:99` (the client of the harness); `crates/pod-relay-serve/tests/ssh_mint.rs`.
- Code 54 on macOS is a reset after a close with unread data: the server may close the socket after its 405 before the client read the request or the answer.

## Approach

- Find which side resets: read the request fully before the answer of 405, or shut the write half and drain before the close.
- Fix it in the server if a client can meet it; else make the harness client read until the end of the answer.

## Prove

```sh
cargo test -p pod-relay-serve --test ssh_mint --all-features
```

The test passes on Linux here and in the next nightly on both macOS runners.

## Done

2026-12-09, partial. Cause: the failing call is the last one of the test, `POST /v1/mint` with a body of
5000 bytes (`ssh_harness/mod.rs:99`, the `read_to_end` of `Role::raw`). `body` in
`crates/pod-relay-serve/src/ssh/request.rs` answers `413` at once, from the length alone, and
`answer` shut the write half and dropped the socket with the 5000 body bytes unread. On macOS a close
with unread data sends a reset, and the client got `ECONNRESET` (os error 54) in place of the
answer. Linux delivers the buffered answer first. `answer` now reads the rest of the client's data
(64 KiB at most, 1 s at most) after the shutdown, so the close has no unread data. The test is
unchanged. Linux: `cargo test -p pod-relay-serve --all-features` passes. Waits for the next nightly
on macOS.

# T-3892: `pod-proxy`: `a_silent_tls_peer_ends_at_the_stage_of_tls` gives the plain text of the dial on Windows

**Source:** The nightly run 48222717836 at `174bb1ea`, jobs `test (windows-2025)` and `test (windows-11-arm)` (jobs 148026688096, 148026687981), step "Test".
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

T-1680 is done, and the test fails on both Windows runners:

```text
crates\pod-proxy\tests\fetch.rs:247:5:
  left: "GET https://name.test:54942/x"
 right: "GET https://name.test:54942/x: the TLS handshake did not end in 1 s"
```

The text of the error has no reason on Windows. The stage may be `Connect` in place of `Tls`, or the reason is lost in the chain of the error.

## Premise

- Read: the two jobs; `crates/pod-proxy/tests/fetch.rs:247`; T-1680; T-3661 (`chain_of` of a `CarrierError`).
- T-3661 changed how the chain of a `CarrierError` is said. The text on Linux passes: the Windows form of the error (a timer of the stage, or an error of the socket) may take another path.

## Approach

- Print the error and its stage on Windows with a debug line in the test run of `live`-free CI (a branch of the nightly, or the test machine of Windows if one exists).
- Fix the path that drops the reason; keep the text of the Linux form.

## Prove

```sh
cargo test -p pod-proxy --test fetch --all-features
```

The test passes on Linux here and on both Windows runners of the next nightly.

## Done

2026-12-09, partial. Cause: `pod_tls::tls_over` has its own timer with the same limit as the timer of
`within` (`crates/pod-proxy/src/client.rs`). When the timer of the handshake fires first (the timer of
Windows is coarse, and both timers can fire in one tick), `within` made the failure of the request
from it: the text was the request line alone, with the handshake text as its cause. The stage and
the class were right (Tls, Timeout), as the log shows (the first assert of the test passed). The
failure of the handshake that is a timeout now gets the same text as the timer of the request
(`tls_timed_out`), and a unit test fixes the order of the timers. Linux: `cargo test -p pod-proxy
--all-features` passes. Waits for the next nightly on Windows.

# T-3893: `pod-link`: `one_mib_each_way_through_the_standin` of the IRC road meets its limit of 60 s on Windows ARM64

**Source:** The nightly run 48222717836 at `174bb1ea`, job `test (windows-11-arm)` (job 148026687981), step "Test".
**Category:** defect
**Milestone:** M2
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

`crates\pod-link\tests\irc.rs:75:10`: "the transfer in time: Elapsed(())" after 60.03 s. The test of T-2044 passes on Linux, macOS and Windows x86_64.

## Premise

- Read: the job; `crates/pod-link/tests/irc.rs`; T-2044; T-2045.
- The Windows ARM64 runner is slower, and the stand-in paces its lines as an IRC server does.

## Approach

- Measure the time of 1 MiB through the stand-in on that runner (the line rate of the stand-in against the bound of 60 s).
- Raise the rate of the stand-in or set the bound from the rate, not a fixed number.

## Prove

```sh
cargo test -p pod-link --test irc --all-features
```

The test passes on Windows ARM64 in the next nightly.

## Done

2026-12-09, partial. Cause: the session task of the irc carrier slept to `next_line` before each
data line, also with a pace of zero (`crates/pod-link/src/irc/session.rs`). A sleep to a time that
is past still waits for the next tick of the timer (the timer rounds up to a tick; 15 ms on
Windows). 1 MiB is 4400 lines in each direction, so the transfer took about 15 ms for each line:
more than 60 s on the ARM64 runner (`a_link_runs_over_the_irc_carrier`, 100 kB, took 5 s there). The
task sleeps only when the pace is not zero. Linux: the `irc` test file takes 0.28 s, in place of
5.1 s. The bound of 60 s stays. Waits for the next nightly on Windows ARM64.

# T-3894: `upstream.yml` is red: six blocks changed in podssh, podnet and podvm after their pins

**Source:** The scheduled run 48099123924 of `upstream.yml` at `fb4ed0d` (2026-12-08), job `sources` (147593281036), step "Each source against its default branch".
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`scripts/check-sources.py` reports changes after the pin of six blocks:

- `pod-derp`, PodUtils/podssh at `1b25777`: `serve/derp.rs`, `serve/derp_hub.rs`, `serve/derp_tests.rs` (3 changes).
- `pod-iroh`, PodUtils/podssh at `f88aedc`: `serve/meet_iroh.rs`, `tests/relay_meet.rs` (2 changes).
- `pod-link`, PodUtils/podnet at `07efd7f`: 2 files, 2 changes.
- `pod-relay`, PodUtils/podssh at `04f141b`: the vectors, `tests/wire/common.rs`, `docs/wire.md`, `scripts/check-wire-vectors.py` (8 changes).
- `pod-relay-core`, PodUtils/podssh at `3a7306b`: `serve/derp.rs` (1 change).
- `pod-services`, PodUtils/podvm at `7d44b27`: `experiments/lib/kvm-guest-base.sh` (1 change).

The record has no entry for this run: T-2370, T-1658 and T-1750 answer earlier runs.

## Premise

- Read: the log of the job; each commit after each pin in local blobless clones of podssh, podnet and podvm.
- The relay work of T-3366 to T-3368 ported the files of podssh's relay; a change after the take may be a take or a fix of the consumer.

## Approach

- For each block, read the commits after the pin: a take of podcrates (no port), or a fix (port it).
- Port each fix; move the pin (the `SOURCES` of the crate) to the head that was read.
- Run `python3 -I scripts/check-sources.py` against the clones to prove it.

## Prove

```sh
python3 -I scripts/check-sources.py PATH_OF_EACH_CLONE
```

The command prints no change for the six blocks, and the next `upstream.yml` run is green.

## Done

2026-12-09. Main already held the moves of T-3400 for four blocks
(`pod-derp`, `pod-iroh`, `pod-link`, `pod-relay`): the check reads 0 changes
for them. Two changes were left, and both are takes with no port:
podssh `9f2d6ef5` (the take of NameError; `Kept::digests` of `pairs.rs`
turns the name error into a String, and this crate has no such call) and
podvm `23aa6207` (the outer bound of the seam run in
`kvm-guest-base.sh` is 650 s; no value of `pod-services`). The `SOURCES` of
`pod-relay-core` (podssh `35dd5a6d`) and `pod-services` (podvm `2c5fb08e`)
moved with the new blob ids. The check against the clones prints no change
for the six blocks. Call C2065.

# T-3895: A test machine for the builds and the full check of the lead session (GitHub #322)

**Source:** GitHub #322, the request `[test machine] requested` of the housekeeper of the lead session.
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

The lead checkout runs builds and the full check on a host with a small CPU and memory budget. One build at a time is the rule (`AGENTS.md`, section 7).

## Premise

- Read: `docs/session-protocol.md`, item 7; `scripts/test-machine.sh`; <https://eph.ajam.dev/llms.txt>.
- The request is size `xl`, setup `full`, ttl `8h`, repository `PodUtils/podcrates@main`.

## Approach

- Run `sh scripts/test-machine.sh wait PodUtils/podcrates#322` and verify the machine with `sh scripts/test-machine.sh ssh NAME 'nproc; free -g; df -h /; cargo --version'`.
- Use the machine for the builds and the full check of the lead. Extend it with `send ... extend 2h` when the work needs more time.
- Release it (`sh scripts/test-machine.sh release PodUtils/podcrates#322`) when the work ends.

## Prove

```sh
sh scripts/test-machine.sh ssh NAME 'nproc; df -h /; cargo --version'
```

The command prints at least 4 CPUs, 60 GiB of disk and a cargo version.

# T-3858: The release `v0.92.0`: the done asks of podvm (T-3063, T-3068, T-3394, T-3395, T-3452, T-3453, T-3454, T-3481) go into a tag (PodUtils/podvm#808)

**Source:** PodUtils/podvm#808 (COORD-324 of podvm, ask 1; author COLLABORATOR)
**Category:** release
**Milestone:** M5
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

Eight entries that podvm waits for are done on `main`, but no tag holds them, and podvm takes crates by a tag only. T-3063: the `pod_services::id::NAME` handles (podvm#745). T-3068: the private scratch directory of the census (podvm#762). T-3394 and T-3395: the nested lock namespace and the join (podvm#794). T-3452, T-3453, T-3454 and T-3481: the outcome of the `/proc` step and its bind (podvm#806, asks 1 to 4). Two questions of the issue need an answer in the hand-off: (1) T-3394 and T-3395 cover the path of `ns_subid` with no range of the launcher: `ns_user.rs` takes `ns_subid::rung_maps` where the caller has a subordinate range and one id otherwise, and `ns_lock.rs` `without_id` builds the nested namespace for the ids of the plan; the test `a_join_and_the_entry_with_no_chroot_take_no_nested_namespace` (`crates/pod-enter/src/ns_user/tests.rs`) pins the join. (2) The row of `pod-hostprobe` for a fresh proc: `PROC_USER_PID` and `PROC_USER_NS` (fresh proc with and with no PID namespace), and `PROC_BIND` for the bind of the host's `/proc` (`crates/pod-hostprobe/src/probes.rs`, `probes/proc_rows.rs`); T-3462 gives the per-rung answer in `Findings` and `Selection`.

## Premise

- Read: the issue; `docs/maintenance.md`, "A release"; the code at the places named above.
- Not done: a check that the eight entries are all in the commit that the tag takes; the notes of the tag. No entry of the record names `v0.92.0` yet (searched `TODO/INDEX.md`). podvm#808 also asks for a tag of `v0.92.0` or later: the tag number is the lead's call.

## Approach

1. Write the notes of the tag (`docs/releases/`) and do the steps of "A release" (`check-api-fields.py`, plants, the CI run, `release.yml` dry run and run).
2. The notes name the eight entries, with the line of each change that a consumer sees.
3. The hand-off to podvm (PodUtils/podvm#808, #806, #794, #762, #745) names the tag, the answer to question (1) and the row names of question (2). The answers to the other asks of podvm#808 are in T-3857 (podvm#796) and T-3859 (podvm#789, ask 3), and ask 4 of podvm#789 is answered by the pins of `podos-kernels` (T-3003).

## Prove

```sh
python3 -I scripts/check-api-fields.py
cargo todo check
```

## Done

2026-12-09, call C2395. The tag `v0.92.0` is at `7af2aed0b2d740600223df647f17e2c6f411e924` (annotated tag object `a5e95d2f`). The notes are `docs/releases/v0.92.0.md`. The dispatch run 48393578632 and the dry run 48391105249 of `release.yml` passed. The release run on the tag, 48394424699, passed: the signed `SHA256SUMS`, 20 assets and the images of `ghcr.io/podutils`, each with its digest in the release body. The hand-off is COORD-183 (GitHub #328); it replaces COORD-178 (#321, closed), and #323 and #325 are amended. The asks of PodUtils/podvm#808 and PodUtils/podvm#811 ship in the tag. The dry run of `publish.yml` on the tag, run 48395573834, failed as it did for `v0.91.0` (run 48215094673): T-4350 holds it.

# T-3860: The notes of `v0.90.0` and `v0.91.0` leave out `pod_relay::Settings::session_budget` and the variant `pod_relay::token::Origin::Lease` (PodUtils/podssh#413, finding 1)

**Source:** PodUtils/podssh#413 (COORD-175 of podssh, finding 1; author COLLABORATOR)
**Category:** docs
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The "Breaking changes" of the notes of `v0.90.0` and `v0.91.0` do not give the field `pod_relay::Settings::session_budget` and the variant `pod_relay::token::Origin::Lease`. podssh found both when it built the take of `v0.91.0`: a `Settings` literal and three exhaustive matches on `Origin` failed to compile.

## Premise

- Read: the issue; `crates/pod-relay/src/token.rs` (`Origin::Lease`); `docs/releases/v0.91.0.md`.
- The notes of `v0.90.0` are a reading at the time of the tag; the correction goes into the notes of `v0.91.0`, as for T-3260.

## Approach

1. Add both items to "Breaking changes" of `docs/releases/v0.91.0.md`, with the fix for each.
2. T-3861 makes the check see a new variant, so the next release finds it.

## Prove

```sh
grep -n 'Origin' docs/releases/v0.91.0.md
```

## Done

2026-12-09. Commit: see `git log --grep T-3860`. `docs/releases/v0.91.0.md`, "Breaking changes", gives the field `Settings::session_budget` and the variant `Origin::Lease` with the fix for each. `grep -n Origin docs/releases/v0.91.0.md` finds the item.

# T-3861: `scripts/check-api-fields.py` sees a new, a lost or a retyped variant of a public enum (PodUtils/podssh#413, finding 1)

**Source:** PodUtils/podssh#413 (COORD-175 of podssh, finding 1; author COLLABORATOR)
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`scripts/check-api-fields.py` compares the public fields of structs and the signatures of `pub fn` (`structs`, `fns`). It does not compare the variants of a public enum, so the new variant `pod_relay::token::Origin::Lease` was not in its output, and the notes of `v0.90.0` and `v0.91.0` missed it (T-3860). A consumer with an exhaustive `match` on the enum fails to compile. To reproduce: add a variant to a public enum and run `python3 -I scripts/check-api-fields.py` against the last tag: it prints no line.

## Premise

- Read: the issue; the function names of `scripts/check-api-fields.py` (`structs`, `fns`, `compare`, `self_test`).
- Not read: how `blank` and `split_fields` can parse an enum body.

## Approach

1. `enums(src)`: each braced `pub enum`: name -> its variants (with the type of a payload) and `non_exhaustive`.
2. `compare` prints a line for a gained, lost or retyped variant. A gained variant of a `non_exhaustive` enum is not a break: say so in the line.
3. `self_test` has a case for each kind.
4. `docs/maintenance.md`, "A release", names the enums beside the structs.

## Prove

```sh
python3 -I scripts/check-api-fields.py --self-test
python3 -I scripts/check-api-fields.py v0.89.0 v0.90.0
```

## Done

2026-12-09. Commit: see `git log --grep T-3861`. `enums` and `compare_enums` in `scripts/check-api-fields.py` give one line for each gained, lost or retyped variant of a braced `pub enum`; a gained variant of an enum that is `#[non_exhaustive]` in both revisions says "not a break". `--self-test` has a case for each kind. `docs/maintenance.md`, "A release", names the enums. `python3 -I scripts/check-api-fields.py v0.89.0 v0.90.0` prints `enum Origin: gained variant `Lease``: the variant is in `v0.90.0`, so a range from `v0.90.0` does not show it.

# T-3985: No git conflict marker in a tracked file passes the checks

**Source:** the lead session (a merge commit with markers in `TODO/relay.md` and `TODO/transport.md`)
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`git commit -a` during a merge with conflicts commits the lines `<<<<<<< HEAD` and `>>>>>>> BRANCH`. No check refuses them: `pod-todo check` printed "the record agrees", and neither `scripts/agent/check.sh` nor `ci.yml` reads for markers. To reproduce: add the line `<<<<<<< HEAD` to a tracked file and run `sh scripts/agent/check.sh notest`: it passes.

## Premise

- Read: `scripts/agent/check.sh` (the `paths` group), the `scripts/check-*.py` pattern, and the job of `ci.yml` that runs them.
- Not read: how `git diff --check` treats a marker in a commit that already exists.

## Approach

1. `scripts/check-markers.py` reads each file of `git ls-files`, skips binary files, and refuses a line that starts with `<<<<<<< ` or `>>>>>>> `. A lone `=======` is a markdown underline and is allowed. No file of `vendor/` has such a line.
2. `--self-test` has a case for a marker, for a lone underline and for a binary file.
3. `check.sh` runs it in the `paths` group and `ci.yml` runs it with the other text checks.

## Prove

```sh
python3 -I scripts/check-markers.py
python3 -I scripts/check-markers.py --self-test
```

## Done

2026-12-09. Commit: see `git log --grep T-3985`. `scripts/check-markers.py` refuses a conflict marker in a tracked file. `check.sh` and `ci.yml` run it with its self-test. A scratch file with `<<<<<<< HEAD` makes it exit 1.

# T-3800: No check finds two rows of one call id in docs/decisions.md

**Source:** the merge of the wip branches: `docs/decisions.md` on `main` had two rows of call C1910 (the old form and the form of T-3455).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A merge of two branches that both change one row of `docs/decisions.md` can keep both forms of the row. Each form has the same call id. A reader cannot know which form is in force, and no check of CI finds the second row.

## Premise

- Read: `cargo todo check` and the scripts of `scripts/` read no call id of `docs/decisions.md`. The commit "decisions: one row of call C1910" of the branch `merge-wip` removed the old row by hand.

## Approach

1. Add `scripts/check-callids.py`: each call id (`| DATE | CNNNN |`) of `docs/decisions.md` has one row. The ids are not in order in the table, so the check does not test the order.
2. Give it a `--self-test` with a fixture that has two rows of one id. Run both in `check.sh` and `ci.yml`.

## Prove

```sh
python3 -I scripts/check-callids.py
python3 -I scripts/check-callids.py --self-test
```

The check passes on `main`; the self-test finds the second row.

## Done

2026-12-09. Commit: see `git log --grep T-3800`. `scripts/check-callids.py` finds a call id of `docs/decisions.md` on two rows. `check.sh` and `ci.yml` run it with its self-test. A scratch copy with a second row of C1910 makes it exit 1.

# T-3801: The hand-off draft lines miss the entries of the merged wip branches

**Source:** the merge of the wip branches: `docs/HANDOFF.md`, section "Draft lines for the hand-off of the next tag".
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The merge of `wip/w-coverdef`, `wip/w-ikconfig`, `wip/w-ocilayer` and `wip/w-sessrec` brought done entries that change what a consumer sees: T-3585, T-3586, T-3630, T-3691, T-3693, the cover parts of T-3368 (calls C1927 and C1928), T-3004, T-3006 and T-3017. No draft line names them, so the hand-off of the next tag misses them.

## Premise

- Read: the section "Draft lines for the hand-off of the next tag" of `docs/HANDOFF.md`; the Done section of each entry; the calls C1925 to C1929, C1980, C1985, C1990 and C2000.

## Approach

Add one line for each entry or group of entries, by consumer, in the form of the lines there (as T-3627).

## Prove

```sh
for t in 3585 3586 3630 3691 3693 3004 3006 3017; do grep -c "T-$t" docs/HANDOFF.md; done
```

Each id is in the draft lines; `cargo todo check` passes.

## Done

2026-12-09, the commit of the notes of `v0.92.0` (T-3801 and T-3858 in its message). `docs/HANDOFF.md`, "Draft lines for the hand-off of the next tag", has one line for T-3585 (call C1925), T-3586 (C1926), T-3630, T-3691 (C1990), T-3693 (C2000), the cover parts of T-3368 (C1927, C1928), T-3004 (C1664), T-3006 (C1980) and T-3017, each from the Done section of its entry. The line of T-3368 parts 1 to 3 named `--no-mint`; it names `--mint WHOM` now (C1876). `docs/releases/v0.92.0.md` takes each line. The Prove loop prints at least 1 for each id; `cargo todo check` passes.

# T-3802: Two runs of `scripts/agent/check.sh` on one shared target break the build of each other

**Source:** the merge of the wip branches: three full runs of `check.sh` in the worktree `merge-wip` failed while other worktrees ran `check.sh notest` on the same `CARGO_TARGET_DIR`.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`check.sh` runs `scripts/agent/stale_target.py` first, and that step removes the units of the shared target that another checkout built. A second run of `check.sh` in another worktree at the same time removes the units that the first run builds or tests. The first run then fails with errors that are not defects of its tree: a test binary that is gone, `failed to write ... .fingerprint`, or `linking with cc failed`. A lock of one worker (`flock` of its own file) does not stop the run of another worker.

## Premise

- Read: `scripts/agent/check.sh` (no lock); `scripts/agent/stale_target.py` (the removal of the units of another checkout).
- Seen: the full run of the worktree `merge-wip` gave 30 failed test targets, then `failed to write .../pod-job-.../test-lib-pod_job`, then `could not compile pod-dns (lib test)` at the link, each while a run of `check.sh notest` of another worktree was active. `cargo test --workspace --all-features --no-fail-fast` on a private target of the same tree passed.

## Approach

1. Take an exclusive lock on a file in the shared target (`flock` on `TARGET/.check.lock`) for the whole run of `check.sh`, the removal of `stale_target.py` included.
2. Name the lock in `docs/hosted-sessions.md`, "Checks and hooks".
3. Add a self-test: a second run waits for the first.

## Prove

```sh
sh scripts/agent/check.sh notest & sh scripts/agent/check.sh notest; wait
```

The two runs of two worktrees on one target both pass, the second after the first.

## Done

2026-12-09, commit of the branch `w-checklock`. `scripts/agent/check.sh` runs again under `flock -o TARGET/.check.lock` (`TARGET` is `CARGO_TARGET_DIR` or `target/`) for the whole run, the stale-target step included. A waiting run prints `check: waiting for the lock ...`. A private target has its own lock. Without `flock` the run prints a note and goes on. `docs/hosted-sessions.md` ("Checks and hooks" and brief item 4) and `docs/maintenance.md` name this one file for check.sh and for the cargo commands of workers. Proof on the test machine: two runs of `check.sh notest` on one target, the second printed the wait line and started when the first ended. There is no separate self-test script: the proof is the two runs.

# T-3830: `scripts/agent/check.sh` passes a tree whose `Cargo.lock` does not match its manifests

**Source:** the merge of `batch` and `merge-wip`: the commit of T-3862 added `rcgen` (tests) and `zeroize` (always) to `pod-tls` and kept `Cargo.lock` and `fuzz/Cargo.lock` as they were; `check.sh` passed and changed the two lock files.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`ci.yml` runs clippy, doc and the tests with `--locked`. `scripts/agent/check.sh` runs them with no `--locked`, so cargo writes a new `Cargo.lock` and the check passes. The pre-push hook then accepts a tree that CI refuses, and the changed lock file stays in the worktree as a change that no commit holds.

## Premise

- Read: `scripts/agent/check.sh` (the clippy, doc and test steps, no `--locked`); `.github/workflows/ci.yml` (`cargo clippy --locked`, `cargo test --locked`).
- Seen: on the test machine, the full run of `check.sh` on the tree of `batch` before the fix exited with each cargo step 0 and left `Cargo.lock` and `fuzz/Cargo.lock` changed.

## Approach

1. Add `--locked` to each cargo step of `check.sh` that `ci.yml` runs with `--locked`.
2. Fail the step `lint` when `git status --porcelain Cargo.lock fuzz/Cargo.lock` is not empty after the cargo steps, with the line that names the file.

## Prove

```sh
sed -i '/^ "rcgen",$/d' Cargo.lock && sh scripts/agent/check.sh notest; git checkout -- Cargo.lock
```

The step `clippy` fails and names `Cargo.lock`.

## Done

2026-12-09, commit of the branch `w-checklock`. `scripts/agent/check.sh` passes `--locked` to clippy, doc, `pod-todo`, zigbuild and test, as `ci.yml` does (the fuzz steps keep no `--locked`, as in `ci.yml`). The step `locks` fails when a run changes `Cargo.lock` or `fuzz/Cargo.lock`. Proof on the test machine: a copy with `zeroize` added to `pod-core` and an old `Cargo.lock` gave `clippy 101` with "cannot update the lock file ... Cargo.lock because --locked was passed"; shellcheck of check.sh passes.

# T-4195: `plant-each.sh --apply` does not see a test EXPECT with two dots

**Source:** `plants` 48315894944 at `d9840456` (2026-12-09): shard 6 MISSED `hostprobe-listen-bound-not-flagged` and `hostprobe-listen-table-keeps-each-state` (T-3691); the tests failed as planned, and EXPECT ended in `\.\. FAILED` where libtest prints `... FAILED` (call C2275).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`expect_fn` reads only an EXPECT that ends in `\.\.\. FAILED`. An EXPECT with two dots gave no test name, so `--apply` skipped the check of the `fn`, and `check.sh` passed a plant that no run can catch.

## Premise

- Read: `scripts/plant-each.sh` (`expect_fn`, the `--apply` loop); the two `.plant` files of T-3691.
- Seen: shard 6 of `plants` 48315894944 printed the failed tests `net::listen::tests::a_file_over_the_bounds_is_cut_and_says_so` and `net::listen::tests::a_real_file_of_v4_gives_only_the_listening_sockets` and MISSED both.

## Approach

1. `--apply` fails a plant whose EXPECT starts with `test ` and ends in `\.\. FAILED`.
2. Fix the two plants of T-3691.

## Prove

```sh
sh scripts/plant-each.sh --apply
```

It prints `0 stale`. With two dots in one EXPECT it prints `STALE ID: EXPECT has two dots; libtest prints three`.

## Done

2026-12-09, commits `5c3fe953` and `816ba9a8` on `w-plants` (call C2275). Tests: the plants `hostprobe-listen-bound-not-flagged` and `hostprobe-listen-table-keeps-each-state` print `caught` on the test machine; `--apply` prints `0 stale`. `scripts/agent/check.sh` did not catch the defect because `--apply` of `scripts/plant-each.sh` read only a three-dot EXPECT.

# T-4196: Two plants of the group `enter` run `userns-tests.sh` to its limit of 30 minutes

**Source:** `plants` 48315894944 (shard 2 was cancelled at its 90-minute limit) and 47020293964 (call C2276).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

`enter-pid-init-keeps-fds` (T-811) and `enter-proc-outcome-dropped` (T-3452) each run `sh scripts/ci/userns-tests.sh` to the `LIMIT` of 1800 s and exit 124. The output of the run is only the line "the options of the host's /dev", because `userns-tests.sh` prints the output of a test binary when the binary ends. So EXPECT never matches, and each plant is MISSED. In run 48151013670 the first plant ended with 124 as well and counted as caught. The two plants take 60 of the 89 minutes of shard 2, and the shard is cancelled before it ends.

## Premise

- Seen: on the test machine, the plant `enter-pid-init-keeps-fds` ran the binary `userns` for more than 10 minutes. Its test thread `reap::the_end_of_a_run_with_no_pid_namespace_ends_each_process_of_the_payload` waited in `pipe_read`, three `root_range` tests waited on a lock, and the supervisor `pod-enter` of the sleepers 6100 to 6102 waited in `signalfd_read`. The processes of the run then held the sleepers 6100 to 6102, so a second run of the `reap` test failed at once.
- Seen: a capture of the test binary in a file instead of `$(...)` did not help: the binary itself does not end.
- Not known: why only these two plants stop the `reap` test. The other plants of the group run the same script and end in 42 s.

## Approach

1. Run the plant on the test machine with the binary `userns` and `--nocapture`, and find the call that waits on the pipe.
2. Make each plant run only the live test that it needs (`sh scripts/ci/userns-tests.sh` takes a filter), with a `LIMIT` of 300.
3. Make `userns-tests.sh` print the output of a binary that a limit stops, so that EXPECT can match.

## Prove

```sh
sh scripts/plant-each.sh enter-pid-init-keeps-fds enter-proc-outcome-dropped
```

Each plant prints `caught` in less than 5 minutes.

## Done

2026-12-09, branch `w-planthang` (call C2290). Cause: the start of a run (`spawn_namespace`) waits for the end of file of the readiness pipe, so an init that keeps the pipe (plant T-811) holds the start for the life of the payload, and a test that fails with a run left alive (plant T-3452: `reap::start` panicked) leaves a process that holds the stdout pipe of its leg, which `pod_testkit::nobody::finish` read to the end with no bound. The test binary then did not end, and the lock `ONE` stayed held. Change: `pod-testkit` has `watchdog::watchdog`, which ends the test binary with a message after a limit; `tests/userns/pid.rs`, `tests/userns/reap.rs` and `tests/locked/run.rs` guard each start with it. `nobody::finish` drains the stdout of a leg for 10 s after the leg ended, then fails. `reap::start` ends its run before it fails. `scripts/ci/userns-tests.sh` runs each binary under `timeout` (`USERNS_TEST_LIMIT`, default 900 s) and prints its output also when the limit stops it. Both plants have `LIMIT=300`. Proof on the test machine: `sh scripts/plant-each.sh enter-pid-init-keeps-fds enter-proc-outcome-dropped` prints `caught` for both (283 s for the two, with two builds). `cargo test -p pod-enter --test userns` fails the same three tests (the qemu ones and the upper layer) as root and two as u1000 as it does on the base `round3`.

# T-4165: Under qemu-user riscv64 the flood of `a_slow_operator_meets_the_bound_and_the_nodes_other_session_goes_on` and the linger of `the_bytes_before_a_drop_reach_the_peer` outrun their bounds

**Source:** nightly run 48307651737 at `be224b6d`, the jobs `cross (riscv64gc-unknown-linux-musl, 1 of 4)` (148316190817) and `2 of 4` (148316191294)
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

Three test binaries failed in the two jobs:

- `pod-relay-serve` `tests/ssh_reverse.rs`, `a_slow_operator_meets_the_bound_and_the_nodes_other_session_goes_on` (`tests/ssh_harness/mod.rs:147`: "the road never said "reverse backpressure"", then `tests/reverse_harness/mod.rs:52` panics on the poisoned lock of the events). The flood of the node built `pattern(48 MiB, 9)`, a xorshift of one byte at a time, before it wrote the first chunk. Under qemu-user this computation outruns `LIMIT` (20 s) of `until_said`, so the road gets no byte. It failed in 4 of 5 runs on the test machine.
- `pod-link` `tests/quic.rs`, `the_bytes_before_a_drop_reach_the_peer` (`quic.rs:219`, `ConnectionLost(ApplicationClosed)`). A drop of the dialer's stream waits for the acknowledgements of the peer for `LINGER` (10 s, `crates/pod-link/src/quic/io.rs`), then closes the connection. The emulated peer, which reads 4 MiB at the pace of crypto at opt-level 0 and shares the host with the other tests of the binary, needs more than 10 s. This is a time of the product that the test must scale; the product is right.
- `pod-iroh` `tests/road.rs` (`a_session_through_a_proxy_and_a_relay_carries_20_mib_each_way`): the known "early eof" of T-916 (`road.rs:47`, 119 s). The job `pod-iroh with the dependencies at opt-level 2` of the same run passed `road.rs` in 78 s and `share.rs` in 17 s, so the measure of step 2 of T-978 is: opt-level 2 passes and is faster.

## Premise

- Read: `crates/pod-relay-serve/tests/ssh_reverse.rs` (`Local::open`), `crates/pod-link/tests/quic.rs`, `crates/pod-link/src/quic/io.rs`, `.github/workflows/nightly.yml` (job `cross`), `crates/pod-testkit/src/host.rs` (`scaled`).
- Seen: the logs of both jobs; `qemu-riscv64` runs of the test binaries on the test machine.

## Approach

1. The flood of `Local` repeats one chunk of 64 KiB: its bytes are not checked (the operator keeps a count), and the cost no longer depends on the speed of the host.
2. `the_bytes_before_a_drop_reach_the_peer` gives the dialer `linger = scaled(LINGER)`: an emulator gets five times the wait of the close; the test still fails a close at once (the plant `link-quic-drop-closes-at-once`).
3. The shards of riscv64 skip the package `pod-iroh` (`skip:` in the matrix of `nightly.yml`); the job with the dependencies at opt-level 2 runs its tests, and they pass there.

## Prove

```sh
cargo test -p pod-relay-serve --all-features --test ssh_reverse
cargo test -p pod-link --all-features --test quic
```

Under `qemu-riscv64` (zigbuild, target `riscv64gc-unknown-linux-musl`) the two tests pass 5 of 5. The next nightly shows the jobs `1 of 4` and `2 of 4` of riscv64 green.

## Done

2026-12-09, commit `f0bc5270`, partial: it waits for the next nightly. On the test machine under `qemu-riscv64` (zigbuild): `a_slow_operator_meets_the_bound_and_the_nodes_other_session_goes_on` passed 1 of 5 before and 5 of 5 after (10 to 16 s). `the_bytes_before_a_drop_reach_the_peer` passed 5 of 5 before on four cores, also with the whole binary; on one core (`taskset`) it failed 2 of 2 before, as in the nightly, and passed 5 of 5 after (60 s). Native: fmt, clippy of both crates with `-D warnings`, `cargo test -p pod-relay-serve --all-features` and `--test quic` of `pod-link` pass. `road.rs` at opt-level 0 failed 3 of 3 under qemu (323, 320 and 239 s); the nightly job at opt-level 2 passes it. Left: the nightly run of the shards `1 of 4` and `2 of 4`.

# T-4170: `ci.yml` builds Linux only, so a compile break on Windows or macOS reaches `main`

**Source:** the finding of the lead: a `tokio::net::UnixStream` with no `cfg(unix)` in `pod-relay-serve`, and `libc::ptsname_r` in `pod-testkit` on macOS, reached `main` and failed `nightly.yml` hours later.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A push to `main` runs `ci.yml`, which builds and tests on Linux only. The jobs `test (macos-*)` and `test (windows-*)` of `nightly.yml` are the first build on those systems. A compile break there stays on `main` until the next night, and the commits after it build on it.

## Premise

- Read: `.github/workflows/ci.yml` (jobs `lint`, `test`, `all`), `.github/workflows/nightly.yml` (the job `test`: runners `macos-15`, `macos-15-intel`, `windows-2025`, `windows-11-arm`; `--workspace --all-features`; a perl for OpenSSL on Windows), `scripts/check-workflows.py` (the pins, the read-only jobs), `docs/design.md` section 9.
- Not measured: the run time of the job on a cold cache. The nightly job builds the same tree with the tests, so the check is the cheaper part.
- `--all-features` builds on each OS in the nightly, so the check uses it too.

## Approach

1. Add the job `check-os` to `ci.yml`: a matrix of `macos-15` and `windows-2025`, the steps of the nightly (checkout, toolchain, cache, the perl for OpenSSL on Windows), then `cargo check --locked --workspace --all-targets --all-features`. No test runs.
2. Put the job in `needs` of `all`, and its result in the loop "Each job passed".
3. Add `check-os` to `READ_ONLY` of `scripts/check-workflows.py`.
4. Name the job in `docs/design.md` section 9.

## Prove

```sh
python3 -I scripts/check-workflows.py && python3 -I scripts/check-design-paths.py && python3 -I scripts/check-history.py && cargo todo check
```

All pass. The job `check-os` runs on the next push to `main`, and a missing `cfg(unix)` in a crate fails it.

## Done

2026-12-09. The job `check-os` is in `ci.yml` and in the `needs` of `all`. Test: `python3 -I scripts/check-workflows.py` passes (20 files, 0 faults). The job runs on the next push.

# T-4155: `scripts/agent/check.sh` passes a run in which the `userns` suite skipped its tests

**Source:** the full check on a test machine (Debian, no `busybox-static`) missed two `pod-enter` userns tests that were red in CI (T-4005).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

On a host with no static busybox (`/bin/busybox` not static and no `PODVM_T486_BUSYBOX`), most tests of `cargo test -p pod-enter --test userns` print `skipping, WHY` and pass. `check.sh` prints only `test 0`, so a green check can hide a suite that did not run. CI fails on such a line (`scripts/ci/userns-tests.sh`).

## Premise

- Read: `scripts/agent/check.sh` (the test step, `$log/test.log`); `pod_testkit::host::skip_line` (writes `skipping, WHY` to stderr); `scripts/ci/userns-tests.sh`.
- Seen: the full run on the test machine passed while two userns tests were red in CI.

## Approach

1. After the test step, `check.sh` counts the lines `skipping, ` of `$log/test.log`. When the count is not 0, it prints `skips N (the tests that the host cannot run: see LOG)` and the three most frequent reasons. It does not fail: a development host can lack a fact.
2. `docs/session-protocol.md` (item 7) and `docs/hosted-sessions.md` ("Checks and hooks") say that a host for a full check installs `busybox-static` or sets `PODVM_T486_BUSYBOX`.

## Prove

```sh
sh -n scripts/agent/check.sh
```

A sample log with two `skipping, ` lines run through the counting lines prints `skips 2 (...)`.

## Done

2026-12-09, the commit of this entry (call C2235). `scripts/agent/check.sh` prints `skips N` after the test step; the two documents name `busybox-static` and `PODVM_T486_BUSYBOX`. The proof passes: `sh -n`, shellcheck on the test machine, the sample log, `pod-todo check` and `check-history.py`.

# T-4145: A root in a user namespace that the caller made leaves its qemu registration in the `binfmt_misc` instance of that namespace

**Source:** T-3552: the rung test of the qemu failed on the second run in an Incus container.
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A root caller in a user namespace that is not the initial one (a container root) with a plan that has a qemu enters the rung with no user namespace of its own (`ns_user::spawn_own`: `caller_in_user_namespace`). `ns_binfmt` then registers the qemu in the instance of the caller's namespace. The entry stays after the run. A second run with another interpreter path finds the entry and fails: "is not enabled with the flag F and the interpreter ... after the registration; the payload did not run".

## Premise

- Seen: on the test machine `eph-12090950-c58e` (Incus container) `/proc/sys/fs/binfmt_misc/pod-enter-qemu-s390x` stayed after a run, and the next run failed with the `NotTaken` step.
- Not measured: a payload that runs in a nested user namespace of the caller, so its instance is its own.

## Approach

1. Make the rung give such a plan its own user namespace (the nested form of `ns_lock`), so the registration goes to an instance that ends with the run; or remove the entry at the end of the run.
2. Remove the skip of the root leg in `userns/binfmt.rs` (`rung`) when the test passes there.

## Prove

```sh
cargo test -p pod-enter --all-features --test userns the_namespace_rung_registers_the_qemu_of_a_foreign_image
```

Two runs in a row pass in an Incus container as root, and `ls /proc/sys/fs/binfmt_misc` shows no `pod-enter-qemu-*` after them.

## Done

2026-12-09, call C2375. `ns_user::rung_maps` takes the flag of a caller in a user namespace that is not the initial one: such a root gets the map of its effective ids to the ids of the plan (it cannot map each id), and `spawn_own` makes the user namespace of the rung for each plan with a qemu, not only for a caller in the initial one. The registration goes to an instance of `binfmt_misc` that ends with the run. The skip of the root leg in `userns/binfmt.rs` (`rung`) is gone. New test `the_rung_leaves_the_binfmt_entry_of_a_caller_in_a_user_namespace`: an entry of the same name in the instance of the caller stays, and the run passes. Proof on `eph-12090950-c58e` (Incus container): `--test userns` twice as root, 44 passed each time, and no `pod-enter-*` entry after each run; `cargo test -p pod-enter --lib` 397 passed; clippy of pod-enter clean.

# T-4160: The nightly does not compile `pod-relay-serve` on Windows and `pod-testkit` on macOS

**Source:** the nightly run 48307651737 of `PodUtils/podcrates` at `be224b6d`: `test (windows-2025)` (job 148316190689), `test (windows-11-arm)`, `test (macos-15)` (job 148316191049) and `test (macos-15-intel)`.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** M
**Status:** partial

## Problem

- Windows: `error[E0425]: cannot find type UnixStream in module tokio::net` at `crates/pod-relay-serve/src/conn.rs:107` and `UnixListener` at `crates/pod-relay-serve/src/lib.rs:210`. Both came with the owner's control socket (T-3368, commit `772043c0`). `ssh/control.rs` had a `cfg(unix)` gate, but `serve_local` and `conn::local` had none, the binary imported `Control` on each OS, and one test of the binary called `std::os::unix`.
- macOS: `cannot find function ptsname_r in crate libc` at `crates/pod-testkit/src/pty.rs:23`. It came with T-3064 (commit `a19c310d`). macOS has no `ptsname_r`.
- `pod-term/tests/termios_kernel.rs` calls `ptsname_r` too: that file is `cfg(target_os = "linux")` already, so it needs no change.

## Premise

- Read: the logs of jobs 148316190689 and 148316191049 (each shows only these errors, one for each OS family); `crates/pod-relay-serve/src/ssh/control.rs`; `crates/pod-testkit/src/pty.rs`.
- Seen: after the fix, `cargo check --target x86_64-pc-windows-gnu` and clippy of it pass on the test machine for `pod-relay-serve` with all targets. The same check for `aarch64-apple-darwin` passes for `pod-testkit`.

## Approach

1. `serve_local` and `conn::local` are `cfg(unix)`. On other OS, `Control` is a stub whose `bind` refuses with "the control socket needs a Unix OS", so `--control-socket` is a clear refusal of the start (78) and not a silent flag. `run.rs` spawns the local task on Unix only. The test of the issuer file sets the mode on Unix only.
2. `pod-testkit` `pty::slave_name` takes the path of the slave with `ioctl(TIOCPTYGNAME)` on Apple targets and with `ptsname_r` elsewhere.

## Prove

```sh
cargo check --target x86_64-pc-windows-gnu -p pod-relay-serve --all-features --all-targets
cargo check --target aarch64-apple-darwin -p pod-testkit --all-features --all-targets
cargo clippy -p pod-relay-serve -p pod-testkit --all-targets --all-features -- -D warnings
cargo test -p pod-testkit --all-features
```

Both checks and clippy of the Windows target pass on the test machine (C compiler for `ring`: `zig cc`). The run on the host OS waits for the next nightly on Windows and macOS.

# T-4350: The dry run of `publish.yml` fails: the package of `pod-iroh` with the feature `server` does not build against the iroh-relay of crates.io

**Source:** the dry run of `publish.yml` on the tags `v0.91.0` (run 48215094673) and `v0.92.0` (run 48395573834)
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`cargo publish --workspace --locked --dry-run` packs each crate and builds its package. The package of `pod-iroh` fails with `error[E0432]: unresolved import iroh_relay::server::QuicAdmit` and `failed to verify package tarball`. `crates/pod-iroh/src/serve/qad.rs` uses `QuicAdmit`, which patch 0004 (T-3109) adds to the fork `vendor/iroh-relay`; the iroh-relay of crates.io has no such item. The root `[patch.crates-io]` puts the fork in place for the workspace, but a packaged crate builds without that patch. `pod-relay-serve` turns on the feature `server` of `pod-iroh`, so the verify build has the feature on. The same failure ends both dry runs; the release itself is not affected.

## Premise

- Read: `.github/workflows/publish.yml` (the dry run is `cargo publish --workspace --locked --dry-run`); `crates/pod-iroh/Cargo.toml` (`server`, `iroh-relay`); `crates/pod-relay-serve/Cargo.toml`; the root `Cargo.toml` (`[patch.crates-io]`, `exclude`); the rulings "Releases" and "Vendoring" (`docs/decisions.md`).
- The ruling "Releases": no crate goes to crates.io now (the switch `crates-io` is false), so the dry run is a check of the packaging only. The ruling "Vendoring": a defect of a dependency is fixed in the vendored tree and never waits for upstream, so the fork stays in `vendor/` and its patches stay.
- The three options: (1) gate the use of `QuicAdmit` behind a feature that no package turns on: the road `server` then loses the limit of QUIC address discovery in a package, and `pod-relay-serve` turns the feature on, so the verify build still fails. (2) Publish the fork under a name of its own: `iroh` asks for `iroh-relay` by name, so the client of `iroh` would keep the crates.io copy and lose patches 0001 and 0002 (SOCKS5), unless `iroh` is forked too. (3) Do not package the crates that need the fork: set `publish = false` on `pod-iroh` and on each crate that depends on it (`cargo tree -i pod-iroh` lists them), until the fork is a crate of its own with `iroh` patched.
- Not read: which crates depend on `pod-iroh` in the full graph, and whether the notes and the adoption maps name `pod-iroh` as a package for crates.io.

## Approach

1. Take option 3: it fits both rulings. No crate goes to crates.io now, and the consumers take the crates by a git tag, which holds the fork in `vendor/`. A published `pod-iroh` would build against an iroh-relay with no SOCKS5 and no QAD admit: the package would be wrong, not only red.
2. Set `publish = false` in `crates/pod-iroh/Cargo.toml` and in each crate that depends on it, with a comment that says why (the fork). Make `scripts/check-*.py` and `docs/design.md`, section 10, agree (the list of the crates that publish).
3. Record in `docs/design.md`, section 10, that a crate which needs a patch of `vendor/` does not package until the fork has a name of its own, and add the call to `docs/decisions.md`.
4. Keep the dry run strict: no `continue-on-error`, and no `--exclude` list in `publish.yml` that hides a failure.

## Prove

The real check is the dry run of `publish.yml` on a pushed commit and on the next tag; a local packing is not enough, because the failure is in the verify build that the dry run does, with the features that the other members turn on. Dispatch it on `main` after the change:

```sh
gh workflow run publish.yml --ref main
gh run list --workflow publish.yml --limit 1
```

Run it on a test machine as well, in a clean clone with no `[patch]` in effect for the packages:

```sh
cargo publish --workspace --locked --dry-run
```

The run is green. `cargo package -p pod-iroh --allow-dirty --no-verify` alone does not prove it, because it skips the verify build. Then `cargo todo check` passes.

## Done

2026-12-09, commit: the one that sets this entry done. Option 3 of the Approach. `publish = false` is set in `crates/pod-iroh/Cargo.toml` and `crates/pod-relay-serve/Cargo.toml`, with a comment (the fork). These two are the whole closure of `pod-iroh` over the normal, build and dev dependencies of the workspace; `examples/static-probe` has `publish = false` already, and no crate that stays publishable depends on either one. `docs/design.md`, section 10, has the rule for a crate that needs a patch of `vendor/`. `publish.yml` needs no change: `cargo publish --workspace` skips a crate with `publish = false`, and the dry run stays strict. Local result: `cargo publish -p pod-iroh --dry-run` refuses the crate; `cargo publish --workspace --dry-run --locked --no-verify` packs 68 crates, with neither of the two; `scripts/check-publish-order.py` (new rule: a packed crate over a crate with `publish = false` is a fault; self-test and run) passes, and so do `check-workflows.py` and `check-history.py`. The proof is the next dry run of `publish.yml` with the verify build, which the lead dispatches. The dry run of `publish.yml` on `v0.93.0`, run 48491894330, passed: it is the first pass since `v0.91.0`.

# T-4280: `upstream.yml` job 148550225130 is red: two pinned files of `pod-relay-serve` moved in podssh after `3d268a64`

**Source:** the scheduled run of `upstream.yml`, job 148550225130, step "Each source against its default branch": `check-sources: pod-relay-serve: PodUtils/podssh at 3d268a6: 91 files, 1 changes`. The form is that of T-3400.
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podssh's `serve/` changes for fixes only, and podcrates ports each fix.
Two files that `crates/pod-relay-serve/SOURCES` pins moved after
`3d268a64`: `serve/reverse/pairs.rs` (`9f2d6ef5`) and
`tests/relay_serve_h2.rs` (`a03427a9`, on the branch of T-3369 only).

## Premise

- `crates/pod-relay-serve/SOURCES` and `scripts/check-sources.py`.
- A clone of PodUtils/podssh at its default branch.

## Approach

Read each commit. Port a fix; record a take. Move the pin to the head
that was read.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podssh=PATH pod-relay-serve
```

The command prints 0 changes.

## Done

2026-12-09, branch `w-relay4`. `9f2d6ef5` turns the NameError of
`Kept::digests` into a String: a take with no port, as `pod-relay-core`
checks the name (call C2065). `a03427a9` (podssh T-1205) gives each call
of the rig of `relay_serve_h2.rs` a directory of its own: ported to
`tests/ssh_h2/rig.rs`. The two pins moved to podssh `35dd5a6d`. The check
against a clone at `a9ba6a73` prints 0 changes for each block.

# T-4281: `pod-wormhole`'s test of ntfy fails at random: each test writes the root file that another test reads

**Source:** the full check of the branch `w-relay4` on a test machine (2026-12-09): `a_server_with_http1_alone_behind_tls_is_polled` failed with "CA bundle .../root.pem: parsed as PEM but held no CERTIFICATE block".
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`tests/harness/ntfy_tls.rs` writes the root of the test's certificate to
one file of the process at each `config()`. A write truncates the file
while another test of the binary reads it, so that test reads no
certificate.

## Premise

- `crates/pod-wormhole/tests/harness/ntfy_tls.rs`, `root()`.

## Approach

Write the file once for each process (`OnceLock`); each test reads the
same path.

## Prove

```sh
cargo test -p pod-wormhole --all-features --test ntfy
```

## Done

2026-12-09, branch `w-relay4`. `root()` writes the file once for each
process. Test: `tests/ntfy.rs::a_server_with_http1_alone_behind_tls_is_polled`,
which the full check of the branch passes.

# T-4358: `deny` fails: the lock file holds `ecdsa` 0.17.0, a yanked release

**Source:** the `deny` run 48433656302 on `main` (8ea4a775) and the scheduled run 48411728714 (7af2aed0)
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`cargo deny --locked check advisories` fails with `error[yanked]: detected
yanked crate (try cargo update -p ecdsa)`. The release `ecdsa` 0.17.0 was
yanked after the lock file took it. `Cargo.lock` and `fuzz/Cargo.lock` hold
it. The older line `ecdsa` 0.16.9 is not yanked.

## Premise

- A yanked release stays in a lock file until an update moves it; `deny`
  refuses each yanked release of the lock.

## Approach

Move `ecdsa` 0.17.0 to 0.17.1 in both lock files with
`cargo update -p ecdsa@0.17.0` and
`cargo update --manifest-path fuzz/Cargo.toml -p ecdsa`. Change no other
crate by hand.

## Prove

```sh
cargo deny --locked check advisories
```

## Done

2026-12-09. Both lock files hold `ecdsa` 0.17.1; it takes `getrandom` 0.3.4
in place of 0.4.3. The proof is the `deny` run of the push of the commit
that holds this entry.

# T-4359: The release `v0.93.0`: the asks of podssh, podvm and podnet that are done on `main` go into a tag

**Source:** the work order of `TODO/PROGRESS.md` ("the next tag, after round5"); the draft lines of `docs/HANDOFF.md`
**Category:** release
**Milestone:** M5
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

About 146 commits of `main` are after `v0.92.0`. The asks that they answer (PodUtils/podssh#349, #403, #406, #416, #419, #420, #424, #425; PodUtils/podvm#809, #814, #815, #817; GitHub #276, #308, #309, #312) wait for a tag, and the consumers take crates by a tag only.

## Premise

- Read: `docs/maintenance.md`, "A release"; `docs/releases/v0.92.0.md`; `scripts/check-api-fields.py v0.92.0`; the draft lines of `docs/HANDOFF.md`.
- Not done: the CI run of the commit, the dry run and the run of `release.yml`, the hand-off issue. PodUtils/podvm#796 (T-3857) is not in the tag.

## Approach

1. The notes `docs/releases/v0.93.0.md`, the version `0.93.0`, the rows `v0.93.0` of `schemas/CHANGES.md` and the plants (step 1 of "A release").
2. Push, wait for the green `ci` run, run `release.yml` with no input and then with `version=0.93.0`, and write the hand-off (steps 2 to 4).

## Prove

```sh
python3 -I scripts/check-api-fields.py v0.92.0
sh scripts/plant-each.sh --apply
cargo todo check
```

## Done

2026-12-10, call C2421. The tag `v0.93.0` is at `086843651c287c8fa4301fa841af12ed305f2e7c` (annotated tag). The notes are `docs/releases/v0.93.0.md`. The dry run 48489089034 and the dispatch run 48490787206 of `release.yml` passed; the dispatch made the tag. The release run on the tag, 48491341938, passed: the signed `SHA256SUMS`, 20 assets and the images of `ghcr.io/podutils`, each with its digest in the release body. The dry run of `publish.yml` on the tag, run 48491894330, passed (T-4350). Before the tag, `ci` failed at `f3f6164e` (T-4380) and `deny` at `235510c3` (T-4381). The hand-off is COORD-185 (GitHub #335); it replaces COORD-183 (#328, closed), and it answers PodUtils/podssh#426 (T-3994 is in `v0.92.0`; T-3992 is in `v0.93.0`) and PodUtils/podvm#817 (T-4356, T-779). The Dependabot pull requests #329 to #333 are closed (T-4390 on `main`).

# T-4390: Dependabot updates: the minor and patch group, and arti 0.48 to 0.49

**Source:** PodUtils/podcrates#329, #330, #331, #332 and #333 (Dependabot)
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

#329 moves five crates (`anstyle-parse` 1.0.1, `http` 1.6.0, `safelog` 0.10.2,
`sha2` 0.11.3, `sync_wrapper` 1.0.3). #330 to #333 each widen one range of
`pod-tor` (`tor-netdoc`, `tor-llcrypto`, `tor-chanmgr`, `tor-error`) to allow
0.49 and add a second copy of about 20 `tor-*` crates to the lock file. Each
one alone leaves `arti-client` 0.48 beside its own 0.49 tree, so the types of
`tor-netdoc`, `tor-error` and `tor-linkspec` differ between `pod-tor` and
`arti-client`. The four pull requests also change the same lines of
`Cargo.lock`, so they do not apply one after the other.

## Premise

- `docs/maintenance.md`: apply a Dependabot change of `Cargo.lock` from the
  diff of its pull request, then run `cargo metadata --locked`.
- `pod-tor` pins each arti crate to one minor line that `arti-client` builds.

## Approach

1. Apply the lock diff of #329 with `git apply`; it matches the diff of the
   pull request (65 lines each way). `fuzz/Cargo.lock` holds `http` and
   `sha2`: move them to the same versions.
2. Move all arti crates of `pod-tor` together to 0.49 (`arti-client`,
   `tor-hsservice`, `tor-hscrypto`, `tor-proto`, `tor-cell`, `tor-llcrypto`,
   `tor-rtcompat`, `tor-netdoc`, `tor-error`, `tor-chanmgr`, `tor-linkspec`,
   `tor-socksproto`: range `>=0.49, <0.50`). Arti 2.9.0 is this line. The
   lock file moves 38 `tor-*` crates and `arti-client`, and adds `metrics`
   and `rapidhash`; no other crate changes.
3. Arti 2.9.0 changes `Begin::port` of `tor-cell` to `NonZero<u16>` (its
   notes: "Breaking changes"): `Onion::accept` of `pod-tor` converts it with
   `u16::from`. The other breaking changes are in `tor-netdoc`, `tor-netdir`,
   `tor-dirmgr` and `tor-async-utils`, which `pod-tor` does not call. The
   security fixes (`secmem-proc` 0.3.9, RUSTSEC-2026-0591 and
   RUSTSEC-2026-0620 of `curve25519-dalek`, a panic of `tor-dirmgr`) need no
   other change.

## Prove

```sh
cargo metadata --locked
cargo metadata --locked --manifest-path fuzz/Cargo.toml
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test -p pod-tor --all-features --locked
```

## Done

2026-12-10. #329 applied as its diff. #330 to #333 applied together as the
move of all arti crates to 0.49 (step 2); the lock file differs from the
union of the four diffs only where the other arti crates of `arti-client`
move too. The pull requests are superseded by this commit.

# T-4380: `ci` of the release candidate fails: the test of a box of another uid takes uid 1001, and the example `hostfacts` does not build on Windows

**Source:** the `ci` run 48439479973 of `main` at `f3f6164e` (jobs `test` and `check-os (windows-2025)`)
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

1. `crates/pod-broker/tests/boxes.rs`, test
   `a_box_of_another_uid_is_refused_at_its_remove`, gives uid 1000 as the
   owner of a box and uid 1001 as another user. A GitHub runner is uid 1001,
   the user of the broker, and the user of the broker removes each box, so
   the remove passes where the test wants `refused`.
2. `crates/pod-hostprobe/examples/hostfacts.rs` calls
   `pod_hostprobe::hostfacts::read()` with no gate, and the crate is Linux
   alone: `cargo check --workspace --all-targets` fails on Windows and macOS.
3. `crates/pod-services/tests/erofs.rs` reads the mode and the inode with
   `std::os::unix::fs::MetadataExt` and has no gate: the test build fails on
   Windows (the nightly run 48433674245, jobs `test (windows-2025)` and
   `test (windows-11-arm)`).
4. On Windows, `pod-broker` warns: `BoxAddParams`, `BoxRemoveParams` and
   `Secrets::only` are not used, and `uid` of `Broker::control` is not read.
   The boxes are unix alone.

## Premise

- The runner of `ci` is uid 1001; a test host can be uid 0, 1000 or 1001.

## Approach

1. The test takes the two uids after the uid of the broker
   (`euid() + 1`, `euid() + 2`), so no uid is the user of the broker.
2. The example has a `main` for Linux and a `main` that writes one line on
   other OS.
3. The erofs test is `cfg(target_os = "linux")`: its tools are Linux
   binaries.
4. The three items of the boxes are `cfg(unix)`; `Broker::control` reads
   `uid` with no effect where the OS is not unix.

## Prove

```sh
cargo test -p pod-broker --all-features --test boxes
RUSTFLAGS="-D warnings" cargo check -p pod-broker -p pod-hostprobe --all-targets --all-features --target x86_64-pc-windows-gnu
```

## Done

2026-12-10. The test `a_box_of_another_uid_is_refused_at_its_remove`
fails before the fix where the broker runs as uid 1001, and passes after it
as uid 0. The check of the two crates for `x86_64-pc-windows-gnu` with
`-D warnings` passes. The proof of the whole workspace on Windows and macOS
is the job `check-os` of `ci` on the commit that holds this entry.

# T-4381: `deny` fails: `p521` 0.14.0 is yanked and its ECDSA signer can leak the private key (RUSTSEC-2026-0662)

**Source:** the `deny` run 48471405855 on `main` (`235510c3`)
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`cargo deny --locked check advisories` fails with RUSTSEC-2026-0662 and
`error[yanked]` for `p521` 0.14.0: its ECDSA signer can leak the private key
when it signs through the digest or prehash APIs. `Cargo.lock` and
`fuzz/Cargo.lock` hold 0.14.0; `russh` (`pod-devtunnel`,
`pod-services-watch`) and `ssh-key` take it. The release binaries come from
these lock files.

## Premise

- The advisory names 0.14.0-rc.15 and 0.14.0; 0.14.1 fixes it. The line
  0.13.3 of the lock file is not named.

## Approach

Move `p521` 0.14.0 to 0.14.1 in both lock files with
`cargo update -p p521@0.14.0 --precise 0.14.1` and
`cargo update --manifest-path fuzz/Cargo.toml -p p521 --precise 0.14.1`.
Change no other crate. Name the change in the notes of `v0.93.0`.

## Prove

```sh
cargo deny --locked check advisories
```

## Done

2026-12-10. Both lock files hold `p521` 0.14.1; no other crate moved. The
proof is the `deny` run of the push of the commit that holds this entry.

# T-4395: A shared `CARGO_TARGET_DIR` of `scripts/agent/check.sh` grows with each tree, and the test build fails with `No space left on device`

**Source:** the checks of several trees on the test machine `eph-12091109-87d2`
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

On the test machine `eph-12091109-87d2` the target `/srv/tgt-round5` reached
75 GB after the checks of several trees with different lock files (arti 0.48
and 0.49, ed25519-dalek 2 and 3). The pool of the machine filled twice, and
the test step failed with ENOSPC (os error 28) at the archive of an rlib.

## Premise

- The `stale-target` step (`scripts/agent/stale_target.py`) removes the units
  whose dep-info names another checkout, and it touches the files that
  another checkout changed. It does not remove a unit that an older tree or
  an older lock file built in the same checkout path: its hash differs, so
  cargo never reuses it, and nothing deletes it. `debug/deps`,
  `debug/build`, `debug/.fingerprint` and `debug/incremental` grow with each
  such tree.
- The mtime of a file that cargo reuses does not change. A rule by mtime
  can remove a file that the build needs, so it is not safe.

## Approach

Before the build, `scripts/agent/check.sh` measures the target with
`du -sk`. When it is above `POD_CHECK_TARGET_MAX_GB` (default 40), it prints
one line and removes `debug` and `*/debug` of the target. Cargo builds the
units again. `.check.lock` stays, because it is in the target directory and
not in a profile directory.

## Prove

```sh
sh -n scripts/agent/check.sh
POD_CHECK_TARGET_MAX_GB=0 sh scripts/agent/check.sh notest
```

## Done

2026-12-10. `scripts/agent/check.sh` removes the debug profiles of the target
above the bound before the stale-target step. `sh -n` passes; shellcheck is
not installed on the host that made the change.

# T-4515: Dependabot updates: `windows-sys` 0.101, and the minor and patch group with `tar` 0.4.47 and OpenSSL 4.1

**Source:** PodUtils/podcrates#345, #346, #349 and #353 (Dependabot; #353 replaces #349)
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

#345 moves `windows-sys` from 0.61 to 0.101 in six crates. #349 moves 13 crates (`tokio`, `tracing`, `tar`, `openssl`,
`openssl-sys`, `rustls`, `noq`, `noq-proto`, `ml-kem`, `rcgen`, `socket2`, `iroh-dns`, `indexmap`). #346 moves
`env_logger` from 0.10 to 0.11 in `vendor/h2`. The checks of #346 and #349 fail for reasons of their own.

## Premise

- Read: the lock diff of each pull request. #345 also moves crates of other parties from `windows-sys` 0.61 back to
  0.59. #349 moves `derive-deftly-macros` from `indexmap` 2 back to 1.9.3.
- Read: the source of `tar` 0.4.46 and 0.4.47. The new release refuses a PAX global header between an extension header
  and its member. Other readers apply the extension to the member after it, so one member had two names.
- Read: `openssl-sys` 0.9.119 asks for `openssl-src` `^400.0.1`. Thus the update moves OpenSSL from 3.6.3 to 4.1.0
  (`pod-gsr` only).
- Read: `h2` 0.4.21, the last release, asks for `env_logger` `^0.10`. `vendor/h2` must be the crate of upstream plus
  its patches (`scripts/check-vendor.py`).

## Approach

1. #345: change the range in the six crates. Move only the crates of the workspace in both lock files.
2. #349: apply its lock diff and keep `indexmap` 2 for `derive-deftly-macros`. Move the same crates of
   `fuzz/Cargo.lock`.
3. Keep `rustls` at 0.23.48 (T-4516). The stand-in of `pod-cloudflare` names its provider, because 0.23.49 deprecates
   `ServerConfig::builder`.
4. `pod-extract` refuses the global header with its own named refusal, before the `tar` reader fails with an I/O error.
5. `pod-gsr`: its version test and its README name OpenSSL 4.
6. #346: do not take it. It waits for a release of `h2` with the new range.

## Prove

```sh
cargo test -p pod-extract -p pod-cloudflare -p pod-gsr -p pod-iroh -p pod-relay-serve -p pod-quic --all-features
cargo deny check
```

## Done

2026-12-23, `bbc5591f` (pull request #345), `2fbfc6aa` and `f4085486` (pull request #349). Release `v0.96.0`.

- `cargo test --locked --workspace --all-features` on a leased host: 707 test programs, 8574 tests pass. Three tests
  of `pod-proxy` that need a silent address pass in a network namespace.
- `a_global_header_between_an_extension_and_its_member_is_refused` (`crates/pod-extract/src/pax/tests.rs`): a PAX
  header, a GNU long name and a GNU long link, in both passes.
- `one_megabyte_crosses_the_relay` and `different_secrets_fail_the_handshake` (`crates/pod-gsr/tests/loopback.rs`) pass
  on OpenSSL 4.1.0. The live test against a peer of another party did not run.
- `cargo check --workspace --all-targets --all-features` passes on Windows, with no `pod-gsr` and no `static-probe`.
- `cargo deny check` passes. #346 stays open.
- `libc` 0.2.192 of #353 came after the test run. It comes with the next group.

# T-4516: `rustls` 0.23.49 changes the key exchange groups on the wire: choose the groups before the update

**Source:** PodUtils/podcrates#349 (Dependabot); the lease run of T-4515.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`rustls` 0.23.49 is a patch release that changes two defaults of TLS 1.3:

- A server takes the group that `rustls` ranks first (post-quantum, then P-384, P-521 and X448, then the others). It
  took the first group of the client before. A client with an X25519 share gets a HelloRetryRequest for P-384, so each
  such handshake costs one more round trip.
- A client sends a share of its first post-quantum group and of its first classical group. With the defaults of
  aws-lc-rs these are `X25519MLKEM768` and P-384. `ClientConfig::kx_selector` sets the shares.

Five tests of `pod-tls` fail with it: three of `tests/tls_hybrid.rs` and two of `tests/tls_resume.rs`.

## Premise

- Read: the release notes of `rustls` 0.23.49 and the diff of its source to 0.23.48.
- Measured: with 0.23.49, a server of `pod-tls` with the pure provider and a client with the ring provider take
  `secp384r1` with `FullWithHelloRetryRequest`. With 0.23.48 they take X25519 with no retry.
- 0.23.49 has no security fix. It takes back a check of the second ClientHello (since 0.23.45) that refused a hello
  with no `pre_shared_key`.
- A consumer has its own `Cargo.lock`. An update of that lock can take 0.23.49.

## Approach

1. Choose the groups of a server and the shares of a client. Look at the hello that `pod-cover` and `pod-warp` copy.
2. Set them in `pod-tls` (the groups of the provider, `kx_selector`), so that a release of `rustls` does not change them.
3. Move `rustls` in both lock files.

## Prove

```sh
cargo test -p pod-tls --all-features --test tls_hybrid --test tls_resume
```

# T-4518: `cloud-setup.sh`: hold the pins of zig and cargo-zigbuild, and fail when a requested tool is missing (GitHub #340)

**Source:** GitHub #340.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`scripts/cloud-setup.sh` can end with exit 0 and the line "ready" on a host that does not have the requested tools:

- It skips zig when a command `zig` exists, and `cargo-zigbuild` when its `--version` succeeds. It does not compare
  the version with the pin (`ZIG_VERSION`, `ZIGBUILD_VERSION`).
- With `--dev-tools`, a failed `apt-get install`, a host with no `apt-get` and a user with no root each give a message only.
- `scripts/session-start.sh` looks for `cargo` and `zig` only. It tells the session to run the setup.

## Premise

- Read: GitHub #340 (its text is from the source at `af966f4d`), and both scripts. Each claim is correct.
- PodUtils/static-pkgs#32 has the published tools and the move of the pins. It is not a part of this entry.

## Approach

1. Compare the version of zig and of `cargo-zigbuild` with the version in effect, also when a variable changes it. When
   it differs, put the pinned tool first on the path of the project.
2. After `--dev-tools`, look for each requested tool. When one is missing, name it and exit with a code that is not 0.
3. After the setup, verify the components and the targets of Rust and each tool.
4. Add a small build as an option. A session start does not run the release gate.
5. Keep the start of a session apart from the result of the setup, and from the cleanup of a host.

## Prove

```sh
sh scripts/agent/check.sh notest
```

The tests have these cases: no tool, a correct tool, a wrong version, a failed download, no root and a failed
installation. A second run of a good setup changes nothing.

# T-4519: `pod-todo`: a pull request that GitHub deleted has a line in the list of the numbers

**Source:** `record-issues.yml`, red since 2026-12-20; the deleted issues of 2026-12-23.
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

GitHub answers 404 for the pull request #256. `TODO/github.txt` has no form for it: `pod-todo` and
`scripts/check-github-numbers.py` take `deleted` for an issue only.

## Premise

- Measured: the API gives 404 for #256, and gives its comments. The work of #256 is on `main` in `f9abd7bb` (T-802).

## Approach

Take `NUMBER pull deleted` in both readers. The number stays in the line of the pull requests.

## Prove

```sh
cargo test -p pod-todo
python3 scripts/check-github-numbers.py
```

## Done

2026-12-23, `f157b069`. `a_deleted_issue_is_listed_and_its_row_must_say_so`
(`crates/pod-todo/src/github.rs`) has a deleted pull request. `scripts/check-github-numbers.py` takes `256 pull deleted`.

# T-4537: Tests that take a Unix system for granted fail on Windows, and a Windows machine with no tools of Microsoft runs the tests

**Source:** the nightly run 51759701831 at `4cc78b26`, the jobs `test (windows-2025)` and `test (windows-11-arm)`; the first run on a Windows Server 2022.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** partial

## Problem

- `pod-session` `tests/shell_record.rs`: `/srv/work` is not an absolute path on Windows. Five tests fail.
- `pod-session` `cause.rs`: the code 104 is the reset of Linux alone. The test fails on Windows and macOS.
- `pod-relay` `tests/cleartext_tried.rs`: the stand-in closes with the body of the mint unread. Windows resets the
  connection and drops the reply.
- `pod-relay` `tests/forward_plain.rs`: Windows refuses a connect to a dead port after 2 s, and the staggered open starts
  the next host after 2 s (`STAGGER`). The test needs the refusal first. A dead port is also let go before its use.
- `pod-relay-serve` `tests/ssh_reverse_queue.rs`: `a_slow_reader_ends_only_its_own_session` fails 4 of 21 runs on Windows.
  It allows one loss of the link, and the call C2432 allows two. The small buffers of the loopback of Windows show it.

## Premise

- Read: the logs of the two jobs. Each failure of `pod-session` is the same with `x86_64-pc-windows-gnu`.
- Measured: with an import library of zig's dlltool and the linker of GCC, 3 of 7 test programs stop with 0xc0000005.
  With `w64devkit` alone, a probe of C, `raw-dylib`, sockets, an unwind and a process passes.

## Approach

1. The tests give a path on a drive, and the code and the words of `pod_testkit::os::RESET`.
2. The stand-in reads the body. The dead ports stay held (`pod_testkit::refused`), and the hosts go one at a time.
   The test of the slow reader takes one or two losses, each with its resume and its line of the relay.
3. `docs/development.md` says how to run the tests with `w64devkit`.
4. New tests of `pod-core` on Windows: `Mode::Keep` with an access list, a path past 260 characters, an open reader.

## Prove

```sh
cargo test -p pod-session -p pod-core --all-features
cargo test -p pod-relay --all-features --test cleartext_tried --test forward_plain
```

## Done

2027-01-01 (partial), commit `49ee07a72`: a helper of the file tests builds on Unix only, and the test checks for Windows and Apple pass with no warning. What is open: the tests on Windows and macOS.

# T-4539: The nightly is red for tests that measure the speed of an emulator or need 127.0.0.2

**Source:** the nightly run 51759701831 at `4cc78b26`, the jobs `cross` of loongarch64, powerpc64le and riscv64gc, and `test (macos-15)`.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** partial

## Problem

- `eight_sessions_of_one_process_share_one_connection_to_the_daemon`: 64 MiB in all within 60 s, in an emulator. With more
  time, the pool opened a second connection: a CONNECT waited behind the bytes of the other sessions for more than 2 s.
- `the_pinned_server_opens_with_tls12`: a TLS handshake within the 500 ms that the test of a silent server needs.
- `the_first_dial_follows_the_data_path`: macOS has no 127.0.0.2.
- In the run 51873283893 at `06dd66fc`, on arm, armv7 and powerpc64le: two tests of `pod-portal` read `/proc/PID/environ`, which
  is the one of qemu-user; `a_session_that_the_role_closes_at_its_byte_cap_is_named_in_the_nodes_journal` and
  `a_slow_operator_meets_the_bound_and_the_nodes_other_session_goes_on` end at a guard of 80 s and of 20 s; and
  `a_published_queue_is_used_past_the_buffer_and_never_passed` needs a stand-in that is slower than the two ends. On aarch64 and
  riscv64 `sixteen_uploads_at_once_to_one_node_lose_no_link` fails: T-4591.

## Premise

- Read: the logs. Eleven of the twelve tests of `ssh_h2` pass there, and the binary ends in 63 to 73 s.
- Measured under qemu after the change: `proxy` of `pod-rdcleanpath` on riscv64 passes 3 runs of 3.

## Approach

1. The bound of the echo guards a hang: `pod_testkit::host::scaled`. The bytes start once each of the eight sessions is open.
2. Only the silent server has 500 ms. Each other open has 30 s.
3. A host that cannot bind 127.0.0.2 skips the test, as `pod-proxy` `tests/screen.rs` does.
4. In an emulator the two guards scale, the stand-in gives 2 MiB a second, and the tests do not read the `environ` of qemu.
   The slow operator reads ten times slower until the relay ends its session.

## Prove

```sh
cargo test -p pod-relay-serve --all-features --test ssh_h2
cargo test -p pod-rdcleanpath --all-features --test proxy
cargo test -p pod-relay --all-features --test forward_plain
```

# T-4545: Ten tests of `pod-relay-serve` need a umask of 0022

**Source:** the tests on a Linux guest whose umask is 0002.
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

The tests write a list of keys with `std::fs::write`. With a umask of 0002 the group can change the file, and the relay refuses
it, as it must. The tests of `src/ssh/keys/net.rs`, `src/ssh/meet.rs`, `src/bin/podrelay/state.rs`, `meet_iroh`, `nets`,
`ssh_keys`, `ssh_net` and `ssh_usage` fail then.

## Premise

- Measured: ten tests in seven targets fail with 0002. Two tests of `pod-core` had the same fault, and set the mode 0644 now.

## Approach

One helper of `pod-testkit` that writes a file with the mode 0644, and its use in each of these tests and in `pod-core`.

## Prove

```sh
(umask 0002 && cargo test -p pod-relay-serve -p pod-core --all-features)
```

# T-4580: Five tests fail in a guest whose network answers each name and each address

**Source:** the complete check of v0.98.1 on a guest of the fleet, 2026-12-26.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

The complete check is red on such a host with no fault of the code, so its result depends on the machine:

- `each_source_of_a_name_that_does_not_resolve_has_a_kind` (`pod-dns`) needs a name that does not resolve.
- `a_silent_first_address_does_not_hold_the_dial`, `dial_addrs_races_the_addresses_of_a_direct_dial` and
  `a_silent_address_does_not_hold_the_dial` (`pod-proxy`) need an address that gives no connection.
- `ipv6_only` (`pod-lab`) needs a dummy device in the kernel.

## Premise

- Measured: the guest gives `198.18.0.x` for each name under `.test`, and no address for a name under `.invalid`. A connection to
  `192.0.2.1` gets through there.
- Measured: a plain container of the fleet answers `RTM_NEWLINK` of a dummy device with `EOPNOTSUPP`, with each allocator.

## Approach

- The names of the `pod-dns` test are under `.invalid`.
- `pod_testkit::need_silent!(ADDR)` skips a test, with its reason, when a connection to ADDR gets through.
- `ipv6_only` skips when the refusal of the lab names the dummy device and `EOPNOTSUPP`.

## Prove

```sh
cargo test -p pod-dns --all-features --test doh_json
cargo test -p pod-proxy --all-features --test dial_race --test dialer --test egress
cargo test -p pod-lab --test lab
```

# T-4587: `pod-services`: the facts of seven outside services moved

**Source:** `services.yml`, run 52269559543, 2026-12-28.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

The run is red: 15 watches moved or failed. Most of them are facts of a service that changed at its source.

## Premise

Read at each source on 2026-12-29:

- `ajam-ts-relay`: the contract `2026-12-25-r2`, its length and its SHA-256.
- `noslol-nostr`: the `software` of the relay. `github-actions-runner`: v2.339.1; the runner of before is older than 30 days.
- `hostc`: the protocol version 7, and 2,000 public WebSocket connections for each tunnel.
- `microsoft-devtunnel`: upstream took its own SSH crate in place of russh. The user and the authentication are the same.
- `syncthing-relay`: two relays are gone. `tox-tcp-relay`: one node has no TCP port, and the list has no new node on port 443.
- Not read: what the contract r2 changes against r1.

## Approach

The files of `crates/pod-services/services/`, the generated files of `pod-relay-core`, the README and the tests have the new facts.
A change of the lists of `syncthing-relay` and `tox-tcp-relay` can give two ends of different versions another first relay.

## Prove

```sh
cargo test -p pod-services -p pod-relay-core --all-features
gh workflow run services.yml --ref main
```

# T-4588: `pod-release`: the manifest `podos-artifact-2` of the podos kernels

**Source:** `services.yml`, run 52269559543, 2026-12-28: the watch of `podos-kernels`.
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`podos-20261226-54e6f35` is the newest release. `pod-services` and `pod-release` stay at `podos-20261209-20df62d`.

## Premise

Read at the release on 2026-12-29:

- The schema of its manifests is `podos-artifact-2`. `crates/pod-release/src/manifest.rs` accepts `podos-artifact-1` alone.
- The kernel `uml` is gone. The notes of the release name `uml-smp` with `seccomp=never` in its place.
- The `abi` goes from 5 to 9, and Linux from 7.3 to 7.4.0. `crates/pod-services/tests/podos.rs` pins the release of before.

## Approach

1. Read the schema `podos-artifact-2` beside the one of before, with a manifest of the release as a vector.
2. Move the facts of `podos-kernels`, the test and the row of the README.
3. Tell podvm, which takes `uml-linux` from here.

## Prove

```sh
cargo test -p pod-release -p pod-services --all-features
```

## Done

2026-12-29, commits `dc366ce8b` and `09283195c`. Tests: `reads_the_uml_smp_manifest_of_linux_7_4`, `the_kernels_of_podos_are_of_one_release`, `native_kernels_and_agent_box_are_pinned`. The plant `release-t2279-manifest-role-any` is caught. podvm gets the change with `docs/releases/v0.100.0.md`.

# T-4589: `pod-services`: a piping server that its owner suspended, and a domain that ends on 2027-01-17

**Source:** `services.yml`, run 52269559543, 2026-12-28.
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** partial

## Problem

Two watches stay red with no change here: `onrender-piping` and `openbare-xyz`.

## Premise

- Measured on 2026-12-29, three times: `onrender-piping` answers `503` with the words that its owner suspended it.
- Read by RDAP on 2026-12-29: `openbare.xyz` ends on 2027-01-17.

## Approach

1. Remove `onrender-piping` from `pod-services`, from the list of `pod-piping`, from the tests and from the README, when it answers
   `503` in the next two runs too.
2. Remove `openbare-xyz` when the domain is not renewed on 2027-01-17. T-200 asks for another node.

## Prove

```sh
cargo test -p pod-services -p pod-piping --all-features
```

## Done

2026-12-29 (partial): `onrender-piping` answered `503` in the next runs too and is removed (step 1). Test: `the_piping_servers_come_in_their_order`.

What is open: step 2, on 2027-01-17.

2027-01-01 (partial), commit `5147f9e70`: a domain of another party that ends names the party. What is open: step 2, on 2027-01-17.

# T-4590: `pod-devtunnel`: upstream opens `forwarded-tcpip` for a port that the host announces

**Source:** the read of T-4587, 2026-12-29.
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`pod-devtunnel` opens `direct-tcpip` alone. The client of upstream opens `forwarded-tcpip` for a port that the host announced, and
goes to `direct-tcpip` after a wait of 5 s. A host that takes only the first form refuses our channel.

## Premise

- Read: `rs/src/connections/relay_tunnel_client.rs` of `microsoft/dev-tunnels` at `1af23949`, `open_port_channel`.
- Not measured: whether a host of today still takes `direct-tcpip`. T-386 (the live run) waits for a tunnel of the owner.

## Approach

Read the announced ports, open `forwarded-tcpip` for one of them, and keep `direct-tcpip` for each other port.

## Prove

```sh
cargo test -p pod-devtunnel --all-features
```

# T-4591: `nightly.yml`: tests of the reverse road and of `pod-offline` that an emulator makes red, and three jobs at their time limit

**Source:** `nightly.yml`, run 52269904666, 2026-12-28, at `94f32ef0`.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

These failures stay after the repairs of T-4537, T-4539, T-4540 and T-4541:

- riscv64: `a_code_pairs_two_identities` of `pod-offline`; two tests of `crates/pod-relay-serve/tests/ssh_reverse_silent.rs`;
  `a_stream_past_the_byte_cap` of `crates/pod-relay-serve/tests/ssh_reverse_relays.rs`, which also stands still on arm and armv7.
- aarch64 and riscv64: `sixteen_uploads_at_once_to_one_node_lose_no_link`. The run of 2026-12-27 has two more: an old end with a new
  one, and the setting that says how often a side reads.
- `macos-15-intel` ends at 60 minutes, aarch64 and loongarch64 at 90 minutes, each with output until the end.

## Premise

- Read: the test of `pod-offline` took 951 s, and its offer lives for 600 s.
- Read: the tests of the silent relay end a link after 3 s with no word. An emulator can be silent for so long.
- Not known: why the stream past the cap never moves on arm and armv7. It can be a fault of the code.

## Approach

1. The stream past the cap first: run it on an emulator with the lines of the relay, and find the cause before a limit moves.
2. A fixed clock for the test of `pod-offline`. `pod_testkit::host::scaled` for the limits of the silent relay.
3. More shards for the three jobs.

## Prove

```sh
cargo test -p pod-offline --all-features --test pairing
cargo test -p pod-relay-serve --all-features --test ssh_reverse_silent --test ssh_reverse_relays
gh workflow run nightly.yml --ref main
```

## Correction

2026-12-29: the stream past the cap does not stand still for ever on arm and armv7. It had no byte for 30 s after about 20 MiB, lost its
link, resumed and came back whole. The test failed because the new link carried the rest under the cap, with no move. On riscv64 the
test met its limit of 180 s, and the log does not say where. The native i686 job of the same run passed. T-4595 has a cause that fits.

## Done

2026-12-29 (partial), commits `c8c635e9c`, `3fd597bbd`, `35bdef273` and `0cd57a8b0`. The repairs of the tests passed on emulators of arm, armv7, i686, aarch64 and riscv64, and the native check passes. Tests: `a_code_pairs_two_identities`, `a_stream_past_the_byte_cap`, `sixteen_uploads_at_once_to_one_node_lose_no_link`. The causes: the limits of the tests, the life of the offer under a slow emulator, and uploads that one task polled. T-4646 is the fault of the relay that these runs found.

What is open: the split of the jobs `aarch64`, `loongarch64` and `macos-15-intel` at their time limit, and a `nightly.yml` run that shows the result.

2027-01-01 (partial), commits `c95b590da`, `0dd9a744f`, `b1e78b5ff` and `dc63021e7`: tests that an emulator cannot run say so, and the bounds that guard a hang fit an emulator. What is open: a `nightly.yml` run that is green.

2027-01-01 (partial), commit `65080774b`: the wrong token of the stop test is never the right one (400 runs with new tokens,
0 red). The tests that stay red have entries: T-4718, T-4719 and T-4720.

# T-4592: `upstream.yml`: nine crates whose source has new commits

**Source:** `upstream.yml`, run 52306865395, 2026-12-28.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

The sources of `pod-core`, `pod-cover`, `pod-derp`, `pod-gsr`, `pod-identity`, `pod-relay`, `pod-relay-core`, `pod-relay-serve` and
`pod-warp` have new commits. Most of them are in podssh, one is in podnet and one in gsocket. A fix there can be missing here.

## Premise

Read in the run: 26 changed blocks, 8 of them of `pod-relay-serve` and 1 of `pod-warp`.

## Approach

After the releases `v1.1.0-beta.4` of podssh and `v0.4.0-beta.31` of podnet, read each changed block. Port each fix, then move the pin
in `SOURCES` of the crate.

## Prove

```sh
python3 -I scripts/check-sources.py
```

## Done

2027-01-01 (partial), commits `75d266663`, `3a457a86e`, `aedb24cce`, `2cf698b2f` and `d19bcf333`. The port policy applies to trace and link targets, and the consumer files of `pod-cover`, `pod-derp`, `pod-gsr`, `pod-identity`, `pod-relay`, `pod-relay-core`, `pod-relay-serve`, `pod-warp` and of the policy of the net are reviewed. What is open: the blocks of `pod-core`, and a green run of `upstream.yml`.

# T-4617: Two tests fail on a guest: a socket name that is not UTF-8, and a wait that ends a part of a tick early

**Source:** the full check of v0.99.0 on a guest, 2026-12-29.
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** partial

## Problem

`the_old_server_serves_again_when_the_new_one_dies` of `pod-portal` and
`a_call_with_no_answer_ends_at_its_bound_and_the_next_call_syncs_again` of `pod-qga` fail with no fault of a crate.

## Premise

- Measured on two guests: `/proc/net/unix` has a datagram socket of another program whose name has bytes that are not UTF-8. The first
  test read the table as text: `stream did not contain valid UTF-8`.
- Measured: a wait of 300 ms ended after 299.81 ms one time. 60 more runs on a second guest passed. The kernel has 100 ticks a second.
- Read: both tests and `pod-qga` are as in v0.98.1.

## Approach

The first test takes the table as bytes. The second one allows one tick.

## Prove

```sh
cargo test -p pod-portal --all-features --test replace
cargo test -p pod-qga --all-features --test faults
```

# T-4655: `pod-release`: a rollback refuses the binary that an update of the umask 0002 kept

**Source:** podnet, the check of its published `v0.4.0-beta.31`, 2026-12-29. The record of podnet has it as its entry 1054.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A user with the umask 0002 has a binary of mode 775. An update keeps it with that mode, and the rollback refuses it: "changed after its trial
run". Nobody changed it. The words name a wrong cause and no way out, and the way back fails when it is needed.

## Premise

- Measured by podnet on two hosts: mode 775 is refused, 755 and 700 work, and `chmod go-w` on the kept file helps.
- Read: `keep` made a hard link, which has the mode of the binary. `Written::still` had one text for four causes, and looked only after the run.

## Approach

1. `keep` and `rollback` keep a file with no write of the group and of others. When the binary has such a write, the kept file is a copy: a
   link has the mode of the binary in place, which must stay when the update stops.
2. `rollback` refuses a kept file that others can write before it runs, with the mode and `chmod go-w PATH`. A symlink and a file of another
   user have their own words. "changed after its trial run" is for another file at the path only.
3. `fallback` gives a supervisor no kept file that `rollback` refuses.

## Prove

```sh
cargo test -p pod-release --lib keep::
sh scripts/plant-each.sh release-t4655-a-kept-file-that-others-write
```

## Done

2026-12-30, in the commit that names T-4655. `a_binary_of_the_umask_0002_goes_back_and_forward`, `a_rollback_keeps_a_binary_that_only_this_user_can_write`,
`a_kept_binary_that_others_can_write_is_refused_with_the_way_out` and `a_kept_symlink_is_refused_with_its_cause` fail with the code of v0.99.0. A binary that v0.99.0 kept has the old mode: the first
rollback after the take is refused with the new words.

# T-4659: `plants.yml`: shard 0 of 8 runs over 90 minutes

**Source:** the coordinator, 2026-12-31.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Shard 0 of 8 of `plants` ran over 90 minutes.

## Premise

- Read: run 52840708470 of 2026-12-30.

## Approach

Find the slow plants of the shard, and make the shards hold their limit.

A repair is being finished on a local branch, not merged.

## Prove

```sh
gh run view 52840708470 -R PodUtils/podcrates
gh workflow run plants.yml -R PodUtils/podcrates
```

## Done

2027-01-01, commit `22f96efaa`. The shards are balanced by the measured time of each group (`scripts/plant-shard.py`). The run 53002063412 of `plants.yml` passed its eight shards; the longest took 63 minutes.

# T-4660: The plant `netstack-mark-has-no-fence` is not caught on some processors

**Source:** the coordinator, 2026-12-31.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The plant `netstack-mark-has-no-fence` of T-4577 is not caught on some processors.

## Premise

- Read: the Correction of T-4577 names two kinds of processor, and the change of the test.

## Approach

Give the fence a proof that does not hang on the processor.

A repair is being finished on a local branch, not merged.

## Prove

```sh
sh scripts/plant-each.sh netstack-mark-has-no-fence
```

## Done

2027-01-01, commit `548e006ec`. The plant runs with a fixed schedule of Miri: 20 of 20 runs caught it, and the control passed. The run 53002063412 of `plants.yml` passed (`scripts/plant-shard.py`).

# T-4661: The nightly part for loongarch64 runs out of disk

**Source:** the coordinator, 2026-12-31.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The part of `nightly.yml` for loongarch64 ran out of disk.

## Premise

- Read: run 52752939236.

## Approach

Free disk before the build, or split the part.

A repair is being finished on a local branch, not merged.

## Prove

```sh
gh run view 52752939236 -R PodUtils/podcrates
gh workflow run nightly.yml -R PodUtils/podcrates
```

## Done

2027-01-01, commits `917af3455`, `ef767a79d`, `7faaf773c`, `a761e1f7b` and `aef53efa6`. Each test is packed when its build ends (`scripts/ci/test-cross-pack.py`). In the run 53002067928 of `nightly.yml` the build for loongarch64 passed in 18 minutes, and both parts of the tests ran to their ends with no fault of the disk. The failed tests of those parts are of an emulator (T-4591).

# T-4662: `pod-release`: a test of the kept binary fails at times with "Text file busy"

**Source:** the coordinator, 2026-12-31.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The test `keep::tests::a_kept_binary_that_others_can_write_is_refused_with_the_way_out` failed one time with "Text file busy".

## Premise

- Read: run 52746648180. The second try was green.
- Not measured: a repeat in a loop.

## Approach

Reproduce it in a loop, find the race and fix the cause (`docs/development.md`, "Random failures").

A repair is being finished on a local branch, not merged.

## Prove

```sh
cargo test -p pod-release --all-features --lib keep::tests
```

## Done

2027-01-01, commits `2cb345d22` and `1ca56c796`. Both selected sets reproduced the busy file and passed 200 runs each. Test: `keep::tests::rollback_needs_a_kept_binary_that_runs`. On Linux, at the code of `cd1625c49`, the command of the Prove passes.

# T-4669: A test helper compiles without the features that it needs

**Source:** the coordinator, 2026-12-31.
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A test helper of `pod-core`, of `pod-devtunnel` and of `pod-offline` did not say which features it needs, so a lint of some sets of features failed.

## Premise

- Measured: four strict lint checks failed.

## Approach

Give each helper and each test target its features.

## Prove

```sh
cargo test -p pod-core -p pod-devtunnel -p pod-offline --all-features
```

## Done

2027-01-01, commit `dd4f8344d`. The four lint checks passed two times with the gates. On Linux, at the code of `cd1625c49`, the tests of the Prove pass.

# T-4670: The documents of the crates of the relay against their code

**Source:** the coordinator, 2026-12-31.
**Category:** docs
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The READMEs of `pod-session`, `pod-e2e`, `pod-relay`, `pod-relay-serve`, `pod-derp`, `pod-iroh` and `pod-ways`, `docs/wire.md` and `docs/design.md` said things that the code does not do, and left out things that it does.

## Premise

- Read: each page against its code.

## Approach

Correct each page. Move the build and release sections of `docs/design.md` to `docs/design-build.md`.

## Prove

```sh
python3 -I scripts/check-design-paths.py
python3 -I scripts/check-size.py
```

## Done

2027-01-01, commits `614ddec99` to `37fe8cef3`. The commands of the Prove pass on the tree of the release.

# T-4675: The start of each program: a small command builds only its own arguments

**Source:** podnet, 2026-12-31.
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A program of PodUtils starts for each login, each check and each copy. A start that builds the parser of all commands with their help texts costs time.

## Premise

- Measured by podnet on its own program: 61 ms for a start, 42 ms of them the parser of all commands; 19 ms after it built the named command only.
- Not measured for the programs of podcrates with this change.

## Approach

Measure each program, build the parser of the named command only, and hold each help text, refusal and exit code the same. The five derive programs (`podportal`, `podrelay`, `podlab`, `pod-release`, `pod-trial`) build the arguments of the selected command alone. A command with an ID that a global option has stays eager.

## Prove

```sh
cargo test -p pod-manual --all-features
```

## Done

2027-01-01, commits `92c11edd7`, `2757a4b97`, `a93ebd3cb`, `2fe6fc45e`, `266e8ba3a`, `d7c98b933` and `94f97a02e`. Median time
saved at a start on x86_64 musl: `podportal` 79.7 us, `podrelay` 142.7 us, `podlab` 53.5 us, `pod-release` 23.8 us,
`pod-trial` 12.1 us (a second reading: 96.4, 172.1, 49.8, 21.8 and 23.5 us). A wrong flag takes longer in four of the five.
With 1000 arguments of 1 KiB, `pod-release` takes 2 MiB more memory. 963 command lines gave the same exit status and output
as the build before; six crate suites passed 981 tests, 19 ignored. Windows, macOS and aarch64 ran no program of these.

# T-4701: `pod-services-watch`: a silent STUN server and a resolver with no connection are no answer

**Source:** the scheduled runs of `services.yml`.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A watch took a STUN server that said nothing, and a resolver whose connect met its limit, for a failure of the service and not for no answer (call C153).

## Premise

- Read: `crates/pod-services-watch/src/stun.rs` and `dns.rs`.

## Approach

Give both as no answer.

## Prove

```sh
cargo test -p pod-services-watch --all-features
```

## Done

2027-01-01, commit `595d1a620`. Tests: `a_silent_stun_server_is_no_answer`, `a_resolver_with_no_connection_is_no_answer`. On Linux, at the code of `cd1625c49`, the tests of the Prove pass.

# T-4702: `live.yml`: one failed step stops the later ones, and the transit test fails on a 429 of the relay

**Source:** `live.yml`, run 52932992916, 2026-12-31.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

A step of `live.yml` that failed on a service of another party stopped each later step. The transit test failed when the public relay answered 429.

## Premise

- Read: the log of the run.

## Approach

Run each step after a failed one. Wait out a 429 of the relay a few times, and say in the run that the other party limits it.

## Prove

```sh
gh workflow run live.yml -R PodUtils/podcrates
```

## Done

2027-01-01 (partial), commit `fef10cda2`. Run 53205181603: each later step ran, and the transit test passed. An ntfy server that refuses for its own limit is no failure now, while one server pairs. Run 53222940571: the ntfy step passed, and OpenTunnel answered 503 (busy); its test now waits for it four times and then says so. The step ends there too: its second run, which must fail, says nothing when no tunnel was made (run 53234719583). What is open: a green run of `live.yml` with both, and with T-4737.

# T-4703: `pod-ways`: the offsets of the continuity test do not fit a 32-bit target

**Source:** `nightly.yml`, run 53002067928, 2026-12-31.
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** partial

## Problem

The test computed an offset as a product that is past a `usize` of 32 bits.

## Premise

- Read: `crates/pod-ways/tests/continuity.rs`.

## Approach

Compute the offset in `u64`.

## Prove

```sh
gh workflow run nightly.yml -R PodUtils/podcrates
```

## Done

2027-01-01 (partial), commit `f1346fbc8`. The test passes on 64 bits. What is open: the jobs of the 32-bit targets of a `nightly.yml` run.

# T-4704: The updates of Dependabot of 2026-12-31: `tokio`, three more crates and TruffleHog

**Source:** the pull requests #365 and #366.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Dependabot held updates of the dependencies and of the scanner of credentials.

## Premise

- Read: the two pull requests.

## Approach

Take `tokio` 1.55.1, `async-trait` 0.1.95, `curve25519-dalek` 5.1.1, `flate2` 1.2.0 and TruffleHog 3.101.0.

## Prove

```sh
cargo test --locked --workspace --all-features
```

## Done

2027-01-01, commits `abd657cea` and `fad5978bf`. The command of the Prove passes in the full check of the release commit.

# T-4706: CI: one script builds and checks the programs of a release, and aarch64 runs on arm64 before the tag

**Source:** the red runs of 2026-12-31.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

`ci.yml` and `release.yml` build the programs of a release in two ways, so a fault can show after the tag only. An emulator runs the aarch64 tests.

## Premise

- Measured: on a real arm64 runner 158 tests of `pod-portal` and `pod-alloc` and 730 of `pod-session` and `pod-relay-serve` passed, and the six programs start.
- Not run: the changed workflows.

## Approach

One new script (release-programs.sh in scripts/ci) for both workflows; `release.yml` starts each aarch64 program on arm64 before the tag; the aarch64 tests of `nightly.yml` run on arm64. The work is in `v0.103.0`. No runner ran the changed workflows.

## Prove

```sh
python3 -I scripts/check-workflows.py
gh workflow run nightly.yml --ref main
```

## Done

2027-01-01 (partial), commits `b35be2a65`, `d8f248d49` and `a0f97c038`: one script for `ci.yml` and `release.yml`, the
start of each aarch64 program on arm64 in `release.yml`, and the aarch64 tests of `nightly.yml` on arm64. `ci.yml`
(run 53201738101) and `release.yml` (run 53212280888, `v0.103.0`) are green with it. What is open: a run of `nightly.yml`.

# T-4718: `nightly.yml`: `the_only_relay_gives_a_new_pair_before_the_stream_ends` meets its limit on an emulator

**Source:** `nightly.yml`, run 53121550742, 2027-01-01.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The test of `crates/pod-relay-serve/tests/ssh_reverse_repair.rs` fails with `the session ended: Elapsed` on riscv64 and loongarch64.

## Premise

- Read: the logs of the run; each failure is under an emulator.
- Read: the limit of the test is a fixed time, and the test moves 8 MiB each way through TLS.

## Approach

Scale the limit with `pod_testkit::host::scaled`. The change is on the local branch `red-103`. A run on the emulators shows that no other cause is left.

## Prove

```sh
cargo test -p pod-relay-serve --all-features --test ssh_reverse_repair
gh workflow run nightly.yml --ref main
```

# T-4719: `nightly.yml`: `a_dead_client_gives_its_slot_back` takes a reading client for a dead one on macOS

**Source:** `nightly.yml`, run 53121550742, 2027-01-01.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The test of `crates/pod-portal/tests/serve.rs` gets the close `client_dead` for the client that reads, on `macos-15-intel`.

## Premise

- Read: the log of the run; the test declares a client dead after 1 s.
- Not measured: a stall of 1 s on that runner.

## Approach

A longer time for a dead client in the test. The change is on the local branch `red-103`.

## Prove

```sh
cargo test -p pod-portal --all-features --test serve
gh workflow run nightly.yml --ref main
```

# T-4720: `nightly.yml`: `a_directory_that_names_nobody_is_taken` fails on a Windows runner

**Source:** `nightly.yml`, run 53121550742, 2027-01-01.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The test of `crates/pod-core/tests/files_win.rs` gets `Ours` where it expects `Nobody`.

## Premise

- Read: the log of the run.
- Measured on 2027-01-01 on a real Windows Server 2025 (10.0.26100): `crates/pod-core/tests/files_win.rs` passed 21
  times. The cause is in the runner of GitHub.

## Approach

Run the test on a real Windows and read `icacls` of the directory after each step, then repair the test or the code.

## Prove

```sh
cargo test -p pod-core --all-features --test files_win
```

# T-4728: `nightly.yml`: `eight_sessions_of_one_process_share_one_connection_to_the_daemon` meets its limit on riscv64

**Source:** `nightly.yml`, 2026-12-31 and 2027-01-01.
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

The test of `crates/pod-relay-serve/tests/ssh_h2.rs` was red two times in the riscv64 job. One time it ran for more than 300 s.

## Premise

- Read: the test moves 4 MiB each way in eight sessions at once, and the job runs under an emulator. A comment of the test gives an earlier case of the same kind.
- Not known: whether a session stands still or is slow.

## Approach

Print the bytes of each session when the limit is near. If each one moves, take less data under an emulator. If one stands still, repair the road.

## Prove

```sh
cargo test -p pod-relay-serve --all-features --test ssh_h2
```

# T-4729: `pod-link`: `tests/udp_loss.rs` was red one time

**Source:** a run of the tests, 2027-01-01.
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A test of `crates/pod-link/tests/udp_loss.rs` was red one time, and no record says which one.

## Premise

- Not known: the test, the host and the cause. The log was not kept.

## Approach

Run the file 400 times on a busy host of four CPUs, and keep the log of each red run. Repair the test or the code. With no red run, close the entry with the numbers.

## Prove

```sh
cargo test -p pod-link --all-features --test udp_loss
```

## Done

2027-01-01, commit `3590787bb`: the limits of `crates/pod-link/tests/udp_loss.rs` fit a busy host. 400 runs beside a load
on each CPU: 7 red before the two repairs of the tests, 0 after. Tests:
`a_peer_that_goes_silent_ends_the_stream_at_the_idle_limit`, `a_dial_to_a_closed_port_ends_at_the_refusal_of_the_host`.

# T-4741: tests: a dead port stays dead, and a check finds a port that is dropped and used again

**Source:** the hunt for rare red tests on v0.103.0, 2027-01-02.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A test binds a port, drops the listener and uses the port as one where nobody listens. Another test of the same process can get that port. `a_far_end_that_does_not_answer_closes_one_connection_only` of `crates/pod-egress/tests/cloudflare_listen.rs` failed so, one time in four runs of the whole workspace.

## Premise

- Read: the same pattern stands at 14 more places: `pod-cloudflare` (`origin.rs` two times, `ws.rs`), `pod-core` (`tests/traits.rs`), `pod-devtunnel` (`tests/management.rs`), `pod-dial` (`ssh_tests.rs`, `target_tests.rs` two times), `pod-iroh` (`pkarr_lookup.rs`, `record_roads.rs`, `relays.rs`), `pod-relay` (`token_tests.rs`), `pod-release` (`tool/tests.rs`) and `pod-tor` (`tests/transports.rs`).
- `closed_port()` of the tests of `pod-services-watch` is the same. `answer::a_second_scheduled_run_with_no_answer_fails` failed so, one time in six runs.
- Another rare one: `find::tests::a_dead_socket_that_a_forked_child_holds_is_not_running` of `pod-warp` failed one time in a full check (`crates/pod-warp/src/find.rs`); the cause is not known.
- `pod_testkit::refused::refused()` holds a port bound and refused while the test lives.

## Approach

Take the helper where the test wants a dead port. A script finds the pattern in a new test, as `check-loopback` finds a fixed port.

## Prove

Each changed test 300 times alone and 100 times beside a load: none red.

```sh
cargo test --workspace --all-features
```
