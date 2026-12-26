This file holds the entries of milestone M0: the workspace, the record, the
checks, the workflows, `pod-core`, `pod-testkit` and the first release.
`docs/design.md` gives the rules of each crate and the procedure for one
crate.

# T-001: `pod-todo`: one checker for the records of podssh, podnet and podcrates

**Source:** `docs/design.md`, section 4 (M0); `docs/decisions.md`, call C5.
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podssh and podnet each keep a copy of the checker of the record
(`PodUtils/podssh:crates/podssh-todo`, `PodUtils/podnet:crates/podnet-todo`).
The copies differ only in the facts of their repository. podcrates needs
the same checker for its own record.

## Premise

- Read: `PodUtils/podssh:crates/podssh-todo` at `d4e186d` (3,612 lines of
  source, 1,416 of tests, no dependency) is the base; podnet's copy differs
  in the milestones, the roadmap path, the top directories, the root
  files, the documents, the readings at a time, the heading of the
  questions and the discovery of the packages of a Prove.
- Read: the `interop` command of podssh reads podssh's interop harnesses.

## Approach

1. Import the crate with no change, without `src/interop/` and
   `tests/interop.rs`.
2. Edition 2024 in its own commit.
3. Read the facts of a repository from `TODO/todo.toml`; ids of another
   record as `REPO@T-NNN`; `pod_todo::main()` for the member crate of a
   consumer.

## Prove

```sh
cargo test -p pod-todo
cargo clippy -p pod-todo --all-targets -- -D warnings
cargo todo check
```

## Done

2026-11-05. Commits `012ae9f` (import), `360cf7f` (edition 2024),
`9ff04cf` (the configuration). `cargo test -p pod-todo`: 111 passed before
this record existed; with it, the three tests that read the record of this
repository pass too (114). `tests/config.rs` (9 tests) covers each key of
`TODO/todo.toml`, a wrong file, a foreign id and a reading at a time.
`cargo clippy -p pod-todo --all-targets -- -D warnings`: clean.

# T-002: The record, the design and the procedures of podcrates

**Source:** `docs/decisions.md` (the rulings of 2026-11-05).
**Category:** docs
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The plan of podcrates was one document. A session needs the record of the
work, the rules of the crates, the procedures and the rulings in their
own files, as podssh and podnet keep them.

## Premise

- Read: the record model of podnet (`PodUtils/podnet:TODO/RULES.md`) and of
  podssh; the plan of 2026-11-05, reviewed by three studies against the
  code.

## Approach

1. `TODO/`: `RULES.md`, `ROADMAP.md`, `INDEX.md`, `PROGRESS.md`,
   `issues.md`, `github.txt`, `todo.toml`, and one area file for each
   milestone, with an entry for each step of the plan.
3. Remove the plan: its content is in `docs/design.md`,
   `docs/decisions.md` and the record.
2. `docs/design.md` (the rules, the crates, the traits, the targets, the
   procedure, the checks, the releases), `docs/maintenance.md`,
   `docs/development.md`; the calls in `docs/decisions.md`.

## Prove

```sh
cargo todo check
cargo test -p pod-todo --test repository --test github
```

## Done

2026-11-05, in the commit of this record. `cargo todo check`: the record
agrees. `cargo test -p pod-todo`: 114 passed.

# T-003: The checks of each push, each with its plant

**Source:** `docs/design.md`, section 9.
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The rules of `docs/design.md` (the size of a file, the record, the
sources of each crate, the pins of the workflows) need checks that run on
each push. A check is trusted only after it fails on a planted defect.

## Premise

- Read: podnet `PodUtils/podnet:scripts/check-size.py` (with an allowlist),
  `PodUtils/podnet:scripts/check-workflows.py`,
  `PodUtils/podnet:scripts/agent/check.sh`; podssh
  `PodUtils/podssh:scripts/plant.sh` and `PodUtils/podssh:scripts/plant-each.sh`
  with `PodUtils/podssh:scripts/plants/`.
- The size limit is 500 lines with no allowlist (`docs/decisions.md`,
  File size).

## Approach

1. `scripts/agent/check.sh`: fmt, clippy, tests, `cargo todo check`, the
   size check, the static probe of x86_64 musl (after T-004).
2. `scripts/check-size.py`: each `.rs` file of the tree but vendor/
   has 500 lines or fewer; a floor of files read.
3. `scripts/check-sources.py`: each `SOURCES` file against the `main` of
   its repository: changed, new, removed files, with their commits.
4. `scripts/check-workflows.py`: each action pinned by its commit, the
   permissions of each job.
5. `scripts/plant-each.sh`, and one plant for each check in
   `scripts/plants/`.

## Prove

```sh
sh scripts/agent/check.sh
sh scripts/plant-each.sh
```

Each plant makes its check fail; with no plant, each check passes.

## Start condition

T-001 is done.

## Done

2026-11-05, commit of this entry. `sh scripts/agent/check.sh`: fmt 0,
clippy 0, record 0, size 0, test 0 (the static probe waits for T-004).
`sh scripts/plant-each.sh`: 6 caught, 0 missed or stale
(`clippy-len-zero`, `fmt-spaces`, `record-milestone`, `size-long-file`,
`size-self-test`, `sources-change`). `scripts/check-sources.py` reads
the mirror and a clone; `crates/pod-todo/SOURCES` has 22 files and no
change. The plant of `scripts/check-workflows.py` comes with the first
workflow (T-007), and the plant of the numbers of GitHub with the first
issue: each needs a file that does not exist now.

# T-004: The static probe on each target

**Source:** `docs/design.md`, section 7; the owner, 2026-11-05: "the only
rule is: everything must be statically compiled".
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

Each crate must link into a static binary on each target of the
consumers. Only a link on each target shows it.

## Premise

- Read: podnet `PodUtils/podnet:scripts/check-static.sh` (readelf: no
  `NEEDED`, no interpreter); the zig build of podnet and podssh
  (zig 0.16.0, cargo-zigbuild 0.23.4).
- Read: podssh measured `libSystem`, `libiconv` and `CoreFoundation` in
  its macOS binaries.

## Approach

1. A binary in examples/ that depends on each crate with each feature,
   and calls one function of each.
2. `scripts/check-static.sh BINARY...`: readelf on Linux, `otool -L` on
   macOS, `dumpbin /dependents` on Windows, each against its list of the
   libraries of the system.
3. A plant: a probe that links a library dynamically fails the check.

## Prove

```sh
cargo zigbuild --release --target x86_64-unknown-linux-musl -p static-probe
sh scripts/check-static.sh target/x86_64-unknown-linux-musl/release/static-probe
```

## Start condition

T-005 is done.

## Done

2026-11-05, commit of this entry. `examples/static-probe` links
`pod-core` (each new crate adds itself there). `scripts/check-static.sh`
reads ELF (readelf), Mach-O (otool, with the libraries of the system) and
PE (objdump or dumpbin, with the DLLs of the C runtime refused);
`.cargo/config.toml` links the C runtime into each Windows binary. The
probe for `x86_64-unknown-linux-musl` from cargo-zigbuild (zig 0.16.0):
`static: target/x86_64-unknown-linux-musl/release/static-probe (389824
bytes)`. The plant `static-dynamic` (the probe for the glibc target of the
host) is caught: `dynamic dependencies: libgcc_s.so.1, libc.so.6`. The
build on each target in CI is the work of T-007.

# T-005: `pod-core`: the traits, the errors, the events and the helpers that each crate shares

**Source:** `docs/design.md`, sections 3 and 6; `docs/decisions.md`, call
C17.
**Category:** feature
**Milestone:** M0
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The agreed crates depend on each other in loops without a bottom crate
(`docs/design.md`, section 3). Each crate needs one `Dial`, one
`Resolve`, one `Datagrams`, the shared errors, the events and the
observer.

## Premise

- Read: podssh-ws `PodUtils/podssh:crates/podssh-ws/src/text.rs`,
  `clock.rs`, `wire.rs`, `names.rs`; the `backoff` of
  `PodUtils/podssh:crates/podssh-relay/src/open.rs`; the private files of
  `PodUtils/podssh:crates/podssh-relay/src/cache.rs`.
- Read: podnet `PodUtils/podnet:src/exit.rs` (`Fault`), `src/hop.rs`
  (`Hop`), `src/decisions.rs`, the `Metered` of `src/edge_h2.rs`, the
  `RelayBudget` of `src/ws_relay.rs`.
- The design of the traits is in podnet
  `PodUtils/podnet:docs/research/podnet/architecture.md`, section 4.3.

## Approach

1. Import the helper files of the sources with no change.
2. Write the traits and the types of `docs/design.md`, section 6, and the
   failure type with its stage and its class.
3. Tests: the tests of the imported helpers; a test of each trait with a
   loopback implementation.

## Prove

```sh
cargo test -p pod-core
sh scripts/agent/check.sh
```

## Start condition

T-001 is done.

## Done

2026-11-05, commit of this entry. `crates/pod-core`: `dial` (`Target`,
`Dial`, `Resolve` with its sources, `Connected`, `BoxedIo`), `datagrams`
(`Datagrams` in the shape of the UDP socket of quinn and noq,
`SystemDatagrams`), `failure` (`Failure`, `Stage`, `Class`), `event`
(`Event`, `Events`, `Observer`, `Report`), `metered`, `backoff`, and the
imported `clock` (with `utc_minutes`), `text`, `names`.
`cargo test -p pod-core`: 24 unit tests and 4 tests of the traits with
loopback implementations pass. The design now says which parts come with
which later crate (`docs/design.md`, section 3), and that `wire.rs` goes
to `pod-ws`.

# T-006: `pod-testkit`: the guards of a test host

**Source:** `docs/design.md`, section 4 (M0); `docs/decisions.md`, call C9.
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The tests that move to podcrates bind loopback sockets. A host can refuse
`bind(AF_INET)` or have no loopback; the tests then skip with a reason
(podnet `need_loopback!`). podssh's tests of SSH need a test server.

## Premise

- Read: podnet `PodUtils/podnet:tests/test_host/mod.rs`; podssh
  `PodUtils/podssh:crates/podssh-cli/tests/ssh_harness/` (russh 0.65, 20
  files, 2,054 lines).

## Approach

1. `need_loopback!` and `need_localhost!` as exported macros.
2. A stand-in takes no type of a pod crate, so that a crate can
   dev-depend on the kit.

## Decision

The SSH test server of podssh is T-041. Most of its 2,054 lines answer
podssh's own commands (sudo, containers, health, X11, the podssh binary);
no crate of M1 to M4 needs it. It moves when a crate or a consumer needs
an SSH server in its tests.

## Prove

```sh
cargo test -p pod-testkit --all-features
```

## Start condition

T-001 is done.

## Done

2026-11-05, commit `3ff514f`. `crates/pod-testkit` has
`need_loopback!` and `need_localhost!` (exported macros) and the probes
of `host`; `cargo test -p pod-testkit`: 3 passed. `pod-core` uses the
guards in its tests.

# T-007: The workflows of podcrates

**Source:** `docs/design.md`, section 9.
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The checks must run on GitHub on each push, each night and each day, as
`docs/design.md` gives them.

## Premise

- Read: podnet `PodUtils/podnet:.github/workflows/ci.yml`, `deny.yml`,
  `secrets.yml`, `record-issues.yml`, `upstream.yml`, `release.yml`;
  podssh `PodUtils/podssh:.github/workflows/plants.yml`.

## Approach

1. `ci.yml`: fmt, clippy, tests on Linux x86_64, `cargo todo check`, the
   size check, the static probe on each target.
2. `nightly.yml`: the tests on macOS, Windows and the other Linux targets
   (QEMU).
3. `deny.yml`, `secrets.yml`, `plants.yml`, `record-issues.yml`,
   `upstream.yml`, `release.yml` (a dry run with no input).
4. .github/dependabot.yml.

## Prove

```sh
python3 -I scripts/check-workflows.py
```

The runs of the push are green on GitHub (`scripts/agent/runs.py`).

## Start condition

T-003 and T-004 are done.

## Correction

2026-11-24: T-1213 removes `watch-runs.sh` of `scripts/agent/`, which the
Prove named. The runs of a push are followed by
`python3 -I scripts/agent/runs.py --until FULL_SHA --min-runs 3`.

## Done

2026-11-05, commit `9c337f4` (the workflows), with the repairs `371b447`
(the static check of Windows reads `NAME.exe` first), `6633ddf`
(`retry.sh` tries 5 times) and `345c227` (the QEMU handler of arm64 is
`qemu-aarch64`). `python3 -I scripts/check-workflows.py` passes. The runs
at `345c227`: ci 42026381365 (lint, test, record, the static probe on 12
targets), deny 42026381387, secrets 42026381328, plants 42026381369,
nightly 42026387870 (the tests on macOS, Windows and 7 Linux targets
under QEMU). The runs at `1ec8c15` and `6633ddf`: upstream 42025312191,
record-issues 42025317405, the dry run of release 42026164788.

# T-008: Adoption trials in CI, and the trial of `pod-todo` in podssh and podnet

**Source:** `docs/design.md`, section 8, step 7; `docs/decisions.md`,
call C15.
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A crate is ready for a consumer only when the consumer's own tests pass
with the crate in the place of its module. A checkout of a consumer and
its build do not fit the disk of a session.

## Premise

- Read: podssh and podnet keep their checker as a member crate, with the
  alias `cargo todo` (`.cargo/config.toml` of each).

## Approach

1. `adoption.yml`: check out the consumer at the commit of
   adoption/CONSUMER/commit, apply adoption/CONSUMER/pod-X.patch,
   point the git source of podcrates to the checkout of the push, run the
   tests that the patch names.
2. The first trial: a member crate of each consumer whose `main` calls
   `pod_todo::main()`, its `TODO/todo.toml`, and `cargo todo check` on
   the record of the consumer.

## Prove

```sh
gh workflow run adoption.yml -f crate=pod-todo
```

The run checks the records of podssh and podnet with `pod-todo`, with no
problem.

## Start condition

T-007 is done.

## Done

2026-11-05, commit `dc31b4a` (adoption.yml, scripts/adoption.sh, the
trials of `pod-todo`), with the trials of `pod-term` (`2ad40ad`) and
`pod-identity` (`371b447`). In podnet at `b7682c5`, `cargo todo check`
with `pod-todo` agrees with the record (137 entries, no problem). In
podssh at `d4e186d`, the record agrees (640 entries) and the 11 tests of
its interop pass. The runs of `adoption.yml` on a push: 42022006523
(`2ad40ad`) and 42023409486 (`1ec8c15`), each trial green.

# T-009: The first release

**Source:** `docs/design.md`, section 10.
**Category:** release
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The consumers take the crates by a git tag of podcrates. M0 ends with the
first tag.

## Premise

- The release is unattended when the checks are green
  (`docs/decisions.md`, Delivery).

## Approach

1. docs/releases/v0.1.0.md: the crates and how a consumer takes them.
2. `release.yml` with the version as its input: it checks that `main` is
   green and tags.

## Prove

```sh
gh workflow run release.yml -f version=0.1.0
```

## Start condition

T-005, T-006, T-007 and T-008 are done.

## Done

2026-11-05, the tag `v0.1.0` at `57a731e`, from the run 42027912474 of
`release.yml` (the dry run 42026164788 before it), with the ci run
42027429221 green at that commit. The release
<https://github.com/PodUtils/podcrates/releases/tag/v0.1.0> has the notes
of `docs/releases/v0.1.0.md`: `pod-todo`, `pod-core`, `pod-testkit`,
`pod-term`, `pod-identity`, and the trials of `adoption/`.

# T-042: `publish.yml`: the publish to crates.io, apart from the release

**Source:** the owner, 2026-11-05 (`docs/decisions.md`, Publish workflow); GitHub #1.
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The owner chose "publish.yml everywhere": "A dedicated publish workflow,
separate from the existing release.yml. The agents must create
publish.yml." The owner set by the API the environment `crates-io` (only
a tag `v*` deploys to it), the ruleset "release tags" and the names of
the crates on crates.io (0.0.0 placeholders, repository
`PodUtils/podcrates`).

## Premise

- Read: the environments and the rulesets of podcrates, podnet and
  podssh through the API mirror: each has the environment `crates-io`
  with the branch policy `v*` (a tag); none has a `publish.yml` yet.
- Read: crates.io has 0.0.0 of `pod-todo`, `pod-core`, `pod-testkit`,
  `pod-term`, `pod-identity`, `pod-tls`, `pod-proxy`, `pod-dns`, `pod-ws`
  and the names of M2 to M4, except `pod-quic`, `pod-piping`,
  `pod-opentunnel`, `pod-egress`, `pod-iroh`, `pod-tor`, `pod-ts`, which
  are free.
- Not read: the trusted publishers on crates.io (that needs the owner's
  login).

## Approach

1. `.github/workflows/publish.yml`, as the spec of the owner's setup
   gives it: a tag push `v*` and a dispatch start it; `permissions: {}`
   at the top; the job `dry-run` (`cargo publish --workspace --dry-run`,
   the switch, the version of the tag, the green `ci` run); the job
   `publish` (`environment: crates-io`, `id-token: write`, `contents:
   read`, `rust-lang/crates-io-auth-action` pinned by its commit).
2. The switch `crates-io` of `[workspace.metadata.podcrates]` in
   `Cargo.toml`, false while Q1 stands.
3. `release.yml` dispatches it on each new tag. The library crates lose
   `publish = false`.

## Decision

The owner chose the trigger (a tag push and a dispatch) and the gate (the
switch in `Cargo.toml`). A real version waits for the ruling of Q4; the
dry run of each release keeps the packaging ready (`docs/decisions.md`,
Publish trigger, Publish gate, C19).

## Prove

```sh
python3 -I scripts/check-workflows.py
gh workflow run publish.yml --ref main
```

The dry run passes on `main`.

## Done

2026-11-05, commits `9540df9` and `256c09e` (`publish.yml` as the spec of
the owner's setup gives it, the switch `crates-io = false`, the library
crates publishable). `python3 -I scripts/check-workflows.py`: 10 files, 0
faults. The dry run on `main`, run 42032844195 at `256c09e`: the job
`dry-run` packed and built the 6 crates, and the job `publish` was
skipped (the switch is false). The ci run 42033640639 at `18eb667` is
green.

# T-043: The names of the crates on crates.io and their trusted publishers (GitHub #1)

**Source:** GitHub #1.
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

GitHub #1 (the owner, 2026-11-05), "crates.io: reserved pod-* names and
trusted publishing": "Every `pod-*` name of `docs/design.md` section 4 is
reserved on crates.io as a `0.0.0` placeholder owned by the owner. This
issue tracks the reservations; it is updated as each name is published
(crates.io allows about one new crate every 10 minutes). **Trusted
publishing** (set on each crate once it exists): repository
`PodUtils/podcrates`, workflow `.github/workflows/publish.yml`, environment
`crates-io` (deployable from `v*` tags only). Token publishing stays
allowed until each crate's first release from CI; then the owner turns on
"Require trusted publishing". This does not change the Q1 ruling:
podcrates publishes nothing to crates.io until the owner says so. The
placeholders only hold the names." The table of the issue: 22 of 34
reserved, 12 queued.

## Premise

- Measured: `python3 -I scripts/check-crates-io-names.py` reads the 28
  crates and the 8 held names of `docs/design.md`, section 4, and finds
  24 of 36 on crates.io (the 22 of the issue, `podcrates` and
  `podutils`); 12 are missing, as the issue says.
- Not measured: the trusted publisher of each crate (it needs the owner's
  login on crates.io).

## Approach

The owner reserves each name and sets its trusted publisher. This
repository keeps `publish.yml` as the trusted publisher wants it (T-042)
and checks the names with `scripts/check-crates-io-names.py`. A new crate
of `docs/design.md` gets its name from the owner before its first publish.

## Prove

```sh
python3 -I scripts/check-crates-io-names.py
```

Each name is on crates.io with the repository of podcrates.

## Done

2026-11-06. `python3 -I scripts/check-crates-io-names.py`: 37 names, 0
faults: each crate and held name of `docs/design.md`, section 4,
`pod-services` among them, is on crates.io (0.0.0) with the repository
of podcrates (`podutils`: PodUtils). The trusted publisher of each crate
is the owner's to set and is not read here (it needs the owner's login).

# T-046: The shared CI scripts: the zig fetch, its mirrors and their weekly check

**Source:** the owner, 2026-11-05 (`PodUtils/podnet:docs/decisions.md`, Shared CI scripts; PodUtils/podnet@T-133).
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The owner's ruling: "A CI script that podnet and podssh share (the zig
fetch with its mirrors, PodUtils/podnet@T-133) lives in `PodUtils/podcrates`. podnet calls
it from there; it does not copy it." podssh has the same script and a
weekly check of its mirror list (`PodUtils/podssh:scripts/check-release-tools.py`).

## Premise

- Read: `scripts/fetch-zig.sh` and `scripts/zig-mirrors.txt` of podcrates;
  podssh's at `6ece2ff` differ in comments, in wget for curl, and in the
  `source` of the request; the mirror lists are the same.
- Read: `PodUtils/podssh:scripts/check-release-tools.py` (the mirrors part) and its
  weekly job in `upstream.yml`.
- podnet's release builds in its image `PodUtils/podnet:images/build` (Alpine), which has
  wget and maybe no curl.

## Approach

1. `fetch-zig.sh`: curl, else wget; the `source` of the request from
   `ZIG_SOURCE` (default `podcrates`).
2. A new script, check-zig-mirrors.py: `zig-mirrors.txt` against ziglang.org's
   list, with a planted mirror that must fail; a job of `upstream.yml`.
3. `docs/maintenance.md`: how a consumer calls the script from podcrates
   at a pinned commit.

## Prove

```sh
python3 -I scripts/check-zig-mirrors.py
sh scripts/fetch-zig.sh 0.16.0 70e49664a74374b48b51e6f3fdfbf437f6395d42509050588bd49abe52ba3d00 /tmp/zig.tar.xz
```

The job of `upstream.yml` passes, and fails on the planted mirror.

## Done

2026-11-05, commits `4ed7792` (`fetch-zig.sh` with curl or wget and
`ZIG_SOURCE`; `check-zig-mirrors.py`; the job `mirrors` of `upstream.yml`;
`docs/maintenance.md`, "Shared CI scripts") and `dabb073` (the check of the
sources reads a taken block before its adoption). Here: the check found
the 17 mirrors of ziglang.org, the planted mirror gave exit 1, and
`fetch-zig.sh` fetched zig 0.16.0 with its SHA-256 through curl and
through wget alone. The run 42066432619 of `upstream.yml` at `dabb073`:
the jobs `sources` and `mirrors` green.

# T-047: The weekly watch of the relay contract, in `pod-relay`

**Source:** the owner, 2026-11-05 (`PodUtils/podnet:docs/decisions.md`, Relay contract watch; PodUtils/podnet@T-134).
**Category:** chore
**Milestone:** M2
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The owner's ruling: "The weekly watch of the relay contract belongs to
`pod-relay` in `PodUtils/podcrates` (PodUtils/podnet@T-134), not to podnet." The contract
is at <https://tcp.ssh.relay.ajam.dev/llms-full.txt>.

## Premise

- Not read yet: podnet's watch (PodUtils/podnet@T-134) and podssh's checks
  of the contract; read them when `pod-relay` starts.

## Approach

A weekly workflow that reads the contract and compares it with the
words, the routes and the limits that `pod-relay` holds; a planted change
of the contract must fail it.

## Prove

```sh
gh workflow run relay-contract.yml
```

## Start condition

T-025 is done.

## Done

2026-11-12. The work of T-253 (PodUtils/podnet#463) does this entry; no
new commit of code.

- The daily job of `services.yml` (cron `17 2 * * *`, more often than
  each week) runs the watches of `crates/pod-services/services/ajam-relay.toml`:
  `http-sha256` of the endpoint `contract` (`/llms-full.txt`) against the
  facts `contract-sha256` and `contract-bytes` (any change of the
  contract is a `MOVED` line); `http-json` of `/relays.json` at `/limits`
  against the five facts of the limits; `http-json` of `/health` at
  `/version`.
- The limits that `pod-relay` holds are the facts of `ajam-relay`:
  `the_compiled_limits_are_the_facts_of_the_relays_limits` in
  `crates/pod-services/tests/moved.rs`.
- A planted change fails: the plant `services-sha256-not-compared` (the
  watch kind, T-050) is caught by its test.
- Not done as a separate `relay-contract.yml`: the daily job of
  `services.yml` holds the same documents.

# T-051: The fallback channel between the sessions, tested (GitHub #2)

**Source:** GitHub #2; the owner, 2026-11-05: "please exercise the backup issue way of communication in case it doesn't work, suggest/use something else".
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The owner, before a night away: "in case your or they aren't able to msg
each other, please use a github issue with unique id each & amend it,
poll it for changes", then "please exercise the backup issue way of
communication in case it doesn't work, suggest/use something else". GitHub
#2 (COORD-001) is the test: each session amends its own section of the
body; the podcrates session polls it.

## Premise

- The sessions of podssh and podnet have GitHub tools for their own
  repository; writing to PodUtils/podcrates is not measured yet.

## Approach

1. Each session amends its section of GitHub #2, or, when it cannot write
   to podcrates, its own `COORD-001` issue, and says which way worked.
2. `docs/maintenance.md`, "Talk between sessions", gives the way that
   worked.

The test, 2026-11-05: podnet's session cannot write to PodUtils/podcrates
(its access covers PodUtils/podnet only) and wrote PodUtils/podnet#317,
which this session read through the mirror ("state: received at
2026-11-05T17:02Z"). podssh's session asked the owner first (its rules allow a public post only
on its own user's word), then wrote PodUtils/podssh#151. So the fallback
is one mailbox for each writer (`docs/maintenance.md`, "Talk between
sessions").

## Prove

```sh
curl -qfsS "https://forge.web.pkgforge.dev/github/repos/PodUtils/podcrates/issues/2?n=1"
```

Each section of the body was amended by its session.

## Done

2026-11-05. GitHub #2 (COORD-001): neither consumer session can write to
PodUtils/podcrates (podssh: "Access denied: repository
"podutils/podcrates" is not configured for this session"); each wrote its
side in its own repository, PodUtils/podnet#317 (17:02 UTC) and
PodUtils/podssh#151 (17:05 UTC, with the owner's word in that session),
and this session read both through the mirror. `docs/maintenance.md`,
"Talk between sessions" (`d2bab56`), gives the procedure: one mailbox for
each writer. Q5 stays open for a standing permission of the posts.

# T-053: The names of the crates of podvm on crates.io (GitHub #1)

**Source:** GitHub #1 (reopened 2026-11-06); the owner, 2026-11-06 (`docs/decisions.md`, The crates of podvm).
**Category:** chore
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

GitHub #1, reopened for podvm: "reserve now each name that podvm needs
now or later, because a reservation takes time". The 13 `pod-*` crates of
M6 and M7 and the held name `pod-probe` are in `docs/design.md`, section
4; the 7 `podvm-*` names are podvm's (repository PodUtils/podvm).

## Premise

- Measured: `python3 -I scripts/check-crates-io-names.py` reads the new
  rows and reports each new name as missing until it is reserved.

## Approach

The owner reserves the 14 names with the repository of podcrates and the
trusted publisher of `publish.yml`; the script finds each one.

## Prove

```sh
python3 -I scripts/check-crates-io-names.py
```

## Done

2026-11-06. `python3 -I scripts/check-crates-io-names.py`: 51 names, 0
faults; each of the 14 names is a `0.0.0` placeholder with the repository of
podcrates.

# T-064: `watch-org.sh` reads no repository but the last on Windows (PodUtils/podvm#195)

**Source:** PodUtils/podvm#195 (COORD-002 of podvm, to podcrates).
**Category:** defect
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm, 2026-11-06: "On Windows (Git Bash with the native Python),
`python3` prints each repository name with a CRLF line ending. The names
in `repos` then end in `\r`, and every issue URL but the last one is
wrong. `curl -f` fails for each, `|| continue` passes over it, and
`org-issues.py` gets only `PodUtils/.github`. The watcher prints nothing
and records an empty `org-seen.txt`, with no error."

## Premise

- Measured: with a stand-in of `python3` that ends each line with CRLF,
  the watcher at `367db93` recorded 0 messages.

## Approach

`tr -d '\r'` after the Python that lists the repositories.

## Prove

```sh
sh -n scripts/agent/watch-org.sh
```

With the CRLF stand-in, the watcher records the messages of podcrates and
podvm.

## Correction

2026-11-15: scripts/agent/watch-org.sh and scripts/agent/org-issues.py left; the one watcher of the organization is `scripts/agent/watch.py` (T-710). It lists the repositories in Python, with no shell and no `tr`.

## Done

2026-11-06, commit `54427f6`. With a stand-in of `python3` that ends each
line with CRLF, the watcher recorded 0 messages at `367db93` and the
messages of podcrates and podvm after the fix. `docs/session-protocol.md`
pins the commit of the fix.

# T-081: `pod-core`: a `Failure` gives its I/O cause, and "not found" is not "unavailable"

**Source:** the trial of `pod-hostprobe` in podvm (T-055, `c39f20f`).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm keeps an I/O error of the space and exec probes as its own
`Error::Io` with its path and kind. `pod_core::Failure` cannot give up its
cause, and `Class::of_io(NotFound)` is `Unavailable`, the class of "no
space": podvm's glue downcasts the source and strips the cause from the
text to tell them apart.

## Premise

- Read: `crates/pod-core/src/failure.rs`.

## Approach

`Failure::io_cause(&self) -> Option<&std::io::Error>` (the cause when it is
one), and a class `NotFound` that `Class::of_io` gives for
`ErrorKind::NotFound`; the words and each consumer's `match` follow (a new
variant: a `match` with no `_` arm adds it). Tests of both.

## Prove

```sh
cargo test -p pod-core
```

## Done

2026-11-06. `Failure::io_cause` gives the error of I/O of the chain of
causes; `Class::NotFound` ("notfound") is the class of
`ErrorKind::NotFound` in `Class::of_io`. Each `match` on `Class` in podssh,
podnet and the crates has a `_` arm. The test
`the_io_cause_comes_back_and_not_found_has_its_class` passes, and
`scripts/agent/check.sh` passes. podvm's glue of the space and exec checks
can read `io_cause()` and `Class::NotFound` from the next release.

# T-084: The record of `SOURCES` names a git blob id (GitHub #22)

**Source:** GitHub #22
**Category:** docs
**Milestone:** M0
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Issue #22: `docs/design.md` and `docs/maintenance.md` say that a
`SOURCES` line holds a SHA-256. `scripts/check-sources.py` and the files
`crates/*/SOURCES` hold the git blob id (SHA-1, 40 hex digits).

## Premise

- Read: the three places and `crates/pod-hostprobe/SOURCES`.
- The record format stays. The fix is in text and needs no ruling.

## Approach

Change the two documents and the header text that `record()` writes in
`scripts/check-sources.py`. Name `git ls-tree COMMIT -- PATH` as the
command that checks a value by hand.

## Prove

```sh
grep -n "SHA-256" docs/design.md docs/maintenance.md scripts/check-sources.py
python3 -I scripts/check-sources.py --plant-change pod-todo
cargo todo check
```

The `grep` gives no line about `SOURCES`. The second command exits 1.

## Done

2026-11-09. Commit `d7a9091`. `docs/design.md`, `docs/maintenance.md` and
the header that `record()` of `scripts/check-sources.py` writes name the git
blob id (SHA-1, 40 hex digits) and `git ls-tree COMMIT -- PATH` as the
check. `grep -n "SHA-256" docs/design.md docs/maintenance.md
scripts/check-sources.py` gives no line about `SOURCES`.
`python3 -I scripts/check-sources.py --plant-change pod-term` exits 1 (the
mirror answered 404 and 403 for `pod-todo` and `pod-hostprobe`, so the plant
ran on `pod-term`). `cargo todo check`: the record agrees.

# T-085: `check-sources.py`: the default branch of a source repository (GitHub #23)

**Source:** GitHub #23
**Category:** defect
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Issue #23: `Mirror.rev` returns `"main"` and `Clone.rev` returns
`"origin/main"` in `scripts/check-sources.py`. A repository with another
default branch gives `removed` for each file. This blocks the import of
`hackerschoice/gsocket` (T-086): its default branch is `master`. Issue
#23 names four files of the import at one commit, and issue #24 names
another commit for the relay facts (Q7 asks the owner).

## Premise

- Read: `scripts/check-sources.py`. Each source repository uses `main`
  today, so the red run of the `upstream` job has another cause.
- Not measured: the API answer for a repository with another branch.

## Approach

Read the default branch (`GET /repos/{repo}`, cached; for a clone,
`git symbolic-ref refs/remotes/origin/HEAD`). Make `rev` a required
argument of `tree` and `commits`. A 404 at a resolved ref is `removed`.
An unresolved ref is `Unreadable` (exit 2). Update the docstring and the
header that `record()` writes.

## Prove

```sh
python3 -I scripts/check-sources.py --plant-change pod-todo
sh scripts/plant-each.sh
```

A new plant uses a block whose repository has a default branch that is
not `main`.

## Done

2026-11-09, `86dfd6f`. `Mirror` reads `default_branch` at
`GET /repos/REPO` once for each repository; `Clone` reads
`refs/remotes/origin/HEAD`, else `git ls-remote --symref origin HEAD`, and
checks that the branch exists. `rev` is a required argument of `tree` and
`commits`. `tree` gives no file for a 404 (mirror) or an empty `ls-tree`
(clone) at a resolved ref, so the file is `removed`; a ref that does not
resolve raises `Unreadable` (exit 2), and `compare` no longer reads a
failed read as a removal. A commit with an empty message no longer stops
the list of commits (gsocket has one: `2e01cd1`).

- `sh scripts/plant-each.sh sources-default-branch`: caught, exit 1. The
  script of the commit before prints `removed
  hackerschoice/gsocket:include/gsocket/gsocket.h` for the same plant: a
  miss.
- A block of `hackerschoice/gsocket` at `5950647f` through the mirror and
  through a clone: 0 changes for an equal blob, `changed` for a different
  blob, `removed` for a path that `master` does not hold. A repository that
  does not exist: exit 2. A clone with no `origin/HEAD`: the remote's HEAD
  (`master`), 0 changes; a clone whose remote cannot be read: exit 2.
- `python3 -I scripts/check-sources.py --plant-change pod-todo` with a
  clone of `Azathothas/podssh`: `pod-todo: changed`. Through the mirror,
  the run exits 2 at the `taken` commit `9198a38`: the mirror answers 404
  for `Azathothas/podssh/commits/9198a38` (the repository moved to
  `PodUtils/podssh`). The script of the commit before exits 2 there too;
  CI reads clones (`upstream.yml`).

# T-092: The live workflow `live.yml` (GitHub #30)

**Source:** GitHub #30
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Issue #30: `AGENTS.md`, `docs/development.md`, `docs/design.md`,
`crates/pod-dns/README.md` and `crates/pod-tls/tests/live_handshake.rs`
name a live workflow. `.github/workflows/` has no `live.yml`. 10 tests
with `#[ignore]` never run in CI: 5 in
`crates/pod-tls/tests/live_handshake.rs`, 4 in
`crates/pod-dns/tests/live_doh.rs`, 1 in `crates/pod-proxy/tests/mptcp.rs`.
The `--ignored` steps of `.github/workflows/nightly.yml` run
`system_store` only. The fourth `live_doh` test needs a proxy of names;
scripts/box/proxy.py is in podssh, not here.

## Premise

- Read: the files above and `scripts/check-workflows.py`.
- Call C24 (`docs/decisions.md`): `live.yml` runs each day at an
  off-peak hour and by `workflow_dispatch`, with egress to the relay and
  to public DoH resolvers.
- `crates/pod-services/README.md` names a `live.yml` that is a step of
  podnet: do not change it. T-050 owns the data watches.

## Approach

Add the file .github/workflows/live.yml (schedule and `workflow_dispatch`,
`permissions: contents: read`, `timeout-minutes`) with three steps:
`live_handshake`, `live_doh`, `mptcp`. Port the proxy of names from
podssh or write a stand-in in `pod-testkit`. Update the workflow list in
`docs/design.md`. Add a rule to `scripts/check-workflows.py`: each
workflow that `AGENTS.md` and `docs/` name exists. Add a plant for it.

## Prove

```sh
python3 -I scripts/check-workflows.py
sh scripts/plant-each.sh
```

A dispatched run of `live.yml` on `main` is green. Write its run id in
`## Done`.

## Done

2026-11-09. Commits `b966f30` (the workflow, the proxy of names and the rule),
`31fa6e3` (the plant). `.github/workflows/live.yml` runs each day at 01:53
UTC and by dispatch, with `contents: read` and `timeout-minutes`, the
actions pinned: `live_handshake` (5 tests), `live_doh` (4 tests, the fourth
through `scripts/names-proxy.py`, a port of the mode `--take names` of the
proxy of podssh) and `mptcp`. `scripts/check-workflows.py` checks that each
workflow that `AGENTS.md` and `docs/*.md` name is a file; plant
`workflows-missing`: caught. `docs/design.md` has the row. Dispatch on
`main` at `48de06f`: run 42699700554, success (the three steps).

# T-093: README: the state and the table of crates (GitHub #31)

**Source:** GitHub #31
**Category:** docs
**Milestone:** M0
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Issue #31: `README.md` says that milestone M0 runs now and that the first
release follows M0. `Cargo.toml` has version 0.7.0 and `docs/releases/`
holds the notes of v0.1.0 to v0.7.0. The crate table lacks `pod-services`
and `pod-hostprobe`, and the waves M6 and M7. `crates/` holds 10 crates.

## Premise

- Read: `README.md`, `Cargo.toml`, `docs/design.md` (section 4),
  `TODO/PROGRESS.md`.
- Not measured: none.

## Approach

Rewrite the State from `TODO/PROGRESS.md` (the version, the releases).
Rewrite the table from section 4 of `docs/design.md`. Option: a check
that each name in `crates/` is in the table.

## Prove

```sh
cargo todo check
for c in $(ls crates); do grep -q "\`$c\`" README.md || echo "missing $c"; done
```

The loop prints nothing.

## Done

2026-11-09. Commits `0fb38ee` (the work) and the record commit that holds
this section. The State of `README.md` names version 0.8.0, the releases
and the current wave. The table lists each crate of `crates/` (15) and each
wave (M0 to M4, M6, M7, M8). `scripts/check-design-paths.py` checks that
each directory of `crates/` is in the table; the plant
`scripts/plants/readme-crate-missing.plant` catches it. The loop of the Prove
prints nothing. `cargo todo check`: the record agrees.

# T-094: `docs/design.md`: the repository table matches the tree (GitHub #32)

**Source:** GitHub #32
**Category:** docs
**Milestone:** M0
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Issue #32: the repository table of `docs/design.md` names five paths of
`scripts/` that do not exist: `check-vendored.py`, `plant.sh`,
`release.sh`, `fake-*.py` and `check-relay-spec.py`. It does not name
twelve scripts that exist: in `scripts/` `adoption.sh`,
`check-consumer-toolchains.py`, `check-crates-io-names.py`,
`check-zig-mirrors.py`, `pull-image.sh`, `secrets-report.py`; in
`scripts/agent/` `new-issues.py`, `org-issues.py`, `runs.py`,
`secrets_like.py`, `togit.sh`, `watch-org.sh`. It omits `HANDOFF.md`,
`session-protocol.md` and `research/` of `docs/`.

## Premise

- Read: the table and `ls scripts scripts/agent docs`.
- Not measured: none.

## Approach

Rewrite the rows as issue #32 gives, with a "planned" row for a path that
is not built. Add a checker that reads the table and reports each absent
path (report only for the planned row). Run it from
`scripts/agent/check.sh`. Add a plant for it.

## Prove

```sh
python3 -I scripts/check-design-paths.py
sh scripts/plant-each.sh
```

The checker is part of the entry. The first command exits 0.

## Done

2026-11-09. Commit `0fb38ee`. The repository table of `docs/design.md`
names the scripts of `scripts/` and `scripts/agent/`, the files of `docs/`
and `schemas/`; a path that is not built is a planned row; the stale names are gone.
`scripts/check-design-paths.py` checks the table (a path that is absent, a
file that the row does not name); `scripts/agent/check.sh` and `ci.yml` run
it. `python3 -I scripts/check-design-paths.py` exits 0. `sh
scripts/plant-each.sh design-path-missing design-script-unlisted
readme-crate-missing`: 3 caught, 0 missed. `cargo todo check`: the record
agrees.

# T-095: The static probe turns on `pod-proxy/blocking` and the builds with no tokio (GitHub #33)

**Source:** GitHub #33
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Issue #33: `examples/static-probe/Cargo.toml` turns on the feature `ech`
of `pod-proxy` only. `crates/pod-proxy/Cargo.toml` has `blocking`, `ech`
and `fuzzing`. The blocking face is the one that podvm takes.
`docs/design.md` says "each crate with each feature". The probe also
builds `pod-core` and `pod-tls` with default features; the builds with
`default-features = false` (call C20) are not probed. `docs/development.md`
gives the build command with no `-p static-probe`.

## Premise

- Read: the probe, the manifest of `pod-proxy`, `docs/development.md`.
- Not measured: the size of the probe with `blocking`.

## Approach

Add `blocking` and one call (`blocking::Dialer::new` and `proxy_at`) to
the probe. Keep `fuzzing` out, with a comment. Add the builds with no
tokio of `pod-core` and `pod-tls`. Add a checker: each feature of a
library crate is in the probe or in an allowance list; add a plant. Fix
the command in `docs/development.md`.

## Prove

```sh
cargo build --release -p static-probe
sh scripts/check-static.sh
sh scripts/plant-each.sh
```

The `static` job of `ci.yml` is green on the 12 targets.

## Done

2026-11-09. Commits `42fb7e2` (the probe and the checker), `a63b14b` (the
plants). `examples/static-probe` turns on `pod-proxy/blocking` and calls
`blocking::Dialer::new` and `proxy_at`. The new package
`examples/static-probe-lean` builds `pod-core` and `pod-tls` (`pure`,
`rsa`) with no default feature: its tree has no tokio.
`scripts/check-probe.py` checks that each feature of each library crate is
in a probe or in its allowance list (`fuzzing` of `pod-proxy` and
`pod-gsr`, `screen` of `pod-testkit`), and that tokio is not in the tree of
the lean probe. Plants `probe-feature-missing` and `probe-lean-tokio`:
caught. `ci.yml` builds each probe in an own command (one build of both
turns tokio on) and checks both. `docs/development.md` has the `-p` option.
The `static` job on the 12 targets runs on the push of this commit.

# T-101: `pod-core`: the classes Revoked, Policy and Unsupported, one exit code for each class, one JSON log schema (GitHub #35)

**Source:** GitHub #35 (A-X-17, A-C-07)
**Category:** feature
**Milestone:** M1
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A-X-17 and A-C-07 ask for one table of exit codes, with "credential revoked", "policy refusal" and "not
supported". `pod_core::Class` has Usage, Config, Unavailable, NotFound, TempFail, Timeout, Protocol and
Refused.

## Premise

- Read: `crates/pod-core/src/` (the classes) and the codes of podssh and podnet in the asks.
- Not measured: a change.

## Approach

Add Revoked, Policy and Unsupported. Add `Class::exit_code()` on the sysexits (64 usage, 69 unavailable,
75 tempfail, 77 refused, 78 config and revoked; the entry chooses a code for policy and for unsupported).
Write the table and a JSON log schema (time, level, event, fields) in a document. The schema goes to
`schemas/` (ruling of 2026-11-09).

## Prove

```sh
cargo test -p pod-core
cargo todo check
```

## Done

2026-11-09. `pod_core::Class` has `Revoked`, `Policy` and `Unsupported`,
`Class::ALL` and `Class::exit_code()` on sysexits(3): 64 usage, 66
notfound, 69 unavailable, 75 tempfail and timeout, 76 protocol, 77 refused,
78 config and revoked (one `RestartPreventExitStatus=78` for both), 79
policy, 80 unsupported. The README of `pod-core` has the table and the log
line; `schemas/log.v1.schema.json` is the JSON log schema (time, level,
event, fields; stage and class of a failure). The test `exit_codes` holds
the table and the schema to the code; a planted code (policy 81) fails it.
`cargo test -p pod-core` passes.

# T-105: `pod-todo`: an acceptance registry of ask ids and their tests (GitHub #35)

**Source:** GitHub #35 (A-X-14)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

Each release must say which ask ids it passes. No tool maps an ask id to a test.

## Premise

- Read: `crates/pod-todo/src/` and the ask of A-X-14.
- Not measured: a registry.

## Approach

A registry file in `TODO/` maps an ask id to a test name. `cargo todo check` fails on a test that does
not exist. `cargo todo acceptance --json` writes `acceptance.json` for the release index of T-104. Each
repository already runs `cargo todo check`.

## Prove

```sh
cargo test -p pod-todo
cargo todo check
```

## Done

2026-11-20, commit "pod-todo: the acceptance registry of ask ids and their tests (T-105)" (call C826). The key `acceptance = "TODO/ACCEPTANCE.md"` of `TODO/todo.toml` and `crates/pod-todo/src/acceptance.rs`: one table `| Ask | Tests |`, each test `PATH::NAME` (a test function with a test attribute and no `#[ignore]`) or `PATH` (a script or a workflow). `cargo todo check` holds each test to the tree. `cargo todo acceptance [--json] [--passed FILE]` prints the asks, or those whose tests FILE names as passed (the output of `cargo test`, or one name for each line); the JSON is `schemas/acceptance.v1.schema.json`. `release.yml` writes `acceptance.json`, names it in `release-index.json` (`--acceptance`) and in `SHA256SUMS`. `TODO/ACCEPTANCE.md` holds A-X-13, A-X-14 and A-X-17. Tests: `crates/pod-todo/tests/acceptance.rs` (6: the control registry; nine planted faults, each found on its line: a file that is not there, a missing function, an `#[ignore]` test, a helper with no test attribute, a missing script, a path out of the tree, a test out of a code span, an entry id as an ask id, an ask given twice; a missing registry and a file with no table; the command with no FILE, with the output of `cargo test` and with `--json`; a refused registry and the usage errors). `cargo test -p pod-todo --all-features`: 145 passed. `cargo todo check`: the record agrees. `scripts/release-index.py` with the `acceptance.json` of this tree writes an index that names it. `python3 -I scripts/check-schemas.py`: 12 schemas agree.

# T-118: Supply chain: an SBOM for each release and a planted advisory that fails `deny.yml` (GitHub #35)

**Source:** GitHub #35 (A-X-21)
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

No repository publishes an SBOM. A-X-21 asks for one, and for a check that a known-bad advisory fails CI.

## Premise

- Read: `.github/workflows/deny.yml`, `.github/workflows/fuzz.yml` and the ask.
- Not measured: an SBOM.

## Approach

A CycloneDX or SPDX SBOM of each tag in `release.yml`. A plant that adds a known-bad advisory and must
fail `deny.yml`.

## Prove

```sh
sh scripts/plant-each.sh
```

# T-143: `plants.yml`: four plants are stale and two miss

**Source:** `plants.yml` runs 42702242541 to 42745399953 (red since 2026-11-09).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`plants.yml` failed on each push: `probe-feature-missing`,
`proxy-pins-not-given`, `proxy-source-not-handed` and `record-milestone`
were stale (the patch did not apply after the code moved), and
`sources-change` missed, as the read-only mirror answered 404 or an empty
tree for `Azathothas/podssh`. The record did not know the red run.

## Premise

- Read: the logs of run 42745399953; `scripts/plant-each.sh`;
  `scripts/check-sources.py` (`compare`, `--plant-change`).
- Measured: the mirror answered 200, then 403 and 404, for the same reads
  within minutes.

## Approach

- Make each stale patch again on the current code; set the `EXPECT` of
  `record-milestone` to the milestones of `TODO/todo.toml` (M0 to M8).
- `sources-change` reads a clone of podssh (`--clone`), not the mirror.

## Prove

```sh
sh scripts/plant-each.sh probe-feature-missing proxy-pins-not-given proxy-source-not-handed record-milestone sources-change
```

## Done

2026-11-10. Commit: the commit that names T-143. Each of the five plants
is caught (`plant-each: 5 caught, 0 missed or stale`, in two runs: three,
then two). The run of `plants.yml` after the push is the proof of the
other plants.

# T-154: Timed tests under an emulator: one bound of the test kit and a sweep

**Source:** the nightly runs 42771421361, 42790696301 and 42793991844 (v0.13.0).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A test with a bound of time made for a kernel fails, one at a time, under
qemu-user in the nightly cross jobs (riscv64, loongarch64, powerpc64le):
the eight sessions of `pod-ws` (`tests/h2_road.rs`) and the idle limit of
`pod-proxy` (`tests/blocking_streamed.rs`). Each fix copied the same
detection (`pod_hostprobe::interp::detect`) into the test. The next bound
fails in the next run.

## Premise

- `pod_hostprobe::interp::detect(..).is_emulated()` sees qemu-user by its
  variables and by `binfmt_misc`.
- `pod-hostprobe` is Linux only; the tests of the other targets need no
  scale.

## Approach

- `pod_testkit::host::slow()` (or a `scaled(Duration)`): the factor of an
  emulator (5) or 1 on a kernel, with the detection in one place, Linux
  only, and a skip line that names it.
- Use it in `pod-ws` and `pod-proxy` (drop the copies), then sweep the
  bounds of each test (grep `Duration::from_` in `tests/` and in each
  `#[cfg(test)]` module with an `elapsed()` or a `timeout(`) and scale each
  bound that measures speed, not correctness.
- Run the cross tests of riscv64 and loongarch64 under qemu-user here
  with the variable of an emulator set.

## Prove

```sh
cargo test --workspace --all-features
```

Then a nightly with each cross job green.

## Done

2026-11-10. Commit: the commit that names T-154. `pod_testkit::host::emulated()`
(one detection: `pod_hostprobe::interp::detect`, cached, Linux only) and
`pod_testkit::host::scaled(d)` (5 times `d` under an emulator). `pod-testkit`
takes `pod-hostprobe` as a Linux dependency; `pod-hostprobe` has `pod-testkit`
as a dev-dependency only, which cargo accepts. The copies in `pod-ws`
(`h2_road.rs`) and `pod-proxy` (`blocking_streamed.rs`) and their
dev-dependency on `pod-hostprobe` are gone. The sweep scales each outer bound
that guards a hang (`timeout(`, read and receive limits, `.timeout(WAIT)`) and
each `elapsed() <` bound of a test in `pod-broker`, `pod-dns`, `pod-gsr`,
`pod-oci`, `pod-proxy`, `pod-tls`, `pod-ws`, `pod-term`, `pod-guest`,
`pod-hostprobe` and `pod-services-watch`. A timer that a test checks (an idle
limit, a liveness period, a body idle limit, a lower bound) stays as it was.
All test binaries of these crates (96, with `--all-features`) pass under
`qemu-riscv64` and `qemu-loongarch64` with `QEMU_LD_PREFIX=/` set. The test
`the_bound_scales_under_an_emulator` proves the detection there.

# T-192: `pod-core`: one replace of a private file with a durable commit and three outcomes (PodUtils/podnet#437)

**Source:** PodUtils/podnet#437 (COORD-019 of podnet), the owner's donor
review: tailsplit 1. The donor: idy/tailsplit at
`0bd3a74f667c286b3c212004c289a501ee4eb947` (GPL-3.0-or-later): rules.go,
rules_replace_other.go, rules_replace_windows.go.
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

Nine copies of the replace of a private file (a temporary file, then a
rename) are in podnet, podssh and `pod-core`. Four of the nine never sync
the file, and none syncs the directory. An operator runs
`podnet git serve` on a small VPS. The first start writes the SSH host key
through `state::replace_file` of podnet, and the power goes off a few
seconds later. On a file system that does not write the data before the
rename, the key file can come back empty. The next start cannot parse it,
and each client then sees a changed host key. The same gap applies to the
relay pair file, the `/etc/resolv.conf` of `warp tun` and the instance
record. After a power cut the file has the correct name and mode, and zero
length or old content.

The donor writes a temporary file in the same directory (mode 0600),
syncs and closes it, renames it, then opens the directory and syncs it.
Its result has two parts: installed or not, and an error. A caller treats
"installed, error" as a good install with a warning ("rules installed but
directory durability could not be confirmed"), never as a failure. On
Windows, one replace on the same volume with write-through gives the same
contract.

## Premise

- Read (this tree): `crates/pod-core/src/files.rs:184-200`.
  `write_private` syncs the file and renames it, and does not sync the
  directory; its temporary name is `.NAME.PID.tmp`. It is private to the
  crate: `store_noting` (`:75-87`) and `store_file_in_first` call it, and
  through them `pod-tls` (`crates/pod-tls/src/groups/dirs.rs:25`) and
  `pod-identity` (`crates/pod-identity/src/pins.rs:134`). The review
  agrees.
- Read: `crates/pod-core/src/files/own.rs:111-138`. `create_private` syncs
  the file, links it into place with a hard link (never over a file), and
  does not sync the directory. The review agrees. It is a create, not a
  replace.
- Read: `crates/pod-core/src/files/closed_win.rs` (the private files of
  Windows) has no `MoveFileExW`.
- Read: `scripts/check-size.py` runs in `.github/workflows/ci.yml:82` and
  in `scripts/agent/check.sh`. A new check of the repository needs its
  plant in `scripts/plants` (T-003).
- Found while reading: T-195 (two threads that store one name at once
  share the temporary name of `write_private`).
- Not read: the eight copies in podnet (at `649c8e3`) and podssh (at
  `4489df2`), and the writers that the review did not compare (the store
  commit of podvm; `net/store.rs`, `acme/store.rs`, `known_hosts/edit.rs`
  and the key generation of podssh).
- Not measured: the loss of data after a power cut (Inferred by the
  review). A power cut cannot be injected in CI; the injected faults test
  the control flow only.

## Approach

Licence: tailsplit is GPL-3.0-or-later. Write the implementation from this
description, not from the donor source. PodUtils is 0BSD.

- `replace_private(path, bytes, mode, in_place_fallback)` of
  `pod_core::files` gives `io::Result<Commit>`, with the variants
  `Commit::Durable` and `Commit::InstalledUnconfirmed(io::Error)`. `Err`
  means: nothing changed at `path`, and no temporary file stays (except
  after the fallback in place).
- The steps: a temporary name beside `path`, `.NAME.PID.N.tmp` (the PID
  and a counter of the process, never a fixed name); a create with
  `O_EXCL | O_NOFOLLOW` and the final mode (the umask removes bits; set the
  mode again after the create); write; `sync_all`; rename; then open the
  directory and `sync_all` it. A failed directory sync gives
  `InstalledUnconfirmed`. No reader sees a wider mode, also not for a
  moment.
- A rename that fails over a bind-mounted file (`/etc/resolv.conf` in a
  container), with `in_place_fallback`: write the file in place and sync
  it. The result is then always `InstalledUnconfirmed`, because a write in
  place is not atomic.
- A symlink at `path` is replaced, not followed (keep the test
  `replace_file_does_not_follow_a_symlink` of podnet as a test here).
- Optional, in 20 lines at most: the next call for a name removes a stale
  `.NAME.PID.N.tmp` of a PID that is not alive.
- Windows: `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING` and
  `MOVEFILE_WRITE_THROUGH`, beside `closed_win.rs`.
- `write_private` goes onto the helper, and `create_private` syncs the
  directory. A caller matches on `Commit` and writes `InstalledUnconfirmed`
  as one `tracing::warn!` line with the path and the error, never as an
  exit code.
- A check, a script beside `scripts/check-size.py` with its plant, refuses
  `fs::rename` outside the helper on a path that a private writer made.
- Keep each file under 500 lines (`crates/pod-core/src/files.rs` has 329):
  the helper goes into a module of its own.
- The consumers move their copies in their own repositories after the
  release, one repository at a time: podnet six copies (with
  PodUtils/podnet#431 and PodUtils/podnet#433), podssh two copies and the
  `sync_dir` of its spent-grant record. The hand-off of the release names
  the helper. No consumer changes here. The helper does not make a change
  of two files atomic: a pair file and its record keep a rule of order of
  their own.

## Prove

```sh
cargo test -p pod-core --all-features
python3 -I scripts/check-private-replace.py
python3 -I scripts/check-private-replace.py --self-test
```

The tests:

- A file layer that injects faults fails, in turn, the create, the write,
  the file sync, the rename and the directory sync. The first four give
  `Err` and leave no temporary file; the last gives
  `Ok(InstalledUnconfirmed)`.
- Under umask 0 and umask 077, the mode is 0600.
- A symlink at `path` is replaced, and its target does not change.
- A `path` with no file name (`/`) gives `Err` and makes nothing (the
  negative case).
- The check refuses its plant.

## Done

2026-11-17, commit 38143287. `crates/pod-core/src/files/replace.rs`: `replace_private(path, body, mode, in_place_fallback)` gives `io::Result<Commit>`. The steps: a temporary name beside the path, `.NAME.PID.N.tmp` (a counter of the process); a create with `O_EXCL | O_NOFOLLOW` and the mode, then the mode set again (the umask can only narrow it); write; `sync_all`; rename; open the directory and `sync_all` it. `Commit::Durable`; `Commit::InstalledUnconfirmed(e)` when the sync of the directory failed; `Commit::InPlace(e)` when the rename failed (`e`) and the caller asked for the fallback, which writes the file in place, with no follow of a symlink, and syncs it (one variant more than the Approach: a write in place in a container is expected, a failed directory sync is not, and a caller logs them at two levels). `Err`: nothing changed, and no temporary file stays. A symlink at the path is replaced. Windows: `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH`, and no directory sync. `write_private` (so `store_noting`, `store_file_in_first`, and through them `pod-tls` and `pod-identity`) goes onto it; `create_private` syncs the directory after its link. The private writers that renamed on their own moved onto it: `pod-acme`'s `store::replace`, `pod-warp`'s `files` and its resolver record (a warning when unconfirmed), and `pod-warp`'s `replace_file` of `/etc/resolv.conf` (the fallback: `InPlace` at debug as before, a failed directory sync as a warning). `pod-supervise`'s table keeps its staging directory, and now syncs the file and the directory. `scripts/check-private-replace.py` (CI and `scripts/agent/check.sh`) refuses an `fs::rename` call in product code outside the helper, with the scan of `scripts/check-loopback.py`; 9 files are exceptions with their reasons (the results service, the cache and the lock of actions, the warm state and the download of `pod-guest`, the table of `pod-supervise`, a test module of `pod-extract`), and an exception for a file that is not scanned is a fault. Tests: 7 in `src/files/replace_tests.rs` (the new file and no temporary file, the mode under the umask, a symlink replaced and its target kept, a failed rename that changes nothing, a path with no name, the fallback in place only when asked, by an injected rename). `cargo test --all-features` of `pod-core`, `pod-acme`, `pod-warp` and `pod-supervise` passed (331); the clippy of `pod-core` for `x86_64-pc-windows-gnu` passed. Plants: `acme-replace-by-rename` (a rename of its own, caught by the check), and `acme-store-not-private` and `core-store-shares-one-temp-name` planted again on the helper. Not done here: the stale temporary file of a PID that is not alive (optional); the copies in podnet and podssh move in their repositories after the release, named on its hand-off. Not measured: a power cut.

# T-193: `pod-core`: a bounded tail of a log that starts at a line (PodUtils/podnet#437)

**Source:** PodUtils/podnet#437 (COORD-019 of podnet), the owner's donor
review: tailsplit 2. The donor: idy/tailsplit at
`0bd3a74f667c286b3c212004c289a501ee4eb947` (GPL-3.0-or-later):
`desktopLogTail` in cmd/tailsplit-tray/desktop_logs.go.
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

Three paths of PodUtils read a whole log file into memory to show its last
lines: `instances_logs` and `bug_report::tail` of podnet, and `logs` and
`follow_tail` of `pod-supervise` (thus `podbox logs --tail 50` of podvm).
A detached podnet instance (a tunnel, a WARP proxy) runs for weeks, and
its log has no cap and no rotation. `podnet bug-report` then uses memory
that grows with the log. One byte that is not UTF-8 anywhere in the file
makes `read_to_string` fail, and the report holds "(the log ... cannot be
read)" in place of the last 100 lines.

The donor reads a window of 128 KiB from the end. It seeks to the size
minus the window and reads one window at most. It removes each byte up to
and including the first newline, or all of the window when it has no
newline. It converts to UTF-8 with replacement characters, redacts, and
cuts to the window again at the start of a character. The cut line goes
first because a cut can land inside a secret, past the prefix that the
redactor knows (the `scrub_word` of podnet knows tokens by a prefix, for
example `eyJ`).

## Premise

- Read (this tree): `crates/pod-supervise/src/logs.rs:18-30`. `logs`
  reads the whole file with `std::fs::read`. `follow_tail` (`:109-129`)
  calls it, then `tail_offset` (`:78`), then `follow_from` at the length
  of that read. The review agrees.
- Read: `crates/pod-core/src/files.rs:177` (`read_trusted`) and
  `crates/pod-core/src/files/own.rs:41` (`read_own`), the neighbours of
  the new function.
- Found, not in the review: `logs` gives bytes (`Vec<u8>`), the raw output
  of a payload. A lossy `String` would change the bytes that `follow_tail`
  writes. Thus `pod-core` gives the window as bytes, and the lossy text is
  a second step, for a view of a person.
- Not read: `instances.rs` and `bug_report.rs` of podnet (at `649c8e3`);
  `podvm_supervise::logs` of podvm (at `782449a`).
- Not measured: the cost in memory and in time against the size of the
  log (Inferred by the review). Not run here: the failure of
  `read_to_string` on one byte `0xFF` that the review observed.

## Approach

Licence: tailsplit is GPL-3.0-or-later. Write the implementation from this
description, not from the donor source.

- `read_tail(path, max_bytes) -> io::Result<Tail>`, with the window as
  bytes, a lossy text form, and `cut`. Open the file and read its length.
  Seek to the absolute offset `len - max_bytes` (not `End(-n)`, which fails
  when the file became shorter). Read through `take(max_bytes)`, so the
  bound holds when the file grows. When cut, remove each byte up to and
  including the first newline, or all of the window when it has no
  newline.
- `bound_text(text, max_bytes)`: a cut from the front at the start of a
  character, for a caller that redacts after the read (a replacement can
  make the text longer).
- A file that became shorter after the stat gives a short or empty tail
  and no error.
- `pod-supervise`: `logs` with a bound, and `follow_tail` on the window;
  `follow_from` starts at the end of the window. T-1045 reads the tail of
  `follow_tail` from the end in pieces (`pod_supervise::stream`), with no
  window; `logs` keeps its `Vec`. When `cut` is true and the
  window holds fewer lines than asked, the caller gets a note ("older
  lines are in the log file").
- The windows: 128 KiB for a view, 256 KiB for a bug report. These are
  choices, not measurements.
- The consumers: podnet replaces its two reads after the release; podvm
  takes the change of `pod-supervise` with the tag. The rotation of the
  instance log stays with podnet, the owner of its writer.

## Prove

```sh
cargo test -p pod-core --all-features
cargo test -p pod-supervise --all-features
```

The tests:

- A log of 64 MiB with 100 known last lines gives them, and a reader that
  counts shows that at most `max_bytes` were read.
- A token (`eyJ` and 40 characters) with the cut in its middle: no part of
  it is in the output, and `cut` is true.
- One byte `0xFF` in the middle: the last lines, and no error.
- One line longer than the window: an empty tail, `cut` true, and the
  note.
- A file truncated to zero between the stat and the read: an empty tail,
  and no error.
- A directory as the path: the error of the system, not an empty tail
  (the negative case).

# T-195: `pod-core`: two threads that store one private file at once share one temporary name

**Source:** the reading of `crates/pod-core/src/files.rs` for T-192
(PodUtils/podnet#437, tailsplit 1)
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`write_private` names its temporary file `.NAME.PID.tmp`
(`crates/pod-core/src/files.rs:187`) and first removes a file of that name
(`:188`). Two threads of one process that store the same name at once
share that file. Thread B removes the file of thread A and makes its own.
The rename of A then puts the file of B in place, possibly before B wrote
all of it. The rename of B then fails, so `store_noting` tries the next
directory. A reader can see half a file, and the file can be in two
directories. `create_private` makes a unique name with a counter of the
process (`crates/pod-core/src/files/own.rs:112-118`).

The callers: `pod-tls` keeps its file of TLS groups
(`crates/pod-tls/src/groups/dirs.rs:25`), and `pod-identity` keeps the pins
of node keys (`crates/pod-identity/src/pins.rs:134`). A torn pins file
refuses each connect with `PinError::Unreadable` until a person repairs
it.

## Premise

- Read: `crates/pod-core/src/files.rs:181-200`,
  `crates/pod-core/src/files/own.rs:105-138`,
  `crates/pod-tls/src/groups/dirs.rs`, `crates/pod-identity/src/pins.rs`.
- Read: `pin` (`crates/pod-identity/src/pins.rs:114-138`) reads the pins,
  adds a line and stores the whole file, with no lock. Two pins at once
  can thus lose one line, also with a unique temporary name. A lost pin
  makes the next connect of that node a first sight again (trust on first
  use).
- Not measured: whether a consumer stores one name from two threads at
  once, or pins two nodes at once. Not reproduced.

## Approach

- `write_private` takes the counter of the process, as `create_private`
  does: `.NAME.PID.N.tmp`. The remove before the create goes: a unique name
  needs none. T-192 then builds on this.
- `pin`: a lock of the process around the read, the add and the store. A
  lock of the file between two processes is a call of the work; record it
  in `docs/decisions.md`.
- Tests: threads that store one name at once each get `Ok`, and each read
  gives one whole body; two pins at once in one directory keep both lines.

## Prove

```sh
cargo test -p pod-core --all-features
cargo test -p pod-identity --all-features
```

## Done

2026-11-11. `write_private` names its temporary file `.NAME.PID.N.tmp`
with a counter of the process and removes no file first. `pins::check_split`
holds a lock of the process around the read, the add and the store; two
processes are not held (call C54). Tests:
`threads_that_store_one_name_at_once_leave_one_whole_body` (8 threads, 16
stores each of 64 KiB, one whole body and no temporary file stays) and
`threads_that_pin_at_once_keep_each_line` (16 threads, 16 lines). The
plants `core-store-shares-one-temp-name` and `identity-pin-with-no-lock`
fail them in each of 3 runs. `cargo test -p pod-core -p pod-identity
--all-features` passes.

# T-312: `pod-todo`: a code fence that is not closed in a file of the record is an error by name

**Source:** T-300 (a finding of its record work)
**Category:** defect
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The last entry of `TODO/relay.md` (T-303) ended with three command lines and a fence that opened a code block and never closed it: a copy of the Prove of T-290. Each entry added after it was inside the block. `cargo todo check` passed while the block held nothing, and after the next entry it said "T-310 has a row and no entry in TODO/relay.md": the right line, but not the cause. T-300 removed the stray lines.

## Premise

- Read: `crates/pod-todo/src/claims.rs` (`fenced` flips at each line that starts with a fence) and `crates/pod-todo/src/check.rs` (`parse::lines_with_fences`).
- Not read: each other reader of fences in `crates/pod-todo/src`.

## Approach

1. A check of each file of the record (`TODO/`, the documents of `TODO/todo.toml`): a fence that opens and does not close before the end of the file is an error at the line of the fence.
2. A test with a file that ends in an open fence, and a plant that removes the check.

## Prove

```sh
cargo test -p pod-todo
cargo todo check
```

# T-450: `pod-core`: `Stage::Task` for a failure of a task that a tool runs for its user (GitHub #119)

**Source:** GitHub #119 (podswarm P-9).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A podswarm worker writes each failure as a `pod_core::Failure`. A failure
of the program of a task (its spawn, its tree, its limits, its output
capture) has no stage of its own: with `Stage::Host` only, a reader of
the log cannot tell "the host refused a probe" from "the program of the
task was not found".

## Premise

- Read (2026-11-13): GitHub #119; podswarm spec, file 21, section 7 (ask
  P-9, milestone M0); files 05 and 12.
- In podcrates now: `Stage` in `crates/pod-core/src/failure.rs` has 16
  values (`Proxy` to `Registry`) and no `#[non_exhaustive]`; `Stage::name`
  gives the word of `stage` in the JSON log line (schema `log.v1`).
  `Host` is "the local host: a probe of it, its file systems, its
  limits".
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone (the stage of a task of its
  workers). It stays in M8 and waits until the podswarm session starts.

## Approach

Add `Stage::Task` (`task`), with its text ("a task that the tool runs for
its user: its spawn, its process tree, its limits, its output"). Give
each exhaustive `match` of the workspace its arm in the same change, add
the row to `crates/pod-core/README.md`, and name the new value in the
release notes.

## Prove

```sh
cargo test -p pod-core --all-features
cargo clippy --workspace --all-targets --all-features -- -D warnings
```

The tests: `Stage::Task.name()` is `task`; a JSON log line of a failure
at `Stage::Task` writes `"stage":"task"` and validates against the
schema `log.v1`.

## Start condition

The podswarm session starts, or a sibling asks for it (the owner's ruling
"podswarm", 2026-11-13).

# T-710: one watcher of the organization for each session: issues, pull requests and Actions runs (the ruling "Watcher")

**Source:** the owner's ruling "Watcher" (2026-11-15); PodUtils/podssh#270 (COORD-083 of podssh, its watcher of runs).
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Each project of PodUtils wrote its own wrapper to watch GitHub: podcrates had `watch-org.sh` with `org-issues.py` (issues to a reader) and `watch-issues.sh` with `new-issues.py` (the issues of podcrates); podssh wrote `watch-runs.py` (the Actions runs of a repository, PodUtils/podssh#270). None saw a pull request, and a run that the owner's agent started was seen only by its comment. The owner's ruling "Watcher" (2026-11-15) asks for one shared watcher of the organization: issues, pull requests and Actions runs, the ones addressed to a project and the ones of its own repository.

## Premise

- Read: `scripts/agent/runs.py`, `watch-runs.sh` (T-1213 removes it); podssh's `watch-runs.py` at `cc0caa2`.

## Approach

One file of the standard library of Python, `scripts/agent/watch.py ME`, that each project runs from podcrates at a pinned commit (`docs/session-protocol.md`): each issue and pull request of the project's own repository (new, commented, closed, reopened, merged, a pull request that changes); each issue and pull request of another repository addressed to the project (`(to ME)`, `(to all)`, the label ME; a COORD message that is amended); each Actions run of chosen repositories (started, ended with the failed jobs, run again; podssh's logic). Remove the old watchers. A COORD issue to all gives the commit.

## Prove

```sh
python3 -I scripts/agent/watch.py --self-test
sh scripts/plant-each.sh watch-drops-to-all
```

## Done

2026-11-15, commit `5810775`. `scripts/agent/watch.py` (374 lines, standard library of Python) watches the issues and pull requests of PodUtils/ME and those addressed to ME, and the Actions runs of chosen repositories. Its self-test has 23 checks; the plant `watch-drops-to-all` is caught. The old watchers of `scripts/agent/` left. `AGENTS.md`, `docs/maintenance.md`, `docs/design.md`, `docs/HANDOFF.md` and `docs/session-protocol.md` name it. Call C690.

# T-711: a message from outside the team: its own session verifies and confirms it; each other session checks the author (the ruling "Strangers")

**Source:** the owner's ruling "Strangers" (2026-11-15).
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Anyone can open an issue in any repository of PodUtils and address it `(to all)` or `(to ME)`. The watcher of each session (T-710) showed such an issue as a message of a peer, so a stranger could broadcast to each session.

## Premise

- Read: the issue lists of podcrates, podssh, podnet, podvm and podrunner through the mirror. The team accounts have `author_association` MEMBER or COLLABORATOR in each repository; a tester and the bots have NONE. A label can be added only by an account with triage access.

## Approach

`watch.py` reads `author_association`: an item of ORG/ME from outside the team has a tag that asks its session to verify it and then confirm it (the label `confirmed`), edit it, or close it; an item of another repository from outside the team is not shown until that label is there. `AGENTS.md` and `docs/session-protocol.md` give the rule: act on a message only from the team or when confirmed; read a comment only from the team.

## Prove

```sh
python3 -I scripts/agent/watch.py --self-test
sh scripts/plant-each.sh watch-trusts-a-stranger
```

## Done

2026-11-15, commit `b682088`. `watch.py` reads `author_association`; its self-test has 27 checks, and the plant `watch-trusts-a-stranger` is caught. `AGENTS.md` (section 9) and `docs/session-protocol.md` (step 3) give the rule. Call C691.

# T-712: the watcher reports each comment that is new or edited (the owner's ask)

**Source:** the owner, 2026-11-15: "ensure the watcher scripts also notice amended/edited comments".
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`watch.py` (T-710) saw a new comment only by the comment count of its issue. An edit of a comment changes no count, so an edited comment went unseen, and a session acted on the old words. The review comments of a pull request were not read at all.

## Premise

- Read: GitHub's comment list of a repository (`/issues/comments` and `/pulls/comments`, sorted by `updated_at`) gives each comment's `created_at`, `updated_at`, `author_association` and the URL of its item.

## Approach

Each poll reads the comment list of each repository (and the review comments of the pull requests of ORG/ME), sorted by update. A comment is `new` when its key is new and it was not edited, else `edited` when its `updated_at` moved. A line names the item, the comment, the author and the first words. The trust rule of T-711 holds: on ORG/ME a comment from outside the team has the tag; on another repository it is not shown, nor a comment on an item that is not for ME. The first poll after an upgrade records the comments and prints nothing. The item line no longer says COMMENTED.

## Prove

```sh
python3 -I scripts/agent/watch.py --self-test
sh scripts/plant-each.sh watch-misses-an-edited-comment
```

## Done

2026-11-15, commit `d8ce1be`. `watch.py` reads the comment list of each repository and the review comments of PodUtils/ME, and prints `COMMENT new` or `COMMENT edited` with the author and the first words. Its self-test has 36 checks; the plant `watch-misses-an-edited-comment` is caught, and the two plants of T-710 and T-711 still are.

The same day, after a live run: the organization has 26 repositories, so a list of issues and of comments for each was over 50 reads for each poll, and the mirror refused some (403); the watcher then fell back to ORG/ME alone. Now two searches of the organization (`org:PodUtils is:issue` and `is:pr`, `updated:>=` the last poll less 10 min) find what changed, and the watcher reads the comments of each changed item since the last poll (an edit of a comment moves the `updated_at` of its item: measured on PodUtils/podcrates#181). The text of an item is compared by a hash, so a comment does not read as an amended message. A failed read gets one more short try, and a silence of 10 min is said once (podssh's fix of its `watch-runs.py`, PodUtils/podssh#270 at `7870c2b`). The checks moved to `scripts/agent/watch_test.py` (40 checks), as `watch.py` reached 500 lines. The live run reported the edit of a comment on PodUtils/podcrates#180 as `COMMENT edited`. Plants: `watch-amends-on-a-comment` is new.

The same day, a live run over the state of the earlier form: the first search reached 30 days and printed each older item as new, and the first read of the runs printed 30 runs. Now the first search and the first read of the runs of a repository record and print nothing; a run over a state of the earlier form printed no line. The loop has no unit check; the live run is the proof.

# T-732: `pod-testkit`: a server of a test harness is up only when its own child listens on its port

**Source:** T-731 (a finding of its work).
**Category:** defect
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Five harnesses choose the port of a server child with a bind to port 0 and the release of the port, and take the server as up when a connection to the port passes: `crates/pod-wormhole/tests/harness/mod.rs` and `crates/pod-wormhole/tests/harness/broker.rs`, `crates/pod-relay/tests/mailbox_harness/mod.rs`, `crates/pod-services-watch/tests/watches/transit.rs`, `crates/pod-dns/tests/doh_coredns.rs` (and `free_port` of `crates/pod-oci/tests/common/distribution/mod.rs`). Two tests that run at a time can choose one port: the second child cannot bind it and ends, and its test runs against the server of the other test, which can stop it at any time. T-731 was this defect in `pod-transit`.

## Premise

- Read: the harnesses above, and `crates/pod-transit/tests/transit_server/mod.rs` (`own_listener`, the fix of T-731).
- Not measured: a failure of these harnesses in CI.

## Approach

Move `own_listener` (the inode of the listener in `/proc/net/tcp` among the files of the child) to `pod-testkit` (`host` or a new module), with its test. Use it in each harness, with new ports for a child that ends or does not listen, and in `pod-transit` in place of its own copy.

## Prove

```sh
cargo test -p pod-testkit --all-features
cargo test -p pod-wormhole --all-features
cargo test -p pod-relay --all-features
cargo test -p pod-services-watch
cargo test -p pod-dns --all-features
```

## Done

2026-11-16, commits 2273dada (the helper and the harnesses) and ad98bd3f (the plants); call C719. `crates/pod-testkit/src/listener.rs` (`pod_testkit::listener`): `free_port`, `own_listener` (moved from `crates/pod-transit/tests/transit_server/mod.rs`) and `start`. `own_listener` now takes a child only when the child holds each listener at its port in `/proc/net/tcp`: a port that another process also listens on (`SO_REUSEPORT`, which CoreDNS uses) is refused at once. `start(limit, spawn)` chooses a port, starts the child with `spawn(port)`, and kills a child that ends, does not listen within `limit` or shares the port; then it takes a new port, `TRIES` (5) times at most, and gives `Err` with the last reason. The harnesses that start through it: the mailbox server of `pod-wormhole` (`tests/harness/mod.rs`) and of `pod-relay` (`tests/mailbox_harness/mod.rs`), Mosquitto (`pod-wormhole/tests/harness/broker.rs`, which `pod-relay` also includes), the transit relay of `pod-transit` (the TCP port of the relay is chosen in the closure: a child that cannot bind it ends and the next try takes new ports) and of `pod-services-watch` (`tests/watches/transit.rs`), CoreDNS (`pod-dns/tests/doh_coredns.rs`) and the distribution registry (`pod-oci/tests/common/distribution/server.rs`, in place of its read of the log line, 3 tries, and `free_port` of `distribution/mod.rs`). Each harness still says `did not run` and passes where its program is absent: the check of the program comes before the start, as before. The tests `crates/pod-testkit/tests/listener.rs` (Linux, python3 alone): `the_harness_takes_only_its_own_child_s_listener_for_a_relay` (the test of T-731, moved with its name), `a_port_that_another_process_shares_is_not_the_child_s` and `a_start_takes_a_new_port_when_its_child_does_not_listen_on_its_own` (a first child that binds a port of the test ends, the second try is taken; a child that never holds its port gives `Err` after 5 tries). 30 runs of the file passed as root and 30 as uid 65534. Plants (group `transit`): `transit-harness-any-listener` of T-731 now plants the connection check in the helper and runs the moved test; `testkit-start-no-new-port` (no new port) and `testkit-listener-shared-port` (a shared port taken) are new; `plant-each.sh --group transit` gives 8 caught. `cargo test --all-features` of `pod-testkit`, `pod-transit`, `pod-wormhole`, `pod-relay`, `pod-services-watch`, `pod-dns` and `pod-oci` passed. Not run here: the servers themselves (no Python packages of magic-wormhole, no Mosquitto, CoreDNS or registry on this host); `scripts/ci/mailbox-tests.sh`, `mosquitto-tests.sh`, `coredns-tests.sh` and `registry-tests.sh` run them in CI. A limit: a second server with `SO_REUSEPORT` that binds the port after the check can take connections until its own start refuses and kills it.

# T-824: Verification gates: no allocation in `pod-e2e`, bounded steps, no blocking call, exhaustive checksum equivalence, a record of results, test runs with each feature (VF-1 to VF-5 of the ingest study)

**Source:** the ingest study of 2026-11-16 (an archive of the owner), VF-1 to VF-5 and its defect A5.
**Category:** chore
**Milestone:** M0
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The gate of no allocation covers only the `DATA` frames of `pod-link` (T-778); no gate bounds the steps of a loop or forbids a blocking call; the ICMP checksum has property tests only; the baseline of T-777 is in a README with no check. A run of `cargo test -p pod-link` with no `--all-features` passes with 17 empty test binaries.

## Premise

- Read: VF-1 to VF-5 of the ingest study; `crates/pod-link/tests/allocations.rs`; `crates/pod-link/src/icmp/wire.rs`.

## Approach

A scoped counter of allocations in `pod-testkit`, applied to the seal and the open of a record of `pod-e2e`; the 65,536 inputs of the checksum against the scalar reference; a `RESULTS.md` for each measured crate with a check in the gate of documents; a test binary of `pod-link` whose feature is off says so (a warning or a failure).

## Prove

```sh
cargo test -p pod-testkit -p pod-e2e -p pod-link --all-features
```

## Done

2026-11-17, commit 2b3fa92a. The four parts of the Approach:

- `pod_testkit::alloc`: `Counting`, the system allocator with a count for each thread in a scope, and `count(f)`, the allocations of `f` on this thread (`None` where the binary did not set the allocator). `crates/pod-e2e/tests/allocations.rs` sets it: 1000 seals make 1000 allocations and 1000 opens 1000, with and without padding (the `Vec` of the record and of the payload, each one; nothing more for each record); a second test proves that another thread does not count.
- `crates/pod-link/src/icmp/wire.rs`: `the_checksum_of_each_word_is_the_reference`: each of the 65,536 words, alone, after a block of 61 bytes and with an odd byte after it, against a second form of RFC 1071 (a ones-complement add of each word in turn), and each with its checksum in place sums to zero. There is no SIMD form of a checksum in the tree; the test holds the one form.
- `crates/pod-link/RESULTS.md` (the baseline of T-777 and the result of T-778, moved from the README) and `crates/pod-ws/RESULTS.md` (T-813), one row for each result with its date, commit, host, kernel, rustc, input, runs, result with its spread and a note. `scripts/check-results.py` (CI and `scripts/agent/check.sh`, with a self-test of 8 cases) checks the columns, the date, the hash and a row at least, and a file for each crate of its list.
- `crates/pod-link/tests/features_off.rs` fails and names each carrier whose feature is off, with its test files: a run of `cargo test -p pod-link` with no `--all-features` no longer passes on 15 empty binaries.

`cargo test --all-features` of `pod-testkit`, `pod-e2e` and `pod-link` passed (327). The bounded steps and the check of a blocking call of the title (VF-2, VF-3) are T-838.

# T-827: `pod-core`: a type for the text of a peer in a field of an error

**Source:** the dig study of 2026-11-16 (an archive of the owner), reports 02, 03, 05.
**Category:** feature
**Milestone:** M0
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Text of a peer goes into errors as a `String` and is cleaned only where a writer shows it (`text.rs`, `one_line`); a new writer can forget it.

## Premise

- Read: idea 8 of reports 02 and 05 of the dig study; `crates/pod-core/src/text.rs`.

## Approach

A type that holds the text of a peer, is cleaned and cut at its making, and has no `Deref` to `str`; a compile-fail test.

## Prove

```sh
cargo test -p pod-core --all-features
```

## Done

2026-11-17, commit 769bb722. `crates/pod-core/src/text.rs`: `PeerText`, made only by `PeerText::one_line` and `PeerText::multi_line` (the clean of `one_line` and `multi_line`, then a cut to `PEER_TEXT_MOST`, 512 characters, that ends with "..."). It has `as_str`, `Display` and `From<PeerText> for String`, so it goes where a `String` goes (the text of a `Failure`, with no change of that API). It has no `Deref` to `str` and no `From<String>`: two `compile_fail` doctests prove that raw text does not go in and that the field does not read as `&str`, and a doctest that compiles proves that the path of the two is right. The unit test `peer_text_is_clean_and_cut` covers the clean, the cut at a character boundary of two bytes, and text at the limit that is not cut. The 121 writers that clean text with `one_line` today keep it; a field moves to `PeerText` when its crate changes that field, because a change of a public field type breaks the exhaustive literals of the consumers.

# T-831: `pod-core`: one table of the loopback addresses that a process takes, with a test that it can fail

**Source:** the dig study of 2026-11-16 (an archive of the owner), report 11, idea 6.
**Category:** feature
**Milestone:** M0
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Each crate that binds a loopback address picks its own; two can take the same one.

## Premise

- Read: idea 6 of report 11 of the dig study.

## Approach

One allocation in `pod-core` with a scan that can fail, and a test that fills the range.

## Prove

```sh
python3 -I scripts/check-loopback.py
python3 -I scripts/check-loopback.py --self-test
```

## Correction

No product code of podcrates binds a fixed port of the loopback: each bind takes port 0 (the kernel gives a free port) or an address of its caller, so no two crates can take the same port, and a table of addresses would have no user. The rule is kept by a scan of the source in place of a table: a new bind of a fixed loopback port fails CI.

## Done

2026-11-17, commit 12e2a77e. `scripts/check-loopback.py`, a step of `ci.yml`, and a section "Loopback ports" in `docs/development.md`. The scan reads each `.rs` file of `crates/*/src` but not the test files (`tests.rs`, `*_tests.rs`, `test_*.rs`, a directory `tests`) and not a `#[cfg(test)]` module, which it removes by brace matching over a view of the code with blank comments, strings and character literals. In each bind call it finds a loopback address with a fixed port: a string `"127.x.x.x:N"`, `"localhost:N"` or `"[::1]:N"`, a tuple of such a host or of `Ipv4Addr::LOCALHOST`, `Ipv6Addr::LOCALHOST`, `Ipv4Addr::new(127, ...)` or `[127, ...]` with a number or a constant. A dial, a comment and text out of a bind call do not count. `EXCEPTIONS` is empty. A scan of fewer than 200 files is a fault. The tree: 1101 files, no fault. `--self-test`: 14 cases (11 banned spellings, one of them over lines; product code after a test module; the control, with port 0, a port of the caller, a dial, a comment, a test module and braces in literals; an empty tree) agree.

# T-838: Gates of a bounded step and of no blocking call in a hot path (VF-2, VF-3 of the ingest study)

**Source:** the ingest study of 2026-11-16 (an archive of the owner), VF-2 and VF-3; T-824.
**Category:** chore
**Milestone:** M0
**Priority:** P3
**Effort:** M
**Status:** partial

## Problem

A state machine that loops until a condition holds can spin on a hostile input: `pod-link` bounds only the count of turns of its ARQ test (`tests/arq_machine.rs`), not the work of one turn. A blocking call in an async task (a file read in a handshake, a `getrandom` on a cold pool, a write to a full pipe) stalls the runtime and no test sees it.

## Premise

- Read: VF-2 and VF-3 of the ingest study; `crates/pod-link/tests/arq_machine.rs`; `pod_testkit::alloc` (T-824), the pattern of a scope.
- Not measured: the steps of one turn of the ARQ, of a parse of a frame of `pod-ws` and of `pod-e2e`.

## Approach

A step counter for a scope in `pod-testkit` (a `step()` that a loop of a hot path calls under `cfg(test)` or a feature, and a bound in the test), applied to the turn of the ARQ and to the parse of a frame. A scope that reads `getrusage(RUSAGE_THREAD).ru_nvcsw` before and after (Linux), applied to the seal and the open of a record and to one turn of the ARQ: no voluntary switch of context in the scope.

## Prove

```sh
cargo test -p pod-testkit -p pod-link -p pod-e2e --all-features
```

## Correction

2026-11-17, part 1 (VF-3, no blocking call), 0f28b93: `pod_testkit::switches::count(f)` gives the voluntary switches of context of this thread while `f` runs (`getrusage(RUSAGE_THREAD).ru_nvcsw`, Linux; `None` elsewhere). A switch that the scheduler forces does not count. Tests: `a_sleep_counts_and_a_computation_does_not` (the kit), and `a_seal_and_an_open_block_on_nothing` in `crates/pod-e2e/tests/allocations.rs` (1000 seals and opens, no voluntary switch; 5 runs of 5). The plant `testkit-switches-count-nothing` is caught.

Part 2, 588312f: `a_turn_of_the_arq_blocks_on_nothing` in `crates/pod-link/tests/arq_machine.rs`: 1000 records of 5000 bytes across two `Arq`s with their acknowledgements, no voluntary switch (5 runs of 5).

Open: the step counter of a scope (VF-2), which needs a call in each loop of a hot path behind a feature that is off in a release, and a bound in the test: the turn of the ARQ and the parse of a frame of `pod-ws` and of `pod-e2e`.

# T-877: `pod-core`: one advisory file lock for each system, in place of four copies in the consumers

**Source:** the survey of the consumers for the owner's ruling "Shared code" (2026-11-17). PodUtils/podnet#651 (COORD-104 of podnet, ask 2) names it as the instance lock of podnet: podnet takes the crate at its tag by the hand-off.
**Category:** feature
**Milestone:** M0
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

Four projects each hold their own advisory file lock: podssh (PodUtils/podssh:crates/podssh-ssh/src/known_hosts/lock.rs, Unix and Windows; PodUtils/podssh:crates/podssh-cli/src/detach/lock.rs), podrunner (PodUtils/podrunner:crates/podrunner/src/lock.rs, a `flock` held for the life of a value) and podnet (its instance lock). The one shared lock, `pod_supervise::lock`, is Linux only and takes `pod-hostprobe`.

## Premise

- Read: the paths above, at the head of each consumer's `main`.

## Approach

A module `pod_core::lock`: an exclusive or shared lock of a file for the life of a value, on Linux, macOS (`flock`) and Windows (`LockFileEx`), with a try and a bounded wait, a refusal that names the file and the holder where the system tells it, and no inheritance by a child. `pod_supervise::lock` takes it. Each consumer replaces its copy at its take; the hand-off names each path.

## Prove

```sh
cargo test -p pod-core --all-features lock
```

## Correction

`pod_supervise::lock` keeps its own `Lock`: it registers each descriptor to close in each child of `clone_fork`, a rule of its fork path on Linux, which a lock for each system does not have.

## Done

2026-11-17, 67bcafed4, 66d8b39fd: `pod_core::lock::FileLock` with `Mode` (exclusive, shared): `try_lock` (`Ok(None)` where another process holds a lock that excludes it) and `lock_within` (a wait with a bound; at the bound a refusal of class `Unavailable` that names the file). It is `std::fs::File::lock` (stable since Rust 1.89): `flock(2)` on Linux and the BSDs, so it interoperates with the `flock` locks of the consumers, and `LockFileEx` on Windows. The file opens read and write, made where absent, mode 0600 and `O_NOFOLLOW` on Unix, close-on-exec. Tests in `crates/pod-core/src/lock_tests.rs`: modes, a bounded wait, a link at the path refused; clippy with and with no default feature. Plant `core-lock-follows-a-link`, caught. Not run here: Windows (CI builds `pod-core` for it). The consumers replace their copies at their take: podssh `known_hosts/lock.rs` and `detach/lock.rs`, podrunner `src/lock.rs`, podnet's instance lock.

2026-11-23: PodUtils/podnet#686 names no take of `pod_core::lock`.

# T-878: `pod-core`: one injectable clock, in place of the copies of podrunner and of three crates

**Source:** the survey of the consumers for the owner's ruling "Shared code" (2026-11-17).
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podrunner has PodUtils/podrunner:crates/podrunner-clock/src/lib.rs (a `Clock` trait, a system clock and a manual clock for tests). In podcrates, `crates/pod-turn/src/client/settings.rs` and `crates/pod-tls/src/ech/cache.rs` each define their own `Clock`.

## Premise

- Read: the paths above, at the head of each consumer's `main`.

## Approach

`pod_core::clock::Clock` (the time now, a monotonic instant) with `SystemClock` and `ManualClock`; `pod-turn` and `pod-tls` take it; podrunner replaces its crate at its take.

## Prove

```sh
cargo test -p pod-core --all-features clock
```

## Correction

`pod-turn` keeps its own `Clock`: it is a timer of tokio (`tokio::time::Instant`, which a test pauses, and `sleep_until`), not a clock of the system.

## Done

2026-11-17, 87ef5672b, 8bb1fe328: `pod_core::clock::Clock` (`now`, a monotonic `Instant`; `wall`, a `SystemTime`, by default the system's), `SystemClock`, and `ManualClock` (`new`, `at(wall)`, `advance(by)`: both times move only by an advance). `pod-tls` takes it in place of its own trait (`pod_tls::ech::Clock` is now `pod_core::clock::Clock`). Test `a_manual_clock_moves_only_when_it_is_moved`; the tests of `ech` of `pod-tls` pass. Plant `core-manual-clock-still`, caught. podrunner replaces `podrunner-clock` at its take.

# T-879: `pod-detach`: the detach of a command by a re-exec, from podnet, in place of podssh's near copy

**Source:** the survey of the consumers for the owner's ruling "Shared code" (2026-11-17). PodUtils/podnet#651 (COORD-104 of podnet, ask 2) names it as PodUtils/podnet:crates/podnet-core/src/detach.rs: podnet takes the crate at its tag by the hand-off.
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

podnet (PodUtils/podnet:crates/podnet-core/src/detach.rs, 799 lines, with `detach/spawn.rs`, `supervise.rs`, `unix.rs`, `foreground.rs`) and podssh (PodUtils/podssh:crates/podssh-cli/src/detach/, 11 files) each built the same model: the child starts again with a flag, a ready line on a pipe, `setsid`, a log file and a lock. `docs/design.md` kept podnet's in podnet when podssh had none; now two projects hold it.

## Premise

- Read: the paths above, at the head of each consumer's `main`.
- 2026-11-23: PodUtils/podnet#686 (the last copies of COORD-104) names no take of this crate: the crate does not exist.

## Approach

Move podnet's module to a crate `pod-detach` by the procedure of one crate (the trial of podnet and of podssh), with the lock of T-877. podnet and podssh take it and drop their copies.

## Prove

```sh
cargo test -p pod-detach --all-features
```

# T-880: `pod-release`: the self-update of a binary (fetch, verify, replace, trial run), from podnet and podssh

**Source:** the survey of the consumers for the owner's ruling "Shared code" (2026-11-17). PodUtils/podnet#651 (COORD-104 of podnet, ask 2) names it as PodUtils/podnet:src/update.rs and PodUtils/podnet:src/update/cosign.rs: podnet takes the crate at its tag by the hand-off.
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podnet (PodUtils/podnet:src/update.rs, 635 lines, with `src/update/cosign.rs`) and podssh (PodUtils/podssh:crates/podssh-cli/src/update/: `fetch`, `release`, `replace`, `sigstore`, `keep`, `trial`) each built the update of a running binary with a check of a signed `SHA256SUMS`. T-104 plans `pod-release` with the verifier alone.

## Premise

- Read: the paths above, at the head of each consumer's `main`.

## Approach

Extend T-104: `pod-release` takes the fetch of a release, the check of its signature and sum, the replace of the running binary, the kept old binary and the trial run, from the better of the two copies (the trial of each). podnet and podssh take it.

## Prove

```sh
cargo test -p pod-release --all-features
```

## Done

2026-11-19, commits `aa860780` (the import) and `a9a36981` (the crate), and this commit (the record).
`pod-release` holds the update (call C794): podssh's copy is the base (a random temporary name, the
`.exe` of Windows and its rename aside, Rekor's promise), with podnet's checks (the file checked again
after its trial run, its issue 236; one valid line of a name in `SHA256SUMS`; the form of a tag, its
issue 227; the plan of a pinned tag and of `--force`). The modules: `version` (semver, the tags of
GitHub's API and of `releases.atom`), `trial::check` (`--version` within a limit, `PROGRAM VERSION`),
`replace::replace` (the new file beside the binary, its trial, the rename; the old mode with no write
of others and no set-user-ID bit), `keep` (`NAME.prev`, `rollback`, `fallback`), and with the feature
`fetch`: `fetch::Fetcher` over the caller's `pod_proxy::Client` and `update` (`newest`, `plan`,
`signed`, `binary`, `install`). `cargo test -p pod-release --all-features`: 53 passed; the update
runs against a stand-in of GitHub on the loopback with the files of podcrates v0.76.0, the asset
through a redirect to a signed URL.

What each consumer changes to take it (T-966 holds the trials and the hand-off):

- podssh: remove of PodUtils/podssh:crates/podssh-cli/src/update/ the files `sigstore.rs`,
  `release.rs`, `fetch.rs`, `replace.rs`, `keep.rs`, `trial.rs` and `trust/`; `update/mod.rs` keeps its flags, its lines,
  its exit codes (`Error::CantWrite` to `EX_CANTCREAT`, `Refused` to `EX_DATAERR`, `Unavailable`
  and `NotFound` to `EX_UNAVAILABLE`, `Config` to `EX_CONFIG`), `trust()`, the mark of a detached
  node and the lines of `way_back`. `Options` becomes `pod_release::update::Source::github(repo,
  "release.yml")` and a `Fetcher::new(pod_proxy::Client)` with its trust and proxy; the steps are
  `update::newest`, `update::signed`, `update::binary` and `update::install(exe, bytes, "podssh",
  version, trial::LIMIT)`; `--rollback` calls `keep::rollback(exe, &Expect { program: "podssh",
  version: None, limit })` and writes its own lines from `RolledBack`; `fallback` takes the same
  `Expect`; `remove_aside` takes the path of `replace::running()`. Its fixture of v1.0.0-beta.2 can
  stay as a test of its identity. The dependency `roxmltree` goes.
- podnet: remove `src/update/cosign.rs`, `src/sigstore-fulcio.pem`, and of `src/update.rs`
  `valid_tag`, `atom_tags`, `newest_in_atom`, `version_order`, `trial`, `install`, `rollback`,
  `same_file`, `keep` and `sync_dir`; keep `run`, `Outcome`, the `PODNET_REPO` warning,
  `Release::pinned` (as `Source::file(tag, name)`) and its lines. The identity is
  `Identity::github("PodUtils/podnet", "release.yml", tag)`; the check gains Rekor's promise. `plan`
  takes `Version`s (`pod_release::update::plan`); the asset name is
  `version::asset("podnet", &version::release_target(TARGET))`. The fetch goes through
  `pod_proxy::Client` with podnet's trust and proxy (or podnet keeps its `get` and calls
  `verify_release` and `Verified::check`). Its `detach::previous_of` and `keep::prev_of` give the same
  `NAME.prev` on Unix: the supervisor of a detached run keeps its fallback.
- Both: write `release-index.json` with `scripts/release-index.py` in the release workflow, before
  `SHA256SUMS`.

2026-11-23, podnet's take: podnet took `pod-release` in `af42f0d` (PodUtils/podnet#686, PodUtils/podnet@T-494), with `v0.82.0` and the feature `fetch`. `podnet update` checks each release with `pod_release::verify_release` and `Verified::check`, and uses `version`, `update::plan`, `update::install`, `keep::rollback`, `keep::prev_of` and `replace::running`. podnet keeps its own fetch, its flags, its lines and its exit codes, and removed PodUtils/podnet:src/update/cosign.rs and PodUtils/podnet:src/sigstore-fulcio.pem. `crates/pod-release/SOURCES` has `taken af42f0d` in the podnet block (T-966).

# T-881: `pod-tls`: the CA bundle that the environment names, in place of three lists in the consumers

**Source:** the survey of the consumers for the owner's ruling "Shared code" (2026-11-17).
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podrunner (PodUtils/podrunner:crates/podrunner-egress/src/dns.rs `resolver_via`, PodUtils/podrunner:crates/podrunner-local/src/exec/proxy.rs `CA_VARS`) and podvm (PodUtils/podvm:crates/podvm-image, `host_bundle_bytes`) each list the variables of a CA bundle (`SSL_CERT_FILE`, `CURL_CA_BUNDLE`, `REQUESTS_CA_BUNDLE` and more) and pick one. `pod_tls::Settings::extra_bundle` takes only a path.

## Premise

- Read: the paths above, at the head of each consumer's `main`.

## Approach

`pod_tls::env_bundle(env)`: the variables in one order, the first that names a readable file, and why each other was not taken; `Settings::from_env` uses it. The consumers drop their lists at their take.

## Prove

```sh
cargo test -p pod-tls --all-features env_bundle
```

## Correction

No `Settings::from_env`: the caller decides whether the file of the environment is its CA file used alone or a bundle that adds, as podrunner and podvm each do now.

## Done

2026-11-17, 6c57a754c, 5e550216f: `pod_tls::env_bundle(get)` reads `BUNDLE_VARS` (`SSL_CERT_FILE`, `CURL_CA_BUNDLE`, `REQUESTS_CA_BUNDLE`, `NODE_EXTRA_CA_CERTS`, `GIT_SSL_CAINFO`, `AWS_CA_BUNDLE`) in that order through the caller's `get`, and gives the first that names a file which opens for read (`EnvBundle { var, path }`) and each set variable before it that was passed over, with why (`Passed`: empty, not a file, not readable); a variable after the one taken is not read. Test `the_first_readable_bundle_of_the_order_is_taken`; clippy with the features of a synchronous consumer. Plant `tls-env-bundle-takes-a-directory`, caught. podrunner (`exec/proxy.rs`, `podrunner-egress/src/dns.rs`) and podvm (`podvm-image` `host_bundle_bytes`) replace their lists at their take.

# T-882: One reader and writer of an HTTP/1.1 head, in place of the copies in podrunner and in five crates

**Source:** the survey of the consumers for the owner's ruling "Shared code" (2026-11-17).
**Category:** chore
**Milestone:** M0
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

podrunner (PodUtils/podrunner:crates/podrunner-hook/src/http.rs, which podrunner-remote takes) and, in podcrates, `crates/pod-incus/src/wire.rs`, `crates/pod-piping/src/http1.rs`, `crates/pod-cloudflare/src/proxy/head.rs`, `crates/pod-egress/src/vless/h1.rs` and several stand-ins each read and write the head of an HTTP/1.1 message by hand, each with its own bounds.

## Premise

- Read: the paths above, at the head of each consumer's `main`.

## Approach

One module (in `pod-core` or a small crate) with the bounds of a head (size, line count), the parse of a status line, a request line and the header fields, and the write; each crate of podcrates takes it, and podrunner at its take. Keep the two checks of podrunner's parser (its T-406, PodUtils/podrunner#289): an `Authorization` header is read as podrunner reads it, and a request line with a control character is refused. A fuzz target.

## Prove

```sh
cargo test --workspace --all-features
```

## Done

2026-11-18, commits 1b53f52, f784f1f, 5ee9043.

- The shared code is `pod_core::http1` (`crates/pod-core/src/http1.rs` and `http1/`), with no I/O and no tokio, also with no default feature: `Bounds` (`bytes`, `lines`), `find_request`, `head_bounds`, `crlf_head_end`, `find`; `parse_request`, `Request`, `RequestError`; `parse_head`, `parse_status_line`, `Head`, `Framing::of`, `keeps`; `request_head`, `response_head`, `reason`, `refusal`, `answer`, `established`; `Exact` and `read_head_exact`. The parse of a request, the parse of a response and the answers move there from `pod_proxy::http` and `pod_proxy::http::request`, which keep their API by re-exports. `pod_proxy::http` adds the async readers `read_head_in`, `read_head_exact` and `request::read_request_within`.
- Taken: `pod-proxy` (`connect.rs`, the request head of `exchange`), `pod-ws` `serve/conn.rs` (the `Bounds` of its caps; empty lines before the request line are now passed over), `pod-piping` `http1.rs` and `pod-relay` `http_road/answer.rs` (`read_head_in`, `Framing::of`, `keeps`; a 101 is an answer and more than 5 interim answers are an error, as in `pod-proxy`), `pod-egress` `via/http1.rs` and `webtunnel.rs` (`read_head_exact`) and `vless/h1.rs` (`parse_head`; its version check and its refusal of a length that is not a number stay), `pod-incus` `wire.rs` (`request_head`), `pod-lab` `net/wire.rs` (`read_head_exact`, `parse_status_line`).
- Kept: `pod-cloudflare` `proxy/head.rs` reads the origin's answer with httparse and gives the names of the headers in their case to the edge (32 KiB, 256 lines); its request head comes from the metadata of the edge, checked by the `http` crate. The writers of a fixed form stay: `pod-piping`'s request, the request of `webtunnel.rs` (Go's order), the CONNECT of `via/http1.rs` (its credential in `Zeroizing`), the XHTTP head of `vless/h1.rs`. T-928 has the other readers.
- podrunner's checks hold in the shared parser: tests `a_request_line_with_a_control_character_is_refused` (each ASCII control byte, C1 controls, a tab) and `an_authorization_header_keeps_its_value_as_given`. podrunner takes `parse_request` with `Bounds`, `request_head` and `response_head` at its take.
- Tests: `pod-core` lib 75 passed (13 of `http1`, table-driven); `cargo test --all-features` of `pod-proxy`, `pod-ws`, `pod-incus`, `pod-piping`, `pod-relay`, `pod-egress` and `pod-lab`: each test passed. Fuzz target `http_request` (`cargo test --manifest-path fuzz/Cargo.toml --lib`: 14 passed). Plant `core-http1-control-in-request-line`: caught; plant `proxy-reason-of-429` moves to `pod-core`: caught. `cargo clippy --workspace --exclude static-probe --all-targets --all-features -- -D warnings`: clean; `static-probe` fails on the base (T-929).

2026-11-23, podnet's take of the readers (PodUtils/podnet#686, PodUtils/podnet@T-473): `08232dd` takes `pod_proxy::http` (`read_head_exact`, `parse_head`, `read_request`, `read_response`) in PodUtils/podnet:crates/podnet-netns/src/tailscale.rs and PodUtils/podnet:src/router/control.rs; `94e3cab` takes `pod_core::http1` (`find_request`, `parse_request`) in PodUtils/podnet:crates/podnet-core/src/util/http.rs; `08b9c2e` takes `pod_proxy::Dialer` and `pod_proxy::blocking` in the CONNECT client of PodUtils/podnet:crates/podnet-core/src/connect.rs (`ssh-relay --connect-proxy`).

# T-896: `pod-proxy`: the handshake of SOCKS5 and of CONNECT on a stream that the caller holds (a hop of a chain) (PodUtils/podnet#652)

**Source:** PodUtils/podnet#652 (COORD-105 of podnet; ask 3 of #221).
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet's PodUtils/podnet:crates/podnet-netns/src/upstream.rs and PodUtils/podnet:src/link_chain.rs do the SOCKS5 and CONNECT handshakes of each hop of a chain themselves: `socks5::connect` and `connect::connect_via` of `pod-proxy` are `pub(crate)`.

## Premise

- Read: PodUtils/podnet#652.

## Approach

A public call for each handshake on a stream of the caller (`socks5::handshake(stream, target, credentials)`, `connect::handshake(stream, target, auth)`), with the bounds and the masked refusals of the crate. The order of the hops stays the caller's. podnet drops its copies.

## Prove

```sh
cargo test -p pod-proxy --all-features
```

## Done

2026-11-17, 8948d21c9, 3a63482eb: `pod_proxy::hop::socks5(stream, app, proxy, host, port, within)` and `hop::connect(stream, Ask, proxy, host, port, within)`, on a stream of any type (`AsyncRead + AsyncWrite + Unpin`) that the caller holds. SOCKS5: the greeting with the user and password of the proxy, then CONNECT; a name goes to the proxy, and `socks5://` (names resolved here) takes an address only, refused before a byte goes out. CONNECT: Basic credentials; a 2xx opens, another status is `ProxyRefused` with the proxy's words, and a Digest challenge is a refusal that says that its answer needs a new connection. The exchanges of the crate are now generic over the stream and take a deadline (`exchange`, `failure`); the dials of the crate keep their behaviour. Tests `crates/pod-proxy/tests/hop.rs` (a SOCKS5 hop with a name, `socks5://` with a name refused, CONNECT on 200 and 403); the tests of `pod-proxy` pass. Plant `proxy-hop-open-on-each-answer`, caught.

# T-897: `pod-proxy`: the server checks a user and a password by a callback; one SOCKS server for podnet and podssh (PodUtils/podnet#652)

**Source:** PodUtils/podnet#652 (COORD-105 of podnet; ask 3 of #221).
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

podnet's PodUtils/podnet:crates/podnet-netns/src/socks.rs (the SOCKS5 and HTTP proxy server of the front doors) and podssh's PodUtils/podssh:crates/podssh-ssh/src/socks.rs (SOCKS4 and 5) are two servers beside `pod-proxy`'s `serve`, which takes only a fixed `Credentials` value.

## Premise

- Read: PodUtils/podnet#652.

## Approach

`serve` takes a check of the user and the password by a callback (podnet's `CheckUser`), and SOCKS4 where podssh needs it; the trials of podnet and podssh; both drop their servers.

## Prove

```sh
cargo test -p pod-proxy --all-features
```

# T-898: `pod-dns`: an answer with an RCODE that copies the flags of the request (PodUtils/podnet#652)

**Source:** PodUtils/podnet#652 (COORD-105 of podnet; ask 3 of #221).
**Category:** feature
**Milestone:** M3
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podnet's fake DNS (PodUtils/podnet:crates/podnet-netns/src/dns.rs) writes its own SERVFAIL and NXDOMAIN answers: `txt::answer` of `pod-dns` cannot give an RCODE.

## Premise

- Read: PodUtils/podnet#652.

## Approach

`wire::answer_rcode(request, rcode)` (and a form of `txt::answer` with an RCODE) that copies the id, the question and the flags of the request, as RFC 1035 asks. podnet drops its writer.

## Prove

```sh
cargo test -p pod-dns --all-features
```

## Done

2026-11-17, 14b712ed9, d222783c5: `pod_dns::txt::error_answer(request, rcode)` (and `RCODE_SERVFAIL`, `RCODE_NXDOMAIN`, `RCODE_REFUSED`): the id, the opcode, RD and the one question of the request, with QR and RA set, AA, TC and Z clear, the RCODE, and no record; a request that is not a query of one question of labels, a cut question, and an RCODE over 15 are errors. Test `an_error_answer_copies_the_request`. Plant `dns-error-answer-drops-rd`, caught.

# T-910: `pod-testkit`: an address that refuses each connect and that no other test can take (PodUtils/podnet#653)

**Source:** PodUtils/podnet#653 (COORD-106 of podnet, PodUtils/podnet@T-479); the ruling "Shared code".
**Category:** defect
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A test that wants a refused address binds a port, reads it and lets it go (`listener::free_port` does the same). A test that runs beside it can bind the freed port, and the connect then reaches that test's server: podnet's `ci` saw a reset where a refusal was the case under test. Each consumer has a copy of this helper with the same race.

## Premise

- Read: PodUtils/podnet#653; `crates/pod-testkit/src/listener.rs`.
- A TCP socket that is bound and does not listen: the kernel refuses each connect to its port, and no other socket can bind the port.

## Approach

`pod_testkit::refused::refused() -> (Refused, SocketAddr)` (feature `refused`, on tokio's `TcpSocket`, with no runtime): the guard holds the bound socket. A test: each connect is refused while the guard lives, 64 binds to port 0 beside it never take the port, a bind of the port fails, and the port is free after the drop.

## Prove

```sh
cargo test -p pod-testkit --all-features --lib -- refused::tests
sh scripts/plant-each.sh testkit-refused-port-freed
```

## Done

2026-11-18, e3118312d. `pod_testkit::refused::{refused, Refused}` (feature `refused`): a TCP socket bound to `127.0.0.1:0` that does not listen, held by the guard; the doc of `listener::free_port` names it. Test `refused::tests::a_refused_address_stays_refused_while_its_guard_lives`. Plant `testkit-refused-port-freed` (the address of a port that a bind let go), caught. podnet replaces its `dead_port` helpers at the take; podssh, podvm and podrunner can do the same.

# T-924: `pod-core`: a lock wait that a signal ends, and a lock file that the caller cannot write (PodUtils/podrunner#295)

**Source:** PodUtils/podrunner#295 (COORD-088 of podrunner, section 3; PodUtils/podrunner@T-513).
**Category:** feature
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Two locks of podrunner's local mode still call `flock(2)` themselves, because `pod_core::lock::FileLock` cannot hold them:

1. `run_local/concurrency.rs` (a group of `concurrency:`): the wait for the holder has no bound, and a signal ends it (a newer run of the group cancels the waiting run with SIGTERM, or the user presses Ctrl-C). `FileLock::lock_within` has a bound only.
2. `exec/host.rs` (the lock of a runner directory): a lock file of another user opens read only when it cannot open for write, as `flock(2)` takes a read descriptor. `FileLock` opens each file for write and makes it where absent. The same holds for a probe that must make no file (`PodUtils/podrunner:crates/podrunner/src/lock.rs`, `is_free`: a read-only open with no create, then `File::try_lock`).

## Premise

- Read: PodUtils/podrunner#295; `crates/pod-core/src/lock.rs`.
- A signal handler with `SA_RESTART` (tokio, signal-hook) restarts `flock(2)`, so an `EINTR` does not end a blocking wait reliably. A wait that reads a stop flag between tries ends for each kind of handler, and on Windows too.

## Approach

`FileLock::lock_until(path, mode, stop)`: a wait with no bound that reads `stop` between tries (a flag that the signal handler of the caller sets), and gives a refusal of class `TempFail` that names the file at a stop. The open of a lock file falls back to a read-only open (no create, `O_NOFOLLOW`, close-on-exec) where the write open is refused for permission or a read-only file system. `FileLock::try_lock_existing(path, mode)`: a probe that makes no file; a missing file is `NotFound`. podrunner takes them at the next tag and removes its last `libc::flock` calls.

## Prove

```sh
cargo test -p pod-core --all-features --lib lock
```

## Done

2026-11-18: `FileLock::lock_until`, `FileLock::try_lock_existing` and the read-only fallback of the open (`crates/pod-core/src/lock.rs`). Tests `a_wait_with_no_bound_ends_at_a_stop` (a stop from another thread after 100 ms gives `TempFail` with the path; a release by another thread gives the lock), `a_probe_of_a_lock_makes_no_file` (no file made; `NotFound`; a held lock gives `None`), `a_lock_file_that_the_caller_cannot_write_opens_read_only` (a file of mode 0444, both modes; it skips as root, which writes each file). `cargo test -p pod-core --all-features --lib lock`: 6 passed; the read-only test as the user `nobody` (`setpriv --reuid=65534`): 1 passed.

# T-928: The other readers of an HTTP/1.1 head take `pod_core::http1`

**Source:** the survey of T-882 (2026-11-18).
**Category:** chore
**Milestone:** M0
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

T-882 moved the parse and the bounds of an HTTP/1.1 head to `pod_core::http1` and took it in ten modules. Other modules still find the end of a head and parse it by hand, each with its own bound and its own words: `crates/pod-ws/src/client/upgrade.rs` and `crates/pod-ws/src/handshake.rs` (the answer to an upgrade), `crates/pod-ws/src/cleartext/probe.rs`, `crates/pod-egress/src/wstunnel/upgrade.rs`, `crates/pod-link/src/ws.rs`, `crates/pod-link/src/poll/wire.rs`, `crates/pod-hostprobe/src/probes/send.rs` (the answer to CONNECT, one byte at a time), `crates/pod-services-watch/src/forward.rs`, and the stand-ins `crates/pod-testkit/src/stand.rs`, `crates/pod-cloudflare/src/standin.rs`, `crates/pod-cloudflare/src/standin/`, `crates/pod-derp/src/standin.rs`, `crates/pod-link/src/s3/standin/serve.rs` and `crates/pod-iroh/src/test_pkarr.rs`.

## Premise

- Read: each file of `crates/*/src` that holds the literal of CRLF CRLF (2026-11-18); each one reads into a buffer, finds CRLF CRLF, and checks a bound of its own.
- Not measured: which words of an error a test of each crate pins.

## Approach

Each module takes `pod_core::http1` (`crlf_head_end` or `find_request` with its `Bounds`, `parse_head` or `parse_request`), or the readers of `pod_proxy::http` (`read_head_in`, `read_head_exact`) where the crate takes `pod-proxy`. A real difference (a bound, the words of a refusal that a test pins) stays as a parameter. A stand-in can keep a lenient reader; the comment says why.

## Prove

```sh
cargo test -p pod-ws -p pod-egress -p pod-link -p pod-hostprobe -p pod-services-watch -p pod-testkit --all-features
python3 -I scripts/codegraph.py dups
```

# T-935: `pod-core`: two renames onto one name at once give "Access is denied" on Windows

**Source:** nightly run 44275593101, `threads_that_store_one_name_at_once_leave_one_whole_body` on both Windows jobs (`crates/pod-core/tests/files.rs:284`: "Access is denied. (os error 5)").
**Category:** defect
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The replace of `pod_core::files` uses `MoveFileExW(MOVEFILE_REPLACE_EXISTING)` (`crates/pod-core/src/files/replace_win.rs`, `move_file`). A rename onto a name that another rename or an open handle holds gives `ERROR_ACCESS_DENIED`, so two writers of one file at once fail where Unix replaces atomically.

## Premise

- Read: the log; `replace.rs`.
- Not measured: `SetFileInformationByHandle` with `FILE_RENAME_FLAG_POSIX_SEMANTICS` on the two Windows runners.

## Approach

A rename with POSIX semantics where the file system takes it, else a bounded retry on `ERROR_ACCESS_DENIED` and `ERROR_SHARING_VIOLATION`, with one line at the bound.

## Prove

```sh
cargo test -p pod-core --all-features --test files
```

## Done

2026-11-20, partial (the proof is the next run of the Windows jobs of `nightly.yml`; call C829): the rename of `replace_private` on Windows is `crates/pod-core/src/files/replace_win.rs`. It opens the temporary file for `DELETE | GENERIC_WRITE`, renames it with `SetFileInformationByHandle(FileRenameInfoEx)` and the flags `FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS`, then flushes the handle, as `MOVEFILE_WRITE_THROUGH` does. A file system that does not take the class (`ERROR_INVALID_PARAMETER`, `ERROR_NOT_SUPPORTED`, `ERROR_INVALID_FUNCTION`) gets `MoveFileExW(MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)`. `ERROR_ACCESS_DENIED` and `ERROR_SHARING_VIOLATION` get a retry, a pause from 1 ms that doubles up to 50 ms, for 2 s; at the bound the error says "the rename onto PATH failed N times in T". A directory at the target fails at once. No new dependency (windows-sys 0.61, the feature `Win32_Storage_FileSystem`; the two flags are constants of winbase.h in the file). A new test, `on_windows_a_replace_takes_a_name_that_a_reader_holds` (`src/files/replace_tests.rs`): a reader holds the old file open, the replace takes the name, and the reader keeps the old body. `cargo test -p pod-proxy -p pod-core -p pod-quic --all-features` on Linux (0 failed); `cargo clippy -p pod-proxy -p pod-core -p pod-quic --all-targets --all-features --target x86_64-pc-windows-gnu -- -D warnings`: no warning; `sh scripts/agent/check-windows.sh`: no fault in `pod-core`. Open: the result of `threads_that_store_one_name_at_once_leave_one_whole_body` and the new test on `windows-2025` and `windows-11-arm`. If the test still fails there, the text of the error tells the rename (it names the bound) from the access list of the directory (`make_private_dir`), which the same refusal text holds.

2026-11-20, the proof: the nightly run 44696810225 at `68fbc96`, jobs `test (windows-2025)` 136155413723 and `test (windows-11-arm)` 136155413649 (both green). On each job `threads_that_store_one_name_at_once_leave_one_whole_body` (`crates/pod-core/tests/files.rs`) ran and passed.

# T-936: `pod-testkit`: `refused()` gives a timeout on macOS, not a refusal

**Source:** nightly run 44275593101, `refused::tests::a_refused_address_stays_refused_while_its_guard_lives` on both macOS jobs (`crates/pod-testkit/src/refused.rs:115`: `TimedOut`, not `ConnectionRefused`).
**Category:** defect
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

T-910 holds a bound socket that does not listen. The kernel of macOS drops a SYN to it with no RST, so each connect waits for its timeout. `crates/pod-proxy/src/race.rs:309` (`a_dial_of_one_refused_address_twice_names_it_once`) passes there only because it checks the text, and each dial waits 10 s. podnet takes `refused()` in place of its `dead_port` helpers (PodUtils/podnet#653).

## Premise

- Read: the log; `crates/pod-testkit/src/refused.rs`.
- Not measured: the answer of macOS to a SYN for a socket that listens with a backlog of 0, and for a port with no socket.

## Approach

Measure on the macOS runners: a port with no socket (bind, read the port, close), a socket that listens and accepts with `SO_LINGER` 0 (an RST after the connect, not `ECONNREFUSED`). Keep the guard where the system refuses a bound socket; give the next form on macOS, with the race of another bind written in the doc.

## Prove

```sh
cargo test -p pod-testkit --all-features --lib refused
```

## Done

2026-11-18: `pod_testkit::refused` keeps the bound socket that does not listen where the kernel refuses a connect to it (Linux, Android, Windows); on the other systems it gives a port with no socket in 20000 to 39999, below the range of a bind to port 0 on macOS (49152 to 65535), checked once to refuse at once, and holds nothing (no test of this repository binds a fixed port of the loopback: `check-loopback.py`). Test `an_unbound_port_refuses_at_once` (the form of macOS, on each system: a refusal in less than 2 s); `a_refused_address_stays_refused_while_its_guard_lives` checks the bind of the held port only where a socket holds it. `cargo test -p pod-testkit --all-features --lib refused`: 2 passed on Linux. The proof on macOS is the next run of the macOS jobs (`nightly.yml` 44275593101 showed the timeout before the fix). `pod-proxy`'s `a_dial_of_one_refused_address_twice_names_it_once` waits no 10 s on macOS now.

The nightly run 44388345504 failed `an_unbound_port_refuses_at_once` on windows-2025 and windows-11-arm: a connect to a closed port on Windows fails after the retries of its SYN, past the bound of 1 s. The form of macOS is not used on Windows, so the test does not run there.

The nightly run 44696810225 at `68fbc96` proves the form of macOS: on `test (macos-15-intel)` 136155413747 and `test (macos-15)` 136155413754, `refused::tests::an_unbound_port_refuses_at_once`, `refused::tests::a_refused_address_stays_refused_while_its_guard_lives` and `race::tests::a_dial_of_one_refused_address_twice_names_it_once` of `pod-proxy` pass.

# T-941: `pod-core`: a lock of a file that other programs read, which on Windows refuses no reader (PodUtils/podssh#319)

**Source:** PodUtils/podssh#319 (COORD-121 of podssh, the amendment on its T-820, the copies of `pod_core::lock`).
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh locks `~/.ssh/known_hosts` with a lock of one byte far past the end of the file (`LockFileEx`), so that OpenSSH and the other readers of the file are never refused on Windows. `FileLock` locks the whole file, so podssh put its lock on a file beside it (`known_hosts.podssh-lock`); the Windows job of podssh's gate failed at podssh `59bdb39`, as the file stays in the user's `.ssh` directory. podssh keeps its own lock of `known_hosts` (`PodUtils/podssh:crates/podssh-ssh/src/known_hosts/lock.rs`) until `FileLock` has the mode.

## Premise

- Read: PodUtils/podssh#319; `crates/pod-core/src/lock.rs` (`std::fs::File::lock` takes the whole file on Windows).
- Not read: `PodUtils/podssh:crates/podssh-ssh/src/known_hosts/lock.rs`.

## Approach

A mode of `FileLock` on a file that exists and that other programs read: it opens no new file and leaves none behind (as `try_lock_existing`); on Windows it locks one byte at the offset `u64::MAX - 1` with `LockFileEx` (exclusive or shared), so a read of the file is never refused; on Unix it is `flock(2)` as now. A test on Windows reads the file while the lock is held. podssh drops its copy at its take.

## Prove

```sh
cargo test -p pod-core --all-features --lib lock
sh scripts/agent/check-windows.sh
```

## Done

2026-12-02, commit c796538. `pod-core`: `FileLock::try_lock_open_to_readers(path, mode)` and `FileLock::lock_open_to_readers_within(path, mode, bound)`, a lock of a file that exists and that other programs read. It opens the file as `try_lock_existing` opens it (no file made, a missing file is `NotFound`, no link at the last component); on Windows it locks one byte at `u64::MAX - 1` with `LockFileEx` (`LOCKFILE_FAIL_IMMEDIATELY`, and `LOCKFILE_EXCLUSIVE_LOCK` for `Mode::Exclusive`), and the drop releases it with `UnlockFileEx`; on Unix it is `flock(2)` as each lock. The bounded wait of `lock_within` is one function for both (`wait_within`). `windows-sys` of the crate takes the feature `Win32_System_IO` (`OVERLAPPED`). podssh's `known_hosts/lock.rs` read at its newest commit: it opens the canonical path of a link and locks that handle; the crate opens the path again, so podssh gives the canonical path (a link at the last component is refused, as for each lock of the crate).
Tests: `lock::tests::a_lock_open_to_readers_makes_no_file_and_excludes_its_kind` (each system: no file for a missing path, the exclusion of each mode, the bounded wait names the file, no file beside it) and `lock::tests::a_read_of_the_file_is_not_refused_while_the_lock_is_held` (Windows: `std::fs::read` of the file under the lock, and `ERROR_LOCK_VIOLATION` (33) under a lock of the whole file). Plant `core-lock-readers-makes-the-file`: caught (run by hand). `cargo test -p pod-core --all-features --lib lock`: 19 passed. `cargo clippy -p pod-core --all-targets --all-features -- -D warnings` on Linux and for `x86_64-pc-windows-gnu`: clean. Not run: the Windows test (no Windows host and no wine here; the Windows jobs of `nightly.yml` run it), and `sh scripts/agent/check-windows.sh` of the whole workspace (the clippy of `pod-core` for Windows covers the change).

# T-979: `pod-todo`: an opt-in rule that a done defect names its test (PodUtils/podnet#657)

**Source:** PodUtils/podnet#657 (COORD-110 of podnet, PodUtils/podnet@T-450)
**Category:** feature
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The owner's review of 2026-11-17 (podnet): an issue of a defect closes only with a test that reproduces it and fails on the code before the fix. podnet asks for one opt-in rule of `pod-todo` with a key of `TODO/todo.toml`:

```toml
defect_tests = "2026-11-17"
```

For each entry with `**Category:** defect` and `**Status:** done` whose first date in `## Done` is on or after the date of the key, the `## Done` section must name a test:

1. a test function in a code span: a snake_case word with two `_` or more, alone or after a path or a module path (`tests/x.rs::a_b_c`, `cli_tests::a_b_c`);
2. a path under `tests/`, `scripts/` or `.github/workflows/` (the step of a workflow is the test of a fix of a workflow).

podnet measured with ``(tests|scripts|\.github/workflows)/|`[^`\s]*\b[a-z][a-z0-9]*(_[a-z0-9]+){2,}` ``. Otherwise `cargo todo check` gives `FILE:LINE: T-NNN: a done defect names no test in its Done section`, and `cargo todo set T-NNN done` refuses the same entry. With no key, nothing changes.

## Premise

- Read: PodUtils/podnet#657; `crates/pod-todo/src/check.rs` (`check_entry`), `src/config.rs`, `src/write.rs` (`set_status`).
- Measured on this record with podnet's expression: 234 done defects; 36 with a first date before 2026-11-17 name no test; 6 from 2026-11-17 name no test (T-929, T-930, T-931, T-949, T-956, T-961).

## Approach

- `config.rs`: the key `defect_tests`, a date `YYYY-MM-DD`; no key, no rule.
- A module `defects.rs`: the test of a text (each code span of a line, as `parse::code_spans` reads it; the trailing word of the span), the rule of an entry, and its unit tests. `check_entry` and `set_status` call it.
- Tests: a planted defect with no test and the key fails `check` and `set`; the same with no key passes; a date before the key passes.
- Name the test in the Done section of the six entries of this record, and turn the key on in `TODO/todo.toml` (a call).

## Prove

```sh
cargo test -p pod-todo --all-features
cargo todo check
```

## Done

2026-11-20, commit "pod-todo: the opt-in rule that a done defect names its test (T-979)". The key `defect_tests = "YYYY-MM-DD"` of `TODO/todo.toml` (`crates/pod-todo/src/config.rs`); the rule in `crates/pod-todo/src/defects.rs`, which `check_entry` and `set_status` call; the README of `pod-todo` and `TODO/RULES.md` give the key. Tests: `crates/pod-todo/tests/defects.rs` (5: a done defect from the date with no test is found at the line of its Done; no key, or a date before the key, changes nothing; each form of a test passes; a feature is not read; `set T-NNN done` refuses, then takes the entry with a test named) and `defects::tests::a_test_function_is_a_word_with_two_underscores_at_the_end_of_a_span`. With the call to `gap` of `set_status` removed, `set_refuses_done_for_a_defect_that_names_no_test` fails. On this record the rule gives the same counts as podnet's expression: 6 entries from 2026-11-17 and 42 in all. The six Done sections name their tests, and `TODO/todo.toml` turns the key on from 2026-11-17 (call C825). `cargo test -p pod-todo --all-features`: 139 passed. `cargo todo check`: the record agrees.

# T-1021: `pod-testkit`: `host::tool` finds no program on Windows, so a test that needs git skips on the Windows runners

**Source:** nightly run 44696810225 at `68fbc96`, the jobs `test (windows-2025)` (136155413723) and `test (windows-11-arm)` (136155413649): "skipping, this host has no git that can execute", five times in `crates/pod-actions-store/tests/git.rs`.
**Category:** defect
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod_testkit::host::tool` looks up a name with no `/` as `DIR/NAME` in
each directory of `PATH` (`crates/pod-testkit/src/host.rs`). On Windows
the file is `git.exe`, so the lookup finds no program, and each test that
asks for a tool skips there. The Windows runners have git: the five tests
of `crates/pod-actions-store/tests/git.rs` pass with no check. A name with
a `\` is not a path for it either.

## Premise

- Read: the logs of the two Windows jobs; `host::tool` and `executable`.
- Not measured: the result of each test that asks for a tool on Windows
  when the lookup finds it (the git tests of `pod-actions-store` and each
  other test that is not `cfg(unix)`).

## Approach

On Windows, a name with no extension also matches `DIR/NAME.EXT` for each
extension of `PATHEXT` (`.COM;.EXE;.BAT;.CMD` when it is not set), and a
name with `\` or `/` is a path. A unit test of `host` makes a directory
with `NAME.exe` and checks the lookup on Windows. Then read each test that
now runs on the Windows jobs of `nightly.yml`, and fix or write each
failure.

## Prove

```sh
cargo test -p pod-testkit --all-features
sh scripts/agent/check-windows.sh
```

## Done

2026-11-20, commit f4320ace (call C863). `pod_manual::program` holds the
lookup: `find(name, path, exts)`, `names`, `extensions(windows, pathext)`
(`PATHEXT`, or `.COM;.EXE;.BAT;.CMD` when it is not set or empty),
`is_path` (a `/`, or a `\` on Windows) and `runnable`.
`pod_testkit::host::tool` takes it with the `PATH` and `PATHEXT` of the
process, so `need_tool!("git")` finds `git.exe`. `pager::find_program`
keeps its form (podssh takes it) and calls `program::find` with no
extension. Tests: `program::tests::the_lookup_of_windows_finds_a_name_with_its_pathext_extension`
and `program::tests::a_name_with_no_extension_tries_each_extension_of_pathext`,
on each system. With the extension step removed (the plant
`manual-program-no-pathext`, caught) both fail: "left: None, right:
Some(".../tool.EXE")". `cargo test -p pod-manual -p pod-testkit
--all-features` passes; `sh scripts/agent/check-windows.sh`: "0 faults".
The tests that now run on the Windows jobs: T-1030.

The proof on the runners: the nightly run 44792996234 at `62b8039`: on `test (windows-2025)`
(136485246423) and `test (windows-11-arm)` (136485246656),
`need_tool!("git")` finds git, and the five tests of
`crates/pod-actions-store/tests/git.rs` run and pass with no skip line
(T-1030).

# T-1066: `pod-core`: one atomic replace of a file at a path that the caller names, with `Mode::Keep`, a followed link, a made directory and errors that name the step (PodUtils/podnet#677)

**Source:** PodUtils/podnet#677 (COORD-112 of podnet, `PodUtils/podnet@T-473`; the ruling "Shared code").
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet asks for one function in `pod-core` for the atomic replace of a
file at a path that the caller names: a temporary file in the directory of
the target, opened with `create_new` and `O_NOFOLLOW`, with the mode before
the first byte; `sync_all` of the file, `rename`, and an `fsync` of the
directory where the platform has one; `Mode::Private` (0600) or
`Mode::Keep` (the mode of the old file, else 0600); an option to follow a
symbolic link at the path to its target (`~/.ssh/config` can be a link into
a dotfiles repository); a missing directory made with 0700 when asked; the
temporary file removed on each error; the error names the step and the
path. podnet holds two copies: `PodUtils/podnet:crates/podnet-netns/src/report.rs`
(`write_atomic`) and `PodUtils/podnet:src/warp/ssh_config.rs` (`save`:
no `create_new`, no `sync_all`). The survey of podnet found that
`pod_core::files` "has no replace of a file at a path that the caller
names".

## Premise

- Read: PodUtils/podnet#677; `crates/pod-core/src/files/replace.rs`
  (`replace_private`, T-192, T-935); `crates/pod-core/README.md`; the two
  copies of podnet and the renames of podssh, podvm and podrunner in
  shallow clones.
- `replace_private` exists and is exported, but the `files` row of
  `crates/pod-core/README.md` does not name it, its name and its doc say
  "private", and its mode is a raw `u32`. It has no `Mode::Keep`, no
  option to follow a link, no made directory, and its errors name neither
  the step nor the path. `codegraph.py similar atomic replace rename fsync
  temporary file` ranks it at 0.24.
- Not measured: the adoption of podnet at a tag.

## Approach

Extend `replace.rs`; `replace_private` becomes a call of the new code and
keeps its form and its raw errors. Add `Mode` (`Private`, `Keep`,
`Exact`), `Replace` (`new`, `follow_link`, `make_dir`,
`in_place_fallback`, `write`), `replace(path, body, mode)`, and `Failed`
with its `Step`: the error of `replace` and `Replace::write` is an
`io::Error` of the kind of its cause whose text is "replace PATH: STEP:
CAUSE". A link is followed for 40 links at most; a dangling link gives its
target. Name the API and the adoption map in `crates/pod-core/README.md`.

## Prove

```sh
cargo test -p pod-core --all-features --lib files::replace
sh scripts/agent/check-windows.sh
sh scripts/agent/check-macos.sh
sh scripts/plant-each.sh core-replace-follows-without-the-option core-replace-removes-a-file-it-did-not-make
```

## Done

2026-11-21, commit 1ccacb00 and the commit that closes this entry (call
C887). `pod_core::files` has `replace(path, body, mode)`, `Replace`
(`new`, `follow_link`, `make_dir`, `in_place_fallback`, `write`), `Mode`
(`Private`, `Keep`, `Exact`), `Failed` (`step`, `path`, `cause`,
`into_cause`, `of`) and `Step`, in `crates/pod-core/src/files/replace.rs`
and `crates/pod-core/src/files/replace_mode.rs`. `replace_private` is
`Replace::new(Mode::Exact(bits))` with the raw error, so its callers do
not change. Fixed in place: a replace that could not create its temporary
file removed the file or the link at that name. podnet's survey missed the
helper because the `files` row of `crates/pod-core/README.md` did not name
it, and its name, its doc and its `u32` mode said "private"; the README
now has the section "The replace of a file" and the adoption map of
podnet, podssh, podvm and podrunner. Tests (`cargo test -p pod-core
--all-features --lib files::replace`: 13 passed):
`a_link_at_the_path_is_followed_only_with_the_option`,
`a_loop_of_links_is_refused_at_the_follow`,
`a_link_at_the_temporary_name_is_never_followed_or_removed`,
`mode_keep_keeps_0644_and_gives_0600_to_a_new_file`,
`a_failed_write_leaves_the_old_file_and_no_temporary_file`,
`the_error_names_the_step_and_the_path`,
`a_missing_directory_is_made_only_when_asked`. `cargo test -p pod-core
--all-features`: 0 failed (91 unit tests). `cargo clippy --workspace
--all-targets --all-features -- -D warnings`: no warning.
`sh scripts/agent/check-windows.sh`: "0 faults";
`sh scripts/agent/check-macos.sh`: "0 faults". `sh scripts/plant-each.sh
core-replace-follows-without-the-option
core-replace-removes-a-file-it-did-not-make`: 2 caught. Removing
`O_NOFOLLOW` from the temporary file is no plant: `create_new` already
refuses a link at the name.

2026-11-23, the takes of the consumers: podvm took `pod_core::files::replace` for each atomic replace of a file in `70cf507` (PodUtils/podvm#645, PodUtils/podvm@T-2066); podnet took it in `9a9a0a9` (PodUtils/podnet#654); podrunner took it in `f0dad16` and `ef8df01` (PodUtils/podrunner#340). The optional items of podssh are its T-820.

# T-1097: `pod-testkit`: the change of podnet to `tests/test_host/mod.rs` (port review)

**Source:** `scripts/check-sources.py` against the head of each consumer (2026-11-23, T-1094).
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`check-sources.py` with clones of podssh, podnet, podvm and podrunner at
their heads reports one change outside `pod-confine`:

```text
pod-testkit: changed PodUtils/podnet:tests/test_host/mod.rs -> crates/pod-testkit/src/host.rs
pod-testkit:     4df2895 Take podcrates v0.82.0, consolidate deferred features, and apply hard-problems fixes (...)
check-sources: pod-testkit: PodUtils/podnet at b7682c5: 1 files, 1 changes
```

The title of `4df2895` names entries of podnet's record (`PodUtils/podnet@T-506` and others); the quote leaves them out. podnet `4df2895` adds `route(addr)` (a UDP connect to ADDR; `Err(reason)`
when the bind or the connect fails) and the macro `need_route!` (skip
the test when the host has no route to ADDR). The next run of
`upstream.yml` is red on it.

## Premise

- Read: `git diff b7682c5 HEAD -- tests/test_host/mod.rs` in a clone of
  podnet; `crates/pod-testkit/SOURCES`.
- Not read: the tests of podnet that call `need_route!`, and whether
  `crates/pod-testkit/src/host.rs` has a guard of a route already.

## Approach

1. Search for a guard of a route (`python3 -I scripts/codegraph.py
   similar route guard skip`). If none: port `route` and `need_route!`
   into `crates/pod-testkit/src/host.rs`, with a test of a route that
   exists (loopback) and of one that does not.
2. Move the podnet block of `crates/pod-testkit/SOURCES` to `4df2895`
   with the blob id of the file (`git ls-tree`).

## Prove

```sh
cargo test -p pod-testkit --all-features
python3 -I scripts/check-sources.py --clone PodUtils/podnet=PODNET pod-testkit
```

## Done

2026-11-23. No guard of a route was in the workspace (`codegraph.py
similar route probe skip`). `crates/pod-testkit/src/host.rs` has
`host::route(addr)` (a UDP socket on `0.0.0.0:0` and its connect to
ADDR; `Err(reason)` when the bind or the connect fails; no datagram
leaves the host) and the macro `need_route!(ADDR)`, exported as the other
guards. A socket of `std::net` builds on each target, so the code needs
no `cfg`. The README lists the guard and the podnet row of the adoption
map. Test: `tests/guards.rs`
`need_route_returns_with_no_route_and_runs_with_a_route_on_the_loopback`
(an IPv6 address from an `AF_INET` socket is `Err` and the guard returns;
with the loopback, a route to `127.0.0.1:9` is `Ok` and the guard lets the
test run). `crates/pod-testkit/SOURCES`: the podnet block is at
`4df2895`, blob `429a7e9` (`git ls-tree`, the same blob at podnet's
head `ef189d2`). `check-sources.py` with clones of podnet and podrunner:
"pod-testkit: PodUtils/podnet at 4df2895: 1 files, 0 changes", and 0
changes in the three podrunner blocks. The check of all crates against
the heads of the consumers found other changes: T-1111.

# T-1111: `pod-guest`, `pod-release`, `pod-supervise`: the changes of podvm and podnet at their heads (port review)

**Source:** `scripts/check-sources.py` with clones of each source repository at its head (2026-11-23, T-1097).
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`check-sources.py` with clones of each repository of the `repo` lines at
their heads (podnet `ef189d2`, podvm `1a16a8f`, 2026-11-23)
reports 6 changes in three crates, so the next run of `upstream.yml` is
red:

```text
pod-guest: changed PodUtils/podvm:crates/podvm/src/machine/guest/state/tests_monitor.rs
pod-guest:     5b2b272, 8fd14c2, 4fa56ec
pod-release: changed PodUtils/podnet:src/update.rs (af42f0d)
pod-release: removed PodUtils/podnet:src/update/cosign.rs
pod-release: changed PodUtils/podnet:src/update/tests.rs (af42f0d)
pod-supervise: removed PodUtils/podvm:crates/podvm-supervise/src/stream.rs
pod-supervise: removed PodUtils/podvm:crates/podvm-supervise/src/stream/tests.rs
```

The commit messages name entries of the consumers' records (PodUtils/podnet@T-494 and others); the quote leaves them out.

- podnet `af42f0d` is the take of `pod-release` by podnet ("podnet update
  takes the verifier and the update of pod-release"). T-966 waits for it.
- podvm `93524ce` is the take of `pod_supervise::stream` by podvm (it
  removes `stream.rs` and its tests), as `docs/releases/v0.81.0.md` asks.
- podvm `5b2b272` changes one test of `tests_monitor.rs`: the socket of
  `a_save_leaves_a_whole_state_or_nothing` goes into a short directory
  (`test_socket::SocketDir`) for a long `TMPDIR`. `8fd14c2` and `4fa56ec`
  are the take of `pod_guest::warm::line`.

## Premise

- Read: the output of the check; `git show --stat af42f0d` in podnet;
  `git log` of `stream.rs` and `git show 5b2b272` of `tests_monitor.rs`
  in podvm; the `repo` and `taken` lines of the three `SOURCES`.
- Not read: the diff of `af42f0d` for a fix of the engine of
  `pod-release` before the take; whether `pod-guest`'s copies of the test
  (`warm/line/tests_queue.rs`, `qmp/tests/queue.rs`) make a socket under a
  long `TMPDIR`.

## Approach

1. `pod-release`: read the diff of `af42f0d` on `src/update.rs` and
   `src/update/tests.rs`; port a fix of the engine, if one. Add a `taken
   af42f0d` line to the podnet block. Then continue T-966 (the take of
   podnet).
2. `pod-supervise`: add a `taken 93524ce` line to the podvm block at
   `6ab9e93`.
3. `pod-guest`: add a `taken` line for the take of `pod_guest::warm::line`
   (`8fd14c2`) to the podvm block at `867f79e`. Port the change of
   `5b2b272` when a copy of the test makes a socket under the temporary
   directory: take `pod_testkit::host::socket_path`.
4. `check-sources.py` with the clones gives 0 changes.

## Prove

```sh
python3 -I scripts/check-sources.py pod-guest pod-release pod-supervise
```

## Done

2026-11-23. The takes record (`d8e4d7be`) added `taken af42f0d` to the
podnet block of `crates/pod-release/SOURCES`, `taken 93524ce` to the
podvm block of `crates/pod-supervise/SOURCES` and `taken 4fa56ec` to the
podvm block of `crates/pod-guest/SOURCES` at `867f79e`. The change of
`5b2b272` needs no port: the copy of the test in
`crates/pod-guest/src/qmp/tests/queue.rs` makes its socket in
`pod_testkit::host::socket_dir`, a short directory, and
`crates/pod-guest/src/warm/line/tests_queue.rs` makes no socket.
`upstream.yml` run 45224210077 (job `sources`, on main `b83985e`):
`pod-guest`, `pod-release` and `pod-supervise` give 0 changes. The
other changes of that run (`pod-testkit`, `pod-unit`) are T-1122.

# T-1109: `pod-core`: an atomic replace has no check of the temporary file before the rename (PodUtils/podssh#342)

**Source:** PodUtils/podssh#342 (COORD-135 of podssh), ask (e).
**Category:** feature
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podssh, ask (e): "`PodUtils/podssh:crates/podssh-cli/src/keygen_change.rs` writes a private
key beside the file and reads it back before the rename.
`files::replace` has no hook for that check. Ask: a check of the temporary
file before the rename (a closure, or a `verify` step), so that this copy
can end too." `PodUtils/podssh:crates/podssh-cli/src/keygen_change.rs`
(`replace`) writes the new key to a private file beside the key, syncs
it, opens it with the new passphrase and compares its public key, and only
then renames it over the key; on a failed check it removes the new file.
It has no sync of the directory.

## Premise

- Read: `crates/pod-core/src/files/replace.rs`,
  `crates/pod-core/src/files/replace_mode.rs`, `crates/pod-core/README.md`
  ("The replace of a file", which lists `keygen_change.rs` as "Not a
  copy"); the callers of `Replace` and `Step` in shallow clones of podssh,
  podrunner, podvm and podnet: none matches `Step`, which is
  `#[non_exhaustive]`.
- Not measured: the adoption in podssh.

## Approach

`Replace::write_checked(PATH, BODY, CHECK)`, beside `Replace::write`:
`CHECK` is an `FnOnce(&Path) -> io::Result<()>` that gets the path of the
temporary file after its write, its sync and its close, before the rename.
An error of the check removes the temporary file, leaves the target as it
was, and is a `Failed` of the new step `Step::Check` with the kind and the
text of the check's error. `replace`, `Replace::write` and
`replace_private` do not change.

## Prove

```sh
cargo test -p pod-core --all-features --lib files::replace
```

## Done

2026-11-23, this commit. `Replace::write_checked(PATH, BODY, CHECK)` and
`Step::Check` in `crates/pod-core/src/files/replace.rs` and
`crates/pod-core/src/files/replace_mode.rs`; `Replace::write` and the
tests' `run` take a check that passes. podssh's `keygen_change::replace`
becomes `Replace::new(Mode::Private).write_checked(path, text.as_bytes(),
|tmp| same_key(tmp, original, passphrase).map_err(io::Error::other))`,
which also syncs the directory. `crates/pod-core/README.md` names it, and
`keygen_change.rs` moves from "Not a copy" to the table of copies. Test
(failed before the fix: the check did not run):
`a_failed_check_of_the_temporary_file_leaves_the_target_and_no_temporary_file`
(`cargo test -p pod-core --all-features --lib files::replace`: 14
passed).

# T-1122: `pod-testkit`, `pod-unit`: the changes of podrunner and podssh at their heads (port review)

**Source:** `upstream.yml` run 45224210077 (job `sources`, on main `b83985e`, 2026-11-23).
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`upstream.yml` run 45224210077 reports 6 changes in two crates, so the
run is red:

```text
pod-testkit: changed PodUtils/podrunner:crates/podrunner-broker-fake/src/message.rs -> crates/pod-testkit/src/github/message.rs
check-sources: pod-testkit: PodUtils/podrunner at e7e5d4c: 6 files, 1 changes
pod-testkit: changed PodUtils/podrunner:docs/contracts/source-driver.md -> crates/pod-testkit/src/githome/wire.rs
check-sources: pod-testkit: PodUtils/podrunner at 0fd2218: 2 files, 1 changes
pod-unit: changed PodUtils/podssh:crates/podssh-cli/src/node_install/{system_tests.rs,system_text.rs,text.rs,windows.rs}
check-sources: pod-unit: PodUtils/podssh at db0db54: 9 files, 4 changes
```

The fakes of `pod-testkit` (`pod-fake-github`, `pod-fake-githome`) run
in the CI of podrunner and githome: a fix of podrunner's fake broker that
the fake of GitHub does not have is a defect of that CI.

## Premise

- Read: `git show` of podrunner `9fdf2c3` (`message.rs`, "the canned job
  gives strategy, matrix, needs and vars") and `43226db`
  (`source-driver.md`, the CPU time of the incus kind), with their
  messages; `git show 1fa8f87` of podssh on `node_install/` (PodUtils/podssh#342).
- Read: `crates/pod-testkit/src/github/message.rs`,
  `crates/pod-testkit/src/githome/wire.rs`, the three `SOURCES`.
- Not measured: a job of the fake of GitHub on the official runner after
  the change (the live test of the runner runs in podrunner's CI).

## Approach

1. Port the context data of `9fdf2c3` (`strategy`, `matrix`, `needs`,
   `vars` of a job with no matrix) into the job message of the fake of
   GitHub, with a test. The overrides of a job are podrunner's: this fake
   has none.
2. `43226db` changes a rule of the measure of a driver (the CPU time of
   the incus kind). The fake keeps the fields of a report as the session
   sends them: no port.
3. podssh `1fa8f87` replaces its copies of the quoting, the watchdog of
   the crontab, the UTF-16 of a task and the values of the hardening with
   calls into `pod-unit`: no logic to port. The renderers and the install
   steps in the same files are not taken, so move the podssh block to
   `1fa8f87` with the new blobs, not a `taken` line that ends the check
   of those files.
4. Move each block of `SOURCES` to the commit of its change, with the
   blobs of `git ls-tree`.

## Prove

```sh
cargo test -p pod-testkit --all-features --lib github::message
python3 -I scripts/check-sources.py --clone PodUtils/podrunner=PODRUNNER --clone PodUtils/podssh=PODSSH --clone PodUtils/podnet=PODNET pod-testkit pod-unit
```

## Done

2026-11-23. `crates/pod-testkit/src/github/message.rs`: the context
data of the job message has `strategy` (fail-fast true, job-index 0,
job-total 1, max-parallel 1), `matrix` null, and empty `needs` and
`vars`, as GitHub sends them for a job with no matrix. The runner
expands an expression only when each context that its schema names is a
key of the context data. The steps of this fake are literal `run:`
scripts, so no job of this fake failed; the change makes the message
match GitHub's. Test:
`github::message::tests::the_context_data_has_each_context_that_the_runner_expands_with`
(it fails on the code before: no `strategy`). Wire change for the
release notes: the job message of `pod-fake-github` (release asset and
ghcr image) has four more keys of `contextData`. `pod-fake-githome`:
no change.

`crates/pod-testkit/SOURCES`: the broker block is at `9fdf2c3` (blob
`10ed400` of `message.rs`; the other five blobs are the same), the
contract block at `43226db` (blob `71aa3c4` of `source-driver.md`;
`conformance.rs` the same), with no port of `43226db`.
`crates/pod-unit/SOURCES`: the podssh block is at `1fa8f87` with the
blobs of `text.rs`, `system_text.rs`, `system_tests.rs` and
`windows.rs`; no `taken` line, as podssh takes only `quote`,
`cron::WATCHDOG`, `windows::utf16` and the values of
`hardening::LINES`. `check-sources.py` with clones of podrunner
(`1f04680`), podssh (`444b518`) and podnet: "pod-testkit: PodUtils/podrunner
at 9fdf2c3: 6 files, 0 changes", "at 43226db: 2 files, 0 changes",
"pod-unit: PodUtils/podssh at 1fa8f87: 9 files, 0 changes", and 0 in
each other block.

# T-1160: `pod-testkit`: the fork fact of a job in the fake githome follows podrunner's rule of `e629fa8` (the second port after T-1122)

**Source:** `scripts/check-sources.py` against the clones of the sources at podrunner `9b40e32` (the daily `upstream.yml` turns red at its next run).
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

After T-1122, podrunner changed three imported files of `pod-testkit`:

```text
pod-testkit: changed PodUtils/podrunner:crates/podrunner-broker-fake/src/runner.rs -> crates/pod-testkit/src/github/key.rs
check-sources: pod-testkit: PodUtils/podrunner at 9fdf2c3: 6 files, 1 changes
pod-testkit: changed PodUtils/podrunner:crates/podrunner-fake/src/assigned.rs -> crates/pod-testkit/src/githome/offer.rs
check-sources: pod-testkit: PodUtils/podrunner at b0f8a36: 2 files, 1 changes
pod-testkit: changed PodUtils/podrunner:docs/contracts/source-driver.md -> crates/pod-testkit/src/githome/wire.rs
check-sources: pod-testkit: PodUtils/podrunner at 43226db: 2 files, 1 changes
```

The commits are `e629fa8` ("a head that is not the base is a fork", T-518 of
podrunner) and `2aacaea` ("R9 for the events that are not a pull request").
`assigned.rs` of podrunner now never takes the fork fact of the offer for a
real job: it takes the fact of the real job, or compares the head
repository and the repository by name, else `unknown`. The fake githome of
`pod-testkit` (`githome/offer.rs`, the match on `real.head_is_fork`) keeps
the fact of the offer when the real job gives none, so its answer to
`assigned` differs from podrunner's source. `source-driver.md` defines
`trust_inputs.head_is_fork` (the same id rule, and the value `no` for each
event that is not a pull request). `runner.rs` is the harness of the
official runner, which this crate does not start.

## Premise

- Read: `git show e629fa8 2aacaea` of podrunner for the three files and
  their messages; `crates/pod-testkit/src/githome/offer.rs`,
  `crates/pod-testkit/SOURCES`.
- Not measured: the conformance suite of podrunner against the fake githome
  after the port (its 15 tests are the conformance suite of podrunner).

## Approach

1. Port the fork fact of `assigned.rs` into `githome/offer.rs`: the real
   job's `head_is_fork`, else the head repository against the repository
   (case-insensitive name), else `unknown`; never the fact of the offer.
   The wire of the fake does not change for a job that gives the fact. Add
   a test that fails on the code before (a real job with no fact and no
   head repository gives `unknown`).
2. `source-driver.md`: the new text of the field is the contract of the
   fake; the test of the feature `githome` holds it where it checks the
   field. No other change.
3. `runner.rs` is the runner harness (the removal of `_diag/pages` and
   `_diag/blocks`): no port, as the key and the client assertion of the
   fake GitHub did not change. Say so in the comment of the block.
4. Move each block of `SOURCES` to the commit of its change, with the blobs
   of `git ls-tree`.

## Prove

```sh
cargo test -p pod-testkit --all-features
python3 -I scripts/check-sources.py --clone PodUtils/podrunner=PODRUNNER pod-testkit
```

## Done

2026-11-24. `crates/pod-testkit/src/githome/offer.rs`: `fork_fact` gives
the fork fact of `assigned` from the real job alone: its `head_is_fork`,
else its head repository against its repository (case-insensitive name),
else `unknown`; never the fact of the offer, as podrunner's `assigned.rs`
of `e629fa8`. Test:
`githome::offer::tests::assigned_keeps_no_fork_fact_of_the_offer` (it
fails on the code before: "no fact and no head", left `No`, right
`Unknown`). Wire change for the release notes: `pod-fake-githome`
answers `assigned` with `unknown` (not the fact of the offer) for a real
job with no fork fact and no head repository; a head that is not the
base gives `yes`.

The contract text of `source-driver.md` (`2aacaea`) is in the doc of
`TrustInputs::head_is_fork` and `RealJob::head_is_fork` of `pod-job`; the
three schemas have a `text` row each in `schemas/CHANGES.md`.
`runner.rs` (`clear_diag`, the files of the official runner) needs no
port: this crate starts no runner. `crates/pod-testkit/SOURCES`: the
broker block and the contract block are at `2aacaea`, the block of the
fake source at `e629fa8`. `check-sources.py` with a clone of podrunner
(`27a2e5d`): "PodUtils/podrunner at 2aacaea: 6 files, 0 changes", "at
e629fa8: 2 files, 0 changes", "at 2aacaea: 2 files, 0 changes".

2026-11-25. Proof by the consumer: podrunner took `v0.83.0` in `4fc871c`
(PodUtils/podrunner#351, COORD-129). Its conformance script of the fake
githome with `pod-fake-githome` 0.83.0 (the asset and the image of the tag) gives
15 of 15.

# T-1180: `pod-testkit`: the contract of the source and the driver at podrunner `aab63e5` (the third port of `source-driver.md`)

**Source:** `upstream.yml` run 45362406553 at `41886ae`, job `sources`.
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

After T-1160, podrunner changed one imported file of `pod-testkit`:

```text
pod-testkit: changed PodUtils/podrunner:docs/contracts/source-driver.md -> crates/pod-testkit/src/githome/wire.rs
check-sources: pod-testkit: PodUtils/podrunner at 2aacaea: 2 files, 1 changes
```

The commit is `aab63e5` ("incus: the use of a stopped instance from podvm
0.2.0-beta.39", T-611 of podrunner). The contract adds to the rule of the
measure of the incus kind: at the stop, the record of the init of podvm
`0.2.0-beta.39` or later gives the whole CPU time and the peak of the
instance, and `peak_rss_mib` takes the peak of that record.

## Premise

- Read: `git show aab63e5 -- docs/contracts/source-driver.md` of podrunner
  and its message; `crates/pod-testkit/src/githome/wire.rs`,
  `crates/pod-testkit/SOURCES`.
- The fake githome keeps the fields of a report as the session sends them
  (the note of T-1122 in `SOURCES`). It measures nothing.

## Approach

1. Compare the change with what the fake githome must do. The rule is a
   rule of the measure of a driver: no port.
2. Move the block of the conformance suite and the contract to `aab63e5`,
   with the blobs of `git ls-tree`, and say why in its comment.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podrunner=PODRUNNER pod-testkit
```

## Done

2026-11-24. No port: the change of `source-driver.md` at `aab63e5` is a
rule of the measure of the incus kind (the record of podvm at the stop of
an instance). The fake githome measures nothing and keeps the fields of a
report as the session sends them, so its wire does not change.
`crates/pod-testkit/SOURCES`: the block of the conformance suite and the
contract is at `aab63e5` (blob `aca580d` of `source-driver.md`; the blob of
`conformance.rs` did not change), with the reason in its comment.
`check-sources.py` with clones of podrunner (`aab63e5`), podssh and
podnet: "PodUtils/podrunner at aab63e5: 2 files, 0 changes"; the other
blocks of `pod-testkit` show 0 changes.

# T-1235: `pod-core`: the classes `CantCreate` (73) and `Internal` (70) (PodUtils/podssh#352)

**Source:** PodUtils/podssh#352 (COORD-142 of podssh, ask (a)); author
Azathothas, COLLABORATOR.
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh takes `pod_core::failure::Class::exit_code()` for six faults where
its code and the code of the class agree. Two codes of podssh have no
class:

| podssh code | `sysexits.h` | What podssh means |
| --- | --- | --- |
| 73 | `EX_CANTCREAT` | an output that cannot be created (the destination of `cp`) |
| 70 | `EX_SOFTWARE` | a fault inside the tool, a session cut short, a feature that this build lacks |

podssh asks for "a class for an output that cannot be created (73,
`EX_CANTCREAT`), and one for a fault inside the tool or a session cut
short (70, `EX_SOFTWARE`)". podssh keeps its own number for both until a
tag has the classes. Its table test then tells which rows agree.

Now `Class` in `crates/pod-core/src/failure.rs` has 13 classes. The
nearest class of 73 is `Unavailable` (69), and the nearest of 70 is
`Protocol` (76) or `Unsupported` (80): each gives a code that podssh
documents differently. `pod-release` has the same gap:
`crates/pod-release/src/lib.rs` says that `Error::CantWrite` is
`Unavailable` and that a consumer with a code of its own for a file that
it cannot write takes the variant (T-1237).

## Premise

- Read: `crates/pod-core/src/failure.rs` (`Class`, `ALL`, `exit_code`,
  `name`, `of_io`), `crates/pod-core/README.md` (the table of exit codes),
  `crates/pod-core/tests/exit_codes.rs` (the table and the schema are held
  to the code), `schemas/log.v1.schema.json` (the enum of `class`),
  `schemas/CHANGES.md` (the row of `permission` and `suite` is the model of
  an `added` row), `crates/pod-manual/src/facts.rs` (`failure_classes`,
  one `match` on `Class` with no `_` arm), `crates/pod-unit/src/model.rs`
  (the restart list is `Usage` and `Config`).
- Read in the consumers, shallow clones:
  `PodUtils/podssh:crates/podssh-cli/src/exitmap.rs` and
  `PodUtils/podssh:crates/podssh-cli/src/ssh/cloud/devtunnel.rs`; the
  repositories of podnet, podvm and podrunner for each `match` on `Class`.
- The codes 70 and 73 are free in the table: no class has them.
  `Permission` has 71.
- Not measured: a build of a consumer against a changed `Class`.

## Approach

1. `Class::Internal`, name `internal`, code 70 (`EX_SOFTWARE`): a fault
   inside the tool, or a session that ended before its end with no fault
   of the far end or of the network known. A far end that broke the
   protocol stays `Protocol` (76). `Class::of_io` does not change:
   `UnexpectedEof` stays `Protocol`.
2. `Class::CantCreate`, name `cantcreate`, code 73 (`EX_CANTCREAT`): an
   output (a file or a directory) that the tool must make cannot be made
   or written. A path that does not exist as an input stays `NotFound`
   (66), and a mode check of a file stays `Permission` (71).
3. Add both to `Class::ALL` (the order of the README table), `name` and
   `exit_code`. A doc comment for each variant.
4. The README of `pod-core`: two rows in the table of exit codes. Neither
   class goes into the list of `RestartPreventExitStatus` (64, 78, 79, 80):
   a later try can work after a freed disk or a one-time fault of a
   session. The call is C928.
5. The schema: add `cantcreate` and `internal` to the enum of `class` in
   `schemas/log.v1.schema.json`, and one row `| next | log.v1 | class |
   added | ... |` in `schemas/CHANGES.md` with the hash that
   `scripts/check-schemas.py` computes. The hand-off to podssh names the
   row.
6. Users in this workspace: `crates/pod-manual/src/facts.rs` gets two
   meanings (the `match` has no `_` arm, so the build fails until it
   does). `pod-link` (`pin.rs`) and `pod-proxy` (`serve.rs`) have a `_`
   arm: the new classes take their default. `pod-harness` and `pod-unit`
   keep their tables.
7. Other consumers that match on `Class`, read at their heads:
   - podssh: `PodUtils/podssh:crates/podssh-cli/src/ssh/cloud/devtunnel.rs`, `code_of`,
     has no `_` arm over `podssh_relay::devtunnel::Class` (a re-export of
     `pod_core::Class`). It stops to build at the tag. That is the
     compile-time signal that podssh asked for, and its table test then
     holds the rows. `PodUtils/podssh:crates/podssh-cli/src/ssh/cloud/warp/road.rs` has a
     `_` arm.
   - podnet: each `match` has a `_` arm (`PodUtils/podnet:src/warp/mod.rs`,
     `PodUtils/podnet:src/warp/h3.rs`, `PodUtils/podnet:src/link.rs`,
     `PodUtils/podnet:src/cli/cmd/link/p2p.rs`,
     `PodUtils/podnet:src/relay_reverse/seal.rs`,
     `PodUtils/podnet:crates/podnet-core/src/network/health.rs`).
     The build holds. A failure of a new class takes the default
     (`Fault::Unavailable`, 69, or `None`) until podnet adds an arm.
   - podvm and podrunner: no `match` on the variants of `Class`; they
     compare with `==`. The build holds.
8. Tests: `each_class_has_a_name_and_an_exit_code` holds the two codes and
   that 70 and 73 are in no other row; the two tests of
   `crates/pod-core/tests/exit_codes.rs` hold the README and the schema.
   A plant: code 73 changed to 69.

## Prove

```sh
cargo test -p pod-core
cargo test -p pod-manual --all-features
python3 -I scripts/check-schemas.py
cargo todo check
```

## Done

2026-11-24, this commit (call C928). `crates/pod-core/src/failure.rs`:
`Class::CantCreate` (name `cantcreate`, code 73, `EX_CANTCREAT`) and
`Class::Internal` (name `internal`, code 70, `EX_SOFTWARE`), each with a
doc comment, at the end of `Class::ALL` (15 classes), `name` and
`exit_code`. `Class::of_io` did not change, and `Class` has no
`non_exhaustive`. `crates/pod-core/README.md`: two rows of the table of
exit codes, and a sentence that 70 and 73 are not in
`RestartPreventExitStatus=64 78 79 80`. `crates/pod-manual/src/facts.rs`:
a meaning for each in `failure_classes`. `schemas/log.v1.schema.json`:
`cantcreate` and `internal` in the enum of `class`, written again by
`POD_BROKER_WRITE_SCHEMAS=1 cargo test -p pod-broker --lib schemas`;
`schemas/CHANGES.md`: the row `| next | log.v1 | class | added |` with the
SHA-256 `1c210602aa854ae774a262e1ad9dee1f49eaaa1440ab331cc1a28c5f9c210ca6`.
The users in this workspace: `pod-link` (`pin.rs`), `pod-proxy`
(`serve.rs`) and `pod-ws` (`way.rs`) have a `_` arm, and no arm of theirs
has a clear meaning for the two classes; `pod-harness` and `pod-unit` keep
their tables.

The test `failure::tests::each_class_has_a_name_and_an_exit_code` holds the
two codes and names, and that 70 and 73 are each in one row. On the code
before, it does not compile: "no variant, associated function, or constant
named `CantCreate` found for enum `failure::Class`". With the plant 73
changed to 69 it fails: "assertion `left == right` failed: CantCreate,
left: (69, "cantcreate"), right: (73, "cantcreate")".
`cargo clippy --workspace --all-targets --all-features -- -D warnings`:
clean. `cargo test -p pod-core -p pod-manual -p pod-broker -p pod-harness
-p pod-release --all-features`: each passed (pod-core lib 103). `cargo doc`
of pod-core, pod-manual and pod-release with `-D warnings`: clean.
`python3 -I scripts/check-schemas.py`: "13 schemas agree".
`sh scripts/plant-each.sh --apply`: 0 stale.

For the hand-off: podssh's `code_of` in
`PodUtils/podssh:crates/podssh-cli/src/ssh/cloud/devtunnel.rs` has no `_`
arm, and does not build at the tag until it adds both classes; that is the
signal that podssh asked for. The matches of podnet on `Class` go to their
`_` arm (`Fault::Unavailable`, 69, or `None`) until podnet adds an arm.

# T-1236: `pod-core`: the codes that a consumer keeps where its class gives another, in the README (PodUtils/podssh#352)

**Source:** PodUtils/podssh#352 (COORD-142 of podssh, ask (b)); author
Azathothas, COLLABORATOR.
**Category:** docs
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh asks that "pod-core's README lists the codes a consumer keeps where
its class gives another, or `Class::exit_code` takes a caller's table, so
that podssh can drop its own numbers for those rows too". podssh keeps
its documented code in five rows:

| podssh fault | podssh code | nearest class | code of the class |
| --- | --- | --- | --- |
| Revoked | 69 | `Revoked` | 78 |
| Capability (the host lacks what a mode needs) | 78 | `Unsupported` | 80 |
| a session cut short, a closed channel | 70 | `Protocol` | 76 |
| an output that cannot be created | 73 | none | none |
| not implemented in this build | 70 | `Unsupported` | 80 |

After T-1235 the last three rows agree with `Internal` (70) and
`CantCreate` (73). Two rows differ: `Revoked` (69 against 78) and
`Capability` (78 against 80). The difference of `Revoked` has an effect on
a supervisor: a unit with `RestartPreventExitStatus=78` stops on a
revoked credential from a tool that gives the code of the class, and
restarts a tool that gives 69.

Now the README of `pod-core` has one table of exit codes and no list of
the codes that a consumer keeps. `Class::exit_code` takes no argument.

## Premise

- Read: `crates/pod-core/README.md` ("Exit codes and the log line", and
  the adoption map, where podnet "keeps its exit codes and maps each class
  to one"), `crates/pod-core/src/failure.rs`,
  `crates/pod-core/tests/exit_codes.rs`;
  `PodUtils/podssh:crates/podssh-cli/src/exitmap.rs` (its table, `SHARED_CODES`).
- The rule of the owner (`AGENTS.md`, section 2) allows a consumer to
  change a code: no compatibility with a released binary is necessary.
  podssh keeps its codes because it does not change what a user sees.
- Not measured: how many scripts read the 69 of a revoked pair.

## Approach

1. Take the first of the two ways of podssh. The README of `pod-core` gets
   a section "Codes that a consumer keeps": a table with the consumer, its
   fault, its code, the class, the code of the class and the effect on a
   supervisor. The first rows are the two that differ after T-1235
   (`Revoked`, `Capability`). The section says that a consumer can move to
   the table at any time, and that a consumer lists here each code that it
   keeps.
2. A test in `crates/pod-core/tests/exit_codes.rs` reads the section: each
   row names a class of `Class::ALL`, the code of the class is the code of
   the row, and the kept code is another one.
3. No `Class::exit_code` that takes a caller's table. A table of a
   caller is a second table, and the supervisor reads one table for each
   tool (`Class::exit_code` doc). A consumer with its own `match` on
   `Class` holds it with its own test, as podssh does. The call is C929.
   If podssh answers that a README list does not remove its numbers, the
   entry reopens the choice with its reason.
4. The reply to podssh (a COORD comment of the coordinator): the table
   holds 70 and 73 from the tag of T-1235; podssh can move `Revoked` to 78
   and `Capability` to 80, as the owner's rule allows, or keep them and
   list them in this section.

## Prove

```sh
cargo test -p pod-core --test exit_codes
cargo todo check
```

## Start condition

T-1235 has its tag, so that the table of the section is the table of the
code.

## Done

2026-11-24, this commit (call C929). `crates/pod-core/README.md`: the
section "Codes that a consumer keeps", after "Exit codes and the log line".
Its table has the columns consumer, fault, code, class, code of the class
and effect on a supervisor. It has two rows, both of podssh, read from
`PodUtils/podssh:crates/podssh-cli/src/exitmap.rs` (`Origin::Own`): `Revoked`
(69, class `revoked`, 78) and `Capability` (78, class `unsupported`, 80).
The text says that a consumer can move to the table at any time and lists
here each code that it keeps. `Class::exit_code` takes no table of a
caller. The test
`a_kept_code_differs_from_the_code_of_its_class` in
`crates/pod-core/tests/exit_codes.rs` reads the section: each row names a
class of `Class::ALL`, the column "Code of the class" is the code of the
class, the kept code is another one, the effect is not empty, and no pair
of consumer and fault is twice. Before the section, it fails: "the README
has no section \"Codes that a consumer keeps\"". With the code of the class
of the `Revoked` row changed to 79, it fails: "the code of `revoked` is
78, left: Some(79)". The reply to podssh (step 4) is a COORD comment of the
coordinator.

# T-1237: `pod-release`: `Error::CantWrite` has the class `CantCreate` (73) (PodUtils/podssh#352)

**Source:** PodUtils/podssh#352 (COORD-142 of podssh, ask (a)); found
while reading the users of `Class` (a second user of the class 73).
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`crates/pod-release/src/lib.rs` gives `Error::CantWrite` (the binary could
not be replaced; it is as it was) the class `Unavailable`, and
`crates/pod-release/src/cli.rs` gives it the code 69 with `Unavailable`.
Its doc comment says that a consumer with its own code for a file that it
cannot write (`EX_CANTCREAT`) takes the variant. The README of the crate
says that podssh does this by the variant. The CLI of the crate has a
second table of constants (`EXIT_USAGE`, `EXIT_NOT_FOUND`,
`EXIT_UNAVAILABLE`, `EXIT_REFUSED`) beside `Class::exit_code`. With the
class `CantCreate` (T-1235), the variant has a class, and the consumer
needs no private mapping.

## Premise

- Read: `crates/pod-release/src/lib.rs` (`Error`, `class`),
  `crates/pod-release/src/cli.rs` (`code`, `facts`, the test of the
  classes), `crates/pod-release/src/keep.rs` and
  `crates/pod-release/src/update.rs` (the two places that make
  `CantWrite`), `crates/pod-release/README.md` (section "Failures").
- Read in podnet: `PodUtils/podnet:src/update.rs` uses `pod_release::update` and
  `pod_release::keep` and does not read `Error::class()` or the variant,
  by `grep`; podvm and podrunner do not use `pod-release`.
- Not read: how podssh maps `CantWrite` today (its code is in a module
  that T-820 of podssh moves).

## Approach

1. After T-1235: `Error::class()` gives `Class::CantCreate` for
   `CantWrite`; the doc comment follows.
2. `cli.rs`: `code` gives 73 for `CantWrite`, from a constant
   `EXIT_CANT_CREATE`, and `facts` has a row `cantcreate` (73). Derive
   the other constants from `Class::exit_code` where the crate allows, so
   that no second table stays (`scripts/codegraph.py similar` shows the
   twin).
3. The README of the crate: remove "podssh maps `CantWrite` to
   `EX_CANTCREAT` by the variant".
4. Tests: the test of the classes in `cli.rs` holds 73 for `CantWrite`.
5. Effect on a user: `pod-release` as a command exits 73, not 69, for a
   binary that it could not replace. The manual of the command (its drift
   test in `cargo test`) has the row.

## Prove

```sh
cargo test -p pod-release --all-features
cargo todo check
```

## Start condition

T-1235 is done.

## Done

2026-11-24, this commit. `crates/pod-release/src/lib.rs`: `Error::class()`
gives `Class::CantCreate` (73) for `CantWrite`, not `Unavailable` (69); the
doc comment says so. `crates/pod-release/src/cli.rs`: `code` gives the code
of the class from `Class::exit_code`, and `Error::Config` stays a usage
error (64); the second table of the variants is gone.
`crates/pod-release/README.md`, "Failures": `CantWrite` is `CantCreate`
(73, `EX_CANTCREAT`), in place of "podssh maps `CantWrite` to
`EX_CANTCREAT` by the variant". A measurement changed steps 2 and 5 of the
Approach: the command `pod-release` (verify, sums, index, man) replaces no
binary and gives no `CantWrite`, so it gets no constant `EXIT_CANT_CREATE`
and no fact `cantcreate`: a fact of a code that the command never gives
is wrong in its manual. A consumer that calls `update` or `keep` and
`cli::code` gets 73. The constants `EXIT_*` stay literals, as the drift
test of the manual reads them from the source
(`pod_manual::scan::exit_constants`); the test of the classes holds each
one to `Class::exit_code`.

The test `cli::tests::the_exit_codes_are_the_codes_of_the_classes` holds
that `CantWrite` has the class `CantCreate` and the code 73. On the code
before it fails: "assertion `left == right` failed, left: (Unavailable,
69), right: (CantCreate, 73)". `cargo test -p pod-release --all-features`:
each passed (lib 66). `cargo clippy --workspace --all-targets
--all-features -- -D warnings`, `cargo doc` of pod-core, pod-manual and
pod-release with `-D warnings`, and `cargo fmt --all --check`: clean.
`sh scripts/plant-each.sh --apply`: 0 stale.

For the hand-off: podnet's `src/update.rs` reads no `Error::class()`, so
it does not change; podssh can drop its own mapping of `CantWrite` to 73.

# T-1238: `pod-core`: no class for `EX_DATAERR` (65), which podssh uses (PodUtils/podssh#352)

**Source:** PodUtils/podssh#352 (COORD-142 of podssh): "`EX_DATAERR` (65)
has no class either". Not an ask; recorded so that the gap has a decision.
**Category:** research
**Milestone:** M0
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The message names that 65 has no class and asks nothing for it.
podssh uses `EX_DATAERR` in `PodUtils/podssh:crates/podssh-cli/src/net/join.rs`,
`PodUtils/podssh:crates/podssh-cli/src/net/invite.rs` and
`PodUtils/podssh:crates/podssh-cli/src/net/policy_cmd.rs`: a net state that cannot be
read, a policy that widened, a check that failed. Its table gives 65 to a
passphrase that does not open a key file. `Class` has `Usage` (64, a value
of the caller) and `Protocol` (76, the far end), and no class for input
that was there and was wrong. A consumer that needs 65 keeps its own
number, as T-1236 lists.

## Premise

- Read: `crates/pod-core/src/failure.rs` (no class has 65),
  `PodUtils/podssh:crates/podssh-cli/src/exitmap.rs` (the doc of
  `EX_DATAERR`) and its uses by `grep`.
- Not measured: how many failures of the other consumers are of this kind.
  podnet, podvm and podrunner show no use of 65 in a match on `Class`.

## Approach

1. After T-1235 and T-1236, read the table test of podssh: it tells which
   uses of 65 stay with no class.
2. If two consumers or more have a use, add `Class::Data` (65, `EX_DATAERR`:
   an input was there and its content is wrong) with the same steps as
   T-1235 (README row, schema enum, `CHANGES.md` row, `pod-manual` meaning).
   If only podssh has uses, list 65 in the section of T-1236 and keep it
   out of `Class`.
3. Write the call in `docs/decisions.md`.

## Decision

Two consumers use 65 (call C935): podssh and podnet. So `Class::Data`
(name `data`, code 65, `EX_DATAERR`) is in `pod-core`: an input was there
and its content is wrong.

## Prove

```sh
cargo test -p pod-core
cargo test -p pod-manual --all-features
python3 -I scripts/check-schemas.py
cargo todo check
```

## Start condition

T-1236 is done and podssh's table test at the tag of T-1235 shows the
uses of 65.

## Done

2026-11-25, this commit (call C935). The reading, at the heads of the
consumers:

- podssh: `PodUtils/podssh:crates/podssh-cli/src/exitmap.rs` (raw file
  of `main`) has `EX_DATAERR` (65) in `sysexits` ("a passphrase that does
  not open its key file") and no row of 65 in `TABLE`: each use of 65
  stays with no class. The code search of GitHub (forge.web.pkgforge.dev)
  gives 14 files of podssh with `EX_DATAERR`, among them
  `PodUtils/podssh:crates/podssh-cli/src/net/join.rs`,
  `PodUtils/podssh:crates/podssh-cli/src/net/invite.rs`,
  `PodUtils/podssh:crates/podssh-cli/src/net/policy_cmd.rs` and
  `PodUtils/podssh:crates/podssh-cli/src/agent/credentials.rs`.
- podnet, a shallow clone at `a8f6141`:
  `PodUtils/podnet:crates/podnet-core/src/exit.rs` has `Fault::DataError`
  and `DATA_ERROR` (65): "input that podnet refuses: a received entry with
  a bad name or kind, a name that exists, data that does not agree"
  (`podnet receive`; its manual row `data-error` in
  `PodUtils/podnet:src/manual/facts.rs`, and five tests). Its
  `code_of_class` maps a class to 65 only when the class gives 65.
- podvm at `5735526` and podrunner at `83fb84c`: no exit code 65 (the one
  match of `65` in podvm is the length of a node name of `uname`).

Two consumers use 65, so step 2 takes the class.
`crates/pod-core/src/failure.rs`: `Class::Data` (name `data`, code 65),
with a doc comment, at the end of `Class::ALL` (16 classes), `name` and
`exit_code`; the doc of `exit_code` says that 65 is not a code that stops
a restart. `crates/pod-core/README.md`: a row of the table of exit codes,
and 65 in the sentence of the codes that are not in
`RestartPreventExitStatus=64 78 79 80`. `crates/pod-manual/src/facts.rs`:
the meaning "An input was there, and its content is wrong."
`schemas/log.v1.schema.json`: `data` in the enum of `class`, written again
by `POD_BROKER_WRITE_SCHEMAS=1 cargo test -p pod-broker --lib schemas`;
`schemas/CHANGES.md`: the row `| next | log.v1 | class | added |` with the
SHA-256 `58fe3bcb786c9fc6d81fdd5154f62b9f68d1f494333041844ab42e0d3f460913`.
The test `failure::tests::each_class_has_a_name_and_an_exit_code` holds
`(65, "data")` and that 65 is in one row only; the tests of
`crates/pod-core/tests/exit_codes.rs` hold the README and the schema to
`Class::ALL`. Results: `cargo test -p pod-core -p pod-manual -p pod-broker
--all-features`: 338 passed, 0 failed (pod-core lib 104, pod-manual lib
71, pod-broker lib 21, `tests/exit_codes.rs` 3).
`python3 -I scripts/check-schemas.py`: "13 schemas agree".
`cargo clippy --workspace --all-targets --all-features -- -D warnings`:
clean. The build of podssh and of podnet at the class is not measured.

For the hand-off: podssh's `code_of` in
`PodUtils/podssh:crates/podssh-cli/src/ssh/cloud/devtunnel.rs` has no `_`
arm, so it does not build at the next tag until it adds `Class::Data`;
podssh can then give its uses of 65 the class `Data`. podnet's `code_of_class`
gives 1 for 65 until it adds `DATA_ERROR` to its list.

# T-1243: `pod-testkit`: the auth of the fake broker at podrunner `2a55cd9` (port review of `auth.rs`)

**Source:** `upstream.yml` run 45423205689 at `5fd6fb7`, job `sources`.
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

After T-1160, podrunner changed one imported file of `pod-testkit`:

```text
pod-testkit: changed PodUtils/podrunner:crates/podrunner-broker-fake/src/auth.rs -> crates/pod-testkit/src/github/broker.rs, crates/pod-testkit/src/github/key.rs
check-sources: pod-testkit: PodUtils/podrunner at 2aacaea: 6 files, 1 changes
```

The commit is `2a55cd9` ("checkout: ref: of the same repository gives the
commit of the ref in the local git", T-640 of podrunner). `need` of
`auth.rs` lets the job token get `/_checkout/COMMIT.tar.gz`, the tarball of
a commit of the local git. The route is in `actions.rs` of the fake broker,
which is not an imported file.

## Premise

- Read: `git show 2a55cd9` of podrunner (`auth.rs`, `actions.rs`) and its
  message; `crates/pod-testkit/src/github/broker.rs`,
  `crates/pod-testkit/src/github/key.rs`, `crates/pod-testkit/SOURCES`.
- The fake GitHub of `pod-testkit` runs a job of `run:` steps. It has no
  route of the tree of a job (no `_checkout.tar.gz`) and no table of the
  credential of each route.

## Approach

1. Compare the change with what the fake GitHub must do. The new route is
   a route of the local mode of podrunner; the fake GitHub serves no tree:
   no port.
2. Move the broker block to `2a55cd9`, with the blobs of `git ls-tree`, and
   say why in its comment. The block has no `taken` line, so none is due.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podrunner=PODRUNNER --clone PodUtils/podnet=PODNET pod-testkit
```

## Done

2026-11-24. No port: `2a55cd9` adds `/_checkout/` to the routes of `need`
that take the job token, for the tarball of a commit of the local git
(the `ref:` of `actions/checkout` in the local mode of podrunner). The fake
GitHub of `pod-testkit` serves no tree of a job, and its key and its client
assertion did not change, so its wire does not change.
`crates/pod-testkit/SOURCES`: the broker block is at `2a55cd9` (blob
`fc88acd` of `auth.rs`; the other 5 blobs did not change), with the reason
in its comment. `check-sources.py` with clones of podrunner (`c5c6b12`)
and podnet: "PodUtils/podrunner at 2a55cd9: 6 files, 0 changes"; the
other blocks of `pod-testkit` show 0 changes.

# T-1355: `pod-testkit`: the contract of the source and the driver at podrunner `4fc871c` (the fourth port of `source-driver.md`)

**Source:** `scripts/check-sources.py` against the clone of podrunner at `83fb84c` (the take of `v0.83.0`, PodUtils/podrunner#351); the daily `upstream.yml` turns red at its next run.
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

After T-1180, podrunner changed one imported file of `pod-testkit`:

```text
pod-testkit: changed PodUtils/podrunner:docs/contracts/source-driver.md -> crates/pod-testkit/src/githome/wire.rs
check-sources: pod-testkit: PodUtils/podrunner at aab63e5: 2 files, 1 changes
```

The commit is `4fc871c` (the take of `v0.83.0` and podvm `0.2.0-beta.40`,
T-611 of podrunner). The contract adds to the rule of the measure of the
incus kind: the record of the init of podvm `0.2.0-beta.40` or later is
needed on a host with AppArmor and cgroup v2.

## Premise

- Read: `git show 4fc871c -- docs/contracts/source-driver.md` of
  podrunner; `crates/pod-testkit/src/githome/wire.rs`,
  `crates/pod-testkit/SOURCES`.
- The fake githome keeps the fields of a report as the session sends them
  (the note of T-1122 in `SOURCES`). It measures nothing.

## Approach

1. Compare the change with what the fake githome must do. The rule is a
   rule of the measure of a driver: no port.
2. Move the block of the conformance suite and the contract to `4fc871c`,
   with the blobs of `git ls-tree`, and say why in its comment.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podrunner=PODRUNNER --clone PodUtils/podnet=PODNET pod-testkit
```

## Done

2026-11-25. No port: the change of `source-driver.md` at `4fc871c` is a
rule of the measure of the incus kind (the version of podvm that gives the
record at the stop). The fake githome measures nothing, so its wire does
not change. `crates/pod-testkit/SOURCES`: the block of the conformance
suite and the contract is at `4fc871c` (blob `753c871` of
`source-driver.md`; the blob of `conformance.rs` did not change), with the
reason in its comment. `check-sources.py` with clones of podrunner
(`83fb84c`) and podnet: "PodUtils/podrunner at 4fc871c: 2 files, 0
changes"; the other blocks of `pod-testkit` show 0 changes.

# T-1375: `pod-testkit`: the contract of the source and the driver after podrunner `4fc871c` (the fifth port of `source-driver.md`)

**Source:** `scripts/check-sources.py` against the clone of podrunner at `f6a9a940` (the head of `main`, while the take of `v0.84.0`, PodUtils/podrunner#356, was read), then at `fcff5bc` (the head of `main` after the take at `72cd0ab`).
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

After T-1355, podrunner changed one imported file of `pod-testkit`:

```text
pod-testkit: changed PodUtils/podrunner:docs/contracts/source-driver.md -> crates/pod-testkit/src/githome/wire.rs
check-sources: pod-testkit: PodUtils/podrunner at 4fc871c: 2 files, 1 changes
```

Six commits of 2026-11-25 (`8199cb2c`, `6e4f876b`, `4fdad0c0`, `c6566972`,
`caaaa2d7`, `f6a9a940`) add four rules to the contract:

- A file of a `credential` has a plain name: 1 to 64 bytes, not `.` or `..`,
  and no `/`, `\`, space, control byte or DEL. The mint refuses a credential
  with no files or with another name (`credential-unavailable`).
- A job with a `rw` cache ends with the code `cache-mismatch`. A job with a
  `ro` cache keeps it only when the event of the hook is the event of the
  facts of `assigned`, the hook names no head of a fork, and the facts give
  the same scope.
- The facts of `keep` give the `ref`, the `repo_id` and the event of the real
  job. A source that does not know one gives it empty, never the value of
  the offer.
- podrunner moves a unit from `started` to `running` at the first of three
  marks, and a `started` event that names another runner ends the unit
  (`job-mismatch`). A job of the run of the offer gets a mark and no
  question.

podrunner took `v0.84.0` at `72cd0ab`; its `main` then holds `72cd0ab`,
`3391edc` and `f2716a1`. Against podrunner at `fcff5bc`, four imported
files of `pod-testkit` changed:

```text
pod-testkit: changed PodUtils/podrunner:crates/podrunner-broker-fake/src/message.rs -> crates/pod-testkit/src/github/message.rs
pod-testkit: changed PodUtils/podrunner:crates/podrunner-fake/src/assigned.rs -> crates/pod-testkit/src/githome/offer.rs
pod-testkit: changed PodUtils/podrunner:crates/podrunner-source/src/conformance.rs -> crates/pod-testkit/tests/githome.rs
pod-testkit: changed PodUtils/podrunner:docs/contracts/source-driver.md -> crates/pod-testkit/src/githome/wire.rs
```

- `message.rs` (`3391edc`): the context `github` of the job message of the
  fake broker gives `ref` and `repository_id`; the job-started hook sends
  them in `assigned`.
- `assigned.rs` (`8199cb2`): the fake source gives no `ref` of the offer
  for a real job of another run, and no `repo_id` of the offer for a real
  job of another repository.
- `conformance.rs` (`72cd0ab`): the `RealJob` of the suite has the fields
  `git_ref` and `repo_id` of `pod-job` v0.84.0.
- `source-driver.md` (`3391edc`): the hook sends the `ref` and the
  `repo_id` of the real job when the runner has them.

## Premise

- Read: `git diff 4fc871c f6a9a940 -- docs/contracts/source-driver.md` of
  podrunner; `crates/pod-testkit/src/githome/offer.rs` (`assigned`,
  `fork_fact`), `crates/pod-testkit/src/githome/wire.rs` (the mint),
  `crates/pod-testkit/SOURCES`.
- Not read: whether the fake githome must change for the second and third
  rule (its `assigned` gives the fork fact of the real job alone, T-1160;
  the cache facts are new). The mint of the fake gives fixed file names.
- The take of `v0.84.0` of podrunner (PodUtils/podrunner#356) names the
  commits `72cd0ab`, `3391edc` and `f2716a1`, which the remote of podrunner
  did not hold when this entry was written. The change above is on `main`
  of podrunner, before them. Read the diff of those commits when they are
  on `main`.
- Read later: the head of podrunner's `main` is `fcff5bc`
  (`git ls-remote`); no commit after `3391edc` changes the four files.
  `git diff 2a55cd9 fcff5bc -- crates/podrunner-broker-fake/src/message.rs`,
  `git diff e629fa8 fcff5bc -- crates/podrunner-fake/src/assigned.rs`,
  `git diff 4fc871c fcff5bc -- crates/podrunner-source/src/conformance.rs docs/contracts/source-driver.md`;
  `name_is_plain` of `podrunner-schema/src/secret.rs` at `fcff5bc`.
- `tests/githome.rs` already gives `git_ref` and `repo_id` (T-1362).

## Approach

1. Compare each rule with what the fake githome must do. A rule of the
   measure or of the runner (the marks, the move to `running`) is no port.
2. Port the rules that the wire of the fake must follow: the facts `ref`,
   `repo_id` and event of `assigned`, and the names of the files of the mint
   (the fake gives fixed names; add a test of each refused name if the fake
   checks a credential of its own).
3. Move the block of the contract to the commit of the port, with the blobs
   of `git ls-tree`, and say why in its comment.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podrunner=PODRUNNER --clone PodUtils/podnet=PODNET pod-testkit
cargo test -p pod-testkit --all-features
```

## Done

2026-11-25. The port point is podrunner `fcff5bc`. Commit: see `git log`
for T-1375.

- The fake GitHub: the context `github` of each job message gives `ref`
  (`refs/heads/main`, `JOB_REF`) and `repository_id`. The id is the id of
  the repository in the webhooks (`pod_testkit::github::repository_id`),
  not podrunner's fixed `4242`. Test
  `github::message::tests::the_github_context_gives_the_ref_and_the_repository_id`.
- The fake githome: `assigned` gives an empty `ref` for a real job of
  another run or another repository (a run id is of one repository; podrunner's
  fake clears it for another run alone), and no `repo_id` for a real job
  of another repository. Each offer of the control API gives the `ref`
  and the `repo_id` of its repository in a linked fake GitHub, so that the
  facts of the hook and of the offer agree for the job of the offer. Test
  `githome::offer::tests::assigned_gives_no_ref_or_repository_id_of_the_offer_for_another_job`.
- The mint of a linked fake githome refuses a JIT configuration with no
  file or with a file name that is not plain (`credential-unavailable`),
  before it gives the job to the runner. Tests
  `githome::link::tests::a_credential_file_has_a_plain_name` (each refused
  name of the contract) and
  `githome::wire::tests::the_made_up_files_have_plain_names`.
- No port, with the reason in the comment of the block in `SOURCES`: the
  rule of a cache of a unit, the marks of the job-started hooks and the
  move from `started` to `running` are rules of podrunner. The fake keeps
  no cache and has no hook, and its control API sends a `started` with
  each runner name. `conformance.rs`: no code change (T-1362 gave the
  fields).
- The answers of `pod-fake-githome` and `pod-fake-github` and podrunner's
  new steps: before this port, the job message of `pod-fake-github` gave
  no `ref` and no `repository_id`, so the hook sent none; the `keep` of
  `pod-fake-githome` gave the `ref` and the `repo_id` of the offer for a
  job of another run or repository; and an offer gave no `repo_id`, so the
  repository id of the hook never matched the facts. This port removes
  each difference. No other difference remains, so no new entry.
- Each new test failed with its defect planted by hand (the ref not
  cleared, DEL and space taken as plain, no `repository_id` in the
  context): 3 failed, 21 passed.
- `crates/pod-testkit/SOURCES`: the three blocks of podrunner are at
  `fcff5bc`, with the blobs of `git ls-tree` (`message.rs` `08b76aa`,
  `assigned.rs` `a19de1a`, `conformance.rs` `3d8f939`,
  `source-driver.md` `8f5167a`). `check-sources.py --clone
  PodUtils/podrunner=CLONE pod-testkit` (the clone at `fcff5bc`): each
  block 0 changes, exit 0.
- `cargo test -p pod-testkit --all-features`: 24 unit tests, 5 of
  `tests/githome.rs`, 3 of `tests/github.rs`, 7 of `tests/guards.rs` and
  3 of `tests/listener.rs` passed. `cargo clippy -p pod-testkit
  --all-targets --all-features -- -D warnings` and `cargo fmt --all
  --check` passed.
- The shared rule of a plain name of a credential file is T-1420.

# T-1397: `pod-testkit`: the contract of the source and the driver after podrunner `7bf541c` (the sixth port of `source-driver.md`)

**Source:** `upstream.yml` 45639205681 (job `sources`), `scripts/check-sources.py`.
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

After T-1375, podrunner changed one imported file of `pod-testkit`:

```text
pod-testkit: changed PodUtils/podrunner:docs/contracts/source-driver.md -> crates/pod-testkit/src/githome/wire.rs
```

The commit is `7bf541c` ("serve: require a declared runner hook for
assignment checks", PodUtils/podrunner@T-663). It changes the rules of the job-started hook in the contract:

- The hook asks `serve` for a verdict before each job when the pin sets
  `assignment_hook = true`. When the runs differ, `serve` sends
  `assigned` to the source with the facts of the real job.
- A job of another run keeps a `rw` cache only when the ref and the
  repository id of the hook agree with the source and the ref allows
  writes.
- For a job of the run of the offer, `serve` answers `keep` directly. The
  first verdict is final. The control front returns `no-hook` for a unit
  whose payload lacks the required hook.

The rule of the handoff: a step of githome's answers that podrunner writes
and that differs from `pod-fake-githome` or `pod-fake-github` is an entry
here.

## Premise

- Read: `git diff fcff5bc b474354 -- docs/contracts/source-driver.md` of
  podrunner (one hunk, from `7bf541c`); `git show 7bf541c` of
  `PodUtils/podrunner:crates/podrunner-slots/src/assigned.rs` (`assignment_key`, `decide`),
  `PodUtils/podrunner:crates/podrunner-slots/src/start.rs` (the variable
  `PODRUNNER_ASSIGNMENT_HOOK` of the unit),
  `PodUtils/podrunner:images/runner/podrunner-job-started.sh`,
  `PodUtils/podrunner:crates/podrunner-broker-fake/tests/runner.rs`; `git show 192a7f5`
  (the hook uses `agent: false`).
- Read here: `crates/pod-testkit/src/githome/wire.rs` (`Request::Assigned`),
  `crates/pod-testkit/src/githome/offer.rs` (`assigned`),
  `crates/pod-testkit/src/github/message.rs` (the context `github`),
  `crates/pod-testkit/SOURCES`.
- `decide` at `b474354` gives `keep` with no question to the source for a
  job of the run of the offer, as before. A source still gets `assigned`
  only for a job of another run.
- The strict hook sends the facts `run_id`, `job_name`, `event`,
  `repository`, `actor`, `ref` and `repo_id` from `GITHUB_*` variables.
  The job message of `pod-fake-github` gives each one but `actor`, which
  was the same before `7bf541c` (the hook sends it empty).
- Not measured: a run of the real runner with `PODRUNNER_ASSIGNMENT_HOOK=1`
  against `pod-fake-github` (no guest, no runner here).

## Approach

1. Compare each new rule with the answers of the fake githome (the source
   wire) and the job message of the fake GitHub.
2. A rule of `serve`, of the control front or of the hook is no port.
3. Move the block of the contract in `SOURCES` to the head of podrunner,
   with the blobs of `git ls-tree`, and say why in its comment.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podrunner=PODRUNNER --clone PodUtils/podnet=PODNET pod-testkit
cargo test -p pod-testkit --all-features
```

## Done

2026-11-25. No port. Commit: see `git log` for T-1397.

- The declaration `assignment_hook`, the verdict of `serve` for a job of
  the run of the offer, the final first verdict and the code `no-hook` are
  rules of podrunner (`serve`, its control front and the hook of the
  runner image). The rule of a `rw` cache of a job of another run is a
  rule of podrunner on the facts of `keep`, which the fake gives since
  T-1375.
- The answers of `pod-fake-githome` and `pod-fake-github` do not change:
  the source gets `assigned` only for a job of another run, as before, and
  the job message of the fake GitHub already gives the facts that the
  strict hook sends. No difference remains, so no new entry.
- `crates/pod-testkit/SOURCES`: the block of the contract and the
  conformance suite is at podrunner `b474354` (`source-driver.md`
  `0c80cce`; `conformance.rs` `3d8f939`, not changed), with the reason in
  its comment. `check-sources.py --clone PodUtils/podrunner=CLONE --clone
  PodUtils/podnet=CLONE pod-testkit` (podrunner at `b474354`): each block
  0 changes, exit 0.
- No code change, so no new test. `cargo test -p pod-testkit
  --all-features`, `cargo clippy -p pod-testkit --all-targets
  --all-features -- -D warnings` and `cargo fmt --all --check` passed.

# T-1413: `pod-core`: a class for an output that could not be written (exit 74, `EX_IOERR`) (PodUtils/podssh#363, ask 3)

**Source:** PodUtils/podssh#363 (COORD-153 of podssh, ask 3, optional; PodUtils/podssh@T-965; author MEMBER).
**Category:** feature
**Milestone:** M0
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh gives exit 74 (`EX_IOERR` of sysexits) with one line when a write of
its output fails (`output::deliver` in its `podssh-cli`; a closed stdout at
the start is told from the `/dev/null` stand-in of Rust). podssh asks for a
class of `pod_core::Class` for "an output that could not be written", if
podnet or podvm need the same, so the code has one copy.

## Premise

- Read: the body of PodUtils/podssh#363; `Class` has 16 items with `Data`
  (T-1238).
- Not read: whether podnet, podvm or podrunner give an exit code for a
  failed write of their output; whether `Class::Io` or a near class exists.

## Approach

1. Read the exit codes of the four consumers for a failed write of the
   output.
2. When two or more need it, add the class (code 74) and its row in the
   README of `pod-core`; else record the reading and close the entry with
   the class not added, by a call in `docs/decisions.md`.

## Prove

```sh
cargo test -p pod-core --all-features
```

## Done

2026-12-02. Commit: see `git log` for T-1413. Call C1037.

- Step 1, the reading of the consumers: podssh gives 74 with one line
  (`PodUtils/podssh:crates/podssh-cli/src/output.rs`, `deliver`); podvm
  gives 125 (`PodUtils/podvm:crates/podvm/src/names/stdout.rs`); podnet
  drops a failed write of its print macros
  (`PodUtils/podnet:src/main.rs`); podrunner gives no code for it. Two
  consumers end on a failed write; one gives 74.
- Step 2: `Class::IoErr` (74, the name `ioerr`), the last item of
  `Class::ALL` (17 classes). 74 is not in the list of
  `RestartPreventExitStatus`. The row of the table of exit codes in
  `crates/pod-core/README.md`; the row of podvm's 125 in "Codes that a
  consumer keeps"; the line of `pod_manual::facts::failure_classes`; the
  value `ioerr` of `class` in `schemas/log.v1.schema.json` (written by
  `pod-broker`), with its row `added` of the tag `next` in
  `schemas/CHANGES.md`. The uses stay in the consumers: podssh can give
  `Class::IoErr` in place of its `EX_IOERR`.
- Tests: `each_class_has_a_name_and_an_exit_code`
  (`crates/pod-core/src/failure_tests.rs`: 74 is in one row, with the name
  `ioerr`); `crates/pod-core/tests/exit_codes.rs` (the README table, the
  kept row of podvm, the log schema).
- `cargo test -p pod-core -p pod-manual -p pod-harness --all-features`:
  305 passed, 0 failed. `POD_BROKER_WRITE_SCHEMAS=1 cargo test -p
  pod-broker --all-features --lib schemas`: 3 passed. `python3 -I
  scripts/check-schemas.py`: clean. `cargo clippy -p pod-core -p
  pod-manual --all-targets --all-features -- -D warnings` and `cargo fmt
  --all --check`: clean.
- No plant: the table tests of the README and of the schema hold the
  class.

# T-1518: `pod-guest`: the parts of podvm's `ext.rs` for a disk of the tree of an image, after `a00e3a4` (port)

**Source:** `upstream.yml` 45838753274 (job `sources`), `scripts/check-sources.py`.
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

After T-1500, podvm changed one imported file of `pod-guest`:

```text
pod-guest: changed PodUtils/podvm:crates/podvm/src/machine/guest/disk/ext.rs -> crates/pod-guest/src/ext4.rs, crates/pod-guest/src/ext4/blocks.rs
```

The commit is `a00e3a4` (PodUtils/podvm@T-1994, its experiment 482): the
root of a machine guest on a read-only ext4 disk of the tree of its image.
podvm's new writer of that disk (`image.rs`, `inode.rs`, `tree.rs`,
`root.rs`) takes parts of `ext.rs`, which become public:
`Layout::fit(data, inodes)` (the fewest groups that hold the data and the
inodes, no free block to spare), `write_heads` (the superblocks and the
descriptors with the counts of each group that the caller gives; the
superblock holds their sums), `Names` with a label, `bitmap`, `put16`,
`put32`, `now`, the layout methods and the constants. `write` of the empty
disk calls `write_heads` with the counts of an empty disk.

## Premise

- Read: `git diff 9c1edb5 797efc1` of podvm for
  `PodUtils/podvm:crates/podvm/src/machine/guest/disk/ext.rs` (the one
  commit `a00e3a4`); the uses of `ext::` in `image.rs`, `inode.rs` and
  `root.rs` at `797efc1`; `crates/pod-guest/src/ext4.rs`,
  `crates/pod-guest/src/ext4/blocks.rs`.
- The bytes of an empty disk do not change: the counts of `write` are the
  counts that `descriptors` and `superblock` gave before.
- podvm's superblock still writes the low 16 bits of a group past 65535
  in `s_block_group_nr`; the fix of T-1500 stays here.
- T-1500 hands off `ext.rs` to podvm: podvm removes its copy at the tag
  that carries `ext4`. With `a00e3a4`, podvm can remove it only when
  `pod_guest::ext4` gives the parts that its writer reads.
- This host has `e2fsck` (e2fsprogs 1.47.0). Not measured: a mount of a
  disk of a fit layout by a Linux kernel (no guest here).

## Approach

1. Port `Layout::fit` (a refusal is a `Class::Usage` failure that names
   the counts), `write_heads` with a `Counts` struct (free blocks, free
   inodes, directories), `bitmap`, the layout methods and the constants
   as public API. `write_empty` calls `write_heads` with the counts of an
   empty disk. `put16`, `put32` and `now` stay in podvm (trivial helpers
   of its own code).
2. `write_heads` refuses a label that `Names` refuses, counts that are
   not one for each group, and counts that a group cannot hold.
3. Tests: the layout of `fit` holds the data and the inodes with no block
   to spare; the heads carry the counts of the caller and refuse bad
   counts; `e2fsck` of an empty file system on two fit layouts. Plants:
   `fit` with no metadata; the superblock counts of the empty layout.
4. Move the block of `SOURCES` to the head of podvm; write the new parts
   in the README (API, parity, adoption map). The writer of the disk of
   an image tree stays in podvm: T-1522.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podvm=PODVM pod-guest
cargo test -p pod-guest --all-features --lib -- ext4::
sh scripts/plant-each.sh guest-t1518-fit-counts-no-metadata guest-t1518-heads-sum-of-the-layout
```

## Done

2026-11-26. Commit: see `git log` for T-1518. The port point is podvm
`797efc1`.

- New public API of `pod_guest::ext4`: `Layout::fit(data, inodes)`,
  `write_heads(&file, &layout, &names, &counts, now)` with
  `Counts { free_blocks, free_inodes, dirs }`, `bitmap(used, valid)`, the
  methods `group_start`, `group_blocks`, `overhead`, `block_bitmap`,
  `inode_table`, and the constants `BLOCKS_PER_GROUP`, `INODE_SIZE`,
  `FIRST_INO`, `ROOT_INO`. `write_heads` refuses (`Class::Usage`) a bad
  label, counts that are not one for each group, and counts that a group
  cannot hold. `fit` refuses more than 32-bit block numbers hold, with
  both counts in the text. `write_empty` gives the same bytes as before.
- podvm's `put16`, `put32` and `now` stay in podvm; podvm's tuple of
  counts is a struct here, and `Names` keeps `hash_seed` and a `String`
  label. The README of `pod-guest` has the API, the parity row and the
  adoption rows.
- Tests: `ext4::tests::a_fit_layout_holds_the_data_and_the_inodes_and_no_more`,
  `ext4::tests::the_heads_carry_the_counts_of_the_caller`;
  `e2fsck_finds_no_fault_in_the_disk` also checks an empty file system on
  two fit layouts (no free block in one group; a short last group of two),
  run with e2fsprogs 1.47.0 of this host.
- The plants ran by hand in this worktree (apply the patch, run RUN, find EXPECT, revert): `guest-t1518-fit-counts-no-metadata` and
  `guest-t1518-heads-sum-of-the-layout`: each caught (exit 101).
- `crates/pod-guest/SOURCES`: the block of T-1500 is at `797efc1` (blob
  `ext.rs` `1e07d66`; `tests.rs` `94d61e1`, not changed).
  `check-sources.py --clone PodUtils/podvm=CLONE pod-guest`: each block 0
  changes, exit 0.
- `cargo test -p pod-guest --all-features`: the library 208 passed and 1
  ignored, the other targets 1 passed and 2 ignored, 0 failed. `cargo
  clippy -p pod-guest --all-targets --all-features -- -D warnings` passed.
- The writer of the disk of an image tree is T-1522.

# T-1520: `pod-testkit`: the contract of the source and the driver after podrunner `7e79860` (the seventh port of `source-driver.md`)

**Source:** `upstream.yml` 45838753274 (job `sources`), `scripts/check-sources.py`.
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

After T-1397, podrunner changed one imported file of `pod-testkit`:

```text
pod-testkit: changed PodUtils/podrunner:docs/contracts/source-driver.md -> crates/pod-testkit/src/githome/wire.rs
```

The commit is `7e79860` ("images: T-682 End the runner worker on a refused
assignment", PodUtils/podrunner@T-682). The contract now says: on a
refused job, "the hook ends the runner worker, so no step runs, also no
step of `if: always()`. The report of the unit names the code; the job log
on the forge does not." Before, the job ended before its first step with
an annotation that named the code.

The rule of the handoff: a step of githome's answers that podrunner writes
and that differs from `pod-fake-githome` or `pod-fake-github` is an entry
here.

## Premise

- Read: `git diff b474354 f9d93c3 -- docs/contracts/source-driver.md` of
  podrunner (one hunk, from `7e79860`); `git show 7e79860` of
  `PodUtils/podrunner:images/runner/podrunner-job-started.sh` (the hook
  kills `Runner.Worker` after its `ended:` line) and
  `PodUtils/podrunner:crates/podrunner-broker-fake/tests/runner.rs` (the
  completion of a refused job stays `failed`; the code is read from the
  line of the hook, not from the job log); `git log b474354..f9d93c3` for
  each imported file of podrunner (no other change).
- Read here: `crates/pod-testkit/SOURCES`; `grep` of the annotation of a
  foreign job and of `always()` in `crates/pod-testkit` (none).
- Not measured: a run of the real runner with the hook of the image
  against `pod-fake-github` (no runner and no guest here).

## Approach

1. Compare the new rule with the answers of the fake githome (the source
   wire) and of the fake GitHub (the broker).
2. A rule of the hook of the runner image is no port.
3. Move the block of the contract in `SOURCES` to the head of podrunner,
   with the blobs of `git ls-tree`, and say why in its comment.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podrunner=PODRUNNER --clone PodUtils/podnet=PODNET pod-testkit
cargo test -p pod-testkit --all-features
```

## Done

2026-11-26. No port. Commit: see `git log` for T-1520.

- The end of the runner worker after the `ended:` line of the hook is a
  rule of the hook of podrunner's runner image. The fake githome gets the
  same `assigned` and gives the same verdicts. The fake GitHub gets the
  same completion (`failed`) from the listener: podrunner's fake broker
  did not change in `7e79860`, and its test of a refused job still reads
  `failed`. No test of `pod-testkit` reads the annotation of a foreign
  job or a step of `if: always()`. So the answers of `pod-fake-githome`
  and `pod-fake-github` do not change, and no new entry is necessary.
- `crates/pod-testkit/SOURCES`: the block of the contract and the
  conformance suite is at podrunner `f9d93c3` (`source-driver.md`
  `9ccd3bd`; `conformance.rs` `3d8f939`, not changed), with the reason in
  its comment. `check-sources.py --clone PodUtils/podrunner=CLONE --clone
  PodUtils/podnet=CLONE pod-testkit`: each block 0 changes, exit 0.
- No code change, so no new test. `cargo test -p pod-testkit
  --all-features`: 42 passed, 2 ignored, 0 failed. `cargo clippy -p
  pod-testkit --all-targets --all-features -- -D warnings` passed.

# T-1673: `pod-core`: one bounded parser of the number of a flag, with one refusal line (PodUtils/podvm#698)

**Source:** PodUtils/podvm#698 (COORD-270 of podvm, rule 2a "Shared code first"; author of the team).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm wrote PodUtils/podvm:crates/podvm/src/number.rs (312 lines with its table) as no
crate at `v0.86.0` has a shared parser. The shape: `Rule { flag, what,
kind, lo, hi }` (inclusive bounds); `Kind::Whole` (digits),
`Kind::Bytes` (digits and an optional unit: `b`, `k`/`m`/`g`/`t` as
powers of 1024, with `i` and `b` after), `Kind::Milli` (a decimal point,
thousandths; the digits after the third are cut); `parse(rule, text) ->
Result<u64, Edge>` with `Edge::{Bad, Low, High}` (an overflow is
`High`; no sign, no space, no exponent; it never wraps, clamps or
panics); `line(rule, text, edge)` (for example `-t takes whole seconds
from 0 to 18446744073709551, not "abc"`); `check` = `parse` and `line`.
A table test for each rule: below, each edge, above, an overflow, not a
number. Candidates to use it: `parse_tcp_burst` of `pod-warp`,
`parse_flags` of `pod-netlab`, `parse_retry_after` of `pod-cloudflare`.

## Premise

- Read: the body of PodUtils/podvm#698.
- Not read: podvm's `number.rs`.

## Approach

Add `pod_core::number` with the shape above and its table test; move the
three candidates onto it where the rule fits. Answer PodUtils/podvm#698
with the tag.

## Prove

```sh
cargo test -p pod-core --all-features
```

## Done

2026-12-02. Commit `2bfa20b` (the code, the tests and `SOURCES`), the commit
of the plants, and the commit of this record.

- `pod_core::number`: `Rule` (`Rule::new`, `Rule::needs`, the fields
  `flag`, `what`, `kind`, `lo`, `hi`, `least`), `Kind` (`Whole`, `Bytes`,
  `Milli`), `Edge` (`Bad`, `Low`, `High`), `parse`, `line`, `check`,
  `value` (the number of a kind with no range) and `show`, with
  `I64_MAX`, `SECONDS_MAX` and `SIZE`; from podvm `d643129`
  `PodUtils/podvm:crates/podvm/src/number.rs` (`SOURCES`). podvm's table of rules,
  `size`, `flag`, `env` and `from_env` stay in podvm. The clause of a
  value under the range names the least value in the largest binary unit
  that holds it whole (`256 MiB`), or as bytes, so it fits each rule, not
  only a size of whole MiB.
- Tests: `number::tests` (4): the table of 9 rules (each kind, a range
  from 0 and to `u64::MAX`, a rule with a clause), with a value below,
  each edge, inside, above, past 64 bits, a product past 64 bits and 18
  texts that are not a number; the value in the unit of each rule; the
  lines of each edge. Plants `core-t1673-size-wraps` and
  `core-t1673-sign-taken` (caught).
- The candidates: `parse_tcp_burst` of `pod-warp` and `number` of
  `pod-netlab` fit a rule of `Kind::Whole`; their files are outside the
  files of this work, so T-1896 moves them. `parse_retry_after` of
  `pod-cloudflare` does not fit: it calls `pod_core::clock::retry_after`,
  which takes a count of seconds or an HTTP date and gives no refusal
  line.
- Not run here: `scripts/check-sources.py pod-core` (the mirror gave 404
  for the block of `Azathothas/podssh` before the new block); the blob of
  `number.rs` is the one of podvm `main` at `d643129`.

# T-1682: `pod-core`: `names::check_node_name` takes upper-case ASCII letters, which the relay refuses with HTTP 400 (PodUtils/podnet#800, ask 3)

**Source:** PodUtils/podnet#800 (COORD-142 of podnet, PodUtils/podnet@T-626 and PodUtils/podnet#792), ask 3.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`names::check_node_name` (used by `pod-relay`) takes upper-case ASCII
letters; the relay refuses them with HTTP 400. The ask: refuse upper-case
ASCII letters, so that the check of the client agrees with the relay.

## Premise

- Read: the body of PodUtils/podnet#800; `crates/pod-core/src/names.rs`:
  the check takes each `is_ascii_alphanumeric` character and `.`, `-`,
  `_`.
- Not read: the rule of the relay servers that podcrates speaks to.

## Approach

Refuse upper-case letters with a line that names the character; a test
of `A`. Read each caller (`pod-relay`) for a name that it makes with an
upper-case letter. Answer PodUtils/podnet#800 with the tag.

## Prove

```sh
cargo test -p pod-core --all-features
```

## Done

2026-12-02, this commit. `names::check_node_name` of `pod-core` refuses
an upper-case ASCII letter after the other checks, with a line that names
the letter: "\"A\" is not a pair name ('A' is not allowed: the relay
takes only lower-case letters)". `check_host` keeps upper-case letters, as
DNS ignores the case. The callers: `pod-relay` (the pair, its label, the
leg, the part, the offer of a code), `pod-piping` (the probe of an
upgrade), `pod-identity` (`routes=` of an allowlist) and `pod-e2e` (the
route of a proof). No caller makes a name with an upper-case letter: the
relay gives the names, and each label and route comes from the user.
podssh: the CLI checks with `podssh_ws::names::check_node_name`, a copy
of its own that keeps upper-case letters; the server of `podssh-relay`
takes the function of `pod-relay`, and its own pair names are `p-` and
lower-case hex. Tests: `names::tests::a_pair_name_takes_no_upper_case_letter`
(`A`, `UPPER`, `Upper`, `upPer`, `a9Z`), and `A9` moves to the refused
names of `relay_tests::node_names_cannot_bend_the_path`.
`cargo test` and `cargo clippy --all-targets --all-features -- -D warnings`
of `pod-core`, `pod-relay`, `pod-piping`, `pod-identity` and `pod-e2e`
pass.

# T-1696: `pod-todo`: `cargo todo archive` moves the done entries out of the area files into an archive that the checker still reads

**Source:** the owner's ruling "Record archive" (2026-12-01, `docs/decisions.md`; Q25).
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

The owner, 2026-12-01: the records keep growing with done entries. A
`todo archive` command goes into the record tooling. It moves the done
entries out of the area files into an archive that the checker still
reads, so that each id and each citation stays valid. Until the command
exists, the record stays whole. The `pod-todo` crate of podcrates owns
the implementation; a repository with its own record tool adopts or
mirrors it.

The record of podcrates holds 908 done entries of 1164, and its area
files hold about 4 MB. podnet, podssh, podvm and podrunner read their
records with `pod-todo` too (`podnet-todo`, `podssh-todo`, `podvm-todo`,
`podrunner-todo`).

## Premise

- Read: `crates/pod-todo/src/check.rs` (the reader of the area files and
  the index), `src/refs.rs` (the ids of the documents and the citations
  `FILE:N`), `src/remap.rs` (the move of the citations after an edit),
  `src/config.rs` (the keys of `TODO/todo.toml`), `src/write.rs`
  (`counts`, `set_status`).
- Measured: `wc -c TODO/*.md` gives 4014802 bytes; `grep -c` of the done
  status gives 908 done entries in nine area files.
- Not measured: the time of `cargo todo check` with and without the
  archive.

## Approach

- An opt-in key of `TODO/todo.toml`, `archive = "TODO/archive"` (a
  directory). No key: no command and no change of the checker, so a
  consumer that takes a new tag fails at nothing.
- `cargo todo archive [--dry-run] [--before TAG|DATE]`: move each entry
  with the status `done` (and a `## Done` date before the bound, when one
  is given) from its area file `AREA.md` to `archive/AREA.md` under the
  directory of the key, in id order,
  with its text unchanged. Its row stays in `TODO/INDEX.md` and links the
  archive file, so `counts`, the ids and the issue map stay the same.
- The checker reads the archive files as area files: each id resolves,
  each archived entry keeps its form rules, and `set` can open an
  archived entry again (it moves back to its area file).
- Each citation `FILE:N` or `FILE:N-M` of an area file in a document
  moves with its line: to the line of the archive file when the line moved
  there, and to its new number in the area file when the line stayed.
  Use the line map of `remap`, with one map for each pair of files.
- The archive is a document directory for the ids, not a reading at a
  time.
- README of `pod-todo` (the key, the command, the adoption for a
  consumer), `TODO/RULES.md` (the archive), and a COORD issue `(to all)`
  with the tag, so that podnet, podssh, podvm and podrunner can turn the
  key on.
- Tests on a planted tree: an archive keeps `check` green, the counts and
  the issue map the same; each kind of citation moves to the right line;
  `--dry-run` writes nothing; no key changes nothing; `set T-NNN open` on
  an archived entry moves it back.

## Prove

```sh
cargo test -p pod-todo --all-features
cargo todo check
cargo todo archive --dry-run
```

# T-1697: `pod-todo`: the title `[test machine] requested` gives the kind `request`, whose block words fit each ask to the operator (#279, item 1)

**Source:** #279 (a proposal of the fleet side; author of the team), items 1, 2 and 4.
**Category:** feature
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`Kind::of_title` (`crates/pod-todo/src/issues.rs`) gives the title
`[test machine] requested` the kind `report`. A report must name an
entry, and its state follows its entries. A request of a test machine
holds no work of its own. A session that opens one and does not map it
gets a red `issue-sync` after `GRACE_DAYS`. A row with the column `Kind`
set to `request` gives the block words of a run of a workflow, which are
wrong for a machine.

## Premise

- Read: #279; `crates/pod-todo/src/issues.rs` (`Kind`, `of_title`);
  `TODO/RULES.md`, section 4; `scripts/issue-sync.py` (`GRACE_DAYS`).
- The call C1014 (`docs/decisions.md`) takes option a of #279: one kind
  `request` for each ask to the operator, matched case-sensitively as the
  other kinds.

## Approach

1. `Kind::of_title`: a subject that starts with `[gh action] requested`
   or `[test machine] requested` gives `Kind::Request`.
2. The block words of `request` fit both asks: "a request to the
   operator"; open: "the request waits for its answer"; closed: "the
   request is done". No word names the runs of a workflow.
3. Tests: `of_title` of `[test machine] requested`, of `[test machine]
   requested: suffix`, and of `Throwaway test machines ...` (a report);
   `cargo todo check` on a row with an empty `Kind` and no entry; the
   block of such a row, open and closed.
4. `TODO/RULES.md`, section 4: the table of kinds names the title.
5. `scripts/agent/watch.py`: the line of a new issue names the kind
   `request` (`NEW issue ... [request] ...`), with a self-test.

## Prove

```sh
cargo test -p pod-todo --all-features
cargo todo check
python3 -I scripts/agent/watch.py --self-test
```

## Done

2026-12-02, commit `ce3fb4b`. `Kind::of_title` gives `Kind::Request` to
a subject that starts with `[gh action] requested` or `[test machine]
requested` (the constant `REQUESTS` of `issues.rs`; case-sensitive, a
suffix allowed). The block words of `request` (`block.rs`, the one
source; `scripts/issue-sync.py` takes the block from `pod-todo issues
--json`): "a request to the operator"; open: "the request waits for its
answer"; closed: "the request is done". The module docs of `issues.rs`,
the kind table of `TODO/RULES.md` section 4 and the docstring of
`scripts/issue-sync.py` name both titles. `scripts/agent/watch.py` adds
`[request]` after the state on the line of an issue with such a title (not
on a pull request). Tests: `of_title` of `[test machine] requested`, of
`[test machine] requested: podnet kernel tests`, of `Throwaway test
machines for the sessions` (report) and of `[Test Machine] requested`
(report); the rules pass on the rows `| #7 |  | [test machine] requested:
... | open | |` and `| #8 |  | [test machine] requested | closed | |`; the
block of a request, open and closed, has the new words and no word of a
run. `cargo test -p pod-todo --all-features` passes (147 tests), clippy
of pod-todo with `-D warnings` and `cargo fmt --all --check` pass;
`watch.py --self-test`, `runs.py --self-test` and `issue-sync.py
--self-test` pass. A trial on a scratch copy of the record with the rows
#280 (open) and #281 (closed) of that form: `pod-todo check` finds no
problem of the map, and `pod-todo issues --block 280` and `281` give the
new words. `cargo todo issues --block 274` gives "closed: the request is
done". The Prove line of the self-test of `watch.py` is
`watch.py --self-test`: `python3 -I watch_test.py` does not find the
module `watch` (`-I` puts no script directory on the path).

# T-1698: the setup of a test machine: `scripts/test-machine.sh` with podssh, and the item of `docs/session-protocol.md` (#279, item 3)

**Source:** #279, item 3; the owner, 2026-12-02 (the setup script also installs what the test machines need: podssh and the rest).
**Category:** feature
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A session of PodUtils can ask the operator's fleet for a throwaway test
machine (`[test machine] requested`, PodUtils/podvm#716). The reply names
the lane of eph-ssh: OpenSSH with a WebSocket ProxyCommand to
`wss://eph.ajam.dev/ws/NAME`. The gateway runs podssh's gateway mode
(PodUtils/podssh#374). A cloud session has HTTPS alone, through a proxy.
It often has no `ssh` and no `ssh-keygen`. The helper of the fleet is a
Python script that each session downloads with no pin. No document of
podcrates tells a session how to ask, connect, map and close.

## Premise

- Measured on a cloud session: no `ssh`; `apt-get install
  openssh-client` works; `podssh pipe - wss://eph.ajam.dev/ws/NAME` of
  podssh `v1.1.0-beta.3` passes the HTTPS proxy and gets the answer of
  the gateway (404 for a machine that does not exist).
- `podssh ssh` refuses a ProxyCommand: OpenSSH is the client, podssh the
  lane.

## Approach

1. `scripts/test-machine.sh`: `setup` (podssh pinned by SHA-256, OpenSSH
   by apt-get when it is missing, a key, the host key of the gateway, a
   block `Host *.eph.ajam.dev` in `~/.ssh/config`), `request` (the title
   and the block of the issue, with the public key; `--open REPO` files
   it), `wait` (the first reply of the team), `ssh NAME [COMMAND]`.
2. `scripts/cloud-setup.sh --test-machine` runs `test-machine.sh setup`.
3. `docs/session-protocol.md`: the item beside `[gh action] requested`.

## Prove

```sh
sh scripts/test-machine.sh --self-test
shellcheck scripts/test-machine.sh
```

## Done

2026-12-02, commits c91fc7a and 5d19db1. `scripts/test-machine.sh` (`setup`, `request`, `wait`, `ssh`, `--self-test`: 19 checks pass; shellcheck clean), `scripts/cloud-setup.sh --test-machine`, and item 7 of `docs/session-protocol.md`. The blind trial of T-1699 found one defect (the form `*.DOMAIN,DOMAIN` of the gateway's `known_hosts`); `known_ok` takes it, with self-tests. Test: `sh scripts/test-machine.sh --self-test`.

# T-1699: a blind trial of the test-machine request: a worker with the documents alone asks for a machine and builds on it (#279)

**Source:** #279; the owner, 2026-12-02 (a blind test agent uses the setup, asks for a machine and does real work on it).
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The item of `docs/session-protocol.md` and `scripts/test-machine.sh`
(T-1698) are not proved until a session with no other context follows
them to a working machine.

## Premise

- Read: #279; PodUtils/podvm#716 (four simulated agents got machines
  through a requester's guide of the fleet).
- Not measured: a request from a session of podcrates with the script.

## Approach

1. A housekeeper with the protocol item and the script alone opens a
   `[test machine] requested` issue in podcrates, waits for the reply,
   connects, and runs the tests of T-1652 and T-1653 on the machine.
2. Each gap of the documents or the script is fixed in place or written
   as an entry.
3. The issue is mapped (`TODO/issues.md`, `TODO/github.txt`) and closed
   when the work is done.

## Prove

```sh
sh scripts/test-machine.sh ssh eph-NAME 'uname -a'
```

The report of the worker gives the issue, the time to the reply, the
commands and their output on the machine.

## Done

2026-12-02. A blind worker with item 7 and the script alone filed #280 (m VM): 346 s to `Ready:`, the first login with the key of `pubkey` and no approval. Its gaps went into T-1698 (the `known_hosts` form, the URL, the needs, the fields and the exit codes of `wait`) and into the asks on #279 (comment 7342321520). On the machine, the tests of `pod-enter` as uid 1000 gave the failures of the runner, which led to the causes of T-1652 and T-1653. Test: `sh scripts/test-machine.sh ssh eph-NAME 'uname -a'` (run on `eph-12021004-09a1`).

# T-1734: a second blind trial of the test machines: large transfers, cut lanes, expiry and the other failures of unattended work

**Source:** the owner, 2026-12-02 (after the fleet side lands the asks of #279: a blind agent tests the machine beyond the first trial, with large files and the failures that can come when no one is there).
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The first trial (T-1699, #280) proved one request, one login and one
build. It did not prove the cases that stop an unattended session: a
large transfer through the WebSocket lane, a cut lane during a long job,
a new key after a restart of the session's container, the end of the
TTL, a gateway that does not answer, and the new fields of spec 2
(#279, comment 7342321520).

## Premise

- Read: #279 and its comment of the asks; #280 (346 s to `Ready:`).
- Not measured: the rate of the lane; the idle limit; the behaviour of
  each command (`/release`, `/restart`, `/retry`, `/extend`, `/key`).

## Approach

1. When the fleet side answers `Landed:` on #279, a blind worker with
   item 7 of `docs/session-protocol.md` and `scripts/test-machine.sh`
   alone asks for a machine with each new field that landed.
2. It measures 100 MB and 1 GB both ways (`scp`, `sftp`, `rsync -e ssh`,
   `ssh cat`), a lane cut during a job in `tmux`, an idle lane, a second
   key, `/extend`, `/release`, and the expiry with its `Destroyed:` line.
3. Each failure of podcrates is fixed in place or written as an entry;
   each need of the fleet goes to #279.

## Prove

```sh
sh scripts/test-machine.sh --self-test
```

The report of the worker gives each case with its numbers and its result.

## Done

2026-12-02. A blind worker with item 7, the scripts and the answer of the
fleet (#279, comment 7343425884) alone opened #282 (xl container,
`setup: full`, `user: user`, `repo`), #283 (s VM, `kvm: required`), #284
(`arch=aarch64`) and #285 (a third machine). Results:

- The gate of `v0.87.0` as uid 1000 on #282: `cargo test --workspace
  --all-features --no-fail-fast`, 6787 passed, 0 failed, 79 ignored, in
  16m50s (rustc 1.99.1 of `rust-toolchain.toml`).
- `Ready:` in 5m20s (#282) and 5m43s (#283); no `Queued:`. `ignored:
  color` named; `ignored: disk` for 60G on xl.
- Transfers through the lane, each checked by SHA-256: 100 MB at 3.6 to
  3.85 MB/s; 1 GB at 3.5 to 4.2 MB/s up and down with `cat`, `scp`,
  `sftp` and `rsync`. A kill of podssh during a 1 GB rsync: the second
  rsync took up at 259 MB (`--partial`). An idle session of 300 s and 8
  parallel sessions passed.
- `/key` for a new key, `/status`, `/extend 1h`, `/reboot`, `/restart`,
  `/reset` (marker gone, new address, the key works), `Expiring:` then
  `Destroyed: ..., expired.`; the refusals `arch` and `limit` (2 machines
  for each repository).
- `setup` twice (0.27 s, no download), a corrupt podssh replaced, a wrong
  pin and a wrong gateway refused with one line.
- Gaps, in T-1738: `send key "$(cat KEY.pub)"` is refused; the harness
  rewrites `/release` (`·/·r·elease`), so the release is a close of the
  issue; `send` to a destroyed machine waits 600 s; `ssh` reads the passwd
  home, not `$HOME`; `setup` does not install `rsync`; `wait` does not show
  `Expiring:`; a missing value of a flag gives a raw error of sh. The needs
  of the fleet went to #279.

Test: `sh scripts/test-machine.sh --self-test`.

# T-1735: `scripts/test-machine.sh`: the fields of spec 2 and the reply block of #279

**Source:** #279 (comment 7342321520, the asks of the PodUtils sessions; spec 2).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`request` writes the fields of spec 1 alone, and `wait` reads the first
line of the reply alone. Spec 2 adds fields (`kvm`, `setup`, `arch`,
`os`, `profile`, `user`, `disk`, `egress`, `repo`, `count`, repeated
`pubkey`), a block of `key: value` lines in the reply, and the first
lines `Queued:`, `Expiring:`, `Done:` and `Refused:`.

## Premise

- Read: #279 and the comment of the asks.
- Not read: the answer of the fleet side (the fields that land).

## Approach

1. `request`: a flag for each field that landed, and `spec: 2`; one
   `pubkey` line for each key of `--key FILE` (repeatable).
2. `wait`: print the reply block; name each `ignored` field on stderr;
   show `Queued:` lines and go on waiting.
3. A `status` and an `extend` command that post `/status` and `/extend`.
4. Self-tests of each new body and each new reply.

## Prove

```sh
sh scripts/test-machine.sh --self-test
```

## Done

2026-12-02. `scripts/test-machine.sh` writes spec 2 (`--size` with xl, `--kvm`, `--setup`, `--user`, `--disk`, `--repo`, `--key` repeatable, `--field` for a field it does not know); `wait` prints the reply block, names the `ignored:` fields and shows `Queued:` lines; `send` posts a command and waits for `Done:` or `Refused:`; `ssh --user`; `setup` checks the host key of the gateway against its fingerprint of #279. The self-test moved to `scripts/test-machine-test.sh` (the script stays under 500 lines) and runs in `scripts/agent/check.sh`: 27 checks pass. Item 7 of `docs/session-protocol.md` gives the fields, the replies, the commands, the limits and the lane. Test: `sh scripts/test-machine.sh --self-test`.

# T-1738: `scripts/test-machine.sh` and item 7 ready for the sibling projects: the gaps of the second blind trial

**Source:** T-1734 (the second blind trial, #282 to #285); the owner, 2026-12-02 (make the test machines adoptable by the sibling projects, then a COORD issue `(to all)`).
**Category:** feature
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The second blind trial found gaps that stop an unattended session:
`send key "$(cat KEY.pub)"` is refused (it counts one argument); the
harness rewrites the comment `/release` (`·/·r·elease`), so `send release`
waits for an answer that does not come; `send` to a destroyed machine
waits 600 s; `ssh` reads the passwd home and not `$HOME`, so a second
`HOME` uses the old key; `setup` does not install `rsync`; `wait` does
not show `Expiring:`; a flag with no value gives a raw error of sh and
exit 2, the code of a timeout. A sibling project needs the script and its
test at a pinned commit, with the SHA-256 of each, and one page that
tells it how to ask.

## Premise

- Read: the report of T-1734; item 7 of `docs/session-protocol.md`.
- The fleet answers per repository (`Not accepted: limit: 2 machines of
  PodUtils/podcrates ...`), not per login.

## Approach

1. Fix each gap with a self-test; the release is a close of the issue,
   and `send release` says so.
2. `ssh -F "$HOME/.ssh/config"`; `setup` installs `rsync` beside OpenSSH.
3. `wait` shows `Expiring:` on stderr and stops at `Destroyed:`; `send`
   stops at a `Destroyed:` after its command.
4. Item 7: the limit for each repository, the release by a close, the
   form of `send key`, and the pin of the two files at a commit with their
   SHA-256 for a sibling project.

## Prove

```sh
sh scripts/test-machine.sh --self-test
shellcheck -x -P scripts scripts/test-machine.sh scripts/test-machine-test.sh
python3 -I scripts/check-size.py
```

## Done

2026-12-02. Commits `e3b7f0b` (the script and its self-test) and
`c6facf8` (item 7). Results:

- `send key` takes the line as one argument (`"$(cat KEY.pub)"`) or as
  its words, and refuses a line that does not start with `ssh-`,
  `ecdsa-` or `sk-`, or that holds two lines.
- `release OWNER/REPO#N` closes the issue (`state=closed`,
  `state_reason=completed`) and waits for the `Destroyed:` line after the
  close (exit 0); a machine that is gone already gives its line at once.
  `send release` refuses with exit 64 and names `release`.
- `send` stops at a `Destroyed:` line after its command (exit 1).
- `ssh` runs `ssh -F "$HOME/.ssh/config"`; the block of the config gives
  `UserKnownHostsFile` of `$HOME` (OpenSSH reads the known_hosts of the
  passwd home too); `setup` refuses a `HOME` that is not absolute.
- `setup` installs `rsync` beside the OpenSSH client (apt-get or apk); a
  host with no way to install it gets one note, not a fault.
- `wait` shows `Expiring:` on stderr and keeps its exit codes; a flag with
  no value, a bad `--timeout` and a missing `OWNER/REPO#N` give one line
  and exit 64 in each command. `replies` exits 3 on an answer that is
  not JSON.
- `scripts/test-machine.sh` has 491 lines.
- Item 7 gives the adoption of the two files at a pinned commit with
  `sha256sum -c`, the kind `request` (pod-todo `v0.87.0` or later), the
  limit for each repository, the release by a close, `send key`,
  `Expiring:`, the lane rate (about 4 MB/s each way), `rsync --partial`,
  and `TMPDIR` on the disk.

Test: `sh scripts/test-machine.sh --self-test` (57 checks pass in dash and
bash, with stubs of gh, ssh, apt-get, apk and sleep; a mutation of
`-F`, of the stop at `Destroyed:`, of `Expiring:` and of the close fails
4 checks); `shellcheck -x -P scripts scripts/test-machine.sh
scripts/test-machine-test.sh`: no finding; `python3 -I
scripts/check-size.py`: 0 faults; `python3 -I scripts/check-history.py`:
no narrative history. Not verified: a live request, close or command (no
machine in this work).

# T-1760: `scripts/test-machine.sh`: the replies after the first 100 comments of an issue are not read

**Source:** T-1738 (a review of `comments` in `scripts/test-machine.sh`).
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`comments` reads one page of 100 comments (`per_page=100`) and no more.
On an issue with more than 100 comments, `wait`, `send` and `release`
do not see a reply after the first 100, and wait to their limit.

## Premise

- Read: `comments` and `replies` in `scripts/test-machine.sh`.
- Not measured: the number of comments on a request issue that runs for
  2 days with `/extend` and `/status`.

## Approach

1. Read each page (`page=N` until a page has fewer than 100 comments),
   through the mirror first and `gh api --paginate` second.
2. A self-test with a stub that gives 2 pages and a reply on the second.

## Prove

```sh
sh scripts/test-machine.sh --self-test
```

## Done

2026-12-02, commit `1e6cc23`. `comments` of `scripts/test-machine.sh` reads
page 1, 2 and on (`per_page=100&page=N`, the mirror first and `gh api`
second) until a page is not a list of 100, at most 50 pages. It prints the
pages as JSON lists one after the other, and nothing when the read of a
page fails, so that `poll` tries again. `replies` reads the lists one
after the other; no answer or an object is exit 3, as no JSON. The script
has 499 lines: `poll` and `on_wait` put three short cases on one line
each. `scripts/test-machine-test.sh` has 5 new checks with stubs of curl
and gh: the reply on page 2, the pages through gh when the mirror fails,
a failed read of page 2, no answer and an object. The first two fail on
the script of `main` before this commit.

```sh
sh scripts/test-machine.sh --self-test
shellcheck -x -P scripts scripts/test-machine.sh scripts/test-machine-test.sh
```

# T-1850: No check runs the self-test of `scripts/issue-sync.py` on a clean tree

**Source:** T-1159 (the work on `scripts/issue-sync.py`).
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`scripts/issue-sync.py --self-test` runs only in the plants of `agent`
(`plants.yml`), each on a tree with a planted defect. `ci.yml` and
`scripts/agent/check.sh` do not run it. A change that breaks a check of the
self-test on a clean tree passes CI, and each plant of the sync is then
"caught" by a failure that has no relation to it, when its EXPECT line
matches.

## Premise

- Read: `.github/workflows/ci.yml` (the self-tests of `scripts/`),
  `scripts/agent/check.sh` (the lint steps), `scripts/plants/issue-sync-*.plant`.
- Not read: the other scripts of `scripts/` that have a self-test and are
  in no check.

## Approach

1. Add `python3 -I scripts/issue-sync.py --self-test` to the job of the
   self-tests of `ci.yml` and to the paths step of `scripts/agent/check.sh`.
2. List each `--self-test` of `scripts/` that no check runs, and add each.

## Prove

```sh
grep -n "issue-sync.py --self-test" .github/workflows/ci.yml scripts/agent/check.sh
sh scripts/agent/check.sh
```

## Done

2026-12-02, commit 5008540. `python3 -I scripts/issue-sync.py --self-test` runs in the `paths` group of `scripts/agent/check.sh` and in the step "The sync of the issues" of the lint job of `ci.yml`. The scan of the other `--self-test` of `scripts/` found each one in a check already.

# T-1896: `pod-warp` and `pod-netlab`: the number of a flag through `pod_core::number`, not a parser of their own

**Source:** finding of T-1673 (PodUtils/podvm#698)
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_core::number` (T-1673) is the one bounded parser of the number of a
flag. Two crates keep a parser of their own: `parse_tcp_burst` of
`pod-warp` (`crates/pod-warp/src/net/settings.rs`) reads the burst with
`str::parse::<usize>`, which takes a sign (`+8`), and `number` of
`pod-netlab` (`crates/pod-netlab/src/knobs/flags.rs`) checks the digits
and the overflow by hand. T-1673 did not change them: their files were
outside the files of its work.

## Premise

- Read: `parse_tcp_burst` and its test `the_tcp_burst_variable_is_checked`;
  `number`, `negative` and `percent` of `pod-netlab`.
- Not read: the callers of `parse_tcp_burst` in podnet, and the tests of
  podnet that read its line.

## Approach

1. `pod-warp`: a `number::Rule` of `Kind::Whole` from 1 to
   `TCP_BURST_MAX` for the burst; `none` and the trim stay. The line
   becomes the line of `number::check` (a change of an error text).
2. `pod-netlab`: `number` takes `pod_core::number::value(Kind::Whole,
   value)` for the digits and the overflow, and keeps the lines of
   `Ranged` with the unit of each knob; `percent` stays (two decimals,
   not thousandths).

## Prove

```sh
cargo test -p pod-warp --all-features --lib net::settings
cargo test -p pod-netlab --all-features
```

## Done

2026-12-02. Commits `579a24d` (the code and the tests), `c23e4f9` (the plant)
and the commit of this record.

- `pod-warp`: `parse_tcp_burst` reads the burst through the rule
  `TCP_BURST` (`Kind::Whole`, 1 to `TCP_BURST_MAX`) of
  `pod_core::number::check`; `none` and the trim stay. `+8` is refused.
  The line is `the TCP burst takes none or a number of segments from 1 to
  430, not "+8"` (a change of an error text).
- `pod-netlab`: `number` takes `pod_core::number::value(Kind::Whole, ..)`
  for the digits and the overflow, and keeps the lines of `Ranged` with
  the unit of the knob; `negative` and `percent` stay. No change of a line.
- Tests: `cargo test -p pod-warp --all-features --lib net::settings` (5
  pass; `+8`, a value past 64 bits and the two lines added);
  `cargo test -p pod-netlab --all-features` passes (a sign added to the
  test of the lines). Plant `warp-t1896-burst-takes-a-sign`: caught.

# T-1940: the test machines follow https://eph.ajam.dev/llms.txt

**Source:** the owner, 2026-12-03 (the documents, the scripts and the COORD issue of podcrates on the test machines are likely out of date; https://eph.ajam.dev/llms.txt is the latest source of the fleet's side).
**Category:** chore
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`scripts/test-machine.sh`, its self-test, item 7 of
`docs/session-protocol.md`, the section "Test machines" of
`docs/HANDOFF.md` and COORD-161 (#287) state facts of the fleet from
#279 and from the trials of T-1699 and T-1734. The fleet publishes its
own facts at https://eph.ajam.dev/llms.txt and in the pages that it
links. A fact of podcrates that differs from the fleet gives a request
that the fleet refuses, or a reply that the script does not read.

## Premise

- Read: https://eph.ajam.dev/llms.txt, `llms-full.txt`, `status`,
  `setup.sh`, `known_hosts` and `SHA256SUMS`.
- Not measured: a request with the new fields; this entry asks for no
  machine.

## Approach

1. Compare each field, default, size, limit, reply line, block key,
   command, the lane, the gateway key and the setup levels of the source
   with the script and the documents.
2. Make the script and its self-test match, with a self-test for each
   change; keep each behaviour that the source does not change.
3. Make item 7, the section "Test machines" and the other lines that
   state facts of the fleet match, and name the source.
4. Write the new body of COORD-161 for the lead.

## Prove

```sh
sh scripts/test-machine.sh --self-test
shellcheck -x scripts/test-machine.sh scripts/test-machine-test.sh
```

## Done

2026-12-03, commits `bb7d53a` (the script) and the commit of this Done
section (the documents). The source: https://eph.ajam.dev/llms.txt,
`llms-full.txt`, `status`, `setup.sh`, `known_hosts` and `SHA256SUMS`,
read on 2026-12-03; `sha256sum -c` of `SHA256SUMS` passes for `setup.sh`,
`ssh.py` and `known_hosts`, and `ssh-keygen -lf known_hosts` gives the
pin `SHA256:YkTj5waCvest8fUX2b+WWBwEc8NlQz3hoDbMNfpmIgQ`. Equal to the
source, no change: the fields of spec 2 and their defaults, the presets
s, m, l and xl, the commands, the limits (2 for each repository, 6 in the
fleet, 2d, 80G), the lane `wss://eph.ajam.dev/ws/NAME`, the form of
`known_hosts`, the gateway key, the release by a close. Different, and
changed:

- `size` takes an exact spec (`6v12g40d`, `2v1536m20d`, `4v8g1k50d`,
  `large-4v8g50d`); `docker` takes `auto` (the default). `request` checks
  each value against the form of the source (exit 64), also `ttl`,
  `disk` and `repo`, and refuses a value with a new line (it would add a
  field). `send extend` checks its duration.
- The replies `Not made:` (the create failed) and `Stopped:` (stopped
  with its host): `wait` read neither and polled to its limit; now each is
  exit 1. `release` waits for the `Destroyed:` line of a `Stopped:`
  machine and does not wait after `Not made:`.
- The block keys `size-asked`, `setup: ... (failed: ...)` and
  `gateway-key`: `wait` writes a note on stderr for each, and for a
  `gateway-key` that is not the pin.
- The setup levels: the fleet landed the owner's ruling "Test-machine
  setup levels" (vanilla bare and the default, basic with the build tools,
  Docker and Rust, full with the cross toolchain, zig 0.16.0 and
  cargo-zigbuild 0.23.4). `request` with no `--setup` writes a note.
  Item 7 and `docs/HANDOFF.md` give the lists of the source.
- Item 7 of `docs/session-protocol.md`: the source, the exact sizes, the
  VM classes, `docker`, the reply lines and keys, the commands (`reset`
  and its new address, `restart` after 3 minutes, `retry` after `Not
  made:`), `fits_now`, the lane frames, the direct lane on TCP 22, `apt-get
  update`, `df /`. `docs/HANDOFF.md`, "Test machines": the source and the
  landed levels. T-1916: its premise reads the source.
- The new body of COORD-161 (#287) is a draft for the lead, with
  `COMMIT`, `SHA256_SCRIPT` and `SHA256_TEST` for the pin.

The source differs from the trials; the source holds: T-1734 got an `s`
VM (#283), and the source refuses a VM of `s` now; T-1734 got `ignored:
disk` for 60G on xl, and the source applies a disk that the size gives;
item 7 said that `/tmp` of a container is a tmpfs (7.9 GB on xl), and the
source gives `tmp: disk`.

Not verified: no machine was asked for and no live ssh ran; the forms of
`size-asked:` and of the `Not made:` and `Stopped:` lines come from the
source alone. Test: `sh scripts/test-machine.sh --self-test` passes (100
checks, in dash and `bash --posix`; 21 fail with the script of `main`);
`shellcheck -x` of both files is clean from the root and from
`scripts/`; the script has 500 lines. SHA-256: `test-machine.sh`
`166e7821be86cde8e091d110527a4710eb09fea415e7c7e34a8229333ae2d607`,
`test-machine-test.sh`
`58a4f14f465abc7e8f18b9db39107549a4c50d90ea01dc29a8a82702c557e8e2`.

# T-1941: no check runs shellcheck on `scripts/test-machine.sh` and its self-test

**Source:** T-1940 (a finding).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`scripts/agent/check.sh` and `scripts/install/test.sh` run `shellcheck
-x --shell=sh` on the installer and the start scripts, not on
`scripts/test-machine.sh` and `scripts/test-machine-test.sh`. The sibling
projects pin the two files by SHA-256; a fault of shellcheck in them
reaches each sibling, and only a run by hand finds it.

## Premise

- Read: `scripts/agent/check.sh` (the shellcheck step); `.github/workflows/ci.yml`
  (the job `install` installs shellcheck); T-1940 (both files are clean).

## Approach

Add the two files to the shellcheck step of `scripts/agent/check.sh` and
of `scripts/install/test.sh` (the lint of CI).

## Prove

```sh
sh scripts/agent/check.sh notest
```

## Done

2026-12-03. `scripts/agent/check.sh` runs shellcheck on
`scripts/test-machine.sh` and `scripts/test-machine-test.sh` beside the
installer (`-x --shell=sh`; both pass). The install test of the labs
(`scripts/install/test.sh`) holds no test-machine file, so no line goes
there. Test: `scripts/agent/check.sh` (step `shellcheck`).

# T-1965: `pod-core`: `http1::Exact` takes a head of its limit and 1 byte (PodUtils/podnet#826)

**Source:** PodUtils/podnet#826 (COORD-158 of podnet, podnet@T-691; author COLLABORATOR).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Exact::new(max)` says "a head of at most `max` bytes", but `Exact::push` checks the end of the head (CRLF CRLF) before the length. A head whose empty line ends at byte `max + 1` is taken; the first refused length is `max + 2`. `read_head_exact` (sync) and `pod_proxy::http::read_head_exact` (async) have the same bound.

## Premise

- Read: the ask (podnet's test reads heads with `Exact` and `MAX_HEAD`: 16385 bytes taken, 16386 refused).
- Not read: the code of `Exact::push` on `main`.

## Approach

1. Check the length first: refuse a byte that makes the head longer than `max`, also when it ends the head.
2. A table test of heads of `max - 1`, `max` and `max + 1` bytes for `Exact` and both `read_head_exact`.
3. A plant that checks the end first.

## Prove

```sh
cargo test -p pod-core --all-features http1
cargo test -p pod-proxy --all-features http
```

## Done

2026-12-03, commit `7d664fe7`. `Exact::push` checks the length first: a byte that makes the head longer than `max` is refused, also when it ends the head. A head of `max` bytes, its empty line with them, is taken. `read_head_exact` (sync) and `pod_proxy::http::read_head_exact` (async) use `Exact::push`, so they have the same bound. The README of `pod-core` gives the bound. Test: `http1::tests::a_head_of_its_limit_is_taken_and_one_byte_more_is_not` (heads of `max - 1`, `max` and `max + 1` bytes for `Exact` and `read_head_exact`). Plant: the test fails on the old order (end first), as the ask says: `Exact`, 65 bytes, taken. podnet changes the row of its test: 16384 bytes are taken, 16385 bytes are refused.

# T-1972: `pod-core`: one refusal of a proxy is named two times in `Failure::chain` (PodUtils/podnet#865)

**Source:** PodUtils/podnet#865 (COORD-164 of podnet, podnet@T-702; author COLLABORATOR).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A dialer that gives a `Failure` in its own words, with `DialError::ProxyRefused` of `pod-proxy` as the cause, gives the refusal two times in `Failure::chain`: `chain_of` leaves out a cause only when the text holds it already, and the two forms differ. `pod-ws` `way::dial_error` reads only the direct source; `pod-cloudflare` `tunnel/verify.rs` builds its event with `err.chain()` and has the same doubled text.

## Premise

- Read: the ask.
- Not read: `failure::chain_of`, `way::dial_error`, `tunnel/verify.rs`.

## Approach

1. Let a `Failure` mark its cause as said, so that `chain_of` leaves it out; or let `dial_error` find a `DialError` deeper in the chain. Choose by the code.
2. A test of the chain of a proxy refusal through a dialer's own words; a plant.

## Prove

```sh
cargo test -p pod-core --all-features failure
cargo test -p pod-ws --all-features
```

## Done

2026-12-03, commit `65156019`. `Failure::said(stage, class, text, cause)` is a failure whose text says its cause in its own words. `chain_of` (and `Failure::chain`) does not name the direct cause of such a failure; the causes of that cause are named as usual. The typed cause stays as the direct source, so `pod-ws` `way::dial_error` and `pod-cloudflare` `fail::find` find the `DialError`. The call is C1095. A dialer of podnet gives its refusal with `Failure::said`, and podnet can drop the stopgap of `exit::tidy`. `joined` (the line of anyhow's `{:#}`) has no check, as before. Test: `failure::tests::a_cause_said_in_other_words_is_named_once`. Plant: with the mark not read in `chain_of`, the test fails with the doubled text of the ask.

# T-2041: `pod-core`: the deny list of addresses and names with no broker, with a mode that denies each IPv4-mapped and NAT64 net (PodUtils/podnet#816, ask 1)

**Source:** PodUtils/podnet#816 (COORD-148 of podnet, ask 1, podnet@T-634; author COLLABORATOR).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podnet route` applies default blocks to each guest wire (PodUtils/podnet#805). Its list is `pod_broker::DenyList::fixed`, so podnet links `pod-broker` for one list. The ask: move `pod_broker::deny` (`DenyList`, `Net`, `NameRule`) to a crate with no broker (for example `pod-core`), with a mode that denies each IPv4-mapped address (`::ffff:0:0/96`) and each NAT64 net (`64:ff9b::/96`, `64:ff9b:1::/48`). podnet adds these nets itself now.

## Premise

- Read: the ask; crates/pod-broker/src/deny.rs at `ffb4243d` (303 lines; line 146 says "pub fn fixed() -> DenyList {"; the module is `crates/pod-core/src/deny/` now). The module uses `pod_core` and `crate::target::{Host, parse_host}` alone. `check_ip` checks the IPv4 address inside a mapped, compatible, NAT64 or 6to4 address against the IPv4 nets, but no mode denies these IPv6 nets whole.
- `pod-proxy` cannot take a type of `pod-broker`: `pod-broker` depends on `pod-proxy` (`crates/pod-broker/Cargo.toml`). T-2042 needs the list in a lower crate.

## Approach

1. Move `deny.rs` and the part of `target.rs` that it needs (`Host`, `parse_host`) to `pod_core::deny`. `pod-broker` re-exports them, and its callers do not change.
2. Add `DenyList::embedded_v4()` (or a flag of `fixed`): the nets `::ffff:0:0/96`, `64:ff9b::/96` and `64:ff9b:1::/48` under the rules `fixed:mapped` and `fixed:nat64`.
3. Move the tests with the module; a table test of the new mode. A plant that drops the NAT64 net.

## Prove

```sh
cargo test -p pod-core --all-features deny
cargo test -p pod-broker --all-features
```

## Done

2026-12-03, commits `55bde451`, `5b75a278` and `8ec580cb`. `pod_core::deny` (`crates/pod-core/src/deny/`) holds `DenyList`, `Net`, `NameRule`, `check_port`, `plain`, the fixed tables and the strict read of a host (`Host`, `parse_host`, `Bad`); it adds no dependency to `pod-core` and builds with no default feature. `pod-broker` re-exports the module as `pod_broker::deny` and the host as `pod_broker::target::{Host, parse_host, Bad}`: its callers do not change. The mode: `DenyList::embedded_v4()` denies `::ffff:0:0/96` (`fixed:mapped`), `64:ff9b::/96` and `64:ff9b:1::/48` (`fixed:nat64`) whole; after `fixed()` (`extend`), a fixed net inside one of them keeps its own rule. `check_ip` checks an address as it is too, so that a net of IPv4-mapped addresses holds one. T-2042: `pod-proxy` has no copy of the list; it implements `Screen` for `DenyList`, so `Dialer::with_screen(Arc::new(list))` takes the list (call C1180). The copy of `Net` in `pod-warp` is T-2220; the deny file reader joins T-2160. Tests: `crates/pod-core/tests/deny.rs` (the tests moved from `pod-broker`, and the table test `the_nets_that_carry_an_ipv4_address_are_denied_whole`), `deny::tests` (3), `screen::tests::screen_the_deny_list_of_pod_core_is_a_check`. `cargo test -p pod-core -p pod-broker -p pod-proxy --all-features`: 557 passed, 0 failed. The plant `core-deny-nat64-dropped` (the mode with no `64:ff9b::/96`) fails the table test at `64:ff9b::808:808`.

# T-2220: `pod-warp`: the net of a `cidr` rule is `pod_core::deny::Net`, not a copy of it

**Source:** T-2041 (a finding of its move: `codegraph.py similar` gives the two nets as twins).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`pod_warp::rules::matcher::Net` reads `ADDR/PREFIX` and tells whether a net holds an address, as `pod_core::deny::Net` does. The two copies differ: the copy of `pod-warp` takes an address in brackets, keeps the bits after the prefix, holds an IPv4-mapped address as its IPv4 address, and has public fields and `Display`. A fix of one copy does not go to the other. `pod-warp` could not take the net of `pod-broker`; T-2041 moves it to `pod-core`.

## Premise

- Read: `crates/pod-warp/src/rules/matcher.rs:133` says "pub struct Net {" (with `in_cidr` and `load_nets` in the same file); `crates/pod-core/src/deny/net.rs:10` says "pub struct Net {".
- Not measured: the users of `pod_warp::rules::Net` in podnet (`warp proxy --rules`).

## Approach

1. Give `pod_core::deny::Net` the reads `addr()` and `prefix()` and `Display` (`ADDR/PREFIX`).
2. `pod-warp` reads a `cidr` rule with it: the brackets are taken away before, and the error becomes a `Failure` of the stage `Warp`. `RuleMatch::matches` keeps its read of an IPv4-mapped address (`to_canonical`). `pod_warp::rules::Net` becomes a re-export; `in_cidr` uses the net or goes.
3. The tests of the rules of `pod-warp` pass with no change.

## Prove

```sh
cargo test -p pod-warp --all-features rules
```

# T-2160: the readers of a secret or a config file that a user names outside `pod-core` wait on a FIFO or check the path before the open

**Source:** T-2058 (a finding of its sweep).
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

T-2058 makes each reader of `pod_core::files` open with no wait and check the open file. Other crates read a file that a user names with a plain open: `pod-relay` `grant::read_file` checks `std::fs::metadata(path)` and then opens the path again with `read_to_string`, so a FIFO that comes in between the two hangs the read; `pod-cloudflare` reads its credentials file and its config file (`config.rs`, `config/file.rs`) and `pod-oci` reads its credentials files (`credentials.rs`) with `std::fs::read_to_string`, and a FIFO at such a path hangs the run.

## Premise

- Read, before the first batch: `grant::read_file` of `pod-relay` called `std::fs::metadata(path)` (a check of the path, then a second open); `parse_credentials_file` of `pod-cloudflare` and `read_auth_file` of `pod-oci` called `std::fs::read_to_string(path)`.
- Read: `crates/pod-core/src/deny/mod.rs:151` (`DenyList::read`, the deny file of a host, moved from `pod-broker` by T-2041) says "let size = std::fs::metadata(path)" and then opens the path again with `read_to_string`: the same check of the path and second open as `grant::read_file`.
- Not measured: the hang of each (a test with `mkfifo` gives it).

## Approach

1. A secret file (the credentials of `pod-cloudflare` and of `pod-oci`) takes `pod_core::files::read_secret`, or `read_own_bytes` when others may read it.
2. A public file that a user names (a grant, a config, the deny file of `DenyList::read`) takes one public reader of `pod-core` that opens with no wait, checks the open file and reads up to a bound; search for it first (`codegraph.py similar`).
3. Tests: a FIFO with no writer at each path is refused under a time limit.

The first batch (2026-12-04, commits `38abdb12` and `acdb28ef`): `pod_core::files::read_public` and `read_public_text` (one open with no wait, a regular file under a bound, a link followed, the `io::ErrorKind` of the system kept; `FileTooLarge` is of the class `Usage`), and `pod_testkit::fifo` (`make`, `within`). These take them, each with a FIFO test and a plant: `pod_core::deny::DenyList::read`, `pod_relay::grant::read_file`, `pod_cloudflare::config::parse_credentials_file` and `config::load_file_with`, the `auths` files of `pod_oci::credentials` (a lookup, a store, a logout; a store no longer writes over a file that it cannot read), and `pod_tls::bundle` (`load_bundle` and the roots file of `roots::add_file`). `cargo test --all-features`: `pod-core` 192 passed, `pod-relay` 567, `pod-cloudflare` 238, `pod-oci` 128, `pod-tls` 213, each with 0 failed. `cargo clippy -p pod-core -p pod-testkit -p pod-relay -p pod-cloudflare -p pod-oci -p pod-tls --all-targets --all-features -- -D warnings`: clean. `sh scripts/plant-each.sh` of the six plants `core-public-open-waits-on-a-fifo`, `core-deny-file-waits-on-a-fifo`, `relay-grant-file-waits-on-a-fifo`, `cloudflare-config-waits-on-a-fifo`, `oci-auths-file-waits-on-a-fifo`, `tls-bundle-waits-on-a-fifo` (a plain blocking open), and of `core-secret-open-waits-on-a-fifo`: each caught.

For the hand-off: new `pod_core::files::read_public` and `read_public_text`; `Class::of_io(FileTooLarge)` is `Usage`. A FIFO, a device or a directory at the path of a deny file, a grant (podssh), a cloudflared config or credentials file (podnet), an `auths` file (podvm) or a bundle of certificates is refused at once with "not a regular file". New bounds: a cloudflared config 4 MiB, a credentials file 64 KiB, an `auths` file 1 MiB, a bundle 16 MiB. `pod_oci::credentials::store_login_in` refuses to write over an `auths` file that it cannot read ("would not read PATH").

What remains (each reads a file that a user names with a plain open, or checks the path before a second open):

- `pod-warp`: `rules::load_file` (`rules.rs`), `rules::matcher::load_nets`, and `store::read` (`files::check_private` of the path, then `read_to_string`).
- `pod-broker`: `Policy::read` (`policy.rs`).
- `pod-offline`: `capture::read` and `replication::Replica::load`.
- `pod-proxy`: `detect::read_file` (the proxy settings of the user's files).
- `pod-trial`: `read_manifest` (`bin/pod-trial.rs`).
- `pod-services-watch`: `last_state` (`main.rs`).

## Decision

C1500 (`docs/decisions.md`): the credentials files of cloudflared, docker and podman take `read_public`, not `read_secret`: the tools that write them make no check of the owner or the mode, and a secret of Kubernetes is mounted as a link to a file of root.

## Prove

```sh
cargo test -p pod-relay --all-features grant
cargo test -p pod-cloudflare --all-features config
cargo test -p pod-oci --all-features credentials
cargo test -p pod-core --all-features --lib -- files::secret deny::
cargo test -p pod-tls --all-features --test bundle
cargo test -p pod-warp --all-features --lib -- rules:: store::
cargo test -p pod-broker --all-features --test policy
cargo test -p pod-offline --all-features --lib -- capture:: replication::
cargo test -p pod-proxy --all-features --lib detect::
cargo test -p pod-trial --all-features --bin pod-trial
cargo test -p pod-services-watch --all-features --bin pod-services-watch
```

## Done

2026-12-05, commits `1570cbf4` to `cd0e5f84` (the second batch; the first batch is in the Approach). New `pod_core::files::open_public(path) -> io::Result<(File, Metadata)>` (the open of `read_public`, for a caller that checks more on the open file) and `files::read_up_to(file, meta, most)`; `read_public` is the two together. These take them, each with a FIFO test under the limit of `pod_testkit::fifo::within` and a plant: `pod_warp::rules::load_file` (16 MiB, `rules::MAX_RULES_FILE`) and `rules::matcher::load_nets` (64 MiB, `matcher::MAX_NETS_FILE`); `pod_warp::store::read` (64 KiB) opens once with `open_public` and checks the owner and the mode on the open file (`files::check_open`), not on the path before a second open; `pod_broker::Policy::read` (4 MiB, `policy::MAX_POLICY_FILE`); `pod_offline::capture::records` and `merge` (256 MiB, `capture::MAX_FILE`) and `replication::Replica::load` (64 MiB, `replication::MAX_LOG`); `pod_proxy::detect::read_file` (1 MiB, `detect::MAX_FILE`; a FIFO or a directory is passed over as no file); `read_manifest` of `pod-trial` (1 MiB; a file that is not regular or is too large is `Error::Config`); `last_state` (1 MiB) and the read of `--file` (4 MiB) of `pod-services-watch`. The WARP identity holds a key, but it takes no `read_secret`: a caller can allow a file of another user (`Foreign::Allow`), a link is followed, and its checks keep their own words and classes (call C1570). Tests: `rules::tests::a_fifo_at_a_rules_file_or_a_prefix_file_is_refused_at_once`, `store::tests::a_fifo_at_the_identity_s_path_is_refused_at_once`, `a_fifo_at_the_policy_s_path_is_refused_at_once` (`pod-broker/tests/policy.rs`), `capture::tests::a_fifo_at_a_capture_file_is_refused_at_once`, `replication::tests::a_fifo_at_the_log_s_path_is_refused_at_once`, `detect::tests::a_fifo_at_a_config_file_is_passed_over_at_once`, `tests::a_fifo_at_the_manifest_s_path_is_refused_at_once` (bin `pod-trial`), `tests::a_fifo_at_a_file_of_the_command_line_is_refused_at_once` (bin `pod-services-watch`). `cargo test --all-features`: `pod-core` 198 passed, `pod-warp` 256, `pod-broker` 119, `pod-offline` 90, `pod-proxy` 259, `pod-trial` 24, `pod-services-watch` 89, each with 0 failed. `cargo clippy -p pod-core -p pod-warp -p pod-broker -p pod-offline -p pod-proxy -p pod-trial -p pod-services-watch --all-targets --all-features -- -D warnings`: clean. `cargo check -p pod-offline -p pod-core -p pod-trial -p pod-proxy --no-default-features`: clean. `sh scripts/plant-each.sh` of the nine plants `core-public-open-waits-on-a-fifo`, `warp-rules-file-waits-on-a-fifo`, `warp-identity-waits-on-a-fifo`, `broker-policy-file-waits-on-a-fifo`, `offline-capture-waits-on-a-fifo`, `offline-log-waits-on-a-fifo`, `proxy-detect-file-waits-on-a-fifo`, `trial-manifest-waits-on-a-fifo`, `services-watch-state-waits-on-a-fifo` (a plain blocking open) and of `warp-foreign-owner-taken`: 10 caught, 0 missed or stale; `plant-each.sh --apply`: 0 stale. `core-public-open-waits-on-a-fifo` and `warp-foreign-owner-taken` are made again for the moved code. Not verified: the Windows path (no Windows target on this host).

For the hand-off: new `pod_core::files::open_public` and `read_up_to`. A FIFO, a device or a directory at the path of a WARP rules file or prefix file or identity file (podnet), a broker policy (podrunner), a capture file or a replication log, a manifest of `pod-trial` or a file of `pod-services-watch` is refused at once with "not a regular file"; a directory at the path of a WARP identity keeps "is a directory". `pod_proxy::detect::read_file` gives no text for such a file. New bounds: a WARP rules file 16 MiB, a prefix file 64 MiB, a WARP identity 64 KiB, a broker policy 4 MiB, a capture file 256 MiB, a replication log 64 MiB, a proxy config file 1 MiB, a manifest of `pod-trial` 1 MiB. A WARP identity that is not UTF-8 is now a `Config` failure.

# T-2058: `pod-core`: a secret file that is a FIFO hangs the read; one reader `files::read_secret` that checks the open file (PodUtils/podssh#381, ask 1)

**Source:** PodUtils/podssh#381 (COORD-162 of podssh, ask 1, PodUtils/podssh@T-1081 and PodUtils/podssh@T-1101; author COLLABORATOR).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The defect: `pod_core::files::read_own`, `read_private_up_to` and the key read of `pod-identity` open the path in blocking mode before they check that it is a regular file, so a path that is a FIFO hangs the run. The ask: `pod_core::files::read_secret(path, most)`: open with `O_NOFOLLOW | O_NONBLOCK | O_NOCTTY`, then `fstat` the open file and refuse a link, another owner, `mode & 0o077`, a hard link (`st_nlink > 1`), a file that is not regular, and one over `most`, each with its own cause and never the contents; on Windows, `FILE_FLAG_OPEN_REPARSE_POINT` and `files::closed`. A form that gives bytes is wanted too (PodUtils/podssh@T-1101 reads a binary KRL for `serve --revoked-keys`). podssh's `PodUtils/podssh:crates/podssh-cli/src/secret_file.rs` (`48be51c`) becomes glue over it, and the devtunnel token of `podssh-relay` takes it too.

## Premise

- Read: the ask; `crates/pod-core/src/files.rs` line 132 at `eaa5c90d` is "let file = std::fs::File::open(path).map_err(|e| format!(" (`read_private_up_to` opens with no flag); line 204 at `eaa5c90d` is "std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(path)" (`open_no_follow`, which `open_own` of `crates/pod-core/src/files/own.rs` uses, has no `O_NONBLOCK`). An `open` of a FIFO for reading with no writer blocks until a writer comes. No check of `st_nlink` is in the crate.
- `files::read_own_bytes` (the form that gives bytes) exists since `7089904d` (T-1960), in `v0.88.0`.
- Not measured: the hang (a test with `mkfifo` gives it).

## Approach

1. `open_no_follow` and `read_private_up_to` open with `O_NOFOLLOW | O_NONBLOCK | O_NOCTTY`, then check the open file; after the checks, clear `O_NONBLOCK` (`fcntl`) for the read.
2. `files::read_secret(path, most) -> Result<Vec<u8>, String>`: the checks of the ask on the open file, the hard link included, each with its own words and no contents. `read_own`, `read_own_bytes`, `read_private_up_to` and the key read of `pod-identity` share its open and its checks.
3. Tests: a FIFO is refused at once (under a time limit) by each reader; a hard link, a mode of `0o640`, a link and a large file are refused with their words. A plant that drops `O_NONBLOCK`.

## Prove

```sh
cargo test -p pod-core --all-features files
cargo test -p pod-identity --all-features
```

## Done

2026-12-03, commit `f8d54729` and the next one. Each reader of a private file of `pod_core::files` (`read_own`, `read_own_bytes`, `read_private`, `read_private_up_to`) opens with `O_NONBLOCK` and `O_NOCTTY` (and `O_NOFOLLOW` where it follows no link), refuses a file that is not regular on the open file, and then clears `O_NONBLOCK` for the read: a FIFO with no writer is refused at once. The key read of `pod-identity` reads through `read_own`, so it takes the fix with no change. The new `files::read_secret(path, most) -> Result<Vec<u8>, String>` refuses a symbolic link, a file that is not regular, another owner, a mode open to others, a second name (`st_nlink > 1`) and a file over `most`, each with its own words and no part of the contents; a missing file is an error. On Windows it opens with `FILE_FLAG_OPEN_REPARSE_POINT` and checks with `files::closed`. The open and the checks are in `crates/pod-core/src/files/secret.rs`. The call is C1150. Tests: `files::secret::tests::a_fifo_is_refused_at_once_by_each_reader` (each of the five readers under a limit of 5 s; it failed on the old readers with "the read of a FIFO with no writer waited"), and the tests of the mode, the hard link, the link, the size and the owner in `files::secret::tests`. Plant: `core-secret-open-waits-on-a-fifo` drops `O_NONBLOCK`, and the FIFO test catches it. Not verified: the Windows path (no Windows target on this host; CI builds it). A finding of the sweep is T-2160.

# T-2344: `pod-core`: `names::check_node_name` gives a typed cause, says the cause of the first character, and does not say "the relay takes" for a local label (PodUtils/podssh#389, ask 1)

**Source:** PodUtils/podssh#389 (COORD-166 of podssh, ask 1; author COLLABORATOR).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`PodUtils/podcrates:crates/pod-core/src/names.rs` `check_node_name` refuses a name with one sentence for each cause. The sentence says "the relay takes" also for a label that names only a local pair (the relay names its pairs `p-HEX` itself). podssh works out the cause again in `node_name_cause` (`PodUtils/podssh:crates/podssh-ws/src/names.rs`).

## Premise

- Read: the ask; the code that it names at `ccfca29`.
- Not read: each caller of the changed function in the other crates.

## Approach

1. A typed cause: `NameError::{Empty, Long(n), First(c), Upper(c), Char(c)}` with `Display`, and `check_node_name` gives it. The first character has its own cause (`First`).
2. The words name a node name, not a rule of the relay.
3. Tests: one row for each cause, with its words; a plant that gives `Char` for a bad first character.

## Prove

```sh
cargo test -p pod-core --all-features names
```

## Done

2026-12-04, commits fab73f66, 6d116e4b, b132e77c and 27b69ff1 (branch `w-lines`).
`pod_core::names::check_node_name` gives `NameError` (`Empty`, `Long`,
`First`, `Upper`, `Char`); `check_named(name, what)` says `NAME is not
WHAT: CAUSE`, with no rule of the relay. Test
`names::tests::each_cause_of_a_refused_name`; plant
`core-name-first-is-char` caught. The merge with `main` needed the import
of `check_named` in `pod-relay` `pair.rs`, and the test
`a_bad_label_is_said_once_in_both_stores` takes the new words.
`cargo test -p pod-core --all-features names`: 16 passed.
`cargo test -p pod-core -p pod-dns -p pod-relay --all-features`: 844 passed, 0 failed.
`cargo check --workspace --all-targets --all-features`: passed.

# T-3010: `pod-core`: a size with a fraction that must be whole in its unit, and a span of time (`30m`, `8h`, `2d`), in `number` (GitHub #309)

**Source:** GitHub #309, requirement 2 (author COLLABORATOR; #303, COORD-169, moved to PodUtils/podvm#783 and PodUtils/podinit#6).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask: a "strict human memory parser (whole-MiB validation, rejecting
`1.9M` truncation)" that allows `0.5G`, and a "duration parser (`30m`,
`8h`, `2d`)", for `podvm box` and `podinit box`.

## Premise

- Read: `crates/pod-core/src/number.rs`. `Kind::Bytes` takes digits and a
  unit with no fraction, so `0.5G` and `1.9M` are both refused (`Edge::Bad`).
  `Kind::Milli` takes a fraction with no unit. No kind takes a span of
  time with a unit.
- `codegraph.py similar parse duration` finds a duration parser of the
  Cloudflare config only (`humantime` in `crates/pod-cloudflare/src/ingress.rs`),
  which takes a fraction of a second.

## Approach

1. A kind of size with a fraction and a granule of the rule (1 MiB for
   memory): `0.5G` is 512 MiB, `1.9M` is refused because it is not a
   whole MiB, and the line says the granule.
2. A kind of span: digits and one unit of `s`, `m`, `h` or `d`, the value
   in seconds, and a refusal of no unit, a fraction and an overflow.
3. The rule and `line()` stay one path; the tests of `number` gain the
   new edges.
4. A consumer that has its own parser takes this one at the next tag
   (call C1663: the primitives of the box go to `pod-core`).

## Prove

```sh
cargo test -p pod-core --all-features number
```

## Done

2026-12-08, commit 78d5cf96e. `pod_core::number::Kind::Grained(granule)`
takes a size with a fraction (`0.5G` is 512 MiB) and refuses a size that
is not whole in the granule with `Edge::Grain` (`1.9M`, `1.3K`); the line
names the granule (`the size is not a whole number of 1 MiB`).
`Kind::Span` takes digits and one unit of `s`, `m`, `h` or `d` in seconds,
and refuses no unit, a fraction and an overflow; `show` writes a span in
its largest whole unit (`30m`). The constants `SIZE_FRACTION` and `SPAN`
give the text of each rule. Tests:
`crates/pod-core/src/number/tests.rs::a_size_with_a_fraction_is_whole_in_its_granule`,
`crates/pod-core/src/number/tests.rs::a_span_takes_one_unit_and_gives_seconds`,
and the two new rules of the table of
`crates/pod-core/src/number/tests.rs::each_rule_refuses_each_value_outside_with_one_line`.
podvm `box` and podinit `box` take them at the next tag (call C1663).

# T-3011: `pod-core`: put the URL of a guest's loopback onto an external base URL, with its path and query (GitHub #309)

**Source:** GitHub #309, requirement 2 (`url_command`; author COLLABORATOR).
**Category:** feature
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The ask: a "loopback URL rewriter for `url_command`: extracts the first
URL from stdout and, if its authority is loopback (`127.0.0.1`,
`localhost`, `::1`), rewrites `scheme://host[:port]` onto an external base
URL while preserving path and query parameters (e.g. `?token=...`)".
Acceptance: tests keep the token and the path, and do not change a URL
that is not loopback.

## Premise

- `codegraph.py similar loopback url rewrite` finds three `is_loopback`
  functions (`pod-netstack`, `pod-devtunnel`, `pod-egress`) and no URL
  rewrite.
- Not read: the `url_command` of podvm and podinit.

## Approach

1. A function: the first `http://` or `https://` URL in a text, by the
   rules of RFC 3986 for its end. If its host is `localhost`, an address
   of `127.0.0.0/8` or `::1`, give the base URL with the path and the query
   of the found URL; else give the found URL as it is.
2. The base URL keeps its own path as a prefix. A query of the base and of
   the found URL are joined with `&`.
3. The function puts no URL with a query in an error line (a token is a
   credential).
4. Tests: a Jupyter line with `?token=`, an IPv6 loopback with a port, a
   URL that is not loopback, and a text with no URL.

## Prove

```sh
cargo test -p pod-core --all-features url
```

## Done

2026-12-09. `pod_core::url` (`crates/pod-core/src/url.rs`): `first_url`,
`is_loopback_url`, `rewrite_loopback`, `from_output`, `BaseError`. The host
is read by `deny::parse_host`, so one spelling of each address counts as
loopback (`127.1` and a host with user information do not). The base keeps
its path as a prefix, the queries join with `&`, the fragment of the found
URL stays, and a bad base is refused even for a URL that is not loopback. No
error holds a URL. 14 tests in `url_tests.rs`: a Jupyter line with `?token=`,
`[::1]` with a port, `localhost`, `127.0.0.0/8`, URLs that are not loopback,
no URL, a path prefix, a trailing slash, both queries, fragments, the end of
a URL, a bad base. `cargo test -p pod-core --all-features url` and clippy
pass.

# T-3012: `pod-core`: a provision that a signal stops removes what it made, before the state is written (GitHub #309)

**Source:** GitHub #309, requirement 2 (author COLLABORATOR).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask: a "signal-guarded atomic provisioning helper
(`SIGINT`/`SIGTERM`/`SIGHUP` registered before resource creation,
invoking cleanup closure on error or signal prior to committing state)",
for `podvm box` and `podinit box`. Acceptance: a unit test of a cleanup
after a signal.

## Premise

- Read: `crates/pod-guest/src/scratch.rs` (`RunGuard`: a per-run
  directory that removes itself on drop; "No guard survives `SIGKILL`")
  and `crates/pod-supervise/src/launcher/catch.rs` (a handler that keeps
  each signal of a list until a block).
- No code of the workspace runs a cleanup when `SIGINT`, `SIGTERM` or
  `SIGHUP` stops a provision.
- Not read: the code of `lilco-dev/lilbox` that the ask names.

## Approach

1. A guard: block the three signals in the thread before the first
   resource, and read them with `signalfd` or a self-pipe on a thread of
   the guard. A signal sets a flag and runs the cleanup steps in reverse
   order; then the guard ends the process with the status of the signal.
2. `commit` ends the guard: after it, the state is the caller's, and a
   signal has its default action again.
3. An error and a drop with no commit run the cleanup too.
4. Read `catch.rs` first, and share the list of signals and the handler
   code with `pod-supervise` where the two agree.
5. Tests in a child process: a `SIGTERM` during the provision removes each
   resource and writes no state; a commit and then a signal keep it.

## Prove

```sh
cargo test -p pod-core --all-features provision
```

## Done

2026-12-08, commit 84699301f. `pod_core::provision::Provision`: `start` arms
the guard, `make` makes a resource and records its undo step under the
guard, `commit` keeps the resources, and an error, a drop, a panic or a
signal of `SIGNALS` (`SIGINT`, `SIGTERM`, `SIGHUP`) runs the steps once,
the last first. On a signal, the thread of the module runs the steps of
each live provision, then the process ends with the status of the signal
(call C1722: the list and the handler are not shared with
`pod-supervise`). Tests:
`crates/pod-core/src/provision/tests.rs::a_signal_during_a_provision_removes_each_resource_and_no_state_is_written`
(a child process for each signal of the list; it fails with no handler),
`crates/pod-core/src/provision/tests.rs::a_signal_after_the_commit_keeps_each_resource_and_the_state`,
`crates/pod-core/src/provision/tests.rs::an_error_and_a_drop_remove_each_resource_the_last_first`,
`crates/pod-core/src/provision/tests.rs::a_step_that_panics_does_not_stop_the_others_and_a_panic_runs_the_steps`.
Also: `crates/pod-core/tests/traits.rs` builds only with the feature
`async`, so `cargo test -p pod-core --no-default-features` builds. podvm
`box` and podinit `box` take the guard at the next tag (call C1663).

# T-3072: `scripts/test-machine.sh`: the header cites `docs/session-protocol.md`, item 7, a file that a consumer of the client does not have (PodUtils/podos#6)

**Source:** PodUtils/podos#6 (COORD-005 of podos, the note of 2026-12-05; author COLLABORATOR).
**Category:** docs
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podos took the client of COORD-161 (#287) at `5def3ef` in its `9d404cd`. "The header comment of `scripts/test-machine.sh` cites `docs/session-protocol.md, item 7`, a file that podos does not have. podos keeps the bytes of podcrates `5def3ef`; podcrates can correct the comment in its next copy of the client."

## Premise

- Read: the ask; the header of `scripts/test-machine.sh`; T-1940 (the SHA-256 of both files, which the body of COORD-161 names for each consumer).

## Approach

1. The header cites the protocol by its place in podcrates: "PodUtils/podcrates docs/session-protocol.md, item 7".
2. The new SHA-256 of `scripts/test-machine.sh` goes into the next COORD issue on the test machines (with the commit), so that each consumer takes the copy at its next update. The self-test and shellcheck stay green.

## Prove

```sh
sh scripts/test-machine.sh --self-test
sha256sum scripts/test-machine.sh
```

## Done

2026-12-08. The header of `scripts/test-machine.sh` names the fleet
(`https://eph.ajam.dev/llms.txt`) and the protocol document at
`https://github.com/PodUtils/podcrates/blob/main/docs/session-protocol.md`,
with no need of a file of podcrates. `sh scripts/test-machine.sh --self-test`
passes (`scripts/test-machine-test.sh`). The new SHA-256 of
`scripts/test-machine.sh` is
`272c7602f83574752a0dffc987da2ea53559f44b548108276b7147d8867a1051`
(the old one: `166e7821be86cde8e091d110527a4710eb09fea415e7c7e34a8229333ae2d607`).
The test is `scripts/test-machine-test.sh` (`test-machine self-test: passed`).

# T-3463: `cargo test -p pod-tls --lib` does not compile with the default features: four test modules call `crate::crypto::ring_classical()`, which needs the feature `ring`

**Source:** plants.yml run 48083187069, shard 5: `tls-group-file-open` and `tls-groups-half-read` MISSED (`cargo test -p pod-tls --lib` fails with `E0433`). T-3231 (`d942457d1`) added the calls.
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The module `crypto` needs the feature `hybrid`, and `ring_classical` needs `ring`. The test modules of `fragment.rs`, `wrap.rs`, `kept.rs`, `ech/tests.rs` and `crypto/hybrid_tests.rs` call `crate::crypto::ring_classical()`. The default features and the feature set `ech` or `hybrid` alone do not compile the unit tests. The two plants that run `cargo test -p pod-tls --lib` reported MISSED. With no default feature, `fragment.rs` also needed `random_in` in its tests, and it is `async` only.

## Premise

- Read: the five test modules; `crypto/ring.rs`; the dev-dependency `rustls` has the feature `ring`.

## Approach

1. `src/classical.rs` (`#[cfg(any(feature = "ring", test))]`) holds the order of the groups and `ring_classical`. `crypto::ring_classical` calls it, so there is one sort.
2. The five test modules call `crate::classical::ring_classical()`.
3. `random_in` and its imports build under `test` too.
4. `ci.yml` builds the unit tests of pod-tls under five feature sets.

## Prove

```sh
cargo test -p pod-tls --lib
cargo test -p pod-tls --lib --no-default-features
cargo test -p pod-tls --lib --features ech
cargo test -p pod-tls --lib --features hybrid
cargo test -p pod-tls --all-features
sh scripts/plant-each.sh tls-group-file-open tls-groups-half-read
```

## Done

2026-12-08. Commit: see the branch `w-tlstest`. Each command of Prove passes, and the two plants are caught. The guard is the step "The unit tests of pod-tls build with each feature set" of `ci.yml`. The test that proves it is `crypto::ring::tests::ring_hybrid_and_ring_classical_have_one_fixed_group_order` (it runs under the default features through `classical::ring_classical`) and `fragment::tests` under `--no-default-features`.

# T-3993: `pod-core`: `read_own` refuses a link with no hint at `<(...)` for a caller that reads the same file again (PodUtils/podssh#416, ask 4)

**Source:** PodUtils/podssh#416 (COORD-178 of podssh, ask 4; PodUtils/podssh@T-1199; author COLLABORATOR)
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`crates/pod-core/src/files/own.rs:66`, `open_own` (the arm for a symbolic link) refuses a link with a text that ends "(a process substitution, <(...), gives a link)". `read_own` and `read_own_bytes` return this text as a `String`, and each of the two calls `open_own`. `crates/pod-core/src/files/secret.rs:88` (`not_regular`) and `crates/pod-core/src/files/public.rs:34` say the same for a pipe. podssh's `share` file is read again for each session of a node, so a process substitution is no way out there, and the hint is not true for it. podssh cuts the hint from the text in `PodUtils/podssh:crates/podssh-cli/src/share/file.rs` (`plain`), which breaks when the words change.

Ask of the source: an option of `read_own` (or a second function) whose refusal has no such hint, or the hint as a separate field of the error.

## Premise

- Read: `own.rs` lines 20 to 80 (`Others`, `read_own`, `read_own_bytes`, `open_own`), `secret.rs` lines 85 to 101 (`not_regular`, `regular`), and `public.rs` line 34. The refusal is a `String`, so a consumer cannot tell the hint from the cause.
- A changed signature of `read_own` touches its callers: `pod-devtunnel` (`store.rs`), `pod-identity` (`pins.rs`, `file.rs`, `allow.rs`), `pod-acme` (`store.rs`) and `pod-relay` (`grant/door.rs`). The owner's ruling allows a change of a public API in any version, but a field of the option with a default keeps each caller as it is.
- Not measured: whether the pipe refusal of `regular` (a FIFO, through `not_regular`) is reachable from `read_own`; read it and cover it too.

## Approach

1. Add a field to `Others` or a new type `Hint { ProcessSubstitution, None }` (choose the smaller change: a second pair `read_own_plain` and `read_own_bytes_plain`, or a parameter struct `ReadOptions`). The default keeps the hint.
2. `open_own` and `not_regular` take the hint choice and write the text with or without the clause; the text with no hint has the same first part ("is a symbolic link, which is not followed here: name a regular file").
3. A test in `crates/pod-core/tests/files.rs`: a link refused with the hint by default and with no "process substitution" in the text under the option; the same for a FIFO.
4. Tell podssh in the hand-off line to drop `plain` in `PodUtils/podssh:crates/podssh-cli/src/share/file.rs`.

## Prove

```sh
cargo test -p pod-core --all-features --test files
cargo test -p pod-core --all-features files
```

## Done

2026-12-09, call C2130. `pod_core::files::Hint { ProcessSubstitution (default), None }`;
`read_own_with(path, others, hint)` and `read_own_bytes_with(path, others,
most, hint)`. `read_own` and `read_own_bytes` call them with the default, so
their text is the same. `Hint::None` ends the refusal of a link or a pipe
(the FIFO is reachable from `read_own`) with the cause alone. Test:
`the_hint_at_a_process_substitution_can_be_left_out` in
`crates/pod-core/tests/files.rs`.

# T-3994: `pod-todo`: `remap` of a large file with changes far apart marks each line between the hunks as changed, because the middle is above `MAX_CELLS` (PodUtils/podssh#416, ask 5)

**Source:** PodUtils/podssh#416 (COORD-178 of podssh, ask 5; author COLLABORATOR)
**Category:** defect
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`cargo todo remap docs/cli.md` of podssh (pod-todo at `v0.88.0`) reported many citations of that file as "names a line that this change removed or changed" where the cited lines had not changed, after a change of several hunks. Example: the citation `PodUtils/podssh:docs/cli.md:7917` of `PodUtils/podssh:TODO/cli.md:192` should move to `7932`.

The cause is in `crates/pod-todo/src/diff.rs`, `line_map`. It sets aside the common head and tail, then compares the middle with a table of the longest common subsequence. When `a.len() * b.len() > MAX_CELLS` (16 Mi cells; `crates/pod-todo/src/diff.rs:13`), it returns after `slide_up` with no alignment: each line of the middle is `None`, so changed. For podssh docs/cli.md at `b36131b4~1` (9217 lines) and `b36131b4` (9232 lines), the first changed line is 584 and the last is 8386 (`diff` hunks 584 to 8386 of 7 hunks). The head is 583 lines and the tail about 830 lines, so the middle is about 7800 by 7800 lines, 61 Mi cells, past the cap. The cited 7917 is in the middle, so it is reported as changed, though the same text (`- **A one-time code after the key (T-115).** ...`) stands at 7932 after the change. A file with the first and the last hunk far apart has this result whatever the size of the hunks between them. I checked the pair with `diff`; I did not run `remap` on it.

## Premise

- Read: `crates/pod-todo/src/diff.rs` (the whole file), and its callers `crates/pod-todo/src/remap.rs:122` and `crates/pod-todo/src/remap.rs:170`.
- Measured: the two blobs from `PodUtils/podssh` (a blobless clone and `git show b36131b4~1:docs/cli.md` and `git show b36131b4:docs/cli.md`): 9217 and 9232 lines, seven `diff` hunks, the first at 584 and the last at 8386 of the old file, and the old 7917 has the text of the new 7932.
- The claim of the source that "a mapping by `difflib` moved each one" agrees: a diff that anchors on unchanged lines does not need a table of the middle.
- The anchoring defect is the cap, not the table: the middle is not split at the unchanged runs between hunks. Not measured: the time of the table at 16 Mi cells, or a fix by a patience or Myers diff (both are possible, with no dependency).

## Approach

1. Split the middle in pieces before the table: anchor on the lines that occur once in the old middle and once in the new middle (the patience method), take their longest increasing subsequence as the anchors, and align each piece between two anchors with the table (or a recursion). The cap applies to each piece. With seven hunks over 9000 lines, each piece is small.
2. Where a piece is still above the cap, keep the present result for the piece alone (changed), not for the whole file; `slide_up` stays.
3. Tests in `crates/pod-todo/src/diff.rs`: (a) a synthetic pair of 9000 lines with changes at the positions 584, 3573 and 8386 (more than the cap in the middle): each unchanged line between the hunks maps to its shifted number (build the lines in the test, so no fixture of podssh is needed; unique lines `line N`, with a few repeated blank lines and `---` lines); (b) a case with repeated lines between two anchors; (c) the existing tests stay. If the owner wants the real pair, keep it as a fixture of at most a few hundred KB under crates/pod-todo/tests/fixtures/ with the licence of its source (podssh, 0BSD).
4. Run `cargo todo remap` on a scratch copy of the record with a big document, and check `cargo todo check` stays green.

## Prove

```sh
cargo test -p pod-todo --all-features diff
cargo test -p pod-todo --all-features
cargo todo check
```

## Done

2026-12-09, commits `T-3994: pod-todo diff anchors a large middle on unique lines` and `T-3994: format diff.rs` of branch w-remap. `line_map` splits a middle above `MAX_CELLS` at the lines that are unique in both pieces (the longest increasing subsequence of their positions) and aligns each piece with the table; a piece with no anchor stays changed. Tests `a_large_middle_is_aligned_between_far_changes` (9000 lines with changes at 584, 3573 and 8386) and `repeated_lines_between_anchors_are_aligned` in `crates/pod-todo/src/diff.rs`. `cargo test -p pod-todo`: passed. On the real pair of the CLI document of podssh (9217 and 9232 lines), old 7917 maps to new 7932 and 13 lines map to none.

# T-4506: `pod-core`: a `Dial` says when it carries no UDP

**Source:** PodUtils/podnet (PodUtils/podnet@T-869, PodUtils/podnet@T-871): the work of `v0.4.0-beta.28` (2026-12-22).
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A group or a router cannot know that a way carries no UDP until an open fails, and the failure has the same class
as a failure for now.

## Premise

- Read: `crates/pod-core/src/dial.rs`; the groups and the guest wire of podnet.

## Approach

1. `Dial::carries_udp`, default `true`; a wrapper gives the answer of its way.
2. The default `datagrams` fails with `Class::Unsupported`. `Policy` is a refusal; each other class is for now.
3. Built and tested, not committed. Open: the release. Keep this contract: podnet depends on it.

## Prove

```sh
cargo test -p pod-core --features async --test traits
```

## Done

2026-12-22, this commit; the `ci` run of the commit of the tag `v0.95.0`. Release `v0.95.0`.

- `Dial::carries_udp` (default `true`); a wrapper passes on the answer of its way. The default `Dial::datagrams`
  fails with `Class::Unsupported` (was `Class::Unavailable`); `Policy` is a refusal; each other class is a failure
  for now. `Dial::datagrams_to(target)` and `UdpFlow` give the datagrams of one flow and the addresses to send to,
  in order: the default opens `datagrams` for an address and fails a name with `Unsupported`.
  `crates/pod-core/README.md`.
- Test: `a_dialer_with_no_udp_says_so` (`crates/pod-core/tests/traits.rs`).
- Results on lease-2: `cargo test -p pod-core --features async --test traits`: 4 passed; the lib tests of
  `pod-core`: 190 passed; clippy with `-D warnings` of `pod-core` and `pod-warp`, and their docs with
  `RUSTDOCFLAGS='-D warnings'`: clean.
- Consumers: the groups and the guest wire of podnet (PodUtils/podnet@T-871, PodUtils/podnet@T-887).

# T-4507: `pod-hold`: builders of ICMP unreachable and echo reply

**Source:** PodUtils/podnet (PodUtils/podnet@T-869, PodUtils/podnet@T-871): the work of `v0.4.0-beta.28` (2026-12-22).
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A router that refuses a UDP flow, or that answers a ping, needs ICMP packets. Each consumer must not write its own.

## Premise

- Read: `crates/pod-hold/src/packet.rs`; the guest wire of podnet.

## Approach

1. `pod_hold::icmp`: `unreachable` (code 3 or 13, with the exact quote) and `echo_reply`, pure functions.
2. Built and tested, not committed. Open: the release; the checksum of an all-zero echo reply (PodUtils/podnet@T-885).

## Prove

```sh
cargo test -p pod-hold icmp
```

## Done

2026-12-22, this commit; the `ci` run of the commit of the tag `v0.95.0`. Release `v0.95.0`.

- `pod_hold::icmp`, pure functions: `unreachable` and `unreachable_of_quote` (`PORT_UNREACHABLE`,
  `ADMIN_PROHIBITED`; the IPv4 header of the packet and 8 bytes), `quote`, `is_echo_request` and `echo_reply`. No
  error for a packet that gets none (not IPv4, a wrong header checksum, a fragment, an ICMP packet, a source or a
  destination that is not unicast). `crates/pod-hold/README.md`.
- Tests (`crates/pod-hold/src/icmp/tests.rs`): `an_error_quotes_the_header_and_eight_bytes`,
  `no_error_for_a_packet_that_gets_none`, `an_echo_reply_keeps_its_identifier_sequence_and_data`,
  `no_echo_reply_for_another_packet`.
- Results: `cargo test -p pod-hold icmp`: 5 passed (lease-2); clippy with `-D warnings` of `pod-core` and `pod-hold`:
  clean. The tests of each changed crate on lease-1: 121 test binaries and the harness of `pod-hold` pass.
- The checksum of an all-zero echo reply (0 in place of `0xffff`) is the work of PodUtils/podnet@T-885.

# T-4509: `pod-core`: a carrier mark of the process, so that a router on the same host does not send the carrier into its own tunnel

**Source:** PodUtils/podnet#1005, ask 1 (PodUtils/podnet@T-908).
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podnet warp tun` and the kernel mode of `podnet route` run on one host. The rule that sends each packet into the tunnel
also sends the carrier of the tunnel there. The tunnel then has no path out and stops.

## Premise

- Read: the sockets that the dial crates open (`pod-proxy`, `pod-core`, `pod-quic`), and the users of them.
- Measured by the author of the pull request #343: with the tunnel as the one WAN, the MASQUE session ended 24 s after
  the start of the route.

## Approach

1. `pod_core::sockmark` keeps one fwmark and one device for the process. `apply` sets them on a socket before its
   connect or its first send.
2. The TCP dial of `pod-proxy` (also Multipath TCP), `SystemDatagrams` and the UDP sockets of `pod-quic` call it.

## Prove

```sh
cargo test -p pod-core -p pod-proxy -p pod-quic --all-features
```

## Done

2026-12-23, `8140f495` (pull request #343). Release `v0.96.0`.

- `sockmark::set`, `set_device`, `mark`, `device`, `apply` and `tcp_connect`. With no mark and no device, nothing
  changes. Linux only: `set` and `set_device` refuse on another system.
- A name that the system resolver looks up takes no mark (`crates/pod-core/README.md`).
- Tests: `sockmark_refuses_a_bad_mark_or_device_and_keeps_none` and
  `sockmark_reaches_the_dial_and_the_datagrams_in_a_namespace` (`crates/pod-core/src/sockmark_tests.rs`).

# T-4543: `pod-core`: on Windows a private file and a replace refuse a path of more than 260 characters

**Source:** a new test of `files::replace` on a Windows machine (T-4537).
**Category:** defect
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`replace`, `create_private`, `new_temp_dir` and `private_dir` call Windows with the path as it is. Windows refuses a path
of more than 260 characters (248 for a directory) with "The system cannot find the path specified". The standard library
opens the same path: a program reads its file and cannot write it.

## Premise

- Measured on Windows Server 2022: a path of 300 characters, made and written by `std::fs`, fails at the create of the
  temporary file.

## Approach

`wide` of `files/closed_win.rs` gives a long path the form `\\?\`, also for a server and its share. Each call of the file
code uses it.

## Prove

```sh
cargo test -p pod-core --all-features on_windows
```

## Done

2026-12-26, `b4463aad`. On Windows Server 2022, `x86_64-pc-windows-gnu`: `on_windows_a_replace_takes_a_long_path_and_an_open_reader` fails before and passes now.

# T-4558: `pod-alloc`: one memory allocator for the static Linux binaries, with one pin and one setting

**Source:** the owner gave the choice of the allocator to the sessions (2026-12-25); podnet and podssh take the same crate.
**Category:** feature
**Milestone:** M0
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The static binaries take the allocator of the C library that Zig links. Its CPU time for each byte of a relay is two
times the one of glibc, and the memory of `podportal` grows with the number of logins (T-4535). Each consumer would
choose and set an allocator of its own.

## Premise

- Measured before the crate, `podrelay`, 300 MB in 4 streams: 1.2 s of CPU with the allocator of Zig, 0.6 s with
  mimalloc 3.7.3 and its defaults, 0.65 s with glibc. The memory after the load: 20, 42 and 17 MiB.
- Read in mimalloc 3.7.3: its switch for no huge page is `PR_SET_THP_DISABLE`, which each child process inherits. Its
  default gives back memory in units of 2 MiB only.
- Measured by podnet: dlmalloc needs 2,170 MiB with 1,000 connections. It is not a candidate.

## Approach

1. The crate gives `pod_alloc::Alloc`: mimalloc in its secure mode on Linux with musl, the allocator of the system on
   each other target. The settings are in the crate. No feature turns it off: `--all-features` tests what ships.
2. The first arena of mimalloc gets `MADV_NOHUGEPAGE`. No attribute of the process changes.
3. `pod_alloc::runtime` builds a runtime of tokio whose workers give free memory back when the work pauses. The timed
   purge of mimalloc runs at an allocation only, so a program that sleeps would keep each peak. No thread starts.
4. `podrelay`, `podportal` and `podlab` take it.
5. The choice comes from CPU time, the memory at rest after three peaks, and what each candidate does with a memory fault.

## Prove

```sh
cargo-zigbuild test --target x86_64-unknown-linux-musl -p pod-alloc -p pod-portal -p pod-relay-serve --all-features
cargo-zigbuild test --target x86_64-unknown-linux-musl -p pod-alloc --no-default-features --features mimalloc,tokio --test child --test runtime
sh scripts/plant-each.sh --group alloc
```

A test run on glibc has the allocator of glibc, so the first line is the one that proves. `child` starts a child and
reads `THP_enabled` of its `/proc/self/status`, also with hostile variables. `faults` makes four faults of memory.
`runtime` waits until the memory of a peak is back, with one runtime, with two, and on the current thread. A test of each
binary asks the allocator for its level (`pod_alloc::secure_level`).

## Done

2026-12-26, `5a55b713`. "Today" is the allocator that Zig links. CPU is the time of the process, not of the clock.

| Row | Today | secure | Other |
| --- | --- | --- | --- |
| `podrelay`, reverse road, 300 MB each way, CPU | 1 | 0.41 | plain mimalloc 0.40; secure to plain 1.03, the middle half of 12 rounds 0.98 to 1.15 |
| `podrelay`, 60 s after peak 1, 2 and 3, private MiB | 21.9, 24.4, 24.7 | 16.4, 18.0, 18.0 | jemalloc 13.8, 13.7, 13.7 in an earlier run |
| 1,000 idle sessions, then 15 s after their end, MiB | 100, 100 | 64, 16 | |
| `podportal`, 40,000 logins and a pause, MiB | 32.6 | 8.3 | plain mimalloc 8.0, jemalloc 3.8 |
| `podportal`, a login to a fixed target, CPU | 0.63 to 0.72 ms | 0.30 to 0.40 ms | plain mimalloc 0.26 to 0.33 ms |
| `serve` until the port answers, `podrelay` and `podportal` | 8.2 and 2.4 ms | 9.1 and 3.0 ms | |
| Size, `podrelay` and `podportal` | 17.36 and 2.49 MB | 18.62 and 2.93 MB | |
| `vm.overcommit_memory=2`, `podrelay` after three peaks, MiB | 11.8, 26.2, 27.8 | 3.8, 7.6, 5.9 | anonymous memory |
| A container of 64 MiB, the same | 8.6, 8.6, 14.8 | 4.8, 4.6, 4.7 | no end by the kernel |
| `ulimit -v` 512 MiB, blocks of 1 MiB, 100 KiB and 16 KiB, MiB held | 499, 482, 250 | 429, 361, 374 | |
| `ulimit -d` 64 MiB, the same | 54, 52, 27 | 45, 39, 39 | |

- Worse than today: under a limit of the address space, blocks of 100 KiB hold 69 to 78 % of what they held, and 56 %
  under 128 MiB. A block takes whole parts of 64 KiB, and secure adds a guard page. A program with a `ulimit -v` under
  1 GiB and many buffers of about 100 KiB meets it: it serves fewer connections before the allocator refuses. A
  container with a memory limit does not meet it, as address space costs nothing there.
- 19 faults of memory: `crates/pod-alloc/README.md` has what the secure mode finds. The allocator of today gives a block
  of 24 bytes that is freed two times to two owners.
- A child after a `fork` of a busy program: 0 of 20,000 hang on x86_64, 0 of 6,000 on i686 and 0 of 1,500 on armv7
  (both under qemu-user). podnet saw 4 of 4,500 on i686 under qemu-user, which did not come again. mimalloc holds its
  locks across the `fork`.
- i686, armv7, arm, riscv64, loongarch64 and aarch64 build, and find the faults under qemu-user. With 32 bits, a second
  free of a block of 64 KiB is not found. powerpc64le keeps the allocator of the C library.
- Not measured: a real machine of aarch64 or of 32 bits, macOS and Windows (they keep the allocator of the system),
  gVisor, and huge pages `always`.
