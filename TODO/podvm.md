This file holds the entries of milestones M6 and M7: the crates of podvm
(`docs/design.md`, section 4, M6 and M7). Each crate follows the
procedure of `docs/design.md`, section 8.

# T-055: `pod-hostprobe`: the host probes of podvm

**Source:** `docs/design.md`, section 4 (M6); the owner, 2026-11-06.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The owner, 2026-11-06: each generic crate of podvm moves to podcrates.
Source: `PodUtils/podvm:crates/podvm-probe` (the part that is generic); `PodUtils/podnet:crates/podnet-netns/src/doctor.rs` probes the same way.

## Premise

- Read: podvm `2c03085` (its `main`, after the splits of `b917f97`):
  `crates/podvm-probe/{src,tests}` and
  `crates/podvm-image/src/{space.rs,exec_probe.rs}`,
  `tests/space_precheck.rs`; the plan of
  `docs/research/podvm/m6-imports.md`, section 1.
- Measured: the tests of the crate on this host (root, user namespaces
  permitted); the static probe on `x86_64-unknown-linux-musl`.
- Not measured here: the other targets (CI builds them); the trial in
  podvm.

## Approach

The procedure of `docs/design.md`, section 8: import, edition, adapt,
tests, README with the adoption map of podvm, the trial of podvm.

## Decision

Calls of the import, each with its reason (`docs/decisions.md`, C22):

- A failure of `space` and `exec` is a `pod_core::Failure` at a new
  `Stage::Host` (rule 9); podvm maps the class to its own errors.
- `Settings` has `child_flag`, `child_name` and `directory_setting`. The
  scratch names of the probes are not settings: each lives for one probe.
- `run_child` writes its line to a writer, and a name that is not a probe
  gives a skip line and status 2 (rule 8: no output of the crate).
- The crate reads no variable: `interp::detect` takes a function,
  `writable::candidates` takes the named directories. The probe child
  gets the environment of its parent as it is.
- The list of fds to close after a fork (`sys::close_in_children`) stays
  process state, against rule 7: a descriptor belongs to the process, and
  a child between `clone` and `execve` can read no value of a caller.
- `exec::try_exec` tries `ETXTBSY` again within a bound: a fork of another
  thread holds a copy of the descriptor that wrote the file.
- The fixtures of the namespace tests map the ids of the caller to 0, so
  they run as another user too. `need_root!` is not added: no test of the
  crate needs root.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
python3 -I scripts/check-sources.py --clone PodUtils/podvm=PODVM_CHECKOUT pod-hostprobe
cargo zigbuild --release --target x86_64-unknown-linux-musl -p static-probe
sh scripts/check-static.sh target/x86_64-unknown-linux-musl/release/static-probe
```

## Start condition

podvm gave the commit of its rename from `podbox-*` to `podvm-*` (PodUtils/podvm#194).

## Done

2026-11-06, partial. Commits `6e96c0f` (the import of 29 files of podvm
at `2c03085`, with `SOURCES`), `9f48e70` (the adaptation), `88f1e30`
(the tests and the guards `need_userns!` and `need_tool!` of
`pod-testkit`), and the commit of this Done section (README, the record).

- Imported: 26 files of `PodUtils/podvm:crates/podvm-probe` (all but `exit.rs`,
  `json.rs`, `report.rs`, `report/`, `nongoals.rs`, which stay in podvm),
  `PodUtils/podvm:crates/podvm-image/src/space.rs` (as `src/space.rs`),
  `exec_probe.rs` (as `src/exec.rs`) and `tests/space_precheck.rs`.
  podvm had split each file to 500 lines; no other split was necessary.
  The crate has 7,171 lines in 30 `.rs` files.
- Tests: 92 unit tests (90 of podvm; `banner_cell`'s test stays in
  podvm; 2 new: the setting in the message of `space`, and `ETXTBSY`),
  10 integration tests, and `tests/children.rs`, which runs the 66 rows
  (here: 54 ok, 9 denied, 3 skipped: the two qemu legs and the squash
  fixture). `inode_pressure_on_a_fresh_tmpfs_refuses_a_modest_ask` takes
  its own skip arm here (a roomy tmpfs). pod-testkit: 5 guard tests.
- Checks: fmt, clippy of the workspace, `cargo todo check`,
  `check-size.py`, `check-sources.py` (0 changes), the static probe on
  `x86_64-unknown-linux-musl`.

Remains:

- The adoption trial of podvm: the patch `pod-hostprobe.patch` of
  `adoption/` (podvm) replaces the moved modules of `podvm-probe` and
  `space.rs` and `exec_probe.rs` of `podvm-image` with the crate (README,
  Adoption map); gives `Settings { child_flag: "--probe-child",
  child_name: "podvm", directory_setting: Some("$PODVM_STORE") }`; reads
  `PODVM_STORE` and `writable::VARIABLES` for `writable::candidates`;
  passes `|v| std::env::var_os(v).is_some()` to `interp::detect`; maps
  `pod_core::Failure` of `space` and `exec` to `Error::NoSpace` and
  `Error::Store`; prints the line of `run_child` to stdout; keeps
  `BANNER_ROWS`, `banner_cell` and its test with `report`; and changes
  the paths of the moved tests in `PodUtils/podvm:crates/podvm-gate`.
  Then the release.
- `sys::statfs` calls `statfs` with a buffer of `struct statfs64`. On a
  32-bit target (i686, arm) the kernel writes the narrow `struct statfs`
  there, so the values are wrong; the fix calls `statfs64` with the size
  on those targets. It came from podvm as it is.

2026-11-06, partial. The adoption trial of podvm at `b32b19c`
(the patch pod-hostprobe.patch of adoption/podvm, in git at `5535a27`: 50 files, 253 lines in, 8,024
out; 39 files of `crates/`). podvm removes 26 files: 24 of
`PodUtils/podvm:crates/podvm-probe` (each but `lib.rs` and `select.rs` of `src/` and of
`src/sys/`, `src/probes/`, `src/select/tests.rs`, and `tests/`) and
`PodUtils/podvm:crates/podvm-image/{src/exec_probe.rs,tests/space_precheck.rs}`, whose
new `exec_probe.rs` is a call. `podvm-probe` keeps `exit`, `json`,
`report`, `nongoals`, and re-exports `binfmt`, `child`, `identity`,
`interp`, `machine`, `mounts`, `probes`, `supervise`, `sys`, `verdict`,
`writable`, `Findings` and `Settings` of the crate, so each other crate
of podvm keeps its `podvm_probe::X` paths. Its `select.rs` re-exports
`pod_hostprobe::select` and keeps `BANNER_ROWS`, `banner_cell` and the
test of the banner cell. Its `lib.rs` gives `settings()`
(`--probe-child`, `podvm`, `Some("$PODVM_STORE")`), `candidates()`
(`PODVM_STORE`, then `writable::VARIABLES`), `interpreter()` (the
variables of the process), `confinement_key(&id)`, `run()` and
`run_child(name)` (a name that is not a probe keeps podvm's message on
stderr and 2; else the line goes to stdout). `podvm-image`'s `space.rs`
and `exec_probe.rs` call the crate with podvm's settings and map a
`Failure` to podvm's errors: an I/O cause to `Io` (its kind and path),
`Class::Unavailable` to `NoSpace`, the rest to `Store`. Each podcrates
tag moves to `v0.6.0`. Changed in podvm besides: the plant pins of the
three moved test files (`podvm-gate`), the `Rung` line of
`document-state`, the rows of `PodUtils/podvm:docs/runtime-state.md` (`linux-raw-sys`
leaves, `pod-hostprobe` comes), and 58 citations of the moved files in
`TODO/`, `experiments/260-multiarch.sh` and
`PodUtils/podvm:vendor/userland-execve`,
which name `pod_hostprobe::MODULE` (the record gate refuses a path that
git does not track). No test or fixture of podvm pins `podvm-probe/1`.
New tests in podvm: the settings, the order of the candidates, the
mapping of each class and of an I/O failure; the other tests of the moved
files are the crate's. The `.run` runs the tests of each user of
`podvm-probe`, store_gates (the exec probe and the noexec refusal that
names `PODVM_STORE`), the probe children through the binary (`podvm
probe --rows`: 66 rows, 54 ok, 9 denied, 3 skipped, none "the child for";
`--probe-child` speaks `pod-hostprobe/1`), clippy, rustfmt, the
runtime-state rows, the record gate, the toolchains and the static
`node` and `podvm`. It skips `abi::tests::resolve_past_a_denied_listing`
of podvm-enter: it runs the test binary as nobody, which cannot read a
target directory under a home of mode 0700. Each step passed. podvm took the crate in podvm `8899c2e` (PodUtils/podvm@T-1681, PodUtils/podvm#210) at
`v0.6.0` (release 42261756998): 26 files of `podvm-probe` left podvm, and
the `SOURCES` of the crate has its `taken` line, so
`scripts/check-sources.py` reads no change for `pod-hostprobe`. `v0.7.0`
gives podvm's glue `Failure::io_cause` and `Class::NotFound` (T-081).

# T-056: `pod-oci`: the OCI registry client of podvm

**Source:** `docs/design.md`, section 4 (M6); the owner, 2026-11-06.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The owner, 2026-11-06: each generic crate of podvm moves to podcrates.
Source: `PodUtils/podvm:crates/podvm-image` (the part that is generic; the content store stays).

## Premise

- Read: `PodUtils/podvm:crates/podvm-image` at podvm `main` `6cd3442`
  (`docs/research/podvm/m6-imports.md`, "Current files").

## Approach

The procedure of `docs/design.md`, section 8: import, edition, adapt,
tests, README with the adoption map of podvm, the trial of podvm.

## Prove

```sh
cargo test -p pod-oci
```

## Start condition

podvm gave the commit of its rename from `podbox-*` to `podvm-*` (PodUtils/podvm#194), and T-055 is done.

## Done

2026-11-10. Commits `94b44ea` (the import of 24 files of podvm
at `6cd3442`, with `SOURCES`), `7bb8637` (the adaptation and the tests),
`3a7193f` (README, C38), `dde816c` (the trial, the record) and `6e45a5f`
(the trial on podvm `cb57d4b`).

- Imported: `reference`, `digest`, `oci` (as `spec`), `platform`,
  `credentials` and its tests, `registry` and `registry/{http,wire,tests}`,
  `error`, `transport`, `pull` and `pull/{run,tests}`, `layout`, `tls` (as
  `trust`), `net`, `lib`, `tests/registry_fixture.rs`,
  `tests/proxy_pull.rs` and `tests/common` of
  `PodUtils/podvm:crates/podvm-image`. Of `error`, `transport`, `pull`,
  `pull/run`, `layout`, `tls`, `net` and `lib` a part stays in podvm;
  `layout/tests.rs` stays whole. The crate has 4,990 lines in 25 `.rs`
  files, each under 500. pod-core gets `Stage::Registry`.
- Tests: 89 unit tests (the 78 of the moved parts, each with its name,
  and 11 new) and 6 integration tests (`registry_fixture` 1, `proxy_pull`
  2, `client` 3, new). The same 95 pass as i686 musl binaries.
- The trial of podvm at `cb57d4b`, after its take of `pod-supervise`
  (`pod-oci.patch` of `v0.10.0`: 33 files, 260 lines in, 4,046 out;
  the imported files are the same as at `6cd3442`): `podvm-image` keeps
  the store and podvm's glue (`registry::client`, `transport::resolve`,
  `platform::wanted`, the credential paths, `tls` over `pod_oci::trust`,
  `Store` as `Blobs`, `Error::Image` with `From<Failure>`); 7 files leave
  podvm; the citations of the moved files name `pod-oci`; each tag moves
  to `v0.10.0`. The patch applies alone. It shares the manifests,
  `PodUtils/podvm:docs/runtime-state.md` and `PodUtils/podvm:TODO/gate.md`
  with the patches of `pod-guest` and `pod-enter`, and
  `PodUtils/podvm:TODO/cli.md` and two files of
  `PodUtils/podvm:crates/podvm/src` with `pod-enter`; after both, a 3-way
  apply conflicts only in the tag lines, the `pod-*` rows and two
  citation lines (`pod-oci.run` names each). Each step of `sh
  scripts/adoption.sh podvm pod-oci` passed: podvm-image 88 tests,
  podvm-extract 47, podvm-complete 53, podvm-supervise 8,
  `podvm --bin` 255, `store_gates` 4, `qol` 8, `curated_refusals` 6,
  clippy, rustfmt, the runtime-state rows, podvm's record gate, the
  toolchains, and the static `podvm` for x86_64 musl.
- Checks: `sh scripts/agent/check.sh` (fmt, clippy, doc, record, size,
  paths, static, test), `check-sources.py` (23 files, 0 changes),
  `check-probe.py`, `secrets_like.py` on the patch (no line).

- Released in `v0.10.0` (`b21c193`, release 42742043211). podvm took the
  patch at `20ea781` (PodUtils/podvm#223): the 3-way apply conflicted only
  where `pod-oci.run` said, and each step of the `.run` passed there. The
  `taken` line is in `crates/pod-oci/SOURCES`, and the trial of pod-oci
  ends.
- A live pull from a public registry is T-142.

# T-057: `pod-extract`: the rootless apply of a layer

**Source:** `docs/design.md`, section 4 (M6); the owner, 2026-11-06.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The owner, 2026-11-06: each generic crate of podvm moves to podcrates.
Source: `PodUtils/podvm:crates/podvm-extract`.

## Premise

- Read: podvm `e8e5beb` (its `main` on the day of the import):
  `PodUtils/podvm:crates/podvm-extract/src` (12 files); its callers in
  `PodUtils/podvm:crates/podvm/src` and
  `PodUtils/podvm:crates/podvm-complete/src/write`; the plan of
  `docs/research/podvm/m6-imports.md`, section 3 and "Current files".
  podvm's `main` then moved to `2616bd7` (the takes of `pod-guest` and
  `pod-enter`) with no change in `PodUtils/podvm:crates/podvm-extract`; the
  trial reads `2616bd7`.
- Measured: the tests of the crate on this host as x86_64 and i686 musl
  binaries, and as aarch64, armv7 and powerpc64le musl binaries under QEMU
  user mode (no `openat2` there: each extraction test runs the
  `O_NOFOLLOW` walk); the trial of podvm; the static `podvm` for
  `x86_64-unknown-linux-musl`.
- Found: a whiteout `.wh...` at the root of a layer removed the entries of
  the directory above the destination in podvm's code (its name `..` had no
  check), and `../.wh.x` escaped through the walk.

## Approach

The procedure of `docs/design.md`, section 8: import, edition, adapt,
tests, README with the adoption map of podvm, the trial of podvm.

## Decision

Calls of the import, each with its reason (`docs/decisions.md`, C39):

- The cut: the crate takes all of `PodUtils/podvm:crates/podvm-extract` but
  `paths(store, digest)` and the glue over the `Store` of podvm-image.
- The caller gives each layer as a `Layer` (digest, media type, size, blob
  path) and the place as a `Place`, so the crate takes no OCI type and does
  not depend on `pod-oci`.
- `Settings`: the settings of `pod-hostprobe` for the space message, the
  headroom, the `Report`; the line of each layer is the event
  `extract.layer`.
- Failures are `pod_core::Failure` at `Stage::Host`, with the typed causes
  `Refused` and `Mismatch`.
- The `openat2` probe keeps one answer for each process.
- A whiteout gets the lexical check of each entry; a whiteout of `.` or
  `..` refuses the layer.

## Prove

```sh
cargo test -p pod-extract
python3 -I scripts/check-sources.py --clone PodUtils/podvm=PODVM_CHECKOUT pod-extract
sh scripts/adoption.sh podvm pod-extract
cargo zigbuild --release --target x86_64-unknown-linux-musl -p static-probe
sh scripts/check-static.sh target/x86_64-unknown-linux-musl/release/static-probe
```

## Start condition

podvm gave the commit of its rename from `podbox-*` to `podvm-*` (PodUtils/podvm#194), and T-055 is done.

## Done

2026-11-10. Commits `f940f32` (the import of 12 files of podvm at
`e8e5beb`, with `SOURCES`), `98a70ed` (the adaptation and the tests),
`a40d45a` (the check of whiteouts), `eede16e` (README, the static probe,
C39) and the commit of the trial and this record.

- Imported: the 12 files of `PodUtils/podvm:crates/podvm-extract/src`. Of
  `lib.rs` a part stays in podvm (`paths` and the glue over its `Store`).
  The crate has 2,771 lines in 13 `.rs` files, each under 500.
  `pod_hostprobe::sys` gets `EIO`, `E2BIG`, `ENOTDIR`, `EISDIR` and
  `ELOOP`.
- Tests: 50 unit tests: each of the 47 of podvm with its name, and 3 new
  (`each_layer_gives_one_event_to_the_caller`,
  `a_whiteout_of_dotdot_removes_nothing_outside_the_destination`,
  `a_whiteout_under_dotdot_is_refused`; the last two fail on the code
  before `a40d45a`). The same 50 pass as i686 musl binaries, and under
  QEMU as aarch64, armv7 and powerpc64le musl binaries (the `openat2` test
  skips under the emulator).
- The trial of podvm at `2616bd7` (`pod-extract.patch` of `v0.11.0`: 27
  files, 127 lines in, 2,977 out; `pod-extract.commit`):
  `PodUtils/podvm:crates/podvm-extract` keeps podvm's glue (`paths`,
  `extract` over the `Store`, `is_extracted`, `remove_extracted`, an
  `Error` of the extraction and of the store) and re-exports the crate; 10
  files leave podvm; the citations of the moved files name `pod-extract`;
  each tag moves to `v0.10.0`. The patch applies alone; after
  `pod-oci.patch`, a 3-way apply conflicts in four files
  (`pod-extract.run` names each), and the workspace with both passes
  clippy, the tests of podvm-extract and podvm-complete and podvm's
  path-safety experiment. Each step of `sh scripts/adoption.sh podvm
  pod-extract` passed: podvm-extract 1 test, podvm-complete 53,
  podvm-enter, podvm-windows and podvm-supervise 15, `podvm --bin` 266,
  `store_gates` 4, `detached_stdio` 3, `curated_refusals` 6, clippy,
  rustfmt, the path-safety experiment (A to F), the runtime-state rows,
  podvm's record gate, the toolchains, and the static `podvm` for x86_64
  musl.
- Checks: `sh scripts/agent/check.sh` (fmt, clippy, doc, record, size,
  paths, static, test), `check-sources.py` (12 files, 0 changes),
  `secrets_like.py` on the patch (no line).

Released in `v0.11.0` (`c660aca`, release 42755226074). podvm took the
patch at `0682c0c` (PodUtils/podvm#225; with `--3way` at podvm `72523d7`,
no conflict; each line of the `.run`, `cargo test --workspace` and podvm's
gate passed there). The `taken` line is in `crates/pod-extract/SOURCES`, and
the trial of pod-extract ends.

# T-058: `pod-rootfs`: the completion of a root file system

**Source:** `docs/design.md`, section 4 (M6); the owner, 2026-11-06.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The owner, 2026-11-06: each generic crate of podvm moves to podcrates.
Source: `PodUtils/podvm:crates/podvm-complete`.

## Premise

- Read: podvm `2616bd7` (its `main` on the day of the import):
  `PodUtils/podvm:crates/podvm-complete/src` (14 files); its callers in
  `PodUtils/podvm:crates/podvm/src` (`complete.rs`, `complete/strict.rs`,
  `run/prepare.rs`) and podvm's gate (the pin `32d write`); the plan of
  `docs/research/podvm/m6-imports.md`, section 4 and "Current files".
- Measured: the tests of the crate on this host as x86_64 (as root) and
  i686 musl binaries, and as aarch64, armv7, powerpc64le and riscv64 musl
  binaries under QEMU user mode (no `openat2` there: each test that needs
  `RESOLVE_IN_ROOT` stops with a skip line); the trial of podvm; the
  static `podvm` for `x86_64-unknown-linux-musl`.
- Found: eleven defects of podvm's code (the README of the crate and the
  Done section list them), among them a removal and a creation of links
  on the host through a `dev` that is a symlink out of the root, and a
  stop for ever on a fifo of the image.

## Approach

The procedure of `docs/design.md`, section 8: import, edition, adapt,
tests, README with the adoption map of podvm, the trial of podvm.

## Decision

`docs/decisions.md`, C40: the crate takes the completion; podvm keeps its
flags, the record ids, the banner, the JSON and the HTTPS request of the
mirror probe; the names, the host bundle, the files of the host and the
probe come from the caller.

## Prove

```sh
cargo test -p pod-rootfs
python3 -I scripts/check-sources.py --clone PodUtils/podvm=PODVM_CHECKOUT pod-rootfs
sh scripts/adoption.sh podvm pod-rootfs
cargo zigbuild --release --target x86_64-unknown-linux-musl -p static-probe
sh scripts/check-static.sh target/x86_64-unknown-linux-musl/release/static-probe
```

## Start condition

podvm gave the commit of its rename from `podbox-*` to `podvm-*` (PodUtils/podvm#194), and T-055 is done.

## Done

2026-11-10. Commits `50c9eda` (the import of 14 files of podvm at
`2616bd7`, with `SOURCES`), `a316661` (the adaptation, the eleven fixes
and the tests), `07b043f` (README, `IDS`, the static probe, C40),
`019b897` (the trial) and the commit of this record.

- Imported: the 14 files of `PodUtils/podvm:crates/podvm-complete/src`.
  Of `lib.rs` a part stays in podvm (`Options`, the banner, the JSON); the
  HTTPS request of `reach.rs` stays in podvm. The crate has 4,347 lines in
  20 `.rs` files, each under 500. `pod_hostprobe::sys` gets `O_NONBLOCK`
  (0o200 on mips) and `S_IFIFO`, with a test.
- Fixed, each with a test that fails on a plant of podvm's line: the
  removal of a device link and the `/dev` links through a host path (a
  `dev -> /dir` removed and made files in a host directory); a read of a
  fifo of the image that waited for ever; a device node on a `nodev` file
  system that did not open (a root-only test); no rehash step for a grown
  host bundle; the C library of armv7, i686, riscv64, powerpc64le, s390x
  and loongarch64 read as `unknown`; `passwd`, `group` and
  `nsswitch.conf` behind a link inside the root replaced by the minimal
  files; a user part or an address in another form at the mirror probe
  (a loopback source was changed); a line end in an added host or the
  container name; a mount point with a space; the bytes of a CA bundle
  that are not UTF-8; a mode change by name (a race).
- Tests: 74 unit tests: 52 of the 53 of podvm with their names (the
  banner test stays in podvm), and 22 new. The same 74 pass as an i686
  musl binary, and under QEMU as aarch64, armv7, powerpc64le and riscv64
  musl binaries (51 skip there, as the emulator has no `openat2`).
- The trial of podvm at `2616bd7` (`pod-rootfs.patch` of `v0.11.0`: 34
  files, 227 lines in, 4,449 out; `pod-rootfs.commit`):
  `PodUtils/podvm:crates/podvm-complete` keeps podvm's glue (`Options`,
  `names()` with the values of earlier releases, `entry(id)`, `Fixup`,
  `Step`, `Report` with `banner`, `degradations`, `json`, `settings`, and
  `reach::probe` over `podvm_image::net`); 13 files leave podvm; the
  gate's pin of the moved write test goes; the citations of the moved
  files name `pod-rootfs`; each tag moves to `v0.11.0`. The patch applies
  alone; after `pod-oci.patch` and `pod-extract.patch`, a 3-way apply
  conflicts in seven files (`pod-rootfs.run` names the resolution), and
  the workspace with the three passes clippy, the tests of
  podvm-complete, podvm-extract and the podvm binary, the rows and
  podvm's gate. Each step of `sh scripts/adoption.sh podvm pod-rootfs`
  passed: podvm-complete 4 tests, `podvm --bin` 266, `store_gates` 4,
  `detached_stdio` 3, `curated_refusals` 6, clippy, rustfmt, the
  runtime-state rows, podvm's record gate, the toolchains, and the static
  `podvm` for x86_64 musl. podvm's experiment 85 (the completion escape)
  needs a pull from public.ecr.aws, which gave HTTP 429 here; it is not a
  step.
- Checks: `sh scripts/agent/check.sh` on `main` with T-139 (fmt, clippy,
  doc, record, size, paths, static, test: each 0), `check-sources.py` (14
  files, 0 changes), `secrets_like.py` on the patch (no line). The trial
  passed again on `main` `81439a8`.

Released in `v0.11.0` (`c660aca`, release 42755226074). podvm took the
patch at `0682c0c` (PodUtils/podvm#225; with `--3way` at podvm `72523d7`,
no conflict; each line of the `.run`, `cargo test --workspace` and podvm's
gate passed there). The `taken` line is in `crates/pod-rootfs/SOURCES`, and
the trial of pod-rootfs ends.

# T-059: `pod-enter`: the entry of a payload

**Source:** `docs/design.md`, section 4 (M6); the owner, 2026-11-06.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The owner, 2026-11-06: each generic crate of podvm moves to podcrates.
Source: `PodUtils/podvm:crates/podvm-enter`.

## Premise

- Read: podvm `6cd3442` (its `main`): `PodUtils/podvm:crates/podvm-enter/src`
  (27 files) and `tests/tty_refusal.rs`, with the memfd probe that
  executes a trampoline and the link set of the interposer (podvm's
  commits after `0249527`); its callers in `PodUtils/podvm:crates/podvm/src`
  and `PodUtils/podvm:crates/podvm-supervise/src/launcher`; the plan of
  `docs/research/podvm/m6-imports.md`, section 5 and "Current files".
  `PodUtils/podvm:crates/podvm-enter` changed between `27ae993` (the
  commit of `adoption/podvm/commit`) and `6cd3442`, so the trial read
  `6cd3442`. The trial reads podvm `main` at `cb57d4b` now (T-136).
- Measured: the tests of the crate on this host as x86_64 and as i686
  musl binaries; the trial of podvm at `6cd3442`; the static `podvm` for
  `x86_64-unknown-linux-musl`.
- Not measured here: an entry over a real FUSE session (no host here
  holds `/dev/fuse` and grants the mount), the cover of ptmx (this host
  refuses the maps of the user namespace that the test needs).

## Approach

The procedure of `docs/design.md`, section 8: import, edition, adapt,
tests, README with the adoption map of podvm, the trial of podvm.

## Decision

Calls of the import, each with its reason (`docs/decisions.md`, C37):

- The cut: the crate takes all of `PodUtils/podvm:crates/podvm-enter` but the
  re-export of docker's codes of `podvm-probe`. podvm keeps 125 and
  `GUEST_EXE_VAR`, which the crate does not use.
- `Names`: the mode request and the active mode variables, the cache
  variable, the variable of the path maps, the two device variables, the
  cache marker, the memfd label and the word at the start of a line.
  `Plan` carries them; each function that writes or names a variable
  takes `&Names`. The crate reads no variable.
- `Error::Runtime(pod_core::Failure)` at `Stage::Host`, with a class from
  the errno; `CannotInvoke` and `NotFound` stay variants, with 126 and 127
  in `status`; `code_or` takes the caller's code of a runtime failure.
- The memfd probe keeps one answer for each process.
- The ELF reader checks each offset, for a hostile image and for a
  32-bit target.
- `PodUtils/podvm:crates/podvm-enter` stays in podvm as the glue:
  `NAMES`, `runtime`, the trait `ExitCode`, and each function that takes
  the names with its podvm signature.

## Prove

```sh
cargo test -p pod-enter
python3 -I scripts/check-sources.py --clone PodUtils/podvm=PODVM_CHECKOUT pod-enter
sh scripts/adoption.sh podvm pod-enter
cargo zigbuild --release --target x86_64-unknown-linux-musl -p static-probe
sh scripts/check-static.sh target/x86_64-unknown-linux-musl/release/static-probe
```

## Start condition

podvm gave the commit of its rename from `podbox-*` to `podvm-*` (PodUtils/podvm#194), and T-055 is done.

## Done

2026-11-09, partial. Commits `bccf3f7` (the import of 28 files of podvm
at `6cd3442`, with `SOURCES`), `ef7c76f` (the adaptation and the tests),
`c8ce099` (README, C37), `1fe6114` (the trial, the record) and `2a3c82a`
(the doc links).

- Imported: the 27 files of `PodUtils/podvm:crates/podvm-enter/src` and
  `tests/tty_refusal.rs`. Of `lib.rs` a part stays in podvm (the
  re-export of docker's codes). The crate has 8,025 lines in 35 `.rs`
  files, each under 500.
- Tests: 136 unit tests and 2 integration tests: each of the 137 of
  podvm with its name, and 1 new (`a_hostile_offset_is_a_refusal_and_not_a_panic`:
  on the old code it fails with "capacity overflow"). The same pass as
  i686 musl binaries (135 unit tests; the trampoline test is for x86_64
  and aarch64). `need_root!` joins `pod-testkit`.
- The trial of podvm at `6cd3442` (`pod-enter.patch` of `v0.9.0`: 52
  files, 258 lines in, 9,101 out; it does not need the patches of
  `pod-supervise` and `pod-guest`): `PodUtils/podvm:crates/podvm-enter`
  keeps podvm's glue and re-exports the crate; 27 files leave podvm; each
  `Plan` gets `names: NAMES`; a runtime error of podvm is
  `podvm_enter::runtime`; the gate loses the pin of `tty_refusal`;
  document-state names `Mode` in `pod-enter`; the citations of the moved
  files name `pod-enter`; each tag moves to `v0.9.0`. Each step of `sh scripts/adoption.sh
  podvm pod-enter` passed: podvm-enter 2 tests, podvm-supervise 15,
  `podvm --bin` 255, `store_gates` 4, `detached_stdio` 3, `qol` 8,
  `curated_refusals` 6, clippy, rustfmt, the runtime-state rows, podvm's
  record gate (305 entries), the toolchains, and the static `podvm` for
  x86_64 musl.
- Checks: `sh scripts/agent/check.sh` (fmt, clippy, doc, record, size,
  static, test), `check-sources.py` (28 files, 0 changes),
  `secrets_like.py` on the patch (no line).
- Found: `SYS_GETUID` and `SYS_GETGID` of `pod-hostprobe` are the 16-bit
  calls on i686 and arm; the FUSE mount of this crate and
  `identity::read` use them (a task outside T-059).

Remains:

- The release `v0.9.0`, then podvm's take of the patch. After the
  patches of `pod-supervise` and `pod-guest`, the tag lines and the
  `pod-*` rows of `PodUtils/podvm:docs/runtime-state.md` of this patch
  need a merge.
  Then the `taken` line in `SOURCES`.
- An entry over a real FUSE session, on a host with `/dev/fuse` and a
  granted mount.

podvm took the crate in podvm `423e817` (PodUtils/podvm#220): it applied
`pod-guest.patch` and then `pod-enter.patch` of `v0.9.0` at podvm `e37decf`
with `git apply --3way`; the code applied clean, three conflicts of
podvm's record were joined by hand; each line of the `.run` exited 0. The
`SOURCES` of the crate has `taken 423e817`; `check-sources.py` reads 28
files, 0 changes. podvm's notes on the crate are T-137.

# T-060: `pod-supervise`: detached payloads

**Source:** `docs/design.md`, section 4 (M6); the owner, 2026-11-06.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The owner, 2026-11-06: each generic crate of podvm moves to podcrates.
Source: `PodUtils/podvm:crates/podvm-supervise`.

## Premise

- Read: podvm `27ae993` (its `main`, with the fix of PodUtils/podvm#215 of
  `063a1ed`): `PodUtils/podvm:crates/podvm-supervise/src` (all but `table/memo.rs`) and the
  `Lock` of `PodUtils/podvm:crates/podvm-image/src/store/files.rs`; the plan of
  `docs/research/podvm/m6-imports.md`, section 6 and "Current files".
- The plan names `pod-enter` as a dependency (the plan and the spawn of
  the launcher). The import does not need it: the entry of the payload is
  a function of the caller, so T-060 does not wait for T-059.
- Measured: the tests of the crate on this host; the trial of podvm at
  `27ae993`; the static `podvm` for `x86_64-unknown-linux-musl`.
- Not measured here: the live clauses of podvm's lifecycle tests (no
  image could be pulled: HTTP 429 of `public.ecr.aws`); CI runs them.

## Approach

The procedure of `docs/design.md`, section 8: import, edition, adapt,
tests, README with the adoption map of podvm, the trial of podvm.

## Decision

Calls of the import, each with its reason (`docs/decisions.md`, C33):

- `launcher::start` takes the entry of the caller: `enter(&Container<X>,
  Launch { pass, log }) -> Result<Payload { pid, keep }, String>` runs in
  the launcher after the lock, the control socket and the stdio of the
  payload, and before `running`. podvm keeps its probe, its plan of
  `podvm-enter`, the image hold, the devices and the memo there. No
  dependency on `pod-enter`.
- A record is `Container<X>`: the fields of the crate, and the fields of
  the caller flattened into the same JSON object (`of`, with `Deref`), so
  that podvm's table file keeps its form. `table::Any` keeps each key.
- `Settings`: `root`, `table_lock` (podvm: the store's own lock, invariant
  I1), `table_key` (podvm: `podvm_containers`), `name_prefix`,
  `list_command`, `failed_code` (docker's 125). The crate reads no
  variable and prints nothing.
- `Lock` of podvm-image moves to `pod_supervise::lock`; `try_acquire_noting`
  gives podvm's PodUtils/podvm@T-0215 instrument its hook at the refusal. The words
  "already holds N locks" stay: an experiment of podvm counts them.
- Each failure is a `pod_core::Failure` at `Stage::Host`; podvm keeps its
  `Error(String)` with `From<Failure>`.
- `tests/lifecycle.rs` has no libtest: the launcher forks from the test
  process, which must have one thread.
- `pod_core::clock::rfc3339` writes the times (the form of podvm's
  `clock::now`).

## Prove

```sh
cargo test -p pod-supervise
python3 -I scripts/check-sources.py --clone PodUtils/podvm=PODVM_CHECKOUT pod-supervise
sh scripts/adoption.sh podvm pod-supervise
cargo zigbuild --release --target x86_64-unknown-linux-musl -p static-probe
sh scripts/check-static.sh target/x86_64-unknown-linux-musl/release/static-probe
```

## Start condition

podvm gave the commit of its rename from `podbox-*` to `podvm-*` (PodUtils/podvm#194), T-055 is done, and podvm fixed its #215 (`stop -t 0`) in `podvm-supervise`.

Met on 2026-11-09: podvm fixed #215 in `063a1ed` (PodUtils/podvm@T-1691,
PodUtils/podvm#218). The import reads podvm `main` at `063a1ed` or later.

## Done

2026-11-09, partial. Commits `8b46a62` (the import of 8 files of podvm at
`27ae993`, with `SOURCES`), `16eb5a1` (the adaptation and the tests),
`2c3863c` (README, C33), and the commit of this Done section (the trial,
(the doc links).

- Imported: 7 files of `PodUtils/podvm:crates/podvm-supervise/src` (all but
  `table/memo.rs`, which stays in podvm) and
  `PodUtils/podvm:crates/podvm-image/src/store/files.rs` (as `src/lock.rs`;
  only `Lock` stays). The crate has 2,292 lines in 11 `.rs` files, each
  under 500.
- Tests: 23 unit tests (13 of podvm with their names; 10 new: the lock,
  the table key, the reconcile, the containment, the verbs,
  `exit_status`), and `tests/lifecycle.rs` (5 steps with real payloads:
  `stop -t 0`, an exit code, a signal, a killed launcher, a failed entry;
  30 runs in a loop passed). The `stop -t 0` step fails on the wait of
  podvm before #215. pod-core: 1 new test (`rfc3339`).
- The trial of podvm at `27ae993` (the patch `pod-supervise.patch`:
  22 files, 353 lines in, 1,718 out): `podvm-supervise` keeps podvm's glue
  (`settings`, `Detail`, the verbs with a `&Store`, the entry of the
  launcher, the memo); `launcher/supervise.rs` leaves podvm; `podvm-image`
  re-exports `pod_supervise::lock::Lock`; each tag moves to `v0.8.0`; six
  citations of podvm's record follow the moved lines. Each step of `sh
  scripts/adoption.sh podvm pod-supervise` passed: podvm-supervise 8 tests,
  podvm-image 146 unit and 15 integration tests, `podvm --bin` 251,
  `store_gates` 4, `detached_stdio` 3, `qol` 8 (their live clauses skipped
  here: HTTP 429 of `public.ecr.aws`), clippy, rustfmt, the runtime-state
  rows, podvm's record gate, the toolchains, and the static `podvm` for
  x86_64 musl. The trial of `pod-hostprobe` leaves `adoption/podvm/`
  (podvm took it at `8899c2e`), and `adoption/podvm/commit` moves to
  `27ae993`.
- Checks: `sh scripts/agent/check.sh` (fmt, clippy, doc, record, size,
  static, test), `check-sources.py` (8 files, 0 changes),
  `secrets_like.py` on the patch (no line).

- Release and take: `v0.8.0` is released. podvm took the patch in `989f35b`
  (PodUtils/podvm#219): each line of the `.run` exited 0. The block of
  podvm in `SOURCES` has `taken 989f35bb7b17aeb9bb84dbd5da8f1df7909e49eb`
  (`check-sources.py`: 8 files, 0 changes), and the trial leaves
  `adoption/podvm/`.

Remains:

- `PodUtils/podvm:crates/podvm-release/src/prove_t0211.rs` mutates the fork and exec
  defences of `Lock` in podvm's source; after the take they are in
  `pod_supervise::lock`. A plant in podcrates for the two defences can
  take that place.

# T-061: `pod-guest`: a disposable QEMU guest

**Source:** `docs/design.md`, section 4 (M6); the owner, 2026-11-06.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The owner, 2026-11-06: each generic crate of podvm moves to podcrates.
Source: `PodUtils/podvm:crates/podvm-windows`.

## Premise

- Read: podvm `6cd3442` (its `main`): `PodUtils/podvm:crates/podvm-windows/src`
  (12 files), its callers in `PodUtils/podvm:crates/podvm/src/windows`
  and `PodUtils/podvm:crates/podvm/src/machine/ssh.rs`; the plan of
  `docs/research/podvm/m6-imports.md`, section 7 and "Current files". The
  files of `PodUtils/podvm:crates/podvm-windows`, `PodUtils/podvm:crates/podvm/src/windows`,
  `Cargo.toml` and `Cargo.lock` are equal at `27ae993`, the commit of
  `adoption/podvm/commit`, so the trial starts there.
- Measured: the tests of the crate on this host; the trial of podvm at
  `27ae993`; the static `podvm` for `x86_64-unknown-linux-musl`.
- Not measured here: a real guest. This host has no `/dev/kvm` and no
  QEMU; the test with a real emulator skips with its reason.

## Approach

The procedure of `docs/design.md`, section 8: import, edition, adapt,
tests, README with the adoption map of podvm, the trial of podvm.

## Decision

Calls of the import, each with its reason (`docs/decisions.md`, C36):

- The cut: the crate takes the boot plan and the accelerator, the overlay
  and the commit of `qemu-img`, the FAT16 mailbox, the `cmd.exe` agent and
  the DOS flavour, QMP and its key table, the spawn in a process group and
  the bounded stop, the per-run directory, and the bounded store of a base
  image from a `Read`. podvm keeps the download (Q3 of the plan),
  `base_cache` of both flavours and `cap_status` (docker's 0 to 124).
- `Settings`: the root and the prefix of the per-run directories, `keep`,
  the marker and the OEM name of the mailbox. The crate reads no
  variable; podvm gives `XDG_RUNTIME_DIR`, `PODVM_WINDOWS_KEEP`,
  `podvm-windows-`, `podvm` (`podvm-dos`) and `PODVM`.
- Each failure is a `pod_core::Failure` at `Stage::Host`. A run at its
  limit carries `Timeout { after, stop }` (`timeout_of`); a refusal of the
  store carries `fetch::Refusal` (`fetch::refusal`).
- `agent::nonce` takes `pod_core::entropy` and fails, not panics.
- The FAT16 reader bounds a chain that the guest wrote.
- `PodUtils/podvm:crates/podvm-windows` stays in podvm as the glue: each function keeps
  its podvm signature and calls the crate with `settings()`.

## Prove

```sh
cargo test -p pod-guest
python3 -I scripts/check-sources.py --clone PodUtils/podvm=PODVM_CHECKOUT pod-guest
sh scripts/adoption.sh podvm pod-guest
cargo zigbuild --release --target x86_64-unknown-linux-musl -p static-probe
sh scripts/check-static.sh target/x86_64-unknown-linux-musl/release/static-probe
```

## Start condition

podvm gave the commit of its rename from `podbox-*` to `podvm-*` (PodUtils/podvm#194).

## Done

2026-11-09, partial. Commits `f09dcd4` (the import of 12 files of podvm
at `6cd3442`, with `SOURCES`), `04193cc` (the adaptation and the tests),
`add7a85` (README, C36), and the commit of this Done section (the trial,
(the doc links).

- Imported: the 12 files of `PodUtils/podvm:crates/podvm-windows/src`. Of
  `lib.rs` and `scratch.rs` a part stays in podvm (`base_cache`,
  `cap_status`). The crate has 3,171 lines in 13 `.rs` files, each under
  500.
- Tests: 65 unit tests: 58 of the 60 of podvm with their names (the tests
  of the caches and of docker's range stay in podvm); 7 new: the OEM name,
  a chain that the guest broke (it panics on the bounds of podvm), a dry
  random source, a key for each printable character, the name and mode of
  a per-run directory, a line with no key, and a real emulator with QMP
  (it skips here: no `qemu-system-x86_64`).
- The trial of podvm at `27ae993` (`pod-guest.patch` of `v0.9.0`: 21
  files, 252 lines in, 3,411 out; it applies at `6cd3442` too):
  `podvm-windows` keeps podvm's glue (`settings()`, the functions with
  their podvm signatures, `RunGuard`, `base_cache`, `dos::base_cache`,
  `dos::stage` with `podvm-dos`, `cap_status`) and re-exports the crate;
  10 files leave podvm; `PodUtils/podvm:crates/podvm/src/windows` reads a timeout with
  `timeout_of` and a failed nonce as a runtime error; each tag moves to
  `v0.9.0`; the citations of PodUtils/podvm@T-1641 and the code map
  follow. Each step of `sh scripts/adoption.sh podvm pod-guest` passed:
  podvm-windows 4 tests, `podvm --bin` 251, clippy, rustfmt, the
  runtime-state rows, podvm's record gate (305 entries), the toolchains,
  and the static `podvm` for x86_64 musl.
- Checks: `sh scripts/agent/check.sh` (fmt, clippy, doc, record, size,
  static, test), `check-sources.py` (12 files, 0 changes),
  `secrets_like.py` on the patch (no line).

Remains:

- The release `v0.9.0`, then podvm's take of the patch (after the patch of
  `pod-supervise`: the tag lines then move from `v0.8.0`), and its
  `taken` line in `SOURCES`.
- A run of a real guest under KVM or TCG in CI, where QEMU and a base
  image are present.

podvm took the crate in podvm `423e817` (PodUtils/podvm#220), after the
patch of `pod-enter`'s neighbour `pod-guest.patch` applied clean at podvm
`e37decf`; each line of the `.run` exited 0. The `SOURCES` of the crate has
`taken 423e817`; `check-sources.py` reads 12 files, 0 changes. The run of a
real guest in CI is T-138.

# T-062: The studies of the crates of the widened scope of podvm

**Source:** `docs/design.md`, section 4 (M7); the owner, 2026-11-06.
**Category:** research
**Milestone:** M7
**Priority:** P3
**Effort:** L
**Status:** open

## Problem

The owner: "podvm will make everything that sand-net does, but without
root, in the environment we target". `pod-microvm`, `pod-sud`,
`pod-confine`, `pod-netlab`, `pod-pcap` and `pod-sandprobe` need a study
each: the API, the C on each target, the static link, the sources.

## Premise

- Read: the topics PodUtils/podvm#166 to PodUtils/podvm#189 and their
  index PodUtils/podvm#193.
- podrunner is a consumer (PodUtils/podvm#227 section 2.7). The `microvm` unit kind of podrunner waits for `pod-microvm` or for PodUtils/podvm@T-1656. The design review asks the owner (DR-5) for a stopgap driver in podrunner.

## Approach

One study for each crate, as the studies of M4; each gives the entry of
its crate.

## Prove

```sh
cargo todo check
```

## Start condition

The crates of M6 are released.

## Correction

2026-11-11: the study of `pod-confine` went into T-108 with the crate, as
its Problem says; T-108 is done. The other five studies stay here.

2026-11-12: the study of `pod-netlab` went into T-207 with the crate
(calls C145 to C149); its rest is T-345 to T-349. The other four studies
stay here.

# T-072: `pod-hostprobe`: `sys::statfs` gives wrong values on 32-bit targets

**Source:** the import of `pod-hostprobe` (T-055, `cbb0525`).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`sys::statfs` calls the system call `statfs` with a buffer of the shape of
`statfs64`. On a 32-bit target (i686, arm) the kernel writes the narrow
`statfs` there, so the sizes and the counts that the probes read are wrong.
The fault came with the source (`PodUtils/podvm:crates/podvm-probe/src/sys/fs.rs`).

## Premise

- Read: `crates/pod-hostprobe/src/sys/fs.rs` and `sys/arch.rs`.

## Approach

On the 32-bit targets, call `statfs64` with the size of the buffer, as the
kernel asks; a test checks the block size and the counts of a known
directory against `df`'s view of the same file system. podvm gets the fix
as a COORD issue (the file is frozen in podvm).

## Prove

```sh
cargo test -p pod-hostprobe --lib sys
cargo zigbuild --tests -p pod-hostprobe --lib --target i686-unknown-linux-musl  # then run the test binary
```

## Done

2026-11-06. On a 32-bit target `sys::statfs` calls `statfs64` with the size
of the buffer (`SYS_STATFS64`); a 64-bit target keeps `statfs`, whose struct
is the wide one. `statfs_reads_the_wide_struct_on_each_width`, run as an
i686 musl binary on this host: without the change it failed with
`f_ffree 17729625001984, f_files 1097445294077`; with it, it passes, and on
x86_64 too. clippy is clean for x86_64, i686 and armv7.

# T-080: `pod-hostprobe`: a failed system call reads as a success on a 32-bit target

**Source:** the nightly run 42242987001 at `68a714b` (job `cross (i686-unknown-linux-musl)`).
**Category:** defect
**Milestone:** M6
**Priority:** P0
**Effort:** S
**Status:** done

## Problem

`a_negative_return_decodes_as_the_errno_and_not_as_a_value` failed on
i686: `close(-1)` gave `Ok(4294967287)`, not `Err(EBADF)`. Each failed
system call read as a success, so the tests of `space`, `writable` and
`tests/children.rs` failed too. The fault came with the source
(`PodUtils/podvm:crates/podvm-probe/src/sys/raw.rs`).

## Premise

- Read: `syscall6` casts the `usize` of `syscalls::raw::syscall6` to `i64`;
  on a 32-bit target that cast keeps the 32-bit word positive, and `split`
  finds no value in `-4095..=-1`.

## Approach

The cast goes through `isize`, which keeps the sign of the 32-bit word.

## Prove

```sh
cargo zigbuild --tests -p pod-hostprobe --target i686-unknown-linux-musl  # then run each test binary
```

## Done

2026-11-06. On this host, as i686 musl binaries: the unit tests 93
passed, `space_precheck` 2, `namespace` 3, `namespace_base` 5, and
`children` (66 rows: 53 ok, 10 denied, 3 skipped); before the change the
nightly's job failed as above. clippy is clean for x86_64 and i686. podvm
has the same fault in its frozen `PodUtils/podvm:crates/podvm-probe/src/sys/raw.rs`.

# T-107: `pod-hostprobe`: a JSON report with a published schema (GitHub #35)

**Source:** GitHub #35 (A-V-10, A-X-25)
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A-V-10 and A-X-25 need a stable JSON of the host probe: the `caps` of cfb (Landlock, seccomp, userns,
memfd, SUD, `openat2`, `/dev/kvm`, `/dev/fuse`, `/dev/net/tun`, cgroup).

## Premise

- Read: `crates/pod-hostprobe/src/` and the asks.
- Not measured: the JSON.
- podrunner is a consumer (PodUtils/podvm#227 section 2.7). The host qualification that the design review (DR-15) gives to `pod doctor` comes from this report, and `podrunner doctor` reads it. The podvm driver reads `podvm probe --json`.
- podswarm is a consumer (GitHub #82, podswarm P-5, read 2026-11-13): it asks for `report(&Findings) -> serde_json::Value` that validates against the schema of this entry, released with each tag. Its map to capabilities and its cache across runs are T-443; its new rows are T-444.
- The first part is done (T-485, 2026-11-13, commit `5a2b5fd`): the module `report` of the feature `report` writes `Findings` and `Selection` as a JSON object with the number `schema` (1), and reads it back (calls C242, C243; the README of the crate, "The report"). The JSON Schema file in `schemas/`, the value `unknown` and the form that podswarm asks for go on that object.

## Approach

Serde types behind a feature. A `schema` field. A JSON Schema file in `schemas/`. The value `unknown` where
a filter answers `EPERM`.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
```

## Done

2026-11-14, commit `af39707` (the first part: T-485, commit `5a2b5fd`).
`schemas/hostprobe-report.v1.schema.json` (JSON Schema 2020-12) is the
schema of the object of `report::write`, generated from its wire types
by schemars (calls C308, C309). The feature `schema` (`report` and
schemars, in `scripts/check-probe.py` ALLOWED: no binary carries it)
gives `report::schema()` and `report::SCHEMA_ID`, so podvm validates
`probe --json` against the schema of the tag with no copy
(PodUtils/podvm#239). The `$id` names the version `v1`, and the field
`schema` of the report is the constant 1. A verdict, a rung and a row
name are an `enum` of the words of the crate; a `denied` row or write
probe needs an integer `errno`; an object has no other field. A row name
that comes two times fails `read` only. No word `unknown` in the report:
a row keeps its verdict and its errno (a filter's `EPERM` is `denied`
with errno 1), and `unknown` is a value of a capability of T-443; the
form `report(&Findings) -> serde_json::Value` of podswarm goes with T-443
(call C309, the ruling "podswarm").

Tests (`cargo test -p pod-hostprobe --all-features`): the file equals the
schema of the types; the `$id` names the version that the report
carries; `tests/examples/report/` has 2 valid and 10 invalid reports, and
each gets the same verdict from `read` and from boon (the reason of each
in `tests/examples/expect.json`); the object of `write` on the fixture of
the module validates. The plants `hostprobe-schema-any-verdict` (a
verdict of any string) and `hostprobe-schema-denial-unchecked` (no
`errno` for a denial) fail the test of the examples.

# T-108: `pod-confine`: Landlock, a seccomp deny filter, no_new_privs and rlimits from one profile (GitHub #35)

**Source:** GitHub #35 (A-V-01); PodUtils/podvm#259 (podvm's ask, PodUtils/podvm@T-1658, issue 170)
**Category:** feature
**Milestone:** M7
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A-V-01 is P0 for cfb. `pod-confine` waits for the study of T-062 after M6. The study and the crate go in
one entry.

## Premise

- Read: the ask of A-V-01; `PodUtils/podnet:crates/podnet-netns/src/seccomp.rs` builds a seccomp filter
  (user notification, not a deny list).
- Not measured: Landlock on the targets.
- podrunner is a consumer (PodUtils/podvm#227 section 2.7). It needs a proof string for a capability record with `boundary: confined`. Without `confined`, `trusted` jobs run only if the owner answers yes to DR-4.

- podvm's ask (PodUtils/podvm#259): `Spec` (Landlock read, write and
  execute paths as access sets of each path; TCP connect and bind ports,
  ABI 4 or later; a seccomp deny list); `probe() -> Option<u32>` (the ABI
  of `landlock_create_ruleset(NULL, 0, LANDLOCK_CREATE_RULESET_VERSION)`,
  and whether a nested ruleset loads under the host's policy);
  `apply(&Spec)`: `PR_SET_NO_NEW_PRIVS`, the ruleset,
  `landlock_restrict_self`, then a seccomp filter in mode 2, with a
  default deny list (the namespace, mount, ptrace, keyctl, bpf,
  `perf_event_open`, `kexec_*`, module and `*_handle_at` calls) and
  `EPERM`; no allocation in `apply` (it runs in the child after `fork`);
  an error names the call and the errno; where Landlock is absent, `apply`
  refuses. In `pod-enter`: `Plan.confine: Option<pod_confine::Spec>`,
  applied in the child after the limits and `no_new_privs`, before the
  exec; a spec of the chroot rung names guest paths, one of the userland
  rung host paths. Its proof: experiment 414 (`cat /etc/hostname` EACCES
  outside the read list; a connect to 22 EACCES, 443 passes;
  `NoNewPrivs 1`, `Seccomp 2`). The host of 2026-11-11 (Linux 6.18)
  answers ABI 7.
- `pod-enter` already sets the rlimits and `no_new_privs` in the child
  (T-176): `pod-confine` adds no rlimit.

## Approach

The study, then the crate: Landlock ABI 3 or newer for file rules and ABI 4 or newer for TCP rules, a
seccomp deny filter of the list of A-V-01 and of podvm's ask, `no_new_privs`, the `Spec` of podvm's ask (a profile file of the consumer maps to it), and `Plan.confine` of `pod-enter`. The crate refuses by
name where Landlock is absent. The filter builder of podnet is a source.

## Decision

Call C57 (`docs/decisions.md`): `Plan.confine` is an
`Option<pod_confine::Spec>`, compiled by the entry before the banner and
the fork. On each rung with a chroot the paths are guest paths, opened
under the root descriptor with `openat2(RESOLVE_IN_ROOT)`; on the entry
with no chroot they are host paths. A rule holds the inode, so the open
before the fork names the file that the payload sees after the root
change, and the child only issues system calls on prepared data. The
crate refuses an ABI under 3 (no confinement of `truncate(2)`).

## Prove

```sh
cargo test -p pod-confine --all-features
cargo test -p pod-enter --all-features --test confine
```

## Correction

2026-11-11. A rule opened before the fork does not cover a mount that
the child makes on its path: Landlock does not read a rule on the
directory under a mount point. On the namespace rung a write rule on
`/tmp` thus missed the tmpfs of the child (PodUtils/podvm#267). T-227
measured it and fixed it: the child opens the path of each rule after
its mounts and its root change. Call C68 corrects call C57.

## Done

2026-11-11, `8e203ee` and `271a8ec`. The crate `pod-confine` (new code; it depends on
`pod-core` and `pod-hostprobe`):

- `Spec { paths, connect, bind, deny }` with `Access` (`READ`, `WRITE`,
  `EXECUTE`) for each path, `Spec::new().allow(..).connect_to(..)
  .bind_to(..)`; `Deny` and `Deny::defaults()` (the namespace calls:
  `unshare` and `clone` with a namespace flag, `setns`, `clone3` with
  `ENOSYS`; the mount calls with the new mount API; `ptrace`,
  `process_vm_readv`, `process_vm_writev`; the key calls; `bpf`,
  `perf_event_open`; `kexec_*`; the module calls; `*_handle_at`; each
  `EPERM`); `deny::program` (the audit arch first: a foreign ABI and x32
  get `ENOSYS`).
- `check()` and `probe() -> Option<u32>`: the ABI, and an `apply` of a
  minimal ruleset and filter in a disposable child (a nested ruleset under
  the policy of the host); the caller stays free.
- `Spec::compile(abi)` (host paths) and `Spec::compile_in(abi, root)`
  (guest paths) before the fork: `O_PATH` for each path, a missing path is
  a refusal by name, no Landlock or an ABI under 3 is refused, TCP rules
  need ABI 4; `Compiled::keep_clear_of`.
- `apply(&Compiled)` in the child: `PR_SET_NO_NEW_PRIVS`, the ruleset,
  the path and port rules, `landlock_restrict_self`, seccomp mode 2; no
  allocation; `Refusal { call, index, errno }` (five bytes for a pipe).

`pod-enter`: `Plan.confine: Option<pod_confine::Spec>`, applied in the
child after the limits and `no_new_privs`, as the last step before the
exec (step 15 of the readiness pipe, with the path or the port of the
rule). `pod-hostprobe`: the Landlock calls, `connect`, the numbers of the
deny list, and the one table of the audit arch (`sys/landlock.rs`,
`sys/seccomp.rs`); `pod-hold` reads it in place of its own table.

Tests: `cargo test -p pod-confine --all-features`: 19 unit tests and 8 in
`tests/apply.rs` (a confined child: a read and a write outside their lists
`EACCES`, a TCP connect and bind outside their lists `EACCES` and a
connect inside passes, `NoNewPrivs: 1` and `Seccomp: 2`, `unshare`,
`clone` with `CLONE_NEWUSER` and `setns` `EPERM`, `clone3` `ENOSYS`, an
exec outside the execute list `EACCES`, `apply` refuses where a filter
stands in for a kernel with no Landlock); all pass on this host (Landlock
ABI 7). `cargo test -p pod-enter --all-features --test confine`: 7 tests
(the same checks through the entry with no chroot, the chroot sequence and
the namespace rung in an image of the test binary; a missing path and no
Landlock stop the entry before the fork). A host with no Landlock skips
the checks of a rule; the rungs with a chroot need root.
`sh scripts/agent/check.sh` exits 0 in each check. Plants (group
`confine`, each caught): `confine-write-unhandled`,
`confine-filter-foreign-abi-passes`, `confine-absent-runs-unconfined`,
`enter-confine-not-applied`, `enter-confine-rule-on-a-passed-number`,
`enter-pipe-on-a-passed-number`, `enter-pass-onto-the-root`,
`enter-own-number-stays-cloexec`. The static
probes call `pod-confine` and are static on `x86_64-unknown-linux-musl`;
the probe reports Landlock ABI 7 and a filter of 73 instructions here.

A defect found on the way, fixed in the same commit: a passed descriptor
(`Fds.pass`) could take the number of the readiness pipe (a failed step
in the child then seemed a start) or of the root (`fchdir` failed with
`ENOTDIR` and no cause). The pipe moves clear of each passed number, and
a pass onto the root or the memfd is refused before the fork; the two
tests fail on the code before the fix. A second one, fixed in `271a8ec`: a descriptor passed onto its own number (`(n, n)`) kept its
close-on-exec flag, as no `dup2` ran, so the payload never held it; the
child now clears the flag
(`a_descriptor_passed_onto_its_own_number_reaches_the_payload`). Open
from this work: the Landlock scopes and UDP (T-209). Breaking: `Plan` has
the field `confine`.

# T-109: Research: the hold of each connect of a payload, from the `podnet-netns` of podnet, for podvm (GitHub #35, #36)

**Source:** GitHub #35 (A-V-02) and GitHub #36 (G-04)
**Category:** research
**Milestone:** M7
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm (A-V-02) and podrunner (G-04) must hold each connect of a payload. podnet has two backends that do
it. `docs/design.md` keeps `podnet-netns` in podnet.

## Premise

- Read: the asks. Not read: `PodUtils/podnet:crates/podnet-netns` (9,447 lines).
- podrunner is a consumer (PodUtils/podvm#227 section 2.7). The hold reports a level (`enforced`, `advisory` or `none`) and a proof. The terms of PodUtils/podnet#414 look met: PodUtils/podnet@T-040 and PodUtils/podnet@T-142 to PodUtils/podnet@T-158 are done at podnet `31d040f` (read in the issue, not read here). A COORD issue to podnet asks podnet to write its hand-off.

## Approach

Read `PodUtils/podnet:crates/podnet-netns`. Decide one crate (`pod-hold`) or a part of `pod-sud`. Write the
entry of the crate. Open a COORD issue to podnet for its view.

podnet's view (PodUtils/podnet#414, 2026-11-09): podnet agrees to share the
hold through podcrates, on two terms. The import comes after podnet's own
split of the pod backends (PodUtils/podnet@T-040) and its fixes of the
seccomp backend (PodUtils/podnet@T-142 to PodUtils/podnet@T-158); podnet
writes a COORD issue when that point comes. The crate takes the generic
core only: the loop of the seccomp user notification, the read of the
memory of the child, the table of descriptors and the reply, and the netns
hold of a `connect`. The pod CLI, the rules of upstreams and the routes stay
in `podnet-netns`. The seam is the ioctl of the reply; a memfd can stand in
for the memory of the child in tests.

## Prove

```sh
cargo todo check
```

## Done

2026-11-10. podnet's hand-off came (PodUtils/podnet#422, COORD-014 of
podnet; PodUtils/podnet@T-232): the terms of PodUtils/podnet#414 are met
(PodUtils/podnet@T-040 and the seccomp fixes PodUtils/podnet@T-142 to
PodUtils/podnet@T-158 are done). The decision: one crate, `pod-hold`, with
the generic core only, as #414 cuts it. The import is T-166.

# T-119: `pod-netlab`: the CI matrix of restricted hosts (GitHub #35)

**Source:** GitHub #35 (A-X-22)
**Category:** feature
**Milestone:** M7
**Priority:** P3
**Effort:** L
**Status:** open

## Problem

A-X-22 asks one CI matrix: IPv6 only (NAT64, DNS64), HTTP proxy only, no DNS, no UDP, aarch64. Each cell
gives a smoke test or one `not supported` code.

## Premise

- Read: the ask. podnet covers several cells.
- Not measured: a cell.

## Approach

The study of `pod-netlab` in T-062 first. Then the cells.

## Prove

```sh
cargo test -p pod-netlab --all-features
```

## Start condition

T-347 is done: a lab of `pod-netlab` runs on a kernel.

## Correction

2026-11-12: the study of `pod-netlab` went into T-207 (the crate's knobs,
plan, derivation and judge); a cell of this entry needs a lab that runs,
so the start condition is T-347.

# T-128: `pod-hostprobe`: `waitid` and `ppoll` read the kernel layouts of a 64-bit target on a 32-bit target

**Source:** the nightly run 42640135438 at `dada663` (jobs `cross (i686-unknown-linux-musl)`, `cross (arm-unknown-linux-musleabihf)`, `cross (armv7-unknown-linux-musleabihf)`).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`tests/lifecycle.rs` of `pod-supervise` (T-060) failed on the 32-bit
targets: a payload that SIGKILL ended gave the exit code 128, not 137.
`sys::waitid_pidfd` read `si_status` at byte 24 of `siginfo_t`, which is
right for a 64-bit target. On a 32-bit target the union starts at byte 12
and `si_status` is at byte 20; byte 24 is zero. `sys::ppoll` also put the
timeout in a `timespec` of two `i64`, but the kernel reads two 32-bit
words there.

## Premise

- Read: the preamble of `siginfo_t` is `3*sizeof(int)` and then the union,
  aligned to `long`. That is 16 on 64-bit and 12 on 32-bit.

## Approach

`si_status` is at 24 on a 64-bit target and at 20 on a 32-bit target.
`Timespec` has two `isize` words.

## Prove

```sh
cargo zigbuild --tests -p pod-supervise --target i686-unknown-linux-musl  # then run `lifecycle`
```

## Done

2026-11-09. `lifecycle` passes as an i686 musl binary ("5 steps passed");
before the change it failed with 128 and 137 as in the nightly. The
nightly dispatched after the landing is the proof for the arm targets.

# T-132: `pod-hostprobe`: the id calls are the 16-bit forms on x86 and arm

**Source:** found by the import of `pod-enter` (T-059).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

On i686 and arm, `getuid`, `getgid`, `setuid`, `setgid`, `getgroups`,
`setgroups`, `chown` and `lchown` are the 16-bit forms of the kernel. An
id above 65535 reads as 65534 or is refused. `identity::read` and the FUSE
mount options of `pod-enter` take the ids through them.

## Premise

- Read: i386 and arm EABI have `getuid32` 199, `getgid32` 200,
  `getgroups32` 205, `setgroups32` 206, `setuid32` 213, `setgid32` 214,
  `chown32` 212 and `lchown32` 198. `fchownat` takes 32-bit ids on each
  target.
- Read: the other targets have only the 32-bit form under the plain name.

## Approach

`sys.rs` and `sys/arch.rs` choose the `*32` number by `target_arch`
(`x86`, `arm`). The probe rows print `chown32` and `lchown32` there.

## Prove

```sh
cargo zigbuild --tests -p pod-hostprobe --target i686-unknown-linux-musl  # then run `pod_hostprobe`
```

## Done

2026-11-09. Commit: the commit that names T-132. The i686 musl test binary
of `pod-hostprobe` passes (96 tests), with `an_id_above_65535_reads_whole`
(a child as root sets the id 100000 and reads it back). `pod-hostprobe` and
`pod-enter` build for `arm` and `armv7`. The nightly is the proof for the
arm runs.

# T-134: `pod-hostprobe`, `pod-enter`: the open flags are the x86 values on arm, aarch64 and powerpc

**Source:** nightly run 42703485489 (v0.9.0), jobs `cross` of aarch64, armv7, arm and powerpc64le.
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`sys::O_DIRECTORY` (`0o200000`) and `sys::O_NOFOLLOW` (`0o400000`) are the
values of x86. On arm, aarch64 and powerpc the kernel has `0o40000` and
`0o100000`. `RootDir::open` of `pod-enter` opens a directory with these
flags, so it failed on a real directory: the test
`a_symlinked_rootfs_is_refused_and_names_its_target` failed.

Two other tests of `pod-enter` failed on aarch64 under QEMU user mode:
`the_probe_answers_from_this_host` and
`a_memfd_sealed_against_exec_reads_as_no_exec`. The child of the probe execs
a memfd, and the emulator answers `ENOENT`. That is no defect of the code.

## Premise

- Read: `fcntl.h` of arm, aarch64 and powerpc has `O_DIRECTORY` `0o40000`
  and `O_NOFOLLOW` `0o100000`. The other targets have the values of x86.
- Read: the emulator answers `ENOENT` for the exec of a memfd.

## Approach

- `sys.rs` chooses the two flags by `target_arch`. A test makes the kernel
  say what each flag does (a file is `ENOTDIR`, a link is `ELOOP`).
- The two memfd tests return with a printed reason when
  `pod_hostprobe::interp::detect` finds an emulator.

## Prove

```sh
cargo test -p pod-hostprobe -p pod-enter
cargo zigbuild --tests -p pod-enter -p pod-hostprobe --target aarch64-unknown-linux-musl  # run with qemu-aarch64
```

## Done

2026-11-09. Commit: the commit that names T-134. The tests of `pod-enter`
and `pod-hostprobe` built for aarch64, armv7 and powerpc64le pass under
`qemu-user`, except `resolve_past_a_denied_listing`, which needs the
`binfmt_misc` registration that the nightly makes. The nightly is the proof.

# T-136: Port of PodUtils/podvm@T-1646 into `pod-enter`: the library path of the interposer

**Source:** podvm `284f429` (PodUtils/podvm@T-1646), PodUtils/podvm#219;
`scripts/check-sources.py` on `pod-enter`.
**Category:** chore
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm changed two imported files of `pod-enter` after the import at
`6cd3442`: `userland.rs` and `userland/tests.rs` of podvm-enter.
`host_env` pushes a variable with the library directories of the image,
and drops the value of the caller. The interposer reads it for the
loader of each dynamic grandchild, because a payload can change
`LD_LIBRARY_PATH`.

## Premise

- Read: the diff of podvm-enter between `6cd3442` and `284f429`. The
  variable is `PODVM_LIB_PATH`, the const is `LIB_PATH_VAR`.
- The crate names no variable of podvm: the name comes from `Names`.

## Approach

`Names` has a new field `lib_path` (`POD_ENTER_LIB_PATH` in
`Names::DEFAULT`). `host_env` takes `&Names` as its first argument, drops
each value of `names.lib_path` and pushes the list of `LD_LIBRARY_PATH`
under that name. The test of podvm follows with its checks. The README
has the field and the new signature. The snapshot of `SOURCES` moves to
`284f429` with the new blob ids. The trial of `pod-enter` gives
`NAMES.lib_path = "PODVM_LIB_PATH"` and a `host_env` of podvm's
signature.

## Prove

```sh
cargo test -p pod-enter
python3 -I scripts/check-sources.py --clone PodUtils/podvm=PODVM_CHECKOUT pod-enter
sh scripts/adoption.sh podvm pod-enter
```

## Done

2026-11-09. Commit: the commit that names T-136. `cargo test -p pod-enter`
passes. `check-sources.py` reads `pod-enter` at `284f429`: 28 files, 0
changes. The trial of `pod-enter` is made again on podvm `cb57d4b` (T-059).

# T-137: `pod-enter`: the notes of podvm's PodUtils/podvm@T-1649 and PodUtils/podvm@T-1650 (PodUtils/podvm#220)

**Source:** PodUtils/podvm#220 (COORD-014 of podvm; PodUtils/podvm@T-1649, PodUtils/podvm@T-1650, podvm `e37decf`)
**Category:** chore
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podvm now routes a top-level `#!` payload to its interpreter inside the
rootfs (PodUtils/podvm@T-1649). Four texts and helpers of `pod-enter`
follow the old behaviour: the module text of `src/userland.rs` says that
scripts are refused; `ScriptRefusal::message` of `src/memfd.rs` and its
comment are stale (podvm reads only `.shebang`); `ladder::guest_exe`
returns the resolved path, while the kernel passes the unresolved join of
`PATH` as `$0`; `abi::interp_of` answers "static" when a program header
lies past the bytes, which is right for a whole file and wrong for a head
of a file (podvm's `complete/capability.rs` keeps its own bounded scan).

## Premise

- Read: the notes of PodUtils/podvm#220.
- Not read: the code of podvm at `e37decf`.

## Approach

Correct the two texts. Add `shebang_parts(bytes) -> Option<(String,
Option<String>)>`, so that podvm and its interposer stop keeping their own
parsers of `#!`; `guest_invoked(rootfs, argv0, path_dirs)` that gives the
`$0` the kernel would give. The variant of `interp_of` that is safe on the
head of a file is T-139 (done: `interp_of` itself is head-safe). A test for each. Tell podvm in the hand-off of the release.

## Prove

```sh
cargo test -p pod-enter
```

## Done

2026-11-10. Commit: 6f2c0a4. `cargo test -p pod-enter` passes (141 unit
tests); `sh scripts/agent/check.sh` exits 0.

- The module text of `src/userland.rs` and `ScriptRefusal::message` of
  `src/memfd.rs` no longer say that scripts are refused: the caller runs
  the interpreter from the image.
- `memfd::shebang_parts(bytes)` gives the interpreter and the one optional
  argument of a `#!` line as `fs/binfmt_script.c` parses it (the head is
  `memfd::SHEBANG_HEAD`, 256 bytes). It ports `shebang` of podvm's
  `lifecycle/script.rs`, with its cases as tests.
- `ladder::guest_invoked(rootfs, argv0, path_dirs)` gives the `$0` of the
  kernel: `argv0` with a slash as given, a bare name as the unresolved
  join of the first `PATH` directory where it resolves. `guest_exe` keeps
  the resolved path.
- The README has both items in the API table and in the adoption map.

# T-138: `pod-guest`: the run of a real guest in CI

**Source:** T-061 (its remaining clause); the owner's ruling KVM of 2026-11-09
**Category:** chore
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The test of `pod-guest` with a real emulator (`qemu-system-x86_64 -M none
-accel tcg`, over QMP) skips where QEMU is absent, so no real guest has
run in CI. The owner lifted the KVM deferral (2026-11-09).

## Premise

- Read: the guarded test of `pod-guest`; the runners of GitHub (ubuntu has
  `/dev/kvm` on the larger runners only; run 42755557589 found it on the standard one).
- Not measured: a run.

## Approach

A job that installs QEMU on an ubuntu runner and runs the guarded tests of
`pod-guest` (TCG; KVM where `/dev/kvm` exists), with a timeout on each
guest, one guest at a time, and a check that no emulator stays. A dispatch
of it gives the run id.

## Prove

```sh
cargo test -p pod-guest
```

The run id of the dispatched job goes in the Done section.

## Done

2026-11-10. Commit: 6f2c0a4. Run 42755557589 of `guest.yml` (dispatched
on `main` at that commit) passed: 66 tests of `pod-guest`, one test
thread, and the last step reported that no emulator stays.

- `.github/workflows/guest.yml` (each week, by hand): QEMU on
  ubuntu-24.04, `cargo test -p pod-guest` under `timeout`, a check with
  `pgrep` that fails the job when a qemu process stays.
- A new test, `a_real_emulator_under_kvm_answers_qmp_and_leaves_no_process`,
  runs where `/dev/kvm` opens; the TCG test shares its helper. The
  ubuntu-24.04 runner of run 42755557589 has `/dev/kvm` (the step KVM
  printed "kvm: /dev/kvm opens"), so the KVM test ran there.

# T-139: `pod-enter`: classify and stage a payload over 128 MiB with bounded memory (PodUtils/podvm#222)

**Source:** PodUtils/podvm#222 (COORD-016 of podvm; PodUtils/podvm@T-1647, PodUtils/podvm#90, P1)
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

On a host that denies chroot, podvm refuses a payload over 134217728
bytes (128 MiB) before it runs (exit 125): `node` of node:alpine has
149234536 bytes, a zig toolchain binary 172641672. Three paths of
`pod-enter` read the whole file into memory: `Elf::read` (`src/abi.rs`),
`ladder::payload_bytes` (`src/ladder.rs`), and `memfd::stage`
(`src/memfd.rs`, one contiguous buffer). No `doctor` or `probe` row names
the cap, so the image is pulled first and the run fails after.

## Premise

- Read: the ask of PodUtils/podvm#222; T-137 (its note 4 asks the same
  head-safe `interp_of`).
- Not measured: the memory of a stage of 200 MiB.

## Approach

Classify from a bounded read of the ELF header and its program headers
(a head-safe `interp_of` that says "unknown" when a header lies past the
bytes read; it serves podvm's `complete/capability.rs` too). Stage the
memfd family's payload by a copy from the file into the memfd in bounded
chunks, with the digest computed during the copy where one is needed.
Bound the bytes held in memory, not the size of the file; where a size
limit stays, expose it as a constant so that podvm reports it in `doctor`
and `probe` and refuses before the pull. A test classifies and stages a
sparse fixture of 200 MiB through a bounded buffer. The case of a static
runtime that finds its tree through `/proc/self/exe` stays out (PodUtils/podvm@T-1648 and
PodUtils/podvm@T-1652).

## Prove

```sh
cargo test -p pod-enter
```

## Done

2026-11-10. Commit: the commit that names T-139. `cargo test -p pod-enter`
passes (139 unit tests, 5 in `tests/bounded_payload.rs`, 2 in
`tests/tty_refusal.rs`); the same on i686 (138 unit tests and the 7 others).

- `abi::Elf::read` reads the ELF header, the two header tables and the
  sections of the checks with `pread` (`src/abi/image.rs`), never the whole
  file. The ceiling of 128 MiB is gone. `abi::READ_CEILING` (64 MiB)
  bounds the bytes held for one file; a file whose tables need more is an
  `Unreadable` that names the bound. A section that a read cannot give is
  a refusal, never a file with fewer symbols.
- `abi::interp_of` is head-safe: a program header table or a `PT_INTERP`
  path past the bytes gives an `Unreadable` ("unknown"), never `Ok(None)`
  ("static"). `abi::PHDR_TABLE_MAX` (64 KiB, the bound of the kernel)
  refuses a larger table, and an `e_phentsize` smaller than a program
  header is refused. `abi::interp_of_file` reads a file with `pread`.
- `ladder::payload_head` replaces `payload_bytes` and `PAYLOAD_CEILING`.
  It gives `Payload { path, len, head }` and `Payload::file()`; the head
  has at most `abi::HEAD_BYTES` (64 KiB). No size limit of a payload stays.
- `memfd::stage_file` and `memfd::stage_file_with` copy from the file into
  the memfd in chunks of `memfd::STAGE_CHUNK` (1 MiB); `stage_file_with`
  gives each chunk to the caller for a digest. `memfd::stage` stays for
  bytes in hand.
- Tests on a sparse file of 200 MiB, with a counting allocator of the
  thread (bound 4 MiB): `a_200_mib_payload_classifies_from_its_head`
  (65616 bytes held), `a_200_mib_elf_reads_its_tables_with_bounded_memory`
  (5081), `a_section_over_the_read_ceiling_is_refused_unread` (1473),
  `a_header_past_the_head_is_unknown`,
  `a_200_mib_payload_stages_through_a_bounded_buffer` (1048602; it skips
  under an emulator). Unit tests: `a_header_past_the_head_is_unknown_and_never_static`,
  `a_hostile_program_header_table_is_refused`,
  `the_bounded_read_agrees_with_the_parse_of_the_whole_file`,
  `the_payload_head_of_a_small_file_is_the_file`.
  `a_hostile_offset_is_a_refusal_and_not_a_panic` now expects "unknown"
  for a program header table past the file.
- Plant: `Elf::read`, `payload_head` and the copy of the stage that read
  the whole file. Each of the 5 tests of `tests/bounded_payload.rs` fails
  (`Elf::read` held 209716146 bytes, the stage 209715226).
- podvm at its take (README, "Adoption map"): `payload_bytes(..)` becomes
  `payload_head(..)`, and `eligible`, `has_shebang` and `script_refusal`
  take `&p.head`; `memfd::stage(&bytes)` of a payload becomes
  `pod_enter::memfd::stage_file(&NAMES, p.file())`; the refusal of 128 MiB
  goes; `doctor` and `probe` can report `HEAD_BYTES`, `READ_CEILING` and
  `STAGE_CHUNK` as bounds of memory; `complete/capability.rs` can use
  `interp_of` on its head. Then podvm runs `node` of node:22-alpine
  (PodUtils/podvm#222).

# T-140: `pod-oci`: the test of the host name fails where Rust and OCI say the same word

**Source:** nightly run 42731628165 (v0.10.0), jobs `cross` of arm, armv7 and riscv64gc.
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`the_host_is_an_oci_name_and_never_rusts` asserted that `Platform::host().arch`
differs from `std::env::consts::ARCH` on each target. On arm and riscv64
Rust and OCI use the same word (`arm`, `riscv64`), so the test failed there.
The code is right: `HOST_ARCH` is `arm` and `riscv64`.

## Premise

- Read: the image-index of OCI uses Go's `GOARCH`: `arm` and `riscv64`.

## Approach

- The test holds the table of Rust names and OCI names, and asserts the OCI
  name of the target. It asserts that the names differ only where the table
  says so.

## Prove

```sh
cargo test -p pod-oci platform
cargo zigbuild --tests -p pod-oci --target riscv64gc-unknown-linux-musl  # run with qemu-riscv64
```

## Done

2026-11-10. Commit: the commit that names T-140. The test passes on
x86_64, and under `qemu-user` on riscv64 and armv7. The other failures of
the first local run (`pod-enter` `resolve_past_a_denied_listing`, `children`
of `pod-hostprobe`) need the `binfmt_misc` registration that the nightly
makes. The nightly is the proof.

# T-141: `pod-extract`: port podvm's fix of the whiteout escape and its tests; remake the patch on podvm's main

**Source:** PodUtils/podvm#221 (COORD-015), PodUtils/podvm@T-1698; podvm `c89b769`.
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm fixed the whiteout escape in its own `PodUtils/podvm:crates/podvm-extract`
at `c89b769`, after the trial commit `2616bd7` of `pod-extract.patch`. The
fix changes four files that the patch removes (`drive.rs`, `lib.rs`,
`remove.rs`, and the new `drive/whiteouts.rs` with its sentinel tests). The
patch of `v0.10.0` does not apply at podvm's `main`.

## Premise

- Read: `c89b769` and the `repo PodUtils/podvm` block of
  `crates/pod-extract/SOURCES`.
- The crate has its own fix (T-057). podvm's tests can find a case that the
  crate's tests do not cover.

## Approach

- Compare podvm's fix with the crate's. Port each test of
  `drive/whiteouts.rs` and of `remove.rs` to the tests of the crate; port
  each case that the crate does not refuse.
- Move the SOURCES snapshot of the four files to `c89b769` or later.
- Make `pod-extract.patch` of `v0.11.0` again on podvm's `main` (after
  `c89b769`), with `pod-extract.commit`; run the trial.

## Prove

```sh
cargo test -p pod-extract
python3 -I scripts/check-sources.py --clone PodUtils/podvm=../podvm
sh scripts/adoption.sh podvm pod-extract
```

## Done

2026-11-10. Commit: the commit that names T-141.

- podvm's fix (`c89b769`, `remove::checked_dir`) checks the directory of a
  whiteout for NUL, an absolute path and `..`, and refuses a name of `.` or
  `..`. The crate's `remove::collect` gives the whole path of a whiteout to
  `safety::components` and refuses the same names: the same rule.
- Ported to `crates/pod-extract/src/drive/whiteouts.rs`: the three tests of
  podvm's `drive/whiteouts.rs` (`.wh...` at the root; `../.wh.sentinel`,
  `a/../../.wh.sentinel` and `../.wh..wh..opq`; `d/.wh..`), each with a
  sentinel beside the destination, and a test of the absolute whiteout of
  `checked_dir` (the refusal comes before each removal of the layer). podvm's
  `remove.rs` has no test of its own. The crate refuses each case: no gap.
  With the check of `collect` turned off, each of the four tests fails.
- `SOURCES`: the block of `PodUtils/podvm` reads `20ea781` (13 files; its
  change of `lib.rs` after `c89b769` is in podvm's glue, not in the crate);
  `check-sources.py --clone PodUtils/podvm=../podvm` finds no change.
- `pod-extract.patch` of `v0.11.0` is made on podvm `20ea781` (podvm
  took `v0.10.0` and `pod-oci` there; `pod-extract.commit`), and it applies
  at `e99fc9b` too: 11 files leave podvm, the citations of
  PodUtils/podvm@T-1698 name the crate, each tag is `v0.11.0`. The patch
  takes T-139 (PodUtils/podvm#222) as the adoption map of `pod-enter` says:
  `ladder::payload_head` and `memfd::stage_file` at the three call sites of
  `PodUtils/podvm:crates/podvm`; the 128 MiB refusal goes. The trial passes
  each step, with `qol` after the build of the interposer.
- With `--3way` after this patch at podvm `20ea781`, `pod-rootfs.patch` has
  two conflicts (`PodUtils/podvm:crates/podvm-image/Cargo.toml`,
  `PodUtils/podvm:docs/runtime-state.md`); `pod-rootfs.run` says so.

# T-142: `pod-oci`: a live pull from a public registry

**Source:** T-056, Done section.
**Category:** measurement
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The tests of `pod-oci` pull from a local fixture registry only. No test
pulls a manifest and a blob from a public registry through the crate.

## Premise

- `.github/workflows/live.yml` runs the live checks once a day.
- A public registry can answer 429 (rate limits); the check reads that as
  a skip, not as a failure.

## Approach

- Add a live test of `pod-oci`: resolve a small public image of each
  platform, fetch its manifest and its config blob, check each digest.
- Run it in `live.yml`.

## Prove

```sh
cargo test -p pod-oci --test live -- --ignored
```

## Done

2026-11-11. `crates/pod-oci/tests/live.rs`
(`a_pinned_index_resolves_for_two_platforms_and_a_pinned_manifest_for_one`)
reads the service `ecr-public-registry` of `pod-services`: the first
image of `images` (`docker/library/alpine:3.20`, pinned by the digest of
its index) resolves for linux/amd64 and linux/arm64, and
`guest-userland` (pinned by the digest of one manifest) for linux/amd64;
the client checks each index, manifest and config against its digest,
and the test checks the pinned digest and the platform of each config. A
429 is a skip that the log names. `live.yml` runs it.

- Measured here on 2026-11-11: the index gave the amd64 manifest
  `sha256:c64c687c...` and the arm64 manifest `sha256:45e09956...`, which
  is the fact `aarch64-image` of the service. An earlier run here got a
  429 ("Data limit exceeded") and skipped.
- Found and fixed: the first form of the test took `guest-userland` for an
  index (the run 42963084618 of `live.yml` failed on it); it is one
  manifest.

# T-144: `pod-enter`: the volume pairs in the maps table; the workdir and the first program through a guest-to-host resolver (PodUtils/podvm#224)

**Source:** PodUtils/podvm#224 (COORD-018 of podvm; PodUtils/podvm@T-1653, `-v HOST:GUEST` on the loader family).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm puts each `-v HOST:GUEST` as a `GUEST:HOST` pair in its maps
variable after the root pair; the interposer takes the longest prefix.
`pod-enter` knows the root only:

1. `userland_maps_table(names, rootfs)` takes the rootfs only, so podvm's
   glue checks each volume side with the root's message ("the rootfs path
   is N bytes").
2. `check_workdir`, `workdir_kind` and the userland child's `workdir_rel`
   resolve the workdir inside the rootfs: `-w` cannot name a volume.
3. `ladder::payload_head`, `userland::loader_plan` and `abi::resolve_in`
   resolve the first program inside the rootfs only: a first program
   inside a volume is refused.

## Premise

- Read: PodUtils/podvm#224.
- Not read: podvm's commit of PodUtils/podvm@T-1653 (it follows the issue).

## Approach

- A table of pairs (`Maps`: the root pair and the volume pairs, the
  longest guest prefix first), built and checked by the crate; each side
  over the length limit is refused with its own name.
- One guest-to-host resolver over the table, for the workdir and for the
  first program (`resolve_in` takes the table); podvm's
  `lifecycle::script::follow` can call it.
- A test for each: a workdir in a volume, a first program in a volume, the
  longest prefix, a symlink of a volume that leaves the volume.

## Prove

```sh
cargo test -p pod-enter
```

## Done

2026-11-10. Commit: the commit that names T-144. Read: PodUtils/podvm#224
and podvm `4ef187e` (PodUtils/podvm@T-1653: `podvm-enter`'s
`userland_maps_table(root, &volumes)`, `volume_at`, `volumes_of`, and
`lifecycle::volume::refuse_paths`, which refuses `-w` and a first program
in a volume by name).

- `pod_enter::userland::{Volume, Maps}`: `Maps::of_root(rootfs)` is the
  table of the root pair alone; `Maps::new(rootfs, &volumes)` adds the
  volumes and refuses by name a guest side that is not absolute, is `/`,
  is not a normal path or repeats one, a host side that is not absolute,
  and a NUL. `Maps::volume_at` gives the longest guest prefix.
- `userland_maps_table(&names, &maps)` (the root pair, then each volume)
  and `userland_volume_table(&names, &maps)` (no root pair, for
  `--unsafe-host-paths`) refuse each side with `:` or `,` or over
  `MAX_MAP_SIDE` (4096) bytes with its own name ("the rootfs path", "the
  volume HOST:GUEST: the guest side", "... the host side"), and a table
  over `MAX_MAP_PAIRS` (32, the bound of the interposer).
- One resolver: `abi::GuestRoot` (for `Path`, `PathBuf`, `str`, `String`
  and `Maps`). Each step of the walk maps its guest prefix through the
  table (the longest guest prefix wins); a link target is a guest path
  again, and `..` removes a guest component. So a link in a volume that
  points out of it goes to the side that holds its target (the image or
  another volume), never to the host directory beside the volume; `..`
  past the guest root is an escape, as for the root alone. A mount point
  is read with `stat`; a missing ancestor of a mount point is passed.
- Through the table: `check_workdir`, `spawn_userland` and `run_userland`
  (they take `&Maps`; the child enters the resolved directory, relative
  to the root descriptor in the image, by host path in a volume; a table
  of another root is refused), `ladder::{resolve_payload, payload_head,
  guest_exe, guest_invoked}`, `userland::{loader_plan, lib_dirs,
  invocation_path}`, `abi::{resolve_in, resolve_dir_in}`. A plain path is
  the table of the root pair alone, so each rootfs-only call compiles and
  answers as before. `invocation_path` keeps the invoked spelling only
  where the host opens the resolved file through it (the same device and
  inode).
- Tests (`crates/pod-enter/src/userland/maps/tests.rs`, 8): the table
  order, each volume side refused by its own name (an over-length host
  side and guest side, `:` and `,`, 33 pairs), the refusals of
  `Maps::new`, the longest prefix, a workdir in a volume, a first program
  in a volume (path, `PATH`, head, guest path, loader), a link out of a
  volume (relative to the host file beside the volume: absent; past the
  root: escape; absolute: the file of the image), and the userland entry
  that starts `/bin/sh` in a volume and in the image (`pwd -P`).
- Plants: the walk follows a link on the host (`canonicalize`):
  `a_link_out_of_a_volume_is_held_inside_the_table` fails (`/data/up`
  gives the host file `secret`). The first pair, not the longest: three
  tests fail. The child enters the raw guest path relative to the root:
  `the_userland_entry_enters_a_workdir_in_a_volume` fails (`ENOENT` at
  the step of the working directory).
- `cargo test -p pod-enter`: 149 unit tests, 5 and 2 integration tests,
  pass. `cargo zigbuild --tests -p pod-enter --lib` for i686, aarch64,
  armv7, arm, riscv64gc, powerpc64le and loongarch64 musl builds; the
  8 tests pass on each under qemu-user, but on loongarch64 the userland
  entry test fails as 3 older tests fail there: `RootDir::open` gets
  `ENOSYS` from `newfstatat` under qemu-loongarch64 8.2.
- README: the table section, the API, the adoption map (what podvm
  changes).

# T-145: `pod-hostprobe`: `Statfs::f_flags` (PodUtils/podvm#224)

**Source:** PodUtils/podvm#224 (COORD-018 of podvm, ask 4).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`sys::Statfs` has no `f_flags`. With it (`ST_NOEXEC`), podvm reads one
`statfs` to name a noexec volume source, not `/proc/self/mountinfo`.

## Premise

- The layout of `struct statfs` differs between the 64-bit targets and the
  32-bit ones (`statfs64` on i686, arm and armv7).

## Approach

- Add `f_flags` and the `ST_*` constants (`ST_RDONLY`, `ST_NOSUID`,
  `ST_NODEV`, `ST_NOEXEC`) on each target of the consumers; a test that
  reads the flags of a known mount.

## Prove

```sh
cargo test -p pod-hostprobe
```

## Done

2026-11-10. Commit: the commit that names T-145.

- `sys::Statfs` has `f_flags` (`u64`), read from the `struct statfs64` of
  `linux-raw-sys` on each target: a `long` on x86_64, aarch64, riscv64,
  powerpc64le and loongarch64, a `u32` on i686, arm, armv7 and s390x
  (`statfs64(2)` on a 32-bit target). `Statfs::flag(ST_*)` is `None`
  where the kernel did not set `ST_VALID`.
- `sys::{ST_RDONLY, ST_NOSUID, ST_NODEV, ST_NOEXEC, ST_SYNCHRONOUS,
  ST_VALID, ST_MANDLOCK, ST_NOATIME, ST_NODIRATIME, ST_RELATIME}`, the
  values of `include/linux/statfs.h`.
- Test `statfs_reads_the_mount_flags`: `/` has `ST_VALID`, and each mount
  of `/proc/self/mounts` has the `ro`, `nosuid`, `nodev` and `noexec` of
  its line (a skip line for a flag that no mount has). On the build host
  each of the four flags is seen. Plant: `f_flags` from `f_spare[0]`: the
  test fails ("f_flags 0x0 of / has no ST_VALID").
- `cargo test -p pod-hostprobe`: 99 unit tests pass. `cargo zigbuild --tests -p
  pod-hostprobe --lib` for i686, aarch64, armv7, arm, riscv64gc,
  powerpc64le and loongarch64 musl builds, and the two `statfs` tests pass
  on each (i686 native, the others under qemu-user). s390x has no target
  here; its layout is the one of `linux-raw-sys` (`c_uint` fields).

# T-147: `pod-services`: podvm took `pod-oci`: the SOURCES block of podvm reads the take

**Source:** `scripts/check-sources.py`, 2026-11-10 (2 changes in the podvm block of `pod-services`).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podvm took `pod-oci` at `20ea781`: `PodUtils/podvm:crates/podvm-image/src/reference.rs`
left podvm (its Docker Hub names are `pod_oci::reference` now), and
`PodUtils/podvm:crates/podvm/src/images/login_extract.rs` changed two
error conversions. The check read both as changes.

## Premise

- Read: `git diff 2be31b2 20ea781` of both files in podvm. No name of a
  registry changed.

## Approach

A `taken` line for `reference.rs` at `20ea781`; the blob of
`login_extract.rs` at `20ea781`.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podvm=../podvm pod-services
```

## Done

2026-11-10. Commit: the commit that names T-147. The check of each crate
with clones of podvm, podssh and podnet: 0 changes.

# T-148: `pod-hostprobe`: `fstatat` has no fallback to `statx` (loongarch64 before Linux 6.11)

**Source:** a run of the tests of `pod-enter` under `qemu-loongarch64` 8.2, 2026-11-10.
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod_hostprobe::sys::fstatat` calls `newfstatat(2)` only. A loongarch64
kernel older than 6.11 has no `newfstatat`, and `qemu-loongarch64` 8.2
has none. The call fails with `ENOSYS`. `RootDir::open` and the launch of
`pod-enter` use it, so four tests of `pod-enter` fail there (among them
`the_userland_entry_enters_a_workdir_in_a_volume`).

## Premise

- loongarch64 has `statx(2)` in each kernel. `fstat(2)` has the same gap,
  and no code of the workspace calls it: each stat call goes through
  `fstatat`, with `AT_EMPTY_PATH` for a descriptor.

## Approach

- `fstatat` calls `newfstatat` first (the other targets have it, and the
  seccomp filters expect it). On `ENOSYS` only, it calls `statx` with
  `STATX_BASIC_STATS` and the same `AT_*` flags, and it remembers the
  answer in an atomic.
- The result of `statx` is the same `Stat`. `st_dev` and `st_rdev` have
  the `makedev` encoding of the kernel.

## Prove

```sh
cargo test -p pod-hostprobe --lib statx
cargo zigbuild --tests -p pod-hostprobe -p pod-enter --lib --target loongarch64-unknown-linux-musl
```

## Done

2026-11-10. Commit: the commit that names T-148.

- `sys::statx_at(dirfd, path, flags)` and the fallback in
  `sys::fstatat` (`crates/pod-hostprobe/src/sys/statx.rs`). `SYS_STATX` is
  the number of `statx` of each target.
- Tests: `statx` gives the same `Stat` as `newfstatat` for a file, a
  directory, a character device, a symlink (with and without
  `AT_SYMLINK_NOFOLLOW`) and a descriptor (`AT_EMPTY_PATH`). The tests
  pass the check on the `statx` result alone where the host has no
  `newfstatat`. Plant: `st_ino: 0` in the conversion: three of the four
  tests fail.
- Under `qemu-loongarch64`: `pod-hostprobe` passes 103 of 103 tests, and
  `pod-enter` passes 147 of 148 tests. The failed test,
  `abi::tests::resolve_past_a_denied_listing`, runs its own binary as a
  child, which qemu-user cannot do without binfmt (`Exec format error`); T-149 records it.
  Under `qemu-aarch64`: `pod-hostprobe` passes 103 of 103 tests. x86_64
  native: 103 of 103.

# T-149: `pod-enter`: three tests fail under qemu-user only

**Source:** the runs of T-148 under `qemu-loongarch64` and `qemu-aarch64`, 2026-11-10.
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Under qemu-user with no binfmt, `abi::tests::resolve_past_a_denied_listing`
fails on loongarch64 and aarch64: it runs `current_exe()` as a child and
the kernel answers `Exec format error`. On aarch64, `memfd::probe::tests::
a_memfd_sealed_against_exec_reads_as_no_exec` and `the_probe_answers_from_this_host`
fail: qemu-user does not enforce the memfd exec seal.

## Premise

- Read: the failures also show on the aarch64 run; none of them touches `statx`.

## Approach

- Skip the child test when the exec of `current_exe()` gives `ENOEXEC`,
  with a `skip_line` as the other host limits do.
- Skip the memfd tests where the host emulates the call (name the
  condition in the skip line), or run them natively only.

## Prove

```sh
cargo zigbuild --tests -p pod-enter --lib --target aarch64-unknown-linux-musl
qemu-aarch64 target/aarch64-unknown-linux-musl/debug/deps/pod_enter-*
```

## Done

2026-11-11. Two causes, two fixes:

- `abi::tests::resolve_past_a_denied_listing` skips with a named line when
  the exec of `current_exe()` as a child gives `ENOEXEC` (an emulator
  with no binfmt registration).
- `pod_hostprobe::interp::detect` had no evidence of a bare
  `qemu-<arch> ./binary` with no `QEMU_*` variable: the two memfd tests
  ran there and failed. Measured with `qemu-aarch64-static` 8.2: the
  kernel names the process `qemu-aarch64-st` in `/proc/self/comm`, and
  qemu does not emulate that file. `detect` now reads it
  (`interp::qemu_comm`, with the test
  `the_name_of_a_process_under_qemu_user_is_evidence`), so the memfd
  tests skip there with their line. A consumer of `detect` (podvm's
  probe) also sees this route now.

Prove: `cargo zigbuild --tests -p pod-enter --lib --target
aarch64-unknown-linux-musl`, then the binary under `qemu-aarch64-static`:
158 passed, 0 failed; the three tests print their skip lines. Natively,
`cargo test -p pod-hostprobe -p pod-enter --all-features` passes.
Not run: loongarch64. The kernel cuts a name to 15 bytes, so there the
name is `qemu-loongarch6`; the test above holds that case.

# T-155: `pod-enter`: the refusal of a missing `-w` names its volume; the reserved guest paths and the bound of pairs in `Maps::new` (PodUtils/podvm#226)

**Source:** PodUtils/podvm#226 (COORD-020 of podvm, the gaps 1 and 2 of its take of v0.12.0).
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

1. A `-w` directory that is missing inside a volume gets the refusal "is
   not a directory in the image": the message names the image, not the
   volume.
2. podvm keeps its reserved guest paths (`NEVER_MAPPED`: `/proc`, its own
   directory) and the bound of volume pairs outside `Maps::new`, so each
   caller checks them again.

## Premise

- Read: PodUtils/podvm#226; `crates/pod-enter/src/userland/maps.rs`.

## Approach

1. `check_workdir` over a `Maps` names the volume (`HOST:GUEST`) of a
   missing directory inside it, and the image otherwise; a test of each.
2. `Names` carries the reserved guest paths of the caller; `Maps::new`
   refuses a guest side under one of them, and a count over
   `MAX_MAP_PAIRS - 1`, each by name; a test of each. podvm's adoption map
   in the README drops its own checks.

## Prove

```sh
cargo test -p pod-enter
```

## Done

2026-11-10. Commit: the commit that names T-155. Read: PodUtils/podvm#226
and podvm `lib.rs` (`volume_maps`, `NEVER_MAPPED`, `MAX_VOLUMES`) at
`origin/main`.

- `GuestRoot::volume_label(guest)` (default `None`; `Maps` gives the
  volume `HOST:GUEST` of the lexical guest path). `check_workdir` and the
  entry with no chroot refuse a missing directory inside a volume as "in
  the volume HOST:GUEST is not a directory in the volume", and a missing
  directory elsewhere as before (the image). Test:
  `a_missing_workdir_in_a_volume_names_the_volume`.
- `Names::reserved` (`&'static [&'static str]`, default empty).
  `Maps::new(&names, rootfs, &volumes)` refuses a guest side that is a
  reserved path or is under one, by name, and a count over
  `MAX_MAP_PAIRS - 1` by the name of `names.maps`. Tests:
  `a_reserved_guest_path_is_refused_by_name`,
  `a_count_over_the_bound_is_refused_by_name`.
- `Maps::new` takes `&Names` first (API change). The README API section
  and the podvm adoption map are updated: podvm drops `volume_maps`,
  `MAX_VOLUMES` and `NEVER_MAPPED`.
- 2026-11-11: podvm took `v0.15.0` with this change at `d9fe511`
  (PodUtils/podvm#242, PodUtils/podvm@T-1716): `cargo test --workspace` 650 tests
  pass; `NAMES.reserved` is `["/proc", "/.podvm"]`. No defect.

# T-162: `pod-supervise`: kill the tree, a wall timeout, rusage and the count of residual processes (PodUtils/podvm#227)

**Source:** PodUtils/podvm#227 section 2.3 (COORD-021 of podvm, 2026-11-10)
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A signal of the launcher reaches one pid. A grandchild of a payload survives `podvm stop` and `rm -f` (a measurement of the design review, M2, `05-lifecycle.log`). The ask A-V-07 of `docs/research/fleet/asks.md` (a run timeout that kills the tree, peak RSS and CPU in the report) routes to T-060, which is done, and no open entry owns the tree kill. The consumers: podrunner (it retires its per-unit shim when this lands), podvm (`PodUtils/podvm@T-1655`, the launcher of its WP-V4) and G-12 of GitHub #36 (end in 60 s). The tree kill serves podvm's `PodUtils/podvm@T-1655` and G-12 of #36 as well as podrunner. This entry waits like the other M8 entries. The owner can lift the wait.

## Premise

- Read: `crates/pod-supervise/src/launcher.rs:380` is `let _ = sys::kill(pid, sig);`, in the control handler of the launcher. It signals one pid. This agrees with the issue.
- Read: no entry of `TODO/` names a tree kill, a subreaper or a count of residual processes. This agrees with the issue.
- Read: `crates/pod-supervise/src` sets no `RLIMIT_FSIZE`.
- Not measured: the survival of a grandchild. Not run: the .NET runner under any `RLIMIT_FSIZE` (the design review measured that it dies at start below 2 TiB, M1 and M2, correction C21 of the review).
- Under "Who edits" a podvm session may change `pod-supervise` in podcrates.

## Approach

Add to `pod-supervise`:

- A kill of every descendant of a payload: a subreaper, or a cgroup where the host gives one.
- A wall timeout.
- Rusage of the tree.
- A count of the processes that stay after the kill (`residual_processes`: a number, or `unknown`).

Set no `RLIMIT_FSIZE` by default.

## Decision

The launcher is the child subreaper of the payload's tree
(`PR_SET_CHILD_SUBREAPER`): no privilege, no cgroup, no PID namespace. The
count 0 comes from `wait4(-1)` and `ECHILD`, the pids to kill from `/proc`
(the `children` files, else a scan of each `stat`). The kill happens at
the end of the payload, as the end of PID 1 of a namespace does; `stop`
and `kill` still signal the payload. The wall bound is a field of the
record (`set_wall`), so the launcher reads it at its start. A cgroup kill
(`cgroup.kill`) where the host gives one is not built: no consumer host
has a delegated cgroup today.

## Prove

```sh
cargo test -p pod-supervise --all-features
sh scripts/agent/check.sh
```

The tests that the issue names:

1. A payload forks a grandchild that calls `setsid` and ignores SIGTERM. The kill leaves 0 processes and the count says 0. A positive control: with the kill disabled, the count says 1 or more.
2. A wall timeout ends the tree within the timeout plus a stated bound.
3. When the host gives no way to find each descendant, the count is `unknown`, never 0.
4. No `RLIMIT_FSIZE` is set by default.

## Start condition

None. The owner named podrunner on 2026-11-11 (the ruling "podrunner online"; call C49: DR-1 and DR-2 are yes). Take the entry when podrunner's work needs it (`TODO/PROGRESS.md`, Work order).

Depends on no other crate.

## Done

2026-11-11. `pod-hostprobe`: `set_child_subreaper`, `reap_any`
(`wait4(-1, WNOHANG)`), `rusage_children` with `Usage`, `ECHILD`,
`SYS_GETRUSAGE`, `PR_SET_CHILD_SUBREAPER`. `pod-supervise`: the module
`end` (`End`, `Reason`, `Residual`), `launcher::tree` (`descendants`,
`parent_of`, `TREE_KILL_MS`, the sweep and the kill), `Settings::kill_tree`
and `Settings::proc`, `Container::wall_ms` and `Container::end`, the verb
`set_wall`; the launcher reaps each descendant that ends while the payload
runs, kills the tree at the end, and writes the end before it answers a
waiter. The crate sets no `RLIMIT_FSIZE`.

- Tests: 30 unit tests (new: `a_residual_is_a_number_or_the_word_unknown`,
  `an_end_keeps_each_field_through_json`,
  `the_parent_is_read_after_the_last_parenthesis`,
  `the_descendants_come_from_the_children_files`,
  `with_no_children_file_the_descendants_come_from_each_stat`,
  `with_no_proc_the_descendants_are_not_known`,
  `the_descendants_of_this_process_are_read_from_the_real_proc`),
  `tests/lifecycle.rs` (5 steps, unchanged) and the new `tests/tree.rs`
  (5 steps): the 4 tests of the issue are its steps
  `a_grandchild_that_left_and_ignores_sigterm_is_killed` (with
  `with_no_kill_the_grandchild_is_counted` as the positive control),
  `the_wall_bound_ends_the_tree` (800 ms, within the bound and
  `TREE_KILL_MS`), `with_no_proc_the_count_is_unknown_never_zero` and
  `no_limit_of_the_file_size_is_set`.
- Shown once: with the subreaper off, `tree` fails at the first step
  (`left: Unknown, right: Count(0)`).
- Next: podvm's launcher (PodUtils/podvm@T-1655) and podrunner's unit
  driver (PodUtils/podrunner#23) take it with the next tag.

# T-166: `pod-hold`: the hold of each connect of a payload, from podnet's `podnet-netns` (PodUtils/podnet#422)

**Source:** PodUtils/podnet#422 (COORD-014 of podnet; PodUtils/podnet@T-232); T-109; PodUtils/podnet#414.
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

podnet holds each connect of a payload with no root (`podnet pod`: the
seccomp user notification backend and the netns backend). podvm (A-V-02,
PodUtils/podvm@T-1665) and podrunner (G-04, T-160) need the same hold.
The generic core is in `PodUtils/podnet:crates/podnet-netns`.

## Premise

- Read: PodUtils/podnet#422 and #414: the cut is the generic core only:
  the loop of the seccomp user notification, the read of the memory of the
  child, the table of descriptors and the reply, and the netns hold of a
  `connect`. The pod CLI, the rules of the upstreams, the routes and `pod
  doctor` stay in `podnet-netns`. The seam is the reply ioctl; a memfd can
  stand in for the memory of the child in tests.
- Since #414 the core got PodUtils/podnet@T-150 (an accepted inbound
  connection goes to the program with no relay), PodUtils/podnet@T-151 (a
  relay buffer of 64 KiB), PodUtils/podnet@T-181 (the flow budget from
  `RLIMIT_NOFILE`, with `EMFILE`), PodUtils/podnet@T-226 (the netns egress
  loop and a bounded buffer) and PodUtils/podnet@T-109 to
  PodUtils/podnet@T-113 (detach, join, the netns backend first,
  `--host-gateway`). Import from podnet `main` at `9e8d177` or later.
- Not read: `PodUtils/podnet:crates/podnet-netns` in full.

## Approach

The procedure of `docs/design.md`, section 8: import with `SOURCES`, adapt
(settings, typed failures, no environment reads; the level of the hold:
`enforced`, `advisory` or `none`, with its proof), the tests with a memfd
for the child's memory, the README with the adoption map of podnet, the
trial of podnet (`pod-hold.patch` of `adoption/podnet`). From the import, the
files of the core in podnet take fixes only.

## Prove

```sh
cargo test -p pod-hold
sh scripts/adoption.sh podnet pod-hold
sh scripts/agent/check.sh
```

## Done

2026-11-11, done (podnet's take; see the last line). 2026-11-10, partial:
the take of podnet remained (the trial, the cross tests and the release
`v0.15.0` were done).
Read: podnet `main` at `9e8d177` (`PodUtils/podnet:crates/podnet-netns`). Commits
`7ca9a36` (the import of `seccomp/filter.rs`, `seccomp/notif.rs`,
`seccomp/mem.rs`, `seccomp/mod.rs`, `fdtable.rs`, `netns/mod.rs`,
`netns/tun.rs`, `netns/fdpass.rs`, with `SOURCES`), `11e8cad` (the
adaptation), `24c8697` (a defect of `pod-hostprobe`), `89ccffc` (the
static probe, the fuzz target `hold_sockaddr`, three plants), `759c4ef`
(README, the row of `docs/design.md`, call C48, the trial files) and the
commit of this record.

- API: `abi` (the ioctl numbers from the encoding of the target),
  `filter` (`Calls::sockets`, `program`, `install`), `spawn` (`resolve`
  with the caller's `PATH`, `Program`, `start` gives `Started { listener,
  pid, hold }`), `listen` (`Listener::recv`: poll, `NOTIF_RECV`, the open
  of the memory, `NOTIF_ID_VALID` after the open), `mem` (`Memory`,
  `Access` in place of podnet's `PODNET_NETNS_TEST_MEM`), `sockaddr`,
  `reply` (the seam `Answer`; `Recorded` for tests), `table`
  (`Table<T>`, the flow budget, `Refusals` with a `const fn new`),
  `netns` (`enter`, `announce`, `answer`, `Tun`, `create_tun`, the
  descriptor passing), `level` (`Level` `enforced`, `advisory`, `none`;
  `Hold { level, proof, not_held }`). No environment read, no global, no
  output; each failure is a `pod_core::Failure` of the stage `host`. The
  raw `prctl`, `seccomp`, `unshare` and `prlimit64` go through
  `pod-hostprobe`. 19 source files, each under 500 lines.
- Cut (call C48): the handlers of each call, the dials and the hand-off,
  the relays, the rules, the upstreams, the fake DNS, the router of the
  TUN, the reaper, `pod doctor` and the CLI stay in podnet. T-169 (the
  dial state of a held `connect`) and T-170 (the netns hold of a SYN) ask
  podnet whether two more parts are in its cut.
- Defects found and fixed, each with its test: podnet's x86_64 ioctl
  numbers of `NOTIF_ADDFD`, `NOTIF_ID_VALID` and `TUNSETIFF` are wrong on
  powerpc64le (`each_ioctl_number_follows_the_encoding_of_its_architecture`;
  the trial found the same `TUNSETIFF` in podnet's `src/warp/tun.rs`, and
  the patch fixes it there); podnet's `recv_fd` kept the extra descriptors
  of a message (`a_message_with_no_descriptor_or_with_two_is_refused`);
  `read_word` panicked past the bytes and an address past `i64::MAX`
  overflowed (`a_word_is_read_only_inside_the_bytes`,
  `a_read_past_the_memory_fails`); `pod-hostprobe`'s probe
  `seccomp(NEW_LISTENER)` put the filter pointer at offset 8 on a 32-bit
  target and got EFAULT (`the_filter_pointer_is_where_the_kernel_reads_it`
  fails on the old code as an i686 binary under qemu-i386, left 8 right 4);
  podnet's README named Linux 5.0, but `SECCOMP_ADDFD_FLAG_SEND` needs 5.14
  (the patch corrects it).
- Tests: `cargo test -p pod-hold --all-features`: 28 unit tests (podnet's
  `the_filter_covers_the_bypass_surfaces` and the four tests of
  `fdtable.rs` keep their names) and `tests/hold.rs` (no libtest: a
  refused connect fails with the errno of the reply, a socket call gets
  the descriptor of the supervisor, a namespace gives its TUN to the
  parent): each passed on this host, none skipped. The fuzz target
  `hold_sockaddr` (four seeds) passes the stable test of `fuzz/`. The
  plants `hold-reply-errno-positive`, `hold-address-read-past-length` and
  `hold-filter-foreign-abi-passes` are each caught
  (`sh scripts/plant-each.sh`). `sh scripts/agent/check.sh` exit 0 on the
  rebased tree.
- Trial (`adoption/podnet/pod-hold.{patch,run,commit}`, podnet `9e8d177`,
  tag `v0.15.0`): before the rebase onto `53dd5da`, a run passed each step
  up to `! git grep` of the written ioctl numbers (the record, size,
  layers, build, cargo-deny bans and sources, `cargo tree -i pod-hold`),
  which found `src/warp/tun.rs`. Before that run, on a scratch copy, the
  glue built with clippy clean, `cargo test -p podnet-netns` (77 + 1
  tests) passed, and the integration tests `pod_seccomp_tcp`, `_dgram`,
  `_fds`, `_handoff`, `_nonblock`, `_rules`, `_slow_dial`, `_diff`,
  `pod_backend_line`, `pod_usage`, `af_inet_kernel` and `doctor` passed
  (56 tests). The patch then changed (`src/warp/tun.rs`, the root
  `Cargo.toml`, the README of podnet-netns, a remap of `PodUtils/podnet:TODO/pods.md`); no
  run of the trial covers the patch as it is now.
- 2026-11-10: the trial of podnet passed in one clean run on the tree of
  `27a4ccd` (adoption 42872309501), after its grep for the old ioctl
  numbers read code lines only. The nightly 42872313856 ran the tests of
  `pod-hold` on the seven cross targets under qemu-user: the 28 unit tests
  pass; `hold` prints `SKIP:` for the network namespace and twice for the
  seccomp listener (`ENOSYS` under qemu-user). The release `v0.15.0` is
  at `27a4ccd`; the hand-off is GitHub #54 (COORD-029).
- 2026-11-11, done: podnet took the crate at `b759937`
  (PodUtils/podnet#424, COORD-015 of podnet; podnet's `check.sh` passed at
  `5599012`). `crates/pod-hold/SOURCES` has `taken b759937`;
  `python3 -I scripts/check-sources.py --clone PodUtils/podnet=CLONE pod-hold`
  reads 9 files, 0 changes. The trial files `adoption/podnet/pod-hold.*`
  are removed. podnet answered T-169 yes and T-170 yes in two steps.

# T-169: `pod-hold`: the dial state of a held `connect` of the seccomp hold, from podnet's `connect.rs`

**Source:** T-166 (the cut of `pod-hold`).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`pod-hold` (T-166) has the receive, the memory, the reply and the table,
but each consumer that holds a `connect` must write the state of a dial
again: the call waits while the supervisor dials, a second call waits for
the same dial, a nonblocking `connect` gets `EINPROGRESS` and a second
one `EALREADY`, `getsockopt(SO_ERROR)` waits for the end of the dial, a
`close` during the dial gives `ECONNABORTED`, and a dial with no waiting
call is dropped. podnet has this state in
`PodUtils/podnet:crates/podnet-netns/src/connect.rs` (`Dials`, `Waiting`,
`ErrorCall`, `finish`, `answer_error`), bound to its `Sock` entry, its
hand-off and its relays. podvm (PodUtils/podvm@T-1665) and podrunner
(T-160) need the same state with their own dial.

## Premise

- Read: `connect.rs` at podnet `9e8d177` (411 lines): the state uses only
  the reply, `notif_id_valid`, `child_fd_flags`, the memory of the task
  and the table; the dial is a task that sends a `Dialed` back to the loop.
- Not read: how `crate::handoff` and `crate::sockopt::Connected` would
  take a generic entry.
- PodUtils/podnet#414 names the loop, the memory, the table and the reply,
  not this state. podnet's view (PodUtils/podnet#424, 2026-11-11): yes, the
  state is in the cut. Import it from podnet `main` at `5599012` or later;
  from the import, `connect.rs` takes fixes only in podnet.

## Approach

Ask podnet (a COORD issue of podcrates `(to podnet)`) whether the dial
state is in the cut. If so: import `connect.rs` (its state only) as
`pod_hold::connect` with a trait of the consumer for the dial and the end
of a dial, keep each test with its name, and test the waits with a
`Recorded` reply and a memfd.

## Prove

```sh
cargo test -p pod-hold
sh scripts/adoption.sh podnet pod-hold
```

## Done

2026-11-11. `pod_hold::connect` from podnet `connect.rs` at `5599012`
(podnet's answer PodUtils/podnet#424): `Dials<K>` with `join`, `start`,
`wait_error`, `finish`, `in_progress`, `nonblocking`; `Finished` with
`answer` and `taker`; `write_error`, `write_error_to_task`; `Caller`,
`ErrorCall`, `Joined`, `Started`. The dial is the consumer's: it calls
`join`, decides, `start`s, dials, and calls `finish` at the end. `SOURCES`
lists `connect.rs` in the block at `5599012` (0 changes).

- Tests (9): `a_second_blocking_connect_waits_for_the_same_dial`,
  `a_nonblocking_connect_gets_einprogress_then_ealready`,
  `a_blocking_dial_with_no_waiting_call_is_dropped`,
  `a_nonblocking_dial_stays_with_no_waiting_call`,
  `so_error_waits_and_the_first_takes_the_error`,
  `a_connect_takes_the_error_before_so_error`,
  `a_call_that_left_gets_no_answer_and_a_failed_write_gets_efault`,
  `the_taker_is_the_blocking_connect_or_the_one_so_error`,
  `a_short_option_length_writes_that_many_bytes`, with a `Recorded` reply
  and a memfd memory. podnet's own tests of the state are its integration
  tests (`pod_seccomp_nonblock`, `_slow_dial`), which stay in podnet.
- Shown once: with each `SO_ERROR` given the error,
  `so_error_waits_and_the_first_takes_the_error` fails.
- Partial: podnet's take of the patch remains. The crate code is in
  `v0.16.0` and `v0.17.0`; podnet's `connect.rs` takes fixes only.
- 2026-11-11, the adoption trial (`docs/design.md`, section 8, step 7):
  `adoption/podnet/pod-hold-connect.{patch,run,commit}` at podnet
  `d3fad49` (`main`), each `pod-*` dependency on the tag `v0.17.0`, with
  the step 1 of T-170. podnet's `connect.rs` is glue over
  `pod_hold::connect`: podnet's `Dials` holds a
  `pod_hold::connect::Dials<Key>` and the channel of the ends of the
  dials; `handle_connect` calls `join`
  and `start`; `finish` calls `Dials::finish`, `Finished::taker` and
  `Finished::answer` with `write_error_to_task` and podnet's
  `mem_access()`. `ErrorCall` and `handoff::Caller` are the crate's types.
  `Waiting`, `answer_error` and the state code leave podnet: 71 lines of
  Rust (`connect.rs` 96 out, 30 in; `handoff.rs` 6 out, 1 in). Its
  integration tests `pod_seccomp_nonblock`, `_slow_dial`, `_handoff` stay
  and pass. `sh scripts/adoption.sh podnet pod-hold-connect` passed each
  step: the record, the size and the layers of the files, `cargo build`,
  cargo-deny bans and sources, no copy of the moved items, clippy of the
  workspace with `-D warnings`, `cargo doc` of `podnet-netns`, the tests
  of `podnet-netns` (80: the 84 of podnet less the 4 tests that moved
  with T-170) and the library tests of `podnet-core`, `podnet-serve` and
  `podnet-vnet`, the integration tests `pod_seccomp` (with the netns
  tests), `pod_seccomp_tcp`, `_dgram`, `_fds`, `_handoff`, `_nonblock`,
  `_rules`, `_slow_dial`, `_diff`, `pod_backend_line`, `pod_usage`,
  `af_inet_kernel`, `doctor`, `docs` and `api_surface`, the fuzz targets
  with their lock, rustfmt, the toolchains, and the static musl binary.
- The changes of podnet in the patch that are not glue: under the test
  hook `PODNET_NETNS_TEST_MEM=none`, an `SO_ERROR` that waits for a dial
  now gets `EFAULT` with no write: podnet's `answer_error` wrote through
  `process_vm_writev` (`write_mem_to` with the pid), against the hook.
  With no hook, the write is the same. The record of podnet: the citation
  `netns/packet.rs:62` of `PodUtils/podnet:TODO/later.md` names
  `rst_reply_for_syn` of `pod_hold::packet`; `cargo todo remap` of the
  README of `podnet-netns`. The tag `v0.17.0` needs no other change of podnet (the
  "Breaking" of `v0.16.0` and `v0.17.0` names no item that podnet uses).
- 2026-11-11, the take: podnet took the patch at `e4d4049`
  (PodUtils/podnet#426, COORD-017 of podnet; `git apply --3way` on
  `90428ed`, one comment of `podnet-netns/Cargo.toml` merged by hand, one
  citation remapped; each line of the `.run` passed but the zig build,
  which podnet's CI does). `crates/pod-hold/SOURCES` has
  `taken e4d4049` in the block of `connect.rs` and `netns/packet.rs`:
  `check-sources.py` reads 0 changes. The trial files leave `adoption/`;
  GitHub #59 is closed. podnet accepts the change under
  `PODNET_NETNS_TEST_MEM=none`.

# T-170: `pod-hold`: the netns hold of a SYN (dial first, then accept or RST), from podnet's netns router

**Source:** T-166 (the cut of `pod-hold`).
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The netns hold of `pod-hold` (T-166) gives the namespace and its TUN. The
hold of each `connect` on the TUN is in podnet's router: the stack holds
each SYN, dials the upstream first, and accepts the connection only when
the dial succeeds, else it answers a RST
(`PodUtils/podnet:crates/podnet-netns/src/netns/backend.rs`, `hold_syns`,
`accept_flows`; `netns/packet.rs`, `parse_tcp_syn`, `rst_reply_for_syn`,
`ipv4_checksum`). A consumer of the netns hold (podvm `--net`) needs the
same hold of a SYN with its own dial.

## Premise

- Read: the names of the functions of `backend.rs` (621 lines) and
  `packet.rs` (110 lines) at podnet `9e8d177`. The router runs on smoltcp
  0.12 (`medium-ip`); `pod-netstack` (T-023) is on smoltcp 0.14.
- Not read: the router in full; its ties to the rules, the flow log and the
  UDP flows of podnet.
- podnet's cut (PodUtils/podnet#414) names "the netns hold of a connect":
  T-166 read it as the namespace and the TUN. podnet's view
  (PodUtils/podnet#424, 2026-11-11): yes, in two steps. Step 1:
  `netns/packet.rs` with its tests, now. Step 2: the hold of a SYN of
  `netns/backend.rs`, after PodUtils/podnet@T-174 (the veth wire) and the move
  of its router to the smoltcp of `pod-netstack`; podnet writes a COORD
  issue when both are done.
- PodUtils/podnet#451: PodUtils/podnet@T-174 is done (podnet `295a41d`,
  `96cd1b7`, `fc97ef9`, `8e726b0`). The move of the router onto
  `pod-netstack` is PodUtils/podnet@T-249 (the device of
  `PodUtils/podnet:crates/podnet-netns/src/netns/tun.rs`, both wires, under the stack; the
  hold of a SYN and the flow table stay). Its COORD issue with the commit
  is the start of step 2.

## Approach

Ask podnet with the COORD issue of the entry above. If the hold of a SYN
is in the cut: import `packet.rs` (`parse_tcp_syn`, `rst_reply_for_syn`,
`ipv4_checksum`, with the tests `parses_a_tcp_syn` and
`the_rst_reply_answers_the_syn` of podnet's `lib.rs`) and the hold of a
SYN of `backend.rs` behind a trait of the consumer for the dial, after
the smoltcp version of `pod-netstack` is settled.

## Prove

```sh
cargo test -p pod-hold --all-features
sh scripts/plant-each.sh hold-syn-accepted-before-the-dial hold-syn-past-the-budget-to-the-stack
sh scripts/adoption.sh podnet pod-hold-syn
```

## Done

2026-11-11, partial: step 1 is done; step 2 waits for podnet's COORD
issue (PodUtils/podnet@T-174 and the smoltcp of `pod-netstack`).

- Step 1: `pod_hold::packet` (`parse_tcp_syn`, `rst_reply_for_syn`,
  `ipv4_checksum`) from podnet `netns/packet.rs` at `5599012`, with
  podnet's tests `parses_a_tcp_syn` and `the_rst_reply_answers_the_syn`
  under their names; `dns_reply_packet` stays in podnet. `SOURCES` has a
  second block `repo PodUtils/podnet 5599012...`;
  `python3 -I scripts/check-sources.py --clone PodUtils/podnet=CLONE pod-hold`
  reads 0 changes in both blocks.
- Defect found and fixed: podnet's `parse_tcp_syn` took an IHL under 5
  (it read the ports and the flags from the IP header) and a later
  fragment. Test `a_header_shorter_than_20_bytes_is_no_syn` fails on the
  old check (`IHL 0`) and passes now; `a_fragment_past_the_first_is_no_syn`,
  `a_syn_with_options_in_the_ip_header_is_read_past_them`,
  `the_checksum_of_an_odd_length_pads_with_zero`. podnet hears of the
  defect in its COORD issue.
- Fuzz target `hold_syn` (four seeds: a SYN, a SYN with IP options, an
  ACK, a header of IHL 4): `cargo test --manifest-path fuzz/Cargo.toml`
  passes.
- 2026-11-11, step 1, the adoption trial:
  the patch `pod-hold-connect.patch` of the trial of podnet (removed at the take) (podnet `d3fad49`, tag
  `v0.17.0`; with T-169) passes each step. podnet's
  `netns/packet.rs` takes `parse_tcp_syn`, `rst_reply_for_syn` and
  `ipv4_checksum` of `pod_hold::packet` and keeps `dns_reply_packet`. The
  tests `parses_a_tcp_syn`, `the_rst_reply_answers_the_syn`,
  `a_header_shorter_than_20_bytes_is_no_syn` and
  `a_fragment_past_the_first_is_no_syn` leave podnet's `lib.rs` (each is
  in `pod_hold::packet` under its name). 168 lines of Rust left podnet
  (`packet.rs` 70 out, 5 in; `lib.rs` 103 out). The netns tests of
  `pod_seccomp` (the RST of a refused SYN) pass. Partial: podnet's take
  of the patch remains.
- podnet ported the fix of `parse_tcp_syn` at `2efa720`
  (PodUtils/podnet@T-234). The second block of `SOURCES` reads `2efa720`
  now, with the blob of that commit: `check-sources.py` with a clone of
  podnet reads 0 changes in both blocks. After the take, the Prove of
  PodUtils/podnet@T-234
  (`cargo test -p podnet-netns --lib no_syn`) runs no test: the two tests
  are in `pod-hold`.
- Step 1 taken: podnet `e4d4049` (see T-169). Step 2 waits for podnet's
  COORD issue (its T-174 and the move of its router to the smoltcp of
  `pod-netstack`).

2026-11-12, step 2, partial: the import, its tests, its plants and the
trial patch are done. The run of the trial in `adoption.yml` (the lead,
after the push), the tag `v0.29.0` and podnet's take remain.

- `pod_hold::syn_hold` (the feature `syn-hold`; calls C90, C91, C100)
  from `PodUtils/podnet:crates/podnet-netns/src/netns/backend.rs` at
  `a7350b2` (podnet's PodUtils/podnet@T-249, PodUtils/podnet#451):
  `SynHold<U, E>` on a stack of `pod-netstack` (`new`, `pump`,
  `activity`, `next_flow`, `shutdown`), the dial of the consumer (`Dial`;
  a closure is one), `Syn`, `Flow` with its `Open`, `Refused`,
  `Settings`, `Stats`. The hold of each SYN, the release or the RST, the
  listeners of the ports, the match of an accepted stream to its upstream
  and the late dial came; the dial, the rules, the flow log, the copy of a
  flow, the DNS, the UDP flows and the device of the wire stay in podnet.
  `SOURCES` has a fourth block (podnet `a7350b2`: `backend.rs` and the
  tests `tcp.rs` and `netns_tcp.rs` of `PodUtils/podnet:tests/pod_seccomp`);
  `check-sources.py` with a clone of podnet reads 0 changes in each of
  the four blocks. Commits `818f581` (the import), `d02c0ce` (the plants),
  `671358e` (the trial) and the commit of this section.
- Tests (8, `crates/pod-hold/src/syn_hold/tests.rs` and
  `crates/pod-hold/src/syn_hold/tests/many.rs`), over a link to a payload
  stack of `pod-netstack`: podnet's
  `netns_backend_refuses_connect_when_the_upstream_is_dead` (one RST on
  the link, `ECONNREFUSED` in less than 3 s, no SYN for the stack),
  `netns_backend_takes_a_burst_of_connects_to_one_port` (48, no RST) and
  `netns_backend_has_no_cap_on_destination_ports` (300 ports, then six
  again) keep their names;
  `a_syn_whose_dial_succeeds_is_accepted_and_carries_bytes_both_ways` (256
  KiB both ways, a closure as the dial),
  `the_stack_answers_a_syn_only_after_its_dial`,
  `a_syn_sent_again_while_its_dial_waits_is_held_once`,
  `a_syn_past_the_budget_waits_for_room`,
  `a_syn_of_a_packet_names_its_addresses`. Each passes in 20 of 20 runs.
- Plants: `hold-syn-accepted-before-the-dial` (the hold gives a new SYN to
  the stack at once) fails `the_stack_answers_a_syn_only_after_its_dial`
  in 20 of 20 runs; `hold-syn-past-the-budget-to-the-stack` (podnet's
  behaviour past the budget) fails `a_syn_past_the_budget_waits_for_room`
  in 10 of 10 runs (held 1, late 1, flows 2).
- Defects of podnet's router at `a7350b2`, for the COORD answer to
  PodUtils/podnet#451 (the crate does not have them):
  1. Past the budget (`held + open >= MAX_TRACKED_FDS`), `hold_syns` gave
     a new SYN to the stack. The limit of the stack counts its own sockets
     only, so the stack accepted the connection with no dial, and the dial
     started after the accept: the `connect` of the program succeeded
     before its dial, and a failed dial then reset it. The comment "The
     table is full: the stack drops the SYN" does not hold. The budget also
     did not count the upstreams of the released SYNs (call C91).
  2. `accept_flows` dialed a late connection (`Source::Dial`) with
     `spawn_dial` also when its target is the gateway: the rules and the
     proxies, not `spawn_gateway_dial` and `--host-gateway` (call C100).
  3. The map of the open flows kept one entry for each address tuple: a
     connection that the stack accepted again while its first flow lived
     left the map at the end of the first flow.
  4. podnet's record: the Premise of PodUtils/podnet@T-176
     (`PodUtils/podnet:TODO/later.md`) cites `HeldSyn` and `reap_closed`
     at lines of `backend.rs` that hold other code at `a7350b2`
     (`reap_closed` is gone); the remap of the patch moves one of its
     citations and names one for a read.
- The trial (adoption/podnet/pod-hold-syn.patch, its `.commit` and its
  `.run`): podnet's `backend.rs` takes `SynHold` (666 to 452 lines);
  `TcpRoute` implements `Dial`; `netns/packet.rs` keeps `ipv4_checksum`;
  each tag moves to `v0.29.0`. Run here on the patch, with the crates of
  this tree: `podnet-todo check`, `check-size.py`, `check-layers.py`,
  clippy of `podnet-netns`, its tests (116, `raw` 1, `veth` 1), the 41
  tests of `pod_seccomp` (the 14 netns tests among them, also the 48 MiB
  download in 1.76 s), `docs`, `api_surface`, `doctor`, `pod_backend_line`,
  rustfmt of the changed files, the grep for a copy of the moved items;
  each passes, as root with no skip. Not run here (the disk): the build of
  the workspace, `cargo deny`, the clippy of the workspace, the docs, the
  other test targets, `root-netns-tests.sh`, the fuzz targets, the
  toolchains, the static musl binary. The lead runs the trial in
  `adoption.yml`.
- Checks: `cargo fmt --all --check`, `cargo clippy --workspace
  --all-targets --all-features -- -D warnings`,
  `cargo test -p pod-hold -p pod-netstack --all-features` (`pod-hold` 59,
  `tests/hold.rs` 3 and `tests/veth.rs` 1 as root with no skip;
  `pod-netstack` 61), `cargo todo check`, `check-design-paths.py`,
  `check-size.py`, `check-probe.py`, `plant-each.sh --apply`: each exits 0.
  The static probe turns `syn-hold` on and runs one refused SYN
  (`examples/static-probe/src/hold.rs`): clippy compiles it; it did not
  run here.
- Not measured: the hold under a real payload with a namespace in this
  tree (podnet's pod tests above measure it through the trial), the rate
  of a flow through the hold, and the time limits of `Settings`.

2026-11-12, step 2 done: podnet took it. `adoption.yml` run 43164667092
passed the trial at podnet `a7350b2`; `v0.29.0` is at `a4d3630`
(GitHub #87).

- podnet `98d8a71` (PodUtils/podnet#478) takes `tag = "v0.29.0"` with
  adoption/podnet/pod-hold-syn.patch of the tag (a three-way apply on its `main`;
  the conflicts were the tag lines alone) and `podnet-netns` on the
  feature `syn-hold`. podnet ran the steps of the `.run` but
  `check-consumer-toolchains.py` and the musl build (its CI builds the
  static binaries); `root-netns-tests.sh` as root and `cargo test
  --workspace --no-fail-fast` had 0 failures. The four defects of the
  router at `a7350b2` are gone with the crate (podnet's answer).
- The `taken` line of the block of `a7350b2` in `crates/pod-hold/SOURCES`:
  `python3 -I scripts/check-sources.py --clone PodUtils/podnet=CLONE
  pod-hold` gives 3 files, 0 changes. The trial files
  `adoption/podnet/pod-hold-syn.*` are gone; the adoption map of
  `crates/pod-hold/README.md` names the take.

# T-173: Fuzz targets of four parsers of untrusted input: `pod-oci` (two), `pod-extract`, `pod-enter` (PodUtils/podvm#241)

**Source:** PodUtils/podvm#241 (COORD-023 of podvm, 2026-11-11; podvm's
ruling "Fuzz targets", 2026-11-11; PodUtils/podvm@T-1684)
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm asks for one `cargo fuzz` target for each of four parsers that read
untrusted input, now in podcrates (the tag `v0.12.0`, `393158f`):

- `pod-oci`, `Fetched::parse(bytes, header_media_type)`
  (`crates/pod-oci/src/spec.rs`): the bytes of a manifest or an index that
  a registry sends.
- `pod-oci`, `parse_challenge(challenge)`
  (`crates/pod-oci/src/registry/wire.rs`): the `WWW-Authenticate` value of a
  registry.
- `pod-extract`, `apply_layer(..)` (`crates/pod-extract/src/apply.rs`): a
  tar layer, plain or compressed, that an image author controls.
- `pod-enter`, `Elf::parse(path, bytes)` (`crates/pod-enter/src/abi/elf.rs`):
  the ELF header and the program headers of a payload.

A workflow runs each target for a fixed time on a schedule and on dispatch,
and uploads a crash input; each crash input becomes a regression test of
the crate before its fix lands. podvm expects no change of API. podvm keeps
the targets of its interposer's ELF and shebang reader and the watch of its
own vendored sources.

## Premise

- Read: the issue; `fuzz/` holds 21 targets and `fuzz/README.md` lists
  them; `.github/workflows/fuzz.yml` and `scripts/fuzz.sh` run them.
- Not read: the four functions at the head of `main`; whether
  `apply_layer` can take a layer from memory with no file system writes.

## Approach

Add the four targets to `fuzz/` with seeds in `fuzz/seeds/` (a real
manifest and index, three `WWW-Authenticate` values, a small tar layer in
each compression, a static and a dynamic ELF), a row each in
`fuzz/README.md`, and each target in the run of `fuzz.yml`. The layer
target writes into a fresh temporary directory and removes it. Each crash
input that a run finds goes to the crate's tests first.

## Prove

```sh
sh scripts/fuzz.sh
cargo test --manifest-path fuzz/Cargo.toml
```

## Done

2026-11-11. Four targets in `fuzz/` (`src/targets/podvm.rs`), each with its
binary, its seeds and a row of `fuzz/README.md`; `fuzz.sh` and `fuzz.yml`
run each target that `cargo fuzz list` gives, so they need no change.

- `oci_manifest`: `Fetched::parse` with the `Content-Type` that the first
  byte picks; the document's own `mediaType` decides over the header; the
  digest of each descriptor reads. Seeds: an OCI index and manifest, a
  docker list and manifest named by the header only, an index whose header
  says manifest, a schema 1 document.
- `oci_challenge`: the parse of a challenge, reached through
  `pod_oci::registry::fuzz_parse_challenge` (the new feature `fuzzing` of
  `pod-oci`, or `--cfg fuzzing`; no consumer turns it on). Seeds: Docker
  Hub, a scope with a comma in quotes, Basic, `Bearer` alone.
- `extract_layer`: `remove::collect`, `remove::apply` and `apply_layer` in
  a fresh directory with the root four levels deep; no entry escapes the
  root; the run removes the directory and follows no symbolic link. Seeds:
  one layer in tar, gzip and zstd (a frame of raw blocks, written here),
  and three that climb out (`../../escape`, a link to `../../../..`, an
  absolute path).
- `elf_header`: `abi::Elf::parse` gives the same answer twice and no NUL in
  a name. Seeds: a static and a dynamic program of two lines, built with
  `cc -Os -s`, and a shell script.

`pod_enter::abi::Elf::parse`, `pod_oci::spec::Fetched::parse` and
`pod_extract::apply::apply_layer` were public: no change of API.

- Tests: `the_seeds_of_the_podvm_targets_read` (each document parses as
  its type, each compression applies and writes `etc/hostname`, each
  program parses) and `a_challenge_keeps_a_comma_in_quotes`;
  `each_target_survives_mutations` runs 2000 mutations of each seed set.
- Not run here: libFuzzer (the pinned nightly is not installed in this
  sandbox). The next run of `fuzz.yml` runs the four targets.

# T-175: `pod-supervise`: private modes for the table, the logs and each container directory (PodUtils/podvm#244)

**Source:** PodUtils/podvm#244 (COORD-026 of podvm, 2026-11-11; PodUtils/podvm@T-1715)
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The container table keeps each `-e` value of a record. At `v0.15.0` the
crate creates each file and directory with the umask of the process: with
umask 022 the table and each log are 0644 and each container directory is
0755, so another user of the host reads the environment of each payload
and what it prints. podvm creates its own store root with mode 0700; for
podrunner's store of each unit (PodUtils/podrunner#23) the modes of the
crate are the protection.

## Premise

- Read: `write` of `table.rs` (`std::fs::write` of the staging file, then
  the rename; `create_dir_all` of `staging/`), `create` of `lib.rs` and
  `start` of `launcher.rs` (`create_dir_all` of the container directory),
  the log of `start` (`OpenOptions` with no mode).
- Not changed: the locks (mode 0644): they hold no data, and podvm's image
  store takes the same `Lock`.

## Approach

The staging file of the table is a new file of mode 0600 (`create_new`,
then the rename), so the table is 0600 from its first byte; each container
directory and `staging/` are 0700 (`DirBuilder` with mode 0700); the log
opens with mode 0600. No change of API.

## Prove

```sh
cargo test -p pod-supervise --test tree
```

The step `the_state_is_private_under_umask_022` sets umask 022, runs a
payload, and reads the modes of the table, `staging/`, the container
directory and the log.

## Done

2026-11-11. `pod_supervise::private_dir` (a `DirBuilder` of mode 0700) for
each container directory and `staging/`; the staging file of the table is
a new file of mode 0600 (`create_new`, then the rename); the log opens
with mode 0600. `pod-hostprobe` gives `sys::umask` for the test. The step
`the_state_is_private_under_umask_022` of `tests/tree.rs` passes; with the
table written at mode 0644 it fails (`the table`, left 420, right 384).
Goes out with `v0.16.0`, with T-162 (PodUtils/podvm#244). podvm took
`v0.16.0` at `894cf13` (654 tests; its own test of the modes under umask
022).

# T-176: `pod-enter`: resource limits and `no_new_privs` in the child before the exec (PodUtils/podvm#245)

**Source:** PodUtils/podvm#245 (COORD-027 of podvm, 2026-11-11; PodUtils/podvm@T-1655)
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

`podvm run --ulimit NAME=SOFT[:HARD]` (`nofile`, `nproc`, `cpu`, `as`,
`core`, `fsize`) and `--security-opt no-new-privileges` must take effect in
the payload and in no other process. podvm cannot set them in its own
process before the fork: `fsize` would limit podvm's own writes, and
`PR_SET_NO_NEW_PRIVS` cannot be undone. The child of `pod-enter` is the
place: after the root change and the `chdir`, before the `execve`. At
`v0.15.0` `Plan` has no field for either, and the child of `spawn_with`
sets neither.

## Premise

- Read: the issue, with its tests.
- Not read: `crates/pod-enter/src/plan.rs` and `launch.rs` at the head of
  `main`; whether each entry (the chroot sequence, the namespace rung, the
  userland entry, the memfd launch) shares one child path.

## Approach

`Plan` gets `limits: Vec<Limit>` (`Limit { resource, soft, hard }`, the
resource a named `RLIMIT_*` of `pod-hostprobe`, `u64::MAX` for infinity)
and `no_new_privs: bool`, both empty or false by default. The child of
each entry calls `prlimit64` on itself for each limit, then
`PR_SET_NO_NEW_PRIVS` where asked, after the `chdir` and before the
`execve` or `execveat`, with async-signal-safe calls only. A refused call
reports its step on the readiness pipe (`setrlimit(RLIMIT_NPROC): EPERM`),
and the payload does not run. `pod-supervise`'s record carries both fields
for a detached run.

## Prove

```sh
cargo test -p pod-enter --all-features
```

The tests of the issue: `fsize` of 1 MiB gives `EFBIG` past 1 MiB in the
child while the parent writes more; `nofile = 64` shows in
`/proc/self/limits` of the child; `no_new_privs` shows `NoNewPrivs: 1` in
the child and `0` in the parent; a hard limit over the parent's hard limit
is refused by name.

## Done

2026-11-11. `pod_enter::limits` (`Limit`, `Resource`, `INFINITY`, `MOST`)
and `Plan::{limits, no_new_privs}`; `pod-hostprobe` gives
`sys::set_rlimit`, `sys::set_no_new_privs` and `sys::rlimit` (the numbers of
the kernel of each architecture, from `linux_raw_sys`). The one child path
of each entry (`launch::spawn_with`: the chroot sequence, the namespace
rung, the userland entry, the memfd launch) sets each limit after the
`chdir` and before the exec, then `no_new_privs`; a refused call reports
step 12 with the index of the limit, or step 13, and the refusal names the
call (`setrlimit(RLIMIT_NOFILE): EPERM`). More than 64 limits are refused
before the fork. `pod-supervise` builds no `Plan`: podvm's record of a
detached run (its `Detail`) keeps the two fields.

- Tests (6, `src/limits/tests.rs`): `fsize` of 1 MiB stops the write of the
  payload at 1 MiB while the caller writes 2 MiB; `nofile = 64` shows in
  `/proc/self/limits` of the payload and not of the caller; `no_new_privs`
  shows `NoNewPrivs: 1` in the payload and `0` without it and in the
  caller; a hard limit over the caller's (over `fs.nr_open` as root) is
  refused by name; more than 64 limits are refused. With the `setrlimit`
  call taken out, three of them fail.
- Goes out with the tag after `v0.16.0` (PodUtils/podvm#245).

# T-182: `pod-enter`: `lib_dirs` takes `/usr/local/lib` and the image's loader configuration (PodUtils/podvm#247)

**Source:** PodUtils/podvm#247 (COORD-029 of podvm, PodUtils/podvm@T-1719)
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

On the userland rung the image's loader runs on the host with the
library directories of `lib_dirs`. The list has no `/usr/local/lib` and
reads no loader configuration of the image. A library that the list does
not hold is then searched in the host's directories: musl reads the
host's `/etc/ld-musl-ARCH.path` or its built-in path, glibc the host's
`/etc/ld.so.cache` and system directories. podvm measured it: a library of
an alpine image in `/usr/local/lib` failed to load (exit 127), and with a
file of the same name in the host's `/usr/local/lib` the guest loader
loaded the host's file. Also, each standard directory was a plain join on
the host: an image whose `/lib` links to the absolute `/usr/lib` gave the
host's `/usr/lib` to the loader.

## Premise

- Read: the issue; `crates/pod-enter/src/userland.rs` (`lib_dirs`,
  `loader_plan`). In podcrates the loader plan gives `lib_dirs`; podvm
  builds the command line of the loader.
- A directory that no list holds is still searched in the host's default
  directories by each loader: this rung isolates nothing (the head of
  `userland.rs`). The list only makes the image's directories come first.

## Approach

1. Add `/usr/local/lib`, `/usr/local/lib64` and their multiarch forms.
2. Add each directory of the image's `/etc/ld.so.conf` with its `include`
   globs, and of `/etc/ld-musl-ARCH.path` for a musl loader, read inside
   the image through the table, with bounds of depth, files, directories
   and bytes.
3. Resolve each directory inside the image through the table.
4. `LoaderPlan::inhibit_cache`: true where the loader is glibc and its
   libc declares 2.16 or later, so that podvm gives `--inhibit-cache`.

## Prove

```sh
cargo test -p pod-enter --all-features ldconf
```

## Done

2026-11-11. `lib_dirs` gives the loader's directory, the standard ones
with `/usr/local/lib`, `/usr/local/lib64` and their multiarch forms, then
each directory of the image's loader configuration (`userland::ldconf`):
`/etc/ld.so.conf` with `include` globs (relative to the file; `*` and `?`
in the last component; sorted; no dot file unless the pattern has one),
`hwcap` and comments, an old `DIR=TYPE`; or `/etc/ld-musl-ARCH.path` for
a musl loader. The bounds: 32 files, a depth of 4, 64 directories, 64 KiB
for each file. Each file and each directory resolves inside the image
through the table (`resolve_in`, `resolve_dir_in`), so a link out of the
image reads the image's side. This also fixes the standard directories,
which were plain joins on the host. `LoaderPlan::inhibit_cache` and
`takes_inhibit_cache`: true where the loader is glibc and its libc
declares a version of 2.16 or later.

- Tests (`src/userland/ldconf/tests.rs`, 7):
  `the_glibc_configuration_of_the_image_names_its_directories`,
  `the_musl_path_file_of_the_image_names_its_directories`,
  `a_configuration_that_links_out_of_the_image_reads_nothing_of_the_host`,
  `an_include_of_itself_ends_at_the_bound`,
  `lib_dirs_resolve_in_the_image_and_take_usr_local_and_the_configuration`
  (an image whose `/lib` links to the absolute `/usr/lib`),
  `a_glob_matches_as_fnmatch_does_for_star_and_question_mark`,
  `inhibit_cache_needs_a_glibc_of_2_16_or_later` (a copy of the host's
  glibc). `cargo test -p pod-enter --all-features` passes.
- Not run: podvm's experiment 356 (its clause of PodUtils/podvm@T-1719
  comes with its take). podvm gives `--inhibit-cache` where the plan says
  so; a library that no directory of the image holds is still searched
  in the host's default directories, as the head of `userland.rs` says.
- Proved by podvm (PodUtils/podvm#249): podvm takes `v0.19.0` at
  `2c2b8d2` and gives `--inhibit-cache` where the plan says so; its
  experiment 356, clause 32, exits 0 on the chroot-denied fixture: a musl
  program with its library in `/usr/local/lib` and a glibc program with
  its library named only in `/etc/ld.so.conf.d` each load the image's
  library. PodUtils/podvm#247 is closed.

# T-190: `pod-oci`: one large blob as parallel ranges, kept only by the digest of the whole blob (PodUtils/podnet#437)

**Source:** PodUtils/podnet#437 (COORD-019 of podnet), the owner's donor
review: satmux 4. The donor: Th0rgal/satmux at
`2922ebb835d0eb939ddbdfa3b5e7e0f247a0dc0c` (MIT), bin/satmux-get.
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

A CI runner or a build host pulls an image with one layer of 400 MiB
through a proxy or a long path that limits each connection (a shaper for
each flow, a small window on a long round trip, or a proxy that cuts long
bodies at a round size). The pool of `FETCH_WORKERS` (4) works across
blobs only. Three workers stop when the small layers are done, and the
large layer moves on one stream. A cut at 90 percent starts the blob again
at byte zero, up to `ATTEMPTS` (3) times. The wall time is the time of one
blob, and a link that cuts wastes each retry.

The donor probes with `Range: bytes=0-0` and reads the total from
`Content-Range` (else from a `Content-Length` above 1). It uses one stream
for an object under 128 KiB or with no range support. Else it splits the
object into `min(streams, total / 64 KiB)` parts, tries each part up to 3
times, keeps a part only when its size is correct, and joins the parts in
order. It never hashes the whole file and sends no `If-Range`, so it joins
an object that changes between two parts with no error. Here the digest of
the whole blob closes that gap.

## Premise

- Read (this tree): `crates/pod-oci/src/registry.rs:304-351`.
  `Client::blob<W: Write + Restart>` streams into a sink with a
  `Verifier`. `Restart` sets the sink back for a new try (`:40-42`). The
  retry is around the whole transfer (`ATTEMPTS`, `:75`). The doc comment
  names the proxy that cuts at a round size (`:309-311`) and refuses a
  resume: `crates/pod-oci/src/registry.rs:313` says "a resume trusts". The
  review cites the method from `:308`; its doc comment starts at `:304`.
- Read: `crates/pod-oci/src/registry/http.rs:12`: `get` takes an `Accept`
  value only, so a `Range` header needs a new parameter.
  `crates/pod-oci/src/registry/http.rs:128-130` and
  `crates/pod-oci/src/net.rs:9-11`: `pod-proxy` follows the redirect of a
  blob and sends no `Authorization` header to another origin. They agree
  with the review.
- Read: `crates/pod-oci/src/pull.rs:22-26` (`FETCH_WORKERS`: the limit is
  what the registry serves) and `:186-191` (`fetch_parallel` gives the jobs
  in strides); `crates/pod-oci/README.md:114` (podvm keeps
  `FETCH_WORKERS`). They agree with the review.
- Found, not in the review: `Client::blob` and `Client::get` take
  `&mut self`, because the client keeps the token cache and the endpoints
  of plain HTTP. Parts in parallel cannot share one `Client` as it is.
  `fetch_parallel` has no count of free slots: each of `workers` threads
  takes its jobs by stride. "Spare slots only" thus needs a new shared
  bound between the pool and the client. The sink of `blob` is a `Write`,
  with no write at an offset: the ranged mode needs a file
  (`std::os::unix::fs::FileExt::write_at`), thus a new method or a new
  bound.
- Read: TODO/image.md of PodUtils/podvm at `782449a`. Its entry of a blob
  body that is cut says "A Range request is NOT the mechanism" for a
  resume. PodUtils/podvm@T-1342 gives "resuming an interrupted pull with
  `Range`, partial OCI blobs" as out of its scope. The line numbers that
  the review gives were not read.
- Not measured: a time or a gain. Open questions of the review
  (Unverified): a usual registry honors `Range` on its redirected blob URL;
  the gain shows on a path of PodUtils. The donor README (Documented): a
  shaper of the whole link bounds the parallel downloads.

## Approach

Licence: satmux is MIT. The donor is a shell script. Write new Rust code
from this description, with no donor text.

- `Client::with_ranged(max_parts)`, off by default, and a method for a
  file sink.
- The gate: a blob under a threshold (8 MiB, a choice) or a `max_parts`
  under 2 takes the path of today. A probe `GET` with `Range: bytes=0-0`
  must get 206 and a `Content-Range` total equal to the size of the
  descriptor; else the path of today runs, after one probe.
- The split: `n = min(max_parts, size / 4 MiB)` parts, and
  `file.set_len(size)`. Each part is a `GET` with its `Range`, through
  `get` with a new header parameter: each part follows its own redirect
  and sends the token to the registry only. A part needs 206, a
  `Content-Range` of `start-end/size`, and `end - start + 1` bytes written
  at `start`. A failed part is tried again alone, up to 3 times. After 3
  failures each part stops and the path of today runs. `ATTEMPTS` is not
  multiplied.
- The check: one sequential read of the file, and its SHA-256 against the
  digest of the descriptor. A mismatch truncates the file and runs the
  path of today, whose refusal is final. The doc comment gives the cost of
  that read.
- Parallel parts: each part has its own client state (a copy of the token
  cache, or a lock). The parts share the bound of `fetch_parallel`, so the
  requests in flight never pass `workers` (the comment of
  `crates/pod-oci/src/pull.rs:22-25`).
- The doc comment of `blob` keeps its rule: no resume from the bytes on
  disk. The ranged mode trusts no prefix; the digest of the whole blob
  decides.
- The consumer: the pull of podvm, the only consumer of `pod-oci`.

## Prove

```sh
cargo test -p pod-oci --all-features
```

The tests, on a fixture registry that counts the requests of each range:

- A blob of 32 MiB in 4 parts: the correct digest, and 4 different `Range`
  headers.
- Each range answered with 200 and the full body: one probe, then one
  single stream.
- One byte changed in part 2: the digest check fails, the file is
  discarded, and the single stream runs. A registry that still serves bad
  bytes gives a digest error. The plant: with no digest check, this test
  fails.
- Part 3 cut two times, then served: only part 3 is asked again, and the
  blob verifies.
- A part with another total in its `Content-Range`: the single stream
  runs, with no silent join.
- A `max_parts` under 2, or a blob under the threshold: the log of the
  requests is the log of today.
- A measurement, proposed: a loopback proxy caps each connection at a
  fixed rate; N parts take about `size / (N x rate)`. Report the host, the
  cap, N and three runs.

## Start condition

podvm, the only consumer of `pod-oci`, or the owner asks for the mode
(podvm by a COORD issue `(to podcrates)`). podvm reads its two entries on
`Range` first: they refuse `Range` for a resume, and this mode is a
different mechanism.

# T-201: `pod-hold`: the veth wire of the netns hold when the namespace has no `/dev/net/tun` (PodUtils/podnet#446)

**Source:** PodUtils/podnet#446 (COORD-028 of podnet; its T-174, commits `295a41d`, `96cd1b7`, `fc97ef9`)
**Category:** feature
**Milestone:** M1
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The netns hold of `pod-hold` sets up a TUN device in the namespace
(`netns/tun.rs`). A namespace that cannot open `/dev/net/tun` has no
device, so the hold cannot run there. podnet added a second wire: a veth
pair (`eth0`, `wire0`) made with one `RTM_NEWLINK`; the parent reads
frames on a packet socket of `wire0`, answers ARP for the gateway, and
gives the IP packets to smoltcp. `pod-hold`'s `tun.rs` has no wire enum,
so podnet keeps the wire in its own `veth.rs` and calls it after its take.

## Premise

- Read: PodUtils/podnet#446; `crates/pod-hold/src/netns/tun.rs` and its
  `SOURCES` block (taken at `b759937`).
- Not read: `PodUtils/podnet:crates/podnet-netns/src/netns/veth.rs` and its
  tests; the probe row `veth wire (no TUN)` of its `doctor.rs`.
- PodUtils/podnet#451: the veth wire is done (PodUtils/podnet@T-174). No
  CI job runs its tests: a GitHub runner makes no user namespace, so
  `veth_wire_carries_a_tcp_flow` skips. PodUtils/podnet@T-250 adds a step
  that runs the netns tests as root and fails on a skip line; podnet names
  the job and its first passing run in a COORD issue. That run is the
  start of this entry.

## Approach

When podnet's tests of the wire pass in its CI (`veth_wire_carries_a_tcp_flow`
and the three unit tests of `netns::veth::tests`), ask podnet for the cut
by a COORD issue, take `veth.rs` (the setup, the ARP answer, the packet
socket) into `pod-hold` with a `Wire::{Tun, Veth}` of the netns hold, keep
the smoltcp device in the consumer, and port the tests under their names;
the trial for podnet as for `pod-hold`.

## Prove

```sh
cargo test -p pod-hold
```

## Done

2026-11-11. The start: PodUtils/podnet#451 (PodUtils/podnet@T-250, its
root step "Netns tests as root", first passing run 43062916833 at podnet
`db34bae`). Read: podnet `main` at `db34bae`. Commits `aa39288` (the
import of `PodUtils/podnet:crates/podnet-netns/src/netns/veth.rs`, its
`veth/tests.rs`, `PodUtils/podnet:crates/podnet-netns/src/netns/tun.rs`
and `PodUtils/podnet:crates/podnet-netns/tests/veth.rs`, with the third
block of `crates/pod-hold/SOURCES`), `e07a6d0` (the adaptation, the root
step of CI), `4caed55` (two plants) and the commit of this record (the
README, the trial).

- API (`pod_hold::netns`): `Wire` (`Tun`, `Veth`; `of(fd)` by `fstat`,
  `word`, `checks_checksums`, `read_buffer`), `WireChoice` (`Auto`, `Tun`,
  `Veth`: the setting in the place of podnet's process variable
  `PODNET_NETNS_TEST_VETH`), `open_wire(&Tun, choice)`,
  `create_veth(&Tun, wire)`, `take_frame(frame, gateway, mtu)`, `Frame`,
  `frame_for`, `GUEST_MAC`, `GATEWAY_MAC`, `WIRE_NAME`, `ETH_HEADER`. The
  program end takes the `configure` of the TUN (no second copy of the
  ioctls). `Hold::netns(pid, userns, wire, name)` (breaking): the proof of
  a veth hold names the veth pair, not a TUN. The smoltcp device stays in
  podnet; no process variable, no global; each failure is a
  `pod_core::Failure` at the stage host; each file under 500 lines. The
  probe row `veth wire (no TUN)` of podnet's `doctor.rs` stays with
  `pod doctor` (call C48).
- Tests, `cargo test -p pod-hold --all-features` as root on this host: 51
  unit tests (podnet's `the_wire_answers_arp_for_the_gateway`,
  `the_wire_strips_the_header_and_the_padding_of_an_ip_frame` and
  `the_newlink_request_names_both_ends` with their names; new: the names,
  a netlink answer that is no acknowledgement, IPv6 frames, the wire of a
  descriptor, a double failure); `tests/hold.rs` 3 steps;
  `tests/veth.rs` 1 step, `veth_wire_carries_a_tcp_flow` (a stack of
  `pod-netstack` in the place of the pod: a datagram to the gateway, a
  connect past it, 256 KiB out and back, no frame larger than the MTU).
  No line `SKIP:`. The step passed 50 runs in a loop (3 s). No unit test
  makes an interface in the namespace of the host.
- Shown once each: a `frame_for` to a wrong MAC fails the step (child exit
  20); no offload change fails it (144 frames larger than the MTU; before
  the count, the flow passed in 8 s and the test with it).
- Plants: `hold-veth-arp-any-address` (the unit test, exit 101) and
  `hold-veth-offloads-on` (147 frames larger than the MTU), each run by hand
  as `scripts/plant-each.sh` runs it; `--apply`: 0 stale.
- CI: a GitHub runner gives a user no user namespace, so both netns tests
  of `pod-hold` skipped there. `scripts/root-netns-tests.sh` and the step
  "Netns tests as root" of the job test of `ci.yml` run the `hold` and
  `veth` binaries as root and fail on a line `SKIP:` (as
  PodUtils/podnet@T-250). Locally as root: exit 0. No CI run covers it yet.
- Trial: the patch `pod-hold-veth` of `adoption/podnet/` (removed after
  podnet's take; it is in the tag `v0.26.0`) (podnet `db34bae`; each `pod-*` dependency at tag `v0.26.0`). podnet's
  `netns/veth.rs` is glue over `pod_hold::netns`; its `netns/tun.rs` takes
  `Wire`, the read buffer and the checksums of the crate; the three unit
  tests leave podnet; `doctor.rs` gets its doc comment of `probe_veth` back
  above it. 491 lines of Rust leave podnet, 29 come in. Local, with the
  crates of this tree: the patch applies to a clean `db34bae`; `cargo test
  -p podnet-netns`: 96 unit tests (1 ignored), `raw` 1, `veth` 1 (podnet's
  own `veth_wire_carries_a_tcp_flow` on the wire of the crate, as root, no
  skip); `cargo clippy -p podnet-netns --all-targets -- -D warnings` and
  `cargo fmt -p podnet-netns --check` clean; podnet's record agrees after a
  remap of its README (2 citations); its size and layer checks 0 faults; no
  copy of the moved items. `adoption.yml` runs the rest of the `.run`.
- The trial of `v0.26.0` failed at the build of `podnet-serve`: its
  `pick_tunnel_url` read `dashboard-host` of `pinggy`, which T-224 moved
  to `url-skip`. The patch changes that reader to `url-skip` and remaps
  podnet's record (`PodUtils/podnet:TODO/later.md`, 9 citations).
- podnet holds `PodUtils/podnet:crates/podnet-netns/src/netns/veth.rs`,
  its `veth/tests.rs`, `PodUtils/podnet:crates/podnet-netns/src/netns/tun.rs`
  and `PodUtils/podnet:crates/podnet-netns/tests/veth.rs` to fixes from
  `db34bae` until its take. For podnet's COORD issue: the probe children
  of its `doctor.rs` call `create_tun` and `create_veth`, which allocate,
  and the comment of `close_inherited` says that the child calls only
  async-signal-safe functions.
- podnet took the trial at `f107766` (`v0.26.0`, PodUtils/podnet#458): the
  `taken` line is in `crates/pod-hold/SOURCES`, and the freeze of the four
  files ends. The trial files are removed: podnet's own tests at
  `db34bae` set `StackConfig::accept_pool`, which T-232 removed. Its `doctor.rs` probes run in a new process at `e44575a`
  (PodUtils/podnet@T-257).

# T-202: `pod-supervise`: a payload that kills its launcher leaves a `Dead` record with no count of 0 (podrunner's T-063)

**Source:** podrunner's message of 2026-11-11 (its T-063, its design unit tests 25 and 26, `PodUtils/podrunner:crates/podrunner-unit/src/conformance/design.rs`)
**Category:** measurement
**Milestone:** M1
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podrunner found a process that escaped a tree kill on its fake driver.
Its two cases, as a check of `pod-supervise`:
1. `sh -c '(setsid env -i sleep 300 &); exec sleep 300'`: the orphan has
   no environment and a session of its own. A subreaper catches it.
2. `sh -c '(setsid env -i sleep 300 &); kill -9 $PPID; exec sleep 300'`:
   the payload kills its subreaper parent, so the orphan goes to init. No
   record may then say a count of 0.

`tests/tree.rs` covers case 1
(`a_grandchild_that_left_and_ignores_sigterm_is_killed`). No test covers
case 2: the payload kills the launcher, the lock is free, and the record
becomes `Dead` with no exit code (README rule 2). A waiter, `kill` and
`remove` must then give no `residual_processes` of 0, and the payload
itself must end (`PR_SET_PDEATHSIG`).

## Premise

- Read: podrunner's message; `crates/pod-supervise/tests/tree.rs`; the
  rules of `crates/pod-supervise/README.md`.
- Not measured: what `wait`, `kill` and `remove` give today for case 2.

## Approach

A test of case 2 in `tests/tree.rs`: the payload kills its launcher; the
record becomes `Dead`; the payload ends; no end with a count of 0 is
written; the orphan is found and killed by the test. If a verb gives a
count of 0, fix it to `Unknown`.

## Prove

```sh
cargo test -p pod-supervise --test tree
```

## Done

2026-11-11. `tests/tree.rs` has the step
`a_payload_that_kills_its_launcher_leaves_a_dead_record_and_no_count`
(podrunner's case 2; its case 1 is
`a_grandchild_that_left_and_ignores_sigterm_is_killed`).

- Defect found and fixed: `launcher::wait` read the end of the control
  stream with no answer as the bound (`Ok(None)`). After a payload killed
  its launcher, `wait` gave the stale record `Running` with no code, and
  `stop` sent SIGKILL to a launcher that was gone and answered that SIGKILL
  ended the payload. The end with no answer is now `WaitError::Gone`;
  `wait` reads the record again for up to 1 s (the kernel closes the
  socket and the lock one after the other) and gives `Dead` with no exit
  code and no end. Plant `supervise-launcher-eof-is-the-bound` (the old
  line) fails the step with `left: Running`.
- Defect found, larger: the payload outlives its launcher; no code of
  `pod-supervise` or `pod-enter` sets `PR_SET_PDEATHSIG` (T-205).
- `cargo test -p pod-supervise`: 30 unit tests, `lifecycle` 5 steps,
  `tree` 7 steps pass.

# T-205: `pod-supervise`, `pod-enter`: a payload outlives its launcher; no code sets `PR_SET_PDEATHSIG`

**Source:** T-202 (podrunner's case of its T-063)
**Category:** defect
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The rule 4 of `crates/pod-supervise/README.md` keeps the path that
forks, enters and execs on one thread, because `PR_SET_PDEATHSIG` fires at
the exit of a thread. But no code sets `PR_SET_PDEATHSIG`: not the
launcher, not `pod-enter`'s child, not the `enter` of the tests. When a
payload, or anything else, kills the launcher, the payload runs on with
no supervisor, its record reads `Dead`, and no verb can stop it. The step
of T-202 shows it: the payload lives after its launcher is killed.

## Premise

- Read: `crates/pod-supervise/src/launcher.rs` (the double fork, the
  comment on `PR_SET_PDEATHSIG`), `launcher/tests.rs`
  (`nothing_on_the_spawn_path_can_spawn_a_thread`), and
  `grep -rn PDEATHSIG crates/pod-enter/src` (no match).
- Not read: whether podvm's entry sets it on its own
  (PodUtils/podvm crates of the enter of a payload).

## Approach

`PR_SET_PDEATHSIG(SIGKILL)` in the child of the payload, after the fork
and before the exec, with the check that the parent is still the
launcher after the call (the race of a parent that ended before it).
`pod-enter` sets it in its child path (with the limits and
`no_new_privs`); `pod-supervise` names it in `Launch` for an `enter` of
the caller, and the `enter` of its tests sets it. The step of T-202 then
asserts that the payload ends with its launcher. Ask podvm by a COORD
issue whether its entry sets it today.

## Prove

```sh
cargo test -p pod-supervise --test tree
cargo test -p pod-enter
```

## Done

2026-11-11. `pod-hostprobe`: `sys::set_pdeathsig`, `sys::getppid`.
`pod-enter`: `Plan.die_with_parent` (opt-in: the signal fires at the exit
of the thread that forked, so a caller that forks from a pool of threads
keeps it false); the child sets `PR_SET_PDEATHSIG(SIGKILL)` first after
the fork and compares its parent with the pid of the caller before the
fork; a refused call is `prctl(PR_SET_PDEATHSIG)` by name.
`pod-supervise`: rule 4 of the README and the doc of `Launch` name the
rule; the `enter` of the tree tests sets the signal, and the step of T-202
asserts that the payload ends with its launcher. Tests:
`a_payload_ends_with_the_thread_that_forked_it` (pod-enter, 166 tests);
`tree` 7 steps. Plant `enter-no-death-signal` (a signal of 0) fails the
test of pod-enter. Breaking: `Plan` has the field `die_with_parent`.
podvm took `v0.22.0` at `c9d5038` (PodUtils/podvm#262): the launcher of
`podvm-supervise` sets `die_with_parent: true` (it forks from its one
thread), and each other `Plan` keeps `false`. Its experiment 437: after a
SIGKILL to the launcher of `podvm run -d`, the payload ends (state Z) and
`ps -a` names the container Dead; with `false` the payload lives (state S).

# T-206: `pod-guest`: the module set of a guest kernel from its modloop (PodUtils/podvm#260)

**Source:** PodUtils/podvm#260 (COORD-041 of podvm; PodUtils/podvm@T-1662, issue 178)
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm's machine tier boots Alpine's `vmlinuz-virt` (`6.12.110-0-virt`),
whose nf_tables, nft_nat, sch_netem, wireguard, tun, veth and nf_nat are
modules. They are in `boot/modloop-virt`, a squashfs with xz compression,
and `squashfs.ko` is in the modloop only, not in `initramfs-virt`. So the
guest cannot mount the modloop: the host must read the squashfs and give
the guest a module set with its `modules.dep`. `pod-microvm` (M7) needs the
same reader.

## Premise

- Read: podvm's ask and its facts of 2026-11-11 (the archive 3.22.6, 21 MB,
  the `CONFIG_*` lines).
- podvm's ceiling of its static binary is 8,000,000 bytes
  (`experiments/110-bloat-delta.sh`, `CEILING_BYTES`); the binary is
  5,162,616 bytes on 2026-11-11: a static liblzma of some hundreds of KB
  fits (podvm's amended PodUtils/podvm#260).
- Read, on 2026-11-11, `netboot/modloop-virt` of Alpine 3.22.8 x86_64
  (21,164,032 bytes): squashfs 4.0, xz, blocks of 131,072 bytes, 1,179
  inodes. The compressor options are there (flag 0x400): a dictionary of
  131,072 bytes and the x86 BCJ filter. Of its 1,016 xz streams, 8 have the
  chain x86 BCJ then LZMA2, and 1,008 have LZMA2 only. So the decoder must
  take the x86 BCJ filter. The modules are plain `.ko` files (no `.ko.gz`
  or `.ko.xz`), and `modules.dep` names them as `kernel/...`
  (`kernel/net/netfilter/nf_tables.ko: kernel/net/netfilter/nfnetlink.ko
  kernel/lib/libcrc32c.ko`).
- Read (crates.io): `xz4rust` 0.2.3 (MIT, no unsafe code, no normal
  dependency, `no_std`) decodes the BCJ filters with its feature `bcj`.
  `lzma-rust2` 0.25.0 (Apache-2.0) is a port of XZ for Java; its README
  does not name BCJ. `lzma-rs` 0.3.0 has no release since 2023. `liblzma`
  0.4.9 binds the C library. Each licence is in the list of `deny.toml`.
- Not measured: the speed and the size of `xz4rust` on the 1,016 streams.

## Approach

A reader of a squashfs v4 file (the superblock, the inode and directory
tables, the fragments, xz blocks) for the read path only, in `pod-guest`:
`modules(modloop, kernel_release, names) -> ModuleSet` (the `.ko` files
of the names and of each of their dependencies by `modules.dep`, and the
`modules.dep` of the set), to put in the guest's initramfs or a second
disk. Pure Rust if a pure decoder reads the modloop's xz with its filters;
else liblzma, static (C is allowed). Record the choice as a call. Tests on
a squashfs that the test writes, and a live test of the real modloop in
`live.yml`. A fuzz target of the superblock and the tables.

## Prove

```sh
cargo test -p pod-guest
```

## Done

2026-11-11, commit `f04b67c` (the reader, the tests, the fuzz target, the
live step) and the commit of this section (the plants, the documents,
call C58). The decoder is `xz4rust` (C58).

- `pod_guest::squashfs`: squashfs 4.0, read only, over a `Read + Seek`;
  each offset and size checked against `bytes_used`; a ceiling before each
  allocation; a typed `squashfs::Fault`. `pod_guest::modloop::modules`:
  each name and each dependency of `modules.dep`, each once, in load
  order, with the `modules.dep` of the set; a name of `modules.builtin`
  needs no file; a name in neither file is `modloop::Fault::Unknown` with
  the name.
- `cargo test -p pod-guest`: 89 passed, 1 ignored (`write_the_fuzz_seeds`);
  `tests/modloop_live.rs`: 1 ignored. 23 tests are new: 11 of `squashfs`
  (on images of the test writer, with the xz fixtures of
  `crates/pod-guest/tests/fixtures/squashfs/make.py`), 12 of `modloop`.
  Two fixes after `f04b67c`, each with a test that fails on `f04b67c`: a
  file of the release that is not UTF-8 is `Fault::NotText` with its path
  (it was "modules.dep, line 0" also for `modules.builtin`); a file
  `modules` at the root sends the search to `lib/modules` (it was
  `NotADirectory`).
- The live read of the local copy of `netboot/modloop-virt` of Alpine
  3.22.8 (`POD_GUEST_MODLOOP=PATH cargo test -p pod-guest --test
  modloop_live -- --ignored`, 8.8 s in a debug build): 1,016 xz streams
  decoded, 8 with the x86 BCJ filter; 240 directories, 939 files,
  114,162,529 bytes, the same as Python's lzma. The set of `nf_tables
  nft_nat sch_netem wireguard tun veth nf_nat` for `6.12.115-0-virt`: 20
  modules, 2,194,724 bytes, each sha256 the same as with Python's lzma.
  `live.yml` runs the test each day on the newest Alpine 3.22.
- podvm measured `xz4rust` in its binary (PodUtils/podvm#276, at
  `a714e99f`): 19.4 KiB of `.text` (0.7 %); the static binary is
  5,613,176 bytes, under its ceiling of 8,000,000 bytes.
- The fuzz target `squashfs_image` with 3 seeds:
  `cargo test --manifest-path fuzz/Cargo.toml --lib`, 9 passed. Its walk
  has a bound of 256 inodes: a listing can name its own directory. The
  walk of `f04b67c` counted lines of output, and a directory adds none:
  `a_directory_that_lists_itself_ends_the_walk` did not end there (exit
  124 at a limit of 60 s). The stable
  test of the fuzz targets took 470 s on this host (`wg_response` 239 s,
  `wg_cookie` 165 s, `e2e_proof` 64 s, `squashfs_image` 0.35 s). The dev
  profile of `fuzz/Cargo.toml` now optimizes the crates under test, and
  the test takes 6 s.
- The plants `guest-squashfs-bcj-off`,
  `guest-modloop-dependency-not-followed` and
  `guest-squashfs-read-past-the-end`: each caught
  (`sh scripts/plant-each.sh ID`).
- The static probe calls `modloop::modules`.
- `pod-broker`'s `a_socket_path_that_is_another_file_is_refused` made its
  socket under `std::env::temp_dir()`, and failed where the temporary
  directory is long (`path must be shorter than SUN_LEN`, with the
  scratchpad of this session as `TMPDIR`). It takes
  `pod_testkit::host::socket_dir` now, as the other socket tests of the
  file do, and passes there.
- Not measured: the size of `xz4rust` in podvm's binary.
- `sh scripts/agent/check.sh`: fmt 0, clippy 0, lint 0, doc 0, record 0,
  size 0, paths 0, static 0, test 0 (the workspace: 2,229 passed, 18
  ignored).

# T-207: `pod-netlab`: the network lab of podvm's guest (PodUtils/podvm#260, issue 178)

**Source:** PodUtils/podvm#260 (PodUtils/podvm@T-1662, issue 178; PodUtils/podvm@T-1663 and PodUtils/podvm@T-1664 run in the same guest)
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** L
**Status:** partial

## Problem

podvm's labs need the layout and the knobs of issue 178 (NAT44, NAT66,
NAT64 with DNS64, CGNAT, IPv6 only, a firewall policy, impairment), the
expected verdict of each lab derived from its knobs, and a check that
reads the nftables counters before and after and fails on a flushed
chain. podvm blocked its PodUtils/podvm@T-1662 on this crate.

## Premise

- Read: podvm's ask; the row of `pod-netlab` in `docs/design.md`.
- Not read: issue 178 of podvm (the layout and the knobs); the guest of
  podvm's machine tier (TCG, `--podvm-cpus`, the proxy at the gateway, the
  broker forward under `restrict=on`).

## Approach

The study first (with T-062): read issue 178 and port its layout and knobs
unchanged; the derivation of the verdicts; the counter check. Then the
crate on `pod-netstack` and the module set of T-206. T-119 (the CI matrix
of cfb) reuses its cells later.

## Prove

```sh
cargo test -p pod-netlab
cargo test -p pod-netlab --test nft -- --ignored
sh scripts/plant-each.sh netlab-judge-ignores-counters netlab-dnat-after-new-drop
```

## Correction

2026-11-12: issue 178 of podvm is read now (the text of PodUtils/podvm#260
and of the issue). The crate needs no `pod-netstack` for a lab in a guest
that is root (call C148); the variant on a user-space stack is T-349.

Done in this step (the part that needs no guest and no root; calls C145
to C149; commits `3d5c771` and `8400a01`):

- `Knobs`: each knob of issue 178 with its range and its flag
  (`parse_flags`, `flags`); `check` refuses the three contradictions of
  sand-net and six more, each by type.
- The layout: the namespaces `PREFIX-NAME-g|r|w` and `-c` for cgnat, the
  veths and the addresses; NAT64's prefix 2001:db8:64::/96 and its pool.
- The 27 offline scenarios as knob sets; 25 come from their names (C145).
- The plan: `Lab::up` and `Lab::down` as argument lists, with the lessons
  L1, L3, L5, L6, F9, F18, F20; the counters through nft's JSON, as nft
  1.0.9 refuses a counter named `return` in its text (C148).
- The derivation (`Lab::expect`) of each probe's verdict, what it must
  see, its bound, and each counter that must move or stay (C149).
- The judge: the counters of `nft -j list counters` before and after, and
  the measurements, as PASS and FAIL rows; a flushed chain fails.
- `cargo test -p pod-netlab --all-features`: 47 passed (counters 3,
  expect 12, judge 8, knobs 9, plan 15), 2 ignored.
  `cargo test -p pod-netlab --test nft -- --ignored`: 2 passed (each
  ruleset of the 27 scenarios loads into nftables 1.0.9 under
  `unshare -rn`, and its nine counters read back).
- The plants `netlab-judge-ignores-counters` and
  `netlab-dnat-after-new-drop`: each caught
  (`sh scripts/plant-each.sh ID`). The fuzz target `netlab_counters`
  (its seeds: the output of nftables 1.0.9 for the nine counters, two
  tables, a counter two times, a counter with no packets); the stable
  test of `fuzz/` passes. The static probe calls the crate: the musl
  build passes `scripts/check-static.sh` and `scripts/check-probe.py`.

What remains: the probe program (T-345), the world's services (T-346),
each scenario on a real kernel with the planted flush (T-347), the VPN
and live scenarios (T-348), the user-space variant and a second guest
(T-349). `crates/pod-netlab/README.md` gives the parity with issue 178.

2026-11-24: podvm closed PodUtils/podvm#260 as answered (its comment of that
day). It took the offline part at its `v0.34.0` (`podvm lab scenarios` and
`podvm lab plan`) and the reader of the modloop (T-206). podvm still needs
the rest: it tracks the lab guest in PodUtils/podvm@T-1662,
PodUtils/podvm@T-1663 and PodUtils/podvm@T-1664 (issues 178, 180 and 182), and
those take T-345 to T-347 when they are done. No part of T-207 waits for
podvm; the entry stays partial until T-345 to T-347 are done.

# T-208: `pod-extract`: a root directory entry with an empty name refuses its layer (PodUtils/podvm#261)

**Source:** PodUtils/podvm#261 (COORD-042 of podvm; PodUtils/podvm@T-1659, issue 172)
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`podvm run` refuses `public.ecr.aws/lambda/provided:al2023`: its layer
`sha256:ed646b77...` (gzip, 88128 bytes) has as its first entry the root
directory of the layer with an empty name (`name '' type 5 mode 0700`).
`apply_layer` takes `./`, `.` and `/` as the root and refuses each other
empty name, so the whole layer is refused.

## Premise

- Read: podvm's ask; `crates/pod-extract/src/safety.rs` (`is_archive_root`
  refuses `""` on purpose) and `crates/pod-extract/src/apply.rs` (the
  check of the root before `components`).
- `remove::collect` takes an empty name as `Kind::Normal` and makes no
  operation of it.

## Approach

`safety::is_root_entry(path, is_dir)`: the archive root, or an empty name
of the directory type. `apply_layer` skips it, as it skips `./` (the mode
of `.` is not applied there either). An empty name of each other type
stays refused. Tests: `is_root_entry` of each case; a layer whose first
entry is `""` of the directory type applies, and a file with an empty name
is still refused.

## Prove

```sh
cargo test -p pod-extract
```

## Done

2026-11-11. `safety::is_root_entry(path, is_dir)`: the root of the
archive (`./`, `.`, `/`), or an empty name of the directory type.
`apply_layer` skips it, as it skips `./`. An empty name of another type
stays refused. Tests: `is_root_entry` of each case (`safety/tests.rs`);
`a_root_directory_with_an_empty_name_is_the_root` (a layer whose first
entry is `""` as a directory, mode 0700, then
`THIRD-PARTY-LICENSES.txt`, applies; a file with an empty name is
refused). `cargo test -p pod-extract --all-features`: 55 passed. Plant
`extract-empty-root-refused` (the old check) gives podvm's error word for
word.

# T-209: `pod-confine`: the Landlock scopes (signals, abstract Unix sockets) and UDP stay open to a confined payload

**Source:** T-108 (a finding of its work)
**Category:** feature
**Milestone:** M7
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A payload under a `Spec` of `pod-confine` can send a signal to each
process of its user outside its Landlock domain, connect to an abstract
Unix socket of the host (a session bus, an X server), and send UDP to
each address. The file and TCP rules of Landlock do not cover these, and
the default deny list has no rule for them. A profile with `net.ports`
reads as a closed network, and UDP stays open.

## Premise

- Read: Landlock ABI 6 (Linux 6.12) adds the scopes
  `LANDLOCK_SCOPE_SIGNAL` and `LANDLOCK_SCOPE_ABSTRACT_UNIX_SOCKET`
  (`linux_raw_sys::landlock`) in `landlock_ruleset_attr.scoped`; T-108
  sets `scoped` to 0. Landlock ABI 7 has no UDP right.
- Not measured: the effect of the scopes on the payloads of podvm (a
  shell that signals its own children stays in its domain).

## Approach

`Spec::scope` (on in `Spec::new()`): the compile sets both scopes where
the ABI is 6 or newer, and the README names the ABI under which the field
gives nothing. `Spec::udp` (free in `Spec::new()`): where it is closed, the
deny list gets `socket` of `AF_INET` and `AF_INET6` with `SOCK_DGRAM`
(`EACCES`); `Deny` then needs a rule on the equal values of two arguments.
Tests in `tests/apply.rs`: a `kill` of the parent gets `EPERM`, and a UDP
socket gets `EACCES`. Ask podvm by a COORD issue whether its profiles need
a key for each.

## Decision

Calls C61 (the io_uring calls in the default list and with each closed
socket), C62 (a closed UDP is a refusal on a target with `socketcall(2)`)
and C63 (`ENOPROTOOPT` for an MPTCP socket under a TCP list), in
`docs/decisions.md`.

## Prove

```sh
cargo test -p pod-confine --all-features
```

## Done

2026-11-11, `dc36af5` (the code and the tests) and the commit after it
(the plants, the documents and the record).

- `Spec` has two new fields (breaking: a struct literal of `Spec` needs
  them). `scope` (on in `Spec::new()`; `no_scope()`) sets
  `LANDLOCK_SCOPE_SIGNAL` and `LANDLOCK_SCOPE_ABSTRACT_UNIX_SOCKET` where
  the ABI is 6 or newer (`SCOPE_ABI`, `spec::SCOPES`,
  `Compiled::scoped()`); under ABI 6 it gives nothing. `udp` (true in
  `Spec::new()`; `close_udp()` sets false): where it is false, `socket(2)`
  of `AF_INET` and `AF_INET6` with `type & SOCK_TYPE_MASK == SOCK_DGRAM`
  gets `EACCES` (`Deny::udp()`), and the io_uring calls get `EPERM`.
  `Spec::deny_rules()` gives the rules of the filter: `deny`, then the
  rules of the switches.
- A closed UDP on a target with `socketcall(2)` (i686, s390x, powerpc64)
  is a refusal by name (call C62).
- A finding of the work, fixed in place: Landlock checks TCP sockets only
  (`sk_is_tcp` in `security/landlock/net.c`). On this host (Linux 6.18,
  ABI 7, `net.mptcp.enabled` 1) an MPTCP socket connected to a port outside
  the connect list of a ruleset, where a TCP connect got `EACCES`. A TCP list
  now adds `socket(IPPROTO_MPTCP)` with `ENOPROTOOPT` (`Deny::mptcp()`,
  call C63). The other sockets that Landlock does not see are T-213.
- `Deny` (breaking): `flags: Option<(u8, u32)>` is now `when: Vec<Arg>`:
  `Arg::AnyBit` (`when_flags(index, mask)`) and `Arg::Equal`
  (`when_equal(index, mask, value)`, with `BPF_ALU_AND_K`); each condition
  must hold. A rule whose conditions do not hold loads the number again and
  gives the call to the next rule of its number (before: `ALLOW`), so two
  rules share one number; a rule after a rule of its number with no
  condition is left out. The block of one flag condition keeps five
  instructions. The default list adds `io_uring_setup`, `io_uring_enter`
  and `io_uring_register` with `EPERM` (call C61): 79 instructions on
  x86_64, 73 before. The test `the_first_rule_of_a_number_wins` keeps its
  name and now proves the fall-through.
- `pod-hostprobe`: `BPF_ALU_AND_K`, the two scopes, `AF_UNIX`, `AF_INET6`,
  `SOCK_DGRAM`, `SOCK_TYPE_MASK`, `IPPROTO_MPTCP` (the feature `net` of
  `linux-raw-sys`), `SYS_SOCKETCALL` where the kernel has it, and the
  io_uring numbers.

Tests: `cargo test -p pod-confine --all-features`: 28 unit tests and 11 in
`tests/apply.rs`; each passes on this host (Landlock ABI 7, MPTCP on; no
check skipped). New in `tests/apply.rs`: with the scopes,
`kill(getppid(), 0)` and a connect to an abstract Unix socket of the
parent get `EPERM` and a signal to the child itself passes (with
`no_scope()` each passes); with UDP closed and an empty deny list,
`socket(AF_INET, SOCK_DGRAM)` and `socket(AF_INET6, SOCK_DGRAM |
SOCK_CLOEXEC)` get `EACCES`, `io_uring_setup` gets `EPERM`, and a TCP
socket and a Unix datagram socket pass; under a TCP list an MPTCP socket
gets `ENOPROTOOPT` and a TCP connect inside the list passes. A host with an
ABI under 6 skips the check of the scopes by name, and a host with no
MPTCP the check of MPTCP. `cargo test -p pod-enter --all-features --test
confine`: 7 pass. `cargo test -p pod-hostprobe --lib`: 110 pass. Clippy
of `pod-confine` is clean on i686 and aarch64 musl too. Plants (group
`confine`, each caught): `confine-scope-unset`, `confine-udp-open`,
`confine-udp-type-unmasked`, `confine-udp-io-uring-open`,
`confine-rule-no-fall-through`, `confine-rule-one-condition`,
`confine-mptcp-open`, `confine-socketcall-silent`; the patch of
`confine-absent-runs-unconfined` is made again on the new `apply`, and
the three plants of T-108 are caught. `sh scripts/agent/check.sh`: each
line 0.

Open: podvm's profiles have no key for `scope` and `udp`. The question of
the Approach (a COORD issue `(to podvm)`) goes with the hand-off of the
release that carries this work.

# T-213: `pod-confine`: under a TCP list or a closed UDP, a payload still makes sockets that Landlock and the filter do not see

**Source:** T-209 (a finding of its work)
**Category:** defect
**Milestone:** M7
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Landlock checks TCP sockets only (`sk_is_tcp`), up to ABI 9. T-209 closes
MPTCP under a TCP list and UDP by `Spec::udp`. Other sockets still reach
the network past a TCP list or a closed UDP: SCTP (`IPPROTO_SCTP`, and
`SOCK_SEQPACKET` of `AF_INET` with protocol 0), SMC (`AF_SMC`, and
`IPPROTO_SMC` of Linux 6.11) with its TCP fallback, RDS over TCP, RxRPC
over UDP, VSOCK to the host, and raw and packet sockets where the payload
holds `CAP_NET_RAW`. The kernel can load the module of such a family at
the first `socket(2)`. On a target with `socketcall(2)` (i686, s390x,
powerpc64), the MPTCP rule of T-209 has a gap: a payload makes an MPTCP
socket through `socketcall`, whose arguments a filter cannot read. A
payload also connects to each Unix socket of a path that its user can
write (a system bus, a socket of a container engine): the ruleset handles
the file rights of ABI 5 and lower only.

## Premise

- Read: `security/landlock/net.c` of Linux master (7.4-rc2): the bind,
  connect and send hooks check `sk_is_tcp` and `sk_is_udp` only. Landlock
  ABI 10 adds `LANDLOCK_ACCESS_NET_BIND_UDP` and
  `LANDLOCK_ACCESS_NET_CONNECT_SEND_UDP`, and ABI 9 adds
  `LANDLOCK_ACCESS_FS_RESOLVE_UNIX` (a connect to a Unix socket of a path
  made outside the domain gets `EACCES`; `include/uapi/linux/landlock.h`).
  `linux-raw-sys` 0.12.1 has none of the three.
- Measured on 2026-11-11 (Linux 6.18, ABI 7): an MPTCP connect passed a
  port rule (fixed in T-209); `socket(AF_INET, SOCK_STREAM, IPPROTO_SCTP)`
  gave `EPROTONOSUPPORT` (no module here).
- Not measured: SMC, RDS, RxRPC and VSOCK on the hosts of podvm.

## Approach

Where the spec closes a socket (a TCP list, or `udp: false`), allow a list
of socket families: `socket(2)` and `socketpair(2)` pass for `AF_UNIX`,
`AF_INET`, `AF_INET6` and `AF_NETLINK`, and each other family gets
`EAFNOSUPPORT`. For `AF_INET` and `AF_INET6`, a type other than
`SOCK_STREAM` and `SOCK_DGRAM` fails, and a `SOCK_STREAM` with a protocol
other than 0 and `IPPROTO_TCP` fails. This needs a "not equal" condition in
`Deny` (a jump with its targets swapped). Where the ABI is 10 or newer,
close UDP with the Landlock UDP rights too: the LSM sees a socket of
io_uring and of `socketcall`. Where the ABI is 9 or newer, handle
`LANDLOCK_ACCESS_FS_RESOLVE_UNIX` (`handled_fs`), and give it to the paths
of a rule with `WRITE` or with a new access. On a target with
`socketcall(2)`, ask podvm
by a COORD issue: a refusal of a TCP list there, or a deny of
`socketcall` under a TCP list.

## Prove

```sh
cargo test -p pod-confine --all-features
```

## Done

2026-11-12, `4b5d13a` (the code and the tests), `6766940` (the plants).

- `Deny::when_not_equal` (`Arg::NotEqual`): a jump on a match to the
  next rule of the number. `Deny::families()`: `socket(2)` and
  `socketpair(2)` of a family other than `AF_UNIX`, `AF_INET`, `AF_INET6`
  and `AF_NETLINK` get `EAFNOSUPPORT`; `socket(2)` of IP of a type other
  than `SOCK_STREAM` and `SOCK_DGRAM` gets `ESOCKTNOSUPPORT`; a
  `SOCK_STREAM` of IP of a protocol other than 0 and `IPPROTO_TCP` gets
  `EPROTONOSUPPORT`. `Spec::deny_rules` adds them where the spec closes a
  socket, after the MPTCP rule, so MPTCP keeps `ENOPROTOOPT`.
- ABI 9: `handled_fs` handles `RESOLVE_UNIX`; `Access::WRITE` gives it,
  and it is a right of a file. ABI 10: a closed UDP handles
  `BIND_UDP` and `CONNECT_SEND_UDP` with no port rule. The values come
  from `include/uapi/linux/landlock.h` of Linux 7.4-rc2 (bits 16, 2 and 3;
  `pod_hostprobe::sys`), which has ABI 12. This host has ABI 7: only the
  compile of ABI 9 and 10 is tested.
- On a target with `socketcall(2)` the rules of a TCP list stay void for
  a socket made through it, as before; the question goes to podvm with
  the release.
- Tests: `a_not_equal_condition_holds_where_the_argument_differs`,
  `the_family_rules_close_each_socket_that_landlock_does_not_check`,
  `the_rights_of_abi_9_and_10_follow_write_and_a_closed_udp`, the switches
  test, the ABI test of `spec`, and `tests/sockets.rs`
  (`a_tcp_list_closes_the_sockets_that_landlock_does_not_check`: confined,
  `[EAFNOSUPPORT, EAFNOSUPPORT, ESOCKTNOSUPPORT, ESOCKTNOSUPPORT,
  EPROTONOSUPPORT, 0, 0, 0, 0]` for packet, VSOCK, raw IP, SCTP over
  `SOCK_SEQPACKET`, an SCTP stream, TCP, UDP, Unix and netlink; with no
  family rule the first two and the raw socket open). `cargo test -p
  pod-confine --all-features`: 32 unit tests, 12 of `apply`, 1 of
  `sockets` pass. Plants: `confine-families-open` and
  `confine-not-equal-as-equal` are caught; four plants of T-209 follow the
  code and are caught.

# T-216: `pod-enter`: `a_descriptor_passed_onto_its_own_number_reaches_the_payload` failed one time in a run of the workspace's tests

**Source:** the run of `sh scripts/agent/check.sh` before the push of T-025 and T-209
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

In one run of `cargo test --workspace --all-features` (2026-11-11, the
check of the merge of T-025 and T-209), the test
`a_descriptor_passed_onto_its_own_number_reaches_the_payload` of
`crates/pod-enter/src/tests.rs` failed: the payload `sh -c "echo passed
>&W"` exited 2 (the shell had no descriptor `W`). Ten runs of
`cargo test -p pod-enter --all-features --lib` after it passed (167
tests each). The code of the test and of `Fds.pass` did not change in the
merge.

## Premise

- Read: the test (a pipe with `O_CLOEXEC`, the write end passed onto its
  own number, the child clears the close-on-exec flag), and the payload
  `/bin/sh -c "echo passed >&W"`.
- Measured: `/bin/sh` here is dash, and dash takes `>&N` for one digit
  only: `echo passed >&12` exits 2 with `Syntax error: Bad fd number`.
  Under the load of the workspace's tests the pipe gets a number of two
  digits; alone it gets one digit. No race of descriptors: no other test
  of the process closes or `dup2`s onto a number of another one.

## Approach

Search the tests of `pod-enter` (and of `pod-hostprobe` that run in the
same process) for a `close` of a number after its owner closed it, and
for each close of a range in the test process. Make each test own its
descriptors (`OwnedFd`) so that a number is closed once. Prove it with a
loop of the test under load (`stress`, or the workspace's tests in a
loop) that fails before the fix.

## Prove

```sh
cargo test -p pod-enter --all-features --lib
```

## Done

2026-11-11. The test moves the write end to a number of 40 or more
(`F_DUPFD_CLOEXEC`) and the payload writes through `/proc/self/fd/W`, so
each run takes the case of two digits and the shell takes each number.
With `>&W` the test now fails at each run (exit 2); with the path it
passes. Plant `enter-same-fd-dash-digit` (the old `>&W`) is caught.

# T-221: `pod-confine`: a payload that runs as root keeps its capabilities, and reads the environment of its unconfined ancestors past the Landlock domain

**Source:** podrunner's T-042 (a direct message of 2026-11-11: as root, a confined payload reads `/proc/PID/environ` of a process outside its domain)
**Category:** defect
**Milestone:** M7
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod_confine::apply` set `no_new_privs`, the Landlock ruleset and the
seccomp filter, and kept the capabilities of the payload. A confined
payload that runs as root then reads `/proc/PID/environ` of its
unconfined ancestors of the same uid (podrunner's shim and podrunner
itself; for podvm, its launcher and its supervisor) past the Landlock
domain. podrunner found it (its T-042, a direct message); as `nobody` the
read is refused. podvm's units can run their payload as root.

## Premise

- Read: podrunner's case (Linux 6.18.44, ABI 7, uid 0 in the first user
  namespace, `CapEff` with each capability but `CAP_SYS_RESOURCE`): its
  confined payload reads the environment of the shim and of the test
  process, its unconfined ancestors, and not of PID 1.
- Measured here (the same kernel, as root, `/proc` readable by the
  rules), a child that reads the environment of its parent, the test
  process: with no confinement it reads; confined with no capability,
  `EACCES`; confined with each capability kept, it reads; with one
  capability kept, it reads with `CAP_SYS_ADMIN` (21) or `CAP_PERFMON`
  (38) alone, and not with `CAP_SYS_PTRACE` (19) or any other one. The
  parent with `PR_SET_DUMPABLE` 0 changes nothing.
- PID 1 here refuses `/proc/1/environ` to root with no confinement: a test
  on it shows nothing of the domain.

## Approach

A switch of `Spec` (on in `Spec::new()`): `apply` drops each capability of
the bounding set, then the effective, permitted and inheritable sets and
the ambient set, before the ruleset, with no allocation (`prctl
PR_CAPBSET_DROP` for each, `capset` with zero, `PR_CAP_AMBIENT_CLEAR_ALL`).
A spec that names a capability to keep keeps that one. Tests in
`tests/apply.rs`, as root only (a skip by name else): a confined child
gets `EACCES` for `/proc/1/environ`, and its `/proc/self/status` shows
`CapEff: 0`. A plant that keeps the capabilities. Tell podvm and podrunner
in the hand-off.

## Prove

```sh
cargo test -p pod-confine --all-features
```

## Correction

2026-11-11. The test of the drop skips as another user, and the GitHub
runners do not run as root: `plants.yml` missed the plant
`confine-capabilities-kept` (runs 43061056454 and 43066781733), and `ci`
never ran the test. `scripts/ci/root-confine-tests.sh` builds the test
binary of `tests/apply.rs` as the user and runs it as root (`sudo -n` on
a runner; as it is where the caller is root), and a skip line fails it.
The step "The tests of pod-confine as root" of the job `test` of `ci.yml`
and the plant run it. The plant is caught here (exit 1).

## Done

2026-11-11. `pod_hostprobe::sys` has `capget`, `capset`, `capbset_drop`,
`ambient_clear` and the numbers `CAP_SETPCAP`, `CAP_SYS_PTRACE`,
`CAP_SYS_ADMIN`, `CAP_PERFMON` (`sys/caps.rs`). `Spec::keep_caps` (0,
none, in `Spec::new()`), `keep_cap(n)`, `DOCKER_CAPS`; `apply` drops each
capability that the mask does not name after `no_new_privs` and before
the ruleset: the bounding set where the thread holds `CAP_SETPCAP`, then
`capset` of the three sets, then the ambient set (`EINVAL` of an old
kernel passes). `Call` has `CapGet`, `CapBoundingDrop` (its index is the
capability), `CapSet`, `CapAmbientClear`. The probe's child drops them
too. Test `a_confined_root_keeps_only_the_capabilities_of_the_spec` (root
only): the parent's environment reads with no confinement; confined with
no capability it is `EACCES` and the effective and permitted sets are
empty; with `DOCKER_CAPS` it is `EACCES` and no capability out of the set
stays; with `CAP_SYS_ADMIN` kept it reads, and that capability is the one
kept. `cargo test -p pod-confine --all-features`: 28 unit tests and 12 in
`tests/apply.rs` pass; `cargo test -p pod-enter --all-features --test
confine`: 7 pass. Plant `confine-capabilities-kept` (no drop) is caught;
the patches of `confine-absent-runs-unconfined` and `confine-scope-unset`
were made again after the change of `apply.rs` (`plant-each.sh --apply`
found them stale) and are caught. Breaking: `Spec` has the field
`keep_caps`, and a confined root payload keeps no capability unless the
spec names it (`DOCKER_CAPS` for docker's set; keep neither
`CAP_SYS_ADMIN` nor `CAP_PERFMON`).

# T-227: `pod-enter`: a rule of `Plan.confine` misses a path that the child mounts after the compile (PodUtils/podvm#267)

**Source:** PodUtils/podvm#267 (COORD-048 of podvm, found by PodUtils/podvm@T-1658 at `v0.25.0`)
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

On the namespace rung, a confined payload cannot write `/tmp`, although
the spec gives `/tmp` read and write. podvm's run at `v0.25.0`:

```text
$ podvm run --rm --podvm-confine='write=/tmp' busybox:musl sh -c 'echo x > /tmp/a; ls -ld /tmp'
sh: line 0: can't create /tmp/a: Permission denied
drwxrwxrwt    2 0        0               40 Nov 11 21:18 /tmp
```

The `/tmp` of the payload is the tmpfs that the namespace rung mounts in
the child (size 40, mode 1777); the `/tmp` of the rootfs is a directory
of mode 1775. The same run with no spec writes `/tmp`. podvm's reading:
`pod_enter::confine::compile` opens each path of the spec before the fork
(`Spec::compile_in`, `RESOLVE_IN_ROOT` under the root descriptor), so the
rule holds the directory of the rootfs; the child then mounts the tmpfs
on it, and no rule names the root of the tmpfs. Each path that the child
mounts after the compile has the same defect. podvm asks: open the paths
of the rules in the child, after its mounts and its root change and
before `apply` (an `open(O_PATH)` of a prepared path allocates nothing),
and keep the checks of the compile before the fork (the ABI, the TCP
list, the count, a missing path refused by name); or take the root of
each mount that the child makes. podvm recommends the first, as it also
covers a mount that the caller adds later. podvm's profile `errand` gives
`?/tmp` write, and podvm takes the tag that has the fix.

## Premise

- Read: `crates/pod-enter/src/launch.rs` (the child of the namespace
  rung: `unshare(CLONE_NEWNS)`, `/` private and recursive, the tmpfs on
  the `/tmp` of the image, then the `chroot` by path and the device and
  inode check), `crates/pod-enter/src/confine.rs` and
  `crates/pod-confine/src/compile.rs` (the rule keeps the descriptor of
  the compile). The namespace rung mounts one tmpfs, and no volume and no
  bind. The caller of a ladder rung makes its mounts before the call, so
  the compile already sees them.
- Measured on Linux 6.18.44 (Landlock ABI 7), as root, with a C program:
  a directory `D/tmp`, and a rule (read and write) on a descriptor of it
  that opens before a tmpfs mount on it, in a private mount namespace.
  - No mount: a create in `D/tmp` passes.
  - A tmpfs on `D/tmp`: with the rule on the directory under the mount,
    `EACCES`; with a rule on the root of the tmpfs (opened after the
    mount), it passes; with a rule on `D`, the parent of the mount point,
    it passes; in a subdirectory of the tmpfs, with the rule on the
    directory under the mount, `EACCES`.
  - A bind mount of `D/bsrc` on `D/bdst`: a rule on `bsrc` covers a create
    in `bdst`; a rule on `bdst` (the directory under the mount) does not
    (`EACCES`).
  - After a `chroot` by path into `D`: the same results.
- The measured cause: the walk of Landlock goes from the root of a mount
  to its mount point, and continues at the parent of the mount point. It
  does not read a rule on the mount point itself, which the mount hides
  (security/landlock/fs.c, `is_access_to_paths_allowed`: after
  `follow_up`, "Ignores hidden mount points"). Thus a rule on the `/tmp`
  of the image never covers the tmpfs on it. The mount namespace and the
  `chroot` by path are not the cause: a descriptor that opens in the
  namespace of the caller covers its directory in the new namespace (the
  case with no mount passes after the `unshare`), as the rule holds the
  inode and not the mount.
- Call C57 says that the tmpfs "stays under a rule on that directory, as
  Landlock walks up through the mount point". The measurement disproves
  it.
- Not measured: a ladder rung with a confinement.

## Approach

`pod-confine`: each rule keeps its path as a C string from the compile.
`Compiled::close_paths()` closes the descriptor of each rule after the
checks of the compile; `Compiled::open_paths()` opens the path of each
rule with no descriptor as `O_PATH | O_CLOEXEC`, in the view of the
caller (its mounts and its root), with no allocation. A failed open is a
`Refusal` with a new call `Call::OpenPath` and the index of the rule. The
compile keeps its checks. `pod-enter`: the entry closes the descriptors
after the compile, so that no rule crosses the fork; the child opens the
paths after the passed descriptors, its mounts, its root change and its
`chdir`, before the limits and `apply`, on each entry. A refusal goes
through the readiness pipe as step 15 with the path of its rule. Tests in
`tests/confine.rs`: the namespace rung with a spec that gives `/tmp`
write: a write into `/tmp` passes and lands on the tmpfs, and a write
into `/var` and into `/` of the image fails with `EACCES`; the same on the
chroot sequence and on the entry with no chroot; a rule on a path that
the tmpfs hides is a refusal by name. The rungs with a chroot need root:
a script runs the test binary as root in CI. A plant that keeps the
descriptors of the compile. A new call corrects call C57.

## Prove

```sh
cargo test -p pod-confine --all-features
cargo test -p pod-enter --all-features --test confine
sh scripts/ci/root-enter-confine-tests.sh
sh scripts/plant-each.sh enter-confine-rule-under-a-mount
```

## Done

2026-11-11, `ec31d6c` (the fix and the tests), `785ced7` (the plants),
and the commit of this section (the documents and call C68).

`pod-confine`: each `Rule` keeps its path as a C string from the compile.
`Compiled::close_paths()` closes the descriptor of each rule (its `fd` is
then -1); `Compiled::open_paths()` opens the path of each rule with no
descriptor as `O_PATH | O_CLOEXEC` in the view of the caller, with no
allocation, and a failed open is a `Refusal` of the new call
`Call::OpenPath` (code 11, `open(O_PATH)`) with the index of its rule.
`Refusal::describe` names the path. The compile keeps each check.
`pod-enter`: `confine::compile` calls `close_paths` after the compile, in
place of `keep_clear_of`; the child calls `open_paths` after the passed
descriptors, the mounts of the namespace rung, the root change and the
`chdir`, before the limits and `apply`, on each entry. A refusal is step
15 of the readiness pipe.

The test that failed on the code before the fix:
`a_rule_covers_the_tmpfs_of_the_namespace_rung` (the namespace rung gave
`/tmp/a=-13 /var/a=-13 /a=-13`; it now gives `/tmp/a=0 /var/a=-13
/a=-13`, the write lands on the tmpfs and not in the image, and the chroot
sequence gives the same), and
`a_rule_on_a_path_that_the_tmpfs_hides_is_refused` (the payload ran with
a rule on the directory under the tmpfs; now `the confinement failed at
open(O_PATH) for the path "/tmp/hidden": ENOENT (2)`). Also new:
`a_write_rule_holds_on_the_entry_with_no_chroot`, and the unit test
`the_paths_close_after_the_compile_and_open_again`.

`cargo test -p pod-confine --all-features`: 29 unit tests and 12 in
`tests/apply.rs` pass; `cargo test -p pod-enter --all-features`: 167 unit
tests, 5 in `tests/bounded_payload.rs`, 10 in `tests/confine.rs` (before
the fix 8 passed and 2 failed) and 2 in `tests/tty_refusal.rs` pass, as
root with no skip. `sh scripts/ci/root-enter-confine-tests.sh`: 10 pass
as root; the step "The confinement tests of pod-enter as root" of the
job `test` of `ci.yml` runs it, as the rungs with a chroot skip as
another user. `sh scripts/ci/root-confine-tests.sh`: 1 passes. `cargo
clippy -p pod-confine -p pod-enter --all-targets --all-features -- -D
warnings` and `cargo fmt --all --check` pass. Plants (run by hand with a
target of this work): `enter-confine-rule-under-a-mount` (the
descriptors of the compile cross the fork) is caught (`/tmp/a=-13`);
`enter-confine-rule-on-a-passed-number` of T-108 was stale, as no rule
descriptor crosses the fork now: its defect is now a child that opens the
paths before the passes, and it is caught (`EINVAL` for a rule on a
passed `/dev/null`); `enter-confine-not-applied` is still caught;
`sh scripts/plant-each.sh --apply`: 0 stale.

The namespace rung mounts one tmpfs and no volume or bind; the fix
covers each mount that a child makes on the path of a rule. Breaking:
`Call` has the variant `OpenPath`; `Rule` is no longer `derive(Debug)`
but has its own `Debug`; a `Compiled` of `pod-enter` holds no rule
descriptor before the fork.

# T-240: `pod-enter`: `release_tmpfs` leaves a busy tmpfs mounted and its directory in the store

**Source:** the run of `sh scripts/agent/check.sh` before the push of T-213 (`tmpfs_stages_onto_a_mount_or_refuses_naming_it` failed one time)
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`release_tmpfs` unmounted with `umount2(dir, 0)`. A process that holds a
descriptor or a directory in the tmpfs (a child of the payload that runs
on, or a fork of another thread of the caller) makes that unmount fail
with `EBUSY`; the removal then empties the tmpfs and cannot remove its
mount point. The pages stay, and the next run meets the directory. In a
run of the workspace's tests, the test
`tmpfs_stages_onto_a_mount_or_refuses_naming_it` failed at
`assert!(!dir.exists())`: another test of the binary forked while the
stage held a descriptor in the mount.

## Premise

- Read: `crates/pod-enter/src/stage.rs` (`stage_tmpfs`, `release_tmpfs`)
  and `pod_hostprobe::sys::umount`.
- Measured: a descriptor held open in the tmpfs makes the old release
  leave the directory (the new test fails on the old code).

## Approach

`pod_hostprobe::sys::umount_detach` (`MNT_DETACH`): the mount leaves the
tree at once, and the kernel frees it when the last holder goes. The
release and each cleanup path of `stage_tmpfs` use it. A test holds a
descriptor in the tmpfs across the release.

## Prove

```sh
cargo test -p pod-enter --lib -- stage::tests
```

## Done

2026-11-12. `umount_detach` and `MNT_DETACH` in `pod-hostprobe`;
`release_tmpfs` and the two cleanup paths of `stage_tmpfs` detach. The
test `a_release_frees_a_tmpfs_that_a_descriptor_holds` failed on the old
release and passes; `cargo test -p pod-enter -p pod-hostprobe --lib`:
168 and 111 pass.

# T-241: `pod-confine`: the permissions and the quiet flags of Landlock ABI 11 and 12

**Source:** T-213 (a reading of `include/uapi/linux/landlock.h` of Linux 7.4-rc2)
**Category:** feature
**Milestone:** M7
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

The seccomp list of `pod-confine` denies the namespace and mount calls by
number, and `apply` drops the capabilities that a spec does not keep. A
filter sees no call behind io_uring or `socketcall(2)`, and reads no
argument behind a pointer (`clone3`). Linux 7.4 (Landlock ABI 12) has
`LANDLOCK_PERMISSION_NAMESPACE_USE` and
`LANDLOCK_PERMISSION_CAPABILITY_USE` with `LANDLOCK_RULE_NAMESPACE` and
`LANDLOCK_RULE_CAPABILITY`: the LSM denies each namespace type and each
capability that no rule allows, on each kernel path. The ruleset of ABI
10 and later also has `quiet_access_fs`, `quiet_access_net` and
`quiet_scoped` (no audit record for a denial).

## Premise

- Read: `include/uapi/linux/landlock.h` and
  `security/landlock/syscalls.c` of Linux 7.4-rc2 (`landlock_abi_version
  = 12`; `struct landlock_ruleset_attr` has `handled_permissions`).
- Not measured: a kernel with ABI 11 or 12; this host has ABI 7.

## Approach

From ABI 12, `Spec::compile` handles both permissions: a namespace rule
for no type (the default deny list denies them all), and a capability
rule for each bit of `keep_caps`. The seccomp rules and the capability
drop stay for the older kernels. `pod_hostprobe::sys` gets the rule
types and the larger `LandlockRulesetAttr`. A test of the compile; a run
on a 7.4 kernel in CI where a runner has one.

## Prove

```sh
cargo test -p pod-confine --all-features
```

# T-250: `pod-supervise`: the test of a payload that kills its launcher raced the launcher's word of the start

**Source:** the run of `ci.yml` at `30a01f0` (job `test`)
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`a_payload_that_kills_its_launcher_leaves_a_dead_record_and_no_count` of
`crates/pod-supervise/tests/tree.rs` (T-202) failed in CI at its `start`:
`the launcher exited and did not say whether the payload started`. The
payload killed its launcher at once, and a launcher killed before it says
that the payload started makes `start` fail. The test is of the record
after the start, not of that case.

## Premise

- Read: `crates/pod-supervise/src/launcher.rs` (the word of the start;
  `Class::Unavailable` when the launcher exits before it), the test.
- Not measured: the race on this host (25 runs of the binary passed
  before and after the fix).

## Approach

The payload waits for a file that the test writes after `start`
returned, then kills its launcher.

## Prove

```sh
cargo test -p pod-supervise --test tree
```

## Done

2026-11-12. The payload waits for `orphan.go`, which the test writes
after `start`; 25 runs of the binary pass. The case of a launcher killed
before its word stays a refusal of `start` (`Class::Unavailable`).

# T-262: `pod-confine`: a TCP list is refused on a target with `socketcall(2)` (PodUtils/podvm#276)

**Source:** PodUtils/podvm#276 (COORD-055 of podvm, the answer to GitHub #85)
**Category:** defect
**Milestone:** M7
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

On a target whose kernel has `socketcall(2)` (i686, s390x, powerpc64),
the filter does not see a socket made through it: the MPTCP rule and the
rules of the families of a TCP list do not hold there (T-213). A closed
UDP is refused there by name; a TCP list was taken. podvm releases i686
and powerpc64le builds, and a profile with `net.ports` gives a TCP list
on each target. podvm asks for the same refusal of a TCP list, in
`pod-confine`, so that each consumer gets the same answer.

## Premise

- Read: PodUtils/podvm#276; `crates/pod-confine/src/compile.rs`
  (`deny_rules_on`, `SOCKETCALL`).
- Not measured: a payload on i686 that makes an MPTCP socket through
  `socketcall` under a TCP list (no i686 kernel here).

## Approach

`Spec::deny_rules_on` refuses a spec with a TCP list (`connect` or
`bind`) where the target has `socketcall(2)`, with `Class::Unsupported`
and a reason that names the gap; the test of the refusal for each list;
a plant that takes the list there.

## Prove

```sh
cargo test -p pod-confine --all-features --lib -- a_tcp_list_is_refused_where_the_kernel_has_socketcall
sh scripts/plant-each.sh confine-tcp-list-through-socketcall
```

## Done

2026-11-12. `crates/pod-confine/src/compile.rs`: a TCP list on a target
with `socketcall(2)` is `Class::Unsupported` ("the spec holds a TCP list,
and the kernel of this target has socketcall(2)"). The test
`a_tcp_list_is_refused_where_the_kernel_has_socketcall` (a `connect` list
and a `bind` list; the compile on the build target agrees with
`SOCKETCALL`); `the_switches_of_the_spec_add_their_rules` reads the rules
of a TCP list with no `socketcall`. `cargo test -p pod-confine
--all-features`: 33 + 12 + 1 passed. The plant
`confine-tcp-list-through-socketcall` is caught. Breaking: a consumer that
compiles a TCP list on i686, s390x or powerpc64 gets a refusal.

# T-266: `pod-guest`: the provision writes its image with `qemu-img convert`; `qemu-img commit` takes no output file (PodUtils/podvm#277)

**Source:** PodUtils/podvm#277 (COORD-056 of podvm, for PodUtils/podvm@T-1641)
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`podvm windows setup` booted and provisioned the ValidationOS guest under
KVM, then failed: `qemu-img commit -f qcow2 run.qcow2 base.podvm.qcow2`
answers "Expecting one image file name" (podvm's run 43148947380, QEMU
10.2.1). `commit_argv` of `crates/pod-guest/src/plan.rs` read the synopsis
as `commit [-b BASE] [-F FMT] FILENAME [OUTFILE]`. `qemu-img commit` has
no output file: it writes an overlay into its backing file, in place. The
unit test checked the argv alone, so it passed.

## Premise

- Read: PodUtils/podvm#277; `qemu-img --help` (8.2.2): `commit [...]
  filename`, one file; `convert [...] [-O output_fmt] filename
  output_filename`.
- Measured here (qemu-img 8.2.2): a qcow2 overlay over a VHDX base;
  `qemu-img commit -f qcow2 run.qcow2 out.qcow2` exits 1 with "Expecting
  one image file name"; `qemu-img convert -f qcow2 -O qcow2 run.qcow2
  out.qcow2` exits 0, and `qemu-img info` of `out.qcow2` names no backing
  file.
- Not measured: the provision of ValidationOS with the fix (podvm runs
  `kvm.yml` again with the tag).

## Approach

`convert_argv` in place of `commit_argv`: `qemu-img convert -f qcow2 -O
qcow2 OVERLAY OUT` reads the chain and writes a new image with no
backing file; the base is not written. A test that runs `qemu-img` and
`qemu-io` of the host: a raw base, an overlay, a write into the overlay,
the convert; the image stands alone and holds the base and the write, and
the base keeps each byte. `guest.yml` and the plant require the tools.

## Prove

```sh
POD_GUEST_TEST_QEMU=required cargo test -p pod-guest --all-features --test convert
sh scripts/plant-each.sh guest-commit-has-no-output-file
```

## Done

2026-11-12. `crates/pod-guest/src/plan.rs`: `convert_argv` (`qemu-img
convert -f qcow2 -O qcow2 OVERLAY OUT`); `provision` runs it. Breaking:
`commit_argv` is `convert_argv` (podvm re-exports it from
`podvm_windows`). `tests/convert.rs`
(`the_convert_writes_a_standalone_image_and_leaves_the_base`): passes
with qemu-img 8.2.2 here; with `POD_GUEST_TEST_QEMU=required` a host with
no `qemu-img` fails it. `guest.yml` sets the variable; `plants.yml`
installs `qemu-utils`. The plant `guest-commit-has-no-output-file` (the
argv of `commit` again) is caught: "Expecting one image file name".
`cargo test -p pod-guest --all-features --lib`: 89 passed. `guest.yml`
run 43154363052 (with `POD_GUEST_TEST_QEMU=required`): passed.

# T-320: `pod-extract`: a correct plain-tar layer is refused: the hash stops at the end marker (PodUtils/podvm#281)

**Source:** PodUtils/podvm#281 (COORD-060 of podvm, for PodUtils/podvm@T-1721).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`pod-extract` at `v0.30.0` refuses a correct uncompressed tar layer with
"digest mismatch". `layer::open_hashed` hashes the raw bytes that the
decompressor pulls through its `BufReader` of 64 KiB; both passes of
`extract_layers` stop at the end marker of tar, drop the stream and call
`verified`. GNU tar pads an archive to a record of 10 240 bytes after the
marker: when the marker is in one read of 64 KiB and the padding goes past
it, no read takes the padding, and the hash covers less than the blob.
The failure depends on where the marker falls, so `podvm import` of a GNU
tar fails at random (podvm's experiment 356 on arm64). podvm's
reproduction: one file of 60 000 bytes, `tar -cf` (71 680 bytes; the marker
ends at 61 952).

## Premise

- Read: `crates/pod-extract/src/layer.rs` (`open_hashed`, `HashedStream`)
  and `crates/pod-extract/src/lib.rs` (`extract_layers`, `verified`).

## Approach

Before each `verified`, read the rest of the raw blob into the hash: the
padding of tar, and the bytes after a compressed frame (a decoder can stop
at the end of its frame).

## Prove

```sh
cargo test -p pod-extract --all-features
```

## Done

2026-11-12. The commit that names T-320.

- `HashedStream` holds the raw reader (the file, hashed as each byte
  comes, behind its buffer of 64 KiB), which the decompressor reads too;
  `HashedStream::finish` reads it to its end into the hash. `verified`
  calls it before the digest counts, after each of the two passes. The
  bytes in the buffer were hashed as they came from the file, so the hash
  covers each byte once, for each compression.
- Test `a_tar_padded_to_its_record_after_the_end_marker_is_no_mismatch`
  (podvm's reproduction: one file of 60 000 bytes, the end marker at
  61 952, the padding to 71 680): it failed with the code before (the
  mismatch) and passes. `cargo test -p pod-extract --all-features`: 56
  passed; clippy is clean.
- The plant `extract-hash-stops-at-the-end-marker` (the call of `finish`
  dropped) is caught by that test.

podvm confirmed it on arm64: `arm.yml` run 43228497851 of podvm (`d4ed988e`, podcrates `v0.31.0`, `ubuntu-24.04-arm`); podvm closed PodUtils/podvm#281 and #282.

# T-321: `pod-enter`: `libc_beside` misses the aarch64 glibc of a Debian image: the search is depth-first from the end (PodUtils/podvm#282)

**Source:** PodUtils/podvm#282 (COORD-061 of podvm, for PodUtils/podvm@T-1721).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`pod_enter::abi::libc_beside` at `v0.30.0` gives `None` for a Debian
bookworm image on arm64: `PT_INTERP` is `/lib/ld-linux-aarch64.so.1`, `/lib`
is a link to `usr/lib`, and the library is in `/usr/lib/aarch64-linux-gnu/`.
`search_file` walked with a stack, the last name first, and stopped after
512 entries; `aarch64-linux-gnu` sorts before `apt`, `dpkg`, `gcc` and the
others, so the bound was spent first (on x86_64 `x86_64-linux-gnu` sorts
last and was found). The tree of `lib` and of `usr/lib` was walked two
times. podvm then declines the loader family for a dynamic glibc program
of a Debian or Ubuntu image on arm64.

## Premise

- Read: `crates/pod-enter/src/abi/search.rs` (`libc_beside`,
  `search_file`, `first_match`) and its tests.

## Approach

Each root resolved inside the root file system and walked once; first the
places of a multiarch layout (the name in a root and one directory under
it), with no bound; then the bounded walk, breadth-first. podvm's
reproduction as a test, for aarch64 and for x86_64.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Done

2026-11-12. The commit that names T-321.

- `search_file`: the roots `lib`, `lib64`, `usr/lib`, `usr/lib64`
  resolve inside the root (`resolve_dir_in`), and a real directory is
  walked once. First `NAME` in each root and in each directory one level
  under it (one look for each directory, no bound): the multiarch place.
  Then the walk of before, breadth-first (`VecDeque`), with its bounds of
  three levels and 512 entries. A breadth-first walk alone spends the
  bound in the directories that sort before `x86_64-linux-gnu`, so the
  multiarch look comes first.
- Test `the_multiarch_libc_is_found_beside_large_trees_of_a_merged_usr`
  (podvm's tree: `lib` a link to `usr/lib`, eight directories of 1 000
  files beside the triplet), for aarch64 (183) and x86_64 (62): the old
  search gave `None` on aarch64; now each gives its library. `cargo test -p
  pod-enter --all-features`: 169 passed; clippy is clean.
- The plant `enter-libc-search-misses-the-multiarch-dir` (no multiarch
  look, the walk from the end again) is caught by that test.

podvm confirmed it on arm64: `arm.yml` run 43228497851 of podvm (`d4ed988e`, podcrates `v0.31.0`, `ubuntu-24.04-arm`); podvm closed PodUtils/podvm#281 and #282.

# T-326: `pod-relay`: the trial of the blocking facade in podvm, for PodUtils/podvm@T-1678 (PodUtils/podvm#283)

**Source:** PodUtils/podvm#283 (COORD-062).
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

PodUtils/podvm@T-1678 replaces `PodUtils/podvm:crates/podvm-ssh/src/mux.rs`,
`PodUtils/podvm:crates/podvm-ssh/src/ws.rs` and the curl pairing of
`PodUtils/podvm:crates/podvm/src/remote/` with `pod_relay::blocking`.
`adoption/podvm/` holds no `pod-relay.patch` and no `pod-relay.run`, so
podvm's entry is blocked.

## Premise

- Read: `PodUtils/podvm:crates/podvm-ssh/src/mux.rs` names its wire
  `reverse-v1`: the relay's `hello` with `version` 1. `pod-relay` speaks
  the dialect 1 (`reverse::control::PROTO`, `pod_ws::handshake::REVERSE_PROTO`)
  and reads a peer that states none as 1 (`UNSTATED`).
- Read: `crates/pod-relay/README.md`, section "podvm": `blocking::Client::new(Config::new(ctx))`.

## Approach

The procedure of a trial, as T-026 for podnet: a clone of podvm at the
commit of `adoption/podvm/commit`; podvm's relay glue over
`pod_relay::blocking` with podvm's `Context`; the files that go; each
behaviour that changes for podvm's users; the files pod-relay.patch
and pod-relay.run in `adoption/podvm/` (podvm's own tests of its relay, and
its live wire where a stand-in serves it); `adoption.yml` passes the trial.

## Prove

```sh
sh scripts/adoption.sh podvm pod-relay
```

## Done

2026-11-12, partial: the trial of podvm passed on this host. The commit of
this record holds adoption/podvm/pod-relay.patch and `.run`, the new
`adoption/podvm/commit`, and the changes of `pod-relay` (calls C130 to
C134). What remains: `adoption.yml` at the push, and podvm's take.

- The commit of the trial: podvm's `main` at `c5b61b45`
  (`c5b61b457aabaaade832198585a83fbfba45511f`, its take of `v0.31.0`). No
  other trial of podvm is open, so `adoption/podvm/commit` moves to it
  (call C134). Each podcrates tag of podvm moves to `v0.32.0`.
- The patch (36 files, 848 lines in, 2,562 out): `PodUtils/podvm:crates/podvm-ssh` takes
  `pod-relay` (features `blocking` and `plain-ws`) and `pod-ws`; the module
  `mux` is the glue (`mux.rs`, `mux/node.rs`, `mux/origin.rs`, 505 lines
  with no test): `context()` (the TLS of `pod-tls` with podvm's host bundles,
  the proxy of the environment over `pod_proxy::Dialer`, `Cache::none()`),
  `run_node` over `Client::run_node` with `Pair::for_node`, the server of
  each session on a socketpair (`server::spawn_socket`, `Local::new` and
  `on_finish`), `NodeOptions::say` for podvm's lines and `--once`, and
  `run_operator` over `Client::run_operator` with `--ready-wait` and the
  10 s goodbye; no end-to-end channel on either leg (call C133). `ws.rs`,
  `ws/handshake.rs`, `ws/tests.rs`, `tls.rs` and `mux/operator.rs` go, with
  the unused `base64` pin. The fake relay of `tests/mux_two_client` keeps
  its own WebSocket server over `pod_ws::frame` and refuses a wrong token
  (403) and a second node (409) at the upgrade. podvm's record (the
  citations of the removed files, named at `c5b61b45`), its `SECURITY.md`,
  `PodUtils/podvm:docs/architecture.md`, `PodUtils/podvm:docs/code-map.md`,
  `PodUtils/podvm:docs/limits.md` and `PodUtils/podvm:docs/runtime-state.md` (the rows of `pod-relay` and `pod-ws`; `base64`
  leaves; `sha2` 0.10.9 comes with the crate) follow.
- `sh scripts/adoption.sh podvm pod-relay`: each of the 17 steps exits 0:
  the glue's unit tests and the binaries' (83, 2, 3, 6, 2 passed), the fake
  relay with the real binaries (14 passed), the SSH test of three
  authenticated sessions through `sshd` (1 passed; OpenSSH was installed on
  this host for it, and the step says so where a host has no `sshd`),
  podvm's `remote::` tests (25 passed), clippy of the workspace with `-D
  warnings`, rustfmt, the features in the tree, the removed files, no copy
  of the moved items, the build of the helpers, podvm's gate (`check-todo:
  ok`) after the runtime-state rows, `check-consumer-toolchains.py` (5 pins,
  0 below 1.99), and `check-static.sh` of `node` and `operator`.
- The wire stays `reverse-v1` (the `hello` of version 1, the crate's
  dialect 1); a relay of another dialect ends the node with exit 125.
- The behaviours that change for podvm's users: (1) a token under 8
  characters, and a name that starts with `-` or `.`, are usage errors
  (125); (2) the `hello` is a hint: a frame cap or a session count that
  podvm refused, an `open` or data before the `hello` no longer end the
  node; (3) a wrong token (`403`) ends a node at once with 125, where podvm
  tried again for ever; a `409` at the first registration is tried again for
  30 s, then 125; (4) the node's lines are the crate's ("registered as NAME
  via RELAY (node speaks reverse-v1)" with no frame cap and session count;
  "podvm-ssh: node: ..." for each end of a socket and each failed try with
  the next one); (5) a session past the `hello`'s `maxSessions` is refused
  with "the node has its N sessions", not "node is full", and is not in
  the count of refused sessions; (6) the operator's words: "the session
  never started: REASON (relay close CODE)", and "the node did not answer
  ready within N s"; a `bye` before `ready` no longer ends it at once (it
  waits `--ready-wait`); (7) the redial is the crate's (at once after a
  socket that served, then the backoff of the opener), with pings on each
  socket; (8) `--once` with a first try that gives no socket exits 125, as
  before, through the line of call C132.
- `pod-relay`: `Pair::for_node` (call C130), `NodeOptions::say` and
  `blocking::Say` (call C131), the line of each failed try of a node (call
  C132), and the note that a facade's runtime runs only inside its calls
  (the drain of a session that the relay closed ends at the drop of the
  client: the glue drops it before it counts). Tests: `tests/blocking_given.rs`
  (3) and `pair::given` (2). `cargo test -p pod-relay --all-features`: 394
  passed, 19 ignored; clippy of the workspace with all features: clean.
- Plants: 2 new (group `relay`): scripts/plants/relay-t326-silent-failed-try
  (call C132) and scripts/plants/relay-t326-facade-says-nothing (call C131),
  each caught on this host by its test of `tests/blocking_given.rs`, which
  stops its node when an assertion fails, so that a planted defect fails
  the test in 10 s and does not hold it. relay-t643-426-reconnects was stale
  after the change of `reverse::run`: its patch is made again on the same
  line, and it is caught. `sh scripts/plant-each.sh --apply`: 0 stale.
- Findings: podvm has no pairing code in `PodUtils/podvm:crates/podvm/src/remote/`;
  its drives pair with curl and give the tokens in the argv of curl (T-330).
  The take adds the resumable layer and the end-to-end channel to podvm's
  build, which its plain legs do not use (T-290).
- Not measured: the trial in `adoption.yml`; the live relay through the
  glue; the size of podvm's release binaries after the take.

podvm took the trial with `v0.32.0` at `15485d1b` (PodUtils/podvm#285,
2026-11-12): the patch applied on podvm's `main` (`git apply --3way`), and
each step of `pod-relay.run` passed there; PodUtils/podvm@T-1678 is done. No
`taken` line: `crates/pod-relay/SOURCES` has no block of podvm (the crate
came from podssh). The trial files left `adoption/podvm/`; the take is in
the map of `adoption/README.md`.

# T-328: GNU `tar -xz -C DIR` fails with "Cannot open" right after `mkdir -p DIR` in a podvm unit (podrunner's note)

**Source:** podrunner's session (its take of `v0.31.0`, PodUtils/podrunner@T-094): podvm `v0.2.0-beta.5` on the GitHub x86_64 host, runner-image run 43205758271 of podrunner.
**Category:** research
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

In a podvm unit, `mkdir -p DIR` then GNU `tar -xz -C DIR` of the runner
image failed with "Cannot open: No such file or directory". podrunner
works around it with `cd DIR` and `gzip -dc | tar -xf -`. The case is
not reduced. `tar -C` opens the members relative to a directory fd
(`openat`, `mkdirat` with a dirfd), so the cause can be in the path
layer of `pod-enter` or of podvm, not in tar.

## Premise

- Read: podrunner's note (the message of its session).
- Measured by podrunner (runner-image run 43230901394, x86_64, podvm
  `v0.2.0-beta.5`): in `/tmp` of a plain `podvm run` unit each form passed
  (`-C`, `-C -z`, `cd`, `cd` with `gzip -dc`, `cd -z`). The failure does
  not come back there. podrunner's next run measures each form under the
  path of the failed step (the work directory of the runner).
- Not measured: the tier of the unit (rootfs or machine), the syscalls
  of tar, and which crate translates them.

## Approach

1. Reduce: in a unit of podvm's rootfs tier, `mkdir -p d && tar -xf
   small.tar -C d` against a tar of one directory and one file; then the
   same with `-z`.
2. If it fails: trace the `openat`, `mkdirat` and `fchdir` of tar with
   their dirfd, and compare with the path layer of `pod-enter`; a test of
   the crate with the reduced case.
3. If it does not fail in the crate's layer: a COORD issue `(to podvm)`
   with the reduced case.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Done

2026-11-12. Reduced by podrunner (PodUtils/podrunner#70, run 43242367198):
in a unit of the supervise rung, `tar -xzf x.tgz -C /tmp/d` (an absolute
`-C`) fails, and each relative form passes. No crate of podcrates holds
the runtime of the supervise rung (`pod-hostprobe` selects it; `pod-enter`
enters the namespace, chroot and userland rungs): the cause is in podvm.
Relayed to podvm, with the case and a guess, on #102 (COORD-063, also to
podrunner).

# T-353: `pod-oci`: a pull from the CNCF distribution registry on the loopback; the live pull from ECR Public each week

**Source:** `docs/live-calls.md` (row L4); `services.yml` run 42803032733
(ECR Public gave 429).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`crates/pod-oci/tests/live.rs` pulls the pinned guest userland from ECR
Public each day. ECR Public limits the shared addresses of the runners
(429, "Data limit exceeded"), so the test skips on a 429 and proves
nothing on that day. The offline fixture
(`crates/pod-oci/tests/common/registry.rs`) is a small server that this
crate wrote: one manifest, plain HTTP, no index, no token. The bearer
token flow, an index of two platforms and the answers of a real registry
are proven only by the live pull.

## Premise

- Measured: `services.yml` run 42803032733 failed `ecr-public-registry
  oci-digest` with HTTP 429 (the log read 2026-11-12); T-142 met "Data
  limit exceeded" once.
- Read (2026-11-12): https://github.com/distribution/distribution/releases
  (v3.1.2, 2026-09-24, Apache-2.0); the image `registry:3.1.2`, index
  `sha256:82f6ff4a7f982960c8aa51617fea3aabc485df6e55cce80d22deb1de36f1bc3c`
  (20 MB for amd64).
- Not measured: the token auth of distribution (`auth: token` needs a
  token server that signs a JWT) with the client of `pod-oci`; a push of
  an index of two platforms by `docker buildx` with no emulator (each
  image `FROM scratch`).

## Approach

1. scripts/ci/registry-tests.sh (call C151): `registry:3.1.2` through
   `scripts/pull-image.sh` on 127.0.0.1:5000, with htpasswd auth, then the
   token auth against a token stand-in of the test (an HTTP stand-in of
   `pod-testkit` that signs with a key of the test). The script pushes an
   image of the test: an index of linux/amd64 and linux/arm64, each
   `FROM scratch` with one file.
2. A test target `distribution` of `pod-oci`: `pull::resolve` of the
   index for each platform, the config and the layer by digest, the
   refusal of a digest that does not match, and a 401 with no login. With
   no registry it skips, unless `POD_OCI_TEST_REGISTRY=required`.
3. `live.rs` runs each week (T-352). The daily fact is the watch
   `oci-digest` of `ecr-public-registry`.

## Decision

Call C186: the release binary of distribution in place of the image, and
the token server in the test target in place of `pod-testkit`. Call C187:
no login and no token goes over plain HTTP. Call C188: the made-up login
gets a comment in `.github/secrets-allow.txt`, and no line.

## Prove

```sh
sh scripts/ci/registry-tests.sh
cargo test -p pod-oci --all-features
sh scripts/plant-each.sh registry-skip-fails
```

## Done

2026-11-12, commit `54bb911`. The test target `distribution` of `pod-oci`
runs against the release of distribution 3.1.2
(`registry_3.1.2_linux_amd64.tar.gz`, SHA-256
`40df2224d410f72ae425c3371873b078bbdbda3b8b612be9571f0e6751f3acc8`, the
digest that GitHub gives for the asset) on 127.0.0.1 over HTTPS. The test
pushes an index of linux/amd64 and linux/arm64; `pull::resolve` gives the
index and the manifest of each platform, and the config and the layer come
by digest with the pushed bytes, under htpasswd and under token auth (one
token ask, with the login, for `repository:pod-oci/test:pull`). A wrong
password, a request with no login and a token ask with no login get 401.
A layer and a manifest changed in the store are `Refusal::Digest`. A
registry over plain HTTP that asks for a login gets none (C187; a new unit
test proves it offline too). `sh scripts/ci/registry-tests.sh`: 5 passed,
each line said; with no registry, `POD_OCI_TEST_REGISTRY=required` fails
(the plant `registry-skip-fails`). `cargo test -p pod-oci --all-features`:
90 unit, client 3, distribution 5 (skipped with no registry), proxy_pull 2,
registry_fixture 1; live 1 ignored. Row L4 of `docs/live-calls.md` names
the stand-in. Not measured here: the step in a run of `ci.yml` on GitHub.

# T-330: `pod-relay`: podvm's members that make, ask about and stop a pair, in place of the curl of its drives

**Source:** T-326 (call C134).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

PodUtils/podvm@T-1678 names "a pairing through curl in
`PodUtils/podvm:crates/podvm/src/remote/`". podvm has no such code: its `remote ssh
serve` and `connect` take the parts of a pair as flags, and its drives
make, ask about and stop a pair with curl
(`PodUtils/podvm:experiments/389-remote-ssh.sh`,
`PodUtils/podvm:experiments/387-mux-two-client.sh`): `POST /v1/pair`,
then `GET /v1/status/NAME` and `POST /v1/stop/NAME` with the connect
token and the stop token in a `-H` argument of curl, which other users of
the host can read in the list of processes. The trial of T-326 does not
replace them.

## Premise

- Read: the clause 4 of `PodUtils/podvm:experiments/389-remote-ssh.sh` at
  podvm `c5b61b45`: the pair's answer goes to a file and `jq` reads each
  token into a variable of the shell.
- Read: the facade has `Client::pair`, `Client::status(&Pair)` and
  `Client::stop(&Pair)`; `pair::store` keeps a pair in a private file under
  a label, and `pair::load` reads it back with its three tokens.
- Not measured: a pair of the live relay through the facade (the egress of
  a session reaches no relay).

## Approach

A patch for podvm (a second trial file of `adoption/podvm/`, after
pod-relay.patch): `podvm remote ssh pair --relay wss://HOST [--label L]`
over `Client::pair` and `pair::store` in podvm's state directory, which
prints the name and the expiry and no token; `status` and `stop` over
`pair::load` and `Client::status` or `Client::stop`; `serve` and `connect`
take `--pair L` beside the token flags; each new flag gets its row in
podvm's parity table. The drives of podvm then call these members. If a
part of the facade is missing (a label in podvm's own directory, a pair
with less than 10 minutes left for `stop`), add it here with its test.

## Prove

```sh
cargo test -p pod-relay --all-features --test blocking_plain
sh scripts/adoption.sh podvm pod-relay
```

# T-345: `pod-netlab`: the probe program of the guest, which measures each probe of issue 178

**Source:** T-207 (the rest of its work; PodUtils/podvm#260, issue 178)
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

Issue 178: "`sand net check` runs `guest_check.py` in the guest. It only
measures." The probes: "tcp4/6 per port, udp, dns-udp, whoami, srcport
(bound to 40001), proxy, rtt (best of three), bulk, udp-burst (100
datagrams, bounds at 4 sigma), icmp over a ping socket, hairpin,
resolve, nat64-*, dns64, isp-whoami, inbound from the world". The
verdicts: "ALLOW, DROPPED (no answer), REFUSED (reset or
port-unreachable), DENY (local errno), UNRESOLVED, TIMEOUT (connected,
then stalled)". L2: "An unconnected UDP socket never sees
port-unreachable; probes connect first." F20: the ping socket needs the
probing gid in `ping_group_range`. T-207 gives `pod_netlab::probes`, the
target of each probe (`Probe::target`), its expectation and `Measured`;
nothing measures.

## Premise

- Read: issue 178; `crates/pod-netlab/src/probe.rs` (the names, the
  ports, `TRIES`, `SRCPORT`, `BURST`, `BULK_BYTES`) and
  `crates/pod-netlab/src/judge.rs` (`Measured`).
- Not measured: the errno of each verdict on the guest's kernel (Alpine
  3.22, `6.12.110-0-virt`); the time limits under TCG.

## Approach

A module `measure` of `pod-netlab` behind a feature `measure` (std
sockets and libc, no tokio), and a small static binary for the guest
that podvm ships: each probe of `Probe`, with a connected UDP socket
(L2), a ping socket (`SOCK_DGRAM`, `IPPROTO_ICMP` and `ICMPV6`), the bind
of 40001 for `srcport`, the best of three connects for `rtt`, the time to
the last byte of `GET /bulk`, 100 datagrams for `udp-burst`, the guest's
listener on 2200 for `hairpin` and the inbound probes, and the map of
each errno and ICMP error to a verdict. One line of output for each probe
(`NAME VERDICT [addr=A] [port=P] [n=N]`), its reader into `Measured`
with a fuzz target, and loopback tests of each verdict (ALLOW, REFUSED,
DROPPED with a silent listener, TIMEOUT with a stalled one, DENY with a
family that has no route).

## Prove

```sh
cargo test -p pod-netlab --all-features
```

# T-346: `pod-netlab`: the world's services (`world.py`) over `pod-dns` and `pod-proxy`

**Source:** T-207 (the rest of its work; issue 178, acceptance item 5)
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

Issue 178: "The world (`net/world.py`, stdlib) replies `you=ADDR
port=PORT` on TCP 22, 25, 443, 7844, 8443 and HTTP 80 (`GET /bulk` is
256 KiB), runs an open CONNECT proxy on 3128, echoes UDP 9999, and serves
DNS on 53 (`*.world.test` A+AAAA, `v4only.` A, `v6only.` AAAA, DNS64
synthesis with `--dns64`)." F21: "A wildcard-bound UDP server answers
from the route's preferred address; the world replies with
`IPV6_PKTINFO`." Acceptance item 5: "The world's DNS and proxy come from
podcrates crates, or the reason is recorded." With `--cgnat`, the probe
`isp-whoami` asks the carrier's 100.64.0.1 port 80 (call C147).

## Premise

- Read: issue 178; `crates/pod-netlab/src/probe.rs` (`WORLD_TCP`,
  `ECHO_PORT`, `NAME_BOTH`, `NAME_V4_ONLY`, `NAME_V6_ONLY`,
  `dns64_answer`).
- Not read: whether `pod-dns` has a DNS server or only the wire codec of
  its client; whether `pod-proxy` or `pod-broker` serves an open CONNECT
  proxy with no policy.

## Approach

A module `world` of `pod-netlab` behind a feature `world` (or a binary
of the guest image): the TCP replies, the HTTP server with `/bulk`, the
UDP echo that answers from the address of the request (`IPV6_PKTINFO`,
`IP_PKTINFO`), the DNS server over the wire codec of `pod-dns` (A, AAAA,
DNS64 in 2001:db8:64::/96), and the CONNECT proxy of `pod-broker` in its
open mode or of `pod-proxy`. A crate that lacks a server records why in
the README. Loopback tests of each service.

## Prove

```sh
cargo test -p pod-netlab --all-features
```

# T-347: `pod-netlab`: each offline scenario on a real kernel as root, with the planted flush

**Source:** T-207 (the rest of its work; issue 178, acceptance items 2 and 3)
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

T-207 derives each verdict and each counter from the knobs (call C149),
and loads each ruleset into nft 1.0.9 (test `each_ruleset_loads_into_nft`).
No lab ran on a kernel: the routes with an MTU, tayga, netem, the carrier,
the strict rule that each counter that no probe moves stays. Issue 178:
"`sand net matrix` brings every offline scenario up, checks it, and
tears it down", "Flushing the policy inside the guest makes the check
fail (planted)", F19 ("`apt-get install tayga` starts a host service and
a `nat64` tun; disable it"), and "A cage can be the guest ... bailey's
port list joins the expectation".

## Premise

- Read: issue 178; `crates/pod-netlab/src/plan.rs`.
- A GitHub runner is root and has network namespaces, nftables and
  `sch_netem` (`scripts/root-netns-tests.sh` runs the netns tests of
  `pod-hold` there). Not measured: tayga and `sch_netem` on
  `ubuntu-24.04`.

## Approach

A runner of `Step` (in the tests, or a module of the crate), the probes
of T-345 and the world of T-346; a new script in `scripts/ci/` that
`ci.yml` runs as root: each offline scenario up, checked, down, with
its time; the same run with `nft flush chain inet lab forward_policy`
before the probes must fail (the plant in a kernel). tayga from the
package with its service stopped (F19). A guest that is a cage: the
expectation of a lab takes the port list of the cage. The image and the
modules of podvm's guest stay with PodUtils/podvm@T-1662.

## Prove

```sh
cargo test -p pod-netlab --all-features
```

## Start condition

T-345 and T-346 are done.

# T-348: `pod-netlab`: the VPN and the live scenarios of issue 178 (12 of 39)

**Source:** T-207 (the rest of its work; issue 178; PodUtils/podvm@T-1663, issue 180)
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

Issue 178: "39 scenarios (`sand net scenarios`), each a knob set" and,
after the 27 offline ones, "plus the VPN and live ones". The issue gives
no name and no knob of those 12. "Tunnels and live uplinks are a
separate issue" (podvm's issue 180, PodUtils/podvm@T-1663: the tunnels
run in the same guest).

## Premise

- Read: issue 178 and podvm's ask PodUtils/podvm#260.
- Not read: issue 180 of podvm.

## Approach

Read issue 180 when podvm starts PodUtils/podvm@T-1663; add the knobs of
a tunnel (WireGuard in the lab) and of a live uplink, and the 12
scenarios by name, with their derivation; ask podvm through a COORD issue
for each fact that the issue does not give.

## Prove

```sh
cargo test -p pod-netlab --all-features
```

## Start condition

podvm starts PodUtils/podvm@T-1663, or gives the 12 names and knobs.

# T-349: `pod-netlab`: a lab on a user-space stack, and a lab with more than one guest

**Source:** T-207 (the rest of its work; issue 178, "podvm without root")
**Category:** feature
**Milestone:** M7
**Priority:** P3
**Effort:** L
**Status:** open

## Problem

Issue 178: "Lighter variant for policy-only labs: no kernel, a
user-space network stack. podnet already has one (`podnet net`: shim and
userspace stack) and `podnet pod` forces a program's traffic through a
proxy without root". And: "Not covered: more than one guest per lab, so
no client isolation test." The row of `pod-netlab` in `docs/design.md`
named `pod-netstack`; T-207 needs no user-space stack (call C148).

## Premise

- Read: issue 178; `crates/pod-netstack/README.md` (the stack and its
  `Admit` trait).
- Not measured: which knobs a user-space stack can hold (a policy, a
  broken family, DNS) and which need a kernel (NAT, PMTU, netem).

## Approach

A lab whose router is a `pod-netstack` stack with an `Admit` of the
policy, for the knobs of a policy alone, with the same expectations and
the same judge (the counters come from the stack); a refusal by name of
each knob that needs a kernel. A second guest namespace on the router's
inside link, and a probe of isolation between the guests.

## Prove

```sh
cargo test -p pod-netlab --all-features
```

# T-443: `pod-hostprobe`: a map from the findings to capabilities, and a cache across runs keyed by the kernel, the boot and the probe binary (GitHub #82)

**Source:** GitHub #82 (podswarm P-5).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

A podswarm worker runs the host probe at each start for its `caps` report
and for `podswarm doctor`. It needs one answer for each capability (for
example "FUSE mount in a user namespace: yes, by rows X and Y"), not raw
rows, and a second start on the same host must read a cache and start no
probe child, to keep the start of a worker in its time budget.

## Premise

- Read (2026-11-13): the comment of podswarm on GitHub #82 (asks P-5 and
  P-6); podswarm spec, file 21, sections 6.9 and 7 (ask P-5, milestone
  M1); file 22, section 4.
- In podcrates now: `run(&Settings, candidates)` gives `Findings`
  (`crates/pod-hostprobe/src/lib.rs`); `crates/pod-hostprobe/src/verdict.rs`
  has the line form; `assess(&Findings)` in
  `crates/pod-hostprobe/src/machine.rs` maps the findings for the machine
  rung only. No serde, no JSON, no schema, no cache.
- The JSON object of the findings with its schema
  (`schemas/hostprobe-report.v1.schema.json`, `report::schema()`) is
  T-107 (done): it is not written again here. This entry is the gap: the
  map, the cache, and the form `report(&Findings) -> serde_json::Value`
  of the ask (call C309).
- Not measured: the time of a full probe run on a worker.
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone: podvm keeps its own cache of the
  report (T-485, call C241). It stays in M8 and waits until the podswarm
  session starts.

## Approach

After T-107: `capabilities(&Findings) -> Vec<Capability>` (a name, `yes`,
`no` or `unknown`, and the rows that decide it), in the JSON of T-107.
`CacheKey` (the `uname(2)` release, `/proc/sys/kernel/random/boot_id`, the
BLAKE3 of `/proc/self/exe`) and `run_cached(&Settings, candidates,
cache)`: the cache is a private file at a path of the caller, written
with `pod-core`'s private files. A file that does not parse is ignored
and written again.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
```

The tests: a second start with the same key reads the cache and starts
no probe child; a change of each part of the key runs the probes again; a
cache file that does not parse is written again; each capability names
its rows.

## Start condition

T-107 is done. The podswarm session starts, or a sibling asks for it (the
owner's ruling "podswarm", 2026-11-13).

# T-444: `pod-hostprobe`: the probe rows that `PROBES` lacks (user and PID namespace, cgroup2 delegation, FUSE in a user namespace, and more) (GitHub #82)

**Source:** GitHub #82 (podswarm P-6).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

A podswarm worker picks its containment rung, its view rung, its shield
and its spreading rung from the probe rows. Thirteen rows are absent.

## Premise

- Read (2026-11-13): the comment of podswarm on GitHub #82 (the table of
  13 rows and their order); podswarm spec, file 21, section 6.9 (ask P-6);
  files 06, 07, 12 and 13.
- In podcrates now: `PROBES` in `crates/pod-hostprobe/src/probes.rs` has
  67 rows (the ask counts 66), with `clone(CLONE_NEWUSER)`,
  `unshare(CLONE_NEWPID)`, `open(/dev/fuse, O_RDWR)`,
  `seccomp(NEW_LISTENER)`, `ptrace(PTRACE_TRACEME)` and
  `qemu-system-x86_64 --version`. The 13 rows of the ask are absent.
  `Outcome::skip` exists in `crates/pod-hostprobe/src/verdict.rs`.
- The order of podswarm: rows 1 to 4, 6 to 9, 12 and 13 for its M1; row 5
  (`PTRACE_SEIZE`) for its M3; rows 10 and 11 (qemu of each architecture,
  SNP and TDX) for its M8.
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podvm: the rows of the user and PID namespace,
  cgroup2 delegation and FUSE in a user namespace are the facts of the
  namespace rung and the FUSE rung of `pod-enter`, which podvm picks. It
  moved from M8 to M6 (item 4 of the work order). The rows that only
  podswarm reads (`PTRACE_SEIZE`, the qemu of each architecture, SNP and
  TDX) wait until the podswarm session starts.

## Approach

One row for each probe of the table, each in a probe child as the rows
of `PROBES` are, or a read of a file: `clone(CLONE_NEWUSER|CLONE_NEWPID)`;
the write open of `cgroup.subtree_control` of the own cgroup; the FUSE
mount in new user and mount namespaces; a notified `getppid` answered
with `SECCOMP_USER_NOTIF_FLAG_CONTINUE`; `PTRACE_SEIZE` of the probe's
own child; `memfd_secret(0)`; `ramfs` in a user namespace; the write open
of `memory.swap.max`; the swap state (`/proc/swaps`, zswap);
`qemu-system-ARCH --version` for each candidate; SNP and TDX from their
module parameters; `hidepid` from `/proc/self/mountinfo`; the count of
other root users from `/etc/passwd` and `/etc/group`. A row that cannot
run gives `Skip`, never "denied". The rows of the M1 of podswarm first.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
```

The tests: one test for each row with a fake result, and a real run of
each row on the CI kernel.

# T-445: `pod-hold`: the marker, the calls that fail with `ENOSYS`, and the reads of a path and an argv of a stopped task (GitHub #121)

**Source:** GitHub #121 (podswarm P-15).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

podswarm uses one seccomp trap in three places: its view rung `trap`
(fill a file at its first open), the exec rung `seccomp` of spreading
(decide where a new program runs) and its network hold. The supervisor of
spreading must let its own stub `execve` pass with no notice, the `trap`
rung must make `io_uring_setup` fail, and the supervisor reads the path
and the argv of a stopped `execve`.

## Premise

- Read (2026-11-13): GitHub #121; podswarm spec, file 21, sections 6.5
  and 7 (ask P-15, milestones M2 and M3); file 06; file 07, sections 3.1
  and 3.2.
- In podcrates now: `crates/pod-hold/src/filter.rs` has `Calls::of`,
  `Calls::program` and `install` (it sets `no_new_privs` and installs on
  the calling thread); `crates/pod-hold/src/listen.rs` and
  `crates/pod-hold/src/reply.rs` take and answer the notices;
  `crates/pod-hold/src/mem.rs` has `Memory::{read, write}` and
  `read_word`. The single-thread child that installs and sends the
  descriptor needs no new call (the ask says so). The gap: the marker,
  the `ENOSYS` list, `read_cstr` and `read_argv`.
- The takeover itself is T-431 (`pod-proc`).
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone: `podnet pod` holds `io_uring`
  already (`crates/pod-hold/src/filter.rs`) and needs no marker. It stays
  in M8 and waits until the podswarm session starts.

## Approach

`Calls::with_marker(nr, arg, value)`: no notice for `nr` when the low 32
bits of `args[arg]` (0 to 5) equal `value`. `Calls::enosys(&[nr])`:
`ENOSYS` and no notice. `Memory::read_cstr(addr, max)` (`max` counts the
NUL) and `Memory::read_argv(addr, max)` (a NULL pointer ends it; `max`
counts all bytes); a string over `max` and an address outside the task
are refused by name. A fuzz target runs `read_argv` over
`Memory::of_fd`.

## Prove

```sh
cargo test -p pod-hold --all-features
```

The tests: an `execve` with the marker value runs with no notice and with
another value notifies; a call of the `enosys` list fails with `ENOSYS`
and gives no notice; a single-thread child installs and sends the
descriptor, and a `Listener` of the parent reads its notices;
`read_cstr` and `read_argv` read the path and argv of a stopped `execve`.
The tests of `podnet pod` and podnet's adoption trial pass.

## Start condition

The podswarm session starts, or a sibling asks for it (the owner's ruling
"podswarm", 2026-11-13).

# T-446: `pod-hold`: a plan that the child applies before `execve` (`PreExec` and `Program::with_plan`) (GitHub #121)

**Source:** GitHub #121 (podswarm P-14).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

The hold and the keeper of podswarm must share one fork: the held child
applies the keeper's plan (signals, session, umask, namespaces, limits,
cwd, descriptors, Landlock) after the fork and before `execve`. Without
it podswarm runs a shim process.

## Premise

- Read (2026-11-13): GitHub #121; podswarm spec, file 21, sections 6.5
  and 7 (ask P-14, milestone M7); file 14.
- In podcrates now: `crates/pod-hold/src/spawn.rs` has `Program::{new,
  with_env}` and `start(program, &calls)`: the child calls only `execve`.
  `pod-confine` compiles its rules before the fork and applies them in the
  child with no allocation (`docs/design.md`, section 4).
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone (one fork for its hold and its
  keeper). It stays in M8 and waits until the podswarm session starts.

## Approach

`PreExec` (made before the fork, applied with no allocation): a reset of
the signal mask and of each handler, `setsid`, the umask, the namespaces
to enter in order, the resource limits, the cwd, the descriptors to move
(then each other descriptor from 3 up is closed), and
`pod_confine::apply` as the last step. `Program::with_plan(plan)`. A step
that fails writes the step and the errno to a close-on-exec pipe and the
child exits 127 with no exec; `start` returns a `Failure` that names the
step.

## Prove

```sh
cargo test -p pod-hold --all-features
```

The tests: a held child of `with_plan` sees each step before `execve` (a
limit, the cwd, the descriptor numbers, a namespace by its inode, a
Landlock rule); a failed step is named and no exec runs. The tests of
`podnet pod` and podnet's adoption trial pass.

## Start condition

The podswarm session starts, or a sibling asks for it (the owner's ruling
"podswarm", 2026-11-13).

# T-447: `pod-guest`: a Linux flavour of the plan (kernel and initramfs, one virtio-serial socket, one raw disk, mem-lock) and an SNP variant (GitHub #122)

**Source:** GitHub #122 (podswarm P-18).
**Category:** feature
**Milestone:** M7
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

On the shield `guest` of podswarm, no file name, file content, argv value
or environment value of a run appears in a host file or in the argv of a
host process. The guest boots a kernel and an initramfs directly, and
its only channel is one `chardev` Unix socket. The shield `sealed` boots
the same plan as an SEV-SNP guest.

## Premise

- Read (2026-11-13): GitHub #122; podswarm spec, file 21, sections 6.9
  and 7 (ask P-18, milestone M8); file 13, sections 7.2 and 8.3.
- In podcrates now: `plan::argv` in `crates/pod-guest/src/plan.rs` gives
  the UEFI flavour (OVMF in `pflash`, the root disk and a mailbox disk,
  `-nic none`, QMP, `Plan::emu_args`); `crates/pod-guest/src/dos.rs` has
  the DOS flavour. The mailbox disk is a host file. No direct kernel
  boot, no virtio-serial, no SNP.
- The boot of this plan by podvm is podswarm's ask V-7 (GitHub #124), for
  the podvm session. The check of the report is T-436.
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podvm: the direct boot of a Linux kernel and
  initramfs is the base of `pod-microvm` (podvm's M7, PodUtils/podvm#168).
  It moved from M8 to M7 (item 10 of the work order, with T-062). The SNP
  variant waits until the podswarm session starts.

## Approach

A module `linux` with `linux::Plan` and `linux::argv` (file 21, section
6.9): `-kernel`, `-initrd`, the fixed `-append` of the guest set, one
`virtserialport` on a `chardev` socket and one raw virtio-blk scratch
disk in the run directory (mode 0700), the QMP socket there,
`-overcommit mem-lock=on` on request, `-nic none` and `emu_args` as the
UEFI flavour has them. `Snp { cbitpos, ovmf }` adds
`confidential-guest-support` and `sev-snp-guest` with
`policy=0x30000`, `reduced-phys-bits=1` and `kernel-hashes=on`. No 9p,
virtiofs or `-netdev`.

## Prove

```sh
cargo test -p pod-guest --all-features
```

The tests: golden argv with and without `mem_lock` and of the SNP
variant; exactly one `virtserialport` and one raw drive; each path is in
the allowed set; a canary of the run is absent from the argv; no
`-fsdev`, `-virtfs`, `virtiofs` or `-netdev`; the UEFI and DOS golden
tests do not change.

## Start condition

It goes with T-062 (the studies of the widened scope of podvm). The SNP
variant waits until the podswarm session starts.

# T-448: `pod-enter`: the text of `fuse.rs` says that `mount(2)` of FUSE fails in a user namespace; it works since Linux 4.18 (GitHub #123)

**Source:** GitHub #123 (podswarm P-20).
**Category:** docs
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** partial

## Problem

A wrong fact in a crate document: a reader can skip a FUSE rung that
works. Since Linux 4.18 FUSE has `FS_USERNS_MOUNT`: a process with
`CAP_SYS_ADMIN` in a user namespace that owns its mount namespace can
mount it when `/dev/fuse` opens.

## Premise

- Read (2026-11-13): GitHub #123; podswarm spec, file 06, section 3 (the
  rung `fuse-userns`); file 21, section 7 (ask P-20).
- `crates/pod-enter/src/fuse.rs`, line 24 at `04c5d29d`, said "namespace,
  and so is": the module text said that `mknod` of the node and `mount(2)` are both
  `EPERM` in a user namespace. The part about `mknod` is right; the part
  about `mount(2)` is wrong.
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podvm: a wrong fact in a document of `pod-enter`,
  a crate of podvm, can make a reader skip a rung that works. It moved
  from M8 to M6 (item 4 of the work order).

## Approach

Change the sentence to name the condition: `mknod` of the node is `EPERM`
in a user namespace; `mount(2)` of FUSE is allowed in a user namespace
that owns the mount namespace since Linux 4.18, when `/dev/fuse` opens.
Keep the rest of the paragraph. The row that shows the fact on a CI
kernel is T-444.

Done: the text of `crates/pod-enter/src/fuse.rs` (a change of a comment
alone, with `cargo todo remap`). Not done: the Prove. The `pod-enter`
tests of `ci` are red on other causes (T-1652, T-1653); close this entry
with the first green `ci` run of `pod-enter`.

## Prove

```sh
cargo test -p pod-enter --all-features
cargo todo remap crates/pod-enter/src/fuse.rs
```

# T-485: `pod-hostprobe`: a reader of the report beside its writer, so that `podvm run` reads its probe cache (PodUtils/podvm#291)

**Source:** PodUtils/podvm#291 (COORD-069 of podvm; PodUtils/podvm@T-1746, the ask V-2 of podswarm, #124).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podvm run` calls `pod_hostprobe::run` each time. podvm's cache holds the
JSON document of `report::document`, and only `podvm probe --cached`
reads it back as text: `Findings` has no reader (`rows` holds the names
of `probes::PROBES` as `&'static str`, and no type of the report derives
a deserializer). A second serializer in podvm would break podvm's rule of
one writer. PodUtils/podvm@T-1746 is blocked on this.

## Premise

- Read: PodUtils/podvm#291 (2026-11-13); `crates/pod-hostprobe/src/`
  (`Findings`, `Selection`, `probes::PROBES`, `verdict::encode` and
  `decode` of one row); podvm's writer `report::document` is podvm's own
  code (the file crates/podvm-probe/src/report/document.rs of podvm at `2edace9`,
  317 lines): it writes the findings and the selection with podvm's own
  fields (its version, its dispatch, the interpreter that answered).
  `pod-hostprobe` has no document of its own: that is T-107.
- Not measured: none here.

## Approach

The crate owns the document of its own types (call C241): `report::write(
&Findings, &Selection) -> String` (a versioned JSON object) and
`report::read(document: &str) -> Result<(Findings, Selection), ReadError>`,
each row name mapped to its `probes::PROBES` entry; `read` refuses a
document of an unknown version and a row that `PROBES` does not name. A
round-trip test: `write`, then `read`, then `write` gives the same text.
podvm's `report::document` embeds this object under one key beside its
own fields, and its cache reads that key back with `report::read`; so
podvm keeps one writer. This is the first part of T-107; its published
schema follows on the same object.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
```

## Done

2026-11-13, commit `5a2b5fd`. `pod-hostprobe` has the module `report`
(feature `report`, off by default; the serde and serde_json of the
workspace). `report::write(&Findings, &Selection) -> String` gives one
line of JSON, and `report::read(&str) -> Result<(Findings, Selection),
ReadError>` gives the two back. The object (calls C242 and C243; the
README, "The report", has each field):

```text
{"schema":1,
 "findings":{"rows":[{"name","verdict","errno","reason"}],
             "identity":{"uid","gid","groups","uid_map","gid_map","setgroups",
                         "cap_eff","cap_prm","cap_bnd","seccomp","seccomp_filters",
                         "no_new_privs","threads","unreadable"},
             "writable":[{"path","source","verdict","errno","reason",
                          "space":{"blocks_free","block_size","inodes_free"},
                          "space_errno"}],
             "self_exe"},
 "selection":{"rung","rejected":[{"rung","evidence"}],
              "controls_answered","control_notes"}}
```

Each row name of `read` is the `&'static str` of its entry of
`probes::PROBES`. `read` refuses with a `ReadError`: `Form` (not a JSON
object, a missing or an unknown field), `Version` (before the form),
`UnknownRow`, `DuplicateRow`, `Word` (a verdict or a rung),
`DenialWithoutErrno`. The new `Rung::requirement` gives the requirement
of a rejected rung, and `Selection::choose` uses it.

`cargo test -p pod-hostprobe --all-features`: 124 unit tests pass, 13 of
them in `report` (the round trip `write`, `read`, `write` on a fake set and
on the findings of this host under libtest, and each refusal);
`tests/children.rs` reads back the report of the whole set of this host
(66 rows, 7301 bytes) to the same text. The plant
`hostprobe-report-reads-an-unknown-row` (a `read` that keeps the name of
an unknown row) fails `a_row_that_probes_does_not_name_is_refused`. The
static probe turns on `report`. podvm embeds the object under one key of
its `report::document` and reads that key back (PodUtils/podvm@T-1746).
The answer on PodUtils/podvm#291 goes with the tag that holds `report`.

# T-486: `pod-enter`: an overlay root in the namespace rung, the image read-only under a tmpfs upper layer (PodUtils/podvm#294)

**Source:** PodUtils/podvm#294 (COORD-071 of podvm; PodUtils/podvm@T-1749, the ask V-5 of podswarm, #124).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

Each `podvm run` fills a new tree from the extracted image before the
namespace rung of `pod-enter` enters it. On a host with no shared blocks
the fill is a copy: podvm measured 681 ms of 2861 ms for `ubuntu:24.04`
and 8377 ms of 12611 ms for `golang:1.24.7-bookworm` (experiment 442,
the median of 5 runs). `run_namespace` takes a `RootDir` and has no form
of a root that leaves a shared lower directory unchanged.

## Premise

- Read: PodUtils/podvm#294 (2026-11-13); `crates/pod-enter/src/entry.rs`
  (`run_namespace`), `crates/pod-enter/src/plan.rs` (`Plan`).
- Not measured: the time of an overlay mount in a user namespace here;
  whether the hosts of CI allow it (Linux 5.11 and later mount overlayfs
  in a user namespace).

## Approach

A form of the root of the namespace rung, for example
`Root::Tree(RootDir) | Root::Overlay { lower, tmpfs_size }`: in the user
and mount namespace of the run, a private tmpfs holds the upper and work
directories, and overlayfs mounts the caller's lower directory under it
as the root; each write of the payload goes to the tmpfs and goes away
with the run. Where the mount is refused, the entry refuses with a typed
error that names `overlay`, before the payload starts; it never runs the
payload on the lower directory. The tmpfs `/tmp` of the rung and the
confine layer stay as they are. Tests: a payload that writes and removes
files under `/` leaves the lower directory with the same digest; a
refused mount gives the typed error; a plant that mounts the lower
directory writable must fail the first test.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Done

2026-11-14, commit `4ff6441`. `pod-enter` has the overlay root of the
namespace rung (calls C305, C306, C307): `Root::{Tree(&RootDir),
Overlay { lower, upper }}`, `Upper::{Tmpfs { size }, Dir { upper, work }}`,
`spawn_namespace_root`, `run_namespace_root`, `spawn_joined_root`
(`spawn_namespace` and `spawn_joined` stay for a tree). The child sets its
working directory to the held lower descriptor before the unshare,
mounts a tmpfs (`size=N,mode=0700`) on the root path, makes `upper` (with
the mode and owner of the lower root) and `work` in it, and mounts
overlayfs on the root path with `lowerdir=.` and the escaped upper and
work paths (`overlay_options`, `overlay_escape`). The rung then mounts its
tmpfs on `/tmp`, its proc and its bind of `/dev/pts` in the overlay, and
the landing check asks for `OVERLAYFS_SUPER_MAGIC` on a device that is
not the device of the lower directory. Each refusal is
`Error::Overlay { step, errno }` (`the overlay root was refused at STEP:
ERRNO; the payload did not run`, `Class::Unsupported`); there is no
fallback to chroot. `pod-hostprobe::sys` has `mount_data`,
`Statfs::f_type`, `OVERLAYFS_SUPER_MAGIC` and `PROC_SUPER_MAGIC`. A
finding fixed in place: a descriptor opened in the old mount namespace
does not mount as a lower layer in the new one (`overlayfs: failed to
clone lowerpath`), so the working directory moves before the unshare.
`userland_workdir` moved to `userland.rs` to keep `launch.rs` under 500
lines.

The proof on this host (Linux 6.18, ext4, as root; an overlay mount in a
user namespace, `unshare -Urm`, works here too): `tests/confine.rs` runs
16 tests with no skip. The new ones: a payload that writes a file,
changes and removes files of the image and makes a directory under `/`
(the path of the image holds `,` and `:`) sees each change, the image
keeps its digest (mode, owner, size, link target and bytes of each path),
and a second run sees the image as it was; a lower directory under the
most overlays that the kernel stacks gives `Error::Overlay` at `mounting
overlay on the root: EINVAL`, and the payload does not run; a joined
entry sees the writes of the running payload, and with the pidfd of a
process that ended enters an overlay root of its own. podvm's acceptance
test (PodUtils/podvm#323) is `tests/overlay_root.rs` (call C307: the
adapter calls `run_namespace_root` with `Upper::Dir`, an inner
`#![cfg]`, `vec!`). It passes with the static busybox of Ubuntu's
`busybox-static`, and skips with a line `SKIP:` with no static busybox or
where the rung refuses. 5 unit tests (the escape, the options, the step
names, the refusal, a relative upper directory) and a test of
`Statfs::f_type`. `scripts/ci/root-enter-confine-tests.sh` runs both
binaries as root and fails on a skip line; `ci.yml` and `plants.yml`
install `busybox-static`. The plants `enter-overlay-lower-as-root` (a
bind of the lower directory in place of the overlay),
`enter-overlay-falls-back` (chroot on the lower directory at a refusal)
and `enter-overlay-join-as-tree` (the join checks the landing of a tree)
each fail their test; `enter-ns-join-skipped` follows the new form of
`NsEntry::Join`.

# T-491: `pod-enter`: a fresh proc on the `/proc` of the image in the namespace rung (PodUtils/podvm#296)

**Source:** PodUtils/podvm#296 (COORD-073 of podvm; PodUtils/podvm@T-1758).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The namespace rung of `pod-enter` unshares the mount namespace (step 7),
makes `/` recursively private (step 8) and mounts a tmpfs on the `/tmp`
of the image (step 9). It mounts nothing on `/proc`. A payload on that
rung has no `/proc`: `go version` fails on `readlink /proc/self/exe`,
`head /proc/self/status` fails, and `mount` finds no `/proc/mounts`
(podvm's rows `imgs.go-version.ns`, `tools.go-mod.ns` and `run.proc.ns`).

## Premise

- Read: PodUtils/podvm#296 (2026-11-13); `crates/pod-enter/src/entry.rs`
  (`ns_tmp_target`, `ns_setup_step`), `crates/pod-enter/src/launch.rs`
  (the namespace block).
- podvm measured on its cloud host, as root: a new proc in a new mount
  namespace with no PID namespace mounts; in a user namespace with no
  PID namespace it fails with EPERM. Not measured here.

## Approach

After step 9, a step 11 mounts a fresh `proc` with
`MS_NOSUID|MS_NODEV|MS_NOEXEC` on the `/proc` of the image. The target
follows the rule of `ns_tmp_target`: a directory, not a symbolic link;
with no such directory the step skips. A failed mount does not stop the
rung: the entry writes one line that names the step and the errno, and
continues. `ns_setup_step(11)` names the step. No PID namespace (that
changes the signals and the reaping of the payload; a separate
decision). Optional, in the same block: a tmpfs of 64 MiB, mode 1777, on
the `/dev/shm` of the image, with the same rules. Tests: the target rule
(a directory, a file, a link, no directory); the name of the step; a
plant that mounts `proc` without `MS_NOEXEC` or stops the rung on a
refused mount must fail a test.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Done

2026-11-13, commit `dcf2fb4`. After the tmpfs on `/tmp` (step 9), the child
of the namespace rung mounts a fresh `proc` with
`MS_NOSUID|MS_NODEV|MS_NOEXEC` on the `/proc` of the image
(`ns_proc_target`: a directory, not a link; with none the step skips).
A refused mount does not stop the rung: the child writes
`PRODUCT: the namespace rung runs with no /proc: mounting proc on /proc
failed with errno N` to the payload's standard error (`ns_proc_refused`,
made before the fork; the errno in decimal with no allocation), and the
payload runs as before. `ns_setup_step(NS_PROC_STEP)` (15) names the
step. No PID namespace. `pod-hostprobe::sys` has `MS_NOSUID`,
`MS_NODEV` and `MS_NOEXEC`. Tests: the target rule; the line and the
decimal; the confine binary runs a reader payload as root: on the
namespace rung `/proc/self/status` opens and the `/proc` of its
`mountinfo` has `nosuid`, `nodev` and `noexec`, no mount reaches the
host, and on the chroot sequence the open fails with ENOENT. The plant
`enter-ns-proc-exec` (no `MS_NOEXEC`) fails the test; a check by hand
with no proc mount fails it too. The tmpfs on `/dev/shm` (the optional
part) is not done: podvm makes the directory itself (its PodUtils/podvm@T-1759) and
does not need it.

# T-492: `pod-enter`: an entry that joins the mount namespace of a running payload, for exec (PodUtils/podvm#297)

**Source:** PodUtils/podvm#297 (COORD-074 of podvm; PodUtils/podvm@T-1765).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`podvm exec NAME CMD` on a container of the namespace rung enters the
root through `spawn_selected`, as `run` does. The child makes a new
mount namespace with a new tmpfs on `/tmp` (steps 7 to 9) and, with
T-491, a new proc. So `exec` does not see the files that the payload of
`run` wrote to `/tmp`; docker's `exec` sees them (podvm's row
`life.exec-sees-run-fs.ns`).

## Premise

- Read: PodUtils/podvm#297 (2026-11-13); `crates/pod-enter/src/launch.rs`
  (the namespace block), `crates/pod-enter/src/entry.rs`
  (`spawn_namespace`).
- `setns(2)` takes a pidfd since Linux 5.8. `pod-supervise` holds the
  pidfd of the payload, and podvm passes it from its record.
- Not measured: `setns` with a pidfd and `CLONE_NEWNS` on the hosts of
  CI.

## Approach

`spawn_joined(root, plan, pidfd, err)`: in the child, before the chroot
sequence, `setns(pidfd, CLONE_NEWNS)` in place of steps 7 to 9 and of
the proc mount; the entry mounts nothing. Then the chroot by path and
the device and inode check of the namespace rung (step 10). A refused
`setns` (an old kernel, EPERM, a payload that ended) is a setup step
with its own byte and name in `ns_setup_step`: the entry falls back to
`spawn_namespace` and writes one line that names the step. Tests, as
root in the confine binary: a payload of `run` on the namespace rung
writes a file in `/tmp` and waits; a payload of `spawn_joined` with the
pidfd of the first reads that file; a pidfd of a process that ended
gives the fallback line. A plant that skips the `setns` must fail the
read test.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Done

2026-11-13, commit `afef6c8`. `spawn_joined(root, plan, pidfd, err)`: the
child calls `setns(pidfd, CLONE_NEWNS)` before the passed descriptors
(a pass onto the number of the pidfd cannot replace it), mounts nothing,
then does the chroot by path and the device and inode check of the
namespace rung. A refused join (step byte `NS_JOIN_STEP`, 16, named
`setns(pidfd, CLONE_NEWNS)`) writes `ns_join_fallback_line` and enters
`spawn_namespace`. `pod-hostprobe::sys::setns`. Tests: the step name and
the line; the confine binary as root: a payload of `spawn_namespace`
writes `/tmp/shared` and waits, a reader of `spawn_joined` with its
pidfd opens the file; after the first ends, the same pidfd gives
`ESRCH (3)` on the fallback line, and the reader in its own namespace
gets ENOENT. The plant `enter-ns-join-skipped` fails the test.

# T-503: `pod-netlab`: three fixes of the knob flags: an empty `--udp`, the range of a number, the words of a flag (PodUtils/podvm#298)

**Source:** PodUtils/podvm#298 (COORD-075 of podvm; PodUtils/podvm@T-1770).
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podvm's QA pass found three faults in `crates/pod-netlab/src/knobs/flags.rs`:
(1) `Knobs::flags` writes `--udp` (or `--tcp`) with an empty list, so the
line does not parse back after a shell splits it; (2) a number above the
range of its type gives "the value is not a whole number"; (3) a bad word
gives "the value is not a word of this flag" and does not list the words.

## Premise

- Read: PodUtils/podvm#298 (2026-11-13); `crates/pod-netlab/src/knobs/flags.rs`,
  `knobs.rs`, `knobs/check.rs`, `scenario.rs`.

## Approach

(1) `flags` writes no `--tcp` or `--udp` for an empty list, and
`parse_flags` reads a missing list as empty; a test holds
`Knobs::parse_flags(&k.flags()) == k` for each scenario. (2) `number()`
names the range on an overflow (`the value is above 65535`), and `check`
names its own range where it is smaller. (3) `word()` lists the words of
the flag (`the value is not one of: none, src, dst, both`);
`KnobError::BadFlag` carries the text as a `String`. A plant for (1).

## Prove

```sh
cargo test -p pod-netlab --all-features
```

## Done

2026-11-13, commit `f3d362a`. (1) `Knobs::flags` writes no empty list:
`--tcp` or `--udp` only where it has ports, and `--tcp none` where both
are empty; `none` and a missing list read as empty. The test of the
scenarios also joins the flags with spaces, splits them as a shell does,
and reads them back, for each scenario and for the four shapes of the
two lists. (2) `number()` takes the range of the knob: digits past the
type give `the value is out of its range 1280 to 1499` (`--mtu 99999`),
a port past `u16` gives `1 to 65535`; a value with a sign or a letter
stays `not a whole number`. (3) `word()` lists the words of the flag
(`the value is not one of: none, nat44, nat66, both`); each enum of a
flag has `WORDS`, and `Policy::WORDS`. `KnobError::BadFlag` carries
`why: String` (an API change). `cargo test -p pod-netlab --all-features`:
each passes, with the new `a_refused_value_names_the_range_or_the_words`.
The plant `netlab-empty-port-list-written` fails the test of the
scenarios.

# T-504: `pod-enter`: a bind of the host's `/dev/pts` on the `/dev/pts` of the image in the namespace rung (PodUtils/podvm#296)

**Source:** PodUtils/podvm#296 (COORD-073 of podvm, its second half, 2026-11-13 06:05; PodUtils/podvm@T-1760).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm gives the payload of `run -t` a pty of the host's `/dev/ptmx`. On
the namespace rung `test -t 1` passes, but `tty` prints `not a tty`:
`ttyname` reads `/proc/self/fd/0` (`/dev/pts/N`) and stats that path in
the root, and the image has no `/dev/pts` (podvm's row
`run.tty-term.ns`).

## Premise

- Read: PodUtils/podvm#296 and PodUtils/podvm#299 (2026-11-13);
  `crates/pod-enter/src/launch.rs` (the namespace block, 499 lines).

## Approach

After the proc mount, a bind (`MS_BIND|MS_REC`) of the host's `/dev/pts`
on the `/dev/pts` of the image, where that target is a directory and not
a link; a refusal writes one line and the rung goes on, as T-491 does
for proc. The mounts that do not stop the rung move to a module of
their own, so `launch.rs` stays under 500 lines.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Done

2026-11-13, commit `42306a3`. The module `ns_optional` holds the mounts
that do not stop the rung: the fresh proc (T-491) and the bind of
`/dev/pts` (`ns_pts_target`, step `NS_PTS_STEP` 17, named
`binding /dev/pts on /dev/pts`). Each is built before the fork with its
line of refusal (`ns_refused_line`), and the child makes them in order
with `mount_each`, after the tmpfs on `/tmp`. `launch.rs` has 487 lines.
`pod-hostprobe::sys::MS_BIND`. Tests: the target rule and the line; the
confine binary as root: on the namespace rung the payload's `mountinfo`
has `/dev/pts`, `/dev/pts/ptmx` opens, and no bind reaches the host; on
the chroot sequence the open fails with ENOENT. The plant
`enter-ns-pts-unbound` fails the test; the plant `enter-ns-proc-exec`
moves to the new module and still fails its test.

# T-544: `pod-hold`: a seccomp rule that refuses a raw socket and an ICMP socket, with an opt-in (PodUtils/podnet#538)

**Source:** PodUtils/podnet#538 (COORD-073 of podnet; PodUtils/podnet@T-334)
**Category:** feature
**Milestone:** M1
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet's message: podnet added the `icmp` carrier of `pod-link`
(PodUtils/podnet@T-282): a raw `AF_INET`/`SOCK_RAW`/`IPPROTO_ICMP`
socket, behind `--allow-raw icmp`. The seccomp backend of `pod-hold`
(podnet's `pod --backend seccomp`) passes a
`socket(AF_INET, SOCK_RAW, IPPROTO_ICMP)` to the kernel unchanged: no rule
denies it and no rule emulates it. A program in a pod with `CAP_NET_RAW`
thus sends ICMP straight out of the host, past the upstream of the pod.

The ask: a rule for `AF_INET`/`AF_INET6` with `SOCK_RAW` (and
`IPPROTO_ICMP`/`IPPROTO_ICMPV6`): deny it with `EPERM` by default, with an
opt-in for a caller that gives it (podnet maps `--allow-raw icmp` of the
pod to it). A test: a raw ICMP socket in a held child gets `EPERM`, and
with the opt-in it opens. podnet's crates/podnet-netns/src/rules.rs is
frozen for the take, so podnet does not add the rule itself.

## Premise

- Read: `crates/pod-hold/src/filter.rs`. `Calls::sockets()` stops
  `socket` with `SECCOMP_RET_USER_NOTIF`, and the consumer's handler
  answers it. The crate has no rule on the arguments of `socket`.
- Read: the kernel reads the type of `socket` as an `int` and masks
  `SOCK_TYPE_MASK` (`0xf`) out of the flags `SOCK_CLOEXEC` and
  `SOCK_NONBLOCK`; a filter must mask the same.
- Read: a ping socket (`SOCK_DGRAM` with `IPPROTO_ICMP` or
  `IPPROTO_ICMPV6`) also sends ICMP out of the host, with no
  `CAP_NET_RAW`, where `net.ipv4.ping_group_range` lets the group in.
- Measured on this host: a held child under the seccomp listener runs (no
  `SKIP:` line), and as root the kernel opens a raw ICMP socket.

## Approach

1. A rule in the BPF program, before the list: `socket(AF_INET or
   AF_INET6, type & SOCK_TYPE_MASK == SOCK_RAW, any protocol)` and
   `socket(AF_INET or AF_INET6, SOCK_DGRAM, IPPROTO_ICMP or
   IPPROTO_ICMPV6)` return `SECCOMP_RET_ERRNO | EPERM` (C301). The kernel
   answers, so no notification reaches the supervisor.
2. `Calls::sockets()` has the rule; `Calls::of` has none (a list of the
   caller); `Calls::allow_raw()` is the opt-in: the call then goes on as
   each other `socket`, to the supervisor.
3. Tests: the BPF run of the rule (each family, type with flags, protocol,
   the high word of an argument, the other calls); a held child with a raw
   ICMP socket: `EPERM` and no notification by default; with the opt-in,
   the supervisor sees the call and proceeds with it, and the answer is the
   kernel's.

## Prove

```sh
cargo test -p pod-hold --all-features
sh scripts/plant-each.sh hold-t544-raw-not-denied hold-t544-type-flags-kept
sh scripts/agent/check-windows.sh
sh scripts/agent/check-macos.sh
```

## Done

2026-11-14, commit 456bcd8. `Calls::sockets()` refuses in the kernel,
with `EPERM`, `socket(AF_INET or AF_INET6, SOCK_RAW with any flag, any
protocol)` and a ping socket (`SOCK_DGRAM` with `IPPROTO_ICMP` or
`IPPROTO_ICMPV6`); `Calls::allow_raw()` is the opt-in (C301), and
`Calls::denies_raw()` says which. podnet maps `--allow-raw icmp` to
`Calls::sockets().allow_raw()`.

`cargo test -p pod-hold --all-features`: each test passed. New:
`filter::tests::a_raw_socket_and_an_icmp_socket_get_eperm_unless_allowed`
(a BPF run of each family, type with flags, protocol, a high word of
garbage, and the calls after the rule) and, in `tests/hold.rs`,
`a_raw_icmp_socket_gets_eperm_unless_the_hold_allows_it`: a held child
gets `EPERM` and the supervisor gets no notification; with the opt-in
the supervisor sees the `socket` call with `SOCK_RAW`, proceeds with it,
and the kernel of this host (root) opened the socket. The notification
tells the filter's answer from the kernel's. Plants, each caught by hand:
`hold-t544-raw-not-denied` (the held test) and
`hold-t544-type-flags-kept` (the BPF test). `check-windows.sh` and
`check-macos.sh`: 0 faults.

# T-568: `pod-enter`: a reason of `abi` carries its own verdict label, and a static object reads "names  in DT_NEEDED" (PodUtils/podvm#331)

**Source:** PodUtils/podvm#331 (COORD-091 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The reason of `Verdict::Refused(String)` is a sentence, and each printer
adds its own label: podvm's `system abi` prints `refused: {why}`, and its
interposer tier prints `podvm {verb}: interpose: declined for {argv0:?}:
{why}`. Six reasons of `crates/pod-enter/src/abi.rs` and
`crates/pod-enter/src/abi/closure.rs` hold a label of their own
(`. refused: ...`, `. note: Read from .dynsym: ...`), so the output says
"refused" two times, or "declined" and then "refused". podvm measured:

```
refused: /workspace/bin/podvm names  in DT_NEEDED, so it was built against unknown, and this rootfs carries glibc (/usr/lib/libc.so.6). refused: A preloaded object is loaded by the payload's OWN loader and resolves its imports against the payload's libc, so this one cannot serve it
```

A static object (no `DT_NEEDED`) gives `names  in DT_NEEDED` (the join of
an empty list) and "built against unknown", which sends the reader to look
for a libc and not at the static link.

## Premise

- Read: `crates/pod-enter/src/abi.rs` (`admits`, `pair_gates`),
  `crates/pod-enter/src/abi/closure.rs` (`admits_set`, `link_set`),
  `crates/pod-enter/src/abi/elf.rs` and `crates/pod-enter/src/abi/image.rs`
  (the reasons of `Unreadable`).
- Not measured here: podvm's printers. The report quotes them.

## Approach

Remove each label inside a reason and keep each sentence whole. A static
object gets its own refusal (`static_gate`), in `admits` after the
architecture and in `admits_set` before the C library of the set. Needs
that name no C library say so, not "built against unknown". Tests: no
reason of each path holds `refused:`, `note:` or `declined:`, or a gap of
two spaces; the static case names the static link. Two plants.

## Prove

```sh
cargo test -p pod-enter --all-features --lib abi::
sh scripts/plant-each.sh enter-abi-reason-carries-a-label enter-abi-static-object-has-no-reason
```

## Done

2026-11-14. The commit that names T-568.

- The six reasons of the report lose their label; each sentence stays
  whole (`. This is a build host ...`, `. The check reads .dynsym, because
  ...`, `. An object that cannot be checked ...`, `. A preloaded object
  ...`, `. The loader checks the version ...`). The two reasons of
  `Unreadable` (`elf.rs`, `image.rs`) lose their `refused:` too (C335).
- `static_gate`: an object with no `DT_NEEDED` is refused with "names no
  library in DT_NEEDED, so it is linked statically. No C library serves
  it, and a preloaded object cannot serve it either: a static program has
  no loader that loads one". `admits` runs it after the architecture,
  `admits_set` before the C library of the set. Needs that name no C
  library read "and no known C library is among them", not "built against
  unknown".
- Tests (`abi::tests::labels`): `a_static_object_is_refused_as_static`,
  `no_refusal_of_admits_carries_a_label` (the architecture, an unknown
  libc, the family, needs with no libc, the version, the symbol),
  `no_reason_of_an_unreadable_object_carries_a_label`; in
  `abi::closure::tests`: `a_static_object_is_refused_as_static_against_a_link_set`,
  and the version and definition refusals of `admits_set` check the labels.
  `cargo test -p pod-enter --all-features`: 181 passed in the library, and
  each other target passed.
- Plants: `enter-abi-reason-carries-a-label` (`refused:` back in the
  family refusal) fails `no_refusal_of_admits_carries_a_label`;
  `enter-abi-static-object-has-no-reason` (no static gate) fails
  `a_static_object_is_refused_as_static`. Each was applied and run by hand.

# T-569: `pod-hostprobe`: `probe_dir_exec` names the filesystem on each `EACCES`, also on a mount that is not noexec (PodUtils/podvm#335)

**Source:** PodUtils/podvm#335 (COORD-092 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`probe_dir_exec` of `crates/pod-hostprobe/src/exec.rs` gives the remedy
"move the directory off this filesystem, for example with $PODVM_STORE"
on each `ExecVerdict::Denied`. It reads no flag of the mount, and the
module doc says "`EACCES` from that run is the `noexec` answer". `EACCES`
from `execve` has more causes: a policy on the path or on the file (an
LSM, a seccomp filter, a sandbox). podvm measured a host with no `noexec`
mount (`grep -c noexec /proc/self/mounts` is 0), where one directory
refuses the run and three directories on the same device execute:

```
store_exec: no: /state/home/.local/share/podvm: a created file does not execute (/state/home/.local/share/podvm/.pod-hostprobe-exec.29370.0: execve refused with EACCES (Permission denied (os error 13))); move the directory off this filesystem, for example with $PODVM_STORE
```

The remedy cannot work there. podvm prints the detail as it is in
`podvm doctor store_exec` and in each verb that enters the store.

## Premise

- Read: `crates/pod-hostprobe/src/exec.rs`, `crates/pod-hostprobe/src/sys/proc.rs`
  (`statfs`, `Statfs::flag`, `ST_NOEXEC`, `ST_VALID`).
- Not measured here: a host with a policy that refuses one path. The
  report gives the measurement.

## Approach

On `Denied`, read the `noexec` flag of the mount of the directory with
`sys::statfs` and `Statfs::flag(ST_NOEXEC)`. `denial_cause(flag,
setting)` maps it to the sentence: `noexec` names the mount and the move
off the filesystem; not `noexec` names a policy on the path or on the
file and what to check, with no move; a flag that cannot be read (`None`:
an error, or no `ST_VALID`) names both causes. Fix the doc of the module
and of `try_exec`. Tests: each branch of `denial_cause`, the flag against
`/proc/self/mounts`, and a real `noexec` tmpfs as root. A plant that
always names the filesystem.

## Prove

```sh
cargo test -p pod-hostprobe --all-features --lib exec::
sh scripts/plant-each.sh hostprobe-exec-always-names-the-filesystem
```

## Done

2026-11-14. The commit that names T-569.

- `exec::mount_noexec(dir)` reads the flag (`None` where `statfs` fails or
  the kernel did not fill `f_flags`). `exec::denial_cause` gives: for
  `noexec`, "the mount of the directory is noexec; move the directory off
  this filesystem, for example with SETTING"; for a mount that is not
  `noexec`, "the mount of the directory is not noexec, so a policy on the
  path or on the file refuses the run (an LSM such as SELinux, AppArmor or
  Landlock, a seccomp filter, or a sandbox); check the policy of this path
  and the audit log of the kernel"; for no flag, both causes and the move
  only "if the mount is noexec" (C336). The doc of the module and of
  `try_exec` no longer says that `EACCES` is the `noexec` answer.
- Tests: `the_flag_of_the_mount_decides_the_remedy` (each branch; no
  "move" and no setting where the mount is not `noexec`),
  `the_noexec_flag_agrees_with_the_mount_table`, and
  `a_noexec_mount_is_named_by_the_probe` (root: a `noexec` tmpfs on the
  scratch directory; it ran here as root and did not skip).
  `cargo test -p pod-hostprobe --all-features`: 132 passed in the
  library, and each other target passed.
- Plant `hostprobe-exec-always-names-the-filesystem` (the flag ignored,
  each denial named as `noexec`) fails
  `the_flag_of_the_mount_decides_the_remedy`; applied and run by hand.

# T-570: `pod-hostprobe`: the refusal of the machine tier runs its legs together (PodUtils/podvm#337)

**Source:** PodUtils/podvm#337 (COORD-093 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Assessment::refusal` of `crates/pod-hostprobe/src/machine.rs` joins its
legs with one space. The reason of a skipped leg is a sentence, so the
name of the next leg runs into it:

```
podvm windows: machine tier refused: qemu-system-x86_64 --version=skip: no qemu-system-x86_64 on PATH, so the emulator leg could not run open(/dev/kvm, O_RDWR)=ENOENT qemu-system-x86_64 -accel help=skip: no qemu-system-x86_64 on PATH, so the accelerator list could not be read
```

`podvm probe` also prints the verdict two times
(`refused: machine tier refused: ...`): podvm's report
(PodUtils/podvm:crates/podvm-probe/src/report.rs, `machine_block`) adds
`refused: ` before the string. The expected output separates the legs with
`; ` and has one verdict word.

## Premise

- Read: `crates/pod-hostprobe/src/machine.rs` (`refusal`,
  `refusal_detail`), `crates/pod-hostprobe/src/supervise.rs` (`refusal`,
  the same join), `crates/pod-hostprobe/src/report.rs` and
  `crates/pod-hostprobe/src/report/` (the JSON reader and writer of
  podcrates: it holds no refusal and prints no verdict word).
- Not measured here: podvm's printers. The report quotes them.

## Approach

Join the legs with `; ` after `machine tier refused: `. The supervise
tier has the same join: fix it in place. podcrates's report prints no
`refused:` before the string, so the double comes from podvm's printer
alone: podvm drops its own prefix (C337). Tests pin the separator and one
verdict word; a plant puts the space back.

## Prove

```sh
cargo test -p pod-hostprobe --all-features --lib -- machine:: supervise::
sh scripts/plant-each.sh hostprobe-machine-legs-run-together hostprobe-supervise-legs-run-together
```

## Done

2026-11-14. The commit that names T-570.

- `machine::Assessment::refusal` gives `machine tier refused: LEG; LEG;
  LEG`; `supervise::Assessment::refusal` gives `SCOPE refused: LEG; LEG`
  (the same join, fixed in place). podvm's case now reads
  `machine tier refused: qemu-system-x86_64 --version=skip: no
  qemu-system-x86_64 on PATH, so the emulator leg could not run;
  open(/dev/kvm, O_RDWR)=ENOENT; qemu-system-x86_64 -accel help=skip: ...`.
  The JSON field `tiers.machine.refusal` of podvm carries the same string.
- The double verdict: podcrates's `report` module prints no refusal and
  no `refused:`. The `refused: ` before the string is in podvm's printer
  (PodUtils/podvm:crates/podvm-probe/src/report.rs, `machine_block`), and
  podvm drops it (C337). podcrates keeps the verdict in the string.
- Tests: `machine::tests::the_legs_of_a_refusal_are_separated_where_a_reason_ends`
  (the three legs of podvm's case, the whole string, one `refused`) and
  `supervise::tests::the_refusal_names_every_missing_leg_in_run_order`
  (the whole string). `cargo test -p pod-hostprobe --all-features`: each
  test passed.
- Plants `hostprobe-machine-legs-run-together` and
  `hostprobe-supervise-legs-run-together` (a space between legs again)
  fail their tests; each was applied and run by hand.

# T-567: `pod-rootfs`: the completion of a root of two layers, the lower layer read-only (PodUtils/podvm#326)

**Source:** PodUtils/podvm#326 (COORD-090 of podvm; PodUtils/podvm@T-1749), PodUtils/podvm#327 (COORD-091, the acceptance test), #146.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm completes the root of each run before the entry with
`pod_rootfs::complete`: `/etc/hosts`, `/etc/resolv.conf`, `/etc/passwd`
and `/etc/group`, `/etc/mtab`, the CA bundle and the directories it scans,
the sources of each package manager, the device shims and the links of
`/dev/fd`, and a read of `lib/` for the C library. Each step works on one
root path. With the overlay root of T-486
(`Root::Overlay { lower, upper: Upper::Dir { upper, work } }`) the lower
layer is the shared extracted image and must not change; each write must
land in `upper`. A copy-up of a fixed list of paths in podvm breaks at the
first new path, and cannot serve a scan of a directory that both layers
hold (`etc/ssl/certs`, `etc/apt/sources.list.d`).

The ask: a form of the completion for two layers. (1) A read (a file, a
link, a stat, a listing) sees `upper` over `lower`; an entry of `upper`
hides the same name of `lower`; a listing is the union. (2) A write goes
to `upper` only; a change of a file that only `lower` holds copies it up
first (mode, owner where the process may set it, link target); a new file,
link or directory is made in `upper`, with its parent directories copied
up (their modes). (3) A remove of an entry that only `lower` holds is
refused with a typed error; say whether a step removes. (4) `lower` is
never opened for write; a test holds it to a digest. podvm sent its
acceptance test (PodUtils/podvm#327) for `crates/pod-rootfs/tests/`.

## Premise

- Read: PodUtils/podvm#326 and #327 (2026-11-14); each module of
  `crates/pod-rootfs` (each path of the root goes through `write::Root`);
  `pod_extract::safety` (the `InRoot` walk); the digest of
  `crates/pod-enter/tests/confine/overlay.rs` (T-486).
- Measured on this host (Linux 6.18, ext4, as root, and as root with no
  `CAP_MKNOD`): a whiteout (`mknod` 0:0) and a `user.` attribute are
  permitted.
- Not measured: a mount of overlayfs over an upper layer that the crate
  completed (podvm's Prove of PodUtils/podvm@T-1749 does it).

## Approach

1. `Settings::upper: Option<PathBuf>`; with it, `complete` opens
   `write::Root::layers(lower, upper)`. Each operation of `Root` asks for
   the two layers first, so each step works unchanged.
2. `write::layers`: the resolution of a path in the merged view, one
   component at a time from a descriptor of each layer (`O_NOFOLLOW`), a
   link followed in the process, held in the root; whiteouts and opaque
   directories honored; a copy-up of a file (bytes, owner, mode) and of
   each parent directory (mode, owner); `LayerRefusal::{Remove, Opaque}`.
3. `pod-hostprobe::sys`: `fgetxattr` and `fsetxattr` for the opaque mark.
4. Tests: the whole completion of a fixture on two layers against the
   completion of one root that holds the same tree, the digest of `lower`
   with its times, the union, the hiding, the copy-up with its mode, the
   typed refusal; podvm's acceptance test; three plants.

## Prove

```sh
cargo test -p pod-rootfs --all-features
cargo test -p pod-hostprobe --all-features --lib sys::tests
sh scripts/plant-each.sh rootfs-layers-write-to-lower rootfs-layers-list-upper-only rootfs-layers-lower-over-upper
sh scripts/agent/check-windows.sh
sh scripts/agent/check-macos.sh
```

## Done

2026-11-14, commit f98067e. `pod-rootfs` completes a root of two layers
(calls C330 to C334): `Settings::upper`, `write::Root::{layers, upper,
written}`, `write::layers`, `write::{LayerRefusal, layer_refusal}`. A read
sees `upper` over `lower` (a whiteout and an opaque directory of `upper`
honored), a listing is the union, each write goes to `upper`, a change of
a file of `lower` copies it up first (bytes, owner, mode), each parent
directory is copied up with its mode and owner, and `lower` only opens for
read. A path resolves one component at a time with `O_NOFOLLOW` from a
descriptor of each layer, each link of the merged view followed in the
process, held in the root. `pod-hostprobe::sys` has `fgetxattr` and
`fsetxattr`.

The steps that remove: the device step removes a symlink at a device
path before the node (on two layers a link of `lower` stays, hidden under
the new node or shim, and the row is the row of one root), and
`ca-hash-dir` removes an old certificate file of the crate (on two
layers, one of `lower` is refused with `LayerRefusal::Remove`, and the
row is a failed row with the refusal). A replace (`Root::write`) of an
entry of `lower` is no remove: the new file of `upper` hides it.

`cargo test -p pod-rootfs --all-features`: 81 unit tests and the 3 tests
of `tests/two_layers.rs` passed, as root and as root with no `CAP_MKNOD`
(the shim path; the first test of podvm then stops with `SKIP:`, C334).
New: `write::layers::tests::{an_entry_of_upper_hides_the_same_name_of_lower,
a_listing_of_two_layers_is_the_union, a_change_of_a_lower_file_copies_it_up_with_its_mode,
a_remove_of_a_lower_entry_is_refused_with_its_type, a_link_resolves_in_the_merged_view,
layers_that_hold_each_other_are_refused}` and
`write::layers::tests::complete::two_layers_complete_as_one_root_and_the_lower_layer_keeps_its_digest`
(a fixture with a read-only passwd, links into `/proc` and out of the
root, a symlinked `lib` and trust store, a hash-indexed CA directory,
`http://` sources in a file and in a directory that both layers hold, and
a link at `dev/null`: the merged view is the tree of the completion of one
root, the rows agree, the lower layer keeps its digest with the times,
the upper layer holds no whiteout and no unchanged copy, and a second run
changes nothing). The test of the copy-up also makes a new directory
under a directory of `lower` alone, which the first test of podvm needs
(`etc/apt/apt.conf.d`). `cargo
test -p pod-hostprobe --all-features --lib sys::tests`:
`an_extended_attribute_comes_back_through_the_descriptor` passed. Plants,
each caught by hand: `rootfs-layers-write-to-lower` (a mode change of a
lower file goes to `lower`: "the completion changed the lower layer"),
`rootfs-layers-list-upper-only` ("a listing is the union of both
layers"), `rootfs-layers-lower-over-upper` ("the upper layer hides the
lower one"); `sh scripts/plant-each.sh --apply`: 0 stale.
`check-windows.sh` and `check-macos.sh`: 0 faults.

# T-573: `pod-supervise`: a foreground holder, so that a run that the caller waits for is Running (PodUtils/podvm#339)

**Source:** PodUtils/podvm#339 (COORD-094 of podvm; PodUtils/podvm@T-1786, PodUtils/podvm#330)
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A beta tester's defect of podvm. A foreground `podvm run` is recorded
`Created` for the whole life of its payload. `pod_supervise::create`
writes `Created`, and only the detached launcher writes `Running`
(`crates/pod-supervise/src/launcher/supervise.rs`). So while the payload
runs: `ps` hides it (`list` filters `Running`), `system df` counts 0
running, `kill` refuses ("is created and not running"), `wait` refuses,
and `stop` returns `Ok((c, false))` at once: `podvm stop NAME` prints the
name and exits 0, and stops nothing.

In `pod-supervise`, `Running` means a launcher: it holds `lock_path(id)`
for its life (the whole test of `reconcile`), and `kill`, `stop` and
`wait` reach it through `launcher::signal` and `launcher::wait` on its
socket. A foreground run has no launcher. A `Running` that podvm writes
into the table reads as `Dead` at the next reconcile (no lock held), or
makes `stop` fail to connect.

The ask: a holder for a payload that the caller runs itself
(`foreground(&settings, &id, payload_pid)` takes the lock and writes
`Running`, the pid and `started_at`; `finish(exit_code)` writes `Exited`,
the code and `finished_at`; a drop with no `finish` writes `Dead`). It
holds `lock_path(id)` for its life; it serves the socket protocol of the
launcher on a thread (`SIG` to the payload, `WAIT` answered with the code
of `finish`); `kill`, `stop` and `wait` then work with no change, and
`ps` lists the run `Up`. podvm's Prove: `ps` lists the run while it
sleeps, `system df` counts it running, `kill` and `wait` work, and `stop`
ends the payload within its grace and exits 0 only then.

## Premise

- Read: `crates/pod-supervise/src/lib.rs` (the verbs: `kill` and `stop`
  ask `State::Running`, then talk to the socket),
  `crates/pod-supervise/src/table.rs` (`reconcile` takes the lock of
  each `Running` record; held means alive),
  `crates/pod-supervise/src/launcher.rs` (`handle`: `SIG N` is
  `kill(pid)`, safe only for the parent before the reap; `WAIT` is held
  until the end), `crates/pod-supervise/src/launcher/supervise.rs` (the
  order: the lock, the socket, the record `Running`; at the end the
  record, the removal of the socket, the answers, the release of the
  lock), `crates/pod-supervise/src/lock.rs`, the test
  `nothing_on_the_spawn_path_can_spawn_a_thread` (the crate starts no
  thread).
- Read: the launcher signals the payload only, not its process group
  (`crates/pod-supervise/src/lib.rs`: "`stop` and `kill` signal the
  payload only").
- Read: `flock` locks belong to the open file description, so a
  `reconcile` in the process of the hold also sees the lock held.
- Not measured: a foreground run of podvm with the hold (podvm's own
  Prove).

## Approach

1. `pod_supervise::foreground::<X>(&s, want, payload_pid) ->
   Result<Foreground<X>>`: a reconcile and a find, a refusal of a
   `Running` record, a pidfd of the payload, the lock of the container,
   the control socket (`launcher::listen`, shared with the launcher), the
   thread of the server, then the record `Running` with `pid`,
   `launcher_pid` (the process of the hold) and `started_at` (C345).
2. The thread answers each request with `launcher::handle` (shared with
   the launcher): `SIG N` is `pidfd_send_signal` on the pidfd (C346), a
   `WAIT` is held. A stop pipe ends the thread: `exit N` from `finish`, or
   nothing from a drop.
3. `Foreground::finish(code)`: the record `Exited` (the launcher's
   `ended`), the removal of the socket, the code to each waiter, the join
   of the thread, then the release of the lock (C347). A drop with no
   `finish` writes `Dead` (`noticed`, `finished_at`), then the same close
   with no answer: a waiter reads the record again.
4. The thread is the one thread of the crate. `launcher::start` refuses
   while a hold lives in the process (C348). The hold applies no
   `wall_ms`, kills no tree and writes no `end` (C349).
5. `pod_hostprobe::sys::pidfd_send_signal`, with its test.
6. A read bound (2 s) on each control request, in the launcher too: a
   client that connects and sends nothing stopped the watch of the
   payload, and would stop the `finish` of a hold.

## Prove

```sh
cargo test -p pod-supervise --all-features
cargo test -p pod-hostprobe --all-features --lib -- sys::tests::a_pidfd_signals_its_process_and_not_a_reaped_one
sh scripts/plant-each.sh supervise-t573-hold-takes-no-lock supervise-t573-drop-writes-nothing supervise-t573-wait-answered-at-once supervise-t573-start-not-refused
sh scripts/agent/check-windows.sh
sh scripts/agent/check-macos.sh
```

## Done

2026-11-14, commit c00d5fa. `pod_supervise::foreground::<X>(&s, want,
payload_pid) -> Result<Foreground<X>>` and `Foreground::finish(code) ->
Result<()>` (`crates/pod-supervise/src/foreground.rs`); a drop with no
`finish` writes `Dead`. The hold takes the lock of the container, serves
the control socket on one thread (`launcher::listen` and
`launcher::handle`, shared with the launcher; `SIG` through
`pod_hostprobe::sys::pidfd_send_signal`, new), and writes `Running`;
`start` refuses while a hold lives. Calls C345 to C349.

`cargo test -p pod-supervise --all-features`: 30 unit tests,
`tests/foreground.rs` 6 steps (a held payload is `Up` and `reconcile`
keeps it; a second hold and a `start` are refused; `kill` reaches it;
`stop` with a grace of 10 s ends it with no SIGKILL; a wait before
`finish` gets the bound and a wait at `finish` gets its code; a drop
writes `Dead`; a killed holder process reads `Dead`), `lifecycle` 5
steps, `tree` 7 steps, each passed. The foreground binary passed 30 runs
in a loop. `cargo test -p pod-hostprobe --all-features`: 130 unit tests
passed, with `a_pidfd_signals_its_process_and_not_a_reaped_one`. Plants,
each caught by hand with its EXPECT text:
`supervise-t573-hold-takes-no-lock`, `supervise-t573-drop-writes-nothing`,
`supervise-t573-wait-answered-at-once`,
`supervise-t573-start-not-refused`; `plant-each.sh --apply`: 0 stale.
`check-size.py`, `check-windows.sh` and `check-macos.sh`: 0 faults.

# T-580: `pod-rootfs`: an image with no CA bundle gets the host bundle when `host_cas` is false (PodUtils/podvm#341)

**Source:** PodUtils/podvm#341 (COORD-095 of podvm; PodUtils/podvm@T-1818; an external QA report of podvm, finding F-18).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`ca_bundle` in `crates/pod-rootfs/src/pkg/bundle.rs` writes `settings.host_bundle` to each usual path whose directory exists when the image has no bundle, and it does not read `settings.host_cas` on that path. Only the path of an image that has a bundle reads `host_cas`. So `podvm run --no-host-cas` of an image with no CA bundle still gets the host bundle, which can hold an intercepting CA that `SSL_CERT_FILE` names.

## Premise

- Read: PodUtils/podvm#341; `crates/pod-rootfs/src/pkg/bundle.rs` (`ca_bundle`, the branch `present.is_empty()`).

## Approach

When `host_cas` is false, the branch with no bundle gives the same `Skipped` row (degraded) as when the host gives no bundle, and writes no file. A test: an image with no bundle, `host_cas` false and a host bundle given, writes no file. A plant that the test catches.

## Prove

```sh
cargo test -p pod-rootfs --all-features
```

## Done

2026-11-14, commit 5502330. With `Settings::host_cas` false, `ca_bundle`
writes no file into an image with no CA bundle and gives one row
`ca-bundle`, `Skipped` and degraded, that names the bundle of the host it
did not write (call C369). `cargo test -p pod-rootfs --all-features`: 82
unit tests and 3 tests of `two_layers` passed, with
`no_host_cas_writes_no_host_bundle_into_an_image_with_none` (a bundle
named by `SSL_CERT_FILE`, and one that no variable named), which fails on
the code before the fix. Plant `rootfs-t580-no-bundle-ignores-host-cas`,
caught by hand with its EXPECT text; `plant-each.sh --apply`: 0 stale. `check-size.py`, `check-windows.sh` and `check-macos.sh`: 0 faults.

# T-581: `pod-extract`: a file of mode 4755, 2755 or 6755 loses its setuid and setgid bits (PodUtils/podvm#342)

**Source:** PodUtils/podvm#342 (COORD-096 of podvm; PodUtils/podvm@T-1813; an external QA report of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`crates/pod-extract/src/apply.rs` opens a file with `want = (mode | 0o600) & 0o7777` and calls `fchmod(fd, want_final)` after the content only when `want_final != want`. For a mode of 4755, 2755 or 6755 the two are equal, so no `fchmod` runs, and the `write` of the content as a user that is not root has already cleared `S_ISUID` and `S_ISGID`. As uid 1000, 11 programs of `debian:bookworm-slim` lose their setuid or setgid bit.

## Premise

- Read: PodUtils/podvm#342; `crates/pod-extract/src/apply.rs` (the open with `want`, the `fchmod` of `want_final`, the sidecar of a widened mode).

## Approach

After the last write, call `fchmod(fd, mode & 0o7777)` when the mode has a bit of `0o7000`, also when it is equal to `want`. A mode that the kernel refuses goes into the sidecar, as the widened mode does. Tests of 4755, 2755 and 6755 as the user of the test, and as root where the test runs as root. A plant that the test catches.

## Prove

```sh
cargo test -p pod-extract --all-features
```

## Done

2026-11-14, commit bc89311. A regular file whose mode has a bit of
`0o7000` gets `fchmod` on its descriptor after the last write; the mode
of the descriptor is read back, and a mode that the kernel did not keep
goes into the sidecar as `applied.mode` (calls C370, C371).
`cargo test -p pod-extract --all-features`: 58 unit tests passed, with
`drive::setid::set_id_bits_survive_the_write` (4755, 2755 and 6755 as
root, then the test binary again as uid 1000 and gid 1000:
`drive::setid::worker_extracts_as_a_user`; in a directory of group 0
with `S_ISGID` the sidecar records 0755 and 4755). On the code before
the fix the worker fails: `bin/su` is 0755, not 4755. Plants
`extract-t581-set-id-bits-not-set-again` and
`extract-t581-kept-mode-not-recorded`, each caught by hand with its
EXPECT text; `plant-each.sh --apply`: 0 stale. `check-size.py`, `check-windows.sh` and `check-macos.sh`: 0 faults.

# T-582: `pod-supervise`: `start` keeps the end fields of the run before, and a `Dead` record keeps its pid (PodUtils/podvm#343)

**Source:** PodUtils/podvm#343 (COORD-097 of podvm; PodUtils/podvm@T-1807; an external QA report of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`start` sets `state`, `launcher_pid` and `pid`, and keeps `exit_code`, `finished_at`, `end` and `noticed` of the run before. So `podvm inspect` of a restarted container shows `running` with the exit code 143 of the run before. `reconcile` writes `Dead` and keeps `pid`, so the record names a pid that is not its process.

## Premise

- Read: PodUtils/podvm#343; `crates/pod-supervise/src/lib.rs` (`start`, `reconcile`), `launcher/supervise.rs` and `foreground.rs` (T-573: the hold writes the same records).

## Approach

Clear `exit_code`, `finished_at`, `end` and `noticed` when the launcher (or the foreground hold of T-573) reports that the payload runs. Clear `pid` and `launcher_pid` when the record becomes `Dead`. A test of each, and a plant.

## Prove

```sh
cargo test -p pod-supervise --all-features
```

## Done

2026-11-14, commit d019392. `Container::mark_running` (the launcher, a
foreground hold, the value of `start`) clears `exit_code`,
`finished_at`, `end` and `noticed`; `Container::mark_dead` (the
reconcile with a free lock or no lock file, the drop of a hold) clears
`pid` and `launcher_pid` and sets `finished_at` when it has none (calls
C372, C373). `cargo test -p pod-supervise --all-features`: 31 unit tests
(with `table::tests::a_new_run_clears_the_end_and_a_dead_record_names_no_pid`),
`foreground` 6 steps (a hold again after an exit of 143; no pid on each
`Dead`), `lifecycle` 5 steps (a `start` again after an exit of 143; no
pid on `Dead`), `tree` 7 steps, each passed; `lifecycle` and
`foreground` fail on the code before the fix. Plants
`supervise-t582-run-keeps-the-exit-code`,
`supervise-t582-dead-keeps-the-pid`,
`supervise-t582-launcher-keeps-the-end`, each caught by hand with its
EXPECT text; the patch of `supervise-t573-drop-writes-nothing` follows
the new code of the drop. `plant-each.sh --apply`: 0 stale. `check-size.py`, `check-windows.sh` and `check-macos.sh`: 0 faults.

# T-583: `pod-confine` and `pod-enter`: an `exec=` rule does not deny a program that the image's loader starts (PodUtils/podvm#344)

**Source:** PodUtils/podvm#344 (COORD-098 of podvm; PodUtils/podvm@T-1819; an external QA report of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

On podvm's loader family (the userland rung) the kernel executes the loader of the image from a system directory. Landlock checks `EXECUTE` on the loader and only `READ` on the program, so a script and a dynamic ELF outside the `exec=` paths of `--podvm-confine` run. The QA report also says that a static ELF under a granted `exec=/tmp` is denied; the report contradicts itself there.

## Premise

- Read: PodUtils/podvm#344; the rules of `exec=` in `pod-confine` (the Landlock rules: the handled set and the grants) and in `pod-enter` (the userland rung and its loader).

## Approach

1. Check that `LANDLOCK_ACCESS_FS_EXECUTE` is in the handled set and is granted on each `exec=` path; a test settles the case of a static ELF under `exec=`.
2. Add an API that answers whether a resolved program may run under the exec table of the rules, so that podvm's interposer checks it before it maps the program (Landlock cannot see that exec).
3. Tests of a static ELF, a dynamic ELF and a script, inside and outside an `exec=` path, on the kernel rung and through the API.

## Prove

```sh
cargo test -p pod-confine -p pod-enter --all-features
```

## Done

2026-11-14, commit 9413cab. The kernel rung holds: `EXECUTE` is in the
handled set at each ABI, and a rule with `Access::EXECUTE` grants it; a
static ELF, a dynamic ELF and a script run under an execute path and
fail with `EACCES` outside it (Linux 6.18, ABI 7). The static ELF of the
report runs under its execute path. The entry with no chroot does not
hold: the loader, the interpreter and a memfd run each program outside
the execute paths (measured). New: `pod_confine::ExecTable`
(`Spec::exec_table`, `resolved`, `allows`, `encode`, `decode`),
`pod_confine::exec::allows_in` (no allocation, for a copy in podvm's
interposer), `pod_enter::Names::exec_table` (`POD_ENTER_EXEC_TABLE`,
set for a confined payload of the entry with no chroot, each value of
the caller removed), `pod_enter::check_exec(&plan, program)`
(`Error::CannotInvoke`, 126), `pod_testkit::elf`. Calls C386 and C387.

`cargo test -p pod-confine -p pod-enter --all-features`: pod-confine 37
unit tests (`exec::tests` 4) and `tests/exec.rs` 1; pod-enter 186 unit
tests (`confine::tests` 3) and the integration tests; no skip of the
new tests on this host. Plants `confine-exec-table-no-boundary`,
`confine-execute-not-handled`, `confine-execute-not-granted`,
`enter-check-exec-allows-each`, `enter-exec-table-not-set` and
`enter-exec-table-of-the-caller`: each fails its test with its EXPECT
text.

# T-584: `pod-enter`: a plan with two limits of one resource fails with `EPERM` (PodUtils/podvm#345)

**Source:** PodUtils/podvm#345 (COORD-099 of podvm; PodUtils/podvm@T-1827; an external QA report of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podvm run --ulimit nofile=64 --ulimit nofile=128` fails in the child: `pod-enter` applies the two entries in order, the first lowers the hard limit to 64, and the second cannot raise it (`EPERM`). docker keeps the last value. podvm now coalesces the entries itself.

## Premise

- Read: PodUtils/podvm#345; `crates/pod-enter/src/limits.rs` and its tests.

## Approach

Refuse a plan with two entries for one resource before the child starts, with a typed error that names the resource, so that each caller coalesces first. A test and a plant.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Done

2026-11-14, commit f222da5. Each entry refuses a plan with two limits of
one resource before the fork with the new `Error::LimitTwice(Resource)`
(`Class::Usage` as a `Failure`); `limits::repeated` gives the resource to
a caller. The check of `MOST` moved before the banner. Call C383.

`cargo test -p pod-enter --all-features`: 183 unit tests (2 new in
`limits::tests`) and the integration tests. The new test fails on the
old code with `setrlimit(RLIMIT_NOFILE): EPERM`. Plant
`enter-limit-twice-reaches-the-child` fails it.

# T-585: `pod-oci`: the grammar of an insecure registry host, and a platform list with no repeat and no attestation (PodUtils/podvm#346)

**Source:** PodUtils/podvm#346 (COORD-100 of podvm; PodUtils/podvm@T-1842, PodUtils/podvm@T-1836; an external QA report of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`normalise_host` (`crates/pod-oci/src/transport.rs`) refuses only a URL and a `/`, so it takes a host with a space or a `!`. The `NoPlatform` refusal of an index lists `windows/amd64` twice, as it does not show `os.version`, and lists the attestation manifests as `unknown/unknown`.

## Premise

- Read: PodUtils/podvm#346; `crates/pod-oci/src/transport.rs` (`normalise_host`); `crates/pod-oci/src/spec.rs` (`NoPlatform`, the list `offered`).

## Approach

A host is a DNS name or an IP literal (IPv6 in brackets), with an optional port; anything else is refused with a typed error. The list `offered` has no duplicate, no entry with the annotation `vnd.docker.reference.type: attestation-manifest`, and `os.version` where the index gives it. Tests and a plant for each.

## Prove

```sh
cargo test -p pod-oci --all-features
```

## Done

2026-11-14, commit cf68521. `normalise_host` and the domain of a
reference take one grammar (`host`): a DNS name, an IPv4 address or an
IPv6 address in brackets, with an optional port from 1 to 65535; each
other text is `Refusal::Host { host, why }` (`Class::Usage`). An IPv6
registry in brackets now parses as a reference. The list `offered` of
`NoPlatform` has no repeat, no attestation manifest (no candidate
either), and `os.version` (`windows(10.0.17763.6532)/amd64`). New:
`spec::Platform::os_version`, `Platform::full_word`,
`Descriptor::is_attestation`, `REFERENCE_TYPE`, `ATTESTATION`. Calls
C384 and C385.

`cargo test -p pod-oci --all-features`: 94 unit tests (4 new) and the
integration tests. Plants `oci-insecure-host-any-text`,
`oci-offered-repeats-a-platform`, `oci-offered-names-an-attestation`
and `oci-offered-drops-the-os-version`: each fails its test.

# T-586: `pod-netlab`: the texts of a knob give the value as written, with its unit and range; the differences from sand-net (PodUtils/podvm#347)

**Source:** PodUtils/podvm#347 (COORD-101 of podvm; PodUtils/podvm@T-1837, PodUtils/podvm@T-1847; an external QA report of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** partial

## Problem

The errors of the knobs give the scaled value with no unit (`--loss 101` reads "loss 10100 is out of its range 1 to 2000"), do not name the value (`--tcp 70000`), call a negative number "not a whole number", and say that `--cgnat` "needs nat44" where the scenario `cgnat` uses `both`. The surface differs from sand-net: 12 scenarios are missing (`corp-proxy-pod`, `vpn-*`, `warp-*`), five value sets differ, `--icmp allow` is refused, and `--loss` stops at 20 percent.

## Premise

- Read: PodUtils/podvm#347; `crates/pod-netlab/src/knobs/flags.rs`, `crates/pod-netlab/src/knobs/check.rs`; the list of scenarios; podvm's issue 260 (COORD-041, the lab guest of PodUtils/podvm@T-1662).

## Approach

1. Each error gives the value as the user wrote it, its unit and its range. A negative number gets its own text. The text of `--cgnat` agrees with the scenario.
2. For each difference from sand-net: add the scenario or the value, or write the reason in the README of the crate. Tests of the texts, and a plant.

## Decision

Calls C388 and C389. Done in commit 405ee36 (2026-11-14; `tests/knobs.rs` 15 tests, plant `netlab-range-text-no-unit`): the texts (the value as written with its
unit and range, a negative number, a bad word with its value, a stray
word, `--cgnat`), `--icmp allow`, and the reason of each other
difference in the README of the crate. Open: the five knob sets of the
QA report (`symmetric-nat`, `pmtu-*`, `cgnat*`, `nat64-*`, `locked-443`
and `corp-proxy`). Issue 178 gives no source for them, and sand-net's
source is gone: podvm gives the source of the values of the report, or
the sets stay as call C145 derived them.

## Prove

```sh
cargo test -p pod-netlab --all-features
```

# T-590: `pod-guest`: `fetch::store` resumes a download by Range, checks the size and the sha256, and has a ceiling for each entry (PodUtils/podvm#350, item 1)

**Source:** PodUtils/podvm#350 (COORD-103 of podvm; the Windows guest of podvm).
**Category:** feature
**Milestone:** M7
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podvm runs Windows and DOS guests from media that it fetches itself (the owner of podvm accepts the terms of the vendors; podvm's ruling "Windows media"). A medium of some GB breaks off on a slow line, and `pod_guest::fetch::store` starts again from zero. podvm asks for a `.part` file, a resume after a break by Range, a check of the size against `Content-Length`, a sha256 check at the end, and a ceiling for each entry (PodUtils/podvm@T-1862). podvm adds the check of free disk, of `RLIMIT_FSIZE` and the progress line in its own wrapper.

## Premise

- Read: PodUtils/podvm#350; `crates/pod-guest/src/fetch.rs`.

## Approach

Write to `NAME.part`; on a new call, send `Range: bytes=N-` and take a `206` (a `200` starts again from zero); check `Content-Range` and the total size against `Content-Length`; check the sha256 over the whole file; rename to `NAME` only after the check. A ceiling of bytes for each entry refuses a larger body with a typed error. Tests against a local HTTP stand-in that breaks the body once, gives `200` to a Range, and gives a wrong size; plants.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Done

2026-11-14, commit 8e4b3ca. `pod_guest::fetch::store(&mut origin, dest,
want, ceiling, tries)` takes an `Origin` (`get(from) -> Reply { status,
length, range, body }`, the caller's HTTP client; `Stream::new(reader,
declared)` for one reader) and writes `NAME.part` under an exclusive lock
(`Refusal::Busy`). A break resumes with `Range: bytes=N-`; a `206` must
start at `N` and agree with its `Content-Length`; a `200` starts again
from zero; a `416` of the size of the file is a whole file. The size of
the object stays the same in each answer and a body does not pass it
(`Refusal::Size`); the ceiling of the entry holds for the declared size,
a `Content-Range` total and the bytes; the sha256 covers the whole file,
and the rename comes after the check. A partial file of an earlier call
resumes only with a pinned digest. New: `Reply`, `Stream`, `Span`,
`parse_content_range`, `Refusal::{Size, Range, Status, Broken, Busy}`,
`Refusal::keeps_part`. Calls C395 to C398.

`cargo test -p pod-guest --all-features`: 104 unit tests passed at the
commit (7 tests of the store keep their names; 9 new, 7 of them against
the HTTP stand-in of `pod-testkit`: a break and a resume, a later call
pinned and not pinned, a `200` to a Range, a body past its
`Content-Length`, a `206` from another offset, a `Content-Range` against
its `Content-Length`, a size that changes, a range over the ceiling, a
`416` of a whole file, `404` and `503`); the stand tests passed 30 runs
in a loop. Plants: `guest-fetch-range-offset-unchecked`,
`guest-fetch-200-to-a-range-appends`, `guest-fetch-body-past-its-size`,
each caught by hand.

# T-591: `pod-udf`: a new crate that reads UDF and gives the extent of a file in an ISO (PodUtils/podvm#350, item 2)

**Source:** PodUtils/podvm#350 (COORD-103 of podvm; the Windows guest of podvm).
**Category:** feature
**Milestone:** M7
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A Windows ISO holds `ValidationOS.vhdx` (about 0.9 GB) in a 2.5 GB image. With the extent of the file in the image, a client fetches only that extent by Range requests. podvm asks for a UDF reader that finds a file by its path and gives its extents (PodUtils/podvm@T-1863). If podcrates declines, podvm vendors winquick's `udf.rs` (Apache-2.0).

## Premise

- Read: PodUtils/podvm#350; ECMA-167 and the UDF 2.60 specification (the anchor volume descriptor at sector 256, the partition and logical volume descriptors, the file set descriptor, file entries and extended file entries, the file identifier descriptors, short and long allocation descriptors).

## Approach

A new crate `pod-udf` with no I/O of its own: a trait that reads sectors at an offset, so that a caller reads from a file or by Range requests. `find(path) -> Extents` (the byte ranges in the image, in order, and the size). UDF 1.02 to 2.60 as Windows ISOs use them; metadata partitions where a Windows ISO has one. Typed errors, a limit on the depth and on the count of entries. Tests with a small UDF image built in the test or kept under `tests/data` (made by a tool, with its command written beside it); a fuzz target; the static probe.

## Prove

```sh
cargo test -p pod-udf --all-features
```

## Done

2026-11-14, commit 0ac0022. The new crate `pod-udf`: `Udf::open(reader)`, `Udf::open_with(reader, Limits)`, `Udf::find(path) -> Extents { size, parts: Vec<Extent> }` (`Extent::Data { offset, len }`, `Extent::Zero { len }`; `Extents::range()` for a file of one part), `Udf::list(path) -> Vec<Entry>`, `Udf::read(&extents, max)`, `find(reader, path)`; the trait `ReadAt::read_at(offset, buf)` with `Seeker(R: Read + Seek)`; `Error` and `TagFault`. ECMA-167 with UDF 1.02 to 2.60: the anchor at block 256 (2048, 512 or 4096 bytes), the main and the reserve volume descriptor sequence, partition maps of type 1 and the metadata partition (its mirror stands in), file entries and extended file entries with `short_ad`, `long_ad`, data in the entry and allocation extent descriptors, names in OSTA compressed unicode (8, 16, 254, 255), each tag checked. Calls C404 to C408. New code from the specifications; no dependency.

- `cargo test -p pod-udf --all-features`: 17 unit tests and 1 doc test, against images of the writer of the tests (`src/tests/writer.rs`; no `mkisofs`, `genisoimage` or `xorriso` on the host): a file in a subdirectory, each revision with `short_ad` and `long_ad`, a metadata partition whose file has two extents, a missing path, a file of two extents and a hole, an embedded file, names with no regard to case and in UTF-16, the limits, no anchor and a failed reader, a `Seeker`, the CRC; a corrupt descriptor (CRC, checksum, location), the reserve sequence, the metadata mirror, allocation extent descriptors (a continued list, a loop to the limit), the unsupported structures. 1 ignored test writes the fuzz seeds.
- Plants, each caught by hand: `udf-crc-unchecked`, `udf-second-extent-dropped`, `udf-metadata-first-extent-only`, `udf-reserve-sequence-unused`, `udf-allocation-extent-not-followed`, `udf-depth-unbounded`.
- The fuzz target `udf_image` (sparse records; 3 seeds of the test writer): 600,000 mutations with no panic, in a scratch build of the target body on stable Rust. The static probe and the lean probe call the reader.
- clippy, rustfmt and `cargo doc` are clean; `check-size.py`, `check-probe.py --no-tree`, `check-publish-order.py`, `check-design-paths.py` agree; `check-windows.sh` and `check-macos.sh`: 0 faults.
- Next: the owner reserves `pod-udf` on crates.io (TODO/PROGRESS.md, "Owner actions"); podvm takes the crate at the next tag (PodUtils/podvm@T-1863).

# T-592: `pod-guest`: the agent runs the command in a child `cmd /c`, writes a `WQREADY` marker, and has a keep-alive mode (PodUtils/podvm#350, item 3)

**Source:** PodUtils/podvm#350 (COORD-103 of podvm; the Windows guest of podvm).
**Category:** defect
**Milestone:** M7
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The agent of `pod-guest` runs the command with `call %WQ%\WQCMD.CMD`, so a payload that ends in `exit` stops the agent before it writes its results and shuts the guest down, and the run times out (PodUtils/podvm@T-1864). podvm also needs a marker that the agent is ready, and a mode that keeps the guest up after the command, for a warm start and `exec` later.

## Premise

- Read: PodUtils/podvm#350; `crates/pod-guest/src/agent.rs` (`AGENT_CMD` and its tests).

## Approach

Run the command as `cmd /c %WQ%\WQCMD.CMD < NUL > ... 2> ...` and record its exit code; write `WQREADY` to the mailbox when the agent starts; a keep-alive mode does not run `shutdown` and waits for the next command. stdin of the command stays NUL. Tests of the text of the agent, and a run in the DOS or the emulator test where the crate has one; plants.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Done

2026-11-14, commit fad33d8. The agent runs `cmd /c %WQ%\WQCMD.CMD < NUL >
... 2> ...` and keeps the exit code in `WQRC`; it writes `WQREADY.TXT`
(`agent::READY`, `agent::ready(&fat16)`) when it finds the mailbox. With
`WQKEEP.TXT` on the mailbox (`agent::KEEP`, `Request::mode =
Mode::KeepAlive`) it runs each next token and does not shut down; a last
command with no `WQKEEP.TXT` shuts the guest down. `Mode::Once` is the
default. `run` refuses `KeepAlive` with `Usage`. Calls C393 and C394.

`cargo test -p pod-guest --all-features`: 95 unit tests passed at the
commit (6 new; the tests of the agent move to `src/agent/tests.rs` with
their names, and a walk of `AGENT_CMD` line by line proves the order,
the keep-alive loop over three tokens, the reentry guard and the 600
tries). Plants: `guest-agent-call-ends-the-agent` (the old `call`; the new
test fails on it), `guest-agent-keep-alive-shuts-down`, each caught by
hand.

# T-593: `pod-guest`: the options of a plan: a NIC with `hostfwd`, virtio devices, CD-ROM and USB media, VNC, a serial channel, the Hyper-V flags (PodUtils/podvm#350, item 4)

**Source:** PodUtils/podvm#350 (COORD-103 of podvm; the Windows guest of podvm).
**Category:** feature
**Milestone:** M7
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A plan of `pod-guest` gives a mailbox run with `-nic none`. A full Windows guest needs a NIC (`user` with `hostfwd`), virtio devices, CD-ROM and USB media, a VNC socket, a serial channel and the Hyper-V flags (PodUtils/podvm@T-1865).

## Premise

- Read: PodUtils/podvm#350; `crates/pod-guest/src/plan.rs` (the argv of QEMU).

## Approach

Typed options of the plan, each one to its QEMU arguments, with `-nic none` the default of the mailbox run. Each option is checked (a `hostfwd` port, a path of a socket). Tests of the argv for each option and for the default; plants.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Done

2026-11-14, commit 91f5fcd. `Plan::options: Options` (`plan::options`):
`nic` (`Nic::None` by default; `Nic::User(UserNet { model, forwards,
restrict })` with `hostfwd`), `virtio`, `media` (CD-ROM on AHCI, USB on
`qemu-xhci`, `boot`), `vnc`, `usb_tablet`, `serial_socket`, `channels`
(virtio-serial, `QGA_CHANNEL`), `hyperv` (`HYPERV_FLAGS` under KVM).
`Options::default()` gives the old line, argument for argument;
`Options::check()` refuses each bad value with `Usage`, and `spawn_uefi`
calls it. A comma in a path of an option list is doubled, also in the
drives of the plan (a finding). Calls C399 to C401.

`cargo test -p pod-guest --all-features`: 115 unit tests passed at the
commit (11 new: the default line, each option and each refusal, the check
at the start of the emulator). Plants: `guest-plan-default-has-network`,
`guest-plan-forward-port-unchecked`, each caught by hand.

# T-594: `pod-qga`: a new crate, a client of the QEMU Guest Agent over a Unix socket (PodUtils/podvm#350, item 5)

**Source:** PodUtils/podvm#350 (COORD-103 of podvm; the Windows guest of podvm).
**Category:** feature
**Milestone:** M7
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm needs `exec`, `cp` and a graceful `stop` for a full Windows guest. The QEMU Guest Agent gives them over a Unix socket (PodUtils/podvm@T-1868).

## Premise

- Read: PodUtils/podvm#350; the QEMU Guest Agent protocol (`guest-sync-delimited`, `guest-ping`, `guest-exec`, `guest-exec-status`, `guest-file-open`, `guest-file-read`, `guest-file-write`, `guest-file-close`, `guest-shutdown`); `crates/pod-guest/src/qmp.rs` (the client of QMP in the workspace).

## Approach

A new crate `pod-qga` with a typed client of these calls, the sync on connect, a bound on each call, and typed errors. Tests against a stand-in of the agent on a Unix socket; a fuzz target of the answers.

## Prove

```sh
cargo test -p pod-qga --all-features
```

## Done

2026-11-14, commit 3fb02ba. The new crate `crates/pod-qga`, new code from
the schema `qga/qapi-schema.json` of QEMU (calls C414 to C421):

- `Client::connect(Settings)` and `Client::sync` (the byte 0xFF, then
  `guest-sync-delimited` with a new id; old answers are dropped),
  `ping`, `exec`, `exec_status`, `wait_exec`, `file_open`, `file_read`,
  `file_write`, `file_close`, `read_file`, `write_file`, `shutdown`; a
  bound on each call and a size limit on each answer; `Error` with its
  call, `ErrorKind` and its class. `wire` (the requests, the answers and
  the typed returns) builds on each target; the client is on Unix only.
  No tokio; `Cargo.lock` takes no new crate.
- `cargo test -p pod-qga --all-features`: 9 unit tests, `tests/agent.rs`
  9 tests and `tests/faults.rs` 8 tests against a stand-in agent on a
  Unix socket, each passed; 30 runs in a loop passed. The fuzz target
  `qga_answer` with 8 seeds; `cargo test --manifest-path fuzz/Cargo.toml
  --lib`: 13 passed. The static probe calls the crate.
- Plants, each caught by hand with its EXPECT text:
  `qga-no-sync-after-a-timeout`, `qga-sync-takes-an-old-answer`,
  `qga-handle-left-open`, `qga-shutdown-with-no-answer-fails`;
  `plant-each.sh --apply`: 0 stale.
- clippy, rustfmt and `cargo doc` with `-D warnings` are clean;
  `check-windows.sh` and `check-macos.sh`: 0 faults; `check-size.py`,
  `check-probe.py --no-tree`, `check-publish-order.py`,
  `check-design-paths.py` agree.
- Next: the owner reserves `pod-qga` on crates.io (Owner actions); podvm
  takes the crate at the next tag.

# T-595: `pod-guest`: the provision waits for a ready guest in place of a fixed sleep (PodUtils/podvm#350, item 6)

**Source:** PodUtils/podvm#350 (COORD-103 of podvm; the Windows guest of podvm).
**Category:** feature
**Milestone:** M7
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`setup` of the provision of `pod-guest` sleeps a fixed time. podvm asks for a readiness poll: a mailbox marker, serial text, or a change of the screen (PodUtils/podvm@T-1873). Later, an NTFS and hive writer for an offline setup, after podvm measures whether `AutoRun` fires on the x64 image.

## Premise

- Read: PodUtils/podvm#350; `crates/pod-guest/src/provision.rs`; T-592 (the `WQREADY` marker).

## Approach

A readiness of the provision: the `WQREADY` marker of T-592, a text on the serial channel of T-593, or a change of the screen through QMP `screendump`; a deadline with a typed error. The NTFS and hive writer waits for podvm's measure. Tests against stand-ins; plants.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Done

2026-11-14, commits 3ef196a and b938308 (a stale socket in the stand-in of a
test). `pod_guest::ready::wait(&plan, &mut child,
&Ready { signs, deadline, every })` with `Sign::{Marker, Serial(text),
Screen { settle }}` gives the index of the first sign that holds;
`Unready::{Deadline, Exited}` (`Timeout`, `Unavailable`) is the cause of
each other end. `provision(.., out, &ready, wait)` types only into a
ready guest (`Ready::screen(deadline)`) and stops the emulator after a
deadline. `qmp::Monitor::screendump` and `qmp::json_text` are new. The
NTFS and hive writer waits for the measure of podvm, as the Approach
says. Calls C451 to C454.

`cargo test -p pod-guest --all-features`: 130 unit tests passed at the
commit (7 new against stand-ins: a mailbox file, a log that grows, a QMP
server with a script of frames, `sleep` and `sh -c 'exit 3'` as the
emulator, a provision whose emulator exits at once); 20 runs of the tests
of `ready` in a loop. Plants: `guest-ready-a-still-screen-is-ready`,
`guest-ready-serial-drops-the-carry`, each caught by hand.

# T-596: `pod-guest`: a warm start from a saved state, with a fingerprint and a fallback to a cold boot (PodUtils/podvm#350, item 7)

**Source:** PodUtils/podvm#350 (COORD-103 of podvm; the Windows guest of podvm).
**Category:** feature
**Milestone:** M7
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A Windows guest takes long to boot. podvm asks to freeze a booted guest with `migrate` to a file and to restore it with `-incoming`, with a fingerprint of QEMU and the base, and a cold boot when the fingerprint differs (PodUtils/podvm@T-1874). ValidationOS first; it needs the keep-alive mode of T-592.

## Premise

- Read: PodUtils/podvm#350; `crates/pod-guest/src/qmp.rs`, `plan.rs`; T-592.

## Approach

Save: QMP `migrate` to `exec:` or a file after the guest is ready in keep-alive mode; the fingerprint is the QEMU version, the machine options of the plan and the digest of the base. Restore: `-incoming` with the same options; a different fingerprint or a failed restore boots cold. Tests of the fingerprint and of the argv; a live test where QEMU is present.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Correction

2026-11-20: the plan line saves from QEMU 11.1.0, not from each QEMU 11.
`hw/nvme/ctrl.c` at `v11.0.0` marks the NVMe device `unmigratable`, as
at `v8.2.2`; QEMU commit `9d378cab537d` adds its migration, and `v11.1.0`
is the first tag that holds it. `guest.yml` run 44740879451 measured the
refusal of QEMU 11.0.0 ("non-migratable device: 0000:00:02.0/nvme").
T-1035 and call C866.

## Done

2026-11-14, commit 5d69e25. `pod_guest::warm`: `save(&plan,
&fingerprint, dir, wait)` sends QMP `stop`, `migrate` to
`file:DIR/state.bin`, copies the overlay, the mailbox and the variable
store, writes `fingerprint.txt` last (`DIR.part`, then the name `DIR`),
and sends `cont`; it refuses a guest that is not an idle agent in
keep-alive mode (`idle`) and a device that the emulator cannot migrate
(`Unavailable`). `restore(&s, qemu_img, &plan, &request, &warm)` makes a
thin overlay over the saved one, puts the next command on the saved
mailbox, and starts the emulator with `-incoming` (`incoming_argv`).
`start(..)` gives `(Child, Start::{Warm, Cold(Cold)})`: no state, another
fingerprint or a failed load (`Cold::{Missing, Stale, Failed}`) boots
cold with `stage`. `fingerprint(&plan, base_digest, agent)` holds the
QEMU version, the CPU of the host under KVM, the firmware, the base, the
agent and `machine_line(&plan)`. `stage_idle` stages a guest to save.
`qmp::Monitor::ask` and `qmp::json_member` are new. QEMU 8.2.2 refuses
the NVMe disks of the plan line, so the warm start of the plan needs QEMU
11 (PodUtils/podvm@T-1874). The command reaches the restored agent through the
mounted mailbox: T-602. Calls C500 to C507.

`cargo test -p pod-guest --all-features`: 147 unit tests passed at the
commit (17 new: the fingerprint, the restore line, the idle agent, the
save and the load against a QMP stand-in, the fallback of `start` for no
state, a stale state and a failed load, a warm start with a stand-in
emulator, and two live tests with QEMU 8.2.2 of the host and a firmware of
`hlt`); 20 runs of the tests of `warm` in a loop. Plants:
`guest-warm-stale-state-restores`, `guest-warm-save-keeps-a-command`,
each caught by hand.

# T-597: `pod-extract`: the umask of the process changes the modes of the tree, and the sidecar does not record it

**Source:** T-581 (a finding of its work).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod-extract` does not set the umask of the process and does not set a mode again to undo it. A file whose image mode equals its open mode and has no bit of `0o7000` gets no `fchmod`, so with a umask of 027 a file of mode 0755 lands as 0750. A directory has the same fault: `mkdirat(mode | 0o700)` applies the umask, and the pass of the permissions between layers only adds owner bits. The tree differs from the image, and the sidecar does not record it.

## Premise

- Read: the report of T-581 and calls C370, C371; `crates/pod-extract/src/apply.rs` (the open of a file, the `fchmod` after the write), the creation of a directory and the pass of the permissions.

## Approach

Set the mode of each file through its descriptor after the write in each case, and set each directory to its image mode with `fchmodat` in the pass of the permissions (or call `umask(0)` around the extraction, if the crate owns the process; record the choice as a call). A mode that the kernel does not keep goes into the sidecar, as T-581 does. A test extracts under umask 027 in a child process (the umask belongs to the whole process) and checks that 0755 and 0644 stay; a plant that the test catches.

## Prove

```sh
cargo test -p pod-extract --all-features
```

## Done

2026-11-14, commit 5b41ffb. Each file gets `fchmod` after the last write,
also when its mode is the mode of the open, and its mode is read back
(C374). The permission pass sets each directory that the layer wrote to
`mode | 0o700`, so a later layer that names a directory again sets its
mode too (C375). The crate does not call `umask(0)`. The pass changes a
directory through a descriptor opened with `O_DIRECTORY` and
`O_NOFOLLOW`: `fchmodat` of the name followed a symlink that a later
entry of the layer put there, and changed the mode of a file of the host
(C413). `cargo test -p pod-extract --all-features`: 62 unit tests passed,
with `drive::umask::the_modes_of_the_image_stay_under_a_umask_of_027`
(the test binary again under a umask of 027: 0755, 0644, 0775 and 0664
of files and directories stay, and the sidecar claims no other mode),
`a_later_layer_sets_the_mode_of_a_directory_again` and
`the_permission_pass_does_not_follow_a_symlink_at_the_name_of_a_directory`.
Each fails on the code before the fix. Plants
`extract-t597-file-mode-set-only-when-it-differs`,
`extract-t597-pass-only-widens` and `extract-t597-pass-follows-a-symlink`,
each caught by hand with its EXPECT text; the patch of
`extract-t581-set-id-bits-not-set-again` follows the new code and is
caught again. `plant-each.sh --apply`: 0 stale. `check-size.py`,
`check-windows.sh` and `check-macos.sh`: 0 faults.

# T-598: `pod-extract`: each directory has the mode of the image after the last layer, and a directory entry replaces a non-directory of an earlier layer (PodUtils/podvm#354)

**Source:** PodUtils/podvm#354 (COORD-107 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm's invariant: after the extraction, a directory in the tree is the directory that the image names, with the mode that the image names, and no write lands outside the tree. T-597 sets the mode of each file again, sets each directory that a layer wrote to `mode | 0o700`, sets a directory again when a later layer names it, and changes modes through an `O_NOFOLLOW` descriptor. Two parts remain:

1. The pass keeps the owner bits (`| 0o700`) so that the next layer can write; nothing runs after the last layer, so a directory of mode `0555` in the image stays `0755` in the tree, while the sidecar records `0555`.
2. A directory entry over a symlink (or another non-directory) that an earlier layer left at its name is not applied: `mkdirat` gives `EEXIST`, `make_dir` takes it as done, and the tree keeps the symlink while the sidecar records a directory.

podvm also measured that a second extraction over a tree whose directories are closed (`0555`) fails with `EACCES`, so a directory that exists must open for the write.

## Premise

- Read: PodUtils/podvm#354 (its patch and its measures, "The invariant" and items 2 to 4); the Done section of T-597 and calls C374, C375, C413; `crates/pod-extract/src/apply.rs` (`make_dir`, the pass of the permissions, `extract_layers`).

## Approach

After the last layer, set each directory that the extraction wrote to the mode of the image (the last layer that names it wins), through an `O_NOFOLLOW` descriptor, deepest first. A directory entry over a name that is not a directory removes that name first, as the crate replaces a file. On `EEXIST` of a directory, open it for the write (owner bits) until the last pass. Tests: a `0555` directory stays `0555` after the extraction; a directory entry over a symlink of an earlier layer gives a directory and no change outside the tree; a second extraction over a closed tree passes. A plant for each.

## Prove

```sh
cargo test -p pod-extract --all-features
```

## Done

2026-11-14, commit 195e11d. After the last layer, each directory entry of
the extraction gets the mode of the image, the deepest first, through a
descriptor opened with `O_DIRECTORY` and `O_NOFOLLOW`
(`modes::DirModes`; the last layer that names a directory wins; a
whiteout forgets the directories that it removed); `Extracted::dir_modes`
gives the count (C423). A directory entry over a symlink or a file of an
earlier layer removes that name and makes the directory; a directory
that exists gets the owner bits through the same descriptor, so an
extraction over a closed tree passes (C424). The removal of a name adds
the owner bits to each directory that it empties, and a whiteout to the
directory of its name, so `Place::remove`, `remove_tree` and a whiteout
work on a closed tree (C425). `cargo test -p pod-extract --all-features`:
69 unit tests passed, with `drive::dirmodes` (0555 and 1777 stay, a later
layer closes a directory again, through `extract`; a directory entry
over a symlink of an earlier layer gives a directory and no change
outside the tree; a whiteout forgets the mode; a second extraction over
a closed tree, a whiteout in a closed directory and the removal of the
closed tree pass as uid 1000, the worker run by hand with `setpriv`
too) and `modes::tests`. Six plants (`extract-t598-*`), each caught by
hand with its EXPECT text. `pod-rootfs` (the only caller in the
workspace): 82 unit tests and 3 integration tests passed. Its completion
of a tree whose `/etc` is 0555, measured as uid 1000, gives three
`Failed` rows (`resolv.conf`, `hosts`, `mtab`: `EACCES`); with `/etc`
0755 it gives none. Before this entry such an `/etc` was 0755 in the
tree.

# T-599: `pod-extract`: the `./` member of an archive is not counted as an entry that the crate could not make (PodUtils/podvm#352)

**Source:** PodUtils/podvm#352 (COORD-106 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`LayerStats::skipped` holds the entries of a type that the crate does not make. The `./` member of an archive names the destination, which exists, and its branch in `crates/pod-extract/src/apply.rs` is an entry, not a refusal; but it adds to `skipped` with the name `ArchiveRoot`. podvm then prints "1 entries were not materialised (ArchiveRoot)" for an image that lost nothing.

## Premise

- Read: PodUtils/podvm#352; `crates/pod-extract/src/apply.rs` (the branch of the root, `LayerStats`).

## Approach

The root member adds nothing to `skipped` and names nothing there; a fifo and a socket still count. Whether `entries` counts the members read or the entries written stays as it is (record the rule as a call). A test with a layer that holds `./` and a file, and with a layer that holds a fifo; a plant.

## Prove

```sh
cargo test -p pod-extract --all-features
```

## Done

2026-11-14, commit 1834657. The root member of an archive adds nothing
to `LayerStats::skipped` and names nothing in `skipped_kinds`; a fifo, a
socket and a device node still count; `entries` stays the count of the
members read (C426). `cargo test -p pod-extract --all-features`: 70 unit
tests passed, with `drive::the_root_member_is_not_a_skipped_entry` (`./`
and a file: 2 entries, 0 skipped; `./` and a fifo: 1 skipped, named
`Fifo`). Plant `extract-t599-root-member-skipped`, caught by hand with
its EXPECT text; the patch of `extract-empty-root-refused` follows the
new code and is caught again. `plant-each.sh --apply`: 0 stale.
`check-size.py`, `check-windows.sh` and `check-macos.sh`: 0 faults.

# T-601: `pod-udf`: a test against images that a real mastering tool made

**Source:** T-591 (a finding of its work).
**Category:** chore
**Milestone:** M7
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Each test image of `pod-udf` comes from a writer in its own tests, which follows the same reading of the specification as the reader. A misreading in both, or a quirk of a real mastering tool (oscdimg, mkisofs, xorriso, mkudffs), passes each test.

## Premise

- Read: the report of T-591 and calls C404 to C408; `crates/pod-udf/src/tests/writer.rs`.

## Approach

Keep a small image made by a real tool under `tests/data`, with its command beside it, or build one in CI with `xorriso -as mkisofs -udf` (UDF 1.02) and `mkudffs --udfrev=0x0250` (a metadata partition). Run `find` on a known path and compare the bytes. A live test against a Windows ISO by Range requests comes later.

## Prove

```sh
cargo test -p pod-udf --all-features
```

## Done

2026-11-14, commit 1efa073. `tests/tools.rs` reads three images of real
tools, kept with gzip (1.6 to 4.5 KB) under `crates/pod-udf/tests/data`
with the command of each: a UDF 1.02 bridge of genisoimage 1.1.11
(`-udf`; each file of a tree like a Windows ISO, its bytes at the offset
of each part, an empty file, a missing path, a directory as a file), an
empty UDF 2.01 volume of mkudffs 2.3, and a BD-R UDF 2.50 volume of
mkudffs 2.3 whose virtual partition map is refused by name (C512). The
tools came from `apt-get install`. xorriso writes no UDF; no tool here
writes a metadata partition (mkudffs 2.3 writes UDF 2.50 only with a
virtual partition, and the kernel has no UDF to fill a volume): the live
test against a Windows ISO stays the proof of that form. genisoimage
writes an empty file with no allocation descriptor, which the writer of
the tests does not.

`cargo test -p pod-udf --all-features`: 17 unit tests and 3 tests of
`tests/tools.rs` passed. Plants, each caught by hand:
`udf-t601-empty-file-needs-a-descriptor` (the tests of the writer pass
it), `udf-t601-virtual-map-read-as-metadata`.

# T-602: `pod-guest`: the next command of a guest in keep-alive mode reaches the agent through a mounted FAT mailbox

**Source:** T-592 (a finding of its work).
**Category:** research
**Milestone:** M7
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

In keep-alive mode (T-592) the agent finds its next command by a poll of the FAT mailbox while Windows has that volume mounted. Windows caches the volume, so a write of a new `WQGO.TXT` by the host may never reach the agent. No real guest has proved it.

## Premise

- Read: the report of T-592 and calls C393 to C401; `crates/pod-guest/src/agent.rs`; `.github/workflows/guest.yml`.

## Approach

Prove it in `guest.yml` on a real image. If the cache hides the write, send the next commands through `pod-qga` (T-594), or swap the mailbox medium through QMP between commands, or give a new mailbox at a warm restore (T-596). Record the result as a call.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Done

2026-11-14, commit f196202 (partial). The sources prove that the cache
hides the write: FastFAT reads the directory of a mounted volume from its
cache and goes to the disk only on `DO_VERIFY_VOLUME`, which no driver
sets for a fixed disk (call C543). The mechanism is the swap of the
mailbox medium through QMP (call C542): `swap::Swap` (`new`, `poll`,
`next`, `current`, `token`), `swap::settled` (the code of the token and
no `WQGO.TXT`), `change_request`, `other_file`;
`Options::mailbox: MailboxBus::{Nvme, Usb}` and `MAILBOX_DRIVE`;
`Fat16::{volume_id, set_volume_id}` and `VOLUME_ID`. The agent writes
`WQREADY.TXT` in each poll and looks for a lost mailbox again (call
C544). It needs no new component in the guest image.

`cargo test -p pod-guest --all-features`: 157 unit tests passed (9 new);
`a_real_emulator_changes_the_medium_of_a_usb_mailbox` swaps two times
with the QEMU 8.2.2 of the host; 20 runs of the new tests passed. Plants
`guest-swap-same-volume-id`, `guest-swap-before-settled`,
`guest-swap-writes-the-medium-in-the-guest`,
`guest-agent-idle-ends-without-the-medium`, each caught by hand;
`plant-each.sh --apply`: 0 stale. The answer ISO of the live test and its
install line ran with the QEMU 8.2.2 and xorriso 1.5.6 of the host (TCG,
a firmware of `hlt`): both CD-ROMs, `send-key` and `screendump`.

The proof on a real guest: `guest-windows.yml` (by hand) installs
Windows Server 2019 Server Core under KVM and runs
`tests/windows_keep_live.rs`: a first command, two next commands by a
swap, and the controls on a mounted USB and NVMe mailbox.

The first run (GitHub run 43634720450, 2026-11-14) failed before the
commands: Setup copied the files, and after its first reboot the firmware
ran the UEFI shell until the limit of 4800 s. The cause was T-629 (OVMF
deleted the boot entry of the root disk, which had no `bootindex`). The
next run follows the merge of T-629.

The second run (GitHub run 43647025370, job 132606998403, 2026-11-14, at
ae04e9e) installed Windows in 190 s, booted it with a USB mailbox, and
passed the first command (code 3, stdout `pod-guest-one`). The first
swap failed: Windows locks the medium that it has mounted, and QEMU
refuses `blockdev-change-medium` with no `force` ("Device 'mbox' is
locked and force was not specified"). The cause was T-630. The next run
follows the merge of T-630.

The third run (GitHub run 43650756623, job 132618465267, 2026-11-14, at
61d6f8a) passed in 12.5 min. Windows installed in 160 s; the first
command gave code 3 and `pod-guest-one`; the guest locked each medium
(`query-block`: locked); `Swap::next` with `force` gave two next commands
(`pod-guest-two`, `pod-guest-three`, code 0), each read from the new
medium within 2 s. The `RESULT:` lines: "the swap gave two next commands
to the agent, and both outcomes are right"; "a write into the mounted USB
mailbox reached the agent: no"; "a write into the mounted NVMe mailbox
reached the agent: no" (each control waited 150 s). The controls prove
call C543 on a real guest: the cache of FastFAT hides a write of the host
on a mounted medium of each bus.

# T-603: `pod-guest`: the host removes a file of the FAT mailbox, and a poll of the outcome reads an old token as no result yet

**Source:** T-592 (a finding of its work).
**Category:** defect
**Milestone:** M7
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Fat16` has no way to remove a file, so the host cannot drop a stale `WQCODE.TXT` or the file `WQKEEP.TXT`. `outcome()` takes a code with an older token as a `Protocol` error, not as no result yet, so a poller of a guest in keep-alive mode gets an error for the command before.

## Premise

- Read: the report of T-592; `crates/pod-guest/src/fat16.rs` and `agent.rs` (`outcome`).

## Approach

Add `Fat16::remove(name)` and a poll form of `outcome` that gives `None` for an older token. Tests and a plant.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Done

2026-11-14, commit 5c942a2 (its plant again after T-610 in b938308).
`Fat16::remove(name) -> Result<bool>` (the
entry, its clusters and the long-name entries before it; `Ok(false)` for
no such file), `poll_outcome(&fat16, token) -> Option<Outcome>` (`None`
for no code, a code of another token, a code that does not parse yet),
and `next_command(&mut fat16, &request)` (the result before goes, then
the command, the mode file and the token). `outcome` after the power-off
still refuses another token. Call C402.

`cargo test -p pod-guest --all-features`: 119 unit tests passed at the
commit (4 new: the removal frees the clusters for a file of most of the
volume, the long-name entries go, the poll, the next command). Plants:
`guest-fat16-remove-leaks-clusters`, `guest-poll-takes-an-old-token`,
each caught by hand.

# T-604: `pod-rootfs`: the completion of a tree whose `/etc` is closed (`0555`) fails as a user that is not root, after T-598

**Source:** T-598 (a finding of its work).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

T-598 gives each directory the exact mode of the image after the last layer. `pod_rootfs::complete` as uid 1000 on a tree with `/etc` at `0555` then gives three `Failed` rows (`resolv.conf`, `hosts`, `mtab`: `EACCES`); before T-598 such an `/etc` was `0755` in the tree. The row of `identity` says "it is writable, so the useradd of the payload works", which is false for a closed directory. A payload that runs without `CAP_DAC_OVERRIDE` meets the same closed modes (a Fedora `/root` of `0550`). This must be fixed before a tag carries T-598.

## Premise

- Read: the report of T-598 and calls C423 to C426; `crates/pod-rootfs/src/write/` (the steps of the completion and `write::Root`), the row of `identity`.

## Approach

`pod-rootfs` opens a closed directory for its own write through a descriptor (owner bits) and sets the mode of the image back after the step, in each case and on two layers (T-567: the copy-up of the directory in the upper layer). The row of `identity` checks the mode of the directory too. Record the rule as a call. Tests as uid 1000 with `/etc` at `0555` (the worker of T-581 shows how); a plant.

## Prove

```sh
cargo test -p pod-rootfs --all-features
```

## Done

2026-11-14, commit 8d99721. Each write of the completion adds the owner
bits to its directory through the descriptor where one is off, and sets
the mode of the image back after the write
(`pod_extract::safety::OwnerBits`); on two layers the same for the
directory of the upper layer, a copy-up of a closed directory of the
lower layer with its mode, and for the copy-up of a directory into a
closed one. The walk of `Resolve::InRoot` with `make_dirs` opens a
closed parent for the one `mkdirat`. The `identity` row is degraded where
`/etc` has no owner write or search, and names its mode (C427).
`Root::dir_mode` is new. `cargo test -p pod-rootfs --all-features`: 84
unit tests and 3 integration tests passed, with
`closed::a_closed_etc_is_completed_and_keeps_its_mode` (a musl root with
`etc` and `etc/apt` at 0555, as uid 1000: no `Failed` row, `resolv.conf`,
`hosts`, `mtab` and the new `etc/apt/apt.conf.d` are written, 0555 comes
back, and the `identity` row names the closed `etc`; on one root and on
two layers, the lower layer unchanged). `cargo test -p pod-extract
--all-features`: 70 unit tests passed. Plants
`rootfs-t604-closed-dir-not-opened`, `rootfs-t604-mode-not-set-back`,
`rootfs-t604-upper-dir-not-opened`, `rootfs-t604-make-in-closed-dir` and
`rootfs-t604-identity-ignores-the-directory`, each caught by hand with
its EXPECT text.

# T-605: `pod-extract`: the sidecar does not record the mode that the kernel kept on a directory

**Source:** T-598 (a finding of its work).
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The kernel drops `S_ISGID` from a directory whose group is not a group of the process, with no error. The pass after the last layer (T-598) does not read the mode back, so the sidecar can record a mode that is not on disk. This is the side of the directories of T-581.

## Premise

- Read: the report of T-598; `crates/pod-extract/src/modes.rs` (`DirModes::set`) and the sidecar.

## Approach

Read back each mode in `DirModes::set` and record `applied.mode` in the row of the directory in the sidecar (write the row there, or update it). A test and a plant.

## Prove

```sh
cargo test -p pod-extract --all-features
```

## Done

2026-11-14, commit 06c2327. `DirModes::set` reads the mode of each
directory back; a mode that the kernel did not keep is one more row of
the directory in the sidecar with `applied.mode` (`Sidecar::push_dir`,
`Sidecar::kept_dir`); the last row of a path holds (C429). `cargo test -p
pod-extract --all-features`: 73 unit tests passed, with the worker of
`drive::setid` (as uid 1000, a directory of 2755 in a directory of group
0 keeps 0755, and its last row records `applied.mode` 0755; one of 0755
gets no second row) and
`sidecar::tests::a_kept_directory_mode_is_one_more_row_of_the_directory`.
Plant `extract-t605-kept-dir-mode-not-recorded`, caught by hand with its
EXPECT text; the patch of `extract-t598-no-pass-after-the-last-layer`
follows the new signature and is caught again.

# T-606: `pod-extract`: a second extraction over a closed tree fails on a directory with no owner read or under a closed parent that the layer does not name

**Source:** T-598 (a finding of its work).
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

After T-598 a tree keeps the closed modes of the image. A directory whose mode has no owner read (for example `0311`) makes the next extraction fail at the open of its descriptor, and a closed parent that a new layer does not name as an entry refuses the write of its children.

## Premise

- Read: the report of T-598 and call C424; `crates/pod-extract/src/apply.rs`.

## Approach

Before an extraction into a tree that is not empty, walk the tree once and add the owner bits to each directory through descriptors (`O_NOFOLLOW`); the pass after the last layer sets the modes back. A test of each case, and a plant.

## Prove

```sh
cargo test -p pod-extract --all-features
```

## Done

2026-11-14, commit ff1fd6f. Before the first layer the extraction adds
the owner bits to each directory of the tree at the destination
(`modes::open_tree`, `Extracted::dirs_opened`), each opened with
`O_NOFOLLOW`; a directory with no owner read gets its mode through the
`/proc/self/fd` link of an `O_PATH` descriptor. The removal opens a
directory the same way (C428). `cargo test -p pod-extract
--all-features`: 72 unit tests passed, with
`drive::dirmodes::an_extraction_over_a_tree_that_its_owner_cannot_read_passes`
(as uid 1000: a second extraction over a directory of 0311 passes and
0311 comes back; an entry under a closed parent that the layer does not
name lands; `dirs_opened` is 2; `Place::remove` removes the tree). Plants
`extract-t606-tree-not-opened` and `extract-t606-no-open-without-read`,
each caught by hand with its EXPECT text; the patch of
`extract-t598-removal-does-not-open-a-closed-directory` follows the new
code and is caught again.

# T-609: `pod-broker`: a 502 names the status of the upstream proxy or the dial error, and a 403 of `no-rule` names the half of the rule that failed (PodUtils/podvm#359)

**Source:** PodUtils/podvm#359 (COORD-108 of podvm; PodUtils/podvm@T-1820; an external QA report of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A `CONNECT example.com:443` that `--allow example.com` permits answered `502 Bad Gateway: the far end failed` on the host of the QA report; most likely its upstream proxy refused, and nothing in the answer says so. A `GET http://example.com/` with `--allow example.com` gets `403 denied by the rule policy:no-rule`, because the default ports are `[443]`, and the text gives no clue that `--ports 80` is the fix.

## Premise

- Read: PodUtils/podvm#359; the answers of `pod-broker` (the 502 of a failed dial, the 403 of the rule policy).

## Approach

A 502 names the status line of the upstream proxy, or the dial error, and the proxy that it dialed through, with no body and no credential (for example `502 Bad Gateway: the upstream proxy answered "403 Forbidden"`). A 403 of `no-rule` names whether the host or the port failed, and the ports that the rule takes. Tests of both texts; a plant.

## Prove

```sh
cargo test -p pod-broker --all-features
```

## Done

2026-11-14, commit 7cbcfff. A refusal of the upstream proxy answers
`502 Bad Gateway: the upstream proxy http://HOST:PORT answered "403
Forbidden" to CONNECT ADDR:PORT`: the status with its RFC 9110 name, the
proxy label and the target, with no reason phrase, no body and no
credential (C469). Another 502 or 504 gives the failure and `(through the
upstream proxy LABEL)`; the words lose the user information of each URL
(`words::without_userinfo`, C470). A 403 of `policy:no-rule` names the
half that failed: `denied by the rule policy:no-rule: the rules of the
host example.com take the port 443, not 80`, or `no allow rule names the
host example.com` (`Compiled::no_rule`, `NoRule`, C471). `cargo test -p
pod-broker --all-features`: 80 tests passed, with 3 new unit tests of
`words`, `a_denied_target_names_the_half_of_the_rules_that_failed`
(`tests/policy.rs`) and `tests/words.rs` (2: a stand-in upstream on
loopback that answers 403 with its own phrase and a body, through a
proxy URL with a made-up user and password; a GET and a CONNECT that no
rule allows). Plants (group `proxy`), each caught by hand with its
EXPECT: `broker-502-names-no-upstream` and
`broker-502-shows-the-proxy-body` (`tests/words.rs`),
`broker-no-rule-names-no-half` (`tests/words.rs`),
`broker-502-keeps-the-userinfo` (`--lib`).

# T-615: `pod-extract`: `open_tree` and the removal hold one descriptor for each level of depth

**Source:** T-606 (a finding of its work).
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`open_tree` (T-606) and `remove_at` keep one open descriptor for each level of depth. A tree deeper than the limit of descriptors (about 1024) stops them early.

## Premise

- Read: the report of T-606 and call C428; `crates/pod-extract/src/modes.rs` (`open_tree`) and the removal (`remove_at`).

## Approach

Walk the tree with no ancestor held open (an explicit stack of paths reopened from the root with `O_NOFOLLOW` at each level, or `openat` from a held parent only), and refuse a tree past a depth limit with a typed error. A test with a tree deeper than a lowered `RLIMIT_NOFILE`; a plant.

## Prove

```sh
cargo test -p pod-extract --all-features
```

## Done

2026-11-14, commit e85ddea. `open_tree` and `remove_at` walk with one
directory open at a time (the new module `tree`): the walk keeps the
listing and the device and inode of each level, and goes up through `..`
only when its device and inode are those of the level above (`TempFail`
when a directory moved). A directory deeper than `MAX_DEPTH` (4096) below
the start is refused with the typed cause `TooDeep` (`Unsupported`,
`too_deep(&failure)`); an entry with more than `MAX_DEPTH` components is
refused (`Refusal::TooDeep`), so a layer cannot make a tree that the
removal refuses (C510). A finding fixed in place: the removal read a name
of a listing as lossy text, so a name that is not UTF-8 stayed and its
parent failed; it unlinks by the bytes now (`CBuf::from_bytes` of
`pod-hostprobe`).

`cargo test -p pod-extract --all-features`: 79 unit tests passed (new: a
tree of 200 levels under a soft `RLIMIT_NOFILE` of 64 in a child process,
the depth limit of both walks, a name that is not UTF-8, a directory that
moved, the depth of a path). Plants, each caught by hand:
`extract-t615-walk-holds-each-level` (the walk of the old code),
`extract-t615-no-depth-limit`, `extract-t615-path-depth-not-refused`,
`extract-t615-name-read-as-text`, `extract-t615-moved-parent-followed`.

# T-616: `pod-supervise`: the thread of the foreground hold blocks the shutdown signals

**Source:** PodUtils/podvm#362 (COORD-111 of podvm, a note on T-573; PodUtils/podvm@T-1708).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The thread that serves the socket of a foreground hold (T-573) leaves SIGINT and SIGTERM unblocked. A signal to the process can land on that thread with the default action, and the caller ends while its payload runs. podvm blocks the shutdown signals while `foreground` starts its thread, so that the thread takes the blocked mask.

## Premise

- Read: PodUtils/podvm#362; `crates/pod-supervise/src/foreground.rs` (the start of the thread); call C348.

## Approach

The hold blocks SIGINT, SIGTERM, SIGHUP and SIGQUIT in the mask of its own thread (`pthread_sigmask` at the start of the thread, or around its spawn), so that a signal to the process goes to a thread of the caller. A test: a process with a hold that gets SIGTERM from outside runs its own handler (or the main thread's default) and not an end on the thread of the hold; a plant.

## Prove

```sh
cargo test -p pod-supervise --all-features
```

## Done

2026-11-14, commit 8d23780. `foreground` blocks SIGHUP, SIGINT, SIGQUIT and
SIGTERM in the calling thread around the spawn of the thread of the hold,
then gives the caller its earlier mask: the thread takes the blocked mask
at its creation, with no open time (C485). `pod_hostprobe::sys::sigblock`,
`sigbit`, `SIGHUP` and `SIGQUIT` are new (C486). Other signals stay open
in the thread (C487).

`cargo test -p pod-supervise --all-features`: 31 unit tests,
`tests/foreground.rs` 7 steps (new:
`a_shutdown_signal_skips_the_thread_of_the_hold`: a holder process
blocks the four signals in its own thread after the start of the hold,
gets each one from outside, and keeps each one pending in `ShdPnd`; on
the old code it ends at SIGHUP), `lifecycle` 5 steps, `tree` 7 steps,
each passed; the foreground binary passed 30 runs.
`cargo test -p pod-hostprobe --all-features`: 136 unit tests passed,
with `sigblock_blocks_the_set_in_this_thread_and_sigrestore_gives_it_back`.
Plant `supervise-t616-hold-thread-takes-shutdown` (the block of an empty
set), caught by hand: "the holder ended at a shutdown signal";
`plant-each.sh --apply`: 0 stale. `cargo doc` of both crates with
`-D warnings`, `check-size.py`, `check-windows.sh` and `check-macos.sh`:
0 faults.

# T-610: `pod-guest`: `Fat16::put` writes a long name of up to 32 characters with VFAT entries and an 8.3 alias (PodUtils/podvm#360)

**Source:** PodUtils/podvm#360 (COORD-109 of podvm; PodUtils/podvm@T-1866).
**Category:** feature
**Milestone:** M7
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Windows Setup reads `autounattend.xml` from the root of a USB medium. `Fat16::put` of `pod-guest` takes 8.3 names only, so podvm cannot put the answer file on a FAT medium that the crate builds.

## Premise

- Read: PodUtils/podvm#360; `crates/pod-guest/src/fat16.rs`; the VFAT long-name format (Microsoft FAT specification, "FAT Long Directory Entries").

## Approach

`Fat16::put` takes a long name of up to 32 characters in the root: the long-name entries (the last part first with the bit `0x40`, the sequence number, the checksum of the 8.3 alias, 13 UCS-2 units in each entry) before an 8.3 alias such as `AUTOUN~1.XML` with a number that no other file has. `get` and `list` read the long name back; an 8.3 name is written as before. Tests: the checksum against a known value, a read back, two long names with one alias stem, a name of 32 characters; a plant.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Done

2026-11-14, commit 69c596b. `Fat16::put` takes a long name of up to 32
characters (`MAX_LONG_NAME`): VFAT long-name entries before an 8.3 alias
`BASIS~N.EXT` with the first free `N`; `get`, `remove` and `list` read the
long name, the alias and the 8.3 name; `fat16::checksum` is public. The
aliases and the checksums are the ones of mtools 4.0.43, and mtools
(`mdir`, `mtype`) and `fsck.fat` read an image of the crate with its long
names. A finding fixed in place: a file that did not fit kept its
clusters. Calls C464 to C467.

`cargo test -p pod-guest --all-features`: 123 unit tests passed at the
commit (4 new: the checksum against mtools, a read back, two long names
of one stem with an 8.3 name in the way, a name of 32 characters and a
chain with another checksum). Plants:
`guest-fat16-long-name-checksum-rotates-left`,
`guest-fat16-alias-collides`, each caught by hand.

# T-617: `pod-guest`: an NTFS and hive writer for an offline setup of a Windows guest

**Source:** T-595 (its Approach; PodUtils/podvm#350, item 6).
**Category:** feature
**Milestone:** M7
**Priority:** P3
**Effort:** M
**Status:** blocked

## Problem

The provision of a Windows guest types the installer into a ready guest (T-595). An offline setup writes the answer and the first commands into the image before it boots: an NTFS writer and a writer of a registry hive. podvm measures first whether `AutoRun` fires on the x64 image; without it, an offline setup gains nothing.

## Premise

- Read: PodUtils/podvm#350, item 6; the Done section of T-595 and calls C451 to C454.

## Approach

When podvm's measure says that `AutoRun` fires: a writer of NTFS that adds a file to an image, and a writer of a registry hive that sets a value, each as a module of `pod-guest` or a crate of its own (a call). Tests against images that real tools made, and plants.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Blocker

podvm measures whether `AutoRun` fires on the x64 image (PodUtils/podvm#350, item 6).

# T-618: `pod-hostprobe`: the signal calls on mips and mips64

**Source:** T-616 (a finding of its work).
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`crates/pod-hostprobe/src/sys.rs` gives `SIG_BLOCK = 0`, `SIG_SETMASK = 2` and a mask of 8 bytes for `rt_sigprocmask` and `signalfd4`, the values of most Linux architectures. mips and mips64 use `SIG_BLOCK = 1`, `SIG_SETMASK = 3` and a mask of 16 bytes, so the kernel refuses these calls there with `EINVAL`. mips is not a target of a consumer (`docs/design.md`, section 7), so nothing fails today.

## Premise

- Read: the report of T-616 and call C486; `crates/pod-hostprobe/src/sys.rs` and `src/sys/sigmask.rs`.

## Approach

Give the values for each architecture (or take them from `linux_raw_sys`), and pass a mask of the size of the kernel's mask to `sigblock_shutdown`, `sigrestore`, `signalfd_shutdown` and `sigblock`. Add a compile check for mips to `scripts/agent/`, or record mips as a target with no signal calls.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
```

## Done

2026-11-14, commit 4f94f04. The signal calls keep signals 1 to 64 in a
`u64` and give the kernel a `kernel_sigset_t` of `linux_raw_sys`, word by
word (`to_kernel`, `from_kernel`), with its size (`SIGSET_BYTES`: 16 on
mips); `sigblock`, `sigrestore`, `sigblock_shutdown`, `signalfd_shutdown`
and the new `signalfd` use it. `SIG_BLOCK`, `SIG_SETMASK`, `SIGCHLD`
(18 on mips, 20 on sparc), `SIGINT`, `SIGTERM`, `SIGHUP`, `SIGQUIT` and
`SFD_CLOEXEC` come from `linux_raw_sys` (C511). A 32-bit big-endian
target also gets signal 1 in the first word now.

No compile check of mips goes into `scripts/agent/`: `pod-hostprobe`
refuses mips with `compile_error!` (no syscall trap, no ELF machine, no
`AUDIT_ARCH`), so mips is a target with no system calls. The module
`sys/sigmask.rs` alone passed `cargo clippy -Zbuild-std=core -- -D
warnings` (with `RUSTC_BOOTSTRAP=1` and `rust-src`) for
`mips64-unknown-linux-gnuabi64` and `mips-unknown-linux-gnu`, with a const
assertion of 1, 3 and 16 bytes; a wrong assertion failed there.
`pod-hostprobe` passed clippy `-D warnings` for `i686-unknown-linux-musl`,
`powerpc64-unknown-linux-gnu` and `s390x-unknown-linux-gnu`. Findings
fixed in place: the traps of powerpc64 and s390x had no Safety section
(clippy failed there), the doc comment on the `compile_error!` of mips
warned, and the test of `sigblock` read a mask of 128 signals as one
`u64`.

`cargo test -p pod-hostprobe --all-features`: 137 unit tests passed (new:
`the_kernel_mask_has_the_kernels_size_and_keeps_signals_1_to_64`); the
tests of `pod-supervise` and `pod-enter` passed. Plants, each caught by
hand: `hostprobe-t618-mask-not-the-kernels-size`,
`hostprobe-t618-mask-words-out-of-order`.

# T-619: `pod-hostprobe`: the open flags and the errno numbers of mips and sparc

**Source:** T-618 (a finding of its work).
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`crates/pod-hostprobe/src/sys.rs` fixes `O_CREAT`, `O_EXCL`, `O_NOCTTY`, `O_TRUNC` and the errno numbers above 34 (`ENAMETOOLONG` 36, `ENOSYS` 38, `ELOOP` 40) at the values of most architectures. mips uses other values (`ENOSYS` 89, `ELOOP` 90), and sparc other open flags. The crate refuses mips at compile time, so nothing fails today; the values are wrong the day that refusal goes.

## Premise

- Read: the report of T-618 and call C511; `crates/pod-hostprobe/src/sys.rs`.

## Approach

Take the open flags and the errno numbers from `linux_raw_sys::general` and `linux_raw_sys::errno`, as T-618 does for the signal values, and add a constant assertion for mips as T-618's Done section shows.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
```

## Done

2026-11-14, commit 8634ee5. The errno numbers, `Errno::name` and the open
flags (`O_RDONLY` to `O_NONBLOCK`) come from `linux_raw_sys::errno` and
`linux_raw_sys::general` in the new module `sys/numbers.rs`; the `cfg`
tables of `O_DIRECTORY`, `O_NOFOLLOW` and `O_NONBLOCK` go. Found and fixed
in place: `Errno::name` had no `ECHILD`. A `const` assertion checks the
values of mips and sparc. The module alone passed `cargo clippy
-Zbuild-std -- -D warnings` (with `RUSTC_BOOTSTRAP=1` and `rust-src`) for
`mips64-unknown-linux-gnuabi64`, `mips-unknown-linux-gnu`,
`sparc64-unknown-linux-gnu` and `x86_64-unknown-linux-gnu`; a wrong
assertion failed for mips64 and sparc64. Call C521.

`cargo test -p pod-hostprobe --all-features`: 138 unit tests passed (new:
`the_creation_flags_and_the_errno_numbers_are_the_kernels`; the test of
the open flags now compares with `ENOTDIR` and `ELOOP`); the crates that
use `pod-hostprobe` passed `cargo check --all-targets`. Plants, each
caught by hand: `hostprobe-t619-o-excl-of-another-target`,
`hostprobe-t619-errno-of-another-target`.

# T-620: `pod-udf`: a live test against a Windows ISO by Range requests

**Source:** T-601 (a finding of its work).
**Category:** chore
**Milestone:** M7
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

No tool here makes a UDF 2.50 volume with a metadata partition, so `pod-udf` has no proof against one of a real mastering tool. A Windows ISO has one.

## Premise

- Read: the report of T-601 and call C512; `crates/pod-udf`; the service `microsoft-windows-eval` of `pod-services` (T-611); `.github/workflows/live.yml`.

## Approach

An ignored test, run in `live.yml`, that runs `Udf::find("/sources/boot.wim")` on the Windows evaluation ISO of `microsoft-windows-eval` through HTTP Range requests, and checks the size and a digest of the first and the last block.

## Prove

```sh
cargo test -p pod-udf --all-features -- --ignored
```

## Done

2026-11-14, commit `f437f85`. `tests/windows_live.rs` (ignored): a
`ReadAt` of the test sends one HTTP Range request for each read, with the
blocking client of `pod-proxy`; the URL and the size come from the service
`microsoft-windows-eval`. `Udf::find("/sources/boot.wim")` gives one part
of 547,572,640 bytes at bytes 20,668,416 of the ISO; the test checks the
size, the WIM magic, and the SHA-256 of the first and the last block
(checked against two Range reads of curl). 15 requests and 38 KB of the
5 GB image; the test passed here in 1.1 s. The step "pod-udf, boot.wim of
the Windows evaluation ISO by Range requests" of `live.yml`, the row L42
of `docs/live-calls.md`, call C541. The ISO is UDF 1.02 (revision 0x0102)
with no metadata partition: the test proves the reader on a Windows ISO of
a real mastering tool, not the metadata partition. The plant is by hand
(`plants.yml` reaches no host of another party): a shift of each data
extent by one block fails the test.

# T-622: `pod-guest`: the provision stops the emulator on each error after the spawn (PodUtils/podvm#370)

**Source:** PodUtils/podvm#370 (COORD-115 of podvm; PodUtils/podvm@T-1893).
**Category:** defect
**Milestone:** M7
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`provision` (`crates/pod-guest/src/provision.rs`) stops the emulator when `ready::wait` fails, but not when `type_into_console` fails: the `?` returns the error and drops the child with QEMU still running. podvm measured it: a second QMP client on the socket made the typing fail (`qmp read: Resource temporarily unavailable`), and `qemu-system-x86_64` still ran after podvm ended. A QMP error of any cause leaves the same emulator. podvm's rule is that no emulator stays after a run.

## Premise

- Read: PodUtils/podvm#370; `crates/pod-guest/src/provision.rs`, `emulator.rs` (`stop_emulator`), `ready.rs` and its tests (the QMP stand-in).

## Approach

A guard that owns the child after the spawn and stops the emulator on drop (`stop_emulator`), so that each error path stops it; the success path takes the child out of the guard. Check the other functions of the crate that spawn an emulator (`run`, the warm start of T-596) for the same fault. A test: a QMP stand-in that fails the `send-key`, and no emulator process is left; a plant.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Done

2026-11-14, commit 3a4e26c. `emulator::Running` holds a spawned emulator
and stops it on drop (`stop_emulator`), unless it exited and was reaped.
`provision`, `run` and the warm restore use it; the warm restore takes the
child out on success. Found and fixed in place: a failed `try_wait` in
the wait loops of `provision` and `run` also left the emulator running.
`dos::run` stopped the emulator on each failure already. Call C522.

`cargo test -p pod-guest --all-features`: 148 unit tests passed (new:
`provision::tests::a_provision_whose_keys_fail_leaves_no_emulator`, a
stand-in emulator and a QMP stand-in that refuses each `send-key`). Plant,
caught by hand: `guest-t622-guard-leaves-the-emulator`.

# T-625: `pod-hostprobe`: the test of the report runs the probes in a child that libtest refuses

**Source:** T-619 (a finding of its work).
**Category:** chore
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`the_findings_of_this_host_read_back_to_the_same_text` (`crates/pod-hostprobe/src/report/tests.rs`) runs the real probes inside the libtest binary. Each child of a probe runs that binary again with `--hostprobe-child`, which libtest refuses, so each run prints about 20 lines of "error: Unrecognized option: 'hostprobe-child'". The test passes, as it checks only that the report reads back to the same text, but the lines look like failures in a log, and the findings measure a refused child, not the host.

## Premise

- Read: the report of T-619; `crates/pod-hostprobe/src/report/tests.rs`; `crates/pod-hostprobe/tests/children.rs` (`harness = false`).

## Approach

Move the test to an integration test with `harness = false` that takes the child flag first, as `tests/children.rs` does, or give it a `Settings` whose children run a binary that takes the flag. The test then reads the findings of the host and prints no refusal.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
```

## Done

2026-11-14, commit a06f4ca. No unit test runs the probes (call C532). `the_findings_of_this_host_read_back_to_the_same_text` (`src/report/tests.rs`) is removed, and so is `every_child_probe_runs_and_answers_in_a_child` (`src/lib.rs`), which had the same fault and printed most of the refusals. `tests/children.rs` (`harness = false`, the child flag first) takes their checks: with the feature `report`, the report of this host reads back with the same count of rows, the same rung and the same text.

- `cargo test -p pod-hostprobe --all-features`: all passed, with no line "Unrecognized option" (62 before). `tests/children.rs`: 66 rows, 56 ok, 9 denied, 1 skipped; the report of 7215 bytes reads back to the same text.
- Plant `hostprobe-t625-rung-not-read-back` (the reader gives another rung), caught by hand: `tests/children.rs` fails with "the rung of this host does not read back".
- clippy, rustfmt and `cargo doc` of `pod-hostprobe` are clean; its README says that only `tests/children.rs` runs the probes and names the plant.

# T-626: `pod-udf`: the metadata partition of UDF 2.50 against an image of a real tool

**Source:** T-620 (a finding of its work).
**Category:** chore
**Milestone:** M7
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

The Windows evaluation ISO of the live test (T-620) is UDF 1.02 with no metadata partition. The tests of T-601 use images of genisoimage and mkudffs, and neither makes a metadata partition. So the read of the metadata partition of UDF 2.50 and later has proof against images that `pod-udf` writes for its own tests only.

## Premise

- Read: the Done section of T-620 and call C541; `crates/pod-udf/tests/windows_live.rs`; `crates/pod-udf/src`; `docs/live-calls.md` (row L42).

## Approach

Find a public image of a real mastering tool with a UDF 2.50 or later volume and a metadata partition (for example a Blu-ray or a newer Windows ISO). Measure its revision with a first Range read. Add it to `tests/windows_live.rs` with its own pins (the URL from a service of `pod-services`, the size, the digests of the first and the last block), a step of `live.yml` and a row of `docs/live-calls.md`. When no such image is public, record the search and the hosts in the Done section and keep the entry open.

## Prove

```sh
cargo test -p pod-udf --all-features -- --ignored
```

# T-628: `pod-guest`: the warm restore gives the next command on a new mailbox medium after the load

**Source:** T-602 (a finding of its work).
**Category:** defect
**Milestone:** M7
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The warm start (T-596) puts the next command on the saved mailbox before the restore. The restored RAM holds the cache of FastFAT for that volume, so the agent reads the cached directory and does not see the new `WQGO.TXT` (call C543). The next write of the guest can also put its cached sectors over the files of the host.

## Premise

- Read: the Done section of T-602 and calls C542 to C544; `crates/pod-guest/src/warm.rs`; `crates/pod-guest/src/swap.rs` (`Swap::next`).

## Approach

With a USB mailbox (`MailboxBus::Usb`), restore with the saved mailbox unchanged, then give the next command with `Swap::next` after the load: a new medium with a new volume id. A warm start with an NVMe mailbox refuses a next command, or boots cold, as the call says. A test with the QMP stand-in and a plant; the proof on a real guest goes into `guest-windows.yml`.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Correction

2026-11-20: the plan line saves from QEMU 11.1.0, not from each QEMU 11.
`hw/nvme/ctrl.c` at `v11.0.0` marks the NVMe device `unmigratable`, as
at `v8.2.2`; QEMU commit `9d378cab537d` adds its migration, and `v11.1.0`
is the first tag that holds it. `guest.yml` run 44740879451 measured the
refusal of QEMU 11.0.0 ("non-migratable device: 0000:00:02.0/nvme").
T-1035 and call C866.

## Done

2026-11-14, commit 0c7036d. `warm::restore` loads the state with the saved mailbox as it is and, after `cont`, gives the command on a new medium with the next volume id (`swap::Swap::restored`, then `Swap::next`, by `id`); a refusal of the swap is `Cold::Failed`. `restore(&s, qemu_img, &plan, agent, &request, &warm)` gives `(Child, Swap)`; `start` gives `Started { child, how, swap }` (a cold boot gives `Swap::new(&plan, token)`). The save reads the medium in the mailbox device from `query-block` (`swap::mailbox_file`) after `stop`: after a swap it is `MAILBOX.swap`. `save`, `restore` and `start` refuse a mailbox that is not `MailboxBus::Usb` with `Usage` and send no request: the restored guest reads the saved mailbox from its cache (call C584).

Measured on the QEMU 8.2.2 of this host (call C585): the root disk bus decides. With the root disk on NVMe (the plan line) `query-migrate` blocks the save ("non-migratable device: .../nvme"); with the root disk on AHCI or virtio-blk the line with the USB mailbox (`qemu-xhci`, `usb-bot`, `scsi-hd`) saves, loads, and takes `blockdev-change-medium` by `id` after the load. So the plan saves only from QEMU 11 (PodUtils/podvm@T-1874); the USB mailbox does not block a save.

`cargo test -p pod-guest --all-features`: 164 unit tests passed, 1 ignored. New: `warm::tests::start_tests::a_warm_start_needs_a_usb_mailbox`. Changed: `a_state_that_loads_starts_warm_with_the_next_command` (the saved mailbox as it is, then the swap after `cont`, the next volume id; it fails on the code before the fix), `a_save_writes_each_file_and_lets_the_guest_go_on` (the medium in the guest), `a_failed_save_keeps_the_state_before_and_the_guest_goes_on` (no medium), `warm::live::a_real_emulator_saves_and_loads_a_stream` (the plan line with its root disk on AHCI, the QEMU 8.2.2 of the host: save, load, swap). Plants, each caught by hand: `guest-warm-restore-writes-the-saved-mailbox`, `guest-warm-save-copies-the-mailbox-of-the-plan`, `guest-warm-nvme-mailbox-restores`; `plant-each.sh --apply`: 0 stale.

The live proof (call C586): `tests/windows_keep_live.rs` saves the idle guest after the two swaps and, after the USB control, restores it with a fourth command that must give `Start::Warm` and its outcome on the new medium. The runners of `guest-windows.yml` have QEMU 8.2.2, so the step prints the refusal there and runs where the QEMU of the runner saves the plan. The parent dispatches `guest-windows.yml` after the merge; the same run proves the `usb-bot` mailbox of T-632.

The live step (GitHub run 43658174746, 2026-11-15, at 94b5ce3): "warm
start: not run, the emulator cannot save the plan: ... non-migratable
device: 0000:00:02.0/nvme". The QEMU 8.2.2 of the runner refuses the
NVMe root disk of the plan, as call C585 measured; T-635 gives the bus
of the root disk.

# T-629: `pod-guest`: a plan with a boot medium gives the root disk no `bootindex`, so OVMF deletes the boot entry of the installed system

**Source:** the first run of `guest-windows.yml` (GitHub run 43634720450, job 132568898323), a finding of T-602.
**Category:** defect
**Milestone:** M7
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The first run of `.github/workflows/guest-windows.yml` failed. Windows Setup ran (the first screenshot shows "Getting files ready for installation (26%)"). After the first reboot of Setup, the firmware showed the UEFI Interactive Shell (EDK II, Ubuntu's OVMF 4M) until the limit of 4800 s; each screenshot from the third on is the shell. The map of the shell shows the installed NVMe disk with its GPT and its ESP (`FS2: NVMe(0x1,...)/HD(1,GPT,...)`), so the install wrote the disk.

The test `crates/pod-guest/tests/windows_keep_live.rs` (`install`) gives the first CD-ROM `bootindex=0` and the NVMe root disk no boot index. The crate does the same: `Medium::boot` gives `bootindex=0` (`crates/pod-guest/src/plan/options.rs`), and `argv` gives the root disk `nvme,drive=root,serial=wqroot` with no boot index (`crates/pod-guest/src/plan.rs`).

The cause to verify: with a `bootorder` from the fw_cfg of QEMU, OVMF (`SetBootOrderFromQemu` of `QemuBootOrderLib`) keeps the boot options that the list matches and removes the others. The entry of Windows Boot Manager on the NVMe disk matches no device of the list, so the firmware removes it; the "Press any key" prompt of the CD times out, and the shell runs.

## Premise

- Read: `crates/pod-guest/src/plan.rs`, `src/plan/options.rs` and its tests, `tests/windows_keep_live.rs`, the README of the crate (the uses of `Medium::boot`: none in the crate outside its tests; podvm sets it).
- Read: the source of OVMF on github.com/tianocore/edk2 (`OvmfPkg/Library/QemuBootOrderLib/QemuBootOrderLib.c`, `OvmfPkg/Library/PlatformBootManagerLib/BdsPlatform.c`) and of QEMU 8.2.2 (`hw/nvme/ctrl.c`, `hw/nvme/ns.c`).
- Not measured: a Windows install. This host has no KVM, and a Windows install under TCG is too slow for a session. The live proof stays with T-602.

## Approach

Verify the cause in the source of OVMF and on this host (call C574). When a plan has a medium that boots first, give the root disk `bootindex=1` (call C575: the medium first, the root disk next). A unit test of the argv, and a plant. The live test gives its root disk the same boot index.

## Prove

```sh
cargo test -p pod-guest --all-features --lib -- plan::
sh scripts/plant-each.sh guest-boot-medium-drops-the-root-disk
```

## Done

2026-11-14, commit 5950498. The cause holds (call C574): `SetBootOrderFromQemu` of OVMF keeps only the boot options that the boot order of QEMU names, and `PruneBootVariables` deletes the others, also the entry of an installed system on a root disk with no boot index. `argv` now gives the root disk `bootindex=1` when a medium boots first, and no boot index otherwise (call C575: the medium first, the root disk next). The live test of the Windows install (`install` in `tests/windows_keep_live.rs`) gives its root disk `bootindex=1`; its `boot` has no medium and uses `argv`.

Run on this host (QEMU 8.2.2, TCG, `OVMF_CODE_4M.fd` of Ubuntu's `ovmf` 2024.02-2ubuntu0.10): a GPT disk whose ESP holds the UEFI shell at `\EFI\pod\app.efi`, which only a `Boot####` entry names (`bcfg boot add` in a first boot, as setup writes its entry), and a CD with `bootindex=0` whose loader returns `EFI_TIMEOUT`, as the prompt of a Windows CD. With no boot index on the disk, the firmware starts the EFI Internal Shell after the CD; a later boot with the fixed line finds the entry deleted. With `bootindex=1` on the disk, the firmware starts the entry after the CD.

`cargo test -p pod-guest --all-features`: 158 unit tests passed, 1 ignored (new: `plan::options::tests::a_medium_that_boots_first_keeps_the_root_disk_in_the_boot_order`, which fails on the code before the fix). Plant, caught by hand: `guest-boot-medium-drops-the-root-disk`. The live proof stays with T-602: the parent dispatches `guest-windows.yml` again after the merge.

# T-630: `pod-guest`: the swap of a USB mailbox fails while Windows locks the medium

**Source:** the second run of `guest-windows.yml` (GitHub run 43647025370, job 132606998403, at ae04e9e), a finding of T-602.
**Category:** defect
**Milestone:** M7
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The second run of `.github/workflows/guest-windows.yml` installed Windows in 190 s and booted it with a USB mailbox. The first command passed (`swap: first command: code 3, stdout "pod-guest-one\r\n"`). Then `Swap::next` failed at `crates/pod-guest/tests/windows_keep_live.rs:294`:

```text
qmp refused {"execute":"blockdev-change-medium","arguments":{"device":"mbox","filename":".../swap/mailbox.img.swap","format":"raw"}}: {"error": {"class": "GenericError", "desc": "Device 'mbox' is locked and force was not specified, wait for tray to open and try again"}}
```

Windows sends PREVENT ALLOW MEDIUM REMOVAL to the mounted removable disk, so the tray of the `usb-storage,removable=on` device is locked. The QEMU test of T-602 (`a_real_emulator_changes_the_medium_of_a_usb_mailbox`) passed because no guest locked the medium.

## Premise

- Read: `crates/pod-guest/src/swap.rs` and its tests, `src/qmp.rs`, `tests/windows_keep_live.rs`, calls C542 to C544.
- Read: the source of QEMU 8.2.0 (`block/qapi-sysemu.c`: `do_open_tray`, `qmp_blockdev_open_tray`, `qmp_blockdev_close_tray`, `qmp_blockdev_change_medium`; `qapi/block.json`; `hw/scsi/scsi-disk.c`: `scsi_cd_eject_request_cb`, `scsi_cd_change_media_cb`, `scsi_disk_unit_attention_reported`, `ALLOW_MEDIUM_REMOVAL`; `hw/ide/atapi.c` and `hw/ide/core.c` for the ATAPI drive of the test).
- Measured on the QEMU 8.2.2 of this host: a guest that locks the medium of an ATAPI drive. The binary of Ubuntu has no `qtest` accelerator (`-accel qtest`: "invalid accelerator"), so the host cannot play the guest.
- Not measured: Windows. This host has no KVM; the live proof is the next run of `guest-windows.yml`.

## Approach

Swap a locked medium with `blockdev-change-medium` and `force: true` (call C581). Test it against a QMP stand-in that refuses a change with no `force` while the guest locks the tray, and against the QEMU of the host with a small guest that locks the tray (call C582). The live test prints the lock before each swap. Plants for the request and for the read of the lock.

## Prove

```sh
cargo test -p pod-guest --all-features --lib -- swap:: qmp::
sh scripts/plant-each.sh guest-swap-no-force guest-swap-lock-of-another-drive
```

## Done

2026-11-14, commit 159827f. `swap::change_request` sends `blockdev-change-medium` with `force: true` (call C581): QEMU 8.2 opens a locked tray only with `force`, clears the lock of the guest (`scsi_cd_eject_request_cb`), and reports the medium change as for an unlocked medium, so the path of C543 holds. New: `swap::mailbox_locked(query_block)`, `qmp::json_bool`, `qmp::list_entries` (QEMU writes the members of an entry in no fixed order). The live test prints the lock of the mailbox before each swap; its controls write no QMP command and need no change.

On this host (QEMU 8.2.2, TCG): a guest of 93 bytes at the reset vector of the `pc` machine locks an ATAPI drive `mbox` (call C582). No QMP command locks a tray, and the binary of Ubuntu has no `qtest` accelerator, so a guest is necessary. `query-block` gives `"locked": true`, a change with no `force` gets the error of the run on Windows, and two swaps with `Swap::next` put the new file in; the guest locks each new medium again after it took the reports of the change.

`cargo test -p pod-guest --all-features`: 163 unit tests passed, 1 ignored (new: `swap::tests::a_swap_changes_a_medium_that_the_guest_locked`, `swap::tests::the_lock_of_the_mailbox_is_read_from_its_entry_of_query_block`, `swap::tests::a_real_emulator_changes_a_medium_that_the_guest_locked`, `qmp::tests::a_bool_member_is_read_and_a_key_in_a_value_is_not_a_member`, `qmp::tests::each_object_of_a_list_response_is_one_entry`). Plants, each caught by hand: `guest-swap-no-force` (the stand-in test, the real-QEMU test and the request test fail), `guest-swap-lock-of-another-drive`. The live proof is the next run of `guest-windows.yml`: the parent dispatches it after the merge.

# T-632: `pod-guest`: the QMP commands of the mailbox name the drive by `id`, not by the deprecated `device`

**Source:** T-630 (a finding of its work).
**Category:** chore
**Milestone:** M7
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`swap::change_request` and the other QMP commands of the mailbox name the drive with the argument `device`. QEMU deprecated `device` for these commands in favour of `id` (the id of the device) in version 2.8. QEMU 8.2 and the current master still take it; a later version can remove it, and the swap then fails.

## Premise

- Read: the Done section of T-630 and calls C581, C582; `crates/pod-guest/src/swap.rs`; `crates/pod-guest/src/plan/options.rs` (the `usb-storage` device of the mailbox has no `id`); QEMU's `qapi/block.json` (`blockdev-change-medium`, `blockdev-open-tray`).

## Approach

Give the `usb-storage` device of the mailbox an id (`id=wqmbox`), and name it with `"id"` in each QMP command of the mailbox. The tests of the argv, the stand-in and the test on the QEMU of the host follow. A plant that sends `device` to a stand-in that refuses it.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Done

2026-11-14, commit ed53a06. `swap::change_request` names the device of the mailbox by `id` (`plan::MAILBOX_ID`, `wqmbox`), and `swap::mailbox_locked` reads the entry of `query-block` whose `qdev` is that id (call C583). An id on `usb-storage` is not enough: `usb-storage` gives its medium to a SCSI disk that it makes with no id, and QEMU 8.2.2 answers `id` `wqmbox` with "Device does not have a block device backend". The USB mailbox is now `usb-bot` (`plan::MAILBOX_USB`, `wqmboxusb`) with `scsi-hd,...,id=wqmbox`: the disk that `usb-storage` makes, in the same USB class. The NVMe mailbox keeps its line: no command names it.

`cargo test -p pod-guest --all-features --lib`: 163 passed, 1 ignored. The stand-in of a locked drive refuses `device` as QEMU with `-compat deprecated-input=reject` does; `a_real_emulator_changes_the_medium_of_a_usb_mailbox` and `a_real_emulator_changes_a_medium_that_the_guest_locked` run the QEMU 8.2.2 of the host with that option. Plant `guest-swap-names-the-drive-by-device`, caught by hand (five tests of `swap` fail on it); the patches of `guest-swap-no-force` and `guest-swap-lock-of-another-drive` follow the new code and are caught again. The device of the mailbox changed, so the live proof on Windows is the next run of `guest-windows.yml`: the parent dispatches it after the merge.

The live proof: `guest-windows.yml` (GitHub run 43658174746, 2026-11-15, at
94b5ce3) passed on Windows Server 2019 under KVM with the `usb-bot` and
`scsi-hd` mailbox: "the swap gave two next commands to the agent, and
both outcomes are right"; a write into a mounted USB or NVMe mailbox did
not reach the agent.

# T-633: `pod-guest`: the screen sign of the readiness fails on Validation OS, so the provision never types into a Windows guest

**Source:** PodUtils/podvm#372 (COORD-116 of podvm; PodUtils/podvm@T-1894).
**Category:** defect
**Milestone:** M7
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm reports a regression of `v0.45.0` (T-595): the provision of a Windows guest never types the installer. `kvm.yml` run 43171009630 (podcrates before `v0.45.0`, a fixed wait) provisions Validation OS 26100.9278 under KVM. Run 43619241341 (`v0.45.0`) fails on the same image, and on 26100.9818, with `Ready { signs: [Sign::Screen { settle: 15 s }], deadline: 600 s, every: 500 ms }`:

```text
the guest was not ready within 600s: no a screen that changed and then stayed the same for 15s
```

Under KVM the console of Validation OS has a cursor that blinks, so the sha256 of a dump never stays the same. Under TCG (settle 5 s, then 60 s) the wait ends early, on a black screen with only the pointer (dumps at about 3 and 4 minutes), the keys go nowhere, and the setup ends with `the installer wrote no SETUP.TXT`. The ask: a sign that holds after a fixed time from the spawn (`Sign::After`; this alone unblocks podvm), a screen sign that ignores a cursor and must differ from the first dump, tests with the QMP stand-in. The text of a failed wait reads badly ("no a screen").

## Premise

- Read: PodUtils/podvm#372; the Done section of T-595 and calls C451 to C454; `crates/pod-guest/src/ready.rs`, `crates/pod-guest/src/ready/tests.rs`, `crates/pod-guest/src/provision.rs`; the caller of podvm (`podvm-windows`: the provision before `v0.45.0` slept its `wait`, `--timeout` with 240 s by default).
- Not measured: a Windows guest. This host has no KVM; the live proof is the next Windows provision of podvm.

## Approach

`Sign::After(time)`: it holds when `time` passed since the start of `wait` (call C591). The screen sign reads each dump as a P6 PPM, counts a change whose pixels fit in a box of 32x32 as no change, and compares each dump to the dump of the last change (call C592). The settled screen must differ from the first dump and must not be blank (call C593). A new text of `Unready::Deadline` (call C594). Tests with the QMP stand-in and PPM frames; a plant for each test.

## Prove

```sh
cargo test -p pod-guest --all-features --lib -- ready::
sh scripts/plant-each.sh guest-ready-a-cursor-is-a-change guest-ready-a-blank-screen-is-ready guest-ready-the-first-screen-again-is-ready guest-ready-after-holds-at-once guest-ready-a-still-screen-is-ready
```

## Done

2026-11-14, commit 5508bfe; the plants and this record in the next commit. `ready::Sign::After(time)` holds when `time` passed since the start of `ready::wait`; the provision starts the wait right after the spawn (call C591). `Sign::Screen { settle }` keeps its shape and changes its meaning for each caller: each dump is a P6 PPM (`ready/screen.rs`), a change whose pixels fit in a box of `ready::CURSOR` (32x32) is no change, each dump is compared to the dump of the last change, and the settled screen must differ from the first dump and must not be blank (calls C592, C593). The text of a failed wait is "the guest was not ready within 600s; no sign held: SIGN; SIGN" (call C594).

What podvm passes, under KVM and under TCG: `Ready { signs: vec![Sign::After(t)], deadline, every: ready::EVERY }`, with `t` the fixed wait of the provision before `v0.45.0` (its `--timeout`, 240 s by default; the wait of run 43171009630) and a `deadline` larger than `t`: a time past the deadline never holds. Under KVM podvm can put the screen first, `vec![Sign::Screen { settle: 15 s }, Sign::After(t)]`: the console with its cursor now settles, and `After` bounds the wait. Under TCG `After` alone, until a run of podvm shows the screen sign after the black boot phase.

`cargo test -p pod-guest --all-features`: 167 unit tests passed, 1 ignored (new: `ready::tests::a_screen_with_a_cursor_that_blinks_settles`, `ready::tests::a_black_screen_or_the_first_screen_again_is_not_ready`, `ready::tests::after_holds_at_its_time_and_not_before`, `ready::tests::a_dump_is_read_as_a_ppm_and_compared_with_a_tolerance_for_a_cursor`); 20 runs of the tests of `ready` in a loop. The frames of the QMP stand-in are PPM images of 640x480. Plants, each caught by hand: `guest-ready-a-cursor-is-a-change` (the exact comparison of before: the cursor test meets the deadline), `guest-ready-a-blank-screen-is-ready` (the case of a pointer that moved on a black screen holds), `guest-ready-the-first-screen-again-is-ready`, `guest-ready-after-holds-at-once`; `guest-ready-a-still-screen-is-ready` of T-595 moves to `ready/screen.rs` and is caught. `plant-each.sh --apply`: 0 stale. The live proof is the next Windows provision of podvm.

# T-635: `pod-guest`: a setting of the bus of the root disk, so that a warm start runs on QEMU 8.2

**Source:** T-628 (a finding of its work).
**Category:** feature
**Milestone:** M7
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

The plan always puts the root disk on NVMe (`nvme,drive=root`). QEMU 8.2 refuses to save the state of an NVMe device ("non-migratable device"), so a warm start of the plan runs only from QEMU 11 (calls C500 to C507, C585). With the root disk on AHCI or virtio-blk, the same line with the USB mailbox saves, loads and takes the swap after the load on QEMU 8.2.2 (C585). podvm chose QEMU 11 for the warm start; the runners of GitHub have QEMU 8.2.2, so `guest-windows.yml` cannot prove a warm start today.

## Premise

- Read: the Done section of T-628 and calls C584 to C586; `crates/pod-guest/src/plan.rs`, `plan/options.rs`; `a_real_emulator_saves_and_loads_a_stream` (it runs the plan line with the root disk on AHCI).
- Windows needs the virtio driver for virtio-blk; AHCI needs none. A change of the bus needs a new install or image.

## Approach

`Options::root_bus` (`Nvme`, the default; `Ahci`; `VirtioBlk`) with its argv and the `bootindex` of T-629 on each bus. A test of the argv for each bus and a plant. The live step of the warm start in `guest-windows.yml` installs with `Ahci` and proves the warm restore of T-628 on QEMU 8.2. Tell podvm on the hand-off; podvm chooses its bus.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Correction

2026-11-20: the plan line saves from QEMU 11.1.0, not from each QEMU 11.
`hw/nvme/ctrl.c` at `v11.0.0` marks the NVMe device `unmigratable`, as
at `v8.2.2`; QEMU commit `9d378cab537d` adds its migration, and `v11.1.0`
is the first tag that holds it. `guest.yml` run 44740879451 measured the
refusal of QEMU 11.0.0 ("non-migratable device: 0000:00:02.0/nvme").
T-1035 and call C866. With the pinned static QEMU 11.0.0 (T-1013), this
option or a static QEMU 11.1 (T-1014) is the way to a warm start of the
plan.

# T-640: `pod-guest`: a cold boot of a Windows guest under KVM reaches no shutdown on one run of two, and a run that times out keeps no trace

**Source:** PodUtils/podvm#380 (COORD-120 of podvm; PodUtils/podvm@T-1864).
**Category:** defect
**Milestone:** M7
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

In `kvm.yml` run 43660534832 of podvm, at podcrates `v0.48.0`, three `podvm windows run` cold boots of a provisioned Validation OS 26100.9818 image, each with a limit of 600 s: run 1 (`exit 42`) timed out ("the guest did not power off within 600s", stdout empty); run 2 (`cmd /c exit 42`, the same command file after the drop of `cmd /c`) gave code 42 in 50 s; run 3 (`echo out & exit 7`) timed out. One boot of two reaches no shutdown, and the cause is not the command. `run` keeps no serial log, no screen and no mailbox of a run that times out, so the cause is not visible.

## Premise

- Read: `crates/pod-guest/src/agent.rs` (`AGENT_CMD`, `SETUP_CMD`), `src/lib.rs` (`run`), `src/emulator.rs`, `src/provision.rs`, `src/fat16.rs`, `src/qmp.rs`, `tests/windows_keep_live.rs`, `.github/workflows/guest-windows.yml`, the Done sections of T-592, T-595, T-602, T-622, T-630 and T-633.
- Each run boots a new overlay of the same provisioned image, with a new mailbox written before the spawn. So the disk state of each boot is the same, and only a race of the boot can give one result of two.
- Not measured: Windows. This host has no KVM; the live step is the next run of `guest-windows.yml`.

## Approach

Read the agent for each cause of a missed command or power-off, and fix each one that is possible (calls C612, C613). Make the agent log each step on the mailbox, and make `run` say what the mailbox tells after a timeout (call C614). Make `run` keep the evidence of a run that times out in a directory of the caller: a QMP `screendump` before the stop, then the serial log, the error stream of the emulator and the mailbox (call C615). Test the agent with the walk of `AGENT_CMD` and a clock, and `run` with a stand-in emulator and a QMP stand-in. Add six cold boots of `run` to `tests/windows_keep_live.rs`.

## Prove

```sh
cargo test -p pod-guest --all-features --lib -- agent:: evidence::
sh scripts/plant-each.sh guest-t640-one-shutdown guest-t640-nap-does-not-wait guest-t640-screen-after-the-stop
```

## Done

2026-11-14, commit 381b18c; the plants and this record in the next commit. The causes of the ask, read in the agent (call C612): possible are a shutdown that Windows refuses early in the boot (the agent ended after one refusal) and a `ping` that does not wait (the 600 tries of the probe then end in a few seconds, before a slow mailbox disk comes online); not possible are another drive letter (the scan covers D to Z), a task that does not start (`onstart` as `SYSTEM`, the same overlay of the provisioned image at each boot), a shutdown that an update blocks, and the cache of C543 (a cold boot writes the mailbox before the spawn). Fixed: the agent tries `shutdown` again each second for at most 300 tries (C612), waits for two changes of the second of `%TIME%` when `ping` fails (C613), and appends each step to `WQLOG.TXT` (`agent::LOG`, C614). `run` says what the mailbox tells after a timeout and after a power-off with no result (`evidence::seen`). New: `Settings::evidence` (`None` by default) and the module `evidence` (`dir`, `seen`, `SCREEN`, `SERIAL`, `EMULATOR`, `MAILBOX`); a run that times out takes a QMP `screendump` before the stop and copies the serial log, the error stream of the emulator and the mailbox into `DIR/timeout-TOKEN`, and its text names the directory (C615); `Timeout::failure_with`.

`cargo test -p pod-guest --all-features`: 175 unit tests passed, 1 ignored (new: `agent::tests::the_probes_wait_about_one_second_each_also_when_ping_fails`, `agent::tests::a_mailbox_that_comes_online_late_is_found_with_no_ping`, `agent::tests::the_agent_tries_the_shutdown_again_until_windows_takes_it`, `evidence::tests::a_run_that_times_out_keeps_a_screen_from_before_the_stop_and_its_logs`, `evidence::tests::a_run_with_no_evidence_directory_takes_no_screen`, `evidence::tests::the_mailbox_tells_what_the_agent_did`, `evidence::tests::the_directory_of_a_token_is_one_safe_name`); 20 runs of the tests of `agent` and `evidence` in a loop. The walk of the agent has a clock, `call`, and each new line. Plants, each caught by hand: `guest-t640-one-shutdown`, `guest-t640-nap-does-not-wait`, `guest-t640-screen-after-the-stop`; `guest-agent-keep-alive-shuts-down` and `guest-agent-idle-ends-without-the-medium` of T-592 and T-602 are written again for the new agent text and caught. `plant-each.sh --apply`: 0 stale.

The live step: `tests/windows_keep_live.rs` runs six cold boots of `run` on the installed Server 2019 disk, each with its own overlay, variable store, NVMe mailbox, command and limit of 600 s, prints `RESULT: cold boots: N of 6 reached their outcome`, and fails at its end when one did not; `guest-windows.yml` uploads the evidence of each job. The image of the test has the agent of this commit, so the step proves the fix and does not run the agent of `v0.48.0`. The parent dispatches it after the merge.

The live step ran: `guest-windows.yml` run 43683270673 at `1368e49` (by a dispatch, #165) passed, with "RESULT: cold boots: 6 of 6 reached their outcome". The warm start was not run (QEMU 8.2 cannot save the NVMe root disk, T-629), and the two controls of the mounted mailbox gave "no", as before.

podvm answered the question of its runs of experiment 450 (PodUtils/podvm#413): each Windows run copies the OVMF variable store into a fresh scratch directory (its `vars_run`), and the guest writes only that copy; no state crosses from run to run.

# T-641: `pod-guest`: the installer tries its shutdown again, and `dos::run` keeps the evidence of a run that times out

**Source:** T-640 (a finding of its work).
**Category:** defect
**Milestone:** M7
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

T-640 made the agent try `shutdown` again each second, as Windows can refuse a shutdown early in a boot, and made `run` keep the evidence of a run that times out. The command of the installer (`SETUP_CMD`) still runs `shutdown` once, and `dos::run` keeps no evidence on a timeout.

## Premise

- Read: the Done section of T-640 and calls C612 to C615; `crates/pod-guest/src/agent.rs` (`SETUP_CMD`), `crates/pod-guest/src/dos.rs`, the module `evidence`.

## Approach

The loop of T-640 around the `shutdown` of `SETUP_CMD`, with a test that walks the text and a plant. `dos::run` takes `Settings::evidence` and keeps the screen and the logs of a run that times out, as `run` does, with a test of the QMP stand-in.

## Prove

```sh
cargo test -p pod-guest --all-features
```

# T-644: `pod-enter`: a form of `run_ladder` that gives the caller the child before its wait (PodUtils/podvm#384)

**Source:** PodUtils/podvm#384 (COORD-122 of podvm; PodUtils/podvm@T-1786).
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

podvm holds the record of a foreground run with `pod_supervise::foreground` (T-573): it spawns the payload, gives the pid to the hold, then waits. A run that `PODVM_MODE` forces through the ladder calls `pod_enter::run_ladder(root, plan, mode, fd, err)`, which spawns and waits inside and closes the memfd of the parent. podvm gets no pid before the end, so its record reads `Created` while the payload runs, and `ps`, `kill`, `wait` and `stop` do not see it. Not urgent: `PODVM_MODE` is a switch for measurements.

## Premise

- Read: PodUtils/podvm#384; `crates/pod-enter` (`run_ladder`, `spawn_selected`, `spawn_userland`, `Child::wait_forwarding`).

## Approach

A `spawn_ladder` that returns a `Child` (its pid and `wait_forwarding`), as `spawn_selected` does; the memfd of the parent closes after the spawn, as now. `run_ladder` becomes `spawn_ladder` and the wait. A test that reads the pid before the end of the payload, and a plant.

## Prove

```sh
cargo test -p pod-enter --all-features
```

# T-647: `pod-services`: the host `api.ghcr.pkgforge.dev` of the static QEMU of podvm's store (PodUtils/podvm#389)

**Source:** PodUtils/podvm#389 (COORD-124 of podvm; PodUtils/podvm@T-1875).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

PodUtils/podvm@T-1875 fetches a pinned static QEMU 9.2.0 (`qemu-system-x86_64`, `qemu-img`) into its store on a host with no QEMU. The source is the pkgforge `bincache` (package `ppkg.qemu`), at `https://api.ghcr.pkgforge.dev/pkgforge/bincache/qemu/ppkg/<name>?tag=9.2.0-x86_64-linux&download=<name>`. podvm pins each file by size and sha256. podvm's test `hosts_tests::each_host_that_podvm_names_is_in_pod_services` needs each host that podvm names in `pod-services`; podvm keeps the host in its list `WAITING` until a tag of podcrates lists it. The ask: add `api.ghcr.pkgforge.dev` (purpose: the static QEMU of the store; HTTPS; a GET with redirects).

## Premise

- Read: PodUtils/podvm#389; the guest images of `crates/pod-services/services` (`freedos-image.toml`).
- Not measured: the redirect target of the endpoint and the sizes of the files.

## Approach

A service file `pkgforge-qemu.toml` (kind of a download of a tool): the endpoint of each file at the tag `9.2.0-x86_64-linux`, the size and the sha256 that podvm pins as facts with podvm's commit as the source, and an `http-sha256` watch. The tests of `pod-services` read it.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

2026-11-15, the commit of the change. The service file `pkgforge-qemu.toml` of `crates/pod-services/services` (kind `tool`; T-1013 removed it): the endpoints `qemu-system-x86-64` and `qemu-img` (a name is a word, so `_` is `-`), the version and the sha256 and the length of each file, and an `http-sha256` watch of each. A GET of each file from this session gave 42899120 and 11009488 bytes and the sha256 values that podvm pins at `25024cb3`. The test `the_static_qemu_holds_the_pins_of_podvm` of `tests/podvm.rs`; `cargo test -p pod-services --all-features` passed.

# T-648: `pod-hostprobe`: a leg that reports a delegated cgroup2 subtree with no root (PodUtils/podvm#390)

**Source:** PodUtils/podvm#390 (COORD-125 of podvm; PodUtils/podvm@T-1747; the ask V-3 of podswarm in #124; G-12 of #36).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm's `run --memory`, `--cpus` and `--pids-limit` need cgroup2 where the host delegates a subtree to the user. The ask: a leg of `pod-hostprobe` that reports, with no root: (1) whether `/sys/fs/cgroup` is cgroup2 (`statfs` magic `CGROUP2_SUPER_MAGIC`); (2) the cgroup of the process (`/proc/self/cgroup`, the line `0::PATH`); (3) the nearest directory at or above it that the user can write, whose `cgroup.subtree_control` the user can write, and the controllers that `cgroup.controllers` offers there (`memory`, `cpu`, `pids`); (4) a verdict: `delegated` with the path and the controllers, or the reason that there is none (cgroup v1, no write access, a missing controller). podvm makes the child cgroup of each run and writes the limits itself. A hosted runner of GitHub and podvm's machine tier can have a delegation; podvm's cloud host has cgroup v1.

## Premise

- Read: PodUtils/podvm#390; `crates/pod-hostprobe/src/probes.rs` and `crates/pod-hostprobe/src/verdict.rs` (the form of a leg).
- Not measured: a host with a delegation (this sandbox).

## Approach

A module `cgroup` of `pod-hostprobe`: the reads behind a root path, so that a test gives a made-up tree (cgroup v1, no write access, a missing controller, a delegation); the leg in the report with its verdict and reason; a plant that reports a delegation for a tree with no write access.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
```

## Done

2026-11-15, the commit of the change. `crates/pod-hostprobe/src/cgroup.rs`: `probe()` (the `statfs` of `/sys/fs/cgroup`, the line `0::` of `/proc/self/cgroup`, the write test of `mkdir` and `rmdir` of a child and an open of `cgroup.subtree_control` for write) and `assess` over a made-up tree; `Delegation::Delegated { path, controllers, enabled }` or `None(Reason)` with `NoMount`, `NotCgroup2`, `NoMembership`, `NotWritable`, `MissingControllers`; `words` for one line. A membership with `..` is refused, and the walk does not leave the root. Six tests in `src/cgroup/tests.rs` (`cargo test -p pod-hostprobe --all-features --lib cgroup`: 6 passed). The plant `hostprobe-cgroup-missing-controller-delegated` (a directory with no `cpu` read as delegated) fails the first test. This session (cgroup v1 or no delegation) gives a verdict of none; a host with a delegation is podvm's run.

# T-649: `pod-guest`: a FAT image writer with directories, long names and a size from the content (PodUtils/podvm#386)

**Source:** PodUtils/podvm#386 (COORD-123 of podvm; PodUtils/podvm@T-1872).
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

PodUtils/podvm@T-1872: `podvm windows run -v HOST:C:\path[:ro]` as a one-way copy through a USB medium (`Options::media`, `MediumKind::Usb`) with a marker file. `pod_guest::fat16` writes the mailbox only: a fixed volume of 16 MiB, files in the root, 8.3 names and one long name. The ask: a writer of a FAT image (FAT32 above the FAT16 cluster limit) behind an MBR partition, from a directory tree of the host: directories at each depth and VFAT long names (up to 255 UTF-16 units, the case kept); a size from the content with a margin, up to a ceiling of the caller (for example `RLIMIT_FSIZE`); a refusal by name of an entry that the image cannot hold (a symbolic link, a special file, a name that FAT refuses, `<>:"/\|?*`, a trailing dot or space, a file over 4 GiB - 1); the mode 0600 of the image file; a reader for the tests, as `Fat16::from_image` is. The geometry of the mailbox (a partition at LBA 2048) is a good start. Not urgent: `podvm cp` of PodUtils/podvm@T-1868 is the other road.

## Premise

- Read: PodUtils/podvm#386; `crates/pod-guest/src/fat16.rs`.
- Not measured: the mount of such an image by Windows as a removable medium.

## Approach

A module `fat` of `pod-guest` beside `fat16`: the layout of FAT16 or FAT32 from the count of clusters, the directory entries with their long names, the size from the content, the refusals by name; a reader for the tests; a test of each refusal and a round trip of a tree. podvm's run under Windows proves the mount.

## Prove

```sh
cargo test -p pod-guest --all-features
```

# T-650: `pod-qga`: `guest-get-osinfo` (PodUtils/podvm#393)

**Source:** PodUtils/podvm#393 (COORD-127 of podvm; PodUtils/podvm@T-1868).
**Category:** feature
**Milestone:** M7
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm asks for a client of the QEMU Guest Agent for a running Windows guest: the sync and `guest-ping` with a bound; `guest-exec` with the output and `guest-exec-status` to the end; the file calls in chunks; `guest-shutdown` and `guest-get-osinfo`; the channel `org.qemu.guest_agent.0` on a socket of the run. `pod-qga` (T-594, in `v0.45.0`) has each call but `guest-get-osinfo`, and `pod_guest::plan` has the channel (`QGA_CHANNEL`).

## Premise

- Read: PodUtils/podvm#393; `crates/pod-qga/src/client.rs`, `crates/pod-qga/src/wire.rs`, `crates/pod-guest/src/plan/options.rs`; the schema of `guest-get-osinfo` (`GuestOSInfo` of `qga/qapi-schema.json` of QEMU: each member optional).
- Not measured: the agent of virtio-win on Windows.

## Approach

`wire::OsInfo` with `from_return` (each member an optional text; a member that is not a text is an error) and `Client::osinfo`. A test of the wire and a test against the stand-in agent. Tell podvm that the rest of the ask is in `v0.45.0`.

## Prove

```sh
cargo test -p pod-qga --all-features
```

## Done

2026-11-15, the commit of the change. `wire::OsInfo`, `Client::osinfo`, the answer of the stand-in agent; the tests `osinfo_takes_each_member_that_is_there_and_names_a_wrong_one` and `osinfo_names_the_system_of_the_guest`. `cargo test -p pod-qga --all-features` passed (28 tests); clippy of the crate is clean.

# T-651: `pod-services`: the aarch64 netboot of Alpine 3.22.6 and the static `qemu-system-aarch64` (PodUtils/podvm#394)

**Source:** PodUtils/podvm#394 (COORD-128 of podvm; PodUtils/podvm@T-1890, PodUtils/podrunner#102).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm boots a linux/arm64 guest of the machine tier on an x86_64 host (`qemu-system-aarch64 -M virt` under TCG). The kernel of the x86_64 guest comes from `alpine-netboot`; the arm64 guest has no pin, so podvm reads `PODVM_MACHINE_KERNEL_ARM64` until a tag has one. The ask: a service of the same shape for `alpine-netboot-3.22.6-aarch64.tar.gz` (341 396 208 bytes, sha256 `0a39889547d6fb1b0dc124f4baceadd08fef7a72708d5c92774a207f2bc41728`; `boot/vmlinuz-virt` `dd37c4460f933ec909ff022c34944ff7e1a5300aff99750e3bdc02cd4074c332`; `boot/modloop-virt` `da142869626ec9d4543ab46482af10b5ff2c8c1c2e01068ddf32360316a06218`). The NIC modules can follow. A smaller item: the static `qemu-system-aarch64` 9.2.0 of pkgforge (46 519 280 bytes, sha256 `1ed86579cf74ecbe4d118b098d96d3e127beebde048b3d8e5bc907781403531b`) for podvm's store.

## Premise

- Read: PodUtils/podvm#394; `crates/pod-services/services/alpine-netboot.toml`, and the service file `pkgforge-qemu.toml` of `crates/pod-services/services` (T-1013 removed it).
- Measured: each size and sum of the ask, from this session.
- Not measured: the release of the kernel in `boot/initramfs-virt` (this session has no `cpio`); the NIC modules.

## Approach

A service `alpine-netboot-aarch64` (kind `guest-image`) with the archive, its sums and an `http-sha256` watch; the endpoint `qemu-system-aarch64` of `pkgforge-qemu` with its sums and a watch. A test of the pins.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

2026-11-15, the commit of the change. `crates/pod-services/services/alpine-netboot-aarch64.toml` (the archive, `release`, `vmlinuz-virt-sha256`, `modloop-virt-sha256`, `archive-sha256`, `archive-bytes`, a watch) and the endpoint `qemu-system-aarch64` of `pkgforge-qemu` (its sha256, its length, a watch). Each size and sum of the ask, measured here, is the same. The test `the_aarch64_netboot_holds_the_pins_of_podvm` and the row of `qemu-system-aarch64` in `the_static_qemu_holds_the_pins_of_podvm`; `cargo test -p pod-services --all-features` and `cargo test -p pod-services-watch --all-features` passed. The release of the kernel and the NIC modules wait for podvm's ask.

# T-669: `pod-enter`: a UTS namespace and a host name on the namespace rung (PodUtils/podvm#403)

**Source:** PodUtils/podvm#403 (COORD-130 of podvm; PodUtils/podvm@T-1908, PodUtils/podvm#402, PodUtils/podrunner#115).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm adds `run --hostname NAME`: the official runner writes the host name into the job log of github.com, so podrunner needs a unit with its own name. The namespace rung of `pod-enter` unshares `CLONE_NEWNS` and no `CLONE_NEWUTS`, so podvm refuses `--hostname` there with exit 125. The ask: a field of the plan (`Plan.hostname: Option<String>`); where it is set, `unshare(CLONE_NEWUTS)` with the mount namespace, then `sethostname(NAME)`, before the exec; a named failure step (`ns_setup_step`) for each call. The release, the version and the machine of `uname` stay the host's.

## Premise

- Read: PodUtils/podvm#403; `crates/pod-enter/src/launch.rs` (the setup of the namespace rung in the child), `crates/pod-enter/src/entry.rs` (`ns_setup_step`, the fallback to chroot), `crates/pod-enter/src/plan.rs`.
- Measured: this session can unshare a UTS namespace as root.

## Approach

`Plan::hostname` and a module `uts`: the name checked before the fork (not empty, at most 64 bytes, no NUL); in the child, after the mounts of the namespace rung, `unshare(CLONE_NEWUTS)` (step `NS_UTS_STEP`) and `sethostname` (step `NS_HOSTNAME_STEP`). A plan with a name never falls back to chroot, and each entry with no UTS namespace (the chroot rung, a join, the entry with no chroot) refuses it by name: the payload never sees the host's name in place of its own. Unit tests of the checks and the steps; a live test with a static busybox (`uname -n`, `/proc/sys/kernel/hostname`, the host's name unchanged); a plant.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Correction

2026-11-15: the run of `ci` 43708818874 at `2f23632` failed on `a_plan_with_no_name_keeps_the_host_name` of `tests/hostname.rs`: as a user with no root, the rung fell back to chroot, and the chroot gave `EPERM`. The test unwrapped the result. It now skips there with the reason; `scripts/ci/root-enter-confine-tests.sh` runs it as root, where a skip fails the run. The session that wrote it ran each check as root, and missed the case.

## Done

2026-11-15, the commits of the change. `Plan::hostname` and the module `uts` (`NS_UTS_STEP` 21, `NS_HOSTNAME_STEP` 22, `MOST`); the child enters the UTS namespace and sets the name after the mounts of the namespace rung; `spawn_namespace` refuses in place of the fallback to chroot when the plan has a name, and `spawn_with` refuses a name on each entry with no namespace of its own. Unit tests (`uts::tests`: the checks, the refusal, the names of the steps); `tests/hostname.rs` with a static busybox, as root here: the payload sees `unit1` in `uname -n` and in `/proc/sys/kernel/hostname`, the host keeps its name, and a plan with no name sees the host's. With a wrong name in the plan the test failed. `scripts/ci/root-enter-confine-tests.sh` runs it as root in `ci.yml`. The plant `enter-hostname-not-set` (the child skips the two calls) is caught. `cargo test -p pod-enter --all-features` passed (189 unit tests); workspace clippy is clean.

# T-670: `pod-enter`: the namespace rung through a user namespace, and its leg in `pod-hostprobe` (PodUtils/podvm#406)

**Source:** PodUtils/podvm#406 (COORD-132 of podvm; PodUtils/podvm#397, PodUtils/podvm@T-1903).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

On a host where an unprivileged user can open user namespaces, podvm enters the userland rung and not the namespace rung. The namespace rung calls `unshare(CLONE_NEWNS)` in the user namespace of the caller, and the kernel needs `CAP_SYS_ADMIN` there, so an unprivileged caller gets `EPERM`; the probe reads the same (`clone(NEWNS)=EPERM`). podvm measured on its cloud host (kernel 6.18, uid 1000, no capabilities): `unshare -Urm sh -c 'mount -t tmpfs x /mnt'` works, and `podvm probe` selects `userland`. The ask: (1) `unshare(CLONE_NEWUSER | CLONE_NEWNS)` (and `CLONE_NEWUTS` of T-669) where `CLONE_NEWNS` alone gives `EPERM`; (2) `deny` into `/proc/self/setgroups`, then a one-line `uid_map` and `gid_map` (the caller's id to 0, as `unshare -Ur`); (3) the mounts and the chroot of the rung; (4) a named failure step for each new call; (5) a leg of `pod-hostprobe` that tries the same sequence, so that the selection takes the rung where it works. Files of the caller then show as uid 0 inside; podvm keeps its interposer view for each other id.

## Premise

- Read: PodUtils/podvm#406; `crates/pod-enter/src/launch.rs` (the child of the namespace rung), `crates/pod-enter/src/entry.rs` (`spawn_namespace`, `ns_setup_step`), `crates/pod-enter/src/uts.rs`; the probes of `pod-hostprobe` (`probes.rs`, `select.rs`).
- Not measured: this sequence as a user with no capabilities here (this session runs as root; a test needs a user of its own or the runner of GitHub).

## Approach

The maps and the paths built before the fork; in the child, the user namespace first, then the maps, then the steps of the rung as now; a step byte for each call (`unshare(CLONE_NEWUSER)`, `setgroups`, `uid_map`, `gid_map`). The entry tries the namespace rung as now and, at `EPERM` of `unshare(CLONE_NEWNS)`, tries the form with a user namespace before the fallback to chroot. A leg of `pod-hostprobe` (in a child: the same unshare, the maps, a tmpfs mount) and the rung in the selection where it passes. Tests as a user with no capabilities in `ci.yml` (the runner's user); a plant for each guard.

## Prove

```sh
cargo test -p pod-enter --all-features
cargo test -p pod-hostprobe --all-features
```

## Done

2026-11-15, commit 147239f9 and the next commit. `pod_hostprobe::userns` (`Maps`, `enter`, `Step`): `unshare(CLONE_NEWUSER)`, `deny` into `setgroups`, `0 EUID 1` and `0 EGID 1`, built before the fork and async-signal-safe after it (C641). `pod-enter`: the module `ns_user` (steps `NS_USER_STEP` 23, `NS_SETGROUPS_STEP` 24, `NS_UID_MAP_STEP` 25, `NS_GID_MAP_STEP` 26 in `ns_setup_step`); `spawn_namespace` and the overlay root try the rung as now and, at `EPERM` of `unshare(CLONE_NEWNS)` only, again with the user namespace first, then fall back to chroot with both refusals in the line (`both_refused`). The banner goes out one time for each entry (C644). `pod-hostprobe`: the census row `mount(tmpfs,/tmp) in unshare(NEWUSER+maps,NEWNS)` (`USERNS_LEG`), the namespace rung in the selection where it passes, `Provides::namespaces` `user+mount` (C642); the schema has the row. Tests: 3 unit tests of `ns_user`, 3 of `userns`, 2 of the selection, 1 of the row, the numbers of `geteuid` and `getegid`; `tests/userns.rs` and `tests/userns_leg.rs` as uid 65534 with no capabilities (kernel 6.18): the payload sees uid 0, the name `unit2`, a private `/tmp`, the word `namespace` and one banner, and the leg is `OK`. With no retry the test failed (`the namespace rung refused at unshare(CLONE_NEWNS) (EPERM (1))`). `scripts/ci/userns-tests.sh` in `ci.yml` (C643). The plants `enter-userns-not-tried`, `enter-userns-no-maps`, `enter-userns-banner-twice`, `hostprobe-userns-leg-not-selected` and `hostprobe-userns-leg-no-user` are caught. `cargo test -p pod-enter --all-features` (192 unit tests) and `cargo test -p pod-hostprobe --all-features` (148 unit tests) passed; workspace clippy is clean. Left: T-671 (the join of such a run), T-672 (a `/proc` there).

# T-671: `pod-enter`: the join of a run that entered the namespace rung through a user namespace

**Source:** T-670 (a finding of its work).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A caller with no capabilities enters the namespace rung through a user namespace of its own (T-670). An exec into that run (`spawn_joined`) calls `setns(pidfd, CLONE_NEWNS)` from the user namespace of the caller. The kernel needs `CAP_SYS_ADMIN` over the user namespace that owns the mount namespace of the payload, and in the user namespace of the caller: the caller has neither, so the join gets `EPERM`. The entry then enters a mount namespace of its own (`ns_join_fallback_line`): the payload of the exec does not see the `/tmp` and the writes of the payload of the run.

## Premise

- Read: `crates/pod-enter/src/entry.rs` (`spawn_joined_root`), `crates/pod-enter/src/launch.rs` (the join in the child), `setns(2)` (a pidfd with several flags joins the namespaces in one call).
- Not measured: a join of the user and the mount namespace of a payload of uid 0 in its namespace, by the caller of uid 65534 that owns that namespace.

## Approach

Where the user namespace of the payload is not the one of the caller (compare `/proc/self/ns/user` with the one of the pid, before the fork), the child calls `setns(pidfd, CLONE_NEWUSER | CLONE_NEWNS)`: the owner of a user namespace holds each capability in it. A step byte and a name for the call. A live test as a caller with no capabilities in `tests/userns.rs` (a run, then a joined exec that reads a file of the run in `/tmp`); a plant.

## Prove

```sh
cargo test -p pod-enter --all-features
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-15, commit 889c63d9; the plants in the next commits. `pod-enter`: the module `ns_join` (`Join`, built before the fork). Where the payload of the pidfd is in a user namespace that is not the one of the caller, the child calls `setns(pidfd, CLONE_NEWUSER | CLONE_NEWNS)` in one call (`NS_JOIN_USER_STEP` 27, "setns(pidfd, CLONE_NEWUSER | CLONE_NEWNS)"); else `setns(pidfd, CLONE_NEWNS)` as before (step 16). The entry reads the pid of the pidfd from `/proc/self/fdinfo` (`fdinfo_pid`), compares the device and inode of `/proc/self/ns/user` with the one of that pid, and reads the pid again (`other_user_namespace`); where `/proc` does not tell, the join is the mount namespace alone (C651). A refused join writes `ns_join_fallback_line` with the step, as before. Tests: 3 unit tests of `ns_join`; the live test `a_caller_with_no_capabilities_joins_its_run` in `tests/userns.rs` as uid 65534 with no capabilities (kernel 6.18): a run writes `/tmp/shared` and sleeps, and the joined exec sees the file and uid 0 with no fallback line. With the join of the mount namespace alone the test failed (`the entry does not share the mounts of the payload: ... (EPERM (1)); entered a mount namespace of its own`, exit 3). The root tests of the join (`tests/confine`, `scripts/ci/root-enter-confine-tests.sh`) pass. The plants `enter-userns-join-mount-only` and `enter-join-user-always` are caught; the plants `enter-ns-join-skipped`, `enter-overlay-join-as-tree`, `enter-confine-rule-on-a-passed-number` and `enter-ns-pts-unbound` follow the new code and are caught. A caller of another uid than the owner of the run's user namespace gets `EPERM` and the fallback, as before.

# T-672: `pod-enter`: a `/proc` for the namespace rung through a user namespace

**Source:** T-670 (a finding of its work).
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The namespace rung mounts a fresh `proc` on the `/proc` of the image (`ns_optional`). In a user namespace that the rung makes for a caller with no capabilities (T-670), the kernel refuses that mount with `EPERM`: a proc mount needs `CAP_SYS_ADMIN` over the user namespace that owns the PID namespace, and the rung makes no PID namespace. The child writes its one line and the payload runs with no `/proc`, as on the chroot rung. As root, the same rung gives a `/proc`.

## Premise

- Measured (kernel 6.18, uid 65534, no capabilities): in `unshare -Urm`, `mount -t proc p /mnt` fails ("permission denied"), and `mount --rbind /proc /mnt` works.
- Read: `crates/pod-enter/src/ns_optional.rs`.

## Approach

At `EPERM` of the proc mount in a user namespace, a recursive bind of the host's `/proc` on the `/proc` of the image (`MS_BIND | MS_REC`), then `nosuid`, `nodev` and `noexec` by a remount of the bind where the kernel takes it. The payload sees the host's processes, as on the rung as root (no PID namespace). A step of its own in the one line of a refusal. A live test as a caller with no capabilities (`/proc/self/status` reads); a plant.

## Prove

```sh
cargo test -p pod-enter --all-features
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-15, commit 889c63d9; the plants in the next commits. `pod-enter`: the module `ns_proc_bind`. In a user namespace of the rung, at `EPERM` of the fresh proc, the child binds the host's `/proc` on the `/proc` of the image with `MS_BIND | MS_REC` (`NS_PROC_BIND_STEP` 28), then remounts the bind with `MS_REMOUNT | MS_BIND | MS_NOSUID | MS_NODEV | MS_NOEXEC`, and `MS_RDONLY` where the host's proc is read-only (`NS_PROC_REMOUNT_STEP` 29). A refused remount detaches the bind. Each refusal writes one line that names the refused fresh proc and the step after it. Before the fork the entry checks the host's `/proc`: a proc (`PROC_SUPER_MAGIC`) whose `/proc/self` is the pid of the entry (`proc_of_this_pid_namespace`); else it writes one line and keeps no `/proc`. `pod_hostprobe::sys`: `MS_RDONLY`, `MS_REMOUNT`. What the bind exposes (C652): the processes of the PID namespace of the entry, as the fresh proc of the rung as root shows them (the rung has no PID namespace); the options of the host's proc (`hidepid`, `subset`) and the mounts under it (`binfmt_misc`, the masks of a container), which the kernel locks in the user namespace; each file checks the credentials of the payload, which hold no capability outside its user namespace. The bind is in the mount namespace of the rung, under `/` made recursively private. Tests: 4 unit tests of `ns_proc_bind`; `tests/userns.rs` (`a_caller_with_no_capabilities_enters_the_namespace_rung`) as uid 65534 with no capabilities (kernel 6.18): the image has `/proc`, the payload reads `/proc/self/status`, `/proc/self/mountinfo` shows `/proc` with `nosuid,nodev,noexec`, and no line says "runs with no /proc". With no bind the test failed (exit 8); with no remount it failed (exit 9). The plants `enter-userns-proc-not-bound`, `enter-userns-proc-no-remount` and `enter-proc-bind-foreign-pid-ns` are caught. The refused remount has no live test: no host here refuses it (C653).

# T-676: `pod-hostprobe`: the KVM leg is a yes only for a device that runs a guest of the build's architecture (PodUtils/podvm#407)

**Source:** PodUtils/podvm#407 (COORD-133 of podvm; PodUtils/podvm#401, PodUtils/podvm@T-1907).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

In an arm64 container on an x86_64 host, `podvm-aarch64 probe` says `kvm: yes`: QEMU user mode passes the open of `/dev/kvm` and its ioctls to the x86_64 kernel, which runs no aarch64 guest. The machine tier then chooses KVM and fails at the start of the guest. The ask: after the open, `KVM_CREATE_VM` (type 0), then an ioctl that only the KVM of the build's architecture answers (aarch64: `KVM_ARM_PREFERRED_TARGET` on the VM descriptor; x86_64: `KVM_GET_SUPPORTED_CPUID` on the system descriptor, where `E2BIG` also means yes); a no, with the reason "the device runs no guest of ARCH (QEMU user mode?)", where it fails with `ENOTTY` or `EINVAL`; both descriptors closed.

## Premise

- Read: PodUtils/podvm#407; `crates/pod-hostprobe/src/probes/machine.rs` (the leg opened `/dev/kvm` and closed it); the ioctl numbers of `include/uapi/linux/kvm.h`.
- Not measured: a device of KVM (this session has no `/dev/kvm`); an arm64 container on an x86_64 host. podvm's probe there proves it.

## Approach

`SYS_IOCTL` in `sys`; `probes/kvm.rs`: `KVM_GET_API_VERSION` (12), `KVM_CREATE_VM`, the question of the architecture, each descriptor closed; a pure function from the three answers to the verdict, with unit tests of each answer and of the request numbers; on another architecture the open alone answers, as before. A plant.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
```

## Done

2026-11-15, the commit of the change. `sys::SYS_IOCTL`, `sys::ENOTTY`; `probes/kvm.rs`: `runs_native_guest` (`KVM_GET_API_VERSION` 12, `KVM_CREATE_VM`, then `KVM_GET_SUPPORTED_CPUID` on x86_64 or `KVM_ARM_PREFERRED_TARGET` on aarch64; each descriptor closed) and `verdict`; on another architecture the open alone answers. The unit tests `the_requests_are_the_kernel_numbers` (0xAE00, 0xAE01, 0xC008AE05, 0x8020AEAF) and `a_device_of_another_architecture_is_a_no_with_the_reason`; `cargo test -p pod-hostprobe --all-features` passed, clippy clean. The plant `hostprobe-kvm-other-arch-yes` is caught. No device of KVM here: podvm's probe in an arm64 container proves the live answer.

# T-688: `pod-enter`: the device nodes of the host on the namespace rung through a user namespace (PodUtils/podvm#414)

**Source:** PodUtils/podvm#414 (COORD-135 of podvm; PodUtils/podvm@T-1912, PodUtils/podvm@T-1909).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

In a user namespace `mknod` is refused, so the fixups of `pod-rootfs` leave regular files at `/dev/null`, `/dev/zero`, `/dev/random` and `/dev/urandom`; a `/dev/urandom` there ends after 1 MiB (`FILLED_BYTES`). podvm measured it in its own foreground entry through a user namespace (its QA row `run.urandom.ns`): `head -c 2000000 /dev/urandom | wc -c` gave 1048576. podvm's foreground entry binds the four nodes of the host onto the tree itself; for `run -d` and `create` it has no mount namespace of its own before pod-enter's. The ask: on the namespace rung through a user namespace (steps 23 to 26), after the private remount of `/` and before the chroot, bind the host's character devices `/dev/null`, `/dev/zero`, `/dev/full`, `/dev/random`, `/dev/urandom` and `/dev/tty` onto the image's, each where the image has a regular file or nothing at that path (an empty file made as the mount point), never over a link or a directory; a refused bind writes one line, as the optional mounts do (`ns_optional`), and the rung goes on.

## Premise

- Read: PodUtils/podvm#414; `crates/pod-enter/src/ns_optional.rs`, `ns_proc_bind.rs` (T-672: a bind of the host's proc in the same form), `launch.rs`, `ns_user.rs`.
- Not measured here: the rung as a user with no capabilities (the tests of T-670 run as uid 65534).

## Approach

The paths and the checks of the image (regular file, missing, link, directory) before the fork, through the descriptor of the root, with `O_NOFOLLOW`; in the child, in the user-namespace form only, after the private remount: an empty file as the mount point where the path is missing, then a bind of each host device (`MS_BIND`, no `MS_REC`), then a remount with `nosuid` and `noexec`; a refused step writes one line and the rung goes on. Unit tests of the choice of each path; a live test as uid 65534 (`head -c 2000000 /dev/urandom | wc -c` gives 2000000, `/dev/null` is a character device); a plant for each guard (no bind over a link).

## Prove

```sh
cargo test -p pod-enter --all-features
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-15, commit 8b562b46; the plants in commit 022f3fe9. `pod-enter`: the module `ns_dev_bind`. With the user namespace of the rung (`ns_user::spawn_own`), the entry reads, before the fork, the kind of each of `DEVICES` (`/dev/null`, `/dev/zero`, `/dev/full`, `/dev/random`, `/dev/urandom`, `/dev/tty`) through the descriptor of the root with `O_NOFOLLOW` (`kind_of`, `choose`): a regular file, a missing path or a character device of the image takes the bind (C668); a link, a directory, another kind or an unreadable path takes one line; the host's node must be a character device. An image with no `/dev` directory, or a link there, takes one line (C670). In the child, after the optional mounts (`ns_optional::mount_each`) and before the chroot: an empty file as the mount point where the path is missing (`O_CREAT | O_EXCL | O_NOFOLLOW` through the descriptor of the image's `/dev`), the bind of the host's node (`MS_BIND`) onto `/proc/self/fd/N` of an `O_PATH | O_NOFOLLOW` descriptor that is a regular file or a character device (C669), then a remount with `MS_NOSUID | MS_NOEXEC` and no `MS_NODEV` (`MS_RDONLY` where the host's node is on a read-only mount); a refused remount removes the bind. Each refused step writes one line to the payload's standard error and the rung goes on (`NS_DEV_POINT_STEP` 30, `NS_DEV_BIND_STEP` 31, `NS_DEV_REMOUNT_STEP` 32 in `ns_setup_step`). The rung as root binds nothing. Tests: 8 unit tests of `ns_dev_bind` (also as uid 65534); `tests/userns.rs` (`a_caller_with_no_capabilities_gets_the_devices_of_the_host`) as uid 65534 with no capabilities (kernel 6.18), with an image `/dev` of regular files (`/dev/urandom` and `/dev/random` of 1 MiB), a missing `/dev/full` and `/dev/tty`, and a link at `/dev/zero`: `head -c 2000000 /dev/urandom | wc -c` and the same of `/dev/random` give 2000000, `/dev/null` and `/dev/tty` are character devices, a write to `/dev/full` fails with `ENOSPC`, `/proc/self/mountinfo` shows the bind of `/dev/urandom` with `nosuid` and `noexec` and no `nodev`, `/dev/zero` stays a link, and one line names it. With no bind the test failed (exit 3: the read of `/dev/urandom` ended at the file). The plants `enter-userns-dev-bind-over-link` (exit 7) and `enter-userns-dev-no-remount` (exit 8) are caught. The plants `enter-userns-not-tried`, `enter-userns-banner-twice`, `enter-userns-proc-not-bound` and `enter-overlay-falls-back` follow the new code and are caught. `cargo test -p pod-enter --all-features` (207 unit tests) and `sh scripts/ci/userns-tests.sh` passed. Not measured: a host with no `/proc` or with `/dev` mounted `nodev` (each device then gives one line).

# T-691: `pod-enter`: the root directory and the memfd move clear of the numbers of the passed descriptors (PodUtils/podvm#422)

**Source:** PodUtils/podvm#422 (COORD-138 of podvm; PodUtils/podvm@T-1914, PodUtils/podrunner#177).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podvm run -d` exited 125 with "a passed descriptor goes onto 17, the number of the root file system or of the memfd" when its parent held descriptors 3 to 15. `RootDir::open` takes the lowest free number, and `launch.rs` refused before the fork when a number in `plan.fds.pass` was the number of the root or of the exec memfd. podvm passes its memo on 17, so a root that opens on 17 refused the run. Each caller that passes a fixed number can meet it. The ask: move the root and the memfd above each passed number with `fcntl(F_DUPFD_CLOEXEC)`, as `clear_of_passes` does for the readiness pipe, and do not refuse; where a collision cannot be cleared, name what holds the number (its kind from `fstat`).

## Premise

- Read: PodUtils/podvm#422; `crates/pod-enter/src/launch.rs` (the refusal, `clear_of_passes`, the uses of `root.fd()` and of the memfd in the child).

## Approach

A module `pass_clear`: `keep` gives the descriptor of the caller, or a close-on-exec copy above each passed number that the parent closes after the fork (`Moved`); the child uses the copy for `fchdir`, the check of the chroot and `execveat`. A failed copy names the number and the kind of its file. `clear_of_passes` of the readiness pipe moves there too (`launch.rs` is at the limit of 500 lines). Unit tests of the move, of a descriptor with no collision and of the kinds; a plant that keeps the root on the passed number.

## Prove

```sh
cargo test -p pod-enter --all-features --lib pass_clear
```

## Done

2026-11-15, the commits of the change. `crates/pod-enter/src/pass_clear.rs`: `keep` moves the root and the memfd of the caller above each passed number (`F_DUPFD_CLOEXEC`) and `Moved` closes the copies in the parent after the fork; the child uses the copies (`fchdir`, the check of the chroot, `execveat`); a failed move names the number and the kind of its file (`fstat`). `clear_of_passes` of the readiness pipe moved there; `launch.rs` is 481 lines. The tests of `pass_clear::tests` (3) pass; the plant `enter-root-on-a-passed-number` is caught.

# T-713: `pod-enter`: the tests of `tests/userns.rs` race on `ETXTBSY` as a user with no root

**Source:** `ci.yml` run 43730534119 at `7ef7aab` (PodUtils/podcrates#179), the job `test`, the step "The namespace rung through a user namespace".
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

As a user with no root, `scripts/ci/userns-tests.sh` runs the three tests of `crates/pod-enter/tests/userns.rs` in parallel threads. A test that forks while another test writes its copy of busybox gives the child that write descriptor until its exec, and the exec of that copy then fails with `ETXTBSY`. Two tests failed in CI, so the gates of `v0.53.0` stopped. As root, each test runs again as uid 65534 with `--test-threads=1`, so a session as root did not see it.

## Premise

- Measured: the test binary at `7ef7aab`, run as uid 65534 with a static busybox, 60 times on 4 cores: 5 runs failed with `ETXTBSY`.

## Approach

One lock for the tests of the file: `as_nobody` holds it for the whole test, so no test forks while another writes its copy.

## Prove

```sh
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-15. With the lock, the same binary as uid 65534 failed 0 of 60 runs.

# T-738: `pod-enter`: bind the volumes of a plan on the namespace rung, also through a user namespace (PodUtils/podvm#440)

**Source:** PodUtils/podvm#440 (COORD-148 of podvm; PodUtils/podvm@T-1920, from PodUtils/podrunner#189).
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

A volume moves a podvm run off the namespace rung: the loader family serves it as a path rewrite, and a dynamic program that issues a raw `syscall` instruction (`uv`, `ruff`: `tempfile` through `rustix`) sees host paths and fails with `EACCES`. podvm binds each volume itself for a foreground `run` (its own user namespace has a mount namespace), but `run -d` and `create` enter through `pod-enter`'s user namespace (T-670 to T-672, T-688), where podvm has no mount namespace of its own.

## Premise

- Read: PodUtils/podvm#440. podvm's form is `PodUtils/podvm:crates/podvm/src/userns/host.rs` (`bind_volumes`, `locked_flags`) on its `main` at `1298b66a`.

## Approach

`Plan` takes the volumes: `(host, guest, read_only)` for each, in order. In the child of the namespace rung, after the private remount of `/`, the tmpfs and the device binds and before the `chroot`: open each guest path under the root with `openat2(RESOLVE_IN_ROOT | RESOLVE_NO_SYMLINKS)`, making each missing directory (or an empty file where the host side is a file); then `mount(host, /proc/self/fd/N, MS_BIND | MS_REC)`. A read-only volume is remounted `MS_REMOUNT | MS_BIND | MS_RDONLY` with the flags that a user namespace locks (read from the mount). A failed bind is a named refusal (a step of `ns_setup_step`); a guest path that crosses a symbolic link of the image is refused. Tests as root and as a user with no capabilities (`scripts/ci/userns-tests.sh`), with plants.

## Prove

```sh
cargo test -p pod-enter --all-features
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-16, commit 039dd7f5 and the plants in commit a9647c73; calls C720 to C722. `pod-enter`: `Plan::volumes: Vec<VolumeBind { host, guest, read_only }>` and the module `ns_volume`. Before the banner and the fork, the entry refuses by name a guest path that is not absolute and normal or is `/` (`volume_guest_parts`), a guest path of two volumes, a host path that is not absolute or does not exist, and more than `VOLUMES_MOST` (255) volumes; the chroot rung, the ladder and the entry with no chroot refuse a plan with a volume, and the fallback of the namespace rung to chroot refuses it too. In the child, after the device binds and before the chroot, as root and through a user namespace: the root opens by its path, each component of the guest path opens with `openat2(RESOLVE_IN_ROOT | RESOLVE_NO_SYMLINKS)` and is made where it is missing (a directory, or an empty file for a host side that is not a directory), then `mount(host, /proc/self/fd/N, MS_BIND | MS_REC)`; a read-only volume opens again through the bind and is remounted `MS_REMOUNT | MS_BIND | MS_RDONLY` with the flags of `fstatfs` of that mount (`volume_remount_flags`: `nosuid`, `nodev`, `noexec`, the atime flags, `nosymfollow`). The steps are `NS_VOLUME_POINT_STEP` 33, `NS_VOLUME_LINK_STEP` 34 ("the guest path of a volume crosses a symbolic link of the image"), `NS_VOLUME_BIND_STEP` 35 and `NS_VOLUME_REMOUNT_STEP` 36; a refused one is `Error::Runtime` with `HOST:GUEST[:ro]`, the step and the errno, with no fallback. A join binds no volume; a working directory in a volume resolves in its host side before the fork (`Maps::of_binds`). `pod-hostprobe`: `sys::fstatfs` (the `statfs` code moves to `sys/statfs.rs`), `MS_NOATIME`, `MS_NODIRATIME`, `MS_RELATIME`, `MS_NOSYMFOLLOW`, `ST_NOSYMFOLLOW`. `pod-testkit`: `nobody::again_over_a_flagged_tmpfs`. Tests: `ns_volume::tests` (the checks before the fork, the refusal of the chroot rung before the banner, the words of each step, the flags of the remount, the walk with no mount, the working directory in a volume); `tests/userns.rs` `the_namespace_rung_binds_the_volumes_of_a_plan` as root and as uid 65534 over a tmpfs with `nosuid,nodev,noexec,noatime`: a volume read and written (the host sees the write), a read-only volume (`EROFS`; its mount holds `ro` and the four flags), a guest path that the image does not hold (made), a file volume, a guest path through a link of the image (refused with the step), a host path that does not exist (refused before the banner). Here (root, kernel 6.18, static busybox): `cargo test -p pod-enter --all-features` and `sh scripts/ci/userns-tests.sh` pass. The plants `enter-volume-skipped`, `enter-volume-ro-writable`, `enter-volume-through-a-link` and `enter-volume-flags-dropped` are caught. Breaking, for the release notes: `pod_enter::Plan` has the new field `volumes`, and a plan built with a struct literal names it (`volumes: Vec::new()`). podvm: for `run -d` and `create`, fill `Plan::volumes` from `-v HOST:GUEST[:ro]` and stop the userland rewrite of those volumes on the namespace rung; keep its own binds of the foreground `run` or move them here; keep `unmount_under` before each removal of a tree (the binds are in the mount namespace of the payload, and the image keeps each mount point that the child made).

# T-744: `pod-hostprobe`: the row `chroot(/tmp) in unshare(NEWUSER+maps)`, the chroot of a driver with no root (PodUtils/podrunner#191)

**Source:** PodUtils/podrunner#191 (COORD-067 of podrunner; PodUtils/podrunner@T-283).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podrunner doctor` shows the rows `mount(tmpfs,/mnt) in clone(NEWNS)` and `chroot(/tmp)`. For a user with no root, both give `EPERM`, while a driver with namespaces (the namespace rung of `pod-enter`) can mount and chroot in its own user namespace. podrunner asks for a mount row and a chroot row in a user namespace with an ID map.

## Premise

- Read: PodUtils/podrunner#191. The mount row exists since `v0.52.0` (T-670): `mount(tmpfs,/tmp) in unshare(NEWUSER+maps,NEWNS)` (`pod_hostprobe::probes::USERNS_LEG`), with the maps written by the child itself in the sequence of `pod_hostprobe::userns::enter`.

## Approach

A census row `chroot(/tmp) in unshare(NEWUSER+maps)` (`USERNS_CHROOT`): the sequence of `userns::enter`, then `chroot(/tmp)`, in a child with no namespace flags, so a refusal of the user namespace is a denial with its errno. The schema of the report names it.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
sh scripts/plant-each.sh hostprobe-userns-chroot-no-userns
```

## Done

2026-11-16. `USERNS_CHROOT` and `p_userns_chroot` in `crates/pod-hostprobe`; `schemas/hostprobe-report.v1.schema.json` names the row; `tests/userns_leg.rs` runs both rows as uid 65534 and requires the chroot where the mount leg holds (both OK on this host). The plant `hostprobe-userns-chroot-no-userns` is caught.

2026-11-16, the fix of a missed plant: the plant ran `tests/userns_leg.rs` directly, and on the runner of `plants.yml` (Ubuntu 24.04, `kernel.apparmor_restrict_unprivileged_userns=1`) the test said `skipping` and passed (plants run 43797579278, shard 0: "MISSED hostprobe-userns-chroot-no-userns"). The plant now runs `scripts/ci/userns-tests.sh`, which turns the user namespaces on and fails on a skip, as the plant `hostprobe-userns-leg-no-user` of T-670 does. Here: `sh scripts/plant-each.sh hostprobe-userns-chroot-no-userns`: 1 caught.

# T-739: `pod-enter`: a rule of the confinement on a guest path of a volume is checked in the image, not in the volume

**Source:** T-738 (a finding of its work).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

On a rung with a chroot, `confine::compile` opens each path of the rules under the descriptor of the image before the fork (`Spec::compile_in`), and a path that does not exist is a refusal by name. The child opens each path again after its mounts and the chroot (`Compiled::open_paths`), so the rule holds the file that the payload sees. With the volumes of T-738, a rule on a guest path of a volume that the image does not hold (`-v /srv/data:/data` and a write rule on `/data`) is refused before the fork, though the child would bind it; and a rule on a path that the image holds is checked against the directory of the image under the mount point, not against the host side of the volume.

## Premise

- Read: `crates/pod-enter/src/confine.rs` (`compile`), `crates/pod-enter/src/ns_volume.rs` (`check_workdir`, which resolves a guest path in a volume through `Maps::of_binds`), the README of `pod-enter` ("a path that does not exist is a refusal by name before the fork").
- Not measured: a confined plan with a volume on the namespace rung.

## Approach

Where the plan has volumes, check each path of the rules through the table of the volumes (`Maps::of_binds`, the resolver of `abi::GuestRoot`): a path at or under the guest path of a volume resolves in its host side, each other path in the image; the child opens each path again after the binds, as now. A test on the namespace rung as root: a write rule on a volume that the image does not hold lets the payload write there, and a write outside the rules fails with `EACCES`.

## Prove

```sh
cargo test -p pod-enter --all-features
sh scripts/ci/userns-tests.sh
sh scripts/ci/root-enter-confine-tests.sh
```

## Done

2026-11-16, commit 2e9ec7e8; call C731. `pod-confine`: `Spec::compile_by(abi, open)`, a compile whose opener of the caller gives the descriptor of each path as the spec names it (or the errno of the refusal). `pod-enter`: where a plan has volumes, `confine::compile` opens each path of a rule through the walk of `Maps::of_binds` (`open_through`): a path at or under the guest path of a volume opens in its host side, each other path in the image, and a link of the image to a volume lands in the volume; a directory above a volume that the image does not hold (the child makes it) gets the root of the image for the check of the type; a path in neither the image nor a volume is `ENOENT`, refused by name before the banner. A plan with no volume keeps `compile_in`. The child is unchanged: it opens each path after the binds and the chroot (`Compiled::open_paths`), so a rule holds the root of the bind. Tests: `pod_confine` `the_opener_of_the_caller_resolves_each_path`; `confine::tests::a_rule_resolves_through_the_volumes` (a volume that the image does not hold, a path of the host side alone, a link of the image to a volume, a volume over a directory of the image, a made directory above a volume, `ENOENT` for a path in neither); `tests/userns.rs` `a_rule_of_the_confinement_holds_on_a_volume` as root and as uid 65534 over the flagged tmpfs: the payload reads a volume that the image does not hold under a read rule, writes a directory of the host side alone under a write rule, reads a volume under a rule on the made directory above it, and gets `EACCES` in the volume `/data` that no rule names and for a write outside the rules; a rule on `/nowhere` is refused before the banner. Here (root, kernel 6.18, Landlock, `PODVM_T486_BUSYBOX=/tmp/bbx/busybox`): `cargo test -p pod-enter -p pod-confine --all-features` (pod-enter 218 unit tests, pod-confine 38), `sh scripts/ci/userns-tests.sh` and `sh scripts/ci/root-enter-confine-tests.sh` pass. The plants `enter-confine-volume-in-the-image`, `enter-confine-volume-missing-accepted` and `enter-confine-volume-descriptors-kept` are caught (`sh scripts/plant-each.sh --group enter`: 23 caught, 0 missed or stale; `--apply`: 0 stale). Also fixed: `pass_clear::tests::the_kind_names_a_directory_and_a_pipe` read a closed low number that another test thread can take (a failure seen here); it reads a closed number over 900. Found: T-750 (the overlay root with an upper directory). For the release notes: podvm can now combine the rules of its confinement profile (`fs.read`, `fs.write`, `fs.execute`; `Plan::confine`) with `-v HOST:GUEST[:ro]` volumes (`Plan::volumes`) on the namespace rung, for `run -d` and `create`: a rule on a guest path of a volume (also one that the image does not hold, or a path under it that only the host side holds) is accepted and holds the volume; a rule that names no volume does not reach into it. No change of the API for podvm: `pod_confine::Spec::compile_by` is new.

# T-750: `pod-enter`: on an overlay root with an upper directory, the working directory and the paths of the rules are checked in the lower layer alone

**Source:** T-739 (a finding of its work).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The overlay root of the namespace rung (`Root::Overlay { lower, upper: Upper::Dir { upper, work } }`) enters through `launch` with `lower` as the root. Before the fork, the check of the working directory (`ns_volume::check_workdir`) walks `lower.path`, and the compile of the confinement opens each path of a rule under the descriptor of `lower` (`compile_in`, or the walk of T-739 with volumes). An upper directory of the caller holds files: podvm completes the root into it (`pod_rootfs::complete` with `Settings::upper`, T-567), and a run of a container keeps its writes there for the next run. A `-w` or a rule on a path that only the upper layer holds is refused before the fork, though the payload sees it after the mount of the overlay. A path that the upper layer removes (a whiteout) passes the check, and the child then refuses it.

## Premise

- Read: `crates/pod-enter/src/ns_overlay.rs` (`namespace_root_entry`: `spawn_own(lower, ..)`), `crates/pod-enter/src/launch.rs` (`check_workdir`, `confine::compile` with `root`), `crates/pod-enter/src/confine.rs` (`open_through`).
- Not measured: a confined run, or a run with `-w`, on an overlay root whose upper directory holds the path.

## Approach

A `GuestRoot` of two layers for the checks before the fork: each component reads the upper directory first (a whiteout, a character device 0:0, is a missing entry; a directory with `trusted.overlay.opaque` or `user.overlay.opaque` hides the lower one), then the lower one; the volumes stay above both. `check_workdir` and `confine::compile` (through `compile_by`) take it where the root is an overlay with an upper directory; `Upper::Tmpfs` keeps the lower layer, as its upper layer starts empty. Tests on the overlay root as root (`tests/confine/overlay.rs`): a `-w` and a write rule on a directory that only the upper layer holds pass, and a rule on a path that a whiteout removes is refused before the banner; a plant for each.

## Prove

```sh
cargo test -p pod-enter --all-features
sh scripts/ci/root-enter-confine-tests.sh
```

## Done

2026-11-16, commits d539fc08, ee3794c9, 1cba940a (local branch `fix750`);
call C738. Found: T-755.

- Cause: `launch::spawn_with` enters an overlay root with the lower
  directory as its root, and the two checks before the fork
  (`ns_volume::check_workdir` and `confine::compile`) read that root
  alone; the upper directory of `Upper::Dir` reached only the options of
  the mount.
- Fix: `ns_upper::View`, a `GuestRoot` of the volumes over the two layers:
  each component reads the upper directory first (a character device 0:0
  is a missing entry; `trusted.overlay.opaque` or `user.overlay.opaque`
  set to `y` hides the lower directory, as `pod-rootfs` reads a root of
  two layers), then the lower one; a volume hides both. `GuestRoot::hidden`
  (default `false`) tells `abi::walk_in` that a host path that exists is
  missing in the guest view. `check_workdir` and `confine::compile` (through
  `compile_by` and `open_through`, now generic) take the view where the plan
  has volumes or the root has an upper directory; a refused working
  directory names the upper layer. The upper directory comes from
  `NsEntry::upper`: `OverlayMount::upper_dir` for an own entry, and
  `Root::upper_dir` for a join (`NsEntry::Join` carries it). `Upper::Tmpfs`
  keeps the lower layer. `pod-extract` writes no whiteout into a tree (it
  applies the `.wh.` entries of a layer by removal); the upper directory
  holds the whiteouts of overlayfs (a character device 0:0), which the
  view reads.
- Tests: `ns_upper::tests` (an upper directory alone, a merged directory,
  a whiteout of a file and of a directory, an opaque directory, a file of
  the upper layer over a directory, a link of the upper layer, a volume
  over both layers, the working directory and its refusal, the opener of
  a rule); `tests/userns.rs`
  `the_checks_read_the_upper_layer_of_an_overlay_root` (`tests/userns/upper.rs`)
  as root and as uid 65534 over the flagged tmpfs, under the lock of T-713:
  `-w` on a directory of the upper layer alone runs there; a write rule on
  it is accepted and holds (the write lands in the upper directory, and a
  write outside the rules fails); `-w` and a rule on a path that a whiteout
  removes are refused by name before the banner; a volume over a directory
  of the upper layer wins for `-w` and a rule; a joined exec takes `-w` of
  the upper layer alone. Here (root, kernel 6.18, Landlock,
  `PODVM_T486_BUSYBOX=/tmp/bbx/busybox`): `cargo test -p pod-enter
  --all-features` (222 unit tests), `sh scripts/ci/userns-tests.sh` and
  `sh scripts/ci/root-enter-confine-tests.sh` pass.
- Plants (group `enter`): `enter-upper-workdir-in-the-lower`,
  `enter-upper-rule-in-the-lower`, `enter-upper-join-in-the-lower` (the
  live test), `enter-upper-hidden-read`, `enter-upper-volume-under-the-layers`,
  `enter-upper-whiteout-read`, `enter-upper-opaque-read` (the unit tests).
  The patches of `enter-ns-join-skipped`, `enter-overlay-join-as-tree`,
  `enter-confine-volume-in-the-image` and
  `enter-confine-volume-missing-accepted` follow the change of the code.
  `sh scripts/plant-each.sh --group enter`: 30 caught, 0 missed or stale; `--apply`: 0 stale.
- For the release notes: on the overlay root with an upper directory of
  the caller (`Root::Overlay { upper: Upper::Dir { .. } }`), podvm's `-w`
  and the paths of its confinement profile are checked before the fork in
  the view of the payload: a directory or a file that only the upper
  directory holds (a write of an earlier run, or `pod_rootfs::complete`
  with `Settings::upper`) is accepted, a path that a whiteout or an opaque
  directory of the upper directory removes is refused by name before the
  fork (it was refused by the child), and a volume still hides both
  layers. Also for `spawn_joined_root`. No change of the API for podvm:
  `abi::GuestRoot` has the new method `hidden` (a default; an
  implementation of a caller builds as before).

# T-755: `pod-enter`: the opaque attribute that overlayfs reads on an overlay root in a user namespace is not measured

**Source:** T-750 (a finding of its work).
**Category:** measurement
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The check before the fork (`ns_upper::View`, T-750) takes a directory of
the upper layer with `trusted.overlay.opaque` or `user.overlay.opaque` set
to `y` as opaque, as `pod-rootfs` reads a root of two layers. The overlay
mount of the namespace rung has no `userxattr` option, so overlayfs reads
`trusted.overlay.opaque` alone. A caller with no capabilities mounts the
overlay in a user namespace (`ns_user`), where `trusted.` attributes need
`CAP_SYS_ADMIN` in the first user namespace: there overlayfs can read no
opaque attribute. Where the check and the kernel disagree, a path that the
payload sees is refused before the fork (a false refusal, never a false
pass).

## Premise

- Read: `crates/pod-enter/src/ns_overlay.rs` (`overlay_options`: no
  `userxattr`), `crates/pod-rootfs/src/write/layers.rs` (`OPAQUE`).
- Not measured: which attribute overlayfs reads, and whether it makes an
  opaque directory, in a user namespace with no `userxattr` (kernel 6.18).

## Approach

Measure, as root and as uid 65534 through the rung: a directory of the
upper layer with each attribute over a lower directory with a file, and
what the payload sees. Then make the check read what the mount reads (the
mount as root: `trusted.`; in a user namespace: `user.` with a `userxattr`
mount, or none), or give the mount `userxattr` in a user namespace. A test
for each case.

## Prove

```sh
cargo test -p pod-enter --all-features
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-16. Measured on kernel 6.18 (python, `setxattr`, `mount -t overlay`
as root and as uid 65534 in `unshare -Urm`): a mount of a host root with no
`userxattr` reads `trusted.overlay.opaque` alone; a mount with `userxattr`
reads `user.overlay.opaque` alone; a mount in a user namespace with no
`userxattr` reads neither (a `trusted.` mark that root set does not hide the
lower directory). Call C765. The overlay of the rung in a user namespace
has `userxattr` (`ns_overlay::USERXATTR`; `OverlayMount::userxattr`: the
namespace of the rung, or a caller that is uid 0 of a user namespace that
is not the initial one); a kernel that refuses the option with `EINVAL`
gets the mount with no such option. The check before the fork reads the one
attribute that the mount reads (`ns_upper::UpperDir`, `NsEntry::upper`; a
join reads the namespace of the run). Tests: `ns_upper::tests` (the mark of
`user.` makes no opaque directory on a mount of a host root), and
`tests/userns/upper.rs`, as root and as uid 65534: a payload on an overlay
root does not see a file of the image under an opaque directory of the
upper layer, and a rule on that path is refused before the fork. Plants
`enter-overlay-no-userxattr`, `enter-view-reads-both-opaque`.

2026-11-16: the plant `enter-overlay-no-userxattr` was missed in `plants.yml`
(runs 43894085749 and 43905557327, shard 5): the kernel of the Ubuntu
runner reads an opaque directory of an overlay in a user namespace, and
shows `userxattr` in `/proc/self/mountinfo`, with no such option, so the
planted defect has no effect there. The choice of the options is now one
function, `OverlayMount::attempts` (with `userxattr` first in a user
namespace, then the plain options; a host root: the plain options alone),
with the unit test `the_mount_in_a_user_namespace_tries_userxattr_first`;
the plant patches it and the unit test catches it on each kernel. The live
test also reads the option in the mountinfo of the payload, which holds on
a kernel with no patch of its own.

# T-758: `pod-hostprobe`: `chroot_usable` takes the row of the leg through a user namespace as the caller's chroot (PodUtils/podvm#443)

**Source:** PodUtils/podvm#443 (COORD-150 of podvm; PodUtils/podvm@T-1921).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm: "`probes::chroot_usable` takes each row whose name starts with
`chroot(`. On a host that refuses `chroot` to the caller (`chroot(/tmp)` =
EPERM) but opens a user namespace, the leg passes, so `chroot_usable` is
true." As uid 1000, `podvm exec` of a stopped run took the chroot sequence
and exited 125 with "chroot into the rootfs failed with EPERM"; each other
caller of `chroot_usable` in podvm got the same wrong answer. The row
`USERNS_CHROOT` of T-744 (`v0.59.0`) starts with `chroot(`.

## Premise

- Read: PodUtils/podvm#443; `crates/pod-hostprobe/src/probes/access.rs`
  (`chroot_usable`); the rows of `crates/pod-hostprobe/src/probes.rs`.
- Not measured: the host of podvm; the defect is in the match of the name.

## Approach

`chroot_usable` reads the row of the caller's own chroot alone, by the new
constant `probes::CHROOT`. A caller that wants the leg reads
`USERNS_CHROOT` by name. A test with the leg `Ok` and the caller's row
denied expects false.

## Prove

```sh
cargo test -p pod-hostprobe --all-features --lib -- probes::tests::only_an_ok_chroot_promises_entry --exact
sh scripts/plant-each.sh hostprobe-chroot-usable-takes-the-leg
```

## Done

2026-11-16. `probes::CHROOT` (`chroot(/tmp)`) and `chroot_usable` that
matches it alone. `only_an_ok_chroot_promises_entry` adds the leg: the leg
`Ok` with the caller's row denied, and the leg alone, give false; both `Ok`
give true. Here: `cargo test -p pod-hostprobe --all-features --lib` (174
unit tests). The plant `hostprobe-chroot-usable-takes-the-leg` is caught.
podvm removes its shadow of the function (PodUtils/podvm@T-1921) at the tag
that carries it, `v0.61.0`.

# T-786: `pod-enter`: the ids inside the user namespace of the namespace rung, so that a payload runs as the user of its image (PodUtils/podvm#447)

**Source:** PodUtils/podvm#447 (COORD-154 of podvm; PodUtils/podvm@T-1927; PodUtils/podrunner#196).
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm: "pod-enter's entry through a user namespace (`ns_user.rs`,
`pod_hostprobe::userns::Maps`) maps the effective ids of the caller to 0
(`map_line(id)` writes `0 <id> 1`). So the payload of `podvm run -d` of a
user with no root is root of a one-uid namespace, also where the image
names a `USER`, and docker runs the image's `USER` by default." podrunner's
runner image has `USER runner` (uid 1001); as root the official runner
refuses to run, GNU tar fails at each chown to an id that is not mapped,
and npm 6 runs its scripts as `nobody`. The ask: "A field of `Plan` (or of
the entry through a user namespace) that names the ids inside the
namespace, with 0 as the default. For example `Plan::userns_ids:
Option<(u32, u32)>`, which writes `<uid> <caller-uid> 1` and `<gid>
<caller-gid> 1`." The probe legs (`USERNS_LEG`, `USERNS_CHROOT`) keep the
map to 0.

## Premise

- Read: PodUtils/podvm#447.
- Not measured: the rung with an inside id that is not 0.

## Approach

`Plan` gets the inside ids (default 0, so each caller keeps the map of
now); the entry through a user namespace writes the one-line maps with
them. The process that makes the namespace keeps each capability in it
whatever its inside id, so the mounts of the rung stay as they are; the
`execve` of the payload with a uid that is not 0 drops the capabilities.
A test of the namespace rung as uid 65534: a payload with the inside ids
1001:1001 sees `id -u` 1001, the files of the tree as owned by 1001, and
no capability; the default stays 0.

## Prove

```sh
cargo test -p pod-enter --all-features
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-16, commit 518ce97. `Plan::userns_ids: Option<(u32, u32)>`
(`None` is 0): on the namespace rung through a user namespace of its own
the maps are `<uid> <caller-uid> 1` and `<gid> <caller-gid> 1`
(`pod_hostprobe::userns::map_line(inside, id)`, `Maps::with_inside`,
`Maps::of_caller_inside`); the probe legs keep `Maps::of_caller`, the map
to 0. `u32::MAX` is refused before the fork. Checked for uid 0: the child
sets no ids and calls no `setuid`; the mounts, the device binds, the
volumes, the UTS namespace and the check of the working directory run
with the capabilities of the namespace, the same for each id inside; the
chown of the root of an overlay sets the caller's ids or keeps them
(C758); the `HOME=/root` of `Plan::env_for` is the caller's to replace
(C758); a join keeps the map of the run, and a root caller keeps its ids
(C757, T-787). Tests: `cargo test -p pod-enter --all-features` (223 unit
tests, 7 tests of `tests/userns.rs`), `cargo test -p pod-hostprobe
--all-features` (175 unit tests); `sh scripts/ci/userns-tests.sh` as root
(uid 65534 in the test) passed with no skip: with 1001:1001 the payload
sees `id -u` and `id -g` 1001, the maps, a file of the caller as
1001:1001, a file in `/tmp` as 1001, the host name, `CapEff` and `CapPrm`
0; with no ids it is 0 with its capabilities; an exec that joins the run
is 1001 with no capability. The plant `enter-userns-ids-ignored` is
caught (`left: Ok(21)`); the plants `enter-userns-banner-twice` and
`enter-userns-not-tried` follow the new lines.

# T-787: `pod-enter`: the ids of the plan for a caller that makes the namespace rung with no user namespace (root)

**Source:** T-786, a finding (`docs/decisions.md`, C757); PodUtils/podvm#452 (COORD-159 of podvm; PodUtils/podvm@T-1927).
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`Plan::userns_ids` names the ids of the payload inside the user namespace
of the namespace rung. A caller with `CAP_SYS_ADMIN` (root) makes the
mount namespace with no user namespace (`crates/pod-enter/src/ns_user.rs`,
`spawn_own`), so the ids of the plan do nothing there: the payload of an
image with `USER runner` runs as root, where docker runs it as the user
of the image. The chroot rung has the same gap.

## Premise

- Read: `crates/pod-enter/src/ns_user.rs`, `crates/pod-enter/src/launch.rs`
  (the child sets no ids before the `execve`).
- Not measured: a root caller of podvm with an image that names a `USER`.
- PodUtils/podvm#452 (2026-11-16): "A foreground `podvm run` of a user
  with no root enters a user, a PID and a UTS namespace of podvm's own at
  the start of `main` [...] There it maps the caller to 0, before it knows
  the image. Then it spawns the payload through pod-enter from inside that
  namespace, as uid 0. With `Plan::userns_ids = Some((1001, 1001))`,
  pod-enter sees a root caller and changes nothing." Measured by podvm as
  uid 1000: `podvm run --rm --user 1001 IMAGE cat /proc/self/uid_map`
  gives `0 1000 1`; `run -d` gives `1001 1000 1`. The ask: "Where
  `Plan::userns_ids` is `Some((uid, gid))` and the caller is uid 0 of a
  user namespace that is not the initial one, the child opens a nested user
  namespace before the exec: `unshare(CLONE_NEWUSER)`; `deny` into
  `setgroups`; `uid_map` `UID 0 1` and `gid_map` `GID 0 1` [...] A host root
  (the initial namespace) keeps T-787's behaviour. Alternatively, name a
  better way, for example a pre-exec hook of the plan."

## Approach

Where the rung (or the chroot rung) has no user namespace and the plan
names ids, the child calls `setgroups(0, NULL)`, `setresgid` and
`setresuid` with the ids of the plan after the mounts and the root change,
before the confinement and the exec; a refused call stops the payload with
its step. A tree that root extracted keeps the owners of the image, so the
ids of the plan are the ids of the image.

The first case to build is podvm's (PodUtils/podvm#452): a caller that is
uid 0 of a user namespace that is not the initial one (its
`/proc/self/uid_map` is not `0 0 4294967295`). There, after the mounts of
the rung and the root change, the child opens a nested user namespace
(`unshare(CLONE_NEWUSER)`, `deny` into `setgroups`, `uid_map` `UID 0 1`,
`gid_map` `GID 0 1`), then the confinement and the exec. A host root keeps
the behaviour of now until a consumer asks for `setresuid`.

## Prove

```sh
cargo test -p pod-enter --all-features
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-16, commits ec12b6f and 3326c56. podvm's case (PodUtils/podvm#452):
where `Plan::userns_ids` is `Some`, the effective uid is 0 and
`/proc/self/uid_map` is not one line `0 0 4294967295`
(`pod_hostprobe::userns::is_initial_map`, read before the fork; a map that
cannot be read is a refusal), the child opens a nested user namespace
(`unshare(CLONE_NEWUSER)`, `deny` into `setgroups`, `<uid> 0 1`,
`<gid> 0 1`, the sequence of `pod_hostprobe::userns`). The step comes
after each mount of the rung, the volumes and the host name, and before
the root change, the confinement and the exec: the maps go through
`/proc/self` of the root of the caller, and the chroot needs only
`CAP_SYS_CHROOT` in the nested namespace. Each entry with a chroot takes
it (the namespace rung, the chroot rung, the ladder); a join, the entry
with no chroot and the rung through a user namespace of its own do not.
A refused step has its own byte (`NS_NESTED_USER_STEP` 37 to
`NS_NESTED_GID_MAP_STEP` 40) and is `Error::Runtime` with the ids, the
call and the errno: no fallback to chroot as 0 (C759, C760). A host root
keeps the ids of the caller: T-791 holds it. Tests:
`cargo test -p pod-enter --all-features` (227 unit tests, 4 new; 8 tests
of `tests/userns.rs`, 1 new), `cargo test -p pod-hostprobe --all-features`
(176 unit tests, 1 new); `sh scripts/ci/userns-tests.sh` as root passed
with no skip. The new test (`crates/pod-enter/tests/userns/nested.rs`)
starts again as uid 0 of a user namespace over uid 65534
(`pod_testkit::nobody::again_as_root_of_a_user_namespace`), and also
passed as uid 65534: with 1001:1001 the payload sees `id -u` and `id -g`
1001, the maps `1001 0 1`, a file of the caller as 1001:1001, a file in
`/tmp` as 1001, the host name, `CapEff` and `CapPrm` 0; the chroot rung
gives 1001; a joined exec is 1001 with no capability; with no ids it is
0; with `max_user_namespaces` 0 the entry names `unshare(CLONE_NEWUSER)`
and `ENOSPC` and does not fall back; as a host root the payload with the
ids stays 0. The plant `enter-userns-nested-ids-ignored` is caught
(`left: Ok(61)`); `sh scripts/plant-each.sh --apply` gives 0 stale.

# T-791: `pod-enter`: the ids of the plan for a host root (a change of ids with no user namespace)

**Source:** T-787, a finding (`docs/decisions.md`, C760).
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`Plan::userns_ids` names the ids of the payload. A caller that is uid 0
of a user namespace that is not the initial one gets them through a nested
user namespace (T-787). A host root (uid 0 of the initial user namespace)
makes the mount namespace with no user namespace, and the child sets no
ids: the payload of an image with `USER runner` runs as root of the host,
where docker runs it as the user of the image. No consumer runs as a host
root with ids now: podvm's foreground run as root enters no user
namespace of its own, and asked only for the nested case
(PodUtils/podvm#452).

## Premise

- Read: `crates/pod-enter/src/ns_user.rs` (`nested_for`: the ids apply
  only where the map is not the initial one),
  `crates/pod-enter/src/launch.rs` (the child sets no ids before the
  `execve`).
- Not measured: a host root of a consumer with an image that names a
  `USER`.

## Approach

Where the caller is a host root and the plan names ids, the child calls
`setgroups(0, NULL)`, `setresgid` and `setresuid` with the ids of the plan.
The `chroot` needs `CAP_SYS_CHROOT`, which `setresuid` to a uid that is
not 0 removes: the change of ids comes after the `chroot`, the `chdir` and
the landing check, before the confinement and the exec. A refused call stops the
payload with a step of its own. A tree that root extracted keeps the
owners of the image, so the ids of the plan are the ids of the image. A
test as root: the payload with 1001:1001 sees `id -u` 1001 and `CapEff` 0.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Start condition

A consumer asks for the ids of the plan for a host root.

# T-800: `pod-services`: the host of the virtio-win guest tools, fedorapeople.org (PodUtils/podvm#456)

**Source:** PodUtils/podvm#456 (COORD-163 of podvm, PodUtils/podvm@T-1868).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm: "podvm PodUtils/podvm@T-1868 adds the virtio-win guest tools to the install of a
full Windows guest. The catalog pins `virtio-win-0.1.302.iso` from
`https://fedorapeople.org/groups/virt/virtio-win/direct-downloads/`
(877 373 440 bytes, with a pinned sha256). [...] The ask: list
`fedorapeople.org` in `pod-services`, with its owner and its use (a
download of pinned guest media)." podvm's test
`hosts_tests::each_host_that_podvm_names_is_in_pod_services` keeps the
host in its list `WAITING` until a tag of podcrates lists it.

## Premise

- Read: PodUtils/podvm#456; `crates/pod-services/services/microsoft-windows-eval.toml`
  (a guest ISO with a watch of its primary volume descriptor).
- Measured (2026-11-16, from this session): a HEAD of
  `archive-virtio/virtio-win-0.1.302-1/virtio-win-0.1.302.iso` answers 200
  with 877 373 440 bytes; the primary volume descriptor (a range read of
  sector 16) has the volume id `virtio-win-0.1.302`.
- Not measured: the path that podvm's catalog names under
  `direct-downloads/` (podvm's main does not hold PodUtils/podvm@T-1868 yet); the file of
  `archive-virtio/` is the one of that name and size.

## Approach

A service `fedora-virtio-win` (`guest-image`, the Fedora project) with
the endpoint of the ISO, its sha256 and its length, and the watch of
`microsoft-windows-eval`: the length and the SHA-256 of the primary volume
descriptor by a range, so that a new master of the ISO fails the watch
with no daily read of 837 MiB.

## Prove

```sh
cargo test -p pod-services --all-features --test podvm
```

## Done

2026-11-16, the commit of the change. `crates/pod-services/services/fedora-virtio-win.toml`:
the endpoint `iso` on `fedorapeople.org`, the facts `iso-sha256`
(`303f7ae4...`, measured from a GET of the whole file, 877 373 440 bytes), `iso-bytes` (877 373 440), and
the primary volume descriptor that the watch reads (`pvd-sha256`,
`volume-id` `virtio-win-0.1.302`). The test of the guest images lists the
service. podvm compares the sha256 with its catalog when it takes the tag;
a path under `direct-downloads/` other than `archive-virtio/` names the
same file only where its sha256 agrees.

# T-804: `pod-qga` has no `LICENSE` beside its manifest; a check of each crate that cargo packs (PodUtils/podvm#456)

**Source:** PodUtils/podvm#456 (COORD-163 of podvm, its second ask).
**Category:** defect
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm: "`crates/pod-qga` at `v0.63.0` has no `LICENSE` file, where
`pod-guest` and the other crates have one. podvm's licence inventory of a
release (`podvm-release-licenses`) found no text for `pod-qga 0.63.0` and
stopped the nightly trial 43906889533." No check of podcrates held the
file: a new crate could ship with none.

## Premise

- Read: PodUtils/podvm#456; each directory of `crates/` and `examples/`:
  `pod-qga` and the new `pod-tor` have no `LICENSE`; the two probes of
  `examples/` have `publish = false`.
- Read: `scripts/check-publish-order.py` reads each crate of `cargo
  metadata` and knows which one cargo packs.

## Approach

`LICENSE` (the 0BSD text of the root) in `pod-qga` and `pod-tor`.
`check-publish-order.py`, which `ci.yml` runs on each push, fails for a
crate that cargo packs with no `LICENSE` beside its manifest; its
self-test has the cases.

## Prove

```sh
python3 -I scripts/check-publish-order.py --self-test
python3 -I scripts/check-publish-order.py
```

## Done

2026-11-16, the commit of the change. `crates/pod-qga/LICENSE` and
`crates/pod-tor/LICENSE`; `scripts/check-publish-order.py` checks each
packed crate (`licence_faults`), with three cases in its self-test. With
the file of `pod-qga` removed it fails with "pod-qga: no LICENSE beside
.../crates/pod-qga/Cargo.toml". podvm can drop its fall back to the text
of the root for this crate when it takes the tag after `v0.64.0`.

# T-806: `pod-enter`: a PID namespace with its own `/proc` on the namespace rung, which a join enters (PodUtils/podvm#457)

**Source:** PodUtils/podvm#457 (COORD-164 of podvm, PodUtils/podvm@T-1930; PodUtils/podrunner#200).
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podrunner's QA (PodUtils/podrunner#200) ran `podvm run -d` of a user with
no root on the namespace rung: a step of a job can list each process of
the host with `ps`, end a `sleep` of the same user with `kill`, and end the
podrunner that started the unit with `pkill`. The entry of `pod-enter`
makes a user namespace and a mount namespace, and no PID namespace
(`crates/pod-enter/src/entry.rs`: "No PID or network namespace: the banner
says so"); in a user namespace of the rung the kernel refuses a fresh
`proc` with `EPERM`, as the PID namespace belongs to the user namespace of
the host, so the child binds the host's `/proc` (`ns_optional.rs`,
`ns_proc_bind.rs`), which shows the processes of the host.

## Premise

- Read: PodUtils/podvm#457; `entry.rs`, `ns_optional.rs`,
  `ns_proc_bind.rs`, `ns_join.rs` (the join of a run).
- Read: a `proc` mount needs a PID namespace that the user namespace of
  the mount owns: `CLONE_NEWPID` in the user namespace of the rung, then a
  fork, gives the first child pid 1 of a namespace whose `proc` mounts.
- Not measured: the rung with `CLONE_NEWPID` on the kernels of the labs.

## Approach

`Plan::pid_namespace: bool` for the namespace rung: the child makes
`CLONE_NEWPID` in its user namespace before it forks the payload; the
payload's parent in the namespace is a small init that reaps each child
and gives each signal to the payload (or the payload is pid 1, where the
plan asks for no init); the child mounts a fresh `proc` on the `/proc` of
the root in place of the bind of the host's `/proc`. The `Child` of the
caller keeps the host pid of the payload, so `pod-supervise` records host
pids as now. The banner names the PID namespace. The join of a run
(`ns_join`) enters it: `setns` of `/proc/PID/ns/pid_for_children`, then a
fork, so `exec` lands in it. Tests (the user namespace leg of
`tests/userns.rs`): the payload is pid 1 or the child of the init, `ps`
in it lists the processes of the run alone, a `kill` of a pid of the host
fails with `ESRCH`, the `/proc` is a `proc` of the new namespace, a join
lands in the namespace, and the end of the init ends each process of it.

## Prove

```sh
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-16. `Plan::pid_namespace` (`ns_pid`): the namespace rung clones its
child with `CLONE_NEWPID`, and with `CLONE_NEWUSER` where the rung makes a
user namespace (`pod_hostprobe::userns::write_maps` maps it with no second
`unshare`); `EPERM` of the clone calls for the form with a user namespace.
The child mounts a fresh `proc` of the namespace and stays as its init:
the payload is pid 2, the init gives it each signal of `PID_FORWARDED`
that a process sent (not a signal of the terminal), reaps each orphan and
exits with the code of the payload. The `Child` is the host pid of the
init, not of the payload (C769): a SIGTERM of `pod-supervise` or of the
waiter reaches the payload, and a SIGKILL ends the namespace. A join of a
run in a PID namespace adds `CLONE_NEWPID` to its one `setns` call
(`other_namespace`, steps 43 and 44) and forks the payload of the exec into
it under a relay with the same loop. Each other entry refuses the plan,
and the rung does not fall back to chroot with it. Tests: three live
tests in `tests/userns/pid.rs` (pid 2, a fresh proc, no host pid, 6
processes at most; a SIGTERM to the init gives 143, a SIGKILL ends a
process in the background; a join sees `/proc/2` of the run and its own
pid there), as root and as uid 65534, each failing with
`pid_namespace: false`; unit tests in `src/ns_pid/tests.rs` and
`src/ns_join/tests.rs`; five plants `enter-pid-*`.

# T-811: `pod-enter`: the init of a PID namespace keeps the descriptors of the caller, so `run -d` never returns (PodUtils/podvm#460)

**Source:** PodUtils/podvm#460 (COORD-167 of podvm, PodUtils/podvm@T-1930); a defect of T-806.
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm took `v0.65.0` with `pid_namespace: true` for `run -d`: the
isolation holds, but `podvm run -d` never returns. The launcher of
`pod-supervise` reads its ready pipe to the end of file; the write end has
close-on-exec, which an exec drops. The init of the PID namespace (T-806)
is a fork with no exec, so it keeps each descriptor of the caller, the
ready pipe too, until the payload ends. The relay of a join is the same.

## Premise

- Read: PodUtils/podvm#460; `Pid::split` in `crates/pod-enter/src/ns_pid.rs`
  (the init closed the write end of the readiness pipe, the root and the
  memfd alone).
- Read: `close_range(2)` (Linux 5.9) closes a range in one call.

## Approach

The init and the relay close each descriptor, from 0 up, before their
loop: they read and write none (`sys::close_from` of `pod-hostprobe`:
`close_range`, else a close of each number). A live test: a caller that
waits for the end of file of a pipe with close-on-exec returns while the
payload runs, for the run and for a join; a plant.

## Prove

```sh
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-17. `Pid::split` calls `sys::close_from(0)` in the init and in the
relay before the loop (`close_range(0, ~0, 0)`, else a close of each
number up to 65536, `crates/pod-hostprobe/src/sys/raw.rs`). Test:
`the_init_of_a_pid_namespace_keeps_no_descriptor_of_the_caller` of
`tests/userns.rs` (`pid::keeps_no_descriptor`): the end of file of a pipe
with close-on-exec comes within 5 s while the payload of the run and the
exec of a join run, as root and as uid 65534. Plant
`enter-pid-init-keeps-fds`.

# T-846: `pod-rootfs`: the source fixup reads the URLs of comment lines, so it probes `help.ubuntu.com` (PodUtils/podvm#463)

**Source:** PodUtils/podvm#463 (COORD-170 of podvm, PodUtils/podvm@T-1931, PodUtils/podrunner#202).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod_rootfs::sources::rewrite` finds each `http://` in the whole text of a
source file, comment lines too. Line 2 of the `ubuntu.sources` of
`ubuntu:24.04` is a comment with `http://help.ubuntu.com/...`, so the fixup
asks the probe about `help.ubuntu.com`: a request that the payload never
makes, through the caller's proxy. The rewrite also changes the URL of
the comment.

## Premise

- Read: PodUtils/podvm#463 (measured: three `CONNECT`s through
  `HTTPS_PROXY`, `help.ubuntu.com` the first); `crates/pod-rootfs/src/sources.rs`.
- Read: deb822 (`sources.list(5)`): a field that continues starts with a
  blank; a stanza ends at an empty line; `#` starts a comment line.

## Approach

The fixup reads a URL only on a line that the package manager reads: not
on a line whose first character that is not blank is `#`, and in a
`*.sources` file only in the field `URIs` (its first line or a line that
continues it). A test with the `ubuntu.sources` text of 24.04; a plant.

## Prove

```sh
cargo test -p pod-rootfs --all-features
```

## Done

2026-11-17, 1e42a7c: `sources::rewrite` takes `deb822` (the path ends with
`.sources`) and reads each line by `read`: a line whose first character
that is not blank is `#` is not read; in deb822, only the field `URIs`,
its first line or a line that continues it (a stanza ends at an empty
line). Test: `a_comment_and_a_field_that_is_not_uris_are_not_read`, with
the `ubuntu.sources` of 24.04 (the probe asks about `archive.ubuntu.com`
and `security.ubuntu.com` alone, and the comment stays as it was) and a
one-line file with a comment line after blanks. Plant
`rootfs-source-comment-read`, caught. The 85 unit tests of `pod-rootfs`
pass.

# T-857: `pod-enter`: a copy of a tree refuses the device nodes of the fixups, so a run of root on `rundir` or `tmpfs` never stages (PodUtils/podvm#467)

**Source:** PodUtils/podvm#467 (COORD-174 of podvm, PodUtils/podvm@T-1929).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`pod_enter::stage::copy_tree` refused each entry that is not a file, a directory or a link. Where `mknod(2)` passes (root), the fixups of the tree put real character devices into `dev/` (`dev/null`, `dev/zero`, `dev/random`, `dev/urandom`): nodes of podvm, not of the image. Each run of root with `PODVM_MODE=rundir` or `tmpfs` exited 125 before the payload.

## Premise

- Read: PodUtils/podvm#467 (measured with `busybox:musl` and `alpine:3.20`); `crates/pod-enter/src/stage.rs`; `pod_hostprobe::sys::mknodat` and `makedev`.

## Approach

A character or block device of the source is made again with `mknod(2)`, with the same mode and number, where it passes; else it is skipped and counted. A fifo or a socket stays a refusal. Tests with a real `dev/null` in the source, and with a maker that fails; a plant.

## Prove

```sh
cargo test -p pod-enter --all-features --lib stage
```

## Correction

2026-11-17, c324e5309: the plant run 44080440312 missed the plant: CI runs as a user with no root, so both tests of the copy skip at the fixture's `mknod(2)`. The step of one entry is `copy_entry` now, and `a_device_entry_goes_to_the_maker_with_its_mode_and_number` runs it on `/dev/null` (each user can read it) with a maker that records its call, and with one that fails: no root is needed. The plant expects that test; it is caught as root and as uid 65534.

## Done

2026-11-17, 6e2d50166: `copy_tree` returns `Staged { entries, nodes_skipped }` (was the count alone). A character or block device is made again by `mknodat(2)` with its mode and `rdev`; where that fails it is skipped and counted, and the copy goes on. A fifo or a socket is refused, with the words "not a file, directory, symlink or device node". Tests: `a_device_node_is_made_again_where_mknod_passes` (a real `dev/null` 1:3; its mode and number in the staged tree) and `a_device_node_is_skipped_and_counted_where_mknod_fails` (a maker that fails); each skips with a line on a host where the fixture `mknod(2)` fails; both ran here as root. 237 tests of the library of `pod-enter` pass. Plant `enter-stage-refuses-a-device-node`, caught.

# T-861: `pod-guest`: a mailbox run that times out before `WQREADY` tells nothing of the agent (PodUtils/podvm#468)

**Source:** PodUtils/podvm#468 (COORD-175 of podvm, PodUtils/podvm@T-1933, P1).
**Category:** defect
**Milestone:** M7
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

On a hosted runner with 2 CPUs, a foreground run of a Windows image with the mailbox agent timed out at 600 s in 3 of 4 runs with "the agent did not write WQREADY.TXT". The agent writes its first line to `WQLOG.TXT` only after it finds the mailbox, so a timeout cannot tell whether the agent did not start, did not find the volume in its 600 probes, or wrote and the write did not reach the disk.

## Premise

- Read: PodUtils/podvm#468 (podvm runs 44050312708, 44077136976, 44088895746; 44082202946 passed); `crates/pod-guest/src/agent.rs` (`AGENT_CMD`); `crates/pod-guest/src/evidence.rs` (with `Settings::evidence`, a run that timed out keeps a screen taken before the stop, the serial log, the error stream of the emulator and the mailbox).

## Approach

The agent writes a line to `COM1`, the serial log of the plan, when it starts, when it finds the mailbox, and when it gives up; `crate::evidence` copies that log. The ask's second part, a screen at the bound, is `Settings::evidence` already.

## Prove

```sh
cargo test -p pod-guest --all-features --lib agent
```

## Done

2026-11-17, f431c8306: `AGENT_CMD` appends `TIME wqagent start` to `COM1` before its first probe, `TIME wqagent found D: after N tries` when it finds the mailbox, and `TIME wqagent no mailbox after 600 tries` when it gives up (the label `:lost`). QEMU's UART keeps CTS and DSR up, so a write to `COM1` does not wait. Tests: `the_agent_gives_up_after_600_tries_with_no_mailbox` holds the two lines of a run with no mailbox, and `the_serial_log_shows_the_start_and_the_find`; the walk of the tests reads each new line. The tests of `pod-guest` pass. Plant `guest-agent-silent-before-the-mailbox`, caught. For podvm: an image takes the new agent at its next provision (the installer copies `AGENT_CMD`), the fingerprint of a warm state changes with it, and `Settings::evidence` keeps the screen and the serial log of each timeout.

# T-864: `pod-enter`: a new devpts instance and `/dev/ptmx` on the namespace rung, so that `openpty` works in a unit (PodUtils/podvm#469)

**Source:** PodUtils/podvm#469 (COORD-176 of podvm, PodUtils/podvm@T-1934; from PodUtils/podrunner#216).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

On the namespace rung, `/dev/pts` is the bind of the host's devpts (`ns_optional`), mounted `mode=600,ptmxmode=000`, and `ns_dev_bind::DEVICES` has no `ptmx`: `/dev/ptmx` does not exist, `os.openpty()` gives ENOENT, and an open of `/dev/pts/ptmx` gives EACCES. A job that needs a terminal (`script`, `pty.spawn`) fails. In a user namespace a new instance mounts and works (`mount -t devpts -o newinstance,ptmxmode=0666,mode=0620`).

## Premise

- Read: PodUtils/podvm#469; `crates/pod-enter/src/ns_dev_bind.rs` (`DEVICES`), `src/ns_optional.rs` (the bind of `/dev/pts`), and the rung's mount sequence.

## Approach

1. In a user namespace, mount a new devpts instance on the `/dev/pts` of the image (`newinstance,ptmxmode=0666,mode=0620`), and make `/dev/ptmx` a bind of `/dev/pts/ptmx`, with its mount point made where the image has none.
2. Where the mount is refused, keep the bind of the host's `/dev/pts`, also bind the host's `/dev/ptmx`, and write the refused line, so that the consumer names a unit with no pty.
3. A test in the userns tests: an `openpty` in the unit passes; a plant.

## Prove

```sh
sh scripts/ci/userns-tests.sh
```


## Correction

2026-11-17, 19479da04 (T-868): the fallback bound the host's `/dev/ptmx` on the image's `/dev/ptmx`, and an open of that bind never passes (`ENOENT`): the kernel looks for the devpts at `pts` beside the node, in the same mount, and a bind of one file holds no `pts`. The fallback now binds the `ptmx` of the devpts on the image's `/dev/pts` (the host's, after its bind), as with the new instance; the line of `devpts_refused` says `binds the host's /dev/pts and its ptmx`.
## Done

2026-11-17, 740ae46a8; the plant in d0a10811a. `pod-enter`: the module `ns_pts`. In a user namespace of the rung, where the image has a `/dev/pts` directory, the child mounts a new devpts instance there in place of the bind of the host's `/dev/pts` (`DEVPTS_OPTIONS` `newinstance,ptmxmode=0666,mode=0620`, no `gid=`: the group `tty` of the host has no id in the user namespace; `MS_NOSUID | MS_NOEXEC`; `NS_DEVPTS_STEP` 46), after the tmpfs on `/tmp` and the proc, and before the chroot. Then `ns_dev_bind::bind_each`, after the devices, binds `/dev/pts/ptmx` of the instance on the image's `/dev/ptmx` (`NS_PTMX_BIND_STEP` 47) through the descriptor of `/dev`, with an empty file as the mount point where the image has none, and remounts the bind `nosuid` and `noexec`. Where the kernel refuses the instance, the child writes `PRODUCT: the namespace rung binds the host's /dev/pts and /dev/ptmx: mounting a new devpts instance on /dev/pts failed with errno N` (`devpts_refused`), binds the host's `/dev/pts` as before, and binds the host's `/dev/ptmx` as a device (`NS_DEV_BIND_STEP` 31). A link at `/dev/ptmx` takes one line and no bind; an image with no `/dev/pts` directory takes neither mount. The rung as root keeps the bind of the host's `/dev/pts`. Tests: 3 unit tests of `ns_pts` (the options, the steps, the line) and `ns_dev_bind::the_binds_of_ptmx`; 242 unit tests of `pod-enter` pass. `tests/userns/pts.rs` (`a_caller_with_no_capabilities_gets_a_pty`), as uid 65534 with no capabilities (kernel 6.18, a host devpts with `ptmxmode=000`): `/dev/ptmx` is a character device, `/dev/pts` is not on the device of the host's, `/dev/pts/ptmx` has mode 0666, an open of `/dev/ptmx` gives `/dev/pts/0` as the one pty, the bind of `/dev/ptmx` is `nosuid` and `noexec`, and the payload gets no line. `sh scripts/ci/userns-tests.sh` passed (13 tests of `tests/userns.rs`); `cargo test -p pod-enter --all-features` passed. Plant `enter-userns-no-own-devpts` (exit 41: no `/dev/ptmx`), caught; the patches of `enter-ns-pts-unbound` and `enter-userns-proc-not-bound` follow the new code, and both are caught. Not measured: a host whose kernel refuses the new instance (the fallback and its line): T-868.

# T-868: `pod-enter`: a test of the fallback where the kernel refuses the devpts instance of the unit

**Source:** T-864 (PodUtils/podvm#469).
**Category:** chore
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

On the namespace rung in a user namespace, where the kernel refuses the new devpts instance (`ns_pts`), the child writes the line of `devpts_refused`, binds the host's `/dev/pts` and binds the host's `/dev/ptmx`. No test runs this path: the kernels of CI and of the cloud host mount the instance. A defect of the fallback (no line, no bind of `/dev/ptmx`, a bind in the wrong order) passes each check.

## Premise

- Read: `crates/pod-enter/src/ns_pts.rs`, `src/ns_optional.rs` (`mount_each`), `src/ns_dev_bind.rs` (`bind_each`, `Ptmx`), `tests/userns/pts.rs`.

## Approach

1. Find a way to make the kernel refuse the mount of devpts in the user namespace of a test with no change of the product: a lab of `pod-lab` (a seccomp filter that refuses `mount(2)` with the type `devpts` is not possible, as seccomp does not read strings; an LSM or an older kernel can), or a fault switch that only a test build has.
2. A test in `tests/userns/pts.rs`: the payload gets the line, `/dev/pts` is the host's, `/dev/ptmx` is the host's node, and an open of `/dev/ptmx` passes.
3. A plant of the fallback.

## Prove

```sh
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-17, 19479da04, a780db8e3. The test `a_refused_devpts_instance_falls_back_to_the_host_s_pts` (`tests/userns.rs`, `tests/userns/pts.rs`) needs no change of the product: a seccomp filter on the thread of the test (`pod_confine::Deny` on `mount(2)` with the flags `DEVPTS_FLAGS`, `EPERM`), which the child takes, refuses the mount of the instance and no other mount. As uid 65534 with no capabilities, the payload gets the line of `devpts_refused` with errno 1, `/dev/pts` and `/dev/ptmx` are on the device of the host's devpts, and an open of `/dev/ptmx` passes exactly where the host's `/dev/pts/ptmx` lets each user read and write it. The test found a defect of T-864: the bind of the host's `/dev/ptmx` never opens (`ENOENT`, also with the host's devpts bound beside it; a test by hand with `unshare -Urm` as uid 65534 on kernel 6.18 gave the same). Fix: `ns_dev_bind` has one plan of `/dev/ptmx`, the `ptmx` of the devpts on the image's `/dev/pts` (`NS_PTMX_BIND_STEP`, its step now `binding the ptmx of the devpts on /dev/pts`), and `bind_each` takes no `own_pts`. On a host with `ptmxmode=000` (the hosts of CI and of the cloud), that `ptmx` does not open for the caller: the line of the refusal tells the consumer that the unit has the host's devpts. `sh scripts/ci/userns-tests.sh` passed (31 tests); 242 unit tests of `pod-enter` pass. Plant `enter-userns-devpts-fallback-unbound` (the fallback binds nothing on `/dev/pts`: exit 41), caught; `enter-userns-no-own-devpts` follows the fallback (exit 42: `/dev/pts` is the host's), caught.

# T-872: `pod-supervise`: the temp file of the table of containers keeps no lock, so a sweep of another process deletes it before its rename (PodUtils/podvm#568)

**Source:** PodUtils/podvm#568 (COORD-181 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The table is written to `staging/containers.json.PID.NANOS.partial` and renamed, with no `flock` on the temp file. podvm's `Store::open` sweeps each `.partial` that it can lock, so a second podvm process deleted the file before its rename: `run -d` of a fast payload ended `Dead` with no exit code in 6 of 10 runs, and `run` failed with `containers.json: No such file or directory`. The launcher also drops a failed write of the end of a run (`let _ = record(..)`).

## Premise

- Read: PodUtils/podvm#568; `crates/pod-supervise/src/table.rs` (the write of the table), `src/launcher.rs` (the record of the end).

## Approach

Hold an exclusive `flock` on the temp file from its create to its rename. Retry a failed write of the end of a run a few times, and keep the end in a side file that the reconcile reads when each try fails. Tests: a sweep that locks each `.partial` it can does not delete a file that a write holds; an end whose first write fails is in the table after the reconcile; a plant.

## Prove

```sh
cargo test -p pod-supervise --all-features
```

## Done

2026-11-17, 2b7acb6a3, 217c00611: the write of the table makes its temp file under a name that no sweep reads (`.partial.new`), takes its exclusive `flock`, and only then names it `.partial` (`create_locked`): a sweep of the staging directory never sees it unlocked, and the lock holds until the rename. A rename whose temp file went anyway starts the write again with a new file (8 tries). The launcher writes the end of a run with 5 tries, 200 ms apart (`record_end`); where each fails, it writes `end.json` beside the record (`end_note`), and `reconcile` gives a gone launcher's record that exit code and end in place of `Dead`. Tests: `the_temp_file_of_a_write_is_locked`; `a_sweep_never_takes_the_temp_file_of_a_write` (`tests/sweep.rs`, 00757e62c; a thread that deletes each `.partial` whose lock it gets, beside 200 writes: it takes none, and each write lands); `the_reconcile_reads_the_end_that_a_launcher_left_beside_the_record`. Not tested: the tries of `record_end` (no failure of the table can be made for a test as root). Plant `supervise-table-temp-unlocked` (no lock), caught.

# T-873: `pod-hostprobe`: the probe file of `probe_dir_exec` has a name that two processes of two PID namespaces share (PodUtils/podvm#568)

**Source:** PodUtils/podvm#568 (COORD-181 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`exec::probe_dir_exec` names its file `.pod-hostprobe-exec.PID.SEQ`. Each foreground run of podvm is pid 2 in its own PID namespace, so 6 of 12 parallel runs used one file, and one run removed it under another (`No such file or directory`).

## Premise

- Read: PodUtils/podvm#568; `crates/pod-hostprobe/src/exec.rs` (`probe_dir_exec`).

## Approach

Create the probe file with `O_CREAT | O_EXCL` and a random nonce in its name, and try again with a new nonce on `EEXIST`. Tests: two probes of one directory with the same pid and sequence take two files; a plant.

## Prove

```sh
cargo test -p pod-hostprobe --all-features exec
```

## Done

2026-11-17, 8450eb4a2, 431d793c2: `probe_dir_exec` creates its file with `create_new` (`O_CREAT | O_EXCL`) and mode 0600 (`create_probe`), under a name with the pid, the sequence and a nonce of 8 random bytes of the system (the clock where the system gives none); a name that exists takes the next one, 8 names at most. Test `a_probe_file_never_takes_the_file_of_another`: a name that another run holds is skipped and its file stays as it was; each name taken is an error; two names differ. The tests of `exec` pass. Plant `hostprobe-exec-probe-overwrites` (a create that truncates), caught.

# T-874: `pod-oci`: a credential helper gets `ServerURL` `https://HOST/v2/`, not the key of the configuration (PodUtils/podvm#568)

**Source:** PodUtils/podvm#568 (COORD-181 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

docker and podman give a credential helper the server key of the configuration (`HOST`, or `https://index.docker.io/v1/` for Docker Hub) for `get`, `store` and `erase`. `pod-oci` gives `https://HOST/v2/`, so a helper that keys on the configured name finds nothing.

## Premise

- Read: PodUtils/podvm#568; `crates/pod-oci/src/credentials.rs`.

## Approach

Give the helper the key of the configuration that matched (the `auths` key or the `credHelpers` key), and `https://index.docker.io/v1/` for Docker Hub. Tests: the input of the helper for a registry, for Docker Hub and for a key with a scheme; a plant.

## Prove

```sh
cargo test -p pod-oci --all-features credentials
```

## Done

2026-11-17, ae1c6384f, 4428352d3: `credentials::helper_server(host)` gives the `ServerURL` of docker and podman: the host as the configuration names it, or `HUB_SERVER` (`https://index.docker.io/v1/`) for each name of Docker Hub (`docker.io`, `index.docker.io`, `registry-1.docker.io`); `lookup_in`, `store_login_in` and `remove_login_in` give it to `get`, `store` and `erase`. `credHelpers` finds the helper of Docker Hub by `index.docker.io`, the name that docker writes, for each name of the hub. Tests: `a_helper_gets_the_server_key_of_docker`, `the_helper_of_docker_hub_is_found_by_each_of_its_names`; the tests of `credentials` pass. Not run: a real helper (no helper on the host of the tests). Plant `oci-helper-gets-the-api-url`, caught.

# T-875: `pod-supervise`: `run -d --rm` keeps the record and the tree after the end (PodUtils/podvm#568)

**Source:** PodUtils/podvm#568 (COORD-181 of podvm).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A detached run has no field for `--rm`: after its end, its record and its tree stay. podvm refuses `-d --rm` by name until the launcher removes them.

## Premise

- Read: PodUtils/podvm#568; `crates/pod-supervise/src/launcher.rs`, `src/table.rs` (the detached record), `src/end.rs`.

## Approach

A field `rm` of the detached record. After the end is written and each waiter has its answer, the launcher removes the record and the tree. Tests: a detached run with `rm` leaves no record and no tree; a waiter gets the exit code first; a plant.

## Prove

```sh
cargo test -p pod-supervise --all-features
```

## Done

2026-11-17, 184f2dc62, 4536f72df: `Container::rm` (`serde(default)`, left out of the file when false, so a table of the form before reads) and `pod_supervise::auto_remove(s, want)`, which sets it on a record that is not running (a running one is a refusal: set it before the start). After the end of a detached run, the launcher writes the end, answers each waiter with `exit CODE`, reads `rm` from the record again, and removes the record and the directory of the container. Test: the lifecycle step `a_run_with_rm_leaves_no_record_after_its_waiter` (a waiter gets 4, then `get` is `NotFound` and the directory is gone); the tests of `pod-supervise` pass. Plant `supervise-rm-keeps-the-record`, caught. podvm can drop its refusal of `-d --rm` with the take.

# T-876: `pod-enter`: a volume whose source a link cannot redirect between the check of the caller and the bind (PodUtils/podvm#568)

**Source:** PodUtils/podvm#568 (COORD-181 of podvm).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The job of a unit can make a symbolic link in a `-v` source after podrunner checked the source and before `pod-enter` binds it (PodUtils/podrunner#277). `Plan::volumes` binds a path.

## Premise

- Read: PodUtils/podvm#568; `crates/pod-enter/src/ns_volume.rs`, `Plan::volumes` (`VolumeBind`).

## Approach

An option of `VolumeBind`: a base that the caller names. `pod-enter` opens the source with `openat2(RESOLVE_NO_SYMLINKS | RESOLVE_BENEATH)` under that base, before the fork, and binds the descriptor (`/proc/self/fd/N` or `move_mount`), not the path. A refused open is a refusal that names the volume. Tests: a source with a link under the base is refused by name; a plain source binds; a plant.

## Prove

```sh
cargo test -p pod-enter --all-features volume
```

## Done

2026-11-17, 657e5af28, 6f64fabf1: `VolumeBind::host_base: Option<String>` (and `VolumeBind` is `Default`). With a base, `host` must be the base or under it; before the fork `prepare` opens it with `openat2(O_PATH, RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS)` from the base, and a link under the base (`ELOOP`, `EXDEV`) is a `Policy` refusal that names the volume: `its host path holds a symbolic link under its base`. In the child the source opens again the same way, and `mount_fd_on_fd` binds `/proc/self/fd/SRC` onto `/proc/self/fd/POINT`: a link made in the source after the open cannot redirect the bind. A refusal in the child is the step 48 (`NS_VOLUME_SOURCE_STEP`), named by the volume. Tests: `a_host_path_under_its_base_holds_no_link` (a link as the last component and on the way are refused, the base itself and a plain path open, a path out of the base is a usage error); the read-only volume of `the_namespace_rung_binds_the_volumes_of_a_plan` binds by its descriptor under its base, as root and as uid 65534 (`sh scripts/ci/userns-tests.sh`: 31 tests passed). Plant `enter-volume-base-not-checked`, caught; `enter-volume-ro-writable` follows the new code, caught.

# T-884: `pod-enter`: SIGHUP is not blocked and forwarded to the payload (PodUtils/podvm#569)

**Source:** PodUtils/podvm#569 (COORD-182 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`child.rs` blocks and forwards SIGINT and SIGTERM, not SIGHUP: SIGHUP takes the default action in pid 2, and the payload and `--podvm-ns-reaper` stay after the run ended (podvm #562).

## Premise

- Read: PodUtils/podvm#569.

## Approach

Add SIGHUP to the set that the entry blocks and forwards, and to `sigblock_shutdown` of `pod-hostprobe` where it has one. A test: a SIGHUP to the entry reaches the payload, and nothing stays.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Done

2026-11-17, 058c5c1d3, 1f2c23cc8: `sys::SHUTDOWN_SIGNALS` holds SIGHUP beside SIGINT and SIGTERM, so `sigblock_shutdown` and `signalfd_shutdown` block and read it: `Child::wait_forwarding` of `pod-enter` forwards it to the payload and names it (`signal_name`), and the launcher of `pod-supervise`, which reads the same set, forwards it too. The init of a PID namespace forwarded SIGHUP before. `sys::SYS_TGKILL` and `SYS_GETTID` are new. Tests: `a_sighup_of_the_waiter_reaches_the_payload` (a `tgkill` of SIGHUP to the waiting thread ends the payload with 129, and the line names SIGHUP); the test of the mask holds 16387. The tests of `pod-enter`, `pod-hostprobe` and `pod-supervise` pass. Plant `enter-sighup-not-forwarded`, caught.

# T-885: `pod-enter`: a fallback to chroot is not returned to the caller (PodUtils/podvm#569)

**Source:** PodUtils/podvm#569 (COORD-182 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

An image with no `/tmp` mount point makes the entry fall back to chroot, but the caller fixed the rung before the entry, so its record says `namespace`, and `--strict` passes (podvm #547).

## Premise

- Read: PodUtils/podvm#569.

## Approach

The entry returns the rung that it entered (and why it fell back), so the caller can record it and refuse it under `--strict`. A test with an image that has no `/tmp`.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Done

2026-11-17, 0c5f4d60c, 961f36409: `Child` has `entered: Option<Rung>`, the rung that the entry entered (`spawn_with` sets it from the word of the rung that it enters; the fallback to chroot enters with the word of `ENTERED_RUNG`, so a caller that selected the namespace rung sees `Some(Chroot)`). `Child::of(pid)` makes a child of no entry (`entered: None`). A strict caller compares `entered` with the rung that it selected. Tests: `the_child_names_the_rung_that_it_entered` (each word gives its rung back), and the run of a caller with no capabilities (`tests/userns.rs`) checks `entered == Some(Namespace)`; `sh scripts/ci/userns-tests.sh` passed (31 tests). Not run: a real fallback to chroot (it needs root, and the userns tests of CI run as a user). Plant `enter-entered-rung-unnamed`, caught. Breaking: a literal `Child { pid }` takes `Child::of(pid)`.

# T-886: `pod-enter`: a working directory under `/tmp` gives ENOENT (PodUtils/podvm#569)

**Source:** PodUtils/podvm#569 (COORD-182 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The caller makes `-w /tmp/NEW` in the tree; the child mounts the tmpfs on `/tmp` (step 9) before the `chdir` (step 11), which hides it (podvm #512).

## Premise

- Read: PodUtils/podvm#569.

## Approach

After the tmpfs and the volumes, the child makes the working directory (`mkdir -p` through the root, with no link) where it is under a mount of the rung. A test.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Done

2026-11-17, 584061289, 59cb4eb56: on the namespace rung, the components of a working directory under `/tmp` are built before the fork (`ns_volume::tmp_workdir_parts`); where the `chdir` after the chroot fails with `ENOENT`, the child makes each missing component from `/` (`mkdirat`, then `openat` with `O_NOFOLLOW`: no link on the way), as the ids of the payload, and `fchdir`s into it (`make_workdir`, no allocation); a failure there is the step 11 as before. Test: the run of a caller with no capabilities (`tests/userns.rs`) starts a payload in `/tmp/wd/deep`, a directory of the image that the tmpfs hides, and its write lands in the tmpfs, not in the image; `sh scripts/ci/userns-tests.sh` passed (31 tests). Plant `enter-tmp-workdir-hidden`, caught.

# T-887: `pod-supervise`: `logs -f` ends at a restart (PodUtils/podvm#569)

**Source:** PodUtils/podvm#569 (COORD-182 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The poll of 100 ms sees the state `Exited` between the stop and the start of a restart, drains once and returns (podvm #550).

## Premise

- Read: PodUtils/podvm#569.

## Approach

End the follow only when, after the drain, the start time and the pid of the record did not change. A test with a restart.

## Prove

```sh
cargo test -p pod-supervise --all-features
```

## Done

2026-11-17, 96c2f088c, 793b10a6e: `follow_once` gives the record where the container ended; after the final drain, `follow_from` reads the record again and ends only where `ended_for_good` holds (an end state, the same start and the same finish); else the run started again, and the follow goes on from its offset. Test `a_restart_does_not_end_the_follow` (the same ended run ends; a run that started again, and one that started and ended again, do not); the tests of `pod-supervise` pass. Plant `supervise-follow-ends-at-a-restart`, caught.

# T-888: `pod-supervise`: the log, the lock and the memo of a container follow a symbolic link (PodUtils/podvm#569)

**Source:** PodUtils/podvm#569 (COORD-182 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A link at `containers/ID/log` sends the output of the payload to the target of the link (podvm #536).

## Premise

- Read: PodUtils/podvm#569.

## Approach

Open the log, the lock and the memo with `O_NOFOLLOW` through the descriptor of `table::contained()`. A test with a link at each.

## Prove

```sh
cargo test -p pod-supervise --all-features
```

## Done

2026-11-17, 75d5cdfeb, bd7822ccb: the launcher refuses a container whose directory is not inside the containers (`table::contained`), and opens the log with `O_NOFOLLOW`; `logs` reads it with `O_NOFOLLOW`; each `Lock` opens its file with `O_NOFOLLOW`, so a link at the lock of a container (or of the table) is refused. The "memo" of the ask is podvm's: pod-supervise has no such file. Test: the lifecycle step `a_link_at_the_log_or_the_lock_is_refused` (a link at the log and at the lock: the start fails, and the target of the link stays as it was); the tests of `pod-supervise` pass. Plant `supervise-log-follows-a-link`, caught.

# T-889: `pod-rootfs`: `run_mtab` says /proc is not mounted, where the entry mounts it (PodUtils/podvm#569)

**Source:** PodUtils/podvm#569 (COORD-182 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`net.rs` `run_mtab` reports "/proc is not mounted in the root" where the entry of the namespace rung mounts it, so `--strict=all` refuses each run (podvm #557).

## Premise

- Read: PodUtils/podvm#569.

## Approach

A setting "the entry mounts /proc"; with it, a link of `etc/mtab` into `/proc` stays and is no degradation. A test.

## Prove

```sh
cargo test -p pod-rootfs --all-features
```

## Done

2026-11-17, 1dc30c45a, 419594d81: `pod_rootfs::Settings::entry_mounts_proc` (false by default). With it, `etc/mtab` as a link to `/proc/...` or a relative `proc/...` (after `../`) stays: `Unchanged`, not degraded, "a symlink to T, which resolves in the /proc that the entry mounts". Without it the link is replaced, as before. Test `mtab_keeps_a_link_into_proc_where_the_entry_mounts_proc` (an absolute and a relative link stay with the setting, and are replaced without it); the tests of `net` pass. Plant `rootfs-mtab-proc-replaced`, caught. podvm sets it on the namespace rung.

# T-890: `pod-hostprobe`: the confinement key reads the namespaces of the reading process (PodUtils/podvm#569)

**Source:** PodUtils/podvm#569 (COORD-182 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`identity::confinement_key` reads `/proc/self/ns/mnt`, `uid_map` and the capabilities of the reader. podvm reads it in its own new user and mount namespace, so the key never repeats and `--cached` never serves (podvm #558).

## Premise

- Read: PodUtils/podvm#569.

## Approach

A key of a given process (`/proc/PID/...`); podvm passes the pid of its outer process. A test that two reads of one process give one key.

## Prove

```sh
cargo test -p pod-hostprobe --all-features identity
```

## Done

2026-11-17, da7a0f62a, 21567f2cf: `identity::read_of(pid)` reads the identity of a given process from `/proc/PID` (its maps, its status, and its uid, gid and groups from the lines `Uid`, `Gid` and `Groups`), and `confinement_key_of(pid, interpreter)` gives its key with its own mount namespace (`/proc/PID/ns/mnt`). `read()` and `confinement_key` are the case of `/proc/self` of the same reader. Test `the_key_of_a_pid_is_the_key_that_the_process_reads` (the key of this pid equals the own key; a pid with no process reads nothing; a child under `setpriv --no-new-privs` reads `NoNewPrivs` 1 where this process reads 0). Plant `hostprobe-key-of-the-reader`, caught. podvm passes the pid of its outer process.

# T-891: `pod-hostprobe`: the census probe of exec uses the fixed path `/tmp/execprobe` (PodUtils/podvm#569)

**Source:** PodUtils/podvm#569 (COORD-182 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A file that stays at `/tmp/execprobe` (a killed probe, another tool) makes each later probe skip the row of exec (podvm #561).

## Premise

- Read: PodUtils/podvm#569.

## Approach

An `O_EXCL` name with a random nonce, as T-873. A test with a file at the old path.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
```

## Done

2026-11-17, be4af27ad, bc0e8b4a9: `probes::scratch::unique(base)` gives `BASE.PID.NONCE` (8 bytes of `getrandom`, the clock where it gives none). Each scratch path of a probe takes it, not only the one that podvm named: `exec(/tmp/execprobe)`, the two rows of `mknod`, the rows of `chown`, and `move_mount` (whose directory now goes after the probe). The row names stay. The create stays exclusive. Test `a_scratch_path_is_new_for_each_probe` (two names differ; a file at the old fixed path does not make the row of exec a skip); the tests of `pod-hostprobe` pass. Plant `hostprobe-scratch-path-fixed`, caught.

# T-892: `pod-hostprobe`: the never-claim text of the namespace rung is out of date (PodUtils/podvm#569)

**Source:** PodUtils/podvm#569 (COORD-182 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`select.rs` says the namespace rung has no "user, pid or network isolation, or a /proc filesystem"; since `v0.63.0` and `v0.66.0` a run on that rung has a user, a PID and a UTS namespace and its own `/proc` (podvm #546).

## Premise

- Read: PodUtils/podvm#569.

## Approach

A text built from the namespaces that the entry opened. A test of each form.

## Prove

```sh
cargo test -p pod-hostprobe --all-features select
```

## Done

2026-11-17, 881c3cb8b, b4b815473: `select::Opened { user, pid, proc }` and `Rung::must_never_claim_with(opened)`: for the namespace rung, "network isolation" and each of user isolation, pid isolation and a /proc filesystem that the entry did not open; the other rungs keep their text. `must_never_claim()` stays the conservative text for a caller that does not know what the entry opened (a never-claim must not claim more). Test `the_never_claim_follows_what_the_entry_opened`; the tests of `select` pass. Plant `hostprobe-never-claim-fixed`, caught. podvm builds `Opened` from its plan (`userns_ids`, `pid_namespace`) and the lines of the entry.

# T-893: `pod-guest`: QEMU starts in its own process group with no `PR_SET_PDEATHSIG` (PodUtils/podvm#569)

**Source:** PodUtils/podvm#569 (COORD-182 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A SIGTERM to the run leaves QEMU running, and a Ctrl-C to the group misses it (podvm #566).

## Premise

- Read: PodUtils/podvm#569.

## Approach

`PR_SET_PDEATHSIG(SIGKILL)` in `pre_exec` of the emulator, checked against the parent's pid after the set. A test with a stand-in emulator.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Done

2026-11-17, b5ca5c03e, a62c7c3cf: `pod_hostprobe::sys::die_with_parent(&mut Command)` sets `PR_SET_PDEATHSIG(SIGKILL)` between the fork and the exec, and fails the spawn where the parent ended before the set (`getppid` against the pid before the fork); `pod-guest` (no unsafe code) calls it in `spawn_emulator`, which keeps its own process group. The kernel sends the signal when the THREAD that spawned the emulator ends: the doc of `spawn_emulator` says to call it from a thread that lives as long as the emulator. Test `the_emulator_ends_with_the_thread_that_started_it` (an emulator spawned from a thread that ends dies on SIGKILL); 177 tests of `pod-guest` pass. Plant `guest-emulator-outlives-its-caller`, caught. podvm: spawn the emulator from the main thread (or one that lives as long as the run).

# T-894: `pod-oci`: a wanted platform variant matches an entry with no variant (PodUtils/podvm#569)

**Source:** PodUtils/podvm#569 (COORD-182 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`spec.rs` matches `linux/amd64/v3` to an entry of plain `linux/amd64` (podvm #528, #544).

## Premise

- Read: PodUtils/podvm#569.

## Approach

A strict match of the variant, with the fallback of docker only where it holds (`arm/v7` and no variant for `arm64`), named. A table-driven test.

## Prove

```sh
cargo test -p pod-oci --all-features spec
```

## Correction

The Approach (a strict match) is not taken: docker and podman take a lower variant and no variant for a wanted one, as a CPU of a variant runs them (call C778).

## Done

2026-11-17, 7c4049e02, 066d4cb80: `select_platform` ranks each entry of the wanted OS and architecture by `ranked(arch, want)`, containerd's order (amd64 `v3`: `v3`, `v2`, `v1`, no variant; arm `v7`: `v7`, `v6`, `v5`, no variant; arm64: the wanted, `v8`, no variant), and takes the best, the first in the index where two rank the same; a variant above the wanted one is never taken, and an ask with no variant takes the first entry. Before, a wanted `v3` took no `v2` entry and took the first entry with no variant. `linux/amd64/v3` still resolves to `linux/amd64` where the index has no `v3` or `v2`: the platform of the manifest says so, and podvm records it. Test `a_wanted_variant_takes_the_best_compatible_entry` (a table of amd64, arm and arm64); the tests of `pod-oci` pass. Plant `oci-variant-loose-match`, caught.

# T-895: `pod-extract`: a hard link to a later member says "already extracted" (PodUtils/podvm#569)

**Source:** PodUtils/podvm#569 (COORD-182 of podvm).
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`apply.rs` gives "cannot link X to Y, which the layer says is already extracted: ENOENT" for a hard link whose target comes later in the layer (podvm #525).

## Premise

- Read: PodUtils/podvm#569.

## Approach

Defer a hard link whose target is not there yet to the end of the layer, and say "not yet in the layer" where it stays missing. A test.

## Prove

```sh
cargo test -p pod-extract --all-features
```

## Done

2026-11-17, 0cb1e7317, 674714959: a hard link whose target is not there yet (`ENOENT` at `linkat`) waits for the end of its layer (`apply_later.rs`: `Later`, `link_later`), and is made then with the same checks (no link on the way, no target outside the root); its sidecar row comes then. A target that is still missing gives `cannot link P to T: the target is not in the layer or before it`; another failure names the link with no claim about the layer. Test `a_hard_link_before_its_target_waits_for_the_end_of_the_layer` (the link shares the inode of a target that comes after it; a target that never comes is named as missing); the tests of `pod-extract` pass. Plant `extract-hardlink-not-deferred`, caught.

# T-944: `pod-enter`: the head of a payload cannot give a `PT_INTERP` path that lies past it, so Fedora 42's programs do not run on the userland rung (PodUtils/podvm#589)

**Source:** PodUtils/podvm#589 (COORD-193 of podvm; PodUtils/podvm@T-1981).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

On a host that denies `chroot(2)` and user namespaces, podvm's userland rung classifies the payload with `pod_enter::abi` from the head that `ladder::payload_head` reads (64 KiB). Where `PT_INTERP` lies past it, the answer is "unknown": "the PT_INTERP path lies past the 65536 bytes read, so the reader cannot tell a static file from a dynamic one". Fedora 42's `/usr/bin/bash` has `PT_INTERP` at the file offset `0xf2000`, so no program of `quay.io/fedora/fedora:42` with that layout runs there: `podvm run quay.io/fedora/fedora:42 sh -c true` exits 125. The program header table is in the head; only the path is past it.

## Premise

- Read: PodUtils/podvm#589; `crates/pod-enter/src/abi.rs` (`interp_of`, `interp_of_file`), `src/abi/image.rs` (`Src::File` reads with `pread` in pieces), `src/ladder.rs` (`Payload` keeps its open file), `src/memfd.rs` (`eligible`).

## Approach

`abi::interp_of_open(path, &File)`: the classification of a file that the caller holds open, which reads a path past the head with a bounded `pread` (`Src::File`); `Payload::interp()` and `memfd::eligible_payload(&Payload)` use it. `interp_of` of a slice keeps its answer "unknown". podvm classifies with `Payload::interp` or `eligible_payload`.

## Prove

```sh
cargo test -p pod-enter --all-features --lib
```

## Done

2026-11-18: `abi::interp_of_open` (`interp_of_file` calls it), `ladder::Payload::interp`, `memfd::eligible_payload`. Tests: `a_header_past_the_head_is_unknown_and_never_static` (an open file reads the path at `0xf2000`; the head alone stays "unknown") and `a_payload_with_its_interp_past_the_head_is_dynamic` (`payload_head`, then `Payload::interp` gives the loader and `eligible_payload` refuses with `HasInterp`). `cargo test -p pod-enter --all-features --lib`: 246 passed. Plant `enter-interp-from-the-head-alone`, caught.

# T-956: `pod-extract`: a layer of more than one gzip member or zstd frame is cut short after the first, with no error (PodUtils/podrunner#317, ask 2)

**Source:** PodUtils/podrunner#317 (COORD-107; PodUtils/podrunner@T-560)
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`layer::open_hashed` read a gzip layer with `flate2::read::GzDecoder` and a zstd layer with `ruzstd`'s `StreamingDecoder`. Each stops at the end of its first member or frame. A valid layer of many members (eStargz, bgzip, a concatenated stream) or of many zstd frames gave the tar reader the first part alone, and the extraction ended with no error. The digest stayed true, as `HashedStream::finish` hashed the rest of the blob.

## Premise

- Read: PodUtils/podrunner#317; `crates/pod-extract/src/layer.rs`; flate2's `bufread::GzDecoder` (it consumes only the bytes that it uses) and ruzstd 0.9.1's `StreamingDecoder` (it reads only the bytes of its frame; `into_inner`).

## Approach

`members::Members` reads each member in turn: after a member, the next one starts only when the bytes that follow begin with its magic (`1f 8b`; `28 b5 2f fd`), so bytes after the last member (zeros of a padded blob) stay for `finish`. A zstd skippable frame is skipped. A read-ahead (`Ahead`) looks at the magic across the end of its buffer.

## Prove

```sh
cargo test -p pod-extract --all-features --lib members
cargo test -p pod-extract --all-features --lib layer::tests::a_layer_of_two_gzip_members_reads_whole_and_hashes_whole
```

## Done

2026-11-19, commit "pod-extract: each gzip member and each zstd frame of a layer (T-956, PodUtils/podrunner#317)". `crates/pod-extract/src/members.rs` with four tests (each member for gzip and zstd, with zeros after the last; a zstd skippable frame; a magic across a read of one byte; a blob of another kind and a member cut short fail), and a test of `open_hashed` with a tar in two gzip members: the stream is whole and the digest is that of the whole blob. The plant `extract-first-member-alone`. The size of a gzip layer from its trailer is the size of its last member alone in a layer of many members; the doc of `uncompressed_size` says so, and the space check stays an estimate there. The test: `layer::tests::a_layer_of_two_gzip_members_reads_whole_and_hashes_whole` of `crates/pod-extract/src/layer.rs`.

# T-957: `pod-extract`: no extended attribute of a layer is applied, so `security.capability` of `ping` is lost (PodUtils/podrunner#317, ask 1)

**Source:** PodUtils/podrunner#317 (COORD-107; PodUtils/podrunner@T-558); podvm's same ask for its sidecar and unified tarball (COORD-106 of podvm)
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podrunner publishes a copy of the root file system of a GitHub-hosted runner as an OCI image whose PAX tar layers carry `SCHILY.xattr.*` records, among them `security.capability` of `ping` and `mtr-packet`. `crates/pod-extract/src/apply.rs` applies no extended attribute: each is dropped with no word, and `ping` then fails in the unit.

## Premise

- Read: PodUtils/podrunner#317; `crates/pod-extract/src/apply.rs` (no path for an extended attribute).
- Not read: how the `tar` crate gives the PAX records of an entry (`Entry::pax_extensions`); podvm's COORD-106.

## Approach

Read the `SCHILY.xattr.NAME` records of each entry, and set each with `lsetxattr` after the file is written and before its mode and times are set (a write after a set of `security.capability` clears it). Set the attributes of the `user.` space in each case, and those of `security.` and `trusted.` when the process has the privilege; report each attribute that the extraction cannot set, with its name and its path, in the result of the extraction and in its log line, never a silent drop. A test: a layer with a file with `security.capability` and one with `user.test` round-trips where the privilege holds, and the report names `security.capability` where it does not.

## Prove

```sh
cargo test -p pod-extract --all-features xattr
```

## Done

2026-11-19, this commit. `crates/pod-extract/src/xattr.rs`: `read` takes the `SCHILY.xattr.NAME` records of each entry before its content, inside the bounds of Linux (a name of 255 bytes, a value of 64 KiB, 64 KiB of names) and of the crate (1 MiB of values and 1024 records for each entry); a record past a bound, a mark of overlayfs (`trusted.overlay.`, `user.overlay.`) and a record that the `tar` reader cannot parse are named, with no value kept. A file gets each attribute through its descriptor after its last write and before its `fchmod`; a directory, a hard link (also one that waits for the end of its layer) and a symlink get them after they are made, through an `O_NOFOLLOW` descriptor or `lsetxattr` of `/proc/self/fd/N/NAME`. The kernel decides: each refusal (`EPERM` for `security.capability` with no `CAP_SETFCAP`) is named with its path and its errno in `LayerStats::xattrs` and `Extracted::xattrs` (`xattr::Count`: set, not set, the first 8), at the end of the line of the layer, and in the sidecar row of its path with its value (`"xattrs":[{"name","value":"0x..","reason"}]`, call C791). A refused set of a value that the file has already is a set (a hard link to a target of mode 0444). `pod-hostprobe` has `lsetxattr`. Tests: `drive::xattrs::extended_attributes_are_set_or_named` (a file with `security.capability`, files, a directory of mode 0555, a symlink and a hard link with `user.test`; each is set when a probe of the same name on the same kind of object sets, else named; as root `security.capability` sets and the worker as uid 1000 names it; in `scripts/ci/root-uid1000-tests.sh`), `drive::xattrs::a_record_past_a_bound_is_named_and_not_kept`, `sidecar::tests::an_attribute_not_set_is_in_the_row_with_its_value`. `cargo test -p pod-extract --all-features`: 89 passed. The plant `extract-xattrs-dropped`. T-961 holds what the `tar` reader does with the records before this crate reads them.

# T-961: `pod-extract`: the `tar` crate reads a PAX header or a GNU long name whole with no bound, and cuts the PAX records at each newline byte

**Source:** T-957 (a finding of its work)
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`tar` 0.4.46 reads the data of a PAX extended header (`x`) and of a GNU long name or long link (`L`, `K`) into one buffer of the size that its header gives, with no bound: a layer with a header that gives 8 GiB makes the extraction allocate 8 GiB before `pod-extract` sees the entry. Its `PaxExtensions` cuts the records at each newline byte and not by the length of each record: a `SCHILY.xattr.` value with a byte 0x0a (a capability set with bits 1 and 3 in one byte, a `security.capability` of revision 3 with root id 10, a binary `user.` value) does not parse, and the lines after it can parse as records that the writer did not write. T-957 names such a record as not set and reads no record of the entry after it; the attribute is lost.

## Premise

- Read: `tar` 0.4.46 `src/archive.rs` (`next_entry`: `EntryFields::from(entry).read_all()` for `x`, `L` and `K`), `src/entry.rs` (`read_all`: `read_to_end`, the capacity capped at 128 KiB, the size not capped), `src/pax.rs` (`PaxExtensions::new`: `a.split(is_newline)`; `Builder::append_pax_extensions` writes the length of each record).
- Not measured: the memory of a crafted layer; how many real images have a value with a newline byte.

## Approach

Read each layer with `Entries::raw(true)` and handle the `x`, `L` and `K` members in the crate: read their data with a bound (1 MiB for a PAX header, 4096 bytes for a long name, as `PATH_MAX`), refuse a layer past it with a `Refused` cause, and parse each PAX record by its length (`LEN key=value\n`), so that a value can hold any byte. The crate then gives `path`, `linkpath`, `size`, `uid` and `gid` of the PAX records to the entry, as the `tar` reader does now, in both passes (`remove::collect` and `apply_layer`). Tests: a header that gives 2 MiB is refused with no buffer of that size; a value with a newline byte round-trips; the records of the current tests parse the same.

## Prove

```sh
cargo test -p pod-extract --all-features --lib pax
```

## Done

2026-11-19, this commit. `crates/pod-extract/src/pax.rs`: `Framed` reads the stream of a layer before the `tar` reader, in both passes (`remove::collect`, `apply_layer`), and follows its members. An `x` past `PAX_MAX` (1 MiB) and an `L` or a `K` past `LONG_MAX` (4096 bytes) are refused before their data is read, as `Refused` with the new cause `Refusal::Member` that names the member and its byte offset. The records of an `x` parse by their length (`LEN KEY=VALUE\n`, as POSIX and Go's `archive/tar`); a record that does not parse refuses the layer. The `SCHILY.xattr.` records and the `path` and `linkpath` records go to `Side`, one `Member` for each entry of the `tar` reader; the others go to the `tar` reader in a new `x` with its checksum, a `path` or a `linkpath` with no newline byte too, and one `size` record, the last, so that both readers frame the member the same. A record other than these with a newline byte refuses the layer. `xattr::read` takes the records of the side: a value with a byte 0x0a is set. The extension blocks of a GNU sparse header are followed. Tests: `pax::tests` (8: the parse by length, the count of the digits of a length, a binary value with a newline byte and a false `path` in it round-trips, a `path` with a newline byte, two `size` records, the bounds of `x`, `L` and `K` in both passes with a reader that fails on a read past the header, a record that does not parse, a global header). `cargo test -p pod-extract --all-features`: 97 passed. The plant `extract-t961-pax-header-unbounded`. The test of the bound: `pax::tests::a_member_past_its_bound_is_refused_before_its_data`.

# T-975: `pod-microvm`: a User-Mode Linux kernel in seccomp mode and its launcher, for a guest with no KVM, no ptrace and no namespace

**Source:** PodUtils/podvm#602 (COORD-206 of podvm, under the ruling "Shared code"; PodUtils/podvm@T-2005), for the parity table of PodUtils/podrunner#316
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** L
**Status:** open

## Problem

podvm's rung with no namespace, no root and no ptrace must run an image with systemd as PID 1 and its services as their own users (the parity table of PodUtils/podrunner#316). Its only route is the QEMU guest of `pod-guest` under TCG: 24 to 46 s for each run. User-Mode Linux in its seccomp mode (Linux 6.16 or later, `seccomp=on`) needs no ptrace, no namespace, no KVM and no QEMU, and gives a real kernel, PID 1, a writable cgroup2 and `setuid`; from 6.19 it has SMP (`ncpus=N`). podvm measured it (its experiment 467 at `38b766f`): Debian 12 with MariaDB and PostgreSQL, `seccomp=on ncpus=4`, a whole run in 14.7 s against 45.6 s under TCG. No crate of podcrates builds or starts such a kernel; `pod-microvm` is planned (`docs/design.md`) and does not exist.

## Premise

- Read: PodUtils/podvm#602; the row `pod-microvm` of `docs/design.md`; `crates/pod-guest/README.md`.
- Not read: podvm's experiment 467 (`experiments/467-uml-seccomp.sh`, `experiments/results/uml-seccomp.txt`); the 8 patches of pocket_vm (Apache-2.0 and MIT, https://github.com/flyinghorse0510/pocket_vm) on Linux 7.2: an SMP fault in `chan_kern.c` (`free_irq` from the SIGIO handler), a deadlock of the vector network driver, and the vector driver in a static kernel.
- podvm's answers (PodUtils/podvm#602, 2026-11-20): x86_64 alone (upstream `ARCH=um` runs on x86 hosts; one architecture is enough for podvm's rung); no patch of pocket_vm was needed (experiment 467 and the Debian 12 test ran on a stock Linux 7.3.5 with no network; pocket_vm's fixes are for a console under SMP and the vector network driver); the channel gives the exit code and the stdout and stderr of the guest's command as two streams, as the mailbox of `pod-guest` does; volumes come after the first release of the launcher.
- Not measured: a static `ARCH=um` kernel built in the CI of podcrates.

## Approach

1. A reproducible build of a static `ARCH=um` kernel for x86_64 (a stock mainline release, 7.3.5 or later, `CONFIG_STATIC_LINK`, seccomp mode, SMP, no network), with no patch unless a test of podcrates meets a fault of pocket_vm's list (then the patch with its source and licence), built in CI and published as an asset of each release with its SHA-256 in `SHA256SUMS` and `release-index.json` (the one rule: a static binary). The kernel is GPL-2.0: the release carries the source of the kernel, with each patch, as an asset of the same release, with its SHA-256 in `SHA256SUMS` and `release-index.json` (the ruling "Assets of other licences", 2026-11-25).
2. A launcher in `pod-microvm`: start the kernel with `seccomp=on ncpus=N`, the copy-on-write block device (`ubd0=COW,BASE`), and a channel that gives back the exit code and the stdout and stderr of the guest's command as two streams, in the form of the mailbox of `pod-guest`. Volumes wait for a later release.
3. A test that starts the kernel under a launcher that gives EPERM to `ptrace`, `unshare`, `setns`, `chroot` and `mount`, boots a small image to its PID 1, and reads its exit code.

Answer podvm on a COORD issue: podcrates takes it.

## Prove

```sh
cargo test -p pod-microvm --all-features
```

# T-976: `pod-enter`: the library path of the loader family has no `DT_RUNPATH` or `DT_RPATH` directory of a program or its libraries

**Source:** PodUtils/podvm#603 (COORD-207 of podvm; PodUtils/podvm@T-2003)
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

On podvm's userland rung the loader family runs a program through `ld.so --library-path DIRS` (with `--inhibit-cache` on glibc 2.16 or later). `userland::lib_dirs` builds DIRS from the directory of the loader, the standard directories of the image and the image's loader configuration (`ldconf`). It reads no `DT_RUNPATH` or `DT_RPATH` of the program or of its libraries, and `--library-path` takes the place of the search that ld.so does with them. So a program whose library is only in a directory of its own `RUNPATH` does not load: `systemctl` of systemd 261, with `libsystemd-shared-261.so` in `/usr/lib/systemd` (`RUNPATH=/usr/lib/systemd`), fails on that rung.

## Premise

- Read: PodUtils/podvm#603; `crates/pod-enter/src/userland.rs` (`lib_dirs`, `LoaderPlan`); `crates/pod-enter/src/abi/closure.rs` (`guest_lib_dirs`, `link_set`).
- Not read: whether `abi::Elf` reads the dynamic section's `DT_RUNPATH`, `DT_RPATH` and `DT_STRTAB` now.

## Approach

`abi::Elf` reads `DT_RUNPATH` and `DT_RPATH`. For a program, `lib_dirs` puts, before the standard directories, the `RUNPATH` (else `RPATH`) directories of the program and then of each library that it loads, in the order of ld.so, with `$ORIGIN` (and `${ORIGIN}`) resolved against the guest directory of the file that names it, `$LIB` and `$PLATFORM` as ld.so takes them on that machine, each resolved inside the image through the table as the others. A table test: a program with `RUNPATH=$ORIGIN/../lib/x` and a library only there loads; a program with `RUNPATH=/usr/lib/systemd`; a `RUNPATH` that leaves the image is not added.

## Prove

```sh
cargo test -p pod-enter --all-features runpath
```

## Done

2026-11-20, this commit. `abi::Search` (`crates/pod-enter/src/abi/dynamic.rs`)
reads `DT_NEEDED`, `DT_RUNPATH`, `DT_RPATH` and the machine of a file with
no read of its symbols; `Elf` reads `.dynamic` through the same function,
and its fields stay as they are (podvm builds `Elf` with each field).
`userland::runpath::runpath_dirs` walks the program and each library that
it loads, breadth first, and gives the `RUNPATH` (else `RPATH`) directories
as guest paths, each one that resolves inside the image; `Tokens` expands
`$ORIGIN` (the resolved directory of the program, the opened directory of a
library), and for glibc `$LIB` and `$PLATFORM` (call C832).
`userland::lib_dirs_for` puts them before `lib_dirs`, and `loader_plan` gives
them for its payload, through `GuestRoot::guest_of` (new, a provided method;
`Maps` maps a volume back). `abi::libc_beside` with the root `/` searched
paths relative to the working directory; it keeps the slash now (the test
`the_tokens_agree_with_the_loader_of_the_host` failed on it). Measured: the
loader of Ubuntu 24.04 (glibc 2.39) expands `$LIB` to
`lib/x86_64-linux-gnu` and `$PLATFORM` to `haswell` on this host, and the
walk gives the same values. Before the fix, `cargo test -p pod-enter
--all-features --test runpath` failed `an_absolute_runpath_of_the_image_loads`
("libpodrp.so: cannot open shared object file"); `a_runpath_of_origin_loads`
passed, as the loader of the host expands `$ORIGIN` against the host path
of the program. After the fix: `cargo test -p pod-enter --all-features
runpath` passes 10 unit tests and 2 tests with a real loader; `cargo test
-p pod-enter --all-features` passes 260 unit tests and each integration
target; clippy and fmt pass. The plants `enter-runpath-not-in-the-plan` and
`enter-runpath-leaves-the-image` prove the checks. Two limits stay, named in
`crates/pod-enter/README.md`: the loader reads an absolute `DT_RPATH` on the
host before the library path, and a dynamic child that podvm's interposer
starts takes the library path of the caller (`names.lib_path`) with no
`RUNPATH` directory of the child: that part of PodUtils/podvm@T-2003 is
podvm's interposer.

# T-977: `pod-release`: the pinned fetch of a static tool that a project runs (gVisor's `runsc` for podvm)

**Source:** PodUtils/podvm#604 (COORD-208 of podvm, under the ruling "Shared code"; PodUtils/podvm@T-2009)
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm's `runsc` tier boots an image's systemd as PID 1 in a gVisor sandbox in 7 to 12 s on a host that delegates no cgroup: the fastest route to systemd for a user with no root (Debian 12 with MariaDB and PostgreSQL: a run in 10.2 s, against 45.6 s for the QEMU guest under TCG). podvm fetches no `runsc`, so the route is there only where the host has one. No crate of podcrates fetches a pinned tool for run time: `scripts/ci/fetch-tool.sh` serves CI alone, and `pod-release` fetches and checks the releases of PodUtils.

## Premise

- Read: PodUtils/podvm#604; `crates/pod-release/README.md` (`fetch::Fetcher`, `update`, `verify`); `scripts/ci/fetch-tool.sh`.
- podvm's answer (PodUtils/podvm#604, 2026-11-20): it pins the SHA-256 that it measures itself, as in each `SHA256SUMS` of PodUtils; the module takes no SHA-512 (gVisor's `.sha512` stays a check of the person who moves the pin).
- Not read: the release files of gVisor (`release-20261102.0`: the URL of `runsc` for each architecture and its `.sha512`).

## Approach

A module of `pod-release` (feature `fetch`): a `Tool` names a URL for each architecture and its SHA-256, pinned by the caller; `fetch` downloads it through the caller's `pod_proxy::Client` into the caller's store under a lock, checks the hash before it makes the file executable and before each first exec of a run, and gives one true line on each failure (no network, a proxy, a refusal, a hash mismatch, a full disk). A cached file whose hash holds is not fetched again. Tests against a stand-in server: a fetch, a cached second call, a mismatch that leaves no executable file, two callers at once. podrunner may take it for its units. The release part: a release of podcrates can carry `runsc` (Apache-2.0) as an asset, with its licence file and its SHA-256 in `SHA256SUMS` and `release-index.json` (the ruling "Assets of other licences", 2026-11-25); a `Tool` can name that asset beside the URL of gVisor's release.

## Prove

```sh
cargo test -p pod-release --all-features tool
```

## Correction

2026-12-02: gVisor's release `release-20261102.0` has no `runsc` as a
file of its own (`.../20261102/x86_64/runsc` answers 404). Each
architecture has one archive, `gvisor.tar.bz2` (with
`gvisor.tar.bz2.sha512`), that holds `runsc`, `containerd-shim-runsc-v1`
and `gvisor-bin/` (the Sentry and its helpers). A `Tool` therefore pins an
archive and each member that the store keeps.

## Done

2026-12-02, commit `d735d56` (the code, the service and the tests); the
plants and the record in the next commit.

- `pod_release::tool` (feature `fetch`): `Tool { name, version, assets }`,
  `Asset { arch, urls, sha256, bytes, pack, members }` (`Asset::file`,
  `Asset::archive`, `Asset::member`, `Asset::mirror`), `Pack` (`File`,
  `TarGz`, `TarXz`, `TarBz2`), `Limits`, `fetch`, `fetch_arch`,
  `Installed { dir, how }` with `path` and `verify`, `How` (`Cached`,
  `Fetched`, `Repaired`). The store holds `NAME/VERSION-SHA16/` and
  `NAME/.lock`; a cached directory whose members hold sends no request;
  under the lock the asset streams into a partial file bounded by its
  pinned length, its SHA-256 is checked before it is unpacked, and each
  member gets mode 0755 only after the check of its own SHA-256; one
  rename gives the directory its name. Each failure is one line `NAME
  VERSION: WHY`, of the class `Unavailable`, `NotFound`, `Refused`,
  `CantWrite` or `Config`, with no query of a URL.
- The bzip2 decoder is the crate `bzip2` 0.6 on `libbz2-rs-sys` (call
  C1063). `deny.toml` allows the licence `bzip2-1.0.6` of `libbz2-rs-sys`.
- `pod-services`: the service `gvisor-release` (release
  `release-20261102.0`; `archive-amd64`, `archive-arm64`; the facts
  `members`, the SHA-256, the SHA-512 of gVisor and the length of each
  archive, and the SHA-256 and the length of `runsc` and of the 6 files of
  `gvisor-bin/` of each host). Each value was measured from the downloaded
  archives: the SHA-512 of each archive equals its `.sha512` file, the
  x86_64 archive equals podvm's pin (`6f6b1a8f...`, 75,332,313 bytes), each
  ELF of `runsc` and `gvisor-bin/` is static (`scripts/check-static.sh`),
  and `runsc` holds the text `release-20261102.0`.
- Tests: `crates/pod-release/src/tool/tests.rs` (8: a fetch through a
  redirect and a cached second call with one GET, each `Pack`, a
  mismatch of the asset or of a member that leaves only the lock, a link
  member and a missing member, two callers at once with one GET, a
  changed member fetched again (`Repaired`), a mirror after a 404, the
  line of each failure, the check of the pins);
  `the_gvisor_release_pins_runsc_and_gvisor_bin_for_each_host` in
  `crates/pod-services/tests/podvm.rs`. A trial run (not kept) fetched the
  real arm64 archive from a stand-in and unpacked and checked 4 members.
  `cargo test -p pod-release --all-features` (83 unit tests and the CLI
  tests) and `cargo test -p pod-services --all-features` pass; `cargo
  clippy -p pod-release -p pod-services --all-targets --all-features -- -D
  warnings` passes.
- Plants: `release-tool-member-unchecked`,
  `release-tool-no-check-under-lock` (each caught).
- Not done here: a release of podcrates that carries `runsc` as a mirror
  (T-1905); the resume of a broken download (T-1906). Not verified: a run
  of `runsc` from the store.

# T-995: `pod-enter`: `Child::wait_forwarding` forwards SIGHUP, SIGINT and SIGTERM only, so a SIGUSR1 or a SIGQUIT kills the waiter and the payload stays

**Source:** PodUtils/podvm#608 (COORD-211 of podvm; PodUtils/podvm@T-2001)
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`Child::wait_forwarding` (`crates/pod-enter/src/child.rs`) blocks SIGHUP,
SIGINT and SIGTERM, reads them from a signalfd and forwards them to the
payload. Each other signal keeps its default action in the waiter. A
SIGUSR1, SIGUSR2, SIGQUIT or SIGALRM to the waiter kills the waiter, and the
payload continues with no waiter. podvm measured it (as uid 1000, a
foreground `podvm run --rm alpine:3.20 sh -c 'echo START; sleep 20'`): a
SIGHUP gives exit 129 and "forwarded SIGHUP to the payload", and the `--rm`
record goes; a SIGUSR1 gives exit 138 with no line, `sleep 20` stays, and the
record is a false `Dead (exited while the launcher was not watching)`. The
waiter writes the record and removes the `--rm` tree, so its death leaves the
false record.

The ask: forward the set that the init of `Plan::pid_namespace` gives the
payload (call C769), docker's `--sig-proxy` with no tty: SIGHUP, SIGINT,
SIGQUIT, SIGUSR1, SIGUSR2, SIGTERM, SIGALRM and SIGPWR (each signal that a
process can catch, except SIGCHLD, SIGPIPE, SIGURG, SIGWINCH and the signals
of job control). Name each forward on `err`, as now. Forward SIGINT and
SIGQUIT only where a process sent them (`ssi_code` 0 or less: `SI_USER`,
`SI_QUEUE`, `SI_TKILL`): the signal of a terminal reached the process group of
the payload already.

## Premise

- Read: PodUtils/podvm#608; `crates/pod-enter/src/child.rs`
  (`wait_forwarding`, `forward_loop`); `crates/pod-enter/src/ns_pid.rs`
  (`FORWARDED`, `forwards`); the test
  `a_sighup_of_the_waiter_reaches_the_payload` in
  `crates/pod-enter/src/tests.rs`.
- The init has one list, `ns_pid::FORWARDED` (SIGHUP, SIGINT, SIGQUIT,
  SIGUSR1, SIGUSR2, SIGTERM and SIGWINCH). It has no SIGALRM and no SIGPWR.
- Not measured here: podvm's run. The test below measures the waiter.

## Approach

One list in `ns_pid`: `PROXIED` (the eight signals of the ask), and
`FORWARDED` is `PROXIED` and SIGWINCH, so the init gets SIGALRM and SIGPWR
too. `wait_forwarding` blocks `PROXIED` and reads it from its signalfd; it
reads `ssi_code` and forwards SIGINT and SIGQUIT only where `ssi_code` is 0
or less. `status::signal_name` names each signal of the list. Tests: a
SIGUSR1 to the waiter reaches the payload, and the waiter gives the exit of
the payload; a SIGINT with `SI_KERNEL` is not forwarded, and a SIGQUIT with
`SI_QUEUE` is.

## Prove

```sh
cargo test -p pod-enter --all-features waiter
```

## Done

2026-11-20, this commit.
`ns_pid::PROXIED` (`pod_enter::WAIT_FORWARDED`) is the one list: SIGHUP,
SIGINT, SIGQUIT, SIGUSR1, SIGUSR2, SIGTERM, SIGALRM and SIGPWR;
`FORWARDED` (`PID_FORWARDED`) is `PROXIED` and SIGWINCH, so the init gets
SIGALRM and SIGPWR too (call C831). `wait_forwarding` blocks the list,
reads `ssi_signo` and `ssi_code` from its signalfd, and forwards SIGINT and
SIGQUIT only where `ssi_code` is 0 or less (`child::waiter_forwards`).
`status::signal_name` names each signal of the list. `sys::SIGALRM`,
`sys::SIGPWR` and `sys::SYS_RT_TGSIGQUEUEINFO` are new in `pod-hostprobe`.
The tests of the waiter moved to `crates/pod-enter/src/child/tests.rs`.
Before the fix, `cargo test -p pod-enter --all-features --lib waiter`
failed two tests: `a_sigusr1_of_the_waiter_reaches_the_payload` gave
`Ok(0)` for `Ok(7)` (the payload ran its 20 s, the SIGUSR1 stayed pending),
and `a_sigint_of_the_terminal_is_not_forwarded_by_the_waiter` gave `Ok(3)`
for `Ok(5)` with "forwarded SIGINT to the payload". After it: `cargo test
-p pod-enter --all-features` passes 249 unit tests and each integration
target; `cargo clippy -p pod-enter -p pod-hostprobe --all-targets
--all-features -- -D warnings` and `cargo fmt --all --check` pass. The
plants `enter-waiter-signal-list-short` and
`enter-waiter-terminal-signal-forwarded` prove the two tests;
`enter-sighup-not-forwarded` moved onto `waiter_forwards`.

# T-996: `pod-supervise`: a SIGQUIT, SIGUSR1, SIGUSR2, SIGALRM or SIGPWR ends the detached launcher, and the launcher reads SIGHUP and gives it to nobody

**Source:** the work of T-995 (2026-11-20)
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The detached launcher of `pod-supervise` (`serve` in
`crates/pod-supervise/src/launcher.rs`) blocks SIGHUP, SIGINT and SIGTERM
(`sys::sigblock_shutdown`), reads them from a signalfd, and gives SIGINT and
SIGTERM to the payload. It reads a SIGHUP and gives it to nobody. Each other
catchable signal keeps its default action: a SIGQUIT, SIGUSR1, SIGUSR2,
SIGALRM or SIGPWR to the launcher ends it. The payload then ends by its
`PR_SET_PDEATHSIG(SIGKILL)`, and no launcher writes `exited` into the table:
the record reads as `Dead` (the reconcile of a killed launcher), not as the
end of the payload by a signal. The waiter of `pod-enter` had the same
defect (T-995) and forwards the list `pod_enter::WAIT_FORWARDED` now.

## Premise

- Read: `serve` and the comment on its mask in
  `crates/pod-supervise/src/launcher.rs`; the `wait` of the control socket
  (an end of the stream with no answer is `Gone`); call C485 (the hold of
  `foreground` blocks SIGHUP, SIGINT, SIGQUIT and SIGTERM).
- Not measured: a signal to a real launcher. Not read: whether a consumer
  sends a signal other than SIGINT and SIGTERM to a launcher by its pid.

## Approach

The launcher blocks the list of the waiter (`pod_enter::WAIT_FORWARDED`, or
the same list moved to `pod-hostprobe` where `pod-supervise` does not take
`pod-enter`), reads it from its signalfd, and gives each signal of the list
to the payload, SIGHUP too; SIGINT and SIGQUIT only where `ssi_code` is 0 or
less, as `pod_enter::child::waiter_forwards` does (share the rule, do not
copy it). A test: a SIGUSR1 to a launcher reaches a payload that traps it,
and the record gets the code of the payload.

## Prove

```sh
cargo test -p pod-supervise --test lifecycle
```

## Done

2026-11-20, this commit (call C849). The launcher blocks
`sys::PROXIED_SIGNALS` after the entry and before its ready answer, reads
it from a signalfd in `serve`, and gives each signal to the payload by
`sys::proxied_forwards`, the rule of the waiter of `pod-enter` (SIGHUP
too; SIGINT and SIGQUIT only where `ssi_code` is 0 or less). Test:
`a_signal_to_the_launcher_reaches_the_payload` in
`crates/pod-supervise/tests/lifecycle.rs` (a SIGUSR1 and a SIGHUP to the
launcher by its pid; the payload traps each, and the record is `Exited` 7
and 9). Before the fix, `cargo test -p pod-supervise --test lifecycle`
failed: "relayed-usr1: the signal to the launcher did not reach the
payload", left `(Dead, None)`, right `(Exited, Some(7))`. After it:
`lifecycle: 8 steps passed`, with the checks of T-1009. The plant
`supervise-launcher-signal-list-short` is caught.

# T-997: `pod-beneath`: one open of a path under a base with no link and no allocation, for the volume base of podvm and pod-enter

**Source:** PodUtils/podvm#611 (COORD-213 of podvm)
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`--podvm-volume-base BASE` (PodUtils/podrunner#300 ask 3,
PodUtils/podvm@T-1972) opens each volume under BASE with
`openat2(RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS)`. The same walk exists in
four places: pod-enter `crates/pod-enter/src/ns_volume.rs`
(`VolumeBind::host_base`),
`PodUtils/podvm:crates/podvm/src/userns/host.rs` (`beneath`,
`check_volume_under_base`), `PodUtils/podvm:crates/podvm-dispatch/src/vols.rs`
(`beneath`) and `PodUtils/podvm:crates/podvm-interpose/src/map/base.rs`
(the `LD_PRELOAD` interposer: no allocation, no std, its own raw
`openat2`). Each splits the host path at
BASE, walks the rest with `RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS`, and gives
a descriptor or a refusal: a link, `..`, not a directory, not under BASE,
the kernel has no `openat2` (ENOSYS). The texts of a refusal differ.

The ask: a primitive in podcrates that each copy can take. It is `no_std`
and has no allocation, so that the interposer can call it in a path call.
It takes byte slices and a buffer of the caller, and it gives a descriptor
or a refusal enum that names each case. Its tests are the table of the
interposer: a link made between the walk and the call, a volume replaced by
a link, `..`, an absent name with a planted link, a kernel with no
`openat2` (ENOSYS). The guest side of pod-enter (`RESOLVE_IN_ROOT`) is
podcrates' call.

## Premise

- Read: PodUtils/podvm#611; podvm at its `main` head: the three copies and
  their tests `a_volume_under_the_base_reaches_no_file_out_of_the_base`
  (12 cases of `pin`), `a_volume_of_the_loader_family_opens_under_its_base_as_a_directory`
  (8 cases) and `a_volume_opens_under_its_base_with_no_link`;
  `crates/pod-enter/src/ns_volume.rs` (`beneath`, `open_beneath`, the
  guest walk `point`, `component`).
- `pod-core` and `pod-hostprobe` use std, and the interposer takes no
  crate that uses std. No crate of podcrates is `no_std`.
- The copies differ in the open of BASE (`open(2)`, `openat2` with no
  `resolve`), in the retry of EAGAIN (podvm-dispatch alone tries 256
  times), and in the flags: copy 2 writes the `O_DIRECTORY` of x86_64,
  which is `O_DIRECT` on aarch64.
- Not measured here: a kernel with no `openat2` (the tests give ENOSYS
  through a fake of the calls).

## Approach

A new crate `pod-beneath` (call C834): `#![no_std]`, Linux only, its one
dependency `linux-raw-sys` (the flags and the errno numbers of each
architecture). The caller gives the system calls by the trait `Calls`
(`openat2`, `close`): the interposer gives its raw call, podvm-dispatch
its own, pod-enter the calls of `pod-hostprobe`; the feature `libc`
(default) gives `Libc`, through `syscall(2)` of the C library. The
functions: `split` (the path under BASE, lexical), `open_beneath` (one
`openat2` under a directory, EAGAIN tried again), `open_under_base` (BASE,
then the rest under it), `open_parent_beneath` (the directory and the last
name, for a call that makes its file or does not follow its last link).
The enum `Refusal` names each case, with its errno and one line of text.
pod-enter's host side (`VolumeBind::host_base`) takes the crate; its guest
walk stays (call C835). The README gives the take of each copy of podvm.

## Prove

```sh
cargo test -p pod-beneath --all-features
cargo test -p pod-enter --all-features --lib ns_volume
cargo clippy -p pod-beneath -p pod-enter --all-targets --all-features -- -D warnings
```

## Done

2026-11-20, commit 2a6a0565 and the next one (the plants).
A new crate `pod-beneath` (call C834): `#![no_std]`, no allocation, Linux
only, `linux-raw-sys` its one dependency. `split`, `open_beneath`,
`open_under_base`, `open_parent_beneath`, `last_name`, the trait `Calls`,
`Libc` (feature `libc`, default), `OpenHow`, `EAGAIN_TRIES` and the enum
`Refusal` (`NotUnderBase`, `BaseNotAbsolute`, `Base`, `Link`, `DotDot`,
`NotDirectory`, `NoOpenat2`, `TooLong`, `Nul`, `Open`, each with `errno()`
and `text()`). `open_under_base` checks that both paths fit the buffer
before the base opens, so a refusal opens nothing. `pod-hostprobe` takes
its `OpenHow` and gives `sys::Beneath`; the host side of a volume of
`pod-enter` (`VolumeBind::host_base`) takes the crate, and a `..` above the
base is now "goes above its base by `..`" (call C835). The README gives the
take of each copy of podvm. Tests: `tests/table.rs`
(`a_volume_opens_under_its_base_as_a_directory_with_no_link`,
`a_path_of_a_volume_under_the_base_reaches_no_file_out_of_the_base`,
`a_host_path_splits_at_its_base`,
`a_path_that_does_not_fit_the_buffer_opens_nothing`,
`each_refusal_has_its_errno_and_a_line`) and `tests/race.rs`
(`a_link_made_between_the_walk_and_the_call_is_refused`,
`a_volume_replaced_by_a_link_is_refused`,
`a_dotdot_above_the_directory_is_refused`,
`an_absent_name_with_a_planted_link_makes_no_file_out_of_the_base`,
`a_kernel_with_no_openat2_gives_its_own_refusal`,
`eagain_is_tried_again_and_then_given`). `cargo test -p pod-beneath
--all-features` passes 11 tests (5 and 6); `cargo test -p pod-enter
--all-features --lib ns_volume` passes 8; `cargo test -p pod-hostprobe
--all-features --lib` passes 180; `cargo clippy -p pod-beneath -p
pod-hostprobe -p pod-enter -p static-probe-lean --all-targets
--all-features -- -D warnings` and `cargo fmt --all --check` pass; `cargo
check` of the three crates with their tests for x86_64-pc-windows-gnu and
x86_64-apple-darwin passes. The plant `beneath-symlinks-followed` (no
`RESOLVE_NO_SYMLINKS`) is caught; the plant
`enter-volume-base-not-checked` moved onto the new code and is caught.

# T-998: `pod-confine` and `pod-enter`: the program that a dynamic loader runs takes the rule of `exec=` (PodUtils/podvm#613)

**Source:** PodUtils/podvm#613 (COORD-215 of podvm), ask 1
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Landlock checks `EXECUTE` on the file that `execve` names. The dynamic
loader of an image (`ld-linux-x86-64.so.2`, `ld-musl-x86_64.so.1`) must be
executable, and it runs the program of its first argument: it only reads
and maps that program. So `ld.so /tmp/prog` runs a program that `exec=`
denies. `check_exec(&plan, program)` of `pod-enter` takes one host path,
and gives `Ok` for the loader when the loader is under an execute path.

podvm holds the rule in three copies (PodUtils/podvm@T-1984):
`PodUtils/podvm:crates/podvm-interpose/src/exec/ldso.rs` (`is_loader`,
`each_program`: pure, no allocation, no crate item, about 100 lines), which
the handler of the syscall tier and `podvm_enter::confine::check_first`
include as it is. Its table test is
`the_program_of_the_loader_is_each_argument_that_a_loader_can_run`. The ask:
`is_loader(path)` and `each_program(args, check)` in podcrates, with each
loader's reading of its options, taken as it is where it fits; then the
check of `pod-enter` applies the rule when the payload is the loader. podvm
then drops its copy.

## Premise

- Read: PodUtils/podvm#613; podvm at its `main` head: `ldso.rs`, its test
  file `tests_t1984.rs`, `podvm_enter::confine::check_first` and its test
  `the_first_program_takes_the_rule_of_exec`;
  `crates/pod-enter/src/confine.rs` (`check_exec`),
  `crates/pod-confine/src/exec.rs`.
- The options of glibc's loader (`elf/rtld.c`) and of musl's
  (`ldso/dynlink.c`), read from the sources: glibc takes a valued option
  and its next argument, an older glibc takes each other argument as the
  program, a newer one refuses an unknown `--name`; musl takes
  `--name=value` and `--` and refuses an unknown `--name`.
- musl's `make install` installs `ld-musl-ARCH.so.1` as a link to
  `libc.so`, and musl's `libc.so` is the loader: a check of the resolved
  name alone (as podvm's copy does) does not see the loader there.
- Not measured: a run of musl's `libc.so` as a loader on this host (no musl
  image here).

## Approach

A module `pod_confine::loader`, one file with no allocation, no item of
the crate and no item of std (core alone), so that an object that takes no
dependency keeps a copy of the file: podvm's `ldso.rs` as it is, and the
name of musl's loader file (`libc.so`, `libc.musl-ARCH.so.1`) in
`is_loader`. `pod-enter`: `check_exec_argv(&plan, argv)` gives the answer
of `check_exec` for each file that the kernel executes for `argv` (host
paths): the program, the interpreter of each `#!` line, and where one is a
loader (by the name as given or as resolved), each argument that the
loader can take as its program. The table test of podvm comes as it is,
with rows for musl's names.

## Prove

```sh
cargo test -p pod-confine --all-features --test loader
cargo test -p pod-enter --all-features --lib confine
cargo clippy -p pod-confine -p pod-enter --all-targets --all-features -- -D warnings
```

## Done

2026-11-20, commit 98a6f209 (calls C836, C841). `pod_confine::loader`
(`is_loader`, `each_program`, `VALUED`, `FLAGS`): podvm's `ldso.rs` as it
is, one file with no item of std and no other item of the crate
(`crates/pod-confine/SOURCES` names podvm's file), and musl's `libc.so` and
`libc.musl-ARCH.so.1` in `is_loader`. `pod-enter`: `check_exec_argv(&plan,
argv)` checks the program, each `#!` interpreter and each program of a
loader, by the name of the loader as given and as resolved; a loader as the
program of a loader is a refusal. Tests: `tests/loader.rs`
(`the_program_of_the_loader_is_each_argument_that_a_loader_can_run`, the
table of podvm with 13 names and 14 rows;
`the_loader_file_takes_no_item_of_std_or_of_the_crate`) and
`confine::program::tests::check_exec_argv_takes_the_rule_for_the_program_of_the_loader`.
`cargo test -p pod-confine --all-features --test loader` passes 2; `cargo
test -p pod-enter --all-features --lib confine` passes 7; `cargo clippy -p
pod-confine -p pod-enter -p pod-lab --all-targets --all-features -- -D
warnings` and `cargo fmt --all --check` pass. The plants
`enter-loader-program-unchecked` and `confine-loader-musl-libc-so` are
caught. For podvm: its copy reads the resolved name alone, so a musl image
with `ld-musl-ARCH.so.1` as a link to `libc.so` runs `ld-musl /tmp/prog`
out of `exec=`; the take of this file closes it.

# T-999: `pod-confine`: a table of any access in the shape of the exec table, and `pod-enter` gives the payload a write table (PodUtils/podvm#613)

**Source:** PodUtils/podvm#613 (COORD-215 of podvm), ask 2
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Landlock governs no change of mode, owner or times (`chmod`, `chown`,
`utimensat`). On the entry with no chroot podvm's interposer and the
handler of its syscall tier refuse each one on a file outside each path
with write (PodUtils/podvm@T-1985), from a table `PODVM_WRITE_HOST` of the
host path of each rule with write. podvm builds that table by a misuse:
it passes each rule with write through `Spec::exec_table` as a rule with
execute (`PodUtils/podvm:crates/podvm-supervise/src/table.rs`,
`set_write_table`). The ask: `Spec::table(Access)` in the shape of
`ExecTable`, and `pod-enter` writes a write table at the spawn as it writes
the exec table (for example `Names::write_table`).

## Premise

- Read: PodUtils/podvm#613; podvm at its `main` head: `set_write_table`,
  its callers in `PodUtils/podvm:crates/podvm/src/lifecycle/confine.rs`,
  the readers `PodUtils/podvm:crates/podvm-interpose/src/map/meta.rs` and
  `PodUtils/podvm:crates/podvm-dispatch/src/meta.rs`, and podvm's `NAMES`
  (`PodUtils/podvm:crates/podvm-enter/src/lib.rs`: a literal with each
  field of `Names`, no `..`).
- `crates/pod-confine/src/exec.rs`, `crates/pod-enter/src/confine.rs`
  (`exec_var`), `crates/pod-enter/src/launch.rs` (the filter of the
  environment), `crates/pod-enter/src/names.rs`.

## Approach

`pod_confine::PathTable`: the struct of the exec table, with
`ExecTable` a name of the same type, so each use of `ExecTable` stays.
`Spec::table(access)` gives the paths of each rule that holds each bit of
`access`; `Spec::exec_table()` is `table(Access::EXECUTE)`. `Names` gets
the field `write_table` (`POD_ENTER_WRITE_TABLE` in `Names::DEFAULT`): the
entry with no chroot writes `table(Access::WRITE).resolved()` there beside
the exec table, and removes each value of the caller on each entry. A new
field of `Names` breaks podvm's literal at its take: podvm adds one line
(`write_table: "PODVM_WRITE_HOST"`).

## Prove

```sh
cargo test -p pod-confine --all-features --lib exec
cargo test -p pod-enter --all-features --lib confine
cargo clippy -p pod-confine -p pod-enter --all-targets --all-features -- -D warnings
```

## Done

2026-11-20, commit 98a6f209 (call C840). `pod_confine::PathTable`, with
`ExecTable` a name of the same type; `Spec::table(access)`, and
`exec_table()` is `table(Access::EXECUTE)`. `Names::write_table`
(`POD_ENTER_WRITE_TABLE`): the entry with no chroot gives the payload
`table(Access::WRITE).resolved()` beside the exec table, and each entry
removes the value of the caller. Tests:
`exec::tests::a_table_of_an_access_holds_each_rule_with_that_access_once`,
`confine::tests::the_entry_with_no_chroot_writes_the_exec_and_the_write_table`
and `confine::tests::the_payload_gets_the_exec_table_and_no_value_of_the_caller`
(both tables in a real payload, and a forged value of each). `cargo test -p
pod-confine --all-features --lib exec` passes 5; `cargo test -p pod-enter
--all-features --lib confine` passes 7; clippy as in T-998 passes. The
plants `enter-write-table-not-set` and `enter-write-table-of-the-caller` are
caught; `enter-exec-table-not-set` and `enter-exec-table-of-the-caller` moved
onto the new code and are caught.

# T-988: `pod-enter`: the check of `exec=` for the first program of a caller with guest paths: `PATH`, a relative name and each `#!` line (PodUtils/podvm#613)

**Source:** PodUtils/podvm#613 (COORD-215 of podvm), ask 3
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`check_exec(&plan, program)` takes a host path. A caller of the entry
with no chroot holds the first program as a guest name: it must resolve
`PATH`, a relative name and the interpreter of each `#!` script itself,
through its table of paths, before it can ask. podvm does that in
`podvm_enter::confine::check_first` (PodUtils/podvm@T-2013), with its own
walk of the links (`host_resolved`). The ask: `check_exec_guest(plan,
maps, argv)` in `pod-enter`, where its userland module already resolves
the program.

## Premise

- Read: PodUtils/podvm#613; podvm at its `main` head: `check_first`,
  `host_resolved`, its callers (`PodUtils/podvm:crates/podvm/src/lifecycle/userland.rs`,
  `PodUtils/podvm:crates/podvm-supervise/src/launcher.rs`) and its test
  `the_first_program_takes_the_rule_of_exec`.
- `pod-enter` resolves a guest path through a table with
  `abi::resolve_in` (`crates/pod-enter/src/abi/search.rs`), finds a bare
  name on `PATH` with `ladder::guest_invoked`, and parses a `#!` line with
  `memfd::shebang_parts`.
- `check_first` takes the argv of the `#!` script from its caller (podvm's
  `guest_argv`); `pod-enter` can read the line itself.

## Approach

`check_exec_guest(&plan, &maps, argv)`: the first program by `PATH` (a
bare name) or by the working directory of the plan (a relative name),
resolved through `maps`; then the rule of T-998 on each file that the
kernel executes, with each `#!` line read from the file (the kernel's
argv: the interpreter, its one argument, the script as invoked, the
arguments). A first program or an interpreter that does not resolve is
left to the spawn, which names it (127), as in podvm. The test of podvm
comes with its rows.

## Prove

```sh
cargo test -p pod-enter --all-features --lib confine
cargo clippy -p pod-enter --all-targets --all-features -- -D warnings
```

## Done

2026-11-20, commit 98a6f209 (call C841). `check_exec_guest(&plan, &maps,
argv)`: a bare name on `plan.path_dirs` (`ladder::guest_invoked`), a
relative name under `plan.working_dir`, each path through `maps` with
`abi::resolve_in`, each `#!` line read from the file (the kernel's argv),
and the rule of T-998 for a loader. A program or an interpreter that does
not resolve is `Ok`, as in podvm's `check_first`. Test:
`confine::program::tests::the_first_program_by_guest_paths_takes_the_rule_of_exec`
(the 12 rows of podvm's test and 16 more: a volume, `..`, the interpreter of
a `#!` line and the loader as one, more than 4 levels of `#!`, musl's loader
as a link to `libc.so`, a link to the loader, a loader as the program of a
loader). `cargo test -p pod-enter --all-features --lib confine` passes 7;
the plant `enter-loader-program-unchecked` is caught by it too.

# T-1009: `pod-supervise` and `pod-enter`: the thread of a foreground hold blocks only SIGHUP, SIGINT, SIGQUIT and SIGTERM, so a SIGUSR1 to a waiter with a hold ends the process and leaves the payload

**Source:** PodUtils/podvm#616 (COORD-216 of podvm), the finding "One finding for `wait_forwarding`"
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`Child::wait_forwarding` (`crates/pod-enter/src/child.rs`) blocks
`WAIT_FORWARDED` in its own thread only. The kernel gives a signal that a
process sent to the process to any thread that does not block it, and the
default action then ends the whole process. podvm measured it with
`v0.79.0`: SIGUSR1 to a foreground `podvm run` ended podvm with 138 and
left the payload. The waiter process had threads: podvm's pump of stdout,
the bound of `--stop-timeout`, the relay of a pty, and the thread of the
hold of `pod_supervise::foreground`. podvm now blocks `WAIT_FORWARDED` in
each of its own threads, and around the call of `foreground`. As uid 1000,
SIGUSR1, SIGALRM and SIGPWR are then forwarded, podvm exits 138, 142 and
158, and nothing stays.

The two asks:

1. The doc of `wait_forwarding` says that each other thread of the
   process must block `WAIT_FORWARDED`.
2. `pod_supervise::foreground` starts a thread. The crate blocks the set
   for that thread, so that each caller is safe.

## Premise

- Read: PodUtils/podvm#616; `crates/pod-supervise/src/foreground.rs`
  (`HOLD_BLOCKS`: SIGHUP, SIGINT, SIGQUIT and SIGTERM, blocked around the
  spawn, call C485); `crates/pod-enter/src/child.rs`; call C831;
  PodUtils/podvm:crates/podvm-supervise/src/lib.rs (`foreground` blocks
  `WAIT_FORWARDED` around the call), PodUtils/podvm:crates/podvm/src/run/wall.rs
  and PodUtils/podvm:crates/podvm/src/run/foreground/tee.rs (each thread
  blocks `WAIT_FORWARDED` at its start), at podvm commit `53b17a7`.
- `pod-supervise` takes `pod-hostprobe` and not `pod-enter`. The list
  `PROXIED` is in `pod-enter` (`ns_pid`).
- Not measured here: podvm's run. The test below measures a waiter with a
  hold.

## Approach

The one list moves to the lowest crate that both take:
`pod_hostprobe::sys::PROXIED_SIGNALS`, with its rule of `ssi_code`
(`sys::proxied_forwards`) and the block for a thread
(`sys::sigblock_proxied`). `pod_enter::WAIT_FORWARDED` and
`ns_pid::PROXIED` stay as the same value. The hold blocks the list around
the spawn of its thread (the reason of C485 stays). The doc of
`wait_forwarding` says that each other thread must block the list, and
names `sys::sigblock_proxied`; `pod_enter::block_forwarded` is the same
call. A test: a holder process with a waiter and a hold, a SIGUSR1 to the
process, and the payload gets it, the waiter gives the code of the payload,
and the record holds it.

## Prove

```sh
cargo test -p pod-supervise --test foreground
cargo test -p pod-enter --all-features --lib child
```

## Done

2026-11-20, this commit (call C849). The one list is
`pod_hostprobe::sys::PROXIED_SIGNALS`, with `sys::proxied_forwards` (the
rule of `ssi_code`), `sys::sigblock_proxied` and `sys::signalfd_proxied`;
`pod_enter::WAIT_FORWARDED` and `ns_pid::PROXIED` are the same value, and
`pod_enter::block_forwarded` is `sys::sigblock_proxied`. `foreground`
blocks the list around the spawn of the thread of the hold. The doc of
`wait_forwarding` and the README of `pod-enter` say that each other thread
must block the list (at its start or around its spawn, never before the
start of the payload in the thread that starts it, T-1010). Tests in
`crates/pod-supervise/tests/foreground.rs`:
`a_forwarded_signal_reaches_the_payload_past_the_hold` (a holder process
with a hold and the waiter of `pod-enter`, a SIGUSR1 to the process: the
payload ends 7, the waiter gives 7, the record is `Exited` 7) and
`a_shutdown_signal_skips_the_thread_of_the_hold`, which now sends each
signal of the list. Before the fix, `cargo test -p pod-supervise --test
foreground` failed: "the holder ended at a shutdown signal:
ExitStatus(unix_wait_status(10))", and with that step left out "the waiter
with a hold ended at a forwarded signal: ExitStatus(unix_wait_status(10)),
it said \"payload 32173\n\"". After it: `foreground: 8 steps passed`;
`cargo test -p pod-hostprobe -p pod-enter -p pod-supervise --all-features`
passes (180, 263 and 34 unit tests, each integration target);
`cargo clippy` of the three crates with `-D warnings`, `cargo fmt --all
--check` and `cargo doc` with `-D warnings` pass. The plant
`supervise-hold-blocks-shutdown-only` is caught; the plants
`supervise-t616-hold-thread-takes-shutdown`, `enter-sighup-not-forwarded`,
`enter-waiter-signal-list-short` and `enter-waiter-terminal-signal-forwarded`
moved onto the new code and are caught.

# T-1010: `pod-enter`: the child of the payload keeps the signal mask of the caller, so a payload of a caller that blocked a signal never gets it

**Source:** the work of T-1009 (2026-11-20)
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The child that `pod-enter` forks for the payload (`crates/pod-enter/src/launch.rs`)
does not set its signal mask before the `execve`. A blocked mask passes
through `fork` and `execve`. A caller that blocks `WAIT_FORWARDED` (or any
signal) in the thread that starts the payload gives a payload that never
gets a SIGTERM, a SIGINT or a SIGUSR1: `docker stop` then waits for its
grace and kills. `std::process::Command`, runc and docker set an empty mask
in the child. The asks of T-1009 tell a caller to block the list in each
thread; a caller that blocks it before the start of the payload gets this
fault with no message. The detached launcher of `pod-supervise` blocks the
list only after the entry for the same reason, and a signal to the
launcher between the start of the payload and the block ends the launcher.

## Premise

- Read: `crates/pod-enter/src/launch.rs` (the child path to `execve`,
  no `rt_sigprocmask`); `crates/pod-enter/src/ns_pid.rs` (`relay` blocks
  its mask after the fork of the payload).
- Not measured: a payload of a caller with a blocked mask.

## Approach

The child sets an empty mask (`sys::sigrestore(0)`) before the `execve`
of the payload, and the payload of a PID namespace sets it after the fork
from its init or relay. The call is async-signal-safe. Then the launcher
of `pod-supervise` can block the list before the entry. A test: a caller
thread that blocks SIGUSR1 starts a payload that traps it, and a SIGUSR1
reaches the payload.

## Prove

```sh
cargo test -p pod-enter --all-features --lib child
```

## Correction

2026-11-20: `std::process::Command` of Rust does not set an empty mask.
The std of the pinned toolchain (rustc `2d8144b`,
`library/std/src/sys/process/unix/unix.rs`) says "Inherit the signal mask
from the parent rather than resetting it", in the fork path and in the
`posix_spawn` path. Measured: with the block of the launcher of
`pod-supervise` before the entry, the test entry of
`crates/pod-supervise/tests/lifecycle.rs` (`Command::new("/bin/sh")`)
starts a payload that a SIGTERM does not end: "signal: no change in 10 s:
Running, None". So the launcher keeps its block after the entry (call
C862), and T-1032 has the time before the block. runc and docker: not
measured.

## Done

2026-11-20, commit c570323d (call C862). The child of `spawn_with`
(`crates/pod-enter/src/launch.rs`) sets an empty mask
(`sys::sigrestore(0)`) after `Pid::split` and before the exec: each rung,
the memfd, the userland argv and the payload under an init or a relay of
a PID namespace take it; the init and the relay keep the mask of the
caller until they block their own. Test:
`child::tests::a_payload_of_a_thread_that_blocks_sigusr1_gets_sigusr1` (a
thread that blocks SIGUSR1 starts `sh -c 'exec sleep 30'` by the userland
entry; the test reads `SigBlk` of the payload, then sends SIGUSR1). Before
the fix: "the payload took the mask of its caller: 0x200". After it:
`cargo test -p pod-enter --all-features --lib child` passes 8; the tests
of `pod-enter`, `pod-supervise`, `pod-manual`, `pod-testkit` and
`pod-broker` pass (584 tests; `foreground`, `lifecycle` and `tree` pass
each step). The plant `enter-payload-keeps-the-mask` is caught; the plant
`enter-same-fd-dash-digit` moved onto the new test helper (commit
15d34c25) and is caught. The block of the launcher of `pod-supervise`
stays after the entry (Correction; T-1032).

# T-1012: `pod-guest`: a saved state of the caller's machine line with no UEFI `Plan`, for podvm's Linux guest (PodUtils/podvm#618)

**Source:** PodUtils/podvm#618 (COORD-217 of podvm), ask 1; PodUtils/podvm@T-2008
**Category:** feature
**Milestone:** M7
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm's machine tier saves the state of a guest that booted the init of an
image; each later run starts from that state (under TCG with four vCPUs,
the first output in 1.3 s to 1.9 s against 19 s for a boot). podvm uses
`pod_guest::qmp::Monitor`, `pod_guest::warm::qemu_version` and `host_cpu`.
`pod_guest::warm::save` and `restore` take a `Plan` of the UEFI flavour,
and podvm's Linux guest has its own machine line (direct kernel boot, 9p
devices). So podvm wrote a second copy in
`PodUtils/podvm:crates/podvm/src/machine/guest/state/save.rs` and
`PodUtils/podvm:crates/podvm/src/machine/guest/state/run.rs`: `stop`,
`migrate` to a file of a unique name, `cont`, a sync, then the rename;
`-incoming` and a wait for `running` on QMP; a fingerprint of the image,
the binary, QEMU, the CPU, the kernel, the memory and the machine line.
The ask: a form of `save` and `restore` that takes the machine line of the
caller (or a trait for it) in place of a `Plan`, so that both guests take
one copy; podvm then drops its own.

## Premise

- Read: PodUtils/podvm#618; podvm at `f258ec1`:
  `PodUtils/podvm:crates/podvm/src/machine/guest/state.rs` (the
  fingerprint, `Transport`: `file:`, or `exec:cat` for a QEMU before 8.2),
  `state/save.rs` (`save`, `migrate`, `running`), `state/store.rs` (the
  files `.vm` and `.json`, partial names `.part-UNIQUE`, the record with
  the memory size, the length and the transport), `state/run.rs` and the
  fake monitor of `state/tests_save.rs`.
- Read: `crates/pod-guest/src/warm.rs`, `crates/pod-guest/src/warm/state.rs`
  and their tests, and the five plants `guest-warm-*` that patch
  `crates/pod-guest/src/warm/state.rs`.
- Not measured: podvm's machine line under the new form; podvm measures it
  at its take.

## Approach

A module `warm::line` that knows no `Plan`: `freeze` (connect, the check of
`blocked-reasons`, `stop`, a hook while the guest is stopped before and
after the stream, `migrate` with a bound and a cancel, a `file:` save that
falls back to the pipe where the caller asks, `cont`); `save` (the stream
to `STREAM.part-UNIQUE`, a sync, a record with the fingerprint, the
length, the transport and the caller's notes, then the renames);
`check` (no record or stream: `Cold::Missing`; another fingerprint:
`Cold::Stale` with the first line that differs; another length:
`Cold::Missing`); `incoming` (the line, then `-incoming` and the URI);
`running` (the wait for the end of the load and `cont`); `Inputs` (the
fingerprint of a line: the emulator, the CPU, a file by its length and
time or by its digest, any value, the machine line). The `Plan` API keeps
its names and its on-disk form and calls the new items.

## Prove

```sh
cargo test -p pod-guest --all-features --lib warm
cargo clippy -p pod-guest --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh --apply
```

## Done

2026-11-20, commit 655c9af1 (call C851). `pod_guest::warm::line`:
`freeze` with the trait `Stopped`, `save` with its `Record`, `check`,
`first_difference`, `incoming`, `running`, `Transport` (`file:`, and
`exec:cat` as the fall back after a refusal where the caller asks),
`Inputs` and `cpu`. `save`, `restore`, `incoming_argv` and the load of a
`Plan` call them, with the same names and the same directory; `line::cpu`
under KVM adds the release of the kernel of the host to each fingerprint.
Tests: `warm::line::tests::a_save_of_a_line_leaves_a_whole_state_or_nothing`,
`warm::line::tests::a_saved_line_restores_and_a_changed_fingerprint_is_refused`,
`warm::line::tests::the_wait_for_a_loaded_line_refuses_another_status_and_ends_at_its_bound`,
`warm::line::tests::only_a_whole_state_of_this_layout_loads`,
`warm::line::tests::the_record_holds_each_note_and_refuses_a_note_it_cannot_hold`,
`warm::line::tests::a_path_goes_into_a_uri_whole`,
`warm::line::tests::the_inputs_of_a_line_name_each_input_and_each_change_of_a_file`,
`warm::line::tests::the_fingerprint_of_a_plan_is_the_text_of_its_inputs`
(a QMP stand-in), and
`warm::live::a_real_emulator_saves_and_loads_a_line_of_the_caller` (it
skips here: no `qemu-system-x86_64`; `guest.yml` runs it with the QEMU of
the runner and with the static QEMU of T-1013). `cargo test -p pod-guest
--all-features --lib warm` passes 26 (3 live tests skip); `cargo test -p
pod-guest --all-features` passes 186, 1 ignored; clippy and `cargo doc`
with `-D warnings` pass. The plants `guest-line-stale-state-loads`,
`guest-line-empty-stream-saved` and `guest-line-partial-file-stays` are
caught; `guest-warm-save-copies-the-mailbox-of-the-plan` and
`guest-warm-stale-state-restores` moved onto the new code and are caught;
`sh scripts/plant-each.sh --apply` gives 0 stale. podvm's take: its
`save.rs` becomes `line::save` (`notes` with its memory size, `fallback`
true, its nonce as `unique`), its record check `line::check`, its
`running` `line::running(qmp, None, READY_BOUND)`, its fingerprint
`line::Inputs` (`emulator`, `file` for QEMU and the kernel, `digest` for
`/proc/self/exe`, `with` for the image, the memory and the script,
`machine` for its line with fixed names).

# T-1013: `pod-services`: the pinned static QEMU at 11.0.0, with the fix of the use-after-free of `address_space_translate_for_iotlb` (PodUtils/podvm#618)

**Source:** PodUtils/podvm#618 (COORD-217 of podvm), ask 2; PodUtils/podvm@T-2016
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

QEMU ended on SIGSEGV 2 s to 5 s into the boot of a four-vCPU guest under
TCG in 6 of about 245 starts on a busy host (QEMU 8.2.2 of Ubuntu 24.04;
podvm's experiment 469: 2 of 30). The kernel log names
`address_space_translate_for_iotlb`. That matches the upstream fix
"system/physmem: fix use-after-free with dispatch" (QEMU 10.1, stable
10.0.4). The pinned static QEMU of podcrates is 9.2.0, before the fix
(the service `pkgforge-qemu` of `crates/pod-services/services`). The ask: the pinned
static QEMU at 10.0.4 or later.

## Premise

- Read: the pin is the service `pkgforge-qemu` (pkgforge's bincache,
  package `ppkg.qemu`) and its test
  `crates/pod-services/tests/podvm.rs`; no workflow of podcrates builds
  QEMU. podvm pins the same files in
  `PodUtils/podvm:crates/podvm-windows/src/tools.rs`.
- Read: the metadata of pkgforge's bincache and pkgcache for x86_64 Linux
  (`meta.pkgforge.dev`) and the tags of the GHCR packages: each static
  `qemu-system-*` and `qemu-img` is at 9.2.0 only.
- Read: the fix is QEMU commit `2865bf1c5795371ef441e9029bc22566ccff8299`.
  The compare of GitHub gives `v10.1.0` and `v11.0.0` ahead of it and 0
  behind; stable 10.0.4 holds it as patch 09 of 59 of the stable series
  (a cherry-pick with another hash).
- Read: `hermeticbuild/qemu-prebuilt` (MIT; the Alpine recipe of
  `ziglang/qemu-static`, `--static`, no patch of QEMU) publishes QEMU
  11.0.0 as the release `11.0.0.1`, with a SLSA provenance attestation of
  each archive by its release workflow. Measured through the mirror: the
  SHA-256 and the length of each archive equal the digest of the release
  API and the subject of the attestation; each binary is a static-pie ELF
  with no `PT_INTERP` and no `DT_NEEDED`, linked with musl, and holds
  "QEMU emulator version 11.0.0" and the devices `virtio-9p-pci`, `nvme`,
  `qemu-xhci` and `usb-storage`.
- Not measured: a run of these binaries (no third-party binary runs in
  this session), and a boot of podvm's guests with them.
- The newest stable QEMU is 11.1.3; no static build of it is published
  (T-1014).

## Approach

A new service `hermeticbuild-qemu` in place of `pkgforge-qemu`, in the
shape of `wasmtime-release`: the archive of `qemu-system-x86_64`,
`qemu-system-aarch64` and `qemu-img` for an x86_64 host and the archive of
the data (`share/qemu`), each with its SHA-256 and length, the member and
the SHA-256 and length of each binary, and an `http-sha256` watch of each
archive. A script `scripts/ci/static-qemu.sh` reads the pins from the
service file, fetches each archive with `scripts/ci/fetch-tool.sh`, checks
each binary, and unpacks `share/qemu` beside `bin/`; `guest.yml` runs the
tests of the warm start of `pod-guest` again with that QEMU first on
`PATH`. podvm moves its table of tools to the new pins at its take: its
test of its hosts then needs `github.com` and no more
`api.ghcr.pkgforge.dev`.

## Decision

The owner (2026-11-20, through the coordinator): the prebuilt static QEMU
of `hermeticbuild/qemu-prebuilt`, pinned by version and SHA-256 in place of
the 9.2.0 source, through `scripts/ci/fetch-tool.sh` or the fetch path that
exists; no build of QEMU by podcrates in this entry. Call C852.

## Prove

```sh
cargo test -p pod-services --all-features --test podvm
cargo test -p pod-services --all-features
python3 -I scripts/check-workflows.py
```

On `main`, two runs: the dispatch of `services.yml` with
`service=hermeticbuild-qemu` (`gh workflow run services.yml -f
service=hermeticbuild-qemu`: the live watch of each archive), and the
dispatch of `guest.yml` (`gh workflow run guest.yml`: the steps "Static
QEMU" and "Test the warm start with the static QEMU" pass, and
`a_real_emulator_saves_the_plan_from_qemu_11_1_and_boots_cold_before`
prints "QEMU emulator version 11.0.0: the plan does not save" with the
reason "non-migratable device: .../nvme", and `start` boots cold).

## Correction

2026-11-20: the Prove expected "the plan saves" from QEMU 11.0.0. QEMU
11.0.0 cannot save an NVMe device: `hw/nvme/ctrl.c` at `v11.0.0` has
`.unmigratable = 1`, and the migration of an NVMe device starts at QEMU
11.1.0 (T-1035). `guest.yml` run 44740879451 measured the refusal. The
Prove now expects the refusal and a cold boot.

## Done

2026-11-20 (partial; call C852). The service `hermeticbuild-qemu` (QEMU
11.0.0, the release `11.0.0.1`) replaces `pkgforge-qemu` (QEMU 9.2.0):
the archive of `qemu-system-x86_64`, `qemu-system-aarch64`, `qemu-img`
and the data, each with its SHA-256 and length, each binary with its
member, SHA-256 and length, the fix commit, and a watch of each archive.
`scripts/ci/static-qemu.sh` reads the pins from the service file, fetches
each archive through `scripts/ci/fetch-tool.sh`, checks each binary and
unpacks `share/qemu`; with the archives in its cache it puts the three
binaries in `bin/` and 71 files in `share/qemu` here (it runs no binary
here). `guest.yml` runs the tests of the warm start with it. Test:
`the_static_qemu_is_11_0_0_with_the_fix_of_the_use_after_free`. `cargo
test -p pod-services --all-features` passes 104; `--test podvm` passes 13;
`python3 -I scripts/check-workflows.py` gives 0 faults.

`guest.yml` run 44740879451 (job 136303937939, at `ba40734`): the step
"Static QEMU" passes; in the step "Test the warm start with the static
QEMU" the binary runs and reports "QEMU emulator version 11.0.0", and
`a_real_emulator_saves_and_loads_a_line_of_the_caller` and
`a_real_emulator_saves_and_loads_a_stream` pass on it (the line form and
the plan line with its root disk on AHCI save and load). The test of the
plan line failed: it expected a save of the NVMe root disk from QEMU
11.0.0 (T-1035).

The Prove on `main`: `services.yml` 44739344293 with
`service=hermeticbuild-qemu` (at `8a2cdd9`) passed, each archive at its
SHA-256 and length; `guest.yml` 44750433447 (at `0a795b9`, after T-1035)
passed: the static QEMU 11.0.0 runs `warm::`, the plan line refuses the
save of its NVMe root disk and boots cold, and the line form and the
stream save and load. podvm's take (its table of tools at the new pins,
and `github.com` in place of `api.ghcr.pkgforge.dev` in its test of its
hosts) goes in the hand-off of the next tag. QEMU 11.1, for the save of an
NVMe disk, is T-1014 (PodUtils/static-pkgs).

# T-1014: `pod-services`: a static QEMU of the newest stable point release; the pin of T-1013 is 11.0.0, and 11.0.5 and 11.1.3 are out

**Source:** PodUtils/podvm#618 (COORD-217 of podvm), ask 2; a finding of T-1013
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The pin of T-1013 is QEMU 11.0.0, the only static build of a QEMU after
10.0.4 that a project publishes. QEMU has the stable releases 11.0.1 to
11.0.5 and 11.1.0 to 11.1.3 after it; each holds fixes that 11.0.0 does
not have. No static build of them is published: pkgforge's bincache has
9.2.0 only, and `hermeticbuild/qemu-prebuilt` has 11.0.0 only. QEMU 11.0.x
cannot save an NVMe device, so the pinned QEMU refuses each warm save of
the plan of the Windows guest; QEMU 11.1.0 is the first release that
migrates an NVMe device (T-1035, call C866).

## Premise

- Read: the tags of `qemu/qemu` (`v11.1.3` is the newest stable, `v11.2.0-rc1`
  is the newest tag), the releases of `hermeticbuild/qemu-prebuilt`
  (`11.0.0.0`, `11.0.0.1`) and the bincache metadata of pkgforge.
- Read: the recipe of `hermeticbuild/qemu-prebuilt` (an Alpine container,
  the static libraries of Alpine, a static libslirp, `configure --static`)
  takes any upstream tag.

## Approach

Two ways; take the first that holds: a rebuild of pkgforge's `ppkg.qemu`
at the newest stable (the party of `pkgforge-qemu`; a request to its
maintainers), or a workflow of podcrates that builds the newest stable in
an Alpine container with the recipe of T-1013 and publishes the archives
with their SHA-256 and an attestation. Then move the facts of
`hermeticbuild-qemu` (or a new service) to that release.

## Decision

The owner (2026-11-20, through the coordinator; the ruling "static-pkgs"):
PodUtils/static-pkgs builds the static programs that PodUtils needs. Its
release `qemu-11.1.3` (run 44800211410 of its `release.yml` at `79c5298`)
builds QEMU 11.1.3 with the recipe of T-1013. The new service
`static-pkgs-qemu` replaces `hermeticbuild-qemu`. Call C875.

## Prove

```sh
cargo test -p pod-services --all-features --test podvm
```

On `main`, two runs: the dispatch of `services.yml` with
`service=static-pkgs-qemu` (`gh workflow run services.yml -f
service=static-pkgs-qemu`: the live watch of each archive), then the
dispatch of `guest.yml` (`gh workflow run guest.yml`): the step "Static
QEMU" passes, the step "Test the warm start with the static QEMU" finds
"version 11.1.3", and
`a_real_emulator_saves_the_plan_from_qemu_11_1_and_boots_cold_before`
prints "QEMU emulator version 11.1.3: the plan saves" and passes (the
save of the plan line with its NVMe root disk, and a warm `start` with
the command on a new medium).

## Done

2026-11-20 (partial; call C875). The code: the service
`static-pkgs-qemu` (QEMU 11.1.3, the release `qemu-11.1.3` of
PodUtils/static-pkgs, party PodUtils) replaces `hermeticbuild-qemu`: the
amd64 archive of `qemu-system-x86_64`, `qemu-system-aarch64`, `qemu-img`
and the data, each with its SHA-256 and length, each binary with its
member, SHA-256 and length, the facts `version`, `release`, `nvme-commit`
(`9d378cab537d`) and `fix-commit` (`2865bf1c`), and a watch of each
archive. `scripts/ci/static-qemu.sh` reads the new file; `guest.yml`
checks "version 11.1.3". Test:
`the_static_qemu_is_11_1_3_with_the_migration_of_nvme`.

Verified (C875): each pinned asset against `SHA256SUMS` of the release
and the digest of the release API; `gh attestation verify` of each pinned
archive with the bundle `qemu-11.1.3.attestation.jsonl` and the signer
workflow `PodUtils/static-pkgs/.github/workflows/release.yml` (identity
`@refs/heads/main`, source `79c52984`, run 44800211410); each binary is
static (`scripts/check-static.sh`) and holds the version text 11.1.3; the
upstream tag `v11.1.3` is commit `005c61c0` and holds `9d378cab` (ahead
1038, behind 0) and `2865bf1c` (ahead 8968, behind 0). A copy of
`static-qemu.sh` with no `--version` line puts the three binaries at their
pinned SHA-256 in `bin/` and 116 files in `share/qemu` here. No binary
runs here. The live warm save of the plan is not measured yet.

What remains: the two runs of the Prove on `main`. podvm's take (its
table of tools at the new pins, with the same host `github.com`) goes in
the hand-off of the next tag.

The Prove on `main`: `services.yml` 44806797116 with `service=static-pkgs-qemu` (at `0d4af7e`)
passed, each of the four archives at its SHA-256 and length; `guest.yml` 44809029300 (at `377f4dd`,
the code of `0d4af7e`) passed: the static QEMU 11.1.3 runs `warm::`, and
`a_real_emulator_saves_the_plan_from_qemu_11_1_and_boots_cold_before` saves the plan line with its
NVMe root disk and starts it warm.

2026-11-23, podvm's take: podvm took the three archives of `static-pkgs-qemu` (QEMU 11.1.3) in `4fa56ec` (PodUtils/podvm#645, PodUtils/podvm@T-2066). PodUtils/podvm:crates/podvm-windows/src/tools.rs and the host tests of podvm name the service, and podvm checks each archive and member by its size and SHA-256.

# T-1018: `pod-enter`: `the_tokens_agree_with_the_loader_of_the_host` fails where the test binary is of another machine than the `/bin/true` of the host

**Source:** nightly run 44696810225 at `68fbc96`, the seven jobs `cross` (aarch64 136155413782, armv7 136155413772, arm 136155414039, i686 136155413711, riscv64gc 136155413779, loongarch64 136155413830, powerpc64le 136155413728).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`userland::runpath::tests::the_tokens_agree_with_the_loader_of_the_host`
fails at `crates/pod-enter/src/userland/runpath/tests.rs` in each cross
job: "`$PLATFORM`: ... left: Some("aarch64") right: Some("x86_64")" on
aarch64; `v8l`, `i686`, `loongarch` or `None` against `haswell` on the
others. The test runs the `/bin/true` of the host with `LD_DEBUG=libs`.
The runner is x86_64, so its loader expands `$PLATFORM` for x86_64. The
walk takes `$PLATFORM` from the auxiliary vector of the test process, which
is the emulated machine (QEMU) or i686.

## Premise

- Read: the logs of the seven jobs; the test.
- Measured: a build of the test for `i686-unknown-linux-musl`, run
  natively on x86_64.

## Approach

The test reads the `e_machine` of its own binary and of `/bin/true`
(`abi::Search::read`). When they differ, the test skips with the reason.

## Prove

```sh
cargo test -p pod-enter --all-features --lib runpath
```

## Done

2026-11-20, this commit. `the_tokens_agree_with_the_loader_of_the_host`
compares the machine of `std::env::current_exe()` and of `/bin/true`, and
skips with "/bin/true is of another machine than this test binary" when
they differ. Before the fix, the i686 build of the test (`cargo zigbuild
-p pod-enter --all-features --lib --tests --target
i686-unknown-linux-musl`, run on x86_64) fails as the nightly does. After
it: the i686 build prints the skip line and passes 10 of 10 `runpath`
tests; `cargo test -p pod-enter --all-features --lib runpath` on x86_64
passes 10, with the test checked against the loader of the host (no skip).

# T-1035: `pod-guest`: the live test of the warm start expects QEMU 11.0 to save the NVMe root disk of the plan, and only QEMU 11.1.0 and later migrate an NVMe device

**Source:** `guest.yml` run 44740879451, job 136303937939, at `ba40734`, step "Test the warm start with the static QEMU"
**Category:** defect
**Milestone:** M7
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

In the step "Test the warm start with the static QEMU" the binary of
T-1013 reports "QEMU emulator version 11.0.0", and
`warm::live::a_real_emulator_saves_and_loads_a_line_of_the_caller` and
`warm::live::a_real_emulator_saves_and_loads_a_stream` pass. The test
`a_real_emulator_saves_the_plan_from_qemu_11_and_boots_cold_before` fails
at `crates/pod-guest/src/warm/live.rs`: "QEMU emulator version 11.0.0: the
save of the plan: the emulator cannot save this guest: "non-migratable
device: 0000:00:02.0/nvme"". The test requires a save of the plan line
from each QEMU of major version 11 or more. The guest goes on after the
refusal: `freeze` reads `blocked-reasons` before `stop`. The step before
("Test pod-guest", the QEMU 8.2.2 of the runner) prints the same refusal
and passes.

## Premise

- Read: the log of the job; `crates/pod-guest/src/warm/live.rs`;
  `crates/pod-guest/src/plan.rs` (`argv`: the root disk is
  `nvme,drive=root,serial=wqroot`).
- Read: QEMU `hw/nvme/ctrl.c` at `v8.2.2` and at `v11.0.0`: `nvme_vmstate`
  is `.name = "nvme", .unmigratable = 1`, and `nvme_class_init` sets
  `dc->vmsd = &nvme_vmstate`. So each NVMe controller blocks each
  migration, also a save to `file:`.
- Read: QEMU commit `9d378cab537d70d9e02edc11ff6ded7266c1078e` ("hw/nvme:
  add basic live migration support", after `5320d335fb8d` "hw/nvme: add
  migration blockers for non-supported cases") replaces the unmigratable
  VMState with the state of the controller, its queues and its requests.
  Its limits: one namespace, no CMB, no PMR, no SPDM, no SR-IOV, no FDP;
  the SMART counters are not kept. The plan line has one namespace for
  each controller (`drive=`) and none of these features. The compare of
  GitHub: `v11.1.0` and `v11.1.3` are ahead of the commit and 0 behind;
  `v11.0.0` is 2641 behind; `v11.0.5` diverged (614 ahead, 2641 behind).
  No 11.0.x release holds it: QEMU 11.1.0 is the first release that can
  save the plan line.
- Read: the version 11 comes from PodUtils/podvm@T-1874 (winquick restores
  on QEMU 11.1), through calls C502, C507 and C585 and the Done of T-628.
- Read: podvm at `5c1a58d`, `PodUtils/podvm:crates/podvm/src/windows/doctor_more.rs`:
  `QEMU_WARM: u32 = 11` compares the major version alone, so `podvm
  windows doctor` gives no note for QEMU 11.0.x, which runs each Windows
  guest cold.
- Not measured: a run of the plan line on QEMU 11.1 (no static build of
  11.1 exists, T-1014; this session has no QEMU).

## Approach

The live test compares the major and the minor version with 11.1
(`NVME_SAVES`, which names the QEMU commit). Before 11.1 the save must be
refused (`Unavailable`, a reason that names `nvme`), the guest goes on, and
`start` boots cold (`Cold::Missing`); from 11.1 the save must succeed and
`start` must restore warm with the command on a new medium. A unit test
of the comparison runs with no emulator. The README of `pod-guest`,
`guest.yml` and `tests/windows_keep_live.rs` say 11.1; call C866 corrects
C502, C507 and C585; T-628, T-635 and T-1013 get a Correction. `freeze`
keeps its refusal before the stop. The bus of the root disk of the plan
does not change: Windows has no virtio driver in the box, and a change of
the bus of an installed image needs a new install (the option of T-635).
T-1014 (a static QEMU 11.1) is the way to a warm save of the plan with
the pinned QEMU. podvm must know: the threshold of its doctor is 11.1, and
with the pinned static QEMU 11.0.0 each warm save of the Windows plan is
refused and each run boots cold.

## Prove

```sh
cargo test -p pod-guest --all-features --lib warm
```

On `main`, the dispatch of `guest.yml`: the step "Test the warm start with
the static QEMU" passes and prints "QEMU emulator version 11.0.0: the plan
does not save" with the reason "non-migratable device: .../nvme".

## Done

2026-11-20, this commit (call C866). `warm::live`: `NVME_SAVES` (11.1,
with the QEMU commit) and `saves_nvme`, which compares the major and the
minor version of the emulator. The live test is now
`a_real_emulator_saves_the_plan_from_qemu_11_1_and_boots_cold_before`:
before 11.1 the save must be refused (`Unavailable`, a reason that names
`nvme`) and `start` must boot cold; from 11.1 the save must succeed and
`start` must restore warm; a save before 11.1 and a refusal from 11.1
both fail the test. Test:
`warm::live::the_plan_saves_from_qemu_11_1_and_not_before` (8.2.2 with
the Debian build, 10.2.1, 11.0.0 and 11.0.5 do not save; 11.1.0, 11.1.3
and 12.0.0 save; an empty line does not save). It fails on the gate of the
major version alone ("QEMU emulator version 11.0.0", left true, right
false); the plant `guest-t1035-nvme-saves-from-qemu-11-0` puts that gate
back. The README of `pod-guest`, the comment of `guest.yml` and
`tests/windows_keep_live.rs` say 11.1; calls C502, C507 and C585 name the
correction; T-596, T-628 and T-635 have a Correction; T-1014 is P2 with
the fact. `cargo test -p pod-guest --all-features --lib warm` passes 27
(the three live tests skip here: no QEMU); `cargo test -p pod-guest
--all-features` passes 187, 1 ignored; clippy and `cargo doc` with `-D
warnings` pass.

The live proof is the next dispatch of `guest.yml` on `main`: the step
"Test pod-guest" (QEMU 8.2.2) and the step "Test the warm start with the
static QEMU" (QEMU 11.0.0) pass, and each prints "QEMU emulator version
...: the plan does not save: the emulator cannot save this guest:
"non-migratable device: 0000:00:02.0/nvme"".

# T-1032: `pod-supervise`: a signal of the list to the detached launcher between the start of the payload and its block ends the launcher

**Source:** T-1010 (a finding: the block of the launcher cannot move before the entry).
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The detached launcher of `pod-supervise`
(`crates/pod-supervise/src/launcher/supervise.rs`) blocks
`sys::PROXIED_SIGNALS` after the entry of the caller returns. A signal of
the list to the launcher between the start of the payload and the block
ends the launcher with its default action: a payload of `pod-enter` with
`die_with_parent` ends with it, and another payload stays with no
launcher. A block before the entry is not safe: the entry is a function of
the caller, and an entry with `std::process::Command` of Rust passes the
mask of its thread to the payload (T-1010, Correction; call C862).

## Premise

- Read: `supervise.rs`; `crates/pod-supervise/src/launcher.rs` (`Launch`);
  the test entry of `crates/pod-supervise/tests/lifecycle.rs`.
- Measured: with the block before the entry, the lifecycle test fails at
  `a_signal_reaches_the_payload` (the payload of `Command` blocks SIGTERM).
- Not measured: a signal in the time before the block (a race of
  microseconds).

## Approach

Block the list before the entry, and make the empty mask of the payload
a rule of `Launch`: a function `launcher::clear_mask()` for
`CommandExt::pre_exec` of an entry with `std::process::Command` (the test
entry uses it), and `pod-enter` needs nothing (T-1010). After the entry,
the launcher reads `SigBlk` of `/proc/PID/status` of the payload and kills
and refuses a payload that blocks a signal of the list, with a message
that names the rule: an entry that breaks it fails at its first start, not
at its first signal.

## Prove

```sh
cargo test -p pod-supervise --all-features --test lifecycle
```

## Done

2026-12-02. Commit `ed492b0` (the code and the tests), `bccd480` (the
plants, the README, the release notes) and the commit of this record.

- The Approach is not taken (call C1053). Its check of `SigBlk` refuses a
  correct payload: the pid of a `pod-enter` entry with a PID namespace is
  its init or its relay, which blocks the list by design. The rule of
  `clear_mask` also changes each entry with `std::process::Command` of a
  consumer.
- Done instead: `launcher/catch.rs`. The launcher installs a handler for
  each signal of `sys::PROXIED_SIGNALS` as its first step and unblocks the
  list in its thread. The handler keeps each signal in a mask; in another
  process (a child of the entry before its `execve`) it gives the default
  action. After the block and the signalfd, the launcher sets the default
  action back and gives each kept signal to the payload by
  `sys::proxied_forwards`. A caught signal goes back to its default action
  at `execve`, so the payload starts with the default action and no block,
  also when the thread of the caller blocked the list (the defect of
  C862). `pod-supervise` takes `libc` for `sigaction` with its restorer.
- Tests: `tests/lifecycle.rs` has 10 steps.
  `a_signal_to_the_launcher_before_its_block_reaches_the_payload` (the
  entry sends SIGTERM to the launcher before the spawn; the record is
  `Exited` 143; before the fix the launcher ended and the start failed)
  and `a_caller_that_blocks_the_list_gives_no_block_to_the_payload`
  (before the fix the payload did not end at SIGTERM). The lifecycle ran
  4 times with no failure. Plants `supervise-t1032-no-catch-before-the-block`,
  `supervise-t1032-caught-signal-not-given` and
  `supervise-t1032-caller-block-kept` are caught; the plants
  `supervise-launcher-signal-list-short` and
  `supervise-t582-launcher-keeps-the-end` follow the changed code and are
  caught.
- Not verified: a payload of `pod-enter` on a namespace rung with a
  signal in the window (no test starts one from the launcher); a target
  other than x86_64.

# T-1033: `pod-enter`: podvm's two rules for the take of `check_exec_argv` and `check_exec_guest`: a rule over a volume, and the `#!` chain (PodUtils/podvm#613)

**Source:** PodUtils/podvm#613 (COORD-215 of podvm), ask 4
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm's ask 4, "Two more rules, for the take of `check_exec_argv` and
`check_exec_guest`" (PodUtils/podvm@T-2014 and PodUtils/podvm@T-2015):

- "A rule on a guest path that holds a volume gives the same access to
  the host path of each volume under it (lexical, at a component
  boundary, as the interposer matches). Before, `read=/` on a rung with
  no chroot did not reach `-v S:/sc`." podvm:
  `podvm_enter::confine::host_spec` and `volumes_under`.
- "The exec of a `#!` script checks each interpreter of the chain (up to
  4 levels, then ELOOP), and the loader rule on the arguments that the
  kernel gives the last interpreter." podvm:
  `PodUtils/podvm:crates/podvm-dispatch/src/script.rs`.

## Premise

- Read: podvm at its `main` head (`5c1a58d`, after `627ae99`):
  `PodUtils/podvm:crates/podvm-enter/src/confine.rs` (`host_spec`,
  `volumes_under`, `check_first`) and
  `PodUtils/podvm:crates/podvm-dispatch/src/script.rs` (`chain`, `lead`,
  `DEPTH`); `crates/pod-enter/src/confine.rs` (`compile`, `table_vars`)
  and `crates/pod-enter/src/confine/program.rs` (`each_file`,
  `MOST_SCRIPTS`); `fs/exec.c` of Linux v6.18 (`exec_binprm`: "This
  allows 4 levels of binfmt rewrites", then `if (depth > 5) return
  -ELOOP`).
- Measured on Linux 6.18: a chain of five `#!` scripts that ends in
  `/bin/echo` runs; a chain of six gives "bad interpreter: Too many levels
  of symbolic links" (`ELOOP`).

## Approach

1. Find where `pod-enter` turns a guest rule into host rules, and apply
   the rule of the volumes there, with a test of `read=/` and a volume
   `S:/sc`.
2. Compare the `#!` walk of `each_file` with podvm's `chain`: the depth,
   the argv of the kernel for the last interpreter, and the loader rule.
   Fix each difference from the kernel.

## Prove

```sh
cargo test -p pod-enter --all-features --lib confine::program
cargo test -p pod-enter --all-features --test confine
```

## Done

2026-11-20, commit 68b23e20 (call C864).

1. The rule over a volume: `pod-enter` turns no guest rule into host
   rules. On the entry with no chroot `confine::compile` (no root),
   `table_vars` and `check_exec_guest` take the host paths of
   `Plan.confine`, and podvm's `host_spec` applies `volumes_under` there,
   so the take of `check_exec_guest` keeps the rule. On the namespace rung
   Landlock walks from a file of a bind up through its mount point: the
   step `a_rule_on_the_root_covers_a_volume_under_it` of
   `crates/pod-enter/tests/confine/mounts.rs` reads `/sc/f` of a volume
   `S:/sc` with `read=/` (0) and with `read=/var` (-13).
2. The `#!` chain: the argv of the kernel for the last interpreter (the
   argument of the last level, then each interpreter and argument above
   it, the script as invoked, the arguments) and the loader rule on it
   agree with podvm's `script::chain` and `lead`. The depth did not agree
   with the kernel: Linux 6.18 runs five `#!` lines and refuses a sixth;
   `each_file` followed four. `MOST_SCRIPTS` is 5. podvm's
   `script::DEPTH` is 4: it refuses a chain of five that the kernel runs.

Test: `confine::program::tests::a_chain_of_five_scripts_takes_the_rule_and_a_sixth_level_is_eloop`.
Before the fix: "more than 4 levels of #! interpreters (ELOOP)" for the
chain of five. After it: `cargo test -p pod-enter --all-features --lib
confine::program` passes 3, `cargo test -p pod-enter --all-features
--test confine` passes 17. The plant `enter-script-chain-four-levels` is
caught.

# T-1036: `pod-supervise`: `end_tree` waits on one pidfd at a time, so a tree with the init of a PID namespace and a second process of it waits the whole `TREE_KILL_MS` (PodUtils/podvm#624)

**Source:** PodUtils/podvm#624 (COORD-218 of podvm, PodUtils/podvm@T-2018)
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podvm's ask: "`pod_supervise::launcher::tree::end_tree` sends SIGKILL to
each descendant, then waits on one pidfd at a time, and it reaps only at
the next round. Take a payload that is the parent of the init of a PID
namespace and of a second process of that namespace: the init of a PID
namespace ends only when each process of its namespace is reaped; the
second process is a zombie child of the launcher. So the launcher waits
the 5 s of `TREE_KILL_MS`." podvm measured `rm -f` at 5.0 s, and the
record kept "1 process(es) of its tree stayed". The ask: "One `ppoll` over
each pidfd of the tree, and a reap after each wake. Then the end of one
process lets the next end without the bound." podvm no longer has the
case (its supervisor of an init run is PID 1 of its own PID namespace);
the fault stays for a consumer with the same shape of tree.

## Premise

- Read: `crates/pod-supervise/src/launcher/tree.rs` (`end_tree`: a
  `ppoll` on each pidfd in turn, each up to the bound; the reap is the
  `sweep` at the start of the next round).
- Read: Linux `zap_pid_ns_processes` (`kernel/pid_namespace.c`): the init
  of a PID namespace that ends waits until the count of the pids of its
  namespace falls to its own, and a zombie keeps its pid until its parent
  reaps it. The pidfd of the init is readable only after that wait.
- Not measured before the test: the order of the pids of the tree (the
  wait blocks in either order, as the reap comes only in the next round).

## Approach

After the SIGKILL of each process of the tree, open a pidfd of each, and
wait in one `ppoll` over all of them up to the bound. After each wake,
reap each ended child (`sweep`) and drop each pidfd that is readable;
then wait again on the rest. A reap of the second process lets the init
end, and its pidfd wakes the next `ppoll`. A test of
`crates/pod-supervise/tests/tree.rs` builds the tree: the entry of the
payload calls `unshare(CLONE_NEWUSER | CLONE_NEWPID)` before its `exec`,
so the two children of the payload are the init and the second process
of a new PID namespace; the payload exits and the launcher ends the tree.
The run must end well below `TREE_KILL_MS` with the count 0. A host with
no user namespace skips the step with the reason.

## Prove

```sh
cargo test -p pod-supervise --all-features --test tree
```

## Done

2026-11-20, this commit. `launcher::tree::wait_ended`: after the SIGKILL
of each process of the tree, one `ppoll` over the pidfd of each, a reap
(`sweep`) after each wake, and the drop of each readable pidfd, up to the
bound. Test: the step
`a_pid_namespace_init_and_its_second_process_end_well_below_the_bound`
of `crates/pod-supervise/tests/tree.rs` (the entry calls
`unshare(CLONE_NEWUSER | CLONE_NEWPID)` before its `exec`; the payload
starts two children, the init and a second process of the new namespace,
and exits). Before the fix: "residual_processes: Count(1) } after
5.049907625s". After it: the count 0 in 118 ms (bound: half of
`TREE_KILL_MS`), as root and as uid 65534. `scripts/ci/userns-tests.sh`
runs `tests/tree.rs` with a user namespace (a skip fails there); the plant
`supervise-tree-one-pidfd-at-a-time` puts the wait on one pidfd at a time
back, and the test prints "Count(1)". `cargo test -p pod-supervise
--all-features`: 34 unit tests and 1 sweep test pass, `foreground`,
`lifecycle` and `tree` pass 8 steps each; clippy with `-D warnings`
passes. A test step's misplaced doc comment
(`the_state_is_private_under_umask_022`) moved to its function.

# T-1037: `pod-guest`: `qmp::Monitor` waits 5 s for one answer with no bound of the caller and no read of a late answer, so a slow `query-migrate` fails a save (PodUtils/podvm#618)

**Source:** PodUtils/podvm#618 (COORD-217 of podvm, PodUtils/podvm@T-2008), ask 3
**Category:** defect
**Milestone:** M7
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm's ask 3, "A bound of the caller for one answer of
`pod_guest::qmp::Monitor`": "`Monitor` waits 5 s for one answer, with no
bound that the caller sets, and no read can go on after it. QEMU answers
no request while it holds its lock for the last part of a migration.
podvm reads a missing answer of `query-migrate` as a failed migration. A
save of the state failed in 1 of 2 runs under KVM on a hosted runner"
(podvm `kvm.yml` run 44709519610; "an estimate from the code, not a
measure"). The ask: "a bound of the caller for one answer, and a read
that waits for the late answer of a request that was sent already."

The same fault is in this crate: `pod_guest::warm::line::freeze` polls
`query-migrate` with `Monitor::ask`, and an answer later than 5 s fails
the save before the bound of the caller (`Freeze::wait`). `running`
drops the connection at a late answer of `query-status`. A timed-out read
also loses the part of a line that it read, and the next request can
read the late answer of the request before it as its own.

## Premise

- Read: `crates/pod-guest/src/qmp.rs` (`connect` sets a read timeout of
  5 s; `ask` skips each event and takes the first other line as the
  answer); `crates/pod-guest/src/warm/line.rs` (`freeze`, `migrate`,
  `running`); podvm at `bb48c6e`:
  `PodUtils/podvm:crates/podvm/src/machine/guest/state/save.rs` (its
  `migrate` and `running` call `Monitor::ask`; its requests are JSON of
  `serde_json`, and its stand-ins of the monitor parse each request).
- Read: QMP echoes the `id` member of a request in its answer; an event
  has no `id`. With no out-of-band execution, QMP answers in the order of
  the requests.
- Not measured: the time of an answer of a real QEMU at the end of a
  migration under KVM (podvm's reading is an estimate).

## Approach

`Monitor` gives each request an `id` (`"pod-qmp-N"`, at the end of the
object) and keeps the ids that have no answer. A read takes the answer of
its own request: by its `id`, or, from a monitor that sends no ids, by
the order of the requests. It keeps each event in a queue
(`take_events`), and it keeps a part of a line through a timeout. New
items beside the old ones: `ANSWER_WAIT` (5 s, the default),
`set_answer_wait`, `ask_within` (one request with the bound of the
caller) and `late` (the answer of the last request that had no answer in
its bound). `freeze` polls `query-migrate` and `running` polls
`query-status` with the rest of the bound of the caller (at least
`ANSWER_WAIT`). Tests with a stand-in of the monitor that answers after
6 s, with an event before the answer: `freeze` and `running` must end
well; `late` must give the answer, and the next request its own answer.

## Prove

```sh
cargo test -p pod-guest --all-features --lib qmp
cargo test -p pod-guest --all-features --lib warm::line
```

## Done

2026-11-20, this commit. `qmp::Monitor` (now in
`crates/pod-guest/src/qmp/monitor.rs`): each request gets the member
`"id":"pod-qmp-N"` at its end; an answer is matched by its `id`, or by the
order of the requests where the monitor gives back none; a late answer of
an earlier request is skipped; each event goes to a queue
(`take_events`, at most `EVENTS_KEPT` = 256); a part of a line stays
through a bound. New items beside the old ones: `ANSWER_WAIT` (5 s, the
default), `set_answer_wait`, `ask_within`, `late`, `owes`. `freeze` (its
`migrate` and each poll of `query-migrate`) and `running` (each
`query-status`, on the same connection) wait up to the rest of the bound
of the caller, `ANSWER_WAIT` at least; a poll of `query-migrate` with no
answer in the bound sends `migrate_cancel` (`Timeout`). Tests:
`warm::line::tests_late::a_late_answer_of_query_migrate_within_the_bound_is_no_failure`
and
`warm::line::tests_late::a_late_answer_of_query_status_within_the_bound_is_no_failure`
(a stand-in that answers after 6 s with a `MIGRATION` event before the
answer, and the bound of the caller 24 s). Before the fix: the save failed
with "qmp read: Resource temporarily unavailable (os error 11)" (class
`Timeout`), and the load with "the load did not end within 24s". Also
`qmp::tests::late::a_late_answer_is_read_after_its_bound_with_the_event_before_it`
and
`qmp::tests::late::the_next_request_does_not_read_the_late_answer_of_the_one_before`
(each with and with no `id` given back, the answer in two parts around a
pause), and
`qmp::tests::an_id_goes_at_the_end_of_a_request_and_is_read_back_from_an_answer`.
The plant `guest-qmp-poll-fixed-answer-wait` puts the fixed 5 s wait of
one poll back; both `tests_late` tests fail. `Watch::Screen` of
`crates/pod-guest/src/ready.rs` holds a `Box<Screen>` (clippy
`large_enum_variant`: a `Monitor` is larger now). `cargo test -p pod-guest
--all-features`: 192 passed, 1 ignored; clippy and `cargo doc` with `-D
warnings` pass. podvm: a type of podvm that holds a `Monitor` in an enum
can get the same clippy finding.

# T-1045: `pod-supervise`: a streamed read of a log: a copy of a range in pieces, the tail found from the end, a byte bound of a follow (PodUtils/podvm#631)

**Source:** PodUtils/podvm#631 (COORD-221 of podvm, PodUtils/podvm@T-2046, for PodUtils/podrunner#333), ask 1
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm's ask: "Today `logs` returns one `Vec`, `follow_tail` reads the
whole log to find the tail, and `append_from` reads the new bytes with
`read_to_end`. A log of 200 MB costs 200 MB of memory." podvm's copy is
`PodUtils/podvm:crates/podvm-supervise/src/stream.rs`, with its tests in
`PodUtils/podvm:crates/podvm-supervise/src/stream/tests.rs`. The ask: "`copy_range`:
copy a range of the log in pieces of 64 KiB. `tail_start`: find the start
of the last N lines, with reads back from the end in pieces. Its test
holds it against `pod_supervise::tail_offset` for each text, line count
and piece size. A byte limit for `follow_from` (podvm's `Capped` writer).
`open_log` with `O_NOFOLLOW`." podvm drops `stream.rs` when it takes the
version of `pod-supervise` that has these.

## Premise

- Read: `crates/pod-supervise/src/logs.rs` (`logs` reads the whole file
  with `std::fs::read`; `follow_tail` calls `logs`, then `tail_offset`;
  `append_from` opens with `O_NOFOLLOW` and reads with `read_to_end`).
- Read: PodUtils/podvm at `6ab9e93` (the commit of PodUtils/podvm@T-2046; the ask names
  `9b0ab99`, which is not on a branch of PodUtils/podvm):
  `PodUtils/podvm:crates/podvm-supervise/src/stream.rs` (blob `7468cd5a`),
  `PodUtils/podvm:crates/podvm-supervise/src/stream/tests.rs` (blob `0fa57fc4`), and its
  users `PodUtils/podvm:crates/podvm/src/lifecycle/logs.rs` (`copy_log`, the follow
  with `Capped`) and `PodUtils/podvm:crates/podvm/src/windows/machine/view.rs` (the
  serial log of a machine through `stream::open` and `copy_range`).
- Found: `logs` reads the log through a link (`std::fs::read` follows
  it), where `append_from` refuses a link at the same path.
- Not measured: the time of a tail of many lines in a large log (a read
  back from the end costs the bytes of those lines).

## Approach

Port `stream.rs` as `pod_supervise::stream`: `CHUNK` (64 KiB), `Fault`,
`open` (no link followed; no file is `None`), `open_log::<X>(s, want)`
(the file and its length at the open), `tail_start` and `tail_start_by`,
`copy_range`, `Capped`, and the new `copy_tail` (the tail, then the copy,
podvm's `copy_log` with no words). Add `logs::follow_from_limit` (a
follow through `Capped` that ends with `Ok` at the bound). Move `logs`,
`follow_tail` and `append_from` onto `open` and `copy_range`: no read
holds more than one piece but `logs`, whose `Vec` is its contract.
Tests: the ported tests; a reader that counts each read, on a log of
4 MiB: the tail of 3 lines reads at most 2 pieces, and a copy reads and
writes at most one piece at a time; `follow_tail` on a log larger than a
piece gives the tail of the whole read; `follow_from_limit` stops at the
bound; `logs` refuses a link at the log.

## Prove

```sh
cargo test -p pod-supervise --all-features --lib
```

## Done

2026-11-20, this commit. `pod_supervise::stream` (`crates/pod-supervise/src/stream.rs`,
from podvm's `stream.rs` at `6ab9e93`, `SOURCES`): `CHUNK` (64 KiB),
`Fault`, `open` (`O_NOFOLLOW`), `open_log::<X>(&s, want)`, `tail_start`,
`tail_start_by`, `copy_range`, `Capped` (with `left`), and the new
`copy_tail` (the tail, then the copy). `logs::follow_from_limit` (re-exported
at the root) follows through `Capped` and gives `Ok(count)` at the bound.
`follow_tail` finds its tail with `tail_start` and copies it with
`copy_range`; the poll (`append_from`) copies to the length at the open with
`copy_range`. `logs` keeps its `Vec` and now opens with `O_NOFOLLOW` (it read
through a link before). Tests: the 5 ported tests of podvm in
`stream::tests`, and
`stream::tests::the_tail_and_the_copy_of_a_large_log_read_one_piece_at_a_time`
(a log of 4 MiB: the tail of 3 lines reads at most 2 pieces, each read and
write is one piece at most),
`stream::tests::the_copy_of_a_tail_is_the_tail_of_the_whole_read`,
`logs::tests::follow_tail_of_a_log_larger_than_a_piece_writes_the_tail_of_the_whole_read`,
`logs::tests::follow_from_limit_ends_at_the_bound_while_the_container_runs`
and `logs::tests::a_link_at_the_log_is_refused_by_each_read` (fails on the
`logs` before this change). The plants
`supervise-stream-copy-in-one-read`, `supervise-stream-tail-reads-the-whole-log`
and `supervise-stream-open-follows-a-link` are caught. `cargo test -p
pod-supervise --all-features`: 44 unit tests passed; `foreground`,
`lifecycle` and `tree` 8 steps each; `sweep` 1. Clippy and `cargo doc` with
`-D warnings` pass. `check-sources.py` with a clone of podvm: 0 changes.
podvm drops `PodUtils/podvm:crates/podvm-supervise/src/stream.rs` and its tests (the
adoption map of `crates/pod-supervise/README.md`).

2026-11-23, podvm's take: podvm took `pod_supervise::stream` and `follow_from_limit` in `93524ce` (PodUtils/podvm#645, PodUtils/podvm@T-2046), and removed PodUtils/podvm:crates/podvm-supervise/src/stream.rs and its tests. `crates/pod-supervise/SOURCES` has `taken 93524ce` in the block of the stream: `check-sources.py` with a clone of podvm gives 0 changes.

# T-1046: `pod-incus`: a read of a file in pieces to a writer, with a `Range` and a byte bound of the caller (PodUtils/podvm#631)

**Source:** PodUtils/podvm#631 (COORD-221 of podvm, PodUtils/podvm@T-2046, for PodUtils/podrunner#333), ask 2
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm's ask: "`get_file` reads the whole answer, up to `max_body`
(64 MiB). A caller can send no `Range` header, and it cannot read the body
in parts. podvm's `logs --podvm-tier=incus` therefore holds the log in
memory and refuses a log over 64 MiB. Please add a read that gives the
body in parts, to a writer, or a ranged read. podvm then removes its
64 MiB bound."

## Premise

- Read: `crates/pod-incus/src/files.rs` (`get_file` through
  `Client::raw`, which reads the body whole, `max_body` at most) and
  `crates/pod-incus/src/attach.rs` (a head, then `pod_proxy::http::Body`
  as a reader).
- Read: lxc/incus at `845f3817` (`main`) and at `v6.0.0`:
  `internal/server/response/response.go` (`fileResponse::Render` gives a
  single file with `http.ServeContent`, so a `Range` of one part gets 206
  with `Content-Range`, and a range past the end gets 416 with
  `Content-Range: bytes */SIZE`) and `cmd/incusd/instance_file.go` (a
  file and a link are a `FileResponse`, with the headers `X-Incus-*`; a
  directory is a sync answer).
- Read: `parse_content_range` of `pod_guest::fetch` (the one parse of a
  `Content-Range` of the workspace).
- Read: podvm at `6ab9e93`: `PodUtils/podvm:crates/podvm/src/incus/logs.rs` (`copy`: a
  whole `get_file` on each poll, a write of the bytes past the offset).
- Not measured: a real incusd (the stand-in of the tests answers as
  `ServeContent` does).

## Approach

`Client::get_file_to(name, path, range, limit, out)`: `GET` with
`Range: bytes=START-` (or `START-END`), the head, then the body through
`pod_proxy::http::Body` in pieces of 64 KiB to a `std::io::Write`, at
most `limit` bytes and at most the range. It gives `FileRead`: the meta,
the offset of the first byte, the count written, the size of the file
where the answer gives it, and whether the read came to the end of the
range. A 416 is an empty read with the size. A server that ignores the
`Range` (200) gets the bytes before the start passed over. A directory is
a usage error. A write of the caller that fails is the new
`ErrorKind::Output`. `parse_content_range` moves to
`pod_core::http1` (the ruling "Shared code"); `pod_guest::fetch` keeps
its names as a re-export. The stand-in of the tests answers a `Range` as
`ServeContent`, and can ignore it. Tests: the whole file; a range from an
offset; a range with an end and a bound; a start at the end (416); a
server that ignores the range; the bound of `max_body` at 4 KiB and a file
of 1 MiB that `get_file` refuses and `get_file_to` gives in writes of at
most 64 KiB; a writer that fails.

## Prove

```sh
cargo test -p pod-incus --all-features --test files
cargo test -p pod-core --all-features --lib http1
cargo test -p pod-guest --all-features --lib fetch
```

## Done

2026-11-20, this commit. `Client::get_file_to(name, path, range, limit,
out)` (`crates/pod-incus/src/files/read.rs`): a `GET` with `Range:
bytes=START-` or `bytes=START-LAST` (none for the whole file), the head, then
the body through `pod_proxy::http::Body` in pieces of `files::PIECE`
(64 KiB) to a `std::io::Write`, at most `limit` bytes and at most the range,
with no bound of `max_body`. `ByteRange { start, end }`, `FileRead { meta,
start, written, size, ended }`. A 416 is an empty read with the size of
`Content-Range: bytes */SIZE`; a 200 to a range passes over the bytes
before the start; a 206 whose range starts after the start asked is
`Protocol`; a directory is `Usage`; a write of `out` that fails is the new
`ErrorKind::Output` (the enum is `non_exhaustive`). The error of an answer
that is not good is `client::refused`, shared with `Client::raw`.
`parse_content_range` and `Span` move to `pod_core::http1`
(`crates/pod-core/src/http1/range.rs`, with their test);
`pod_guest::fetch` re-exports them. The stand-in answers a `Range` as
`http.ServeContent` (206, 416), or ignores it with `ignore_range`. Tests of
`tests/files.rs`: `a_read_in_pieces_gives_the_whole_file_with_its_meta_and_size`,
`a_range_and_a_bound_give_the_slice_of_the_whole_read` (7 cases, each with
and with no `Range` honoured), `a_start_at_the_end_is_an_empty_read_with_the_size`,
`a_file_larger_than_max_body_is_read_in_pieces` (`max_body` 4 KiB: `get_file`
fails, `get_file_to` gives 1 MiB in writes of one piece at most) and
`a_writer_that_fails_a_directory_and_a_missing_path_are_errors_by_name`. The
plants `incus-file-read-holds-the-body` and
`incus-file-read-ignored-range-not-skipped` are caught. `cargo test -p
pod-incus --all-features`: 52 passed (`files` 9); `-p pod-core`: lib 84
passed; `-p pod-guest`: lib 191 passed, 1 ignored. Clippy and `cargo doc`
with `-D warnings` pass for the four crates. podvm: `logs
--podvm-tier=incus` reads `get_file_to(name, LOG, Some(ByteRange::from(seen)),
left, out)` on each poll and drops its bound of 64 MiB; a `size` below
`seen` sets its offset back.

2026-11-23, podvm's take: podvm took the ranged read in `93524ce` (PodUtils/podvm@T-2046): `logs --podvm-tier=incus` reads the log with `Client::get_file_to` in pieces, with no bound of 64 MiB.

# T-1056: `pod-guest`: `qmp::Monitor::connect` puts no bound on the `connect()` itself, so a connect to the full queue of the monitor of QEMU waits in the kernel with no end (PodUtils/podvm#633)

**Source:** PodUtils/podvm#633 (COORD-222 of podvm, PodUtils/podvm@T-2048), asks 1 and 2
**Category:** defect
**Milestone:** M7
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm (`kvm.yml` run 44786700578): "a run of `--podvm-init=image` on
podvm's machine tier hung 900 s with no line." The facts of podvm (TCG,
QEMU 8.2.2, the emulator stopped by `SIGSTOP` for 8 s during the save):
"QEMU serves one monitor client at a time. Its QMP socket listens with a
backlog of 1 (`ss -xl`: `LISTEN 2 1`)." "podvm's save opened a new
connection to the monitor when `query-migrate` gave no answer in 5 s, with
the old one still open. The second connection waited in the queue. The
third `connect()` waited in the kernel (`unix_stream_connect` →
`unix_wait_for_peer`) with no bound." "`Monitor::connect(path, timeout)`
of `pod-guest` (v0.79.0 and v0.80.0) bounds the reads, but not the
`connect()` itself."

Ask 1: "`Monitor::connect` with a bound on the `connect()` itself: a
non-blocking connect and a poll for writable, or the thread form of
podvm. Also one line that says that the queue of the monitor is full,
where that is the cause." Ask 2: "In the docs of `Monitor`: a caller must
drop a connection before it opens a new one to the same QEMU." podvm
takes `ask_within` and `late` when a tag has them with this bound.

## Premise

- Read: `crates/pod-guest/src/qmp/monitor.rs` (`connect` calls
  `UnixStream::connect`, which blocks; the bound `wait` is the wait for
  the socket file only; the greeting has the bound `ANSWER_WAIT`);
  `crates/pod-guest/src/warm/line.rs` (`freeze` holds one connection from
  the check of `blocked-reasons` to `cont`; `running` drops its connection
  before it makes a new one); `crates/pod-guest/src/warm/state.rs`
  (`restore`: `load` drops the connection of `running`, then one new
  connection for the medium); podvm at `867f79e`:
  `PodUtils/podvm:crates/podvm/src/machine/guest/state/save.rs` (each
  connect in a thread that the caller waits for with a bound).
- Read: Linux `net/unix/af_unix.c`, `unix_stream_connect`: with
  `O_NONBLOCK` a connect to a full queue gives `EAGAIN` at once; a Unix
  stream socket has no connect in progress (`EINPROGRESS`). A socket file
  with no listener gives `ECONNREFUSED`, no file gives `ENOENT`. A queued
  connection that the client closes stays in the queue until the server
  takes it.
- Not measured: the queue of a real QEMU here (podvm read `LISTEN 2 1`).

## Approach

Each try of `Monitor::connect` is a connect with `O_NONBLOCK` (a
`socket2::Socket`, then blocking again for the reads): it ends at once. A
try that fails is made again each 100 ms until `wait`. At the bound, the
line tells the cause of the last try: `EAGAIN`, the queue of the monitor
is full; `ENOENT`, the socket never appeared; `ECONNREFUSED`, no emulator
listens. A greeting that does not come within `ANSWER_WAIT` says that the
connection waits in the queue behind another one. The docs of `Monitor`
and of `qmp` say that a caller drops a connection before it opens a new
one to the same emulator. A test: a listener with a backlog of 1 whose
queue is full; `Monitor::connect` must end within its bound with the line
of the full queue, not at the time limit of the test.

## Prove

```sh
cargo test -p pod-guest --all-features --lib qmp
sh scripts/plant-each.sh guest-qmp-connect-waits-in-the-kernel
```

## Done

2026-11-21, this commit. `Monitor::connect(path, wait)`
(`crates/pod-guest/src/qmp/monitor.rs`): each try is a connect with
`O_NONBLOCK` of a `socket2::Socket` (then blocking again for the reads),
which ends at once; a try that fails is made again each 100 ms up to
`wait` (a zero `wait` is one try). At the bound the `Class::Timeout` line
tells the cause of the last try: `EAGAIN`, "the queue of the QMP socket
PATH is full for Ns: the emulator serves one client at a time and queues
one more, so other connections to it are open; close them before a new
one"; `ENOENT`, "never appeared"; `ECONNREFUSED`, "no emulator listens on
it". A greeting that does not come within `ANSWER_WAIT` says that the
connection waits behind another open connection. The docs of `Monitor`,
of `qmp` and of `crates/pod-guest/README.md` say that a caller drops its
connection before it opens a new one. Read: `warm::line::freeze` holds one
connection from the check to `cont`; `running` drops its connection
before a new one; `warm::restore` drops the connection of `load` before
the one of the medium; no change. New dependency: `socket2` 0.6 (already
in the lock file). Tests (`crates/pod-guest/src/qmp/tests/queue.rs`):
`qmp::tests::queue::a_connect_to_a_full_queue_ends_within_its_bound_and_says_the_queue_is_full`
(a listener with a backlog of 1 whose queue is full; the bound 300 ms),
`qmp::tests::queue::a_missing_socket_and_a_socket_with_no_listener_each_have_their_line`
and `qmp::tests::queue::a_connection_in_the_queue_gets_no_greeting_and_says_why`.
Before the fix the first fails with "the connect did not end in 20s: it
waits in the kernel", and the other two fail on their lines. The plant
`guest-qmp-connect-waits-in-the-kernel` (a blocking connect) is caught.
`cargo test -p pod-guest --all-features`: lib 197 passed, 1 ignored;
clippy and `cargo doc` with `-D warnings` pass. podvm: `Monitor::connect`
with its bound replaces the thread of its `connect`, and `ask_within` and
`late` read a late answer on the same connection.

2026-11-23, podvm's take: podvm took the bounded `Monitor::connect` in `8fd14c2` (PodUtils/podvm#645, PodUtils/podvm@T-2051). Its own thread around the connect is gone. The wait for a loaded guest, `save::running` of podvm, stays in podvm: it needs the `Child` of the emulator.

# T-1057: `pod-guest`: the tests of `warm::line` have no stand-in of the monitor of QEMU with one client and a queue of one connection (PodUtils/podvm#633)

**Source:** PodUtils/podvm#633 (COORD-222 of podvm, PodUtils/podvm@T-2048), ask 3
**Category:** defect
**Milestone:** M7
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

Ask 3: "The rows of `tests_monitor.rs` for the tests of
`pod_guest::warm` (`save`, `running`), so that `warm::line` holds them.
podvm takes `warm::line` (#618) only when it holds them; until then it
keeps its own save." podvm's stand-in "acts as QEMU does: one client, a
backlog of 1, the late answer on the same connection (`Peer::Late`), and
a peer that fills the queue and never answers (`Peer::Hangs`)."

The stand-ins of `crates/pod-guest/src/warm/line/tests.rs` and
`crates/pod-guest/src/warm/line/tests_late.rs` bind with the backlog of
`std` (128): a second connection while one is open gets its greeting at
the next accept, and no connect waits. So no test shows that `freeze`
keeps one connection, or that `save` and `running` end within their
bounds where the monitor answers nothing and its queue is full.

## Premise

- Read: podvm at `867f79e`,
  `PodUtils/podvm:crates/podvm/src/machine/guest/state/tests_monitor.rs`
  (blob `81ea50fb`): the rows `Late` (the first `query-migrate` answers
  after 5.6 s on the same connection; the next client is taken when the
  first one closed) and `Hangs` (at the first `query-migrate` the stand-in
  fills its queue with two connections and answers nothing).
- Read: `freeze` asks `query-migrate` before the stop (the check of
  `blocked-reasons`), and podvm's save does not. So the rows here act at
  the first `query-migrate` after the `migrate`.
- Not measured: a real QEMU (the rows are a stand-in).

## Approach

A new test file `crates/pod-guest/src/warm/line/tests_queue.rs` with a
stand-in of the monitor: `listen` with a backlog of 1, one client at a
time, each client counted. Rows: `Late` (the save ends well on one
connection; then `running` gets a second client and a late
`query-status`), `Hangs` (the save ends within its bound with a timeout,
on one connection; `running` then ends within its bound with the line of
the full queue), `Full` (the queue is full from the start: the save fails
before the stop, and the guest goes on). Each call runs in a thread with
a time limit, so a wait with no bound fails the test. Record the import in
`crates/pod-guest/SOURCES`.

## Prove

```sh
cargo test -p pod-guest --all-features --lib warm::line::tests_queue
```

## Done

2026-11-21, this commit. `crates/pod-guest/src/warm/line/tests_queue.rs`:
a stand-in of the monitor with `listen` and a backlog of 1
(`qmp::tests::queue::qemu_listener`), one client at a time, each client
counted; each save and load runs in a thread with a time limit of 60 s.
Tests:
`warm::line::tests_queue::a_late_answer_on_a_monitor_of_one_client_keeps_one_connection`
(`Late`: the save ends well on one client; `running` then gets the second
client and its late `query-status`),
`warm::line::tests_queue::a_monitor_that_hangs_with_a_full_queue_ends_the_save_and_the_load_within_their_bounds`
(`Hangs`: the save ends with `Timeout` on one client and leaves no file;
`running` ends at its bound of 1 s with the line of the full queue) and
`warm::line::tests_queue::a_full_queue_fails_the_save_before_the_stop_and_the_load_at_its_bound`
(`Full`: the save fails before the stop and the guest goes on). Before the
fix of T-1056 the rows `Hangs` and `Full` fail with "the load did not end
in 60s" and "the save did not end in 60s"; the row `Late` passes on the
code before: `freeze` already kept one connection. The import is in
`crates/pod-guest/SOURCES` (podvm `867f79e`, blob `81ea50fb`).
`cargo test -p pod-guest --all-features`: lib 197 passed, 1 ignored.

2026-11-23, podvm's take: podvm took `pod_guest::warm::line` (`save`, `check`, `Inputs`) in `8fd14c2` (PodUtils/podvm@T-2051). Its stand-in PodUtils/podvm:crates/podvm/src/machine/guest/state/tests_monitor.rs stays in podvm as the test of its save against the crate. `crates/pod-guest/SOURCES` has `taken 4fa56ec` in the block of that file: `check-sources.py` with a clone of podvm gives 0 changes.

# T-1080: `pod-enter`: `E2BIG` at `execve` gives 127 ("not found"), and a search of the path keeps the errno of its last candidate, so a program that was found and refused does not give 126 (PodUtils/podvm#639)

**Source:** PodUtils/podvm#639 (COORD-225 of podvm, PodUtils/podvm@T-2062)
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm: "A run whose environment is too large (`--env-file` with a value
of 1 MB) fails at `execve` with E2BIG. `pod-enter` gives exit 127 ("not
found"), on the namespace rung and on the userland rung. The command was
found; the kernel refused the call. docker's table and podvm's manual
give 126 for "found, not invocable"." The ask: "`invocable_but_refused`
in `pod-enter/src/status.rs` takes errno 7 (E2BIG), beside the codes that
it takes now, with a row in its test." podvm reads the text `E2BIG (7)`
of the error now, and drops that read when it takes the tag with this
row.

## Premise

- Read: `crates/pod-enter/src/status.rs` (`invocable_but_refused` takes
  `EPERM`, `ENOEXEC`, `EACCES`, `EISDIR` and `ETXTBSY`; `step_failure`
  gives 126 or 127 for the steps 4, 5 and 6: the candidates of the chroot
  and the namespace rungs, the memfd, the argv of the userland rung). No
  test reads the table.
- Read: `crates/pod-enter/src/launch.rs`, the loop of the candidates: it
  sends the errno of the last candidate. A file that was found and
  refused in `/bin`, then an absent `/usr/bin/NAME`, sends `ENOENT`, so
  the table never sees the refusal.
- Read: execve(2): `E2BIG`, `ELIBBAD` (a bad format of the ELF
  interpreter), `EINVAL` (an ELF with more than one interpreter) are
  answers about a file that was found. bash gives 126 for each errno but
  `ENOENT`; glibc `execvp` goes on after `EACCES` and the absent kinds,
  and stops at another errno.
- Read: Linux 6.8 and later open the file before the check of the size
  of the strings; an older kernel gives `E2BIG` also for a path with no
  file, so a too-large environment gives 126 there for each path.
- Measured: on Linux 6.18, a value of 1 MiB in the environment gives
  `E2BIG` at `execve` of a file that exists.
- `Errno::name` of `pod-hostprobe` has no name for `ENOEXEC` and
  `ELIBBAD` (it writes `E8`, `E80`).

## Approach

`invocable_but_refused` takes `E2BIG` (7), `EINVAL` (22) and `ELIBBAD`
(80) beside the codes that it takes now, with the meaning of each errno in
its doc. The loop of the candidates keeps the first errno of a file that
was found and refused over the errno of a later absent path, and stops
there as `execvp` does, except at `EACCES`. `Errno::name` names `ENOEXEC`
and `ELIBBAD`. Tests: a table of each errno, its name and its code for the
steps 4, 5 and 6; a real `execve` with a value of 1 MiB on the namespace
rung (a search of the path with an absent second candidate) and on the
userland rung; a file with no execute permission before an absent
candidate. `scripts/ci/root-enter-confine-tests.sh` and
`scripts/ci/userns-tests.sh` run the test file, where a skip fails. Two
plants: one takes `E2BIG` out of the table, one keeps the errno of the
last candidate.

## Prove

```sh
cargo test -p pod-enter --all-features --lib status::tests
cargo test -p pod-enter --all-features --test exec_refused
sh scripts/plant-each.sh enter-exec-e2big-not-found
sh scripts/plant-each.sh enter-exec-candidate-refusal-masked
```

## Done

2026-11-21, this commit. `invocable_but_refused`
(`crates/pod-enter/src/status.rs`) takes `E2BIG` (7), the ask, and also
`EINVAL` (22, an ELF with more than one interpreter) and `ELIBBAD` (80, an
ELF interpreter with a bad format): each is an answer about a file that
was found, and each gave 127 before. Now 126 for `EPERM`, `E2BIG`,
`ENOEXEC`, `EACCES`, `EISDIR`, `EINVAL`, `ETXTBSY` and `ELIBBAD`; 127 stays
for `ENOENT`, `ENOTDIR`, `ENAMETOOLONG`, `ELOOP` (the resolution of the
path) and the failures of the host (`ENOMEM`, `EIO`, `EMFILE`, `ENFILE`,
`EFAULT`). The text keeps the form `E2BIG (7)`. A second defect of the same
kind: the loop of the candidates of the chroot and the namespace rungs
(`crates/pod-enter/src/launch.rs`) sent the errno of its last candidate,
so a file that was found and refused in `/bin` before an absent
`/usr/bin/NAME` gave `ENOENT` and 127. The loop keeps the errno of the
refused file and stops there, as `execvp`; only `EACCES` lets the search
go on. Each path of an exec reaches the one table: the candidates (step
4), the memfd (step 5) and the argv of the userland rung (step 6). A `#!`
script whose interpreter is absent gives `ENOENT` and 127, as bash.
`Errno::name` of `pod-hostprobe` names `ENOEXEC` and `ELIBBAD`. Tests:
`status::tests::each_errno_of_a_refused_execve_gives_the_code_of_the_shell`
(each errno, its name and its code at the steps 4, 5 and 6) and
`crates/pod-enter/tests/exec_refused.rs`:
`a_too_large_environment_on_the_namespace_rung_is_found_and_not_invocable`
(a real `execve` with a value of 1 MiB, a search of the path with an absent
second candidate),
`a_too_large_environment_on_the_userland_rung_is_found_and_not_invocable`
and `a_program_with_no_execute_permission_before_an_absent_one_is_not_invocable`.
On the code before the fix the three tests of `exec_refused.rs` fail with
127 (`ENOENT (2)` on the namespace rung, `E2BIG (7)` on the userland
rung). They pass as root and as uid 65534 through a user namespace.
`scripts/ci/root-enter-confine-tests.sh` and `scripts/ci/userns-tests.sh`
run `exec_refused.rs`, where a skip fails. Plants:
`enter-exec-e2big-not-found` (`E2BIG` out of the table) and
`enter-exec-candidate-refusal-masked` (the errno of the last candidate);
each is caught; `sh scripts/plant-each.sh --apply`: 0 stale. The test plan
of `ns_pid` moved to `crate::tests::plain_plan`, so the new test adds no
clone. `cargo test --workspace --all-features` passes (pod-enter lib 266,
pod-hostprobe lib 180). podvm can drop its read of the text `E2BIG (7)`
when it takes the tag with this entry.

2026-11-23, podvm's take: podvm took the tag with this entry in `0eb10b2a` (PodUtils/podvm#645, PodUtils/podvm@T-2062). Its read of the text `E2BIG (7)` in `podvm_enter::ExitCode` is gone, and an oversized `--env-file` exits 126 as root and as uid 1000.

# T-1086: `pod-extract`: a layer of GNU tar `--acls` is refused whole, as the PAX record `SCHILY.acl.access` holds a newline byte (PodUtils/podvm#643)

**Source:** PodUtils/podvm#643 (COORD-227 of podvm, PodUtils/podvm@T-2065), for PodUtils/podrunner#339, asks 1 to 3
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm: "podrunner's `hosted-boot.yml` run 44853306687, with podvm
0.2.0-beta.37 on podcrates v0.79.0: `podvm run -d` exits 125: refusing
layer sha256:35dce01a…f027: the entry "the PAX header member at byte 0"
is not extractable because the PAX record "SCHILY.acl.access" has a
newline byte, which the tar reader cuts. The layer is refused whole." The
layer comes from GNU tar `--format=posix --xattrs --acls`, which writes an
ACL in its long text form, one entry on each line. The value is valid PAX.

The cause: `split` of `crates/pod-extract/src/pax.rs` keeps
`SCHILY.xattr.`, `path` and `linkpath`, and gives each other record to the
`tar` reader; a value with a newline byte in such a record is refused.

Ask 1: "A record that the crate does not use and that the `tar` reader
does not need (`SCHILY.acl.access`, `SCHILY.acl.default`, and the other
`SCHILY.*` and vendor keys) does not go on to the `tar` reader, newline or
not. The layer extracts." Ask 2: "Best: the crate applies them. It
converts the long text form to `system.posix_acl_access` and
`system.posix_acl_default` (the binary form of `acl_to_xattr`), and sets
them through the path of `SCHILY.xattr.*`, with the same count of set and
not set. At least: the crate drops them, and the result of the layer
counts each dropped ACL." "podrunner needs the modes of the files; the
mode bits stay in each case." Ask 3: "A table test of the records of
`split`: a newline in each kind of key (used, passed on, dropped, an
ACL)."

## Premise

- Read: `crates/pod-extract/src/pax.rs` (`split`), `crates/pod-extract/src/xattr.rs`
  (`read`, the bounds), `crates/pod-extract/src/apply.rs` (the header
  fields that the crate reads: `uid`, `gid`, `mode`, the path and the link
  name); the `tar` crate 0.4.46: `archive.rs` applies the PAX records
  `size`, `uid` and `gid`, and `entry.rs` reads `path` and `linkpath`; it
  reads no other key, and it reads no `GNU.sparse.` key.
- Measured on this host with GNU tar 1.35 and ACLs set through
  `setxattr` on ext4: `--format=posix --xattrs --acls` writes
  `SCHILY.acl.access` with names (`user:ubuntu:rw-`) and a last newline,
  and also `SCHILY.xattr.system.posix_acl_access` in the binary form;
  `--numeric-owner` writes ids. `-S` with each `--sparse-version` (0.0,
  0.1, 1.0) writes `GNU.sparse.` records that the `tar` crate does not
  read: the file comes out with its data and no holes, under its name
  (0.0) or `GNUSparseFile.N/NAME` (0.1, 1.0).
- Read: Linux `include/uapi/linux/posix_acl_xattr.h` and
  `include/uapi/linux/posix_acl.h` (version 2; `e_tag` and `e_perm` as
  `__le16`, `e_id` as `__le32`; the tags 0x01 to 0x20); libarchive
  `archive_write_set_format_pax.c` (`SCHILY.acl.access` with commas and the
  id after the permissions; `LIBARCHIVE.xattr.` and `SCHILY.xattr.` both
  by default).
- Not measured: the layer of podrunner's run.

## Approach

`split` puts each key in one class. The crate uses `SCHILY.xattr.`,
`SCHILY.acl.`, `path` and `linkpath`; the `tar` reader needs `size`,
`uid`, `gid`, `path` and `linkpath`; a `GNU.sparse.` key refuses the
layer with its cause (the file comes out wrong; T-1087); each other key is
dropped, with any byte. A new module `acl` converts the text form of an
ACL (newlines or commas, a comment after `#`, the id after a name) to the
binary form of the kernel, sorted by tag and id, after the rules of
acl(5). `xattr::read` adds the converted ACL as the attribute
`system.posix_acl_access` or `system.posix_acl_default`, inside the same
bounds; the binary record of the same ACL holds when the entry has one.
A name with no id is not mapped (the name comes from the user database
of the writer): the ACL is named as not set, as an ACL that does not
convert. The mode of the entry is set after its attributes, as before.

## Prove

```sh
cargo test -p pod-extract --all-features --lib
sh scripts/plant-each.sh extract-t1086-acl-text-dropped extract-t1086-sparse-not-refused
```

## Done

2026-11-21, this commit. `pax::split` puts each key in one class (the
module doc of `crates/pod-extract/src/pax.rs` and the README of the crate
list them): `SCHILY.xattr.` and `SCHILY.acl.` go to `Member::xattrs`;
`path` and `linkpath` go to the member, and to the `tar` reader with no
newline byte; `size`, `uid` and `gid` go to the `tar` reader, and a `uid`
or a `gid` with a newline byte refuses the layer; a `GNU.sparse.` key
refuses the layer ("marks a GNU sparse file, which this crate does not
read"); each other key is dropped. The new module `acl` (`to_xattr`,
`attribute`, `ACCESS`, `DEFAULT`, `PAX_PREFIX`, `ENTRIES_MAX`) converts
the text forms of GNU tar, libarchive and star to the binary form, and
`xattr::read` sets it as each other attribute: no new field in the
result, the counts `xattrs.set` and `xattrs.unset` hold each ACL. The
binary record of the same ACL holds; an ACL with a name and no id, one
that is not valid and an NFSv4 ACL (`SCHILY.acl.ace`) are named as not
set, with the cause and no value. Tests:
`pax::tests::each_class_of_pax_record_goes_to_its_reader_with_a_newline_byte_or_none`
(ask 3: 30 rows),
`pax::tests::a_layer_of_gnu_tar_with_acls_reads_and_each_acl_is_one_attribute`
(the records of GNU tar 1.35 `--xattrs --acls`),
`acl::tests::the_text_forms_of_gnu_tar_and_libarchive_give_the_binary_form_of_the_kernel`
(the bytes that Linux gave), `acl::tests::an_acl_that_does_not_convert_says_why`
and `drive::acls::the_acls_of_gnu_tar_are_set_or_named_and_the_modes_stay`
(an access ACL and a default ACL on disk as root on ext4, an ACL with a
name named, the modes 0664 and 0660 kept). Before the fix the table test
and the test of the layer of GNU tar fail with "has a newline byte, which
the tar reader cuts", and the test of the drive fails with the same
refusal. The real archives of GNU tar 1.35 (`--xattrs --acls`, with and
with no `--numeric-owner`) extract with 3 attributes set and 0 not set;
the sparse archives of versions 0.0, 0.1 and 1.0 are refused with the
cause. The plants `extract-t1086-acl-text-dropped` and
`extract-t1086-sparse-not-refused` are caught.
`cargo test -p pod-extract --all-features`: lib 102 passed. Call C899.

2026-11-23, podvm's take: podvm took the ACLs of a layer in `0eb10b2a` (PodUtils/podvm#645, PodUtils/podvm@T-2065). A layer of GNU tar `--format=posix --xattrs --acls` extracts with its ACLs, as the caller and as uid 1000; the test of podvm is `a_layer_with_the_acls_of_gnu_tar_extracts_with_its_modes` (PodUtils/podvm:crates/podvm/tests/extract_modes.rs). The image of the incus tier keeps only `security.capability` and `user.*`, so an ACL does not reach an incus instance.

# T-1087: `pod-extract`: a GNU sparse file of the PAX form (`GNU.sparse.`) refuses its layer, as the `tar` reader does not read it

**Source:** T-1086 (a finding of its work)
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

GNU tar `-S --format=posix` writes a sparse file with the PAX records
`GNU.sparse.` (versions 0.0, 0.1 and 1.0). The `tar` crate 0.4.46 reads
none of them: it gives the data of the file with no holes, under its name
(0.0) or under `GNUSparseFile.N/NAME` (0.1, 1.0), and for 1.0 with the map
at the start of the data. T-1086 refuses such a layer with its cause, so
no file comes out wrong; a layer with a sparse file does not extract.

## Premise

- Measured with GNU tar 1.35, `-S --sparse-version=0.0`, `0.1` and `1.0`
  on a file of 1 MiB with 4 KiB of data: the records
  `GNU.sparse.size`, `numblocks`, `offset` and `numbytes` (0.0);
  `GNU.sparse.name` and `map` (0.1); `GNU.sparse.major`, `minor`, `name`
  and `realsize`, and the map in the data (1.0).
- Not read: Go `archive/tar` `readGNUSparsePAXHeaders`, the reference
  reader of the three versions.

## Approach

Read the map of each version (the records, or the decimal lines at the
start of the data for 1.0) by its length, with a bound on the entries and
a check that the regions are in order and inside the real size. Take the
name from `GNU.sparse.name`. Write each region at its offset through the
descriptor of the file and set the real size with `ftruncate`, so each
hole stays a hole. Refuse a map that does not parse.

## Prove

```sh
cargo test -p pod-extract --all-features --lib pax
```

## Done

2026-11-24, this commit. The new module `sparse` reads the map of each
version: `sparse::Records` takes the `GNU.sparse.` records in `pax::split`
(0.0: `size`, `numblocks`, then `offset` and `numbytes` in turn; 0.1:
`size`, `numblocks`, `map`, `name`; 1.0: `major=1`, `minor=0`, `name`,
`realsize`), and `GNU.sparse.name` is the path of the member in any order.
None of these records goes to the `tar` reader. `sparse::layout`, in
`apply_layer` before the file is made, reads the map of 1.0 from the start
of the data (decimal lines, whole blocks, the rest of the last block is
padding), checks each region (in order, inside the real size, no overflow)
and checks that the regions hold each byte of the data after the map. The
write (`crates/pod-extract/src/apply_content.rs`) puts each region at its
offset with `pwrite` and sets the real size with `ftruncate`, so each hole
stays a hole. Bounds: `REGIONS_MAX` (262144 regions), `MAP_MAX` (a map in
the data of 1 MiB, the bound of a PAX header), 20 digits for each number,
a real size up to `i64::MAX`. A version that is not 0.0, 0.1 or 1.0, a
`GNU.sparse.` key that GNU tar does not write, a map that does not parse
or does not hold, and a map on an entry that is not a regular file refuse
the layer (`Refusal::Member`, with the cause). Call C925.

The format facts: the GNU tar manual, "PAX Format, Versions 0.0 and 0.1"
and "PAX Format, Version 1.0" (gnu.org, read 2026-11-24); libarchive
`tar(5)` at `v3.8.1`, the `GNU.sparse.*` keys; the checks of the regions
follow Go `archive/tar` `validateSparseEntries`. Measured: GNU tar 1.35
`-S --format=posix --sparse-version=0.0`, `0.1` and `1.0` on a file of
1 MiB with `hello` at byte 499712 and `tail` at byte 700000 writes the
records and the map that the tests build from bytes; the three real
archives extract through the crate with the same content and 16 blocks of
512 bytes on disk.

Tests (`crates/pod-extract/src/sparse/tests.rs`):
`sparse::tests::each_version_of_a_gnu_sparse_file_of_pax_extracts_with_its_holes`,
`sparse::tests::a_gnu_sparse_map_of_pax_that_does_not_hold_is_refused`
(19 cases), `sparse::tests::a_gnu_sparse_map_of_pax_on_an_entry_that_is_not_a_file_is_refused`,
`sparse::tests::the_gnu_sparse_records_of_pax_give_the_map_and_the_name`.
Before the change the first fails with "version 0.0: refusing layer
sha256:layer0: the entry "the PAX header member at byte 0" is not
extractable because the PAX record "GNU.sparse.size" marks a GNU sparse
file, which this crate does not read", and the refusal tests fail as each
refusal has that one cause. The plant `extract-t1087-sparse-map-not-applied`
(the map is not applied) is caught; the plant
`extract-t1086-sparse-not-refused` now drops the `GNU.sparse.` records,
and is caught. `cargo test -p pod-extract --all-features --lib pax`: 14
passed; `cargo test -p pod-extract --all-features`: lib 110 passed.

For the hand-off: `pax::Member` has the new field `sparse`
(`Option<sparse::Sparse>`); a caller that builds a `Member` with a struct
literal adds it (podvm builds none). The new public module `sparse` is
additive.

# T-1088: `pod-extract`: the attributes of an archive of libarchive with `xattrheader=LIBARCHIVE` are dropped with no word

**Source:** T-1086 (a finding of its work)
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

libarchive writes each extended attribute twice by default:
`LIBARCHIVE.xattr.NAME` (the name URL-encoded, the value in base64) and
`SCHILY.xattr.NAME`. The crate reads `SCHILY.xattr.` and drops
`LIBARCHIVE.` (T-1086). An archive of `bsdtar --options
xattrheader=LIBARCHIVE` has `LIBARCHIVE.xattr.` records alone: each of its
attributes is lost, and no count names it.

## Premise

- Read: libarchive `archive_write_set_format_pax.c`: the default flags
  `WRITE_LIBARCHIVE_XATTR | WRITE_SCHILY_XATTR`; the option `xattrheader`
  (`ALL`, `SCHILY`, `LIBARCHIVE`).
- Not measured: an archive of `bsdtar` (no `bsdtar` on the host).

## Approach

In `xattr::read`, decode a `LIBARCHIVE.xattr.` record (the name by its
percent escapes, the value from base64) when the entry has no
`SCHILY.xattr.` record of the same name, and set it inside the same
bounds; name a record that does not decode as not set.

## Prove

```sh
cargo test -p pod-extract --all-features --lib xattr
```

## Done

2026-11-24, this commit. `pax::split` puts each `LIBARCHIVE.xattr.`
record in `Member::xattrs`. `xattr::read` reads the `SCHILY.xattr.`
records first, then each `LIBARCHIVE.xattr.` record whose decoded name has
no record yet: the name by its percent escapes (a `%` with no two hex
digits stays, as libarchive `url_decode` reads it), the value from base64
with or without padding (the `base64` crate of the workspace,
`STANDARD_NO_PAD_INDIFFERENT`). The decoded attribute takes the same
checks and bounds as a `SCHILY.xattr.` record (`take`), and each record
counts in `RECORDS_MAX`. A value that does not decode is named as not set,
with the cause and no value. The new constant `xattr::LIBARCHIVE_PREFIX`.
Call C925.

The format facts: libarchive `tar(5)` at `v3.8.1` (`LIBARCHIVE.xattr.`:
the name URL-encoded, each non-ASCII byte, `=` and `%` as `%` and two
uppercase hex digits; the value in base 64); libarchive
`archive_write_set_format_pax.c` at `v3.8.1` (the default flags
`WRITE_LIBARCHIVE_XATTR | WRITE_SCHILY_XATTR`, the option `xattrheader`
with `ALL`, `SCHILY`, `LIBARCHIVE`; `url_encode` escapes each byte below
33 or above 126; `base64_encode` writes no padding);
`archive_read_support_format_tar.c` at `v3.8.1` (`url_decode`,
`base64_decode`). Not measured: an archive of `bsdtar` (no `bsdtar` on the
host); the tests build its records from bytes.

Tests (`crates/pod-extract/src/drive/xattrs.rs`):
`drive::xattrs::a_libarchive_xattr_record_alone_is_read_from_its_base64_value`,
`drive::xattrs::a_schily_xattr_record_holds_over_its_libarchive_twin`,
`drive::xattrs::a_libarchive_xattr_record_that_does_not_decode_is_named_and_not_set`,
`drive::xattrs::a_layer_of_libarchive_xattr_records_alone_sets_or_names_each_attribute`;
the row `LIBARCHIVE.xattr.user.a` of
`pax::tests::each_class_of_pax_record_goes_to_its_reader_with_a_newline_byte_or_none`
now goes to the member. Before the change the first fails with
"assertion `left == right` failed, left: [], right:
[("security.capability", ...), ("user.a=b%c d", ...), ...]", and the test
of the layer with "left: 0, right: 1" (no attribute set or named). The
plant `extract-t1088-libarchive-xattr-dropped` is caught.
`cargo test -p pod-extract --all-features --lib xattr`: 7 passed.

For the hand-off: no break. `xattr::read` now also sets the attributes of
`LIBARCHIVE.xattr.` records alone, so a layer of `bsdtar --options
xattrheader=LIBARCHIVE` gives more set or named attributes than before.

# T-1094: `pod-confine`: the changes of podvm to the files of the loader (port review, `upstream.yml` 45024358679)

**Source:** the run 45024358679 of `upstream.yml` (the job `sources`, 2026-11-22).
**Category:** chore
**Milestone:** M7
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The step "Each source against its default branch" of the job `sources`
is red:

```text
pod-confine: changed PodUtils/podvm:crates/podvm-interpose/src/exec/ldso.rs -> crates/pod-confine/src/loader.rs
pod-confine: changed PodUtils/podvm:crates/podvm-interpose/src/exec/tests_t1984.rs -> crates/pod-confine/tests/loader.rs
check-sources: pod-confine: PodUtils/podvm at cdbcaa6: 2 files, 2 changes
```

The podvm commits are `e864b31` (musl's loader by the name of its libc)
and `c659ae6` (PodUtils/podvm@T-2050, PodUtils/podvm#613: the handler of
the syscall tier takes `pod_confine::loader`, and the interposer keeps
the crate's file as it is).

## Premise

- Read: `crates/pod-confine/SOURCES`; a clone of podvm at its `main` head
  (`4d8da41`); `git diff cdbcaa6 HEAD` of the two files; the commit
  messages of `e864b31` and `c659ae6`; PodUtils/podvm#613.
- Measured: podvm's `ldso.rs` at `c659ae6` and at its head is byte for
  byte `crates/pod-confine/src/loader.rs` (`diff` gives no line; blob
  `e6676db`). The table test of podvm's `tests_t1984.rs` has two names
  that `crates/pod-confine/tests/loader.rs` does not have:
  `/usr/lib/musl/lib/libc.so` (a loader) and
  `/lib/x86_64-linux-gnu/libcrypt.so.1` (not a loader). The other tests
  of the file are of the interposer and stay in podvm.

## Approach

1. Port each fix of the two files. The code has none to port: podvm took
   the crate's file. Take the two new names of the table.
2. Show that the name `libc.so` fails on a rule with no `libc.so` arm.
3. Move the block of `crates/pod-confine/SOURCES` to `c659ae6` with the
   blob id of each file at that commit (`git ls-tree`).

## Prove

```sh
cargo test -p pod-confine --all-features --test loader
python3 -I scripts/check-sources.py --clone PodUtils/podvm=PODVM pod-confine
```

## Done

2026-11-23. `crates/pod-confine/tests/loader.rs`: the table of
`the_program_of_the_loader_is_each_argument_that_a_loader_can_run` has 15
names (`/usr/lib/musl/lib/libc.so` true,
`/lib/x86_64-linux-gnu/libcrypt.so.1` false). With the arm
`base == b"libc.so"` removed from `is_loader`, the test fails on
`/usr/lib/musl/lib/libc.so`; with the code of `main`, it passes.
`crates/pod-confine/SOURCES`: the podvm block is at `c659ae6`, blobs
`e6676db` (`ldso.rs`) and `995f974` (`tests_t1984.rs`); the comment says
that the interposer keeps a copy of `src/loader.rs`, so a change of its
`ldso.rs` is a fix to port. `check-sources.py` with a clone of podvm:
"pod-confine: PodUtils/podvm at c659ae6: 2 files, 0 changes". The check
of each crate against the consumers' heads found one other change
(T-1097). `pod-manual` gives 0 changes with the `taken` lines of its
`SOURCES`: the Prove of T-863 (open) passes.

# T-1112: `pod-enter`: the init of a PID namespace and the relay of a join show the command line and the environment of the caller to the payload, and a payload of the same user can trace them (PodUtils/podvm#646)

**Source:** PodUtils/podvm#646 (COORD-230 of podvm, PodUtils/podvm@T-2054)
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm: "On the namespace rung two processes of `pod-enter` stay in the PID
namespace of the payload: (1) the init of `Plan::pid_namespace`
(`ns_pid`, a fork of the launcher for `run -d`), pid 1 of the container;
(2) the relay of `spawn_joined` (the join of `exec` into a running
container). Each is a fork with no exec, so `/proc/PID/cmdline` and
`/proc/PID/environ` show the parent's strings: the payload reads podvm's
whole argv (values of `-e`, secrets) and the caller's environment
(tokens). Both are dumpable, so a payload with the same ids can ptrace
them and read that memory." Measured by podvm as uid 1000: pid 1 showed
`podvm run -d --name pv -e SECRET=... ...`, and `/proc/1/environ` gave the
variables of the caller. podvm hides them on its side
(PodUtils/podvm:crates/podvm-enter/src/title.rs at `80a955af`: `hide`,
`restore`, `blank_in_place`), with two gaps that only `pod-enter` can
close: the pty relay of an exec as uid 0 with `-t` has more than one
thread, and `hide` refuses a process of more threads; both processes stay
dumpable. The ask: in the init and in the relay, after the maps of the
user namespace and before the fork of the payload, while the process has
one thread, set a title and an empty environment with
`prctl(PR_SET_MM, PR_SET_MM_MAP)` (`exe_fd` -1) and the name with
`PR_SET_NAME`; where the kernel refuses, write NUL over the command line
and the environment in place; set `PR_SET_DUMPABLE` 0 where the design
allows; a field of the plan gives the title; take `title.rs` as the one
copy in podcrates.

## Premise

- Read: `crates/pod-enter/src/launch.rs`: the child of each entry is a
  `clone` of the caller, so it has one thread whatever the threads of the
  caller (the relay of the pty of podvm). The init and the relay are that
  child after `ns_pid::Pid::split`, which comes after the limits and the
  confinement.
- Read: PodUtils/podvm:crates/podvm-enter/src/title.rs at `80a955af`
  (blob `7d5ca7a`): it reads the map from `/proc/self/stat`, the break
  with `brk(0)`, and points `arg_start` to `env_end` at a title on the
  heap (the kernel reads these files with `FOLL_ANON`).
- Read: Linux `kernel/sys.c`: `PR_SET_MM_MAP` with `exe_fd` -1 needs no
  capability; `check_data_rlimit` compares the break with `RLIMIT_DATA`,
  so the title goes before the limits of the plan. `kernel/nsproxy.c`:
  `setns` on a pidfd asks `ptrace_may_access(PTRACE_MODE_READ_REALCREDS)`;
  a process that is not dumpable passes it only for a caller with
  `CAP_SYS_PTRACE` in the user namespace of its memory, which a fork keeps
  (the namespace of the caller).
- Read: the tests of the PID namespace (`crates/pod-enter/tests/userns/pid.rs`)
  join the run through the pidfd of its init, as podvm does.
- Read: `crates/pod-enter/src/ns_join.rs`: `setns(CLONE_NEWPID)` moves
  the children of the relay into the PID namespace of the run, not the
  relay. So the payload of an exec does not see the relay in its `/proc`
  (its parent pid is 0); the caller and the other processes of the
  caller's user see it on the host.
- Not measured: a kernel with no `CONFIG_CHECKPOINT_RESTORE`.

## Approach

`pod_enter::title` takes podvm's file (the same items, the calls of
`pod_hostprobe::sys` in place of `prctl` and `syscall`), with its tests,
and adds `Shown`: the parent reads the map and makes the title before the
fork; the child sets it after the root change and the working directory
(after the maps of each user namespace), before the rules, the limits, the
confinement and the fork of the payload. A refused map writes NUL over the
command line and the environment. `Plan::relay_title` gives the title;
`None` is the product of `Plan::names` (call C910). The relay of a join is
not dumpable; the init is not dumpable where the rung makes no user
namespace; the init in a user namespace of the rung stays dumpable, as the
join of a caller with no capabilities opens it (T-1113).
`pod_hostprobe::sys` gets `set_dumpable`, `set_name`, `name_of_thread`,
`brk_now` and `set_mm_map`; `pod-lab` takes `set_dumpable`. A live test as
root and as the caller with no capabilities, and a plant.

## Prove

```sh
cargo test -p pod-enter --all-features --lib title::tests
cargo test -p pod-enter --all-features --test userns the_init_and_the_relay_show_a_title_and_no_environment
sh scripts/ci/userns-tests.sh
sh scripts/plant-each.sh enter-pid-init-shows-the-caller
```

## Done

2026-11-23, this commit. `pod_enter::title` (`crates/pod-enter/src/title.rs`,
tests in `crates/pod-enter/src/title/tests.rs`) is the one copy of
podvm's `title.rs` (blob `7d5ca7a` at `80a955af`, a block of its own in
`crates/pod-enter/SOURCES`): `hide`, `restore`, `blank_in_place`, `Map`,
`map_of`, `titled`, `Refused`, with the raw calls of `pod_hostprobe::sys`
(`set_mm_map`, `set_name`, `name_of_thread`, `brk_now`, `set_dumpable`;
`pod-lab`'s `not_dumpable` takes `set_dumpable`). Items 1 and 2 of the ask:
the child of the entry (one thread, also where the caller has the threads
of a pty) sets the title and an empty environment with `PR_SET_MM_MAP` and
the name with `PR_SET_NAME`, after the maps of each user namespace and the
root change, before the rules, the limits, the confinement and the fork of
the payload; a refused map writes NUL over the strings in place.
`Plan::relay_title` gives the title; `None` is `Plan::names.product`
(call C910). Item 3: the relay of a join is not dumpable, and the init is
not dumpable where the rung makes no user namespace; the init in a user
namespace of the rung stays dumpable (T-1113). A finding: the relay of a
join is not in the PID namespace of the run (`setns(CLONE_NEWPID)` moves
its children only), so the payload of an exec does not see it; the
caller's user sees it on the host. Tests:
`title::tests::the_title_and_the_dump_flag_follow_the_fork`,
`title::tests::a_hidden_process_shows_its_title_and_no_environment` and
`title::tests::the_map_is_read_from_the_fields_of_proc_stat` (podvm's two
tests), and
`the_init_and_the_relay_show_a_title_and_no_environment`
(`crates/pod-enter/tests/userns/pid.rs`, as root and as uid 65534): the
payload reads in `/proc/1` the title of the plan, or `pod-enter` with no
title, as the command line and the name, and an empty environment; the
caller reads `unit-exec` in `/proc/PID` of the relay, and as uid 65534
the environment of the relay is refused and its `/proc/PID/environ`
belongs to root. On the code before the fix the test fails with exit 51
("the init shows pod-enter"). With a static busybox, `tests/userns.rs`
passes as root and as uid 65534 (15 tests, no skip line), also the joins
of a run with an init that is not dumpable (root) and that is
(uid 65534). `cargo test -p pod-enter --all-features`: lib 269 passed,
1 ignored; `pod-hostprobe` lib 180; `pod-lab` lib 69. Plant:
`enter-pid-init-shows-the-caller` (the title not set). podvm can drop its
`hide` around `spawn_selected` and `spawn_joined`, give
`relay_title`, and take `pod_enter::title` for its own processes.

# T-1113: `pod-enter`: the init of a PID namespace in a user namespace of the rung stays dumpable, so a payload of the same caller can trace it and read the memory of the caller

**Source:** T-1112 (PodUtils/podvm#646)
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The init of `Plan::pid_namespace` is a fork of the caller with no exec.
T-1112 gives it a title and no environment in `/proc/PID`, but where the
rung makes a user namespace (a caller with no capabilities) it stays
dumpable. Its memory is a copy of the memory of the caller: the bytes of
the command line and of the environment stay on its stack after
`PR_SET_MM_MAP`, and its heap holds what the caller parsed (the values of
`-e`, a token of the environment). The payload is the same user and holds
`CAP_SYS_PTRACE` over that user namespace only, not over the namespace of
the memory of the init (the namespace of the caller), so `PR_SET_DUMPABLE`
0 would stop `ptrace` and `process_vm_readv`. But a join of an exec opens
the namespaces of the run through the pidfd of the init
(`setns(pidfd, ...)`), and the kernel refuses that to a caller with no
capabilities where the init is not dumpable.

## Premise

- Read: Linux `kernel/nsproxy.c` (`validate_nsset`: `ptrace_may_access`
  of the target), `kernel/ptrace.c` (`__ptrace_may_access`: a target that
  is not dumpable needs `CAP_SYS_PTRACE` in `mm->user_ns`), and
  `fs/proc/base.c` (the files of `/proc/PID` of a process that is not
  dumpable belong to root).
- Read: `crates/pod-enter/src/title.rs` (`Shown::of` keeps this init
  dumpable) and `crates/pod-enter/src/ns_join.rs` (the join takes the
  pidfd of the caller).
- Not measured: the refusal of the join of a caller with no capabilities
  to an init that is not dumpable.

## Approach

Make the join open the namespaces of a process of the run that stays
dumpable: `spawn_joined` finds the payload (pid 2) of the init of the
pidfd (`/proc/PID/task/PID/children`, read before the fork, then a pidfd
of that pid and a check that its parent is still the init), or the caller
keeps a pidfd of the payload (`Child`). Then the init becomes not
dumpable in each case. Also write NUL over the bytes of the old command
line and environment after the map takes, where they are on the stack.
Measure first that the join of a caller with no capabilities fails on an
init that is not dumpable. Test: as the caller with no capabilities the
payload cannot read `/proc/1/environ` or `/proc/1/mem`, and an exec still
joins the run.

## Decision

Call C916: the join opens the payload (pid 2) in place of the init only
where this process cannot open the namespaces of the init; a caller with
`CAP_SYS_PTRACE` (root) opens the init, as before. Not taken: the caller
keeps a pidfd of the payload (`Child`: a detached run of podvm keeps a
host pid, not a descriptor), the init gives descriptors of its
namespaces over a socket (a server in the loop of the init, which the
payload of the same user can also reach), and `PR_SET_DUMPABLE` 1 around
a handshake (a `ptrace` attach in that window stays after the flag goes
back to 0).

## Prove

```sh
cargo test -p pod-enter --all-features --lib ns_join::tests title::tests
cargo test -p pod-enter --all-features --test userns the_init_and_the_relay_show_a_title_and_no_environment
sh scripts/ci/userns-tests.sh
sh scripts/plant-each.sh enter-pid-init-dumpable enter-pid-join-opens-the-init
```

## Done

2026-11-23, this commit. Measured first (uid 65534, Linux 6.18): with the
init not dumpable and the join of the pidfd of the init, each join of
`tests/userns.rs` falls back with "setns(pidfd, CLONE_NEWNS) (EPERM
(1))". The step is `CLONE_NEWNS` alone, as `other_user_namespace` cannot
read `/proc/PID/ns/user` of the init either. Now `Shown::apply`
(`crates/pod-enter/src/title.rs`) makes each init and each relay not
dumpable, and writes NUL over the old command line and environment
(fields 48 to 51 of `/proc/self/stat` of the caller) also where the map
takes. `pod_enter::joinable` (`crates/pod-enter/src/ns_join.rs`, with
`Member` and `ids_of`) gives the payload of the init of a pidfd: only
where the pidfd names pid 1 of a PID namespace under the one of `/proc`
(the `NSpid` line of its fdinfo) and `/proc/PID/ns/pid` of the init does
not open. It reads the children of the init (`/proc/PID/task/PID/children`,
else each `/proc/PID/status`), takes the child with the parent of the
init and pid 2 at the depth of the init, opens its pidfd with its pid in
the PID namespace of this process (a caller that joined the PID
namespace of the run is under the one of `/proc`), and checks after the
open that the pidfd names it, that its parent is the init and that the
init lives. `spawn_joined_root` joins the `Member` where there is one
(call C916). Test: `the_init_and_the_relay_show_a_title_and_no_environment`
(`crates/pod-enter/tests/userns/pid.rs`) as uid 65534: the payload cannot
read `/proc/1/environ` (exit 55), the caller cannot read
`/proc/PID/environ` and `/proc/PID/mem` of the init, which belong to
root, and the exec still joins the run; as root, the bytes of
`/proc/PID/mem` of the init at the old command line and environment are
NUL. On the code before the fix it fails as root ("the init keeps 9874
bytes of the command line and the environment of the caller") and as
uid 65534 ("the init is dumpable: environ Ok(0), mem true, owner
Ok(65534)"). A finding, fixed in place: the check of
`/proc/PID/environ` of T-1112 (exit 53) ran `cat` with `2>/dev/null`, and
the image of the test has no `/dev`, so the shell ran no `cat` and the
check passed with no read; it writes to `/tmp` now. With a static busybox
(`busybox-static` of Ubuntu), `sh scripts/ci/userns-tests.sh` passes as
root, which runs each test again as uid 65534 (`tests/userns.rs` 15
passed, no skip line), and `tests/userns.rs` passes run as uid 65534 (15
passed). `cargo test -p pod-enter --all-features`: lib 271 passed,
1 ignored (`ns_join::tests::the_ids_of_a_line_of_proc_are_read` and
`ns_join::tests::a_process_that_is_no_init_is_joined_itself` are new).
Plants: `enter-pid-init-dumpable` (the init stays dumpable: exit 55) and
`enter-pid-join-opens-the-init` (the join opens the init: "does not share
the mounts of the payload: setns"), each caught by hand with the same
change; `enter-overlay-join-as-tree` and `enter-upper-join-in-the-lower`
patch the new line. podvm reads `/proc/PID` of the init and joins its
pidfd itself; that hand-off is T-1124. A finding in passing, fixed in
place: `sh scripts/agent/check-windows.sh` gave a fault, the import of
`Service` in `crates/pod-cloudflare/src/tunnel/tests.rs` that only the
tests with `#[cfg(unix)]` use; the import has `#[cfg(unix)]` now.

# T-1120: `pod-hostprobe`: the CPU time, the peak of memory and the OOM kills of a cgroup at the end of a run (PodUtils/podvm#650)

**Source:** PodUtils/podvm#650 (COORD-234 of podvm, under the ruling "Shared code"; PodUtils/podvm@T-2076, for PodUtils/podrunner#345)
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm: "podvm PodUtils/podvm@T-2076 (for podrunner, PodUtils/podrunner#345) reads CPU
time, peak memory and OOM kills of a cgroup at the end of a run. No
podcrates crate has this reader: `pod-hostprobe::cgroup` makes a leaf and
sets `memory.max`, `cpu.max`, `pids.max` but reads no counter back."
podvm has three copies of the reader:
PodUtils/podvm:crates/podvm/src/incus/usage.rs (the texts of `cpu.stat`
`usage_usec`, `cpuacct.usage` in nanoseconds, `memory.peak`,
`memory.max_usage_in_bytes`, and `Meter`: files opened through a cgroup2
mount where its memory controller is there, else the v1 hierarchies
`memory` and `cpuacct`, kept open and read again from offset 0);
PodUtils/podvm:crates/podvm-supervise/src/report.rs (`oom_kills_in`: the
line `oom_kill N` of `memory.events` or `memory.oom_control`;
`oom_kills_of(dir)`); PodUtils/podvm:crates/podvm/src/run/cgroup.rs
(`release` calls the second).

The ask: a module with pure parsers (each gives `None` for a missing line
or a value that is not a count); a reader of a cgroup directory or of open
files that gives one value struct `{ cpu_usec, peak_bytes, oom_kills }`,
each an `Option`, with the reason of each `None`; and podvm's measured
rule: "on a host with both versions, cgroup2 with no memory controller
gives the host's `cpu.stat` (43 s in an instance that ran 1 s), so the
reader takes cgroup2 only where its memory controller is present, else
v1."

## Premise

- Read: podvm at `a4b75950` (the two files above, and `release` of
  `run/cgroup.rs`); `crates/pod-hostprobe/src/cgroup.rs`;
  `python3 -I scripts/codegraph.py similar cgroup usage memory peak oom`:
  no reader of these counters in the workspace
  (`pod-incus::state::oom_kills` reads the metrics of incusd, not a
  cgroup).
- Read: the cgroup documentation of Linux: `memory.peak` came in Linux
  5.19; the memory controller of cgroup2, with `memory.events`, is older;
  the line `oom_kill` of `memory.oom_control` came in Linux 4.13.
  podvm's `Meter` takes the open of `memory.peak` as the sign of the
  memory controller, so on Linux 5.8 to 5.18 a host with cgroup2 alone
  goes to v1, which is not there, and gives no value.
- Read: podvm's `Meter::read` gives `None` with no reason where a file
  holds no count.
- Not measured: a host with both versions (podvm measured it).

## Approach

A module `usage` of `pod-hostprobe` from podvm's code: the parsers
`cpu_usec_v2`, `cpu_usec_v1` (nanoseconds rounded down to microseconds),
`bytes`, `oom_kills_in` and `oom_kills_of`; `Meter` with the files open
(`open(v2, v1_memory, v1_cpuacct)` by the rule, and `v2`, `v1_memory`,
`v1_cpu` for a caller that mounts each hierarchy in turn at one place, as
podvm does in an instance); `read() -> Usage` with a reason for each
`None`. The sign of the memory controller is `memory.events`, not
`memory.peak`. The open of cgroup2 fails with a `pod_core::Failure` at
`Stage::Host`. Tests: parser tables, and made-up cgroup trees in the
temporary directory for cgroup2 with its memory controller, cgroup2 with
no memory controller beside v1, cgroup2 with no `memory.peak`, and missing
files. `SOURCES` gets a block of podvm at `a4b75950`; the README an API
row and adoption rows for podvm.

## Prove

```sh
cargo test -p pod-hostprobe --all-features --lib usage
cargo clippy -p pod-hostprobe --all-targets --all-features -- -D warnings
python3 -I scripts/check-sources.py --clone PodUtils/podvm=PATH pod-hostprobe
```

## Done

2026-11-23, this commit. The module `usage` of `pod-hostprobe`
(`crates/pod-hostprobe/src/usage.rs`), from podvm at `a4b75950`: the
parsers `cpu_usec_v2`, `cpu_usec_v1` (nanoseconds rounded down to
microseconds), `bytes`, `oom_kills_in` and `oom_kills_of`; `Meter` keeps
the files open and reads each again from offset 0 (`open(v2, v1_memory,
v1_cpuacct)` by the rule; `v2`, `v1_memory`, `v1_cpu` and `note` for a
caller that mounts each hierarchy in turn at one place); `read() ->
Usage { cpu_usec, peak_bytes, oom_kills, why }`, with one line in `why`
for each `None` and for a cgroup2 that the meter did not take. cgroup2
serves only where `memory.events` opens (its memory controller), else
cgroup v1. Two changes against podvm's copy: the sign of the memory
controller is `memory.events`, not `memory.peak`, so Linux 5.8 to 5.18
stay on cgroup2 with a peak of `None` and its reason (podvm's copy goes to
an absent v1 there and gives no value); and a file with no count gives a
reason (podvm's copy gave `None` with no reason). `Meter::v2` fails with a
`pod_core::Failure` at `Stage::Host`, `Class::Unsupported`, with the I/O
error as its cause. Tests (`usage::tests`, 12): the parser tables; made-up
cgroup trees in the temporary directory:
`cgroup2_with_its_memory_controller_serves`,
`cgroup2_with_no_memory_controller_gives_way_to_v1` (the `cpu.stat` of the
host, 43 s, is not taken), `cgroup2_with_no_memory_peak_stays_on_cgroup2`,
`each_missing_value_gives_its_reason`,
`a_meter_with_no_file_gives_a_reason_for_each_value`,
`a_meter_reads_its_open_files_again_from_the_start` (also after the remove
of the directory), `the_parts_of_v1_open_one_at_a_time` and
`the_oom_kills_of_a_directory_come_from_memory_events`. `SOURCES` has a
second block of podvm at `a4b75950`; `check-sources.py` with a clone of
podvm: 0 changes in both blocks. The README has the API row, the adoption
rows of podvm and the tests. `cargo test -p pod-hostprobe --all-features
--lib usage`: 12 passed; clippy of the crate, `check-macos.sh`,
`check-windows.sh` and `sh scripts/agent/check.sh`: 0 faults;
`plant-each.sh --apply`: 0 stale; `codegraph.py new`: 0 clones or twins.

# T-1124: podvm opens `/proc/PID` and the pidfd of the init of a run, which is not dumpable after T-1113, so its `exec -t`, `cp` and the join of the UTS namespace fail for a caller with no capabilities

**Source:** T-1113 (PodUtils/podvm#646)
**Category:** chore
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The init of `Plan::pid_namespace` is not dumpable (T-1113). The kernel
opens `/proc/PID/ns/*`, `/proc/PID/root` and `setns` on the pidfd of
such a process only for a caller with `CAP_SYS_PTRACE` over the user
namespace of the caller of the run. podvm keeps the host pid of the init
(`container.pid`) and uses it so: `userns::rejoin` and `join_if`
(PodUtils/podvm:crates/podvm/src/userns/join.rs) read
`/proc/PID/ns/user`, `uts` and `pid`; `exec::ns::join_mounts` and
`join_uts` join the pidfd of the init; `exec::tty::open`
(PodUtils/podvm:crates/podvm/src/exec/tty.rs) opens the pty under
`/proc/PID/root/dev`. As a caller with no capabilities these fail with a
pod-enter that has T-1113: `spawn_joined` still joins (it joins the
payload itself), but `exec -t` takes a pty of the host, `cp` does not
join the mounts, and the exec keeps the host name.

## Premise

- Read: PodUtils/podvm at `8e72b4c`: the files above, and
  PodUtils/podvm:TODO/enter.md (PodUtils/podvm@T-2054: podvm keeps its own pid 1 and
  pid 2 dumpable for the same reason).
- Read: `crates/pod-enter/README.md`, the row of `joinable` in the table
  of podvm.
- Not measured: podvm with the pod-enter of T-1113.

## Approach

Name the change in the next COORD issue `(to podvm)`, with the release
of pod-enter that has T-1113: call `pod_enter::joinable(pidfd of the
init)`; where it gives a `Member`, read `/proc/PID` of `Member::pid` and
join `Member::pidfd` in `rejoin`, `join_if`, `join_mounts`, `join_uts`
and `tty::open`; `None` keeps the init (a caller with `CAP_SYS_PTRACE`).
podvm can then make its own pid 1 and pid 2 not dumpable (PodUtils/podvm@T-2054).

## Prove

```sh
cargo test -p pod-enter --all-features --test userns a_join_lands_in_the_pid_namespace_of_its_run
sh scripts/ci/userns-tests.sh
```

## Start condition

The coordinator names the change in a COORD issue `(to podvm)` and podvm
answers.

## Done

2026-11-24, this commit. podvm took `v0.82.1` (PodUtils/podvm#656,
COORD-240; podvm `18160173`, `39a85246`, record `e7c19b16`). Each join of
podvm opens the process that `pod_enter::joinable` gives: `userns::rejoin`
and `join_if`, `join_mounts`, the join of the UTS namespace and
`/proc/PID/root/dev` of `exec -t`. The `Plan` literals take `relay_title`.
podvm's own pid 1, pid 2 and process of a join are not dumpable. podvm
measured as uid 1000: `exec -t`, `cp` and the host name of the run work;
the init is refused for `/proc/1/environ` and `/proc/INIT/ns`. Its test
`pid_init_hidden` fails where the join opens the init. The `taken` lines
of the second blocks of `pod-enter` and `pod-hostprobe` name those two
commits: `check-sources.py --clone PodUtils/podvm=CLONE` shows 0 changes.

# T-1138: `pod-incus`: an answer over `max_body` is an I/O error with the words of pod-proxy alone, and the caller cannot tell it from another fault (PodUtils/podvm#651)

**Source:** PodUtils/podvm#651 (COORD-235 of podvm, for PodUtils/podrunner#346), ask 2
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm's ask: "pod-incus: a kind of its own for that refusal (for example
`ErrorKind::TooLarge { status, size, bound, head }`), with a text that
names the size and the bound. Where the head is the start of an incus
envelope of type `error`, give its `error` field as far as the head holds
it (the JSON string up to the cut, unescaped)." podvm detects the refusal
today from the words of pod-proxy in an `InvalidData` I/O error.

## Premise

- Read: `crates/pod-incus/src/error.rs` (`ErrorKind` is
  `#[non_exhaustive]`; `Error::io` makes each read fault `Io`).
- Read: the matches of `ErrorKind` in podvm and podrunner at their heads:
  podrunner has no `pod_incus`; podvm matches with a wildcard
  (PodUtils/podvm:crates/podvm/src/incus/space.rs, `transport`;
  PodUtils/podvm:crates/podvm/src/incus/logs.rs). No match breaks at build.
  `transport` matches `Io` with the words "larger than allowed": after this
  change that arm sees no refusal, and the refusal falls to `_`
  (T-1143).

## Approach

`ErrorKind::TooLarge { status, size, bound, head, error }` beside the
other kinds; `size` is `pod_proxy::http::BodySize` (re-exported as
`pod_incus::BodySize`). `Error::io` makes each I/O error that carries a
`pod_proxy::http::TooLarge` this kind, so each read of the crate gives it.
`error` is the `error` of an envelope of type `error` in the head, up to
the cut, unescaped (the skim of T-1139 reads it). `Error::incus_error`
gives it. The class stays that of `InvalidData`. The text: "CALL: the
answer of incus (HTTP STATUS) is larger than allowed: SIZE, over the bound
of BOUND bytes; incus said: ERROR" (or "the body starts with HEAD").

## Prove

```sh
cargo test -p pod-incus --all-features --test too_large
```

## Done

2026-11-24, this commit. `ErrorKind::TooLarge { status, size, bound,
head, error }` (`crates/pod-incus/src/error.rs`); `Error::io` makes each
I/O error that carries a `TooLarge` this kind; `error` is the
`error` of an `error` envelope in the head, unescaped up to the cut
(`Skim::partial_error`); `Error::incus_error` gives it;
`pod_incus::BodySize` re-exports the size. The text: "GET
/1.0/instances: the answer of incus (HTTP 200) is larger than allowed: a
chunk of N bytes, over the bound of 65536 bytes; the body starts with
..." or "...; incus said: WORDS". Consumers: `ErrorKind` is
`non_exhaustive`, and podvm matches it with a wildcard, so no build
breaks; podvm's match of the words in `Io` gives no refusal after this
change (T-1143, the release notes). Tests of
`crates/pod-incus/tests/too_large.rs`:
`an_answer_of_another_type_over_the_bound_is_refused_by_name`,
`a_refusal_gives_the_error_of_the_start_of_an_envelope`,
`a_content_length_over_the_bound_is_refused_with_its_size`;
`a_file_larger_than_max_body_is_read_in_pieces` of `tests/files.rs` now
matches the kind. 494 passed in the run of T-1137.

# T-1139: `pod-incus`: an `error` envelope over `max_body` is refused by size, and the words of incusd go (PodUtils/podvm#651)

**Source:** PodUtils/podvm#651 (COORD-235 of podvm, for PodUtils/podrunner#346), ask 3
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm's ask: "an error envelope can be read past the bound. The useful
part of incusd's error is its start; the rest is a repeat. A read of an
envelope that keeps the first bytes of `error` (for example 64 KiB) and
drops the rest, up to a hard limit, gives `ErrorKind::Incus` or
`ErrorKind::Operation` with incusd's own words in place of a size
refusal." podvm measured one chunk of 108,198,406 bytes for 400,000
files.

## Premise

- Read: `crates/pod-incus/src/client.rs` (`Client::envelope` reads the
  whole answer within `max_body`, then `envelope::read`).
- Read: podvm's recording in the issue: the wait answers HTTP 200 and an
  envelope of type `error` (`error_code` 500), not a sync answer with a
  failed operation.
- Not measured: the time of a read of 1 GiB on the socket of incusd.

## Approach

`crate::skim::Skim`: a JSON text made small as it comes. Each string
keeps its first `KEPT_TEXT` (64 KiB) bytes, cut before an escape or a
UTF-8 character, never in a key, and ends with "… (N bytes more)"; a lone
high surrogate at the cut goes. It notes the top-level `type` and where
the top-level `error` starts. `wire::read_envelope` (and
`wire::envelope_body` for the refusal answers of exec's websocket and of
`get_file_to`) reads within `max_body`; at a refusal whose head can be an
`error` envelope, it skims the bytes that it has, calls
`Body::read_on(MAX_SKIMMED - max_body)` (T-1137) and skims the rest as it
comes. `MAX_SKIMMED` is 1 GiB. A body of another type, a skim larger
than `max_body` (the structure alone), or the hard limit keep the refusal
(`ErrorKind::TooLarge`). A sync answer over the bound stays a refusal:
its cut strings would be wrong data.

## Prove

```sh
cargo test -p pod-incus --all-features --test too_large
cargo test -p pod-incus --all-features --lib skim
```

## Done

2026-11-24, this commit. `crates/pod-incus/src/skim.rs` (`Skim`,
`KEPT_TEXT` 64 KiB) and `wire::read_envelope`, `wire::envelope_body`,
`wire::MAX_SKIMMED` (1 GiB); `Client::envelope`, the refusal of exec's
websocket and the refusal of `get_file_to` read through them. A skim
larger than `max_body` and one kept string keeps the refusal. Tests:
`an_error_envelope_over_the_bound_gives_the_words_of_incus` (the wait
answers one chunk of 3 MiB with `max_body` 64 KiB: `ErrorKind::Incus`
500, the text has "Cannot open: No space left on device" and ends with
"bytes more)"), the lib tests
`a_long_string_keeps_its_start_and_the_rest_stays_json`,
`a_cut_falls_before_an_escape_or_a_character` (each cut in an escape, a
surrogate pair and a UTF-8 character gives JSON) and
`the_start_of_an_envelope_gives_the_error_up_to_the_cut`. 494 passed in
the run of T-1137.

# T-1140: `pod-incus`: a text of incus cut at 512 characters loses the cause after a long command line and a path (PodUtils/podvm#651)

**Source:** PodUtils/podvm#651 (COORD-235 of podvm, for PodUtils/podrunner#346), ask 4
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm measured with 150,000 files: one chunk of 17,309,840 bytes, read
whole, and the error "incus refused the call (500, error_code 500):
Failed creating instance from image: Unpack failed: Failed to run: tar
--wildcards ... -xf -: exit status 2 (tar: rootfs/..." cut at 512
characters by `far_text`: "the command line of `tar` and one long path
fill the 512 characters, so the words 'No space left on device' are cut
away". The ask: "Keep the end of the first line of the stderr part too,
or cut a longer text as head and tail. podcrates decides the form."

## Premise

- Read: `crates/pod-incus/src/error.rs` (`far_text`: `one_line`, then the
  first 512 characters and "…"), and its users (`envelope.rs`,
  `operation.rs`, `attach.rs`).
- Read: the form of the error of incusd in the issue: a Go error that
  wraps the stderr of `tar`; the first line of the stderr ends with the
  cause, each next line repeats it for another file.

## Approach

Call C920: a text over 512 characters keeps its first 256 characters,
the last 128 characters of its first line (where the first line is
longer than the start), and its last 128 characters, with " … " where a
part goes. A first line within the start gives the last 256 characters.

## Prove

```sh
cargo test -p pod-incus --all-features --lib error
```

## Done

2026-11-24, this commit. `far_text` keeps its first 256 characters, the
last 128 of its first line and its last 128, with " … " between (call
C920). Tests of `crates/pod-incus/src/error.rs`:
`error::tests::a_long_text_keeps_the_end_of_its_first_line_and_its_end`
(podvm's text: the command line of `tar`, a long path, "Cannot open: No
space left on device", 200 lines more) and
`error::tests::a_short_text_and_a_long_line_are_cut_by_the_same_rule`.
Both fail on the old cut of 512 characters (shown once: 2 failed). 494
passed in the run of T-1137.

# T-1141: `pod-incus`: no read of a storage pool, of the room of a pool, or of an image that incus has (PodUtils/podvm#651)

**Source:** PodUtils/podvm#651 (COORD-235 of podvm, for PodUtils/podrunner#346), ask 5
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm's ask: "`Client::storage_pool(name)` (driver, `config.source`) and
`Client::storage_pool_resources(name)` (`GET
/1.0/storage-pools/NAME/resources`: `space.total`, `space.used`,
`inodes.total`, `inodes.used`), and `Client::image(fingerprint)` with its
`size`. podvm then reads the room of a pool through incusd (also for a
pool with a `source` of an incusd in its own mount namespace) and checks
the create of an image that incus already has."

## Premise

- Read: `shared/api/storage_pool.go` (`StoragePool`: `name`, `driver`,
  `description`, `config`, `used_by`, `status`, `locations`),
  `shared/api/resource.go` (`ResourcesStoragePool`: `space` and `inodes`,
  each `used` and `total`, `used` with `omitempty`) and
  `shared/api/image.go` (`Image`: `fingerprint`, `size`, `filename`,
  `architecture`, `type`, `public`, `properties`, `aliases`) of lxc/incus,
  as the README of the crate names them.
- Not measured: a real incusd.

## Approach

`crates/pod-incus/src/storage.rs`: `StoragePool` (`source()`),
`PoolResources` (`space`, `inodes`, `free_bytes`, `free_inodes`), `Image`
(`size`, `kind` of `type`, `aliases` as `ImageAliasName`), and
`Client::storage_pool`, `Client::storage_pool_resources`,
`Client::image` (`None` at a 404, as `Client::alias`). The stand-in of
the tests answers the three paths.

## Prove

```sh
cargo test -p pod-incus --all-features --test too_large a_pool_its_room_and_an_image_are_read
cargo test -p pod-incus --all-features --lib storage
```

## Done

2026-11-24, this commit. `crates/pod-incus/src/storage.rs`:
`Client::storage_pool` (`StoragePool`, `source()`),
`Client::storage_pool_resources` (`PoolResources`, `PoolSpace`,
`PoolInodes`, `free_bytes`, `free_inodes`), `Client::image`
(`Option<Image>`, `None` at 404; `Image::size`, `kind`, `aliases` of
`ImageAliasName`). The stand-in answers the three paths. Tests:
`a_pool_its_room_and_an_image_are_read` of `tests/too_large.rs` and the
lib test `the_resources_of_a_pool_read_resource_go`. 494 passed in the
run of T-1137.

# T-1142: `pod-hostprobe`: `sys::Statfs` has no `f_bfree`, so a check for a daemon of root cannot name the blocks kept for root (PodUtils/podvm#651)

**Source:** PodUtils/podvm#651 (COORD-235 of podvm, for PodUtils/podrunner#346), ask 6
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm's ask: "pod-hostprobe `sys::Statfs`: `f_bfree` beside `f_bavail`
(the free blocks of root), so that a check for a daemon of root can name
both."

## Premise

- Read: `crates/pod-hostprobe/src/sys/statfs.rs` (`Statfs` from the
  `statfs64` of `linux_raw_sys`, which has `f_bfree`). No consumer builds
  a `Statfs` with its fields (podvm, podrunner, podssh, podnet at their
  heads); it derives `Default`.

## Approach

`Statfs::f_bfree` from `raw.f_bfree`. The test of the wide struct holds
`f_bavail <= f_bfree <= f_blocks` for `/`.

## Prove

```sh
cargo test -p pod-hostprobe --all-features --lib statfs_reads_the_wide_struct_on_each_width
```

## Done

2026-11-24, this commit. `Statfs::f_bfree` from `raw.f_bfree`
(`crates/pod-hostprobe/src/sys/statfs.rs`); the README names the field.
`statfs_reads_the_wide_struct_on_each_width` holds `f_bavail <= f_bfree
<= f_blocks` for `/`. 494 passed in the run of T-1137.

# T-1143: podvm's class of a refusal by size reads the words of an `Io` error, and finds none after T-1138

**Source:** T-1138 (PodUtils/podvm#651, for PodUtils/podrunner#346)
**Category:** chore
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm's `incus::space::transport`
(PodUtils/podvm:crates/podvm/src/incus/space.rs) gives `Transport::TooLarge`
for `ErrorKind::Io` with the kind `InvalidData` and the words "larger than
allowed". After T-1138 the refusal is `ErrorKind::TooLarge`, and an
`error` envelope over the bound is `ErrorKind::Incus` (T-1139): the match
builds (`ErrorKind` is `non_exhaustive` and podvm has a wildcard), but it
gives `Transport::None`, and podvm's line of the free space after the
failure goes. The release notes name it.

## Premise

- Read: PodUtils/podvm at its head: `space.rs` (`transport`,
  `after_failure`) and its test file `space_tests.rs`.

## Approach

Name the change in the COORD answer to PodUtils/podvm#651 with the tag
that has T-1137 to T-1142: podvm matches `ErrorKind::TooLarge` (its
`size`, `bound` and `error`), reads the room with
`Client::storage_pool_resources`, and drops the match of the words and its
`statfs` path, as its issue says.

## Prove

```sh
cargo test -p pod-incus --all-features --test too_large
```

## Start condition

The coordinator answers PodUtils/podvm#651 with the tag, and podvm takes
it.

## Done

2026-11-24, this commit. podvm took `v0.83.0` in `a39f4c4f` (PodUtils/podvm#663,
COORD-247, PodUtils/podvm@T-2089). Checked in its code at that commit: the
`Cargo.toml` of each crate names `tag = "v0.83.0"` for each podcrates
dependency (45 lines, no other tag); `PodUtils/podvm:crates/podvm/src/incus/space.rs`
`transport` matches `pod_incus::ErrorKind::TooLarge { .. }` as
`Transport::TooLarge`, gives `Io` and `AnswerTimeout` the class
`Transport::Other`, and has the new class `Transport::NoSpace` for a text
of incusd or tar with "No space left on device" (`cut::no_space`, any
case), so that its line of the room of the pool stays after an `error`
envelope over the bound comes as `ErrorKind::Incus` with its text cut.
`space_tests.rs` holds the cases. The match of the words of an `Io` error
("larger than allowed") is gone.

Two parts of the Approach are not taken: podvm does not read the room with
`Client::storage_pool_resources` yet, and it keeps its `statfs` path. Its
issue says that the reads of incusd are its second path, later (it records
the need of an imported tree in its store, PodUtils/podvm@T-2078). That is a choice
of podvm, not an ask. The observation of podvm on the cut envelope is
T-1307.

# T-1155: `pod-incus`: an exec whose command ends with 126 or 127 ends the wait as an error of incusd, and `exec_recorded` and `Attached::wait` give no exit code, no output and no operation id (PodUtils/podvm#653)

**Source:** PodUtils/podvm#653 (COORD-237 of podvm), ask 1.
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

incusd 6.0.0 ends an operation of exec as a failure where the command
ends with 127 or 126: `status_code` 400, `err` "Command not found" or
"Command not executable". `GET /1.0/operations/ID/wait` then answers an
envelope of type `error` (`error_code` 400, the same words), not the
operation. The operation itself (`GET /1.0/operations/ID`, kept for some
seconds after its end) still has `metadata.return` (127 or 126) and, with
`record-output`, `metadata.output` (the two logs). incusd gives the same
answer for a program that is not there (`return` 127, empty logs) and for
`exit 127` of a shell, so the answer cannot tell them apart. So
`Client::exec_recorded` and `Attached::wait` give `ErrorKind::Incus
{status: 400, error: "Command not found"}` for a command that ran and
ended with 127: `exec_recorded` loses its output, and the error does not
carry the id of the operation, so a caller cannot read the operation.
podvm asks: read the operation after that error and give its `return` as
the exit code (with the logs for `exec_recorded`); where the operation is
gone, the words give 127 or 126; or at least the id of the operation in
the error.

## Premise

- Read in the text of podvm#653 (measured by podvm on 2026-11-24 with curl
  on a root incusd 6.0.0): the three answers above.
- Read: `crates/pod-incus/src/operation.rs` (`wait_for` reads the wait
  with `envelope`, which turns an `error` envelope into `ErrorKind::Incus`
  with no id), `crates/pod-incus/src/exec.rs` (`exec_recorded`),
  `crates/pod-incus/src/attach.rs` (`Attached::wait`), and the test
  `a_command_that_fails_to_start_gives_the_err_of_its_operation`
  (`crates/pod-incus/tests/exec.rs`), which covers an operation that ends
  as a failure with a body of type `async`, not this error envelope.
- Not measured here: incusd. The stand-in of the tests answers what the
  text of podvm#653 gives, until a live run (`live.yml`) holds it.

## Approach

In `exec_recorded` and `Attached::wait`: where the wait gives an
`ErrorKind::Incus` with status 400 and the error "Command not found" or
"Command not executable", read `GET /1.0/operations/ID` and take its
`metadata.return` as the exit code. `exec_recorded` then reads and
deletes the two logs of `metadata.output` as it does for a success. Where
the operation is gone (404), the words give the code: 127 and 126. A
failure of the call that reads the operation stays the error of that
call. An exit of 127 or 126 that the operation reports as a success needs
no change. The error of a failed wait names the id of the operation
(a field of the `Incus` kind or an `Operation` kind), for a caller that
reads it. The stand-in of the tests (`crates/pod-incus/tests/common`)
answers an exec that ends with 127 as incusd does. The README of the
crate gives the rule and names the limit: incusd gives one answer for a
missing program and for `exit 127`.

## Prove

```sh
cargo test -p pod-incus --all-features --test exec
cargo test -p pod-incus --all-features
```

The tests: `exec_recorded` of `sh -c 'echo out; echo err >&2; exit 127'`
gives the code 127 with the two logs; the same with 126; an operation that
is gone gives the code of the words; `Attached::wait` gives the code; an
error of the wait that is not one of the two sentences stays an error.

## Done

2026-11-24, this commit. `Client::exec_end` (`crates/pod-incus/src/exec.rs`)
ends `exec_recorded` and `Attached::wait`: where the wait gives `Incus`
with the status 400 and the words "Command not found" or "Command not
executable", it reads `GET /1.0/operations/ID` and takes `metadata.return`
(0 to 255; else the code of the words, as podvm's `code_of_failure` does);
`exec_recorded` then reads and deletes the two logs. A 404 of that read
gives 127 or 126 by the words and empty output; another failure of the
read is the error of the read. `Error::operation` gives the id of the
operation of the call: `wait_for` adds it to each error of the wait (a
private field, boxed to keep `Result` under `clippy::result_large_err`);
the text of the error does not change. The stand-in ends an exec of 127
or 126 as a failure, and its wait answers the error envelope; `forget`
drops a final operation after its wait, and `op_read` refuses the read of
an operation. The README gives the rule and the limit (one answer for a
missing program and for `exit 127`).

Tests (`tests/exec.rs`, `tests/attach.rs`):
`a_command_that_ends_with_127_gives_its_code_and_its_logs`,
`a_command_that_ends_with_126_gives_its_code_and_its_logs`,
`an_operation_that_is_gone_gives_the_code_of_the_words`,
`a_failed_read_of_the_operation_stays_the_error_of_that_read`,
`another_error_of_the_wait_stays_an_error_that_names_the_operation`,
`the_wait_of_a_command_that_ends_with_127_gives_its_code`. On the code
before, the six fail, for example: `the output: Error { call: "POST
/1.0/instances/web/exec", kind: Incus { status: 400, code: 400, error:
"Command not found" } }` (127), the same with "Command not executable"
(126), and the assert of the call of the read for the failed read.
`cargo test -p pod-incus --all-features --test exec`: 9 passed;
`cargo test -p pod-incus --all-features`: 69 passed; clippy with
`-D warnings` and `cargo fmt --all --check` clean.

For the hand-off: no break. `Error::operation` is a new method, and
`Error` has a new private field. podvm can remove its `code_of_failure`
read after the wait (T-1158).

# T-1156: `pod-incus`: no bound of the answer of a call: a socket that takes the connection and never answers holds the caller (PodUtils/podvm#653)

**Source:** PodUtils/podvm#653 (COORD-237 of podvm), ask 2.
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`Settings` has `connect_timeout` and `wait` but no bound of the answer of a
call. A socket that takes the connection and never answers holds the
caller with no bound: the outside pass of podvm killed `podvm ps
--podvm-tier incus` at 90 s, and podvm 0.2.0-beta.38 still waited at 45 s.
podvm asks `Settings::answer_timeout` (the head of an answer, and each
read of its body) with its own `ErrorKind`. podvm's work-around is a bound
of 30 s on the first `GET /1.0` of each verb.

## Premise

- Read in the text of podvm#653: the symptom and the work-around.
- Read: `crates/pod-incus/src/client.rs` (`Settings`, `exchange`,
  `envelope`, `request`) and `crates/pod-incus/src/wire.rs` (`read`,
  `read_envelope`, `envelope_body`). The only time bounds are
  `connect_timeout`, `write_timeout` (a frame of a websocket) and the
  bound that `wait_for` sets on a wait (the limit and 30 s). A read of
  the head of an answer and of its body has none.
- Not measured: a read that stalls in the middle of a large body.

## Approach

`Settings::answer_timeout: Option<Duration>` with a default of 30 s (a
value that no call of incusd needs more than: the waits keep their own
bound and are not read under it; a read of a body is a bound for each
read, not for the whole body). It covers the head of each answer and each
read of its body, in `exchange`, `envelope`, the recovery of `request`
(T-1157) and the read of the head of the websocket upgrade. A silence over
the bound is `ErrorKind::AnswerTimeout { call phase }`, with the phase
`head` or `body`, and no part of a secret. A wait for an operation keeps its own bound (its limit and
`WAIT_SLACK`). `None` gives the old behaviour. The README lists the setting and the kind.

## Prove

```sh
cargo test -p pod-incus --all-features --test server
cargo test -p pod-incus --all-features
```

The tests: a stand-in that accepts and never answers gives
`AnswerTimeout` with the phase `head` at the bound; one that sends a head
and stalls in the body gives the phase `body`; a wait of 60 s under an
`answer_timeout` of 1 s still waits; `None` waits.

## Done

2026-11-24, this commit. `Settings::answer_timeout: Option<Duration>`
(default 30 s) bounds the silence of incus in an answer: the head and
each read of the body. `wire::quiet` wraps the stream in `Idle` of
`pod-proxy` and turns its silence into `ErrorKind::AnswerTimeout { phase,
bound }` (`AnswerPhase::Head` or `Body`, class `Timeout`; no part of a
request goes into it). It covers `exchange`, `envelope`, the read after a
failed write of `request`, the head and the error body of the websocket
upgrade, and the head and each read of `get_file_to`. The wait for an
operation reads with `envelope_within(.., None)` and keeps its own bound
(its limit and `WAIT_SLACK`). `None` gives the old behaviour. The README
gives the setting and the kind. The dev-dependency tokio takes
`test-util` for a paused clock. The stand-in `tests/common/raw.rs`
answers each connection with bytes of the test and then closes or holds.

Tests (`tests/server.rs`, paused clock):
`a_server_that_never_answers_gives_answer_timeout_in_the_head` (at 30 s,
the default), `a_body_that_stalls_gives_answer_timeout_in_the_body` (at
2 s), `a_wait_past_the_answer_bound_still_waits` (a wait of 60 s under a
bound of 1 s ends at 60 s with `Timeout`), `no_answer_bound_waits` (no end
in an hour). Planted defects: with no bound in `envelope` (the code
before), the first two fail with `the call ends at the bound:
Elapsed(())`; with the bound on the wait, the third fails with `kind:
AnswerTimeout { phase: Head, bound: 1s }`; with a bound for `None`, the
fourth fails with `the call still waits after an hour`.
`cargo test -p pod-incus --all-features --test server`: 10 passed;
`cargo test -p pod-incus --all-features`: 73 passed; clippy with
`-D warnings` and `cargo fmt --all --check` clean.

For the hand-off: `Settings` has a new public field, `answer_timeout`. A
consumer that builds `Settings` with a struct expression and all its
fields does not build; podvm uses `Settings::new` and is not touched.
`ErrorKind::AnswerTimeout` is a new variant of a `non_exhaustive` enum,
and `AnswerPhase` is a new type. podvm can remove its bound of 30 s on the
first `GET /1.0` of each verb (T-1158).

# T-1157: `pod-incus`: after a failed write of a body, the answer that incusd already sent is read with no bound and no test, and the documentation does not tell the caller about SIGPIPE (PodUtils/podvm#653)

**Source:** PodUtils/podvm#653 (COORD-237 of podvm), ask 3; PodUtils/podrunner#347 ask 2 (PodUtils/podvm@T-2082).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

incusd that cannot store an upload answers 500 and closes the connection
while the client still writes the body. With SIGPIPE ignored by podvm, in
four runs of four on a cloud host `pod-incus` gave the answer of incusd
(`incus refused the call (500): write .../incus_post_...: no space left
on device`). podvm asks that this is a rule of the crate: after EPIPE or a
reset on the write of a body, read the answer that is already there,
within a short bound, and give it; and the documentation of `Client` says
that a caller must not let SIGPIPE end the process (the crate cannot set
it).

## Premise

- Read in the text of podvm#653: the symptom and the ask.
- Read: `Client::request` in `crates/pod-incus/src/client.rs` already
  reads the answer after `BrokenPipe` or `ConnectionReset` of the write
  (`wire::read` with `max_body`). The rule exists. The read has no time
  bound (a closed socket that holds a half answer holds the caller; T-1156
  gives the bound), no test covers it (`grep` of `tests/` and `src/` finds
  none), an answer over `max_body` is lost there (the read is `wire::read`,
  not the read of an `error` envelope past the bound, T-1139), and the
  README and the doc of `Client` say nothing of SIGPIPE.
- Not measured: the order of the close and the answer on the socket of
  incusd.

## Approach

Keep the rule and finish it. The read after the failed write goes through
`wire::read_envelope` (an `error` envelope over the bound is cut, T-1139)
under a short bound of its own (5 s, with `Settings::answer_timeout` as the
upper limit, T-1156). A read that gives no answer gives the error of the
write, as now. The doc of `Client` and the README say that a write to a
socket that incusd closed raises SIGPIPE in a process that does not
ignore it, and that the caller sets SIGPIPE to ignore before the first
upload; the crate sets no signal. A stand-in (`crates/pod-incus/tests/common`)
that answers 500 at the first bytes of an upload and closes, with a body
over the socket buffer, proves the rule.

## Prove

```sh
cargo test -p pod-incus --all-features --test images
cargo test -p pod-incus --all-features
```

The tests: a stand-in that answers 500 with "no space left on device" and
closes while the client writes 16 MiB gives `Incus` status 500 with those
words, in each of ten runs; a stand-in that closes with no answer gives the
`Io` error of the write; one that answers and then stalls gives the answer
or `AnswerTimeout` at the bound; an `error` envelope over the bound gives
`TooLarge` with its first words. Each test fails on the code before the
change (the bound and the envelope read).

## Done

2026-11-24, this commit. `Client::answer_after_cut`
(`crates/pod-incus/src/client.rs`): after EPIPE or a reset on the write of
a request, the crate reads the head within `LATE_ANSWER` (5 s, or
`answer_timeout` where it is shorter) and the body with
`wire::envelope_body`, so an `error` envelope over `max_body` is cut
(T-1139) or refused by size with its first words. A read that gives no
head gives the `Io` error of the write, as before; an error of the body
(`TooLarge`, `AnswerTimeout`) is the error of the call. The doc of
`Client` and the README say that this write raises SIGPIPE in a process
that does not ignore it, and that the caller sets SIGPIPE to ignore; the
crate sets no signal. The stand-in `tests/common/raw.rs` answers at the
first bytes of an upload and then closes (`Close`), holds with its read
side shut and the queue read (`Hold`: the blocked writer gets EPIPE), or
shuts both sides (`Shut`).

Tests (`tests/images.rs`, an upload of 16 MiB):
`an_upload_that_incus_refuses_and_closes_gives_the_answer_of_incus` (500
with "no space left on device" in each of ten runs),
`an_upload_that_incus_closes_with_no_answer_gives_the_error_of_the_write`,
`an_answer_that_stalls_after_a_cut_ends_at_its_short_bound` (a whole
answer is the answer; a stalled body is `AnswerTimeout` at 5 s, and at
2 s with an `answer_timeout` of 2 s; paused clock),
`an_error_envelope_over_the_bound_after_a_cut_gives_too_large_with_its_words`.
On the code before, the last two fail: `Error { call: "POST /1.0/images",
kind: Io(Os { code: 32, kind: BrokenPipe, message: "Broken pipe" }) }`
where `AnswerTimeout` and `TooLarge` are due. The first two hold the rule
that existed: they pass on the code before, and fail on planted defects
(no read after the cut: `Io(BrokenPipe)` where 500 is due; the error of
the read where no head came: `Io(UnexpectedEof)` where `BrokenPipe` is
due). The four new tests of `images`, `server`, `exec` and `attach` ran
30 times each with no failure.
`cargo test -p pod-incus --all-features --test images`: 8 passed;
`cargo test -p pod-incus --all-features`: 77 passed; clippy with
`-D warnings` and `cargo fmt --all --check` clean.

For the hand-off: no break; no public type changed. podvm can keep its
`NoSigpipe` guard (the crate sets no signal) and drop its own read of the
answer after a cut, where it has one (T-1158).

# T-1158: podvm removes its work-arounds for `pod-incus` at its take of the tag of T-1155 to T-1157

**Source:** T-1155, T-1156 and T-1157 (PodUtils/podvm#653).
**Category:** chore
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm works around the three faults of PodUtils/podvm#653 in its own code:
`exec_attached`, `Attached::operation` and `Client::operation` after a
failed wait (`code_of_failure`, PodUtils/podvm:crates/podvm/src/incus/attach.rs),
a bound of 30 s on the first `GET /1.0` of each verb (`verbs::first_answer`),
and the ignore of SIGPIPE for an upload. After the tag with the three
fixes, the work-arounds do the work twice, and a work-around that hides a
fault of the crate hides the next one.

## Premise

- Read: the text of PodUtils/podvm#653 (the names above). podvm's code was
  not read here.
- Not measured: podvm at the tag.

## Approach

Name the changes in the COORD answer to PodUtils/podvm#653 with the tag that
has T-1155 to T-1157 (a COORD issue of podcrates, `docs/maintenance.md`,
"Talk between sessions"): `exec_recorded` and `Attached::wait` give the code
of 126 and 127, so podvm drops `code_of_failure`; `Settings::answer_timeout`
(30 s by default, `ErrorKind::AnswerTimeout`) replaces `first_answer`, and
podvm maps the kind to its class; the SIGPIPE ignore stays (the crate sets
no signal) and its comment names the doc of `Client`. The adoption map of
`crates/pod-incus/README.md` names the three.

## Prove

```sh
cargo test -p pod-incus --all-features
```

## Start condition

T-1155, T-1156 and T-1157 are done and a tag holds them. The coordinator
answers PodUtils/podvm#653 with the tag, and podvm takes it.

## Done

2026-11-24, this commit. podvm took `v0.83.0` in `a39f4c4f` (PodUtils/podvm#663,
COORD-247, PodUtils/podvm@T-2089). Checked in its code at that commit
(`PodUtils/podvm:crates/podvm/src/incus/`): `attach.rs` has no `code_of_failure` and no
read of `GET /1.0/operations/ID` after the wait; `finish` returns the code
of `Attached::wait` (126 and 127 come as codes) and the error text of a
failed wait. `verbs.rs` has no `tokio::time::timeout` on the first
`GET /1.0`; `run.rs` and `verbs.rs` set
`settings.answer_timeout = Some(FIRST_ANSWER)` (30 s) and map
`ErrorKind::AnswerTimeout` to the line that names the socket. The guard of
SIGPIPE stays, as the Approach says. `ErrorKind::AnswerTimeout` is a fault
of the transport in `space.rs` (T-1143). `PodUtils/podvm:crates/podvm/src/incus/usage/mounts.rs`
is gone with the work of T-1205: the meter takes
`pod_hostprobe::usage::Mounts::of_host()?.meter()`.

# T-1193: `pod-extract`: `flatten`, the final tree of the layers of an image as one tar stream with no tree on the disk (PodUtils/podvm#657)

**Source:** PodUtils/podvm#657 (COORD-241 of podvm; PodUtils/podvm@T-2085; PodUtils/podrunner#347, ask 1), ask 1, items 1, 5 and 6.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

podvm imports an image into incus. It extracts the tree into its store, then streams a unified tarball of the tree to incusd. For an image of 85 layers (17.0 GB of blobs, a tree of 57 GB) three copies of the tree stand on one file system: the tree in the store, the upload that incusd keeps, and the image volume of the pool. podrunner builds images and can need the same.

The ask: a function that reads the layers of an image (the input of `pod_extract::extract`: each blob with its digest and media type, in order) and writes one tar stream of the final tree to a `Write`, with no tree on the disk. Item 1: the rules of `pod-extract` for the result: the whiteouts on the basename (`.wh.NAME`, `.wh..wh..opq`, also at the root of a layer), the last writer of a path wins, a file replaced by a directory and back, the containment of each path (no `..`, no absolute path, no NUL; no entry through a symlink that a layer made), the symlink targets as stored. Item 5: one pass over the blobs if possible (the layers in reverse order, the paths seen as a set), else two (the headers first); a second read of 17 GB of gzip takes minutes. Item 6: a test that compares the stream with `pod_extract::extract` of the same layers: whiteouts, opaque directories, a file replaced by a directory and back, hard links across layers, a symlink, modes and attributes. The hard links (T-1194), the PAX records and the entries of the caller (T-1195) are the other items.

`pod_extract::extract` writes a tree and reads each layer twice: `remove::collect` reads the whiteouts, then `apply::apply_layer` reads the entries, each pass with the digest check. The crate has no tar writer and no flatten.

## Premise

- Read: PodUtils/podvm#657; `crates/pod-extract/README.md` (the seven rules, the API table); `crates/pod-extract/src/lib.rs` (`Layer`, `extract`); `crates/pod-extract/src/apply.rs` (the order: the whiteouts of a layer first, then its entries; the mode of a directory is that of the last layer that names it); `crates/pod-extract/src/layer.rs` (`open_hashed`); `crates/pod-extract/src/pax.rs` (`Framed`, `Side`, `Member`); `crates/pod-extract/src/safety.rs` and `crates/pod-extract/src/whiteout.rs` (the lexical rules); `crates/pod-extract/Cargo.toml` (`tar` 0.4 is a dependency; its `Builder` and `Header` can write).
- Read: `crates/pod-incus/README.md`: `ImageData::Unified` takes a `Payload` with a length or none, so a stream of unknown length can go to incusd.
- Not measured: the count of paths of an image of 57 GB (the memory of the set of paths); the speed of one pass; whether the unpacker of incusd takes a directory entry after its children (a pass over the layers from the newest gives that order).
- Not read: the unpack of incusd (lxc/incus `shared/archive`).

## Approach

A module `flatten` of `pod-extract` (Linux only, as the crate; no system call: the module opens no tree). It reuses `layer::open_hashed`, `pax`, `safety::components`, `safety::rebase_symlink_target` and `whiteout::classify`, so that no rule has a second copy.

1. API: `flatten(layers: &[Layer], out: &mut W, options: &Options) -> Result<Flattened>` with `W: Write`, the same `Layer` as `extract`, and `Flattened` (the entries written, the entries hidden, the whiteouts, the bytes, the layers). `Options` holds the `Report` of the events (`flatten.layer`, the text of `LAYER_EVENT`) and, with T-1195, the prefix and the entries of the caller. The failures are the same `pod_core::Failure` with the same causes (`Refused`, `Mismatch`).
2. The model of the tree: a trie of the paths seen. A node holds the newest layer that names the path and its kind, the newest layer that whiteouts it, and the newest layer that makes it opaque. An entry of layer `i` at `P` is hidden when, for `P` or an ancestor `A`: a later layer whiteouts `A`; a later layer makes `A` opaque (and `A` is not `P`); a later layer has a non-directory at `A`; or a later layer has a non-directory or a directory at `P` itself (the last writer wins; two directories merge, so the older directory entry is hidden and the newest gives the mode, the owner and the attributes). A whiteout of layer `j` hides the paths of the layers before `j` only: the same layer can remove a path and make it again.
3. The order, with the gate. Option A, one pass: the layers from the newest, the entries of a layer in their order, each visible entry written as it is read, with its data. A directory entry then follows its children, and a layer that wrote under a symlink of an older layer is found when the older layer is read (the node of the symlink has a newest writer after it). Option B, two passes: the first pass reads the headers of each layer from the newest and keeps the winning entries (a header and its place, no data); the second pass reads each layer from the oldest and writes the winning entries of it, a directory at the place of its oldest entry with the metadata of its newest. The stream then has each parent before its children. The first step of the work measures whether the unpacker of incusd (and GNU tar, bsdtar and Go `archive/tar`) takes a directory entry after its children, with its mode and owner kept. Option A when each takes it; else option B, and the entry records the minutes of its second read.
4. The containment and the owners: each path is checked as `extract` checks it (no `..`, no absolute path, no NUL, at most `MAX_DEPTH` components). A path through a symlink that an older layer made is refused as `extract` refuses it: whole layer, `Refusal::Escapes`. Each symlink target is written as stored. The owners and the modes are those of the image, never those of the caller. A device, a FIFO and the other kinds are skipped and counted as `extract` counts them. A GNU sparse file of the PAX form (T-1087) gets the checks of `sparse::layout`, and is written under its name `GNU.sparse.name` with its real size: its regions and zero bytes for its holes, or a sparse member of version 1.0; the test of item 6 holds one of each version.
5. The digest of each blob is checked while it is read, in each pass, as `open_hashed` does; a blob that does not agree fails the stream with `Mismatch`. The stream that has begun is then broken: the error says so, and the caller discards the upload.
6. Tests: the test file `tests/flatten.rs` of the crate builds layers with the `tar` crate and compares `flatten` read by the `tar` reader with the tree of `extract` of the same layers (path, kind, mode, owner, symlink target, content): whiteouts at the root of a layer and below it, an opaque directory, a file replaced by a directory and back, a directory replaced by a symlink, a symlink that a layer made and a later entry through it (refused), a path with `..`, the same layer that removes and makes a path, two gzip members in one blob, a plain blob, a zstd blob, a digest that does not agree. A property test on random layers (a small alphabet of names and kinds) compares the two. A plant: an unhidden path of a removed directory fails the comparison.
7. `crates/pod-extract/README.md` gets `flatten` in its table. `docs/design.md`, section 4, names it in the row of `pod-extract`.

## Prove

```sh
cargo test -p pod-extract --all-features flatten
cargo clippy -p pod-extract --all-targets --all-features -- -D warnings
```

## Done

2026-11-24, this commit. Option A: one pass over each blob, from the
newest layer.

The measure. incusd unpacks an image with GNU tar:
`lxc/incus:shared/archive/archive.go` at `1eaba00d` (read through the
mirror), `Unpack`, runs `tar --anchored --wildcards --exclude=dev/* ...
--restrict --force-local -C PATH --numeric-owner --xattrs-include=* -xf -`
(`-zxf`, `--zstd -xf` for a compressed file), and
`lxc/incus:internal/server/storage/utils.go`, `ImageUnpack`, runs it as
root on the stored upload, and on the `rootfs` part of a split image into
`rootfs/`. `lxc/incus:shared/archive/detect.go` takes a tar by `ustar` at
bytes 257 to 262 of its first block. GNU tar 1.35 as root with these
arguments, on crafted streams: a directory entry after its children keeps
its mode (0555, 0750, 0711) and its owner (1000:1000, 0:2), exit 0; a hard
link before its target fails (`Cannot hard link to 'rootfs/a/target': No
such file or directory`, exit 2); a file over a directory with an entry
fails (`A: Cannot open: File exists`, exit 2); two files or two
directories of one path: the last wins; a stream with no end blocks: exit
0, a short tree taken as whole; a block of 0xff in their place: exit 2.
`extract` takes the same order: each comparison below extracts the stream
as one layer. bsdtar is not on the host; Go `archive/tar` is a reader with
no unpacker: neither is measured. Not measured: the count of paths of the
image of 57 GB and the speed of one pass (no real image on the host).

The change. The module `flatten` (`crates/pod-extract/src/flatten.rs`,
and `flatten/entry.rs`, `flatten/trie.rs`, `flatten/write.rs` beside it):
`flatten(&layers, &mut out, &options) -> Result<Flattened>`, `Options`
(`report`, `paths_max`), `Flattened` (`layers`, `entries`, `written`,
`implied`, `hidden`, `whiteouts`, `skipped`, `skipped_kinds`, `bytes`,
`paths`), `LAYER_EVENT` (`flatten.layer`), `PATHS_MAX` (8 Mi). It reuses
`layer::open_hashed`, `pax::Framed`, `safety::components`,
`safety::rebase_symlink_target`, `whiteout::classify`, `sparse::layout`,
`apply::link_name` and the digest check of `extract` (`verified`). A trie
of the paths holds, for each path, the newest layer of an entry, of a
non-directory, of a whiteout and of an opaque marker; an entry of layer L
is hidden when a newer layer removes it or a directory above it, empties
a directory above it, has a non-directory above it, or has an entry at
its path. An entry through a symlink or a file of an older layer: each
directory above an entry whose kind its layer did not set yet takes a
mark; the end of an older layer whose last entry at that path is not a
directory refuses the newer layer (`Refusal::Escapes`, the entry of the
newer layer named), unless a whiteout, an opaque marker or a
non-directory above it in a layer between removed the path. A directory
that an entry below it makes and no newer layer removes goes out after
the last layer (mode 0755, owner 0, time 0) when the stream has no entry
of it. A GNU sparse file goes out with its holes as zero bytes. The writer
puts a ustar header for each entry, a PAX header before it for a name past
100 bytes or not ASCII, a size of 8 GiB or more, an id of 2^21 or more,
the end blocks only after the last layer, and one block of 0xff in their
place after a failure. The memory: a node of 32 bytes (a unit test holds
the size), its key in the index about 20 bytes, and its name (255 bytes at
most): about 52 bytes and the name of each path, up to twice that while a
table grows; `Options::paths_max` bounds the paths and the markers.

Found by the comparison and fixed in place: a directory with entries that
a later layer replaces with a file or a symlink gave `EEXIST` in
`extract` (`apply::replace` now removes it with `remove::remove_at`);
`DirModes` set the mode of a directory that a non-directory replaced on a
directory that a later file below it made (`LayerStats::replaced`,
`DirModes::layer`); `safety::components` refuses a component of more than
255 bytes (`Refusal::TooLong`, `safety::COMPONENT_MAX`; the kernel gave
`ENAMETOOLONG` after a part of the tree). The new refusal
`Refusal::Stream`: a file or a link over a directory that its layer filled
in the stream before it, which no reader of one stream can replace (GNU
tar exit 2); `extract` takes it. The plant `extract-hash-stops-at-the-end-marker`
has the new context of `verified`.

The tests. `crates/pod-extract/tests/flatten.rs` (20 tests, each against
`extract` of the same layers through `support::same`): whiteouts at the
root of a layer and below it, an opaque directory and an opaque marker at
the root, a file replaced by a directory and back, a directory replaced by
a symlink, an entry through a symlink of an older layer (also with a
later whiteout of it; legal with a whiteout of it in the layer of the
write) and of the same layer, a path with `..` and a target above the
root, the same layer that removes and makes a path, the owners and modes
of the image (4755, uid 4000000), a plain, a gzip, a zstd blob and two gzip
members in one blob, a digest that does not agree (`Mismatch`, the stream
broken), a deep tree of 120 levels with a long name, a name of 256 bytes,
a sparse file of each version, a hard link of one layer, a fifo, the
counts, a path two times in one layer, and GNU tar with the arguments of
incusd (`gnu_tar_with_the_arguments_of_incusd_takes_the_stream`).
`crates/pod-extract/tests/flatten_random.rs`: 300 seeded layer sets (1 to
4 layers, 0 to 8 entries of files, directories, symlinks, whiteouts and
opaque markers over three names), the same tree or the same kind of
refusal; 20000 sets of the same generator and 30000 of a denser one (two
names, 6 layers, 14 entries) passed once in release. Against a stub that
writes no stream, 21 of 21 failed ("the stub writes no stream"), and
`a_file_replaced_by_a_directory_and_back` and
`a_directory_replaced_by_a_symlink_hides_its_children` failed in `extract`
first (`cannot create "q": EEXIST`). The test
`drive::dirmodes::a_directory_that_a_file_replaced_does_not_get_its_old_mode`
fails on the code before its fix (`0555`). `cargo test -p pod-extract
--all-features`: 114 unit tests, 20 and 1 integration tests pass.
`cargo clippy -p pod-extract --all-targets --all-features -- -D
warnings`, `cargo doc -p pod-extract --no-deps --all-features` with `-D
warnings`, `cargo fmt --all --check`, `cargo check --manifest-path
fuzz/Cargo.toml` and `scripts/check-size.py` pass; `sh
scripts/plant-each.sh --apply`: 0 stale.

The plant `extract-flatten-whiteout-above-not-hidden` (a whiteout of a
directory does not hide the paths below it) fails
`whiteouts_at_the_root_of_a_layer_and_below_it_hide_the_older_paths`
(exit 101); the run without it passes.

New entries: T-1253 (the sidecar row of a removed path holds for a
directory made again below it), T-1254 (a fuzz target of `flatten`),
T-1255 (the umask cuts the mode of a directory that a file below it
makes).

For the hand-off: `pod_extract::flatten::{flatten, Options, Flattened,
LAYER_EVENT, PATHS_MAX}`, `safety::{COMPONENT_MAX, Refusal::TooLong,
Refusal::Stream}`, `apply::LayerStats::replaced` and
`modes::DirModes::layer` are new. podvm streams its image to incusd with
`pod_incus::ImageData::Split`: its `metadata.yaml` tarball in `metadata`,
and in `rootfs` a `Payload` with no length that reads a pipe, which a
thread fills with `flatten`; a failure of `flatten` ends the upload with an
error and podvm deletes the image. The unified form (the prefix
`rootfs/`, `metadata.yaml` and `/.podvm/podvm` in one stream), the
extended attributes (`security.capability`) and the ACLs wait for
T-1195; a hard link to a file of an older layer fails with `Unsupported`
until T-1194, and podvm keeps its `extract` path for that image; the gzip
of the upload is T-1196.

# T-1194: `pod-extract`: `flatten` keeps the hard links across layers, with the target before the link (PodUtils/podvm#657)

**Source:** PodUtils/podvm#657 (COORD-241 of podvm), ask 1, item 2. Needs T-1193.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The ask, item 2: "The hard links: a link to a file of an earlier layer, and a link whose target a later layer replaced or removed (the link keeps the old bytes). The tar must name the target before the link, or give the link as a regular file."

`extract` makes a hard link with `linkat` in the tree, in the layer that holds the link: the target is the path in the tree at that time, and the link keeps the inode when a later layer replaces or removes the target path (`crates/pod-extract/src/apply.rs`, the handling of a hard link and the links whose target comes later in the same layer). A stream that hides the target of an older layer because a newer layer replaced it loses the bytes that the link needs. In a pass over the layers from the newest, the link comes before its target.

## Premise

- Read: PodUtils/podvm#657; `crates/pod-extract/src/apply.rs` (`hardlinks`, `link_name`, the links whose target comes later in the layer: `crates/pod-extract/src/apply_later.rs`); `crates/pod-extract/README.md` (rule 7: "Hard links resolve in the destination").
- Not read: how the unpackers of incusd handle a link to a name that the stream names once as a regular file.
- Not measured: the count of hard links in a real image (the memory of the pending list).

## Approach

In the `flatten` of T-1193. A link entry is a name of an inode; the inode is the entry of its target at the layer of the link (the newest entry of the target path in the layers up to and including the link's layer, hardlink chains followed).

1. Each link is found at its layer, and its target is resolved as of that layer: the node of the trie keeps, for a path, the entries of each layer that names it (the layer numbers only), so that the lookup "the newest entry of `T` in layers up to `j`" works.
2. The inode is written once, at its first name in the stream that is visible: the name of the target path when it is visible, else the first visible link name, as a regular file with the data. Each other visible name is a hard-link entry that names the first name. A link entry follows its target in the stream (option A of T-1193: the link entries wait in a list by target, and go out after the data of the target is read, with the headers only in memory; option B: the winning entries order them).
3. A target that is hidden and has no visible link is not written. A link whose target is not in an older layer or the same layer is refused as `extract` refuses it. A link that names a path outside the tree is refused with the refusal that `extract` gives.
4. A link and its target in the same layer, the target hidden by a later layer and the link visible: the data of the target went by when it was read. The pass keeps the data of such a file in a spool file of a directory that the caller names (removed at the end) or, if `Options` has none, refuses with the cause that names it. The test of the premise on a real image decides if the spool is needed: the count and the bytes are in `Flattened`.
5. The metadata of the inode (mode, owner, attributes) are those of the entry that holds the data.
6. Tests in the test file `tests/flatten.rs` of the crate, each against `extract` of the same layers (the tree compared by inode: two names of one inode in both): a link to a file of an older layer; a link whose target a later layer replaced by a file, by a directory and removed; a chain (a link to a link); a link and its target in one layer; a link whose target comes after it in the layer; a link to a missing target; a link out of the tree; two links to one hidden target.

## Prove

```sh
cargo test -p pod-extract --all-features flatten
cargo clippy -p pod-extract --all-targets --all-features -- -D warnings
```

## Done

2026-11-24, this commit. Option A of item 2: the link entries wait in
memory, by target, and go out after the entry of their target.

The measure. GNU tar 1.35 as root with the arguments of incusd (T-1193):
a hard-link entry after its target gives two names of one inode, exit 0
(`gnu_tar_takes_the_links_of_the_stream`); a hard-link entry at a name
that the stream wrote as a file before it replaces the file, exit 0 (a
crafted stream, by hand); a hard link before its target fails (T-1193).
So each other name of an inode is a link entry after the first name.

The change. The module `links` of `flatten`
(`crates/pod-extract/src/flatten/links.rs`, `flatten/links_end.rs`): a
group holds the visible names of one inode. A link names the inode at its
target at the time of its entry, as `extract` makes it: the last entry of
the target before it in its layer, else the target at the start of its
layer (the newest older layer that sets the path decides, at its end,
with `Trie::reset` for a removal between), else the last entry of the
target after it in its layer (decided after the last layer). A file or a
symlink that a group waits on goes out under the first name of the group
as it is read, so a target that a newer layer replaced or removed needs
no second read; a hidden file that a link of its own layer names after it
went by, and its layer is read a second time after the last layer, once
for each such layer, with its digest checked again
(`Flattened::rereads`). A link through a file or a symlink of an older
layer takes the mark of T-1193. `Flattened::links` counts the link
entries. The file entry gives the mode, the owner and the time of the
inode; a link entry has those of the link of the image.

Found by the comparison and fixed in place, in `extract`
(`crates/pod-extract/src/apply_later.rs`): a hard link whose target was
missing or a directory failed with a system error (`ENOENT`, `EPERM`); it
is now the refusal `Refusal::Link` (`safety::LINK_MISSING`), which
`flatten` gives too. A link whose directory above the target was not
there yet failed at once; it now waits for the end of its layer, as a
link whose target is not there. An entry below a link that waits was
written into a new directory that the link then removed; it is now
refused as an entry through a file of the same layer (`Refusal::Escapes`).

The tests. `crates/pod-extract/tests/flatten_links.rs` (10 tests, each
against `extract` of the same layers; `support::same` now compares the
names of each inode, `support::inodes`): a link to a file of an older
layer, a link whose target a later layer replaced by a file, by a
directory, by a symlink or removed, a chain in one layer and across
layers, a link after its hidden target in one layer (`rereads` 1), a link
before its target in its layer (also with an older target and with the
directory of the target after it), two links to one hidden target, a
missing target, a directory, a removed target and a target at the link
(`Refusal::Link`, the same text), a link out of the tree and through a
symlink or a file of an older layer, an entry below a link that waits,
and GNU tar with the arguments of incusd.
`crates/pod-extract/tests/flatten_random.rs`:
`random_layer_sets_with_hard_links_give_the_tree_of_extract` (300 seeded
sets, links to files of the layers seven times in eight); a set with two
faults can give two kinds of refusal (`extract` reads from the oldest
layer, `flatten` from the newest), and then the layers up to the layer
that each names refuse on the other side too. 20000 sets of each
generator and 30000 of a denser one (two names, 6 layers, 14 entries)
passed once in release. On the code before, 10 of 10 link tests failed
(`the hard link "b" names "a", which is not a file of the same layer
before it`; `not a refusal: cannot link "b" to "never": ... ENOENT`;
`an_entry_below_a_link_that_waits_is_refused`: not refused), and the
random run with links failed (`extract refused what flatten took (cannot
descend into "c": ENOENT)`). `cargo test -p pod-extract --all-features`:
114 unit tests, 20, 10 and 2 integration tests pass. `cargo clippy -p
pod-extract --all-targets --all-features -- -D warnings`, `cargo doc -p
pod-extract --no-deps --all-features` with `-D warnings`, `cargo fmt
--all --check`, `cargo check --manifest-path fuzz/Cargo.toml`,
`scripts/check-size.py` and `codegraph.py dups` pass; `sh
scripts/plant-each.sh --apply`: 0 stale.

The plants. `extract-flatten-link-before-target` (a link to a file of an
older layer goes out at once, before its target) fails
`a_link_to_a_file_of_an_older_layer_follows_its_target` (exit 101, `the
link usr/b comes before usr/a`); the run without it passes. The patch of
`extract-t1087-sparse-map-not-applied` has the new context of
`apply.rs` (the same defect): with it exit 101 (`the content differs`),
without it the test passes; `extract-hardlink-not-deferred` applies with
no change (exit 101 with it, 0 without).

New entry: T-1269 (a link to an inode that no name of the stream holds
after a second entry of its path in one layer fails with `Unsupported`).

For the hand-off: `pod_extract::flatten::Flattened::{links, rereads}`,
`safety::{Refusal::Link, LINK_MISSING}` are new. `extract` refuses a hard
link to a missing target or a directory with `Refusal::Link` (a system
error before), and a link waits for a missing directory above its target.
podvm can stream an image with hard links across layers with `flatten`
and drop its `extract` path for such an image; the unified form (the
prefix `rootfs/`, `metadata.yaml`) and the extended attributes wait for
T-1195.

# T-1195: `pod-extract`: `flatten` keeps the PAX records of the image, and takes a prefix and the entries of the caller (PodUtils/podvm#657)

**Source:** PodUtils/podvm#657 (COORD-241 of podvm), ask 1, items 3 and 4. Needs T-1193.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The ask, item 3: "The PAX records that pod-extract keeps: `SCHILY.xattr.*`, the ACLs (`SCHILY.acl.*`, as records for the reader of the tar), `path`, `linkpath`; the owners and modes of the image (not of the caller); the digest of each blob checked while it is read." Item 4: "A hook for the caller's own entries (podvm adds `/.podvm/podvm` and a `metadata.yaml` of incus), or a writer that the caller can append to."

An unified tarball of incus holds `metadata.yaml` and the tree under `rootfs/`. So the stream needs a prefix for each path, and a way for the caller to add entries before and after the tree.

## Premise

- Read: PodUtils/podvm#657; `crates/pod-extract/src/pax.rs` (`Member`, `records`: the classes of the PAX records; `xattrs` holds the `SCHILY.xattr.` and `SCHILY.acl.` records); `crates/pod-extract/src/xattr.rs` (`read`: the bounds `NAME_MAX`, `VALUE_MAX`, `NAMES_MAX`, `VALUES_MAX`, `RECORDS_MAX`, and the binary form of an ACL); `crates/pod-extract/src/acl.rs` (`to_xattr`: text to the binary form); `crates/pod-incus/README.md` (the unified tarball).
- `extract` converts an ACL text to `system.posix_acl_access` because it sets it on the tree. A tar needs the records that its reader reads: GNU tar and bsdtar read `SCHILY.acl.access` and `SCHILY.xattr.system.posix_acl_access` in their own ways.
- Not read: which records the unpack of incusd reads (`--xattrs`, `--acls`). Not measured: the size of the PAX headers of an image with many attributes.

## Approach

In the `flatten` of T-1193.

1. The records: for each visible entry, `SCHILY.xattr.NAME` for each attribute that `xattr::read` keeps, inside the same bounds, with the same refusals and the same count of those that it names (`Flattened.xattrs`), with `path` and `linkpath` where a name is past 100 bytes or not ASCII. An ACL that the entry holds in text is written as the text record that it read, and an ACL that it holds in the binary form is written as `SCHILY.xattr.system.posix_acl_access`; the first step of the work reads the unpack of incusd to decide, and the test names the choice. The marks of overlayfs (`trusted.overlay.`, `user.overlay.`) are named and not written, as `extract` does not set them. A `LIBARCHIVE.xattr.` record that `xattr::read` decodes (T-1088) is written as `SCHILY.xattr.NAME`. The other records (`mtime`, `uname`, the other `LIBARCHIVE.` records) are dropped as `extract` drops them.
2. The owners and the modes: the ids and the permission bits of the image, with the mode bits that `extract` keeps (setuid, setgid, sticky). The time of each entry is the time of the image, or 0 where the image has none, so that the stream does not depend on the clock of the caller.
3. The place: `Options::prefix` (a path, for example `rootfs/`; it must pass the lexical check) goes before each path of the image, and the entry of the prefix directory is written first, with the mode that the caller gives.
4. The entries of the caller: `Options::before` and `Options::after` take a closure that gets a `Builder` over the same writer (`tar::Builder` or a small wrapper), so that the caller writes `metadata.yaml` before the tree and `/.podvm/podvm` after it. An entry of the caller at a path of the image is refused with a name, not merged. The end blocks of the tar are written once, by `flatten`, after `after`; a flag leaves them out for a caller that appends more.
5. Tests in the test file `tests/flatten.rs` of the crate: a file with `security.capability` and a `user.` attribute, both read by the `tar` crate from the stream; an ACL in each form; a name past 100 bytes and a non-ASCII name; an attribute past a bound is named and not written; the prefix and the entries of the caller before and after (the order, the end blocks once); the same layers give the same bytes on two runs with a different clock.

## Prove

```sh
cargo test -p pod-extract --all-features flatten
cargo clippy -p pod-extract --all-targets --all-features -- -D warnings
```

## Done

2026-11-24, this commit.

The measure (item 1, the first step). incusd unpacks with GNU tar and
`--xattrs-include=*`, with no `--acls` (T-1193). GNU tar 1.35 as root
with these arguments, on crafted streams: `SCHILY.xattr.security.capability`
and `SCHILY.xattr.user.k` are set; `SCHILY.xattr.system.posix_acl_access`
(the binary form) is set; `SCHILY.acl.access` (the text form) is not read
(with `--acls` it is); a `SCHILY.xattr.` record of a hard-link entry is
not set. The choice: each ACL goes out in its binary form, as `extract`
sets it, also when the layer has its text form, so incusd sets it.

The change. `put` of `crates/pod-extract/src/flatten/entry.rs` writes the
attributes of `xattr::read` (the same bounds, the same records named, a
`LIBARCHIVE.xattr.` record decoded, the marks of overlayfs not written,
an ACL in its binary form) as `SCHILY.xattr.NAME` records in the PAX header
of each entry (`write::Out::head_with`), also for a file under the name of
a hard link and for a file read again; `Flattened::xattrs`
(`xattr::Count`, now `PartialEq`) counts them. The owners, the modes and
the times were those of the image already; a directory with no entry has
the time 0. `Options::prefix` (the lexical check, else `Usage` before the
first byte) goes before each path of the image and before the target of
each hard link; `Options::prefix_mode` gives the mode of its directory
entries; `Options::end` false leaves out the end blocks.
`flatten_with(&layers, &mut out, &options, before, after)` takes two
closures over `Entries` (`dir`, `file`, `file_from`, `symlink`; module
`crates/pod-extract/src/flatten/extra.rs`) in place of the closures in
`Options` of the approach, so that `Options` keeps `Clone` and `Debug`. The
order: the entries of `before`, the directories of the prefix, the tree,
the entries of `after`, the end blocks. An entry of the caller at a path
of the image in the stream, at a directory of the prefix or below a file
or a symlink of the image is refused (`Usage`, the path named); an entry
of `before` is checked after the tree. `Flattened::extra` counts the
directories of the prefix and the entries of the caller.

The tests. `crates/pod-extract/tests/flatten_records.rs` (7 tests, each
against `extract` of the same layers through `support::same`, the records
read with the `tar` crate, `support::xattrs`): `security.capability` and
a `user.` attribute, an ACL in each form, a `LIBARCHIVE.xattr.` record
alone, an attribute past a bound and a mark of overlayfs not written, the
records of a file under the name of a hard link, a name past 100 bytes
that is not ASCII, and the same bytes on two runs (a directory with no
entry at the time 0). `crates/pod-extract/tests/flatten_unified.rs` (6
tests): the unified tarball (the order, the mode of `rootfs`, a hard link
with the prefix, a symlink with its target, the end blocks once, the tree
below `rootfs/` and the names of each inode against `extract`), no end
blocks, an entry of the caller at a path of the image, below a symlink of
the image (the stream broken) and at the prefix, a prefix that is not a
path, the counts of the attributes, and GNU tar with the arguments of
incusd on the unified tarball (`metadata.yaml`, `rootfs/.podvm/podvm`,
`user.k` set). On the code before, 5 of the 7 tests of
`flatten_records.rs` failed (no record in the stream: `left: []`), and
`flatten_unified.rs` did not compile (no `flatten_with`, no
`Options::prefix`, no `Flattened::xattrs`). `cargo test -p pod-extract
--all-features`: 114 unit tests, 20, 10, 2, 7 and 6 integration tests
pass. `cargo clippy -p pod-extract --all-targets --all-features -- -D
warnings`, `cargo doc -p pod-extract --no-deps --all-features` with `-D
warnings`, `cargo fmt --all --check`, `cargo check --manifest-path
fuzz/Cargo.toml`, `scripts/check-size.py` and `codegraph.py dups` pass;
`sh scripts/plant-each.sh --apply`: 0 stale.

The plant `extract-flatten-link-target-without-prefix` (a hard link names
its target with no prefix) fails
`the_prefix_and_the_entries_of_the_caller_make_a_unified_tarball` (exit
101, `left: Some("etc/a")`); the run without it passes.

New entry: T-1270 (the attributes of a hard-link entry: `extract` sets
them on the inode, the stream drops them, GNU tar does not set them).

For the hand-off: `pod_extract::flatten::{flatten_with, Entries}`,
`Options::{prefix, prefix_mode, end}`, `Flattened::{xattrs, extra}` are
new. podvm can stream the unified tarball of incus with no tree on the
disk: `flatten_with` with `Options { prefix: "rootfs/".into(), .. }`,
`before` writes `metadata.yaml`, `after` writes `rootfs/.podvm/podvm`
(and its directory), into a pipe that `pod_incus::ImageData::Unified`
reads as a `Payload` with no length; the gzip of the upload is T-1196.

# T-1196: `pod-gzip`: a writer of gzip members, one member for each block, by up to eight threads, with the same bytes for any count of threads (PodUtils/podvm#657)

**Source:** PodUtils/podvm#657 (COORD-241 of podvm; PodUtils/podvm@T-2085 and PodUtils/podvm@T-2081; PodUtils/podrunner#347), ask 2.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm uploads the unified tarball to incusd as gzip where incusd's images lack room: as gzip the upload is about a third of the tree. The ask: podvm's `PodUtils/podvm:crates/podvm/src/incus/gzip.rs` at `cd51868e` (`Members`, 186 lines with `Upload`): blocks of 2 MiB, each one gzip member (RFC 1952, section 2.2), compressed by up to eight threads in batches, written in order. The bytes do not depend on the count of threads, so a SHA-256 of the stream is stable (podvm uses it as the fingerprint of incusd, PodUtils/podvm@T-2081). Its tests: each size and thread count gives the input back with the same bytes; a writer that fails gives its error (EPIPE). podvm asks podcrates to take it as it is or with changes, and then takes the crate. podvm's note on the speed: its release profile is `opt-level = "z"` with LTO; the upload of a tree of 274 MB took about 3 s on four threads (about 90 MB/s, an estimate); `gzip -1` of GNU took 3.3 s on one thread; a per-package `opt-level = 3` changed no byte of the binary with LTO.

No crate of podcrates writes gzip in parallel. `pod-core` has no compression crate, and `pod-extract` reads gzip only. The writers of `pod-actions-store` and the tests use `flate2` with one thread and a whole buffer.

## Premise

- Read: PodUtils/podvm#657; `PodUtils/podvm:crates/podvm/src/incus/gzip.rs` at `cd51868e` through the mirror (`Members`: `new(inner, threads)`, `write`, `finish`, `flush` that writes nothing; `BLOCK` 2 MiB; `MAX_THREADS` 8; `Compression::fast()`; `Upload` and `wanted` with `ROOM_TIMES`, which are the policy of podvm's incus upload); `crates/pod-extract/src/layer.rs` and `crates/pod-extract/src/members.rs` (the reader of many members); `Cargo.toml` (`flate2` with the Rust backend, no C).
- Read in that file: `drain` spawns one thread for each full block, waits for all of them, then writes the members. So the caller does not write while a batch compresses, and the threads wait while the caller fills the next batch: the threads and the producer take turns.
- Not read: the bytes of the header that `flate2` writes (the OS byte, the XFL byte): the SHA-256 must agree between hosts, so each of them must not depend on the host. The bytes of a member depend on the version of the backend; a bump of `flate2` or `miniz_oxide` can change the SHA-256.
- Not measured: the speed in podcrates. podvm's figure is an estimate from one upload.

## Approach

A new crate `pod-gzip` (a name in the crate table of `docs/design.md`, section 4, with its entry in `README.md` and a crate README with its API table, adoption map and parity: `scripts/check-design-paths.py`). It is portable, has no pod dependency and prints nothing.

1. Take `Members` as it is: `Members::new(inner, threads)`, `Write`, `finish() -> io::Result<W>`, `BLOCK`, `MAX_THREADS`, `host_threads()`. `Upload` and `wanted` (the choice of plain or gzip by the free space of incusd) stay in podvm: they are its policy.
2. One change: a pipeline in place of the batch. A fixed pool of threads (the count given) takes blocks from a bounded queue and returns members in order, so the producer writes while the threads compress, and at most `threads` + 2 blocks are in memory. The bytes stay the same for each count of threads and each pattern of writes (the rule of the block offsets).
3. An error of the inner writer (EPIPE) comes out of the next `write` or of `finish`, with the same `io::Error` kind; the threads stop; no thread outlives the value (drop joins them).
4. The header: fixed bytes (no name, time 0, one XFL, one OS byte that does not depend on the host). A golden test holds the SHA-256 of the output for one input at the locked version of `flate2`; a bump of the backend fails it and the owner of the bump changes the vector in the same commit (the same rule as the wire vectors).
5. The level: `Compression::fast()` as podvm; `with_level` for a caller that wants another. Measure the backends before the take: `miniz_oxide` (the default), and a C backend (`zlib-ng` or `libdeflate`, built by zig, allowed by the rule of the owner and static). The crate takes a C backend only when it is faster by 2x or more at four threads on the tree of the test and the static check on each target passes. Write the figures in the file RESULTS.md of the crate if the crate is a measured crate (`scripts/check-results.py`).
6. Tests: for each size (0 bytes, 1, `BLOCK` - 1, `BLOCK`, `BLOCK` + 1, three blocks and a part) and each count of threads (1, 2, 4, 8) the output is read back by `flate2::read::MultiGzDecoder` and by the `gzip -dc` of the host (where it exists) to the input; the output bytes are equal for each count of threads and each split of the writes (1 byte, 4097 bytes, `BLOCK`); a writer that fails after N bytes gives its error and the value stops its threads; `flush` writes nothing; an empty stream is one empty member; a plant: a member written out of order fails the equality test.
7. The hand-off: a COORD issue `(to podvm)` with the tag; podvm replaces its `PodUtils/podvm:crates/podvm/src/incus/gzip.rs` (`Members`) with the crate on that day. `pod-extract` `layer` may read the output (the test above reads it through that reader as a second reader).

## Prove

```sh
cargo test -p pod-gzip --all-features
cargo clippy -p pod-gzip --all-targets --all-features -- -D warnings
```

## Done

2026-11-24, this commit. The new crate `crates/pod-gzip` (`Members`), from
podvm's writer, with a bounded pool of threads in place of the batch.

What came from podvm (`crates/pod-gzip/SOURCES`, PodUtils/podvm at
`cd51868e`): `Members::new`, `Write`, `finish`, `flush` that writes
nothing, `BLOCK`, `MAX_THREADS`, `host_threads` and `member`
(`PodUtils/podvm:crates/podvm/src/incus/gzip.rs` to
`crates/pod-gzip/src/lib.rs`); the two tests of the writer with their
names (`PodUtils/podvm:crates/podvm/src/incus/import_tests.rs` to
`crates/pod-gzip/tests/members.rs`). `Upload`, `wanted` and `ROOM_TIMES`
stay in podvm.

The change. `crates/pod-gzip/src/pool.rs`: a fixed pool of `threads`
threads takes the numbered blocks from a queue and gives back each member
with its number. The writer gives a full block to the queue and returns;
it writes each member that is ready, in order, from the caller's thread
(the inner writer needs no `Send`). At most `limit()` = `threads` + 1
blocks are in flight: a write that would give one more waits for the
member of the oldest block. The first error (of the inner writer or of a
thread) stops the threads and comes out of each later call with its
`io::ErrorKind`; a panic of a thread is an error of its block, not a hang;
drop joins the threads. `Members::with_level` and `FAST` give the level.
The header of each member is fixed (MTIME 0, OS 255, the XFL of the
level), so the bytes are equal to the bytes of podvm's writer.

Found and fixed in place: in podvm's writer a write after an error went
on, and the members of the failed batch were lost with no later error;
here each call after the first error fails
(`after_an_error_of_the_inner_writer_each_call_fails`).

The tests, first against podvm's batch (the import with the test hook of
the compressor), then against the pool:

- `crates/pod-gzip/src/tests.rs` (a compressor that the test holds):
  `the_producer_writes_while_the_threads_compress` and
  `a_fast_producer_waits_at_the_limit` failed on the batch ("block 2
  waits on the threads: timed out waiting on channel"; "block 2: timed
  out waiting on channel"), and pass on the pool; also
  `a_panic_of_a_thread_is_an_error_not_a_hang`,
  `an_error_of_the_compressor_comes_out`, `no_thread_outlives_the_writer`,
  `a_write_after_an_error_gives_the_error_again`. 50 runs in a loop
  passed.
- `crates/pod-gzip/tests/members.rs`: each size at 1, 2, 3, 8 and 64
  threads through `MultiGzDecoder`; the split of the writes (1 byte, 4097
  bytes, `BLOCK`) at 1, 2, 4 and 8 threads; one member for each block with
  the fixed header; an empty stream is one member of 20 bytes; `gzip -dc`
  of the host; EPIPE; the members reach the inner writer while the stream
  goes on;
  `after_an_error_of_the_inner_writer_each_call_fails`, which failed on
  the batch ("block 3 written after the error of block Some(2)").
- `crates/pod-gzip/tests/golden.rs`: the golden vector, the SHA-256 of
  three blocks and 12345 bytes at flate2 1.1.11 and miniz_oxide 0.9.1,
  equal at 1 and 8 threads and on the batch: level 1
  `a735f6bd6d6ac30408360ad5269955db7aadbfe396083fe54d26a6311aab0046`,
  level 6 `929099a82fa2032c76294be86155b5f1ff84db20a11a975992dee65a691572b2`.

The plant `scripts/plants/gzip-queue-unbounded.patch` (no wait at the
limit, a queue of 1024 times the limit): `a_fast_producer_waits_at_the_limit`
fails with "the producer did not wait at the limit: Ok((4, 4, 3))"; it
passes with no plant.

Checks: `cargo test -p pod-gzip --all-features` (6 unit, 1 golden, 8
members); clippy of `pod-gzip`, `static-probe` and `static-probe-lean`
with `-D warnings`; `cargo doc` with `-D warnings`; `cargo fmt --all
--check`; `scripts/check-design-paths.py`; `scripts/check-publish-order.py`
(68 crates); `scripts/check-probe.py --no-tree` (0 faults);
`scripts/check-sources.py` (2 files, 0 changes); `plant-each.sh --apply` (0
stale); `codegraph.py new` (0 clones or twins); `check-windows.sh`
(0 faults). The lean probe built with cargo-zigbuild for
`x86_64-unknown-linux-musl` passed `scripts/check-static.sh`.

Not done here: the measure of a C backend (Approach 5) is T-1321; the
second reader through `pod-extract` (Approach 7) was not added: `gzip -dc`
and `MultiGzDecoder` are the two readers. The hand-off: a COORD issue
`(to podvm)` with the tag that carries the crate; podvm then replaces its
`Members` with `pod_gzip::Members` (the adoption map of
`crates/pod-gzip/README.md`), and keeps `Upload` and `wanted`.

# T-1205: `pod-hostprobe`: `usage::Mounts`, the three cgroup directories of a process from the text of `/proc/self/mountinfo`, where a mount of cgroup is refused (PodUtils/podvm#659)

**Source:** PodUtils/podvm#659 (COORD-243 of podvm; PodUtils/podvm@T-2086, for PodUtils/podrunner#350), ask 1 to 5.
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm: "The init of an incus instance of podvm (PID 1) mounts the cgroup file systems at `/.podvm/.meter` and opens the files with `usage::Meter::v2`, `v1_memory` and `v1_cpu`. On a hosted ubuntu-24.04 runner (incus of apt, cgroup v2), the AppArmor profile of incus allows a cgroup mount only under `/sys/fs/cgroup`. The mount failed with EACCES, and each value was null (podvm `kvm.yml` run 45381917515, experiment 471; the kernel log: `apparmor="DENIED" operation="mount" ... name="/.podvm/.meter/" fstype="cgroup2"`). The instance already has the mounts that LXC made in its cgroup namespace at `/sys/fs/cgroup`." The usage of a cgroup is the work of T-1120 (PodUtils/podvm#650). Without this entry each value of the meter is `None` on that runner, so podvm cannot report the CPU time, the peak of memory and the OOM kills of a run of an incus instance.

The ask: a function of `pod_hostprobe::usage` that gives the three directories of `Meter::open(v2, v1_memory, v1_cpuacct)` from a text of `/proc/self/mountinfo`.

1. A line with `cgroup2` as the file system type gives `v2`. A line with `cgroup` gives `v1_memory` where its super options hold the item `memory`, and `v1_cpuacct` where they hold `cpuacct` (an item, not a prefix: `memoryx` is not `memory`).
2. Only a mount whose field `root` is `/` counts. In a cgroup namespace it is the root of the namespace. A mount of a sub-tree is another cgroup.
3. The octal escapes of the mount point are undone (`\040`). A bad or cut escape, a path that is not absolute, or a line with no ` - ` does not count.
4. The last line of a kind wins: a later mount at a point covers an earlier one.
5. A check of each mount point with `statfs(2)` (`CGROUP2_SUPER_MAGIC`, `CGROUP_SUPER_MAGIC` 0x27e0eb), so that a mount over the point hides it. podvm gives the check as a function, so that a test can give the type.

podvm has its own copy in `PodUtils/podvm:crates/podvm/src/incus/usage/mounts.rs` at `88e1a0d`, and takes the function at the next tag that has it. Its table test is `the_cgroup_mounts_of_the_instance_come_from_mountinfo` (`PodUtils/podvm:crates/podvm/src/incus/usage_tests.rs`): a hosted runner, a sub-tree, the hybrid layout, an option that only starts with `memory`, an escaped space, a bad and a cut escape, a relative path, no separator, too few fields, another file system, the last line, empty, and a tmpfs over the mount point. podvm also chooses, of two meters, the one that reads more values (`incus::usage::better`); that part stays in podvm.

## Premise

- Read: PodUtils/podvm#659 (the author is a COLLABORATOR); `crates/pod-hostprobe/src/usage.rs` (`Meter::open(v2, v1_memory, v1_cpuacct)` takes three `Option<&Path>` and opens the files; it reads no mountinfo and mounts nothing); `crates/pod-hostprobe/src/cgroup.rs` (`ROOT`, `CGROUP2_SUPER_MAGIC` from `linux_raw_sys`, and `probe`, which reads `/proc/self/cgroup` and runs `statfs` on `/sys/fs/cgroup` alone); `crates/pod-hostprobe/src/sys/statfs.rs` (`statfs(&CBuf) -> Result<Statfs, Errno>` with `f_type`, correct on 32-bit targets); `crates/pod-hostprobe/src/mounts.rs` (the verdicts of mount probes, not a reader of mountinfo). `linux-raw-sys` has `CGROUP_SUPER_MAGIC`.
- Reuse: no module of the workspace parses a line of mountinfo. The one reader is `pod_testkit::nobody::mount_options` (`crates/pod-testkit/src/nobody.rs`): it is test support, takes the field 4 (the mount point) as plain text with no unescape, and returns the options of the top mount; it reads no file system type and no root. It stays as it is: a product crate does not depend on `pod-testkit`. `scripts/codegraph.py similar mountinfo` and `similar octal escape mount point` found no other reader or unescape of the octal form (`pod-incus::wire::escape` and the others write escapes of other formats).
- Format of a line (`proc(5)`): `ID PARENT MAJ:MIN ROOT MOUNTPOINT OPTIONS [OPTIONAL...] - FSTYPE SOURCE SUPEROPTIONS`. The optional fields are 0 or more, so the separator ` - ` locates the end of them; the kernel escapes space, tab, newline and backslash in the mount point as `\040`, `\011`, `\012` and `\134`.
- Not read: the code of podvm at `88e1a0d` (the mirror holds the issue, and the file is a copy that podvm moves here; its table test is the oracle of the cases above). Not measured: a hosted runner; the AppArmor refusal is the report of podvm.

## Approach

A new file crates/pod-hostprobe/src/usage/mounts.rs (a module of `usage`, which has 244 lines; each file stays under 500 lines), with the table of tests in crates/pod-hostprobe/src/usage/mounts/tests.rs. The module is pure: it reads no file and calls no system call, except in the one function that takes the `statfs`.

1. The type: `pub struct Mounts { pub v2: Option<PathBuf>, pub v1_memory: Option<PathBuf>, pub v1_cpuacct: Option<PathBuf> }` with `Mounts::of(mountinfo: &str) -> Mounts` and `Mounts::of_host() -> Mounts` (reads `/proc/self/mountinfo` bounded by `MAX_FILE` times 16, takes the check of the type from `statfs`). A method `Mounts::meter(&self) -> Meter` calls `Meter::open(v2, v1_memory, v1_cpuacct)` with the three directories, so that a caller needs no glue.
2. The order of the sources, for each line: split at the first ` - ` that follows the field 6 (the first six fields are `ID PARENT MAJ:MIN ROOT MOUNTPOINT OPTIONS`; the optional fields end at the separator, which is a field by itself); take `FSTYPE` and `SUPEROPTIONS` after it (the source field is the middle one; a line with fewer than 3 fields after the separator does not count). `ROOT` must be `/` (ask 2; a root that holds an octal escape is not `/`, so no unescape of it). `FSTYPE` `cgroup2` sets `v2`. `FSTYPE` `cgroup` sets `v1_memory` for the item `memory` in the comma list of `SUPEROPTIONS`, and `v1_cpuacct` for the item `cpuacct` (the whole item: `memoryx` does not count; a mount of `cpu,cpuacct` sets `v1_cpuacct` only, a mount of `memory,hugetlb` sets `v1_memory`).
3. The mount point: undo `\NNN` (exactly three octal digits, value up to 255, bytes, not chars, then a UTF-8 check: a point that is not UTF-8 does not count, as `Path` takes bytes on Unix and `OsStr::from_bytes` keeps it, so keep the bytes as `PathBuf` through `OsStringExt`). A bad escape (`\9`, `\1x`), a cut one (`\04` at the end), a path that is not absolute, or a point with a NUL does not count. A line that does not count leaves the earlier value as it was (the line is skipped, not an error). `Mounts` keeps no reason for it.
4. The last line wins: a later line of a kind replaces the earlier one (ask 4), but only a line that counts and whose mount point passes the check. The check is an argument: `Mounts::of_with(mountinfo: &str, magic: &dyn Fn(&Path) -> Option<u64>)` asks `magic` for the `f_type` of the mount point, and the line counts where the answer is the expected one (`CGROUP2_SUPER_MAGIC` for `cgroup2`, `CGROUP_SUPER_MAGIC` for `cgroup`). A mount point that a tmpfs covers answers the type of the tmpfs, so its line does not count and the earlier line of the kind stays. `Mounts::of` is `of_with` with a check that always agrees. `of_host` passes the `statfs` of `crate::sys` (`CBuf::new(path)` then `sys::statfs`, field `f_type`); the constants are `cgroup::CGROUP2_SUPER_MAGIC` and a new `CGROUP_SUPER_MAGIC` beside it, both from `linux_raw_sys`. The test names this choice.
5. The bounds: at most 4096 lines are read, and a line past 8 KiB does not count, so that a hostile `mountinfo` costs a bounded work; the result has at most 3 paths.
6. Tests (the table of podvm, as a table in crates/pod-hostprobe/src/usage/mounts/tests.rs): a hosted runner of cgroup2 (`/sys/fs/cgroup` of type `cgroup2`, with the optional fields `shared:5`); a hybrid layout with `cpu,cpuacct` and `memory`; a sub-tree (root `/lxc/x`) does not count; `memoryx` is not `memory`; an escaped space (`/a\040b`); a bad escape; a cut escape; a relative mount point; no ` - `; too few fields; `tmpfs` as `FSTYPE`; two lines of one kind, the last wins; an empty text; a tmpfs over the mount point (the check returns the tmpfs type: the line before wins, or the field is `None`); a line of 9 KiB. A test of `meter`: the three paths reach `Meter::open` (a tempdir with the files of `cgroup2` gives `Version::V2`). A test of `of_host`: the call returns with no panic and, where `/sys/fs/cgroup` is cgroup2, `v2` is a directory that exists (skip with a reason where the host has no cgroup file system, as the other host tests of the crate do).
7. Docs: the row `usage` of `crates/pod-hostprobe/README.md` and the adoption map of `docs/design.md` (the row of `podvm::incus::usage::Meter`) name `Mounts`; podvm opens the meter with `Mounts::of_host().meter()` where its own mount at `/.podvm/.meter` fails (EACCES), and keeps `better`. The `SOURCES` file of the crate names `PodUtils/podvm:crates/podvm/src/incus/usage/mounts.rs` at `88e1a0d`.
8. The hand-off: a COORD issue `(to podvm)` with the tag; podvm replaces its copy of `mounts.rs` with `usage::Mounts` on that day. The release tag follows the rule of `docs/maintenance.md`.

## Prove

```sh
cargo test -p pod-hostprobe --all-features usage
cargo clippy -p pod-hostprobe --all-targets --all-features -- -D warnings
python3 -I scripts/codegraph.py similar mountinfo
```

## Done

2026-11-24, this commit. `pod_hostprobe::usage::Mounts`
(`crates/pod-hostprobe/src/usage/mounts.rs`): the fields `v2`,
`v1_memory` and `v1_cpuacct` (each an `Option<PathBuf>`), `of(text)` (no
check of the mount points), `of_with(text, magic)` (`magic` gives the
`f_type` of a mount point, or `None` where `statfs` fails), `of_host() ->
Result<Mounts, Failure>` (reads `MOUNTINFO` up to `MAX_FILE` times 16 and
checks each point with `statfs(2)`) and `meter()` (`Meter::open` of the
three directories). The constants `MOUNTINFO`, `MAX_LINES` (4096) and
`MAX_LINE` (8 KiB), and `cgroup::CGROUP_SUPER_MAGIC` from
`linux_raw_sys`. The module reads the table as bytes: a mount point keeps
its bytes also where they are not UTF-8. A line counts where the
separator `-` is a field after the six fixed fields, three fields or more
follow it, `ROOT` is `/`, the mount point is absolute after the octal
escapes are undone (exactly three digits, up to `\377`; no NUL), and the
check gives `CGROUP2_SUPER_MAGIC` for `cgroup2` or `CGROUP_SUPER_MAGIC`
for `cgroup`. `memory` and `cpuacct` are whole items of the super
options. The last line of a kind that counts wins.

Two choices differ from the Approach. `of_host` returns a `Result` and
not `Mounts`: a failed read of the table goes to `Meter::note`, so the
reason of each `None` is not lost. The adoption map row of
`podvm::incus::usage::Meter` is in `crates/pod-hostprobe/README.md`, not
in `docs/design.md`; the new row is there, beside the `usage` row of the
API. `SOURCES` names podvm's copy at `88e1a0d` in a comment, with no
`file` line: the module is written from the ask, and the blob of podvm's
file was not read (the session has no access to PodUtils/podvm).

Tests (`crates/pod-hostprobe/src/usage/mounts/tests.rs`, 8):
`usage::mounts::tests::the_cgroup_directories_come_from_mountinfo` (31
rows: the table of PodUtils/podvm#659 and more), `a_line_of_the_bound_counts`,
`a_line_past_the_line_bound_of_the_table_is_not_read`,
`an_escape_keeps_the_bytes_of_the_mount_point`,
`the_check_takes_the_magic_of_each_kind`,
`a_mount_point_that_fails_the_check_does_not_count`,
`the_meter_opens_the_directories_of_the_mounts` and
`the_mounts_of_the_host_pass_their_check` (on this host, a hybrid:
`unified`, `memory` and `cpuacct` of `/sys/fs/cgroup`). On a stub that
returns no directory, 6 of the 8 fail (for example `left: Mounts { v2:
None, .. }`, `right: Mounts { v2: Some("/sys/fs/cgroup"), .. }`). Seven
mutations of the parser fail the table: no check of the root, a prefix
match of the items, no check of an absolute path, no check of a NUL, a
first digit of an escape up to 7 (`\501` gives `/aA`), the super options
in the field of the source, and a search of the separator from field 0.

The plant `hostprobe-mounts-point-check-ignored` (the two checks of
`scan` removed) fails
`a_mount_point_that_fails_the_check_does_not_count` (`left: Mounts { v2:
Some("/b"), .. }`, `right: Mounts { v2: Some("/a"), .. }`, exit 101); the
run without the plant passes (exit 0).

`cargo test -p pod-hostprobe --all-features`: 200 unit tests and each
test target pass. `cargo clippy -p pod-hostprobe --all-targets
--all-features -- -D warnings`, `cargo doc -p pod-hostprobe --no-deps
--all-features` with `-D warnings` and `cargo fmt --all --check` pass.
`sh scripts/plant-each.sh --apply`: 0 stale. The test binary of
`x86_64-unknown-linux-musl` (`cargo zigbuild`) is static
(`scripts/check-static.sh`) and passes the 8 tests.
`python3 -I scripts/codegraph.py similar mountinfo` finds `Mounts` first
and `pod_testkit::nobody::mount_options` (test support) beside it.

For the hand-off: `pod_hostprobe::usage::{Mounts, MOUNTINFO, MAX_LINES,
MAX_LINE}` and `cgroup::CGROUP_SUPER_MAGIC` are new. Where the mount at
`/.podvm/.meter` fails (EACCES), podvm opens the meter with
`Mounts::of_host()?.meter()` (a caller that keeps the run can give a
failure of `of_host` to `note` of `Meter::default()`), keeps
`incus::usage::better`, and removes its copy
`PodUtils/podvm:crates/podvm/src/incus/usage/mounts.rs` at the tag that
has this entry.

# T-1253: `pod-extract`: the sidecar row of a removed path holds for a directory that an entry below it makes again

**Source:** T-1193 (a finding of its work)
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A whiteout or a replacement removes a path from the tree, and its sidecar
row stays: the sidecar takes rows and never drops one. A later layer that
writes `d/x` with no entry for `d` makes `d` again (mode 0755, the ids of
the process), and no row of the new `d` comes. The last row of `d` is
then the row of the removed directory: its ids, its mode and its
attributes. A reader of the sidecar (the export of podvm, the restore of
the owners) gives the removed entry's ids and mode to the new directory.

## Premise

- Read: `crates/pod-extract/src/sidecar.rs` (`push`, `push_dir`,
  `kept_dir`; "the last row of a path holds"); `crates/pod-extract/src/remove.rs`
  (`apply` writes no row); `crates/pod-extract/src/safety/walk.rs` (`step`
  makes a missing directory with mode 0755 and no row).
- `crates/pod-extract/src/modes.rs` (`DirModes::forget`,
  `DirModes::layer`) already forgets the mode of a removed directory; the
  sidecar has no such step.
- Not measured: how many directories of real images a layer makes again
  after a whiteout.

## Approach

1. When a whiteout, an opaque marker or a non-directory removes a path
   that has a row, write a row that says that the path is gone (a field
   `removed`), or write a row for each directory that `step` makes for an
   entry below it, with the ids of the process, mode 0755 and the reason
   "made for an entry below it". Take the form that the readers of the
   sidecar can read; name it in the README of the crate.
2. A test of `crates/pod-extract/src/drive.rs` or its modules: layer one
   has `d/` with uid 1000 and mode 0700, layer two removes `d` and writes
   `d/x`; the last row of `d` does not give uid 1000 or mode 0700. It
   fails on the code before the fix.

## Prove

```sh
cargo test -p pod-extract --all-features
```

## Done

2026-11-24, this commit. The second form of the approach: a row for each
directory that the walk makes for an entry below it.

The change. `safety::open_parent_made` (crate-private, with
`safety::Parent`) walks as `open_parent` with the directories made, and
gives the index of the first directory that the call made (`step` now
says if its `mkdirat` made the directory; `EEXIST` is not a make).
`apply_layer` and the hard links that wait for the end of the layer
(`apply_later.rs`, `link_later`) take it, and `apply_made.rs` (`rows`)
writes one row for each made directory, the parents first, before the
row of the entry, with `Sidecar::push_dir`. The row has the form of each
other row: owner 0, mode 0755 and the ids that the process applied, with
the reason of each difference. The call: owner 0 and not the ids of the
process, as the approach said, so that the row gives the directory that
`flatten` writes for the same path (mode 0755, owner 0), and a reader of
the sidecar needs no new field. Under a process that is not root the
row names the ids that the kernel did not apply, as for a directory
entry `0:0 0755` of the image. The README of the crate, rule 2, names the
form. `pod_extract::safety::open_parent` and `open_parent_with` do not
change.

The test. `drive::records::a_directory_made_again_below_a_removed_one_does_not_keep_its_old_row`:
layer one has `d/` with uid 1000 and mode 0700, layer two has `.wh.d`
and `d/sub/x`; the last rows of `d` and `d/sub` give owner 0 and mode
0755. On the code before it failed: `d: the last row is not of the new
directory` with the last row
`{"path":"d","uid":1000,"gid":1000,"mode":"0700",...}`. `support::same`
of `crates/pod-extract/tests/` now needs the row of each directory of the
stream, also of a directory that a file below it made (before: no row and
mode 0755 and owner 0 in the stream); on the code before, the random tests
of `crates/pod-extract/tests/flatten_random.rs` failed with it (`the ids
of b/b (Directory, mode 0755)`, `left: None`). `cargo test -p
pod-extract --all-features`: 115 unit tests, 20, 10, 2, 7 and 6
integration tests pass. `cargo clippy -p pod-extract --all-targets
--all-features -- -D warnings`, `cargo doc -p pod-extract --no-deps
--all-features` with `-D warnings`, `cargo fmt --all --check` and `cargo
check --manifest-path fuzz/Cargo.toml` pass; `sh scripts/plant-each.sh
--apply`: 0 stale.

For the hand-off: the sidecar has one row more for each directory that
the extraction made for an entry below it (owner 0, mode 0755), so
`Extracted::sidecar_rows` and, for a process that is not root,
`Extracted::ownership_dropped` count them, and `Extracted::first_dropped`
can name one. No public item changed.

# T-1254: `pod-extract`: a fuzz target of `flatten`, the reader of untrusted layers into one tar stream

**Source:** T-1193 (a finding of its work)
**Category:** chore
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`flatten` reads the layers of an untrusted image and keeps a trie of its
paths in memory. The fuzz target `extract_layer`
(`fuzz/fuzz_targets/extract_layer.rs`) runs `apply_layer` alone, and no
fuzz target runs `flatten`: a panic of the trie, of the marks or of the
writer on a crafted layer is not searched for.

## Premise

- Read: `fuzz/src/targets/podvm.rs` (`extract_layer`, `layer_run`);
  `fuzz/Cargo.toml` (one `[[bin]]` for each target); `fuzz/README.md`.
- `flatten` makes no system call and needs no directory, so its target is
  faster than `extract_layer`.

## Approach

1. A target `flatten_layers`: the input split into one to four layers
   (a byte gives the count and the compression of each), each written as a
   blob with its true digest, and `flatten` into a `Vec<u8>` with a small
   `Options::paths_max`.
2. The checks: no panic; on success the stream reads with the `tar`
   reader to its end, each path is in it once, and no path has `..` or is
   absolute; on a failure after the first byte the stream ends with the
   block of 0xff.
3. Seeds from the layers of `crates/pod-extract/tests/flatten.rs`; the
   row of the target in `fuzz/README.md` and in the CI list of targets.

## Prove

```sh
cargo check --manifest-path fuzz/Cargo.toml
cargo test --manifest-path fuzz/Cargo.toml --lib
cargo test -p pod-extract --all-features --test flatten a_file_cut_one_byte_short_breaks_the_stream
sh scripts/fuzz.sh 300 flatten_layers
```

## Done

2026-11-24, this commit.

The change. The fuzz target `flatten_layers`
(`fuzz/src/targets/flatten.rs`, `fuzz/fuzz_targets/flatten_layers.rs`,
its `[[bin]]` in `fuzz/Cargo.toml`, its row in `fuzz/README.md` and in
`TARGETS` of `fuzz/src/lib.rs`; `scripts/fuzz.sh` and `fuzz.yml` list
the targets by `cargo fuzz list`). The first byte gives the count of
layers (1 to 4) and the compression of each (tar, gzip, zstd); a length
of two bytes goes before each blob but the last. Each blob is a file
with its true digest. `flatten` writes into a sink of 4 MiB with
`paths_max` 256. The checks: no panic; the count of the bytes; on success
the `tar` reader reads the stream to its end, with one entry for each of
`written + implied + extra`, no path or hard-link target absolute or with
`..`, and each path once unless one layer names it twice (two entries of
one path in one layer go out in their order, T-1193, so the check of the
Approach holds only with that exception; a layer that the `tar` reader
cannot read skips it); on a failure after the first byte the stream ends
with the block of 0xff and the `tar` reader fails on it. The target does
not compare the tree with `extract`: that needs a tree on the disk for
each run, and `crates/pod-extract/tests/flatten_random.rs` does it. The
fuzz crate takes `sha2` and `tar` (in its lock file already). Nine
seeds in `fuzz/seeds/flatten_layers/`, from the layers of
`crates/pod-extract/tests/flatten.rs`: whiteouts, an opaque directory, a
file replaced by a directory and back, an entry through a symlink of an
older layer, hard links across layers, a path two times in one layer,
long names in PAX headers (gzip), a gzip, a zstd and a tar layer in one
image, and an older gzip blob cut short. The unit test
`targets::flatten::tests::the_seeds_of_flatten_layers_read` holds what
each seed reaches.

Found by the target and fixed in place (`crates/pod-extract/src/flatten/write.rs`):
the stable test `each_target_survives_mutations` failed on a mutation,
"a broken stream of 1538 bytes: the data ended 1 bytes early". After a
failure in the data of a file, `Out::broken` wrote its block of 0xff
where the data went. Where the data was short by the bytes that, with the
padding, make one block, the block filled the data and the padding: the
stream then ended at a header position with no end blocks, a reader took
it as whole (GNU tar takes a stream with no end blocks, T-1193), and the
last byte of the file was 0xff. `Out` now keeps the bytes of data and
padding that the last header owes; where they are one block or less,
`broken` writes them as 0xff first, so the block of 0xff is where a
header goes. Where they are more, the stream ends in the data and the
reader fails there. The test
`a_file_cut_one_byte_short_breaks_the_stream` (`crates/pod-extract/tests/flatten.rs`)
fails on the code before the fix ("the tar reader takes the broken
stream of 1536 bytes"). The plant
`extract-flatten-broken-block-fills-the-data` holds the old fill: with
it, the test fails (exit 101); without it, it passes.

The run. `sh scripts/fuzz.sh 300 flatten_layers` here (nightly-2026-11-18,
cargo-fuzz 0.13.2, the address sanitizer): 382536 runs in 301 s, 2889 new
units, no crash, exit 0. `cargo test --manifest-path fuzz/Cargo.toml
--lib`: 15 passed, 5 ignored. `cargo test -p pod-extract --all-features`:
each binary passes (117 unit tests; 22 in `flatten`). `cargo clippy -p
pod-extract --all-targets --all-features -- -D warnings`, `cargo check
--manifest-path fuzz/Cargo.toml --bins`, `cargo clippy --manifest-path
fuzz/Cargo.toml --all-targets -- -D warnings`, `cargo fmt --all --check`
and `cargo fmt --manifest-path fuzz/Cargo.toml --check` pass; `sh
scripts/plant-each.sh --apply`: 0 stale; `python3 -I scripts/codegraph.py
dups`: no new finding.

# T-1255: `pod-extract`: the umask of the process cuts the mode of a directory that an entry below it makes

**Source:** T-1193 (a finding of its work)
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Rule 6 of `crates/pod-extract/README.md` says that the umask of the
process does not change a mode. A directory that a layer names with no
entry (a file `usr/bin/x` with no entry for `usr/bin`) is made by
`step` with `mkdirat(0o755)`, and the kernel cuts that mode by the umask:
a process with the umask 077 gives the directory 0700, and a user of the
image that is not its owner cannot go through it. The pass after the last
layer does not set it: it has no entry. `flatten` writes such a directory
with mode 0755, so its tree differs from the tree of `extract` under a
umask that is not 022, and the comparisons of
`crates/pod-extract/tests/flatten.rs` and
`crates/pod-extract/tests/flatten_random.rs` hold only under 022.

## Premise

- Read: `crates/pod-extract/src/safety/walk.rs` (`step`, `mkdirat` with
  0o755); `crates/pod-extract/src/apply.rs` (`make_dir` sets the mode of a
  directory entry through its descriptor; nothing sets the mode of a
  directory made in the walk).
- Not measured: the umask of the callers of podvm and podrunner.

## Approach

1. After `mkdirat` in `step` (and in `in_root_parent`), set the mode
   0755 through a descriptor opened with `O_NOFOLLOW`, as `make_dir` does,
   when the make came from this call (not on `EEXIST`).
2. A test that runs `extract` in a worker with the umask 077 (the umask is
   of the whole process: the test binary starts itself again, as
   `crates/pod-extract/src/drive/deep.rs` does) and finds 0755 on a
   directory that a file below it made. It fails on the code before the
   fix.

## Prove

```sh
cargo test -p pod-extract --all-features
```

## Done

2026-11-24, this commit.

The change. `step` of `crates/pod-extract/src/safety/walk.rs` sets
`safety::MADE_MODE` (0755) through the descriptor of the descent (opened
with `O_NOFOLLOW` or `RESOLVE_NO_SYMLINKS`) on each directory that its
`mkdirat` made, not on `EEXIST`; `in_root_parent` does the same through
the descriptor that `RESOLVE_IN_ROOT` opened. `MADE_MODE` is also the
mode of the sidecar row of such a directory (T-1253) and of the
directory that `flatten` writes for it (`flatten/entry.rs`, `implied`).
The README of the crate, rule 6, names it.

The tests. `drive::umask::a_directory_made_for_a_file_below_it_has_mode_0755_under_a_umask_of_077`
runs the test binary again (`drive::umask::worker_makes_a_directory_under_a_umask_of_077`,
the start of the child now in `drive::umask::in_worker` for both
workers): under the umask 077 a layer with `m/n/f` alone gives `m` and
`m/n` mode 0755. On the code before it failed: `the umask changed the
mode of m: 0700, not 0755`. The comparisons against `extract`: the umask
of the test process applies to both sides, so each comparison now holds
under each umask. `crates/pod-extract/tests/flatten_random.rs`,
`random_layer_sets_give_the_tree_of_extract_under_a_umask_of_077`, runs
its two random tests again in a child of the test binary, with the umask
077 set before the exec (`pre_exec`). With the `fchmod` of `step` taken
out it failed: `the tree of the stream differs from the tree of the
layers`, `"b/b": Dir { mode: 493 }` (0755, the stream) against `448`
(0700, `extract`), seed `0x5eedf1a9`. `cargo test -p pod-extract
--all-features` under the umask 077 of the shell: 117 unit tests, 20,
10, 3, 7 and 6 integration tests pass; the same under 022. `cargo test
-p pod-rootfs --all-features`: 86 and 3 tests pass. `cargo clippy -p
pod-extract --all-targets --all-features -- -D warnings`, `cargo doc -p
pod-extract --no-deps --all-features` with `-D warnings`, `cargo fmt
--all --check` and `cargo check --manifest-path fuzz/Cargo.toml` pass.

The plant `rootfs-t604-make-in-closed-dir` had a stale patch (the new
lines of `in_root_parent`); the new patch plants the same defect (no
`OwnerBits::add` before the make): its RUN exits 101 with `a fixup
failed in a closed directory`, and passes without it. `sh
scripts/plant-each.sh --apply`: 0 stale.

For the hand-off: `extract` and the writers of `pod-rootfs`
(`safety::open_parent_with` with `Resolve::InRoot`) give a directory that
they make for an entry below it the mode 0755 under each umask (before:
0755 cut by the umask of the process). No public item changed.

# T-1269: `pod-extract`: `flatten` fails with `Unsupported` for a hard link to an inode that no name of the stream holds after a second entry of its path in one layer

**Source:** T-1194 (a finding of its work)
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

In one layer: a file at `t` that goes into the stream, a hard link `p`
to `t` that a newer layer hides (so `p` has no name in the stream), a
second entry at `t` that goes into the stream (it replaces `t` there),
then a hard link `q` to `p` (in the same layer, or in a newer layer). `q`
names the first inode of `t`. No name of the stream holds that inode
after the second entry, and `flatten` does not keep the member of a file
that goes out at its own path, so it cannot read it again: the stream
fails with `Unsupported` (`flatten/links.rs`, `Bind::Lost`). `extract`
takes the layers.

## Premise

- Read: `crates/pod-extract/src/flatten/links.rs` (`Links::replace` sets
  `Bind::Lost`; `Links::merge` refuses it), `flatten/links_end.rs`
  (`Links::rereads`).
- Not measured: an image with this shape. No tar writer that is known
  writes one path twice in a layer.

## Approach

1. Keep the member of each file of the current layer that goes out at its
   own path in `Links::last` (cleared at the end of each layer), or only
   of a path that a group with no name holds; measure the memory on a
   layer of many files.
2. A group that loses its holder takes `Bind::Reread` of that member, and
   the layer is read again after the last layer, as for a hidden file.
3. A test in `crates/pod-extract/tests/flatten_links.rs` against
   `extract` of the same layers that fails on the code before.

## Prove

```sh
cargo test -p pod-extract --all-features --test flatten_links
```

## Done

2026-11-24, this commit.

The change. `Links::own` (`crates/pod-extract/src/flatten/links.rs`)
keeps, for the current layer, the member of each file or symlink that
went out at its own path (`Links::wrote`), and `end_layer` clears it. When
a later entry of the path takes the name from a group with no name that
the path held (`Links::replace`), the group takes `Bind::Reread` of that
member and goes into the list of the second reads; a later link to the
group joins its names (`Links::merge`), and the layer is read again
after the last layer, as for a hidden file. `Bind::Lost` stays as a
guard for a member that is not known. The README of the crate names the
case and the memory.

The memory, measured: one layer of 200 000 empty files, `flatten` into a
sink in release, the peak RSS (`VmHWM` after a reset through
`/proc/self/clear_refs`) 39.5 MB against 37.4 MB on the code before:
about 2.1 MB, 11 bytes for each file. The map is of the current layer
only.

The test. `crates/pod-extract/tests/flatten_links.rs`,
`a_link_to_an_inode_that_a_second_entry_of_its_path_replaced_takes_the_first_data`:
one layer with `t` ("one"), `p` linked to `t`, a second `t` ("two"),
then `q` linked to `p` (in the same layer, or in a newer layer), and a
newer layer with a file `p`. The tree and the names of each inode of the
stream are those of `extract` (`q` holds "one"), each link follows its
target, `rereads` is 1, and `q` is a file entry. Not `support::same`:
`t` is in the stream two times, in the order of the layer (T-1193). On
the code before it failed: `flatten refused the layers: the hard link "q"
names an inode that no name of the stream holds any more (a second entry
of its path in one layer); flatten cannot write it`. `cargo test -p
pod-extract --all-features`: 117 unit tests, 20, 11, 3, 7 and 6
integration tests pass. `cargo clippy -p pod-extract --all-targets
--all-features -- -D warnings`, `cargo doc -p pod-extract --no-deps
--all-features` with `-D warnings`, `cargo fmt --all --check` and `cargo
check --manifest-path fuzz/Cargo.toml` pass; `sh scripts/plant-each.sh
--apply`: 0 stale.

For the hand-off: `flatten` takes such a layer set, where it failed with
`Unsupported` before, and reads the layer of the file a second time
(`Flattened::rereads`). No public item changed.

# T-1270: `pod-extract`: `flatten` drops the extended attributes of a hard-link entry, which `extract` sets on the inode

**Source:** T-1195 (a finding of its work)
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`extract` sets the `SCHILY.xattr.` records of a hard-link entry on the
inode of its target (`xattr::set_at` on the name of the link), so each
name of the inode has them. `flatten` writes a hard-link entry with no
records: the inode in the stream has the records of its file entry only.
GNU tar 1.35 with the arguments of incusd does not set a record of a
hard-link entry (measured on a crafted stream). So an image whose
hard-link entry has an attribute that its file entry does not have gives
a tree from the stream that differs from the tree of `extract`.

## Premise

- Read: `crates/pod-extract/src/apply.rs` (the attributes of a link are
  set after the link is made), `crates/pod-extract/src/flatten/links.rs`
  (`put_links` writes no record).
- Measured: GNU tar 1.35 as root, `--xattrs-include=*`: a
  `SCHILY.xattr.user.l` record on a hard-link entry is not set; exit 0.
- Not measured: how many real images have records on a hard-link entry.

## Approach

1. Keep the records of each link entry with its name in the group of its
   inode, and write the union of the records of the file and of its links
   (a record of a link holds over the same name of the file, as the later
   set of `extract`) with the data of the inode, where the inode goes out
   after the link is read. Where the data went out before the link (a link
   of the same layer after its visible file), name the records in
   `Flattened::xattrs` as not written.
2. A test in `crates/pod-extract/tests/flatten_records.rs` that fails on
   the code before.

## Prove

```sh
cargo test -p pod-extract --all-features --test flatten_records
```

## Done

2026-11-24, this commit.

The measure. GNU tar 1.35 as root with the arguments of incusd
(`--anchored --wildcards --exclude=dev/* --restrict --force-local -C OUT
--numeric-owner --xattrs-include=* -xf -`), on a crafted PAX stream: a
file `a` with `SCHILY.xattr.user.f=file`, then a hard-link entry `b` to
`a` with `SCHILY.xattr.user.l=link` and `SCHILY.xattr.user.f=over`: exit
0, `a` and `b` are one inode with `user.f=file` only. GNU tar sets no
record of a link entry. The call: `flatten` writes the records of the
inode on its data entry, its first name in the stream, because a record
on a link entry does not reach the tree of incusd.

The change. A group of names of an inode (`flatten/links.rs`) keeps the
records of each of its link entries (`xattr::read` of the link entry,
with its layer and member), also of a link whose name a newer layer
hides, and a merge of groups joins them. `crates/pod-extract/src/flatten/links_recs.rs`
(module `recs`): `union` orders the records as `extract` sets them (by
layer, then by member; the last set of a name holds), and `put` of
`flatten/entry.rs` writes them over the records of the same name of the
file, on each data entry that the groups take (`Plan::recs`), and on a
file read again (`Links::rereads` gives the records with the names).
Where the data went out before the link was read (a link after its file
in one layer, or a group bound to a holder that wrote the data before),
each record of the links that the data entry did not write is named in
`Flattened::xattrs` (`Links::unwritten`, the reason "a record of a
hard-link entry after the data of its inode in the stream") and not
written; a record with the value of the data entry (the
`security.capability` that Docker writes on the file and on its link)
is no loss. A record of a link past a bound is named, as `extract` names
it. The records of the data entries are kept for the current layer only
(`Links::recs_out`, the entries with records). The README of the crate
names the rule.

The tests. `crates/pod-extract/tests/flatten_records.rs` (`support::E::PaxLink`,
`support::extracted_at`): `the_records_of_a_link_go_with_the_data_of_its_inode`
(a file with `user.f`, a link of a newer layer with `user.l` and
`user.f`, a link of a newer layer with `user.l`, also with the first link
hidden by a whiteout: the data entry has `user.f=over` and
`user.l=newer`, the tree of the stream, of `extract` and of GNU tar with
the arguments of incusd have them on each name),
`a_file_read_again_takes_the_records_of_its_link` (a hidden file and a
link after it in its layer: the data under the name of the link has the
records of both, `rereads` 1) and
`a_record_of_a_link_after_the_data_of_its_inode_is_named` (one record
named, the capability of the same value not named). On the code before
the three failed: `the records of the data entry`, `left:
[("user.f", "file")]`; `left: [("user.f", "file")]` for the file read
again; `left: (1, 0)`, `right: (1, 1)` for the named record. `cargo test
-p pod-extract --all-features`: 117 unit tests, 20, 11, 3, 10 and 6
integration tests pass. `cargo clippy -p pod-extract --all-targets
--all-features -- -D warnings`, `cargo doc -p pod-extract --no-deps
--all-features` with `-D warnings`, `cargo fmt --all --check` and `cargo
check --manifest-path fuzz/Cargo.toml` pass; `sh scripts/plant-each.sh
--apply`: 0 stale.

For the hand-off: the data entry of an inode in the stream of `flatten`
now has the records of the hard-link entries of the image, so GNU tar
in incusd sets them; `Flattened::xattrs` can name a record of a link
that comes after the data of its inode. No public item changed.

# T-1307: `pod-incus`: a cut `error` envelope has no flag, so a caller reads the words of its text to know that the answer was over `max_body` (PodUtils/podvm#663)

**Source:** PodUtils/podvm#663 (COORD-247 of podvm), the observation on `pod-incus`.
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podvm's text: "An error envelope over `Settings::max_body` now comes as
`ErrorKind::Incus` with its text cut, not as `TooLarge`. On a full pool,
the error of tar comes that way; podvm now classes the words "No space left
on device" (in any case) as a lack of space, so that its line of the room
of the pool stays. A flag on the cut envelope (for example `cut: bool` or
the size) would let a consumer tell "the answer was over the bound" without
the words. A stand-in that declares a chunk over the bound and then closes
the connection gives `Io` ("the connection closed in the middle of the
response body"), not `TooLarge`."

`wire::envelope_body` returns the flag already (`(Vec<u8>, bool)`: the
body was skimmed), and `ErrorKind::Incus { status, code, error }` has no
field for it. The only sign is the end of the text, "... (N bytes more)".

## Premise

- Read: podvm's text above (a39f4c4f is the commit of its take of
  `v0.83.0`); `crates/pod-incus/src/wire.rs` (`envelope_body`),
  `crates/pod-incus/src/error.rs` (`ErrorKind`).
- Not read: the path from `envelope_body` to the error (`envelope.rs`,
  `client.rs`), and the handling of a connection that closes in the middle
  of the body (the second part of the text). Not measured here.

## Approach

Give the caller the fact and the size: a method of `Error`
(for example `Error::cut() -> Option<u64>`, the bytes that the skim
dropped) or a field of `ErrorKind::Incus`; no compatibility is needed
(the owner's rule), so choose the one that reads best in a `match`. The
README and the doc of `ErrorKind::Incus` name it, and the adoption map row
of podvm's `cut::no_space` says that the words are no more the only way.
Then check the second part: a body that declares a chunk (or a
`Content-Length`) over the bound and then closes. Where the size that the
head declares passes the bound, the answer is `TooLarge`, as for a body
that arrives; where the connection closes before the bound, `Io` is right.
Write the case as a test; if the check shows `Io` right in each case, say
so in the Done.

## Prove

```sh
cargo test -p pod-incus --all-features --test too_large
cargo test -p pod-incus --all-features
```

## Done

2026-11-24, this commit. `ErrorKind::Incus` has the field `cut:
Option<u64>`: the size in bytes of an `error` envelope over
`Settings::max_body` that the crate read with each string cut, `None` for
a whole envelope. A field reads best in a `match`
(`ErrorKind::Incus { cut: Some(size), .. }`). `wire::envelope_body` and
`read_envelope` give the size in place of the flag; `Error::cut_at`
(crate-private) sets it on the error of the envelope in each path that
skims: `Client::envelope_within`, the answer after a cut write
(`Sent::Answer` carries it), `get_file_to` and the websocket upgrade of
`attach`. The doc of `ErrorKind::Incus`, the README, and a new row of the
adoption map for podvm's `cut::no_space` say it.

The second part: a body that declares a chunk or a `Content-Length` over
the bound and then closes. A body that is not an `error` envelope was
`TooLarge` already: the refusal comes at the size line. An `error`
envelope was read on past the bound, and the close gave `Io`
(`UnexpectedEof`, "the connection closed in the middle of the response
body"). Now a close in that read gives the refusal by size: the declared
size says more than the close, and the refusal keeps the words of the
start of the envelope (`Error::incus_error`). A silence there stays
`AnswerTimeout`. A body that closes before the bound with no declared
size over it stays `Io`.

Tests (`tests/too_large.rs`): `an_error_envelope_over_the_bound_gives_the_words_of_incus`
checks `cut == Some(body.len())`, and `a_pool_its_room_and_an_image_are_read`
checks `cut: None` for a 404 (on the code before, both do not build: "variant
`Incus` does not have a field named `cut`").
`a_body_that_declares_more_than_the_bound_and_closes_is_refused_by_size`
(new: a chunk and a `Content-Length` of 3 MB, of an `error` envelope and of
a `sync` one, 4 KiB of the start and then the close; each within 10 s)
fails on the code before: `a chunk of 3189164 bytes: Error { call: "POST
/1.0/instances", kind: Io(Custom { kind: UnexpectedEof, error: "the
connection closed in the middle of the response body" }) }`.
`cargo test -p pod-incus --all-features --test too_large`: 6 passed;
`cargo test -p pod-incus --all-features`: 80 passed; clippy with
`-D warnings`, `cargo doc` with `-D warnings` and `cargo fmt --all --check`
clean.

For the hand-off: `ErrorKind::Incus` has a new field, `cut`. A consumer
that builds the variant, or matches it with all its fields and no `..`,
does not build. podvm (read at its head) only calls `Error::incus_error`
and matches other variants: it is not touched. podvm can read
`cut.is_some()` for "the answer was over the bound"; its words of "No
space left on device" stay the sign of a full pool.

# T-1321: `pod-gzip`: measure a C backend of deflate against `miniz_oxide` at four threads

**Source:** T-1196 (PodUtils/podvm#657, ask 2), Approach 5.
**Category:** measurement
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`pod-gzip` compresses with the Rust backend of `flate2` (`miniz_oxide`).
podvm's figure (a tree of 274 MB in about 3 s on four threads, an estimate
from one upload) is the only measure of the speed. T-1196 asks for a
measure of a C backend (`zlib-ng` or `libdeflate`, built by zig, static)
before the crate takes one: a C backend is taken only when it is faster by
2x or more at four threads and the static check passes on each target.

## Premise

- Read: `crates/pod-gzip/src/lib.rs` (`member`), `Cargo.toml` (`flate2`
  with `rust_backend` only; the comment says that a C backend complicates
  a static link).
- Not measured: the speed of `pod-gzip` at 1, 2, 4 and 8 threads, with
  `miniz_oxide` or with a C backend; the size of the output of each.

## Approach

1. An ignored test or an example of `pod-gzip` that writes one fixed tree
   (a tar of a root file system of the tests, or a fixed mix of text and
   noise of 256 MB) at 1, 2, 4 and 8 threads, in release, and prints the
   MB/s and the ratio.
2. The same with `flate2` on `zlib-ng` (feature `zlib-ng`, built with zig
   cc for the musl targets), and with `libdeflater` where a member of 2 MiB
   fits its whole-buffer API.
3. Write the figures in the file RESULTS.md of the crate (`scripts/check-results.py`).
   Take the C backend only on a gain of 2x or more at four threads and a
   green static probe on each target of `docs/design.md`, section 7; then
   write the new golden vector in the same commit.

## Prove

```sh
cargo test -p pod-gzip --all-features
python3 -I scripts/check-results.py
```

# T-1379: `pod-incus`: a typed config PATCH of an instance with an ETag condition, for live limits (PodUtils/podvm#664)

**Source:** PodUtils/podvm#664 (COORD-248 of podvm, PodUtils/podvm@T-2093; author COLLABORATOR), for PodUtils/podrunner#354 (COORD-132 of podrunner).
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podrunner sets the memory, CPU and process limits of a running Incus
container through podvm. `pod_incus::Client` at `v0.84.0` has an instance
GET and the lifecycle calls, but no public PATCH of the config of an
instance. Incus 6.0 takes `PATCH /1.0/instances/NAME` with a `config` map,
merges only the keys that it gets, applies the change at once and takes an
`If-Match` header. podvm needs a write on the condition of the ETag of the
instance that it read, so that a write after a concurrent replacement or
config edit fails closed. Until a tag carries the call, podrunner uses cold
starts for offers with lower limits.

## Premise

- Read: the body of PodUtils/podvm#664.
- Not read: the code of `pod_incus::Client` for the GET of an instance and
  its ETag, and the Incus 6.0 documentation of the PATCH and of `If-Match`.

## Approach

1. `python3 -I scripts/codegraph.py similar incus instance patch etag` first.
2. Add `Client::patch_instance_config(name, config, if_match)` (a typed map
   of keys and values; `if_match: Option<&ETag>`), in the project of the
   client, with the bounded responses and the errors of the crate. The GET
   of an instance gives its ETag, so a caller reads, then writes on that
   ETag.
3. A refusal of Incus keeps its class; a 412 (the ETag differs) is its own
   kind, so podvm can read it again and decide.
4. Tests against the fake Incus of the crate: a PATCH of the config alone
   (only the keys sent change), a refusal of Incus, and an ETag mismatch
   (412). A plant that drops the `If-Match` header makes the mismatch test
   fail.
5. Hand-off: name the tag that carries the call in the answer to
   PodUtils/podvm#664.

## Prove

```sh
cargo test -p pod-incus --all-features
```

## Done

2026-11-25, commits `9ac21d3` (the code) and `7d74e5b` (the plant).
`Client::instance_with_etag(name)` gives `(Instance, Option<ETag>)`: the
instance and its `ETag` header, as incus sent it (with its quotes); `None`
where incus sent none. `Client::patch_instance_config(name, config,
if_match)` sends `PATCH /1.0/instances/NAME` with `{"config": {...}}` (a
`BTreeMap<String, String>`) and, with `if_match: Option<&ETag>`, the header
`If-Match`. The answer is sync (`EmptySyncResponse` of incusd 6.0). A 412
is `ErrorKind::EtagMismatch { error }` (`Error::status` 412, class
`TempFail`, the words of incus in `Error::incus_error`); another refusal
stays `ErrorKind::Incus` with its class. `Client::get` and the new
`Client::get_tagged` share one path; `send_json` takes the headers. Read
at lxc/incus `v6.0.0` and `845f3817`: `cmd/incusd/instance_patch.go` (the
merge of the keys sent, `EtagCheck`, `PreconditionFailed`),
`internal/server/util/http.go` (the ETag: a SHA-256 of the architecture,
the local config, the local devices, `ephemeral` and the profiles; the
quotes of `If-Match` trimmed) and `internal/server/response/response.go`
(the quoted `ETag` header). The README has the two calls, the error kind,
the section "The ETag of an instance" and a row of the adoption map.

The stand-in gives an `ETag` on `GET /1.0/instances/NAME`, checks
`If-Match` on `PATCH` (412, "ETag doesn't match") and sets the keys of
`config`. Tests (`tests/instances.rs`):
`a_patch_of_the_config_changes_only_the_keys_sent`,
`a_refusal_of_a_patch_keeps_the_class_of_incus` (404, 400, 403) and
`a_patch_on_a_stale_etag_is_an_etag_mismatch`; the unit test
`a_config_patch_has_the_config_alone`. `cargo test -p pod-incus
--all-features`: each test passes. The plant
`incus-patch-drops-if-match` (no `If-Match`) is caught by
`sh scripts/plant-each.sh incus-patch-drops-if-match`: the mismatch test
fails (exit 101).

The answer to PodUtils/podvm#664 names the tag that carries the call
(`v0.85.0`). The row of `pod-incus` in `docs/design.md` names the PATCH.

# T-1389: `pod-enter`: a required tmpfs with a byte limit at a guest path of the namespace rung (PodUtils/podvm#667)

**Source:** PodUtils/podvm#667 (COORD-250 of podvm, PodUtils/podvm@T-1968; author COLLABORATOR), for ask 5 of PodUtils/podrunner#296.
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podvm needs a work directory with a memory-backed quota on the namespace
rung, for `--tmpfs PATH:size=N`. At `v0.84.0` the launch of the namespace
rung mounts one tmpfs on `/tmp` of the image, with no limit that the caller
sets. `Plan` carries bind mounts, but no tmpfs at a guest path that the
caller chooses. The ask:

- A typed request of a namespace mount: an absolute guest path and a byte
  limit that is not zero, through the namespace target and the mount steps
  that exist.
- The setup fails when the kernel cannot enforce the request (no silent
  mount with no limit, no skip).
- A detached caller joins the namespace later (`ns_join`) and finds the
  mount with its limit; the join does not mount again.
- Tests: a small write passes, a write over the limit gets `ENOSPC`, and a
  host that refuses the mount gives a named refusal.

## Premise

- Read: the body of PodUtils/podvm#667; `crates/pod-enter/src/plan.rs`
  (`Plan`); `crates/pod-enter/src/entry.rs` (the step "mounting tmpfs on
  /tmp", the step codes of the entry).
- Not read: the bind mounts of the namespace rung (`ns_volume`), the step
  codes that a new mount needs, `ns_join`, and whether the mount of a
  tmpfs with `size=` in a user namespace that a runner of GitHub gives
  passes (podvm's cloud host refused it).

## Approach

1. `python3 -I scripts/codegraph.py similar tmpfs mount size namespace`
   first; read `ns_volume` and the tmpfs of `/tmp`.
2. Add a typed request (for example `TmpfsMount { guest: String, bytes:
   NonZeroU64 }`) to the volumes of `Plan` or beside them. Check the
   guest path (absolute, no `..`, not `/`) before the fork.
3. Mount it in the namespace rung after the root and before the
   confinement, with `size=N` and `nosuid,nodev`, at a step code of its
   own. Read the limit back from `statfs` and fail with a named step when
   it is not the limit asked (the kernel did not enforce it).
4. `ns_join`: the mount is in the mount namespace, so a join finds it; a
   test proves that the join sees the limit and mounts nothing.
5. Tests: a write under the limit, `ENOSPC` over it, a refusal with its
   step name where the host refuses a mount (skip with its reason where a
   runner gives no user namespace; the root lane of CI runs it). A plant
   that drops `size=` makes the `ENOSPC` test fail.
6. Hand-off: name the tag in the answer to PodUtils/podvm#667.

## Prove

```sh
cargo test -p pod-enter --all-features tmpfs
sh scripts/plant-each.sh --apply
```

## Done

2026-11-25. `Plan::tmpfs` takes `TmpfsMount { guest, bytes: NonZeroU64 }`
(`crates/pod-enter/src/ns_tmpfs.rs`). The entry checks each mount before
the fork: a guest path that is not an absolute normal path or is `/`, a
repeated path, a path at or under the guest path of a volume, and more
than 255 mounts are refusals by name (`GUEST:size=N`). In the child,
after the mounts of the rung and before the volumes, the walk of the
volumes makes the mount point with no symbolic link, then the mount takes
`size=N`, `nosuid` and `nodev`, and `fstatfs` reads the size back
(`tmpfs_enforced`). The steps are 49 to 52 in `ns_setup_step`; a refused
step is `Error::Runtime` with the mount, never a payload with no limit and
never a fallback to chroot. The kernel wraps a size near `u64::MAX` to a
tmpfs with no limit (measured here on Linux 6.18: `size=18446744073709551615`
gives `size=0k`); the check after the mount refuses it. The chroot rung,
the ladder, the entry with no chroot and the fallback of the namespace
rung to chroot refuse a plan with a tmpfs. A join mounts nothing. A
working directory in a tmpfs needs no directory of the image: the child
makes it. The README of `pod-enter` has the section and the rows.

Tests: the unit tests `a_tmpfs_is_checked_before_the_fork`,
`the_limit_holds_only_on_a_tmpfs_of_that_size`,
`a_refused_tmpfs_names_the_tmpfs_and_the_step`,
`a_working_directory_in_a_tmpfs_is_made_by_the_child` and
`an_entry_that_cannot_mount_refuses_a_tmpfs_by_name`
(`crates/pod-enter/src/ns_tmpfs/tests.rs`); the tests
`a_tmpfs_of_the_plan_holds_its_byte_limit` and
`a_join_finds_the_tmpfs_of_its_run_with_its_limit` of
`crates/pod-enter/tests/userns.rs` (`tests/userns/tmpfs.rs`), as root and
as uid 65534 through a user namespace: a write of 64 KiB passes, a write
of 2 MB over the limit of 1 MiB gets `ENOSPC`, the wrapped limit and a
guest path through a link are refusals with their step, and a join sees
the one mount with `size=1024k` and mounts nothing. Here (root in a cloud
container, Linux 6.18) the mount of a tmpfs with `size=` passes as root
and in a user namespace of uid 65534; each test ran, with no skip.
`cargo test -p pod-enter --all-features` passed (278 unit tests); `sh
scripts/ci/userns-tests.sh` passed with no skip line. The plants
`enter-tmpfs-no-size` (the ENOSPC write passes: exit 6) and
`enter-tmpfs-limit-unchecked` are caught by `sh scripts/plant-each.sh`; the
patch of `enter-volume-skipped` follows the new loop of `bind_each` and
is caught. A rule of the confinement on a tmpfs that the image does not
hold is T-1430. Commit: see `git log` for T-1389.

# T-1430: `pod-enter`: a rule of the confinement on a tmpfs of the plan that the image does not hold is refused before the fork

**Source:** T-1389 (a finding of its work).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`confine::compile` opens the path of each rule of the spec before the
fork, through the image and the volumes (`ns_upper::View`). It does not
read `Plan::tmpfs`. A tmpfs at a guest path that the image does not hold
(`--tmpfs /work:size=N` on an image with no `/work`) is made by the child.
A rule on `/work` or under it gives `ENOENT` in the compile, and the entry
refuses the run ("does not exist") before the fork, although the path
exists in the view of the payload.

## Premise

- Read: `crates/pod-enter/src/confine.rs` (`compile`, `open_through`),
  `crates/pod-enter/src/ns_tmpfs.rs` (`holds`), and the rule for a volume
  that the image does not hold: the compile gets the root of the image, a
  directory, and the child opens the made directory after the mounts.
- Not measured: a run with a rule on such a path. The child opens the
  paths of the rules after the mounts (`Compiled::open_paths`), so a rule
  on a tmpfs that the image holds already holds the tmpfs.

## Approach

1. In `confine::compile`, take the path of `open_through` also where the
   plan has a tmpfs. A path at or under a tmpfs (`ns_tmpfs::holds`) opens
   the root of the image for the check of the type, as a directory above
   a volume does.
2. Add to `tests/userns/tmpfs.rs` a confined payload with a write rule on
   `/work` of an image with no `/work`: the write passes, and a write
   outside the rules fails.

## Prove

```sh
cargo test -p pod-enter --all-features --test userns tmpfs
```

## Done

2026-12-02. Commit `6aee379` (the code and the test), and the commit of
the plants and this record.

- `confine::compile` takes the view of the volumes also where the plan has
  a tmpfs; a rule path at or under a tmpfs of the plan
  (`ns_tmpfs::holds`) opens the root of the image for the check of the
  type. The child mounts the tmpfs and makes the working directory there
  before `Compiled::open_paths`, so the rule holds the tmpfs.
- `tests/userns/tmpfs.rs` (`confined`, run by
  `scripts/ci/userns-tests.sh`), as root and as uid 65534: an image with no
  `/work`, a tmpfs `/work` and a write rule on it: the write passes, a
  write to `/tmp` fails; a rule on the working directory `/work/sub`, which
  the child makes, holds too.
- Plant `enter-t1430-rule-on-a-tmpfs-refused` (each path in the image):
  caught, "a rule on the tmpfs /work as root".

# T-1391: A pinned static `mkfs.erofs` for a rootless disk image from a streamed OCI tar (PodUtils/podvm#668)

**Source:** PodUtils/podvm#668 (COORD-251 of podvm, for PodUtils/podvm@T-1994 and PodUtils/podvm@T-1968; author COLLABORATOR).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** blocked

## Problem

podvm needs a rootless builder of a disk image from the full tar stream of
an OCI image, for the machine tier. Its experiment 478 fed a tar on stdin
to Debian `mkfs.erofs` 1.8.6 (`--tar=f`): the image kept late directory
metadata, numeric ids, a setuid mode, a hard link, a symbolic link and the
exact bytes of `system.posix_acl_access`, `security.capability` and
`user.marker`. `sqfstar` 4.6.1 drops the access ACL and returns success
(experiment 477). The ask: a shared static `mkfs.erofs` pin with its asset
name, size and SHA-256 in `pod-services`, as `static-pkgs-qemu`, for
x86_64 and aarch64 Linux. The tool takes a bounded full tar stream on
stdin, builds one image with no privileges, keeps those records, and gives
a usable failure when it cannot keep them. An adoption note names the
build flags and the needs of scratch files or of the file system.

## Premise

- Read: the body of PodUtils/podvm#668; the service file
  `crates/pod-services/services/static-pkgs-qemu.toml` and its entry in
  `TODO/podvm.md`.
- Not read: whether erofs-utils publishes static release assets; the
  options of erofs-utils for a static build (liblz4, libzstd, libdeflate,
  xxhash, libuuid, libselinux); the build recipes of PodUtils/static-pkgs.
- The owner (2026-11-20): PodUtils/static-pkgs builds and publishes the
  static programs that no one else publishes in the form that PodUtils
  needs.

## Approach

1. Find a static `mkfs.erofs` of a trusted publisher. When none exists,
   write the recipe in PodUtils/static-pkgs (erofs-utils at the latest
   release, musl, static, with lz4 and zstd and no selinux), by the procedure
   of `qemu-11.1.3`, for x86_64 and aarch64.
2. Add the service file `static-pkgs-erofs-utils` (or the name of the
   release) with the asset names, sizes and SHA-256 values, and a watch,
   as `static-pkgs-qemu`.
3. Test the pin on the fixture of podvm's experiment 478 (the tar records
   above, read back with `fsck.erofs --extract` or `dump.erofs`), and with
   a tar that has a record the format cannot keep: the tool fails.
4. Write the adoption note (flags, scratch needs) in the README of
   `pod-services`; name the tag in the answer to PodUtils/podvm#668.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Blocker

PodUtils/static-pkgs must build and publish a static erofs-utils
(`mkfs.erofs`, `fsck.erofs`, `dump.erofs`) for x86_64 and aarch64 Linux;
podcrates asks it by a COORD issue to static-pkgs (the lead posts it).
The release of static-pkgs with its `SHA256SUMS` unblocks steps 2 to 4.
On 2026-12-02 no static `mkfs.erofs` of a trusted publisher was found:
the releases of PodUtils/static-pkgs hold none (12 releases: tmux, socat,
ripgrep, qemu, node, jq, git, fd, busybox, bubblewrap, age), and its tree
has no recipe of erofs-utils; erofs/erofs-utils on GitHub publishes tags
with no release asset (the newest tag `v1.9.4`), and kernel.org gives
source snapshots alone; the indexes `bincache` and `pkgcache` of pkgforge
hold no erofs-utils. The packages of Debian, Ubuntu and Alpine link
dynamically. The fetch side exists: `pod_release::tool` (T-977) takes a
`tar.gz` of static-pkgs with `Pack::TarGz` and each member by its SHA-256.

# T-1424: `pod-hostprobe`: `Settings::emulator`, the path of the emulator that the machine legs run (PodUtils/podvm#675)

**Source:** PodUtils/podvm#675 (COORD-256 of podvm, PodUtils/podvm@T-2100; author COLLABORATOR).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`qemu_output` of `crates/pod-hostprobe/src/probes/machine.rs` runs the constant name `qemu-system-x86_64`. The two machine legs (`--version` and `-accel help`) search `PATH` only. A host that has the static QEMU of podvm in its store and none on `PATH` reads "no qemu-system-x86_64 on PATH". The ask: a caller gives the path of the emulator to the legs, the `PATH` lookup stays the default, and the text of a leg names the path that it ran.

## Premise

- Read: PodUtils/podvm#675 (the author is a COLLABORATOR); `crates/pod-hostprobe/src/probes/machine.rs`, `src/lib.rs` (`Settings`), `src/child.rs` (`Spawner::new`).
- A leg runs in a child that the parent re-executes, and the child takes no argument but the row name. The setting reaches it as a variable that the parent sets from `Settings` alone, like `POD_HOSTPROBE_NETWORK`.
- `Settings` has public fields. podvm (`podvm-probe`) and `pod-lab` build it with all fields, so a new field needs `emulator: None` there.

## Approach

1. `Settings::emulator: Option<PathBuf>` (default `None`) and `Settings::with_emulator(path)`.
2. `Spawner::new` sets `POD_HOSTPROBE_EMULATOR` in each child from the setting, and drops the variable of the caller.
3. The legs run the path where it is set; a name with no `/` is read from the working directory. A path that cannot cross as text is a skip. The default words stay.
4. The text of a leg names the path: the version line and the accelerator list end with `(PATH)`, and a missing file reads "no emulator at PATH".
5. `pod-lab` sets `emulator: None`. The README names the setting.
6. Tests with a fake emulator script and an empty `PATH`, a test of the default words, and a plant.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
cargo clippy -p pod-hostprobe --all-targets --all-features -- -D warnings
```

## Done

2026-11-26. Commit: see `git log` for T-1424.

- `Settings::emulator: Option<PathBuf>` and `Settings::with_emulator(path)`. The new field breaks a literal of `Settings` with all fields: `pod-lab`, `podvm-probe` and podrunner (`probe_settings` of `PodUtils/podrunner:crates/podrunner/src/doctor.rs`) add `emulator: None` (or `..Settings::default()`).
- `probes::EMULATOR_VARIABLE` (`POD_HOSTPROBE_EMULATOR`): the spawner sets it in each child from the setting, and drops the one of the caller.
- Texts: with a path set, the version line and the accelerator list end with ` (PATH)`; a missing file reads "no emulator at PATH, so ...". With no path the words are as before.
- Test: `crates/pod-hostprobe/tests/emulator.rs` (a `sh` script as the emulator, `PATH` empty).
- The plant `scripts/plants/podvm675-t1424-emulator-ignored.plant` makes the spawner drop the setting: the test fails.

# T-1425: `pod-oci`: `Config` reads `rootfs`, and `spec::check_layers` checks the count of layers (PodUtils/podvm#677)

**Source:** PodUtils/podvm#677 (COORD-258 of podvm, PodUtils/podvm@T-2100; author COLLABORATOR)
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`spec::Config` has `architecture`, `os`, `created` and `config`, but not `rootfs`. podvm cannot see `rootfs.diff_ids`. An OCI archive whose manifest names 2 layers and whose config has 1 `diff_id` loads and runs; Docker refuses it. The ask: (1) `Config` gives `rootfs: Option<RootFs>` with `type` and `diff_ids`, each a digest; (2) a check that a consumer calls after the parse of a manifest and its config, for example `spec::check_layers(&manifest, &config) -> Result<()>`: the count of `diff_ids` equals the count of `manifest.layers`, and `rootfs.type` is `layers`; the error names both counts; a config with no `rootfs` (an old image) passes.

## Premise

- Read: PodUtils/podvm#677, `crates/pod-oci/src/spec.rs`, `crates/pod-oci/src/digest.rs`, `crates/pod-oci/src/error.rs`, the `rootfs` section of the OCI image spec `config.md`.
- `Descriptor` keeps a digest as a `String` and gives `parsed_digest()`; `Digest` has no `serde` impl. `RootFs` follows this form.
- `spec.rs` has 498 lines; the new code goes into a new file.
- Not measured: the build of podvm with the new field.

## Approach

`RootFs { kind, diff_ids }` (serde name `type`), `RootFs::parsed_diff_ids`, `check_layers` and a bound on the count of layers (`MAX_LAYERS`, `Class::Policy`) in `crates/pod-oci/src/rootfs.rs`, re-exported from `spec`. A mismatch or a wrong type is `Class::Protocol` and names both counts. Tests for each case, a plant for the count, the README of the crate.

## Prove

```sh
cargo test -p pod-oci --all-features rootfs
```

## Done

2026-11-26, Commit: see `git log` for T-1425. `Config` has `rootfs: Option<RootFs>` (`kind` with serde name `type`, `diff_ids` as strings; `RootFs::parsed_diff_ids` gives `Digest` values). `spec::check_layers(&manifest, &config)` fails with `Class::Protocol` when the type is not `layers` or when the count of `diff_ids` is not the count of layers, and names both counts; a config with no `rootfs` passes; a count past `MAX_LAYERS` (4096) is `Class::Policy`. The code is in `crates/pod-oci/src/rootfs.rs` (`spec.rs` is at 500 lines) and `spec` re-exports it. Tests in `rootfs.rs`: matching counts, 2 layers and 1 `diff_id`, no `rootfs`, a wrong type, the bound, the parse of a config with `diff_ids`. Plant `oci-check-layers-ignores-count`, caught. podvm needs no code change to build: it reads its own `oci::Config` through `serde`, with no struct literal.

# T-1426: `pod-oci`: `Reference::parse` bounds the name and the tag, and refuses a path component outside docker's grammar (PodUtils/podvm#678)

**Source:** PodUtils/podvm#678 (COORD-259 of podvm), ask 1; PodUtils/podvm@T-2100; author COLLABORATOR
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Reference::parse` accepts a repository of 5000 characters, a tag of any length, a tag that starts with `.` or `-`, and a path component such as `-a` or `a..b`. podvm records the name and sends it to the registry. docker bounds the name to 255 characters (`NameTotalLengthMax`), a tag to `[\w][\w.-]{0,127}`, and a path component to `[a-z0-9]+(?:(?:[._]|__|[-]+)[a-z0-9]+)*`.

## Premise

- Read: PodUtils/podvm#678, `crates/pod-oci/src/reference.rs`, `regexp.go` of `distribution/reference`.
- No other crate of the workspace uses `pod-oci`. The fixtures of `crates/pod-oci/tests` use names inside the grammar (the tests pass).
- A domain keeps its own rules (`crate::host`): upper case and a port stay allowed there.
- `reference.rs` has 314 lines; the rules go into `reference/rules.rs`.
- Not measured: the build of podvm with the new error texts.

## Approach

`NAME_MAX` (255, the domain and the path as written, with no implied `library/`) and `TAG_MAX` (128) in `reference/rules.rs`, `check_name_length`, `check_tag` and `check_component` (the grammar of docker). Each refusal is `Class::Usage` and names the bound and the length, or the component. A table test for each case and for the cases that parse; a plant for the bound.

## Prove

```sh
cargo test -p pod-oci --all-features reference
```

## Done

2026-11-26, Commit: see `git log` for T-1426. `Reference::parse` refuses a name of more than `NAME_MAX` (255) characters ("the name has N characters, and the most is 255"), a tag of more than `TAG_MAX` (128) characters, a tag that does not start with a letter, a digit or `_`, and a path component outside `[a-z0-9]+(?:(?:[._]|__|[-]+)[a-z0-9]+)*` (the error names the component). The input in an error is cut to 64 characters. Tests in `reference/rules/tests.rs` (`a_name_of_255_characters_parses_and_one_more_is_refused`, `a_repository_of_5000_characters_is_refused_with_its_length`, `a_tag_of_128_characters_parses_and_one_more_is_refused`, `a_tag_starting_with_a_dot_or_a_dash_is_refused`, `a_component_outside_docker_grammar_is_refused_by_name`, `the_references_that_must_parse_still_parse`): the name of 255 and 256, a repository of 5000, the tag of 128 and 129, the tags `.x` and `-x`, the components `-a`, `a..b` and more, and the references that parse (`alpine`, `docker.io/library/alpine:3.20`, `localhost:5000/a/b`, a digest reference, a domain with upper case and a port). Plant `oci-reference-name-unbounded`, caught. podvm needs no code change to build.

# T-1427: `pod-enter`: the refusal of a missing working directory says "docker creates it" only for `run` (PodUtils/podvm#678)

**Source:** PodUtils/podvm#678 (COORD-259 of podvm), ask 2; PodUtils/podvm@T-2100; author COLLABORATOR
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The refusal of a missing working directory ends with "docker creates it, and the entry refuses it instead". That is true for `docker run -w`, and false for `docker exec -w`: docker fails on a missing directory (runc exits 126). `podvm exec -w /nonexistent` says the false clause.

## Premise

- Read: PodUtils/podvm#678, `crates/pod-enter/src/entry.rs` (`refuse_workdir`), `plan.rs`, and a shallow clone of podvm.
- `Plan` has no `Default`, and podvm builds it in several literals; a new field breaks them again. `Names` is a `const` literal of the caller and holds names, not rules.
- podvm calls the public `check_workdir` before the fork, for `run` (`run/prepare.rs`) and for `exec` (`exec/command.rs`, `exec/enter.rs`). The checks in the plan (`ns_volume::check_workdir`, `userland_workdir`) know no caller.
- `entry.rs` has 478 lines; the code moves to `workdir.rs`.

## Approach

No new field of `Plan`. `WorkdirMade { ByDocker, NotMade }` and `check_workdir_as(root, workdir, image, made)`; `check_workdir` stays and means `ByDocker`. The clause is said for a missing directory with `ByDocker` only. The checks in the plan say no clause. Tests for both forms and for the plan; a plant for the clause.

## Prove

```sh
cargo test -p pod-enter --all-features workdir
```

## Done

2026-11-26, Commit: see `git log` for T-1427. New in `pod_enter`: `WorkdirMade` and `check_workdir_as`. `check_workdir(root, workdir, image)` is `check_workdir_as(.., WorkdirMade::ByDocker)`, so the text of `run` does not change. `NotMade` gives "the working directory "/gone" for image "img" is not a directory in the image", with no clause. An escape never had the clause. A file reads as a missing directory and keeps the clause for `ByDocker` (T-1428). The checks in the plan say no clause. Tests: `the_docker_creates_clause_is_said_for_run_only` and the check of the plan in `ns_volume`. Plant `enter-workdir-clause-always`, caught. `Plan` has no new field.

# T-1428: `pod-enter`: a file where the working directory should be says "docker creates it", which is false for `run` too

**Source:** found in the work of T-1427
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`workdir_kind` gives `ResolveKind::Absent` for a missing path and for a path that is a file. `docker run -w /file` does not make a directory over a file: it fails. The refusal of `check_workdir` says "docker creates it, and the entry refuses it instead" for both. The words are false for a file.

## Premise

- Read: `crates/pod-enter/src/workdir.rs`, `crates/pod-enter/src/abi/search.rs` (`ResolveKind`).
- A new variant of the public enum `ResolveKind` can break a `match` of a consumer.
- Not measured: the use of `ResolveKind` in podvm.

## Approach

Give the file case its own value (a variant `NotDir`, or a field of `Absent`), say "is not a directory" for it with no clause, and test a file in each form of `WorkdirMade`. Name the change for podvm in the release notes if a `match` of a consumer needs an arm.

## Prove

```sh
cargo test -p pod-enter --all-features workdir
```

## Done

2026-12-02. Commit `359f995` (the code and the tests), and the commit of
the plants and this record.

- `workdir::Miss` (private): `Walk(ResolveKind)` or `NotDir`;
  `workdir::miss` gives `NotDir` where the walk to a directory gave
  `Absent` and the path resolves to a file (`abi::resolve_in`).
  `workdir_kind` and `userland_workdir` give it to `refuse_workdir`. A
  file says "is not a directory in the image" (or "in the volume") with no
  docker clause in each form of `WorkdirMade`. The public `ResolveKind`
  does not change (call C1042), so no `match` of podvm needs an arm.
- Tests: `a_file_as_the_workdir_has_no_docker_clause_in_each_form` (both
  forms, and the check of the plan with `/f/`), and a file of a volume in
  `ns_volume::tests`.
- Plant `enter-t1428-file-workdir-docker-clause`: caught. The plants
  `enter-workdir-clause-always` and `enter-confine-volume-in-the-image`
  follow the changed code (both caught or applying).

# T-1500: `pod-guest`: `ext4::write_empty`, an empty ext4 file system in a sparse file with no tool of the host (PodUtils/podvm#680)

**Source:** PodUtils/podvm#680 (COORD-260 of podvm, PodUtils/podvm@T-1968; author COLLABORATOR).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The ask 5 of PodUtils/podrunner#296 is a sized writable disk of the machine tier of podvm: `run --podvm-tier=machine --storage-opt size=N` gives the guest a disposable ext4 disk of N bytes (64 MiB to 16 TiB) for its writable root layer and its working directory. podvm is static and must not need `mke2fs` on the host, and podcrates `v0.85.0` has no ext4 writer. So podvm writes the empty file system itself: `PodUtils/podvm:crates/podvm/src/machine/guest/disk/ext.rs` on `main` (commit `9c1edb5` merges it). It is a plain ext4 layout with no journal, 4 KiB blocks and 32-bit block numbers. Only the metadata blocks are written, so the file stays sparse. A test runs `e2fsck -f -n` on a 64 MiB disk and on a disk of 9 groups where the host has `e2fsck`, and it fails on a planted wrong count of free blocks.

The ask, under the owner's ruling "Shared code first": take the writer into `pod-guest` beside `fat16` (for example `pod_guest::ext4::write_empty(file, bytes, uuid, label) -> Result<()>`), with its tests. podvm then takes it and removes its copy. Until a tag carries it, podvm's copy is frozen to fixes only, and each fix comes as a COORD issue.

## Premise

- Read: PodUtils/podvm#680; `PodUtils/podvm:crates/podvm/src/machine/guest/disk/ext.rs` (319 lines: `Layout::of`, `has_super`, `write`, the superblock, the group descriptors, the bitmaps, the root directory and `lost+found`), `PodUtils/podvm:crates/podvm/src/machine/guest/disk/tests.rs` (the tests of the layout, the sparse file and `e2fsck`) and `PodUtils/podvm:crates/podvm/src/machine/guest/disk.rs` (`make`: a new file, `set_len`, a random UUID and hash seed from `/dev/urandom`) at `9c1edb5`, in a clone of podvm.
- Read: `PodUtils/podvm:crates/podvm/src/run/parse/limits.rs` at `9c1edb5`: the parser of `--storage-opt size=` refuses less than 64 MiB; `Layout::of` refuses less than 4 MiB and more blocks than 32 bits count; a size that is not a whole number of 4 KiB blocks is cut to whole blocks.
- `codegraph.py similar ext4 superblock group descriptor` finds no ext4 writer in podcrates; the squashfs reader of `pod-guest` is the nearest.
- This host has `e2fsck` (`/usr/sbin/e2fsck`). Not measured: a mount of a written disk by a Linux kernel (no guest in this session); podvm measured it in its experiment 481.

## Approach

1. Import `ext.rs` and the tests at `9c1edb5` (`docs/design.md`, section 8), with a block in `crates/pod-guest/SOURCES`.
2. Adapt: `pod_guest::ext4` with `Layout::of(bytes)`, `Names` (UUID, hash seed, label; `Names::random(label)` from `pod_core::entropy`) and `write_empty(file, bytes, &names)`; the failures of `pod-guest` (`pod_core::Failure`); the bounds 64 MiB to 16 TiB less one block, and a size that is not a whole number of 4096-byte blocks, refused by name (`Class::Usage`); a label of more than 16 bytes refused by name; a file that is not empty refused (the inode tables must be zero bytes). Each file at most 500 lines.
3. Tests: the tests of the layout, of the sparse file and of `e2fsck` keep their names; the `e2fsck` test skips with its reason where the host has none. A new test reads the written disk and compares the free counts of the superblock and the descriptors with the bitmaps, so that a wrong count fails also with no `e2fsck`. A plant of a wrong count of free blocks.
4. Document: the README of `pod-guest` (API, adoption map), the row of `pod-guest` in `docs/design.md`.
5. The hand-off: podvm adds `pod-guest` to `PodUtils/podvm:crates/podvm/Cargo.toml`, calls `pod_guest::ext4` in `make` and `refusal`, and removes its `ext.rs`.

## Prove

```sh
cargo test -p pod-guest --all-features --lib -- ext4::
cargo clippy -p pod-guest --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh guest-ext4-free-blocks-count-wrong
python3 -I scripts/check-sources.py pod-guest
```

## Done

2026-11-26. Commit: see `git log` for T-1500. The import of
`PodUtils/podvm:crates/podvm/src/machine/guest/disk/ext.rs` and the tests
of `PodUtils/podvm:crates/podvm/src/machine/guest/disk/tests.rs` at
`9c1edb5` (a block in `crates/pod-guest/SOURCES`; podvm is edition 2024, so
no edition step), then the adaptation into `pod_guest::ext4`:
`write_empty(&file, bytes, &names)`, `Names { uuid, hash_seed, label }`
with `Names::random` and `Names::from_entropy` (`pod_core::entropy`),
`Layout::of(bytes) -> Result<Layout>`, `has_super`, `BLOCK`, `MIN_BYTES`,
`MAX_BYTES`, `LABEL_LEN`. The metadata blocks are in
`crates/pod-guest/src/ext4/blocks.rs`. The refusals are `Class::Usage`
failures that name the value: a size under 64 MiB, over 16 TiB less one
block, or not a whole number of 4096-byte blocks (podvm cut such a size);
a label of more than 16 bytes or with a NUL byte; a file that is not
empty. podvm's `disk.rs`, `guest.rs` and the tests of the size flag, the
kernel pin and the init stay in podvm.

Found and fixed in place: a copy of the superblock past group 65535 (a
disk of more than 8 TiB) wrote the low 16 bits of its group number in
`s_block_group_nr`; it now writes 65535, as mke2fs does.
`a_superblock_copy_past_group_65535_records_65535` failed on the code
before the fix (group 78125: 12589, not 65535).

Measured: e2fsck 1.47.0 exits 0 on an ext4 disk whose superblock alone
has a wrong count of free blocks (it corrects the sum with no fault), and
exits 4 on a wrong count in a group descriptor. So the plant puts the
wrong count in each descriptor, and the new test
`the_free_counts_agree_with_the_bitmaps` also compares the counts of the
superblock with the bitmaps, on a host with no e2fsck too. The note for
podvm's hand-off: a plant of podvm's test on the superblock count alone
is not caught by e2fsck 1.47.0.

Tests: `cargo test -p pod-guest --all-features`: the library 206 passed
and 1 ignored, the other targets 1 passed and 2 ignored, 0 failed; the 9 tests
of `ext4` pass, with `e2fsck_finds_no_fault_in_the_disk` run on this host
(`/usr/sbin/e2fsck`, e2fsprogs 1.47.0) on a disk of 64 MiB and one of 9
groups. The plant `guest-ext4-free-blocks-count-wrong`: caught (exit
101), and both `e2fsck_finds_no_fault_in_the_disk` and
`the_free_counts_agree_with_the_bitmaps` fail on it.

Checks: `cargo clippy -p pod-guest --all-targets --all-features -- -D
warnings`; `cargo fmt --all --check`; `sh scripts/plant-each.sh --apply`
(0 stale); `python3 -I scripts/check-sources.py --clone
PodUtils/podvm=DIR pod-guest` (the new block: 2 files, 0 changes);
`check-size.py`, `check-history.py`, `check-design-paths.py`,
`codegraph.py dups` (no new finding) and `codegraph.py new` (0 clones or
twins); `cargo todo check`.

No adoption trial: the trial needs a build of podvm's workspace, which the
disk of a session does not hold (`docs/design.md`, section 8, step 7), and
the change of podvm is three lines; the adoption map of
`crates/pod-guest/README.md` is the hand-off, as for T-1196. Not measured:
a mount of a written disk by a Linux kernel (no guest here; podvm's
experiment 481 mounted its copy). The step of podvm: at the tag that
carries `ext4`, add `pod-guest` to `PodUtils/podvm:crates/podvm/Cargo.toml`,
call `pod_guest::ext4::Layout::of` in `refusal` and
`pod_guest::ext4::write_empty(&file, bytes, &Names::random("podvm-disk")?)`
in `make` (with no `set_len` before it), and remove its `ext.rs`; a size
that is not a whole number of blocks is then refused.

# T-1522: `pod-guest`: podvm's writer of a read-only ext4 disk of the tree of an image stays in podvm (podvm `a00e3a4`)

**Source:** T-1518 (podvm `a00e3a4`, PodUtils/podvm@T-1994).
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

podvm `a00e3a4` (PodUtils/podvm@T-1994) writes the root disk of a machine
guest from the tree of its image with no tool of the host: an ext4 file
system sized to its content, with owners, modes, hard links, links,
FIFOs, devices, `security.capability`, `user.*` attributes and POSIX ACLs
(`PodUtils/podvm:crates/podvm/src/machine/guest/disk/image.rs`,
`inode.rs`, `tree.rs`, `root.rs`, about 1,300 lines with 423 lines of
tests). It is new code of a consumer with no part that is only podvm's in
`image.rs`, `inode.rs` and `tree.rs`. T-1518 ports the parts of `ext.rs`
that it reads, so podvm can remove `ext.rs`; the writer itself stays in
podvm. A second consumer that needs a disk of a tree (podrunner's microvm
guests boot from an initramfs) would copy it.

## Premise

- Read: the stat and the head of `image.rs` of podvm at `797efc1`; the
  uses of `ext::` in `image.rs`, `inode.rs` and `root.rs` (T-1518).
- Not read: the whole of the writer, its tests, and whether podrunner or
  podswarm asks for a disk of a tree. podswarm's asks wait (the owner's
  ruling "podswarm").

## Approach

1. Ask podvm and podrunner by a COORD issue whether a second consumer
   needs a disk of a tree, and whether podvm wants the writer in
   `pod-guest`.
2. When one does, import `image.rs`, `inode.rs`, `tree.rs` and their
   tests into `pod_guest::ext4` by `docs/design.md`, section 8, with a
   block in `crates/pod-guest/SOURCES`; `root.rs` (the cache of the disk
   and the store of podvm) stays in podvm.
3. Else record the answer and the call in `docs/decisions.md`.

## Prove

```sh
cargo test -p pod-guest --all-features --lib -- ext4::
python3 -I scripts/check-sources.py --clone PodUtils/podvm=PODVM pod-guest
```

## Done

2026-12-03. Commit `0aca0a1` (the note of `crates/pod-guest/SOURCES`).

- The writer is in `pod-guest` already: T-1676 took `image.rs`,
  `inode.rs`, `tree.rs` and the tests of the disk of `image_tests.rs` from
  podvm `f609146` (a later commit than `a00e3a4`) as `ext4::image`,
  `ext4::inode`, `ext4::tree` and `ext4::tests_image`, on the ask of
  PodUtils/podvm#705 (podvm, with podrunner's hosted snapshot as the
  second consumer). That ask is the answer of step 1; step 3 has no place.
  `root.rs` (the cache of the disk and the store of podvm) stays in podvm,
  as the Approach says.
- The fixture of `the_disk_keeps_each_kind_of_file_and_each_attribute`
  holds each part of the Problem: owners and modes, a hard link, links, a
  FIFO, `security.capability`, `user.*` attributes (one of 2000 bytes) and
  a POSIX ACL, read back with `debugfs` and `e2fsck -fn`.
- The block of T-1518 in `SOURCES` said that the writer stays in podvm: it
  names T-1676 now.
- Tests: `cargo test -p pod-guest --all-features --lib -- ext4::`: 19
  passed (with `debugfs` and `e2fsck` of the host).
  `python3 -I scripts/check-sources.py --clone PodUtils/podvm=PODVM
  pod-guest` against podvm `main` (`ed1cc9b`): each block 0 changes (the
  four files of `f609146` too).


# T-1580: `pod-oci`: no `GET /v2/` ping, so `podvm login` checks no password (PodUtils/podvm#692, ask 1)

**Source:** PodUtils/podvm#692 (COORD-266 of podvm, for PodUtils/podvm@T-2070, PodUtils/podvm@T-2079 and PodUtils/podvm@T-2087; author COLLABORATOR), ask 1
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

"`podvm login` stores the credentials and prints "Login Succeeded" with
no contact to the registry; docker checks them against `/v2/`.
`pod_oci::registry::Client` at `v0.86.0` has no ping: `get()` is
`pub(super)`, and only `manifest`, `tags` and `blob` are public; a check
through `tags()` of a made-up repository gives false refusals (Docker
Hub answers 401 for a repository that is not there)." The ask:
`Client::ping(&mut self, endpoint: &str) -> Result<Ping>`: `GET /v2/`
through the existing flow; a Basic or Bearer challenge answered with the
`Logins` that was set, with an empty scope; `Ping::Authenticated` or
`Ping::Anonymous`; `Err` of class `Refused` with the reason of the
registry on a 401.

## Premise

- Read: PodUtils/podvm#692; `crates/pod-oci/src/registry.rs`,
  `registry/http.rs` (`get`, `answer_basic`, `token`) and
  `registry/wire.rs` (`class_of` gives `Refused` for 401 and 403;
  `registry_message` reads `errors[]`).
- The token realm of Docker Hub answers a refused login with
  `{"details":"incorrect username or password"}`, not `errors[]`. Not
  measured here: the test uses the token server of the crate.
- The test registry: CNCF distribution 3.1.2
  (`scripts/ci/registry-tests.sh`), with htpasswd, token auth and, new,
  no auth.

## Approach

A new file `registry/ping.rs`: `Ping` and `Client::ping`. The ping
removes the token of the empty scope, so each ping asks again, then calls
`get("/v2/", endpoint, "", None)`. A private flag `sent_login` of the
client is set where `answer_basic` or `token` sends a stored login; the
ping gives `Authenticated` when it is set, else `Anonymous`. `token`
sends no `scope` parameter for an empty scope. `registry_message` reads a
`details` body too.

## Prove

```sh
POD_OCI_TEST_REGISTRY=required POD_OCI_TEST_REGISTRY_BIN=/path/to/registry cargo test -p pod-oci --test distribution
sh scripts/ci/registry-tests.sh
cargo test -p pod-oci --all-features
```

## Done

2026-11-27, commit `2d070845`. `pod_oci::registry::{Client::ping,
Ping}` as asked. New tests in `crates/pod-oci/tests/distribution.rs`:
`a_ping_checks_the_login_of_a_basic_challenge` (right login
`Authenticated`; a wrong password `Refused` with `HTTP 401:
UNAUTHORIZED: ...`; no login `Refused`),
`a_ping_checks_the_login_of_a_bearer_challenge` (the token ask has no
`scope` and carries the login; a second ping asks again; no login
`Refused` with the reason of the realm) and
`a_ping_of_an_open_registry_is_anonymous`; `scripts/ci/registry-tests.sh`
requires their three lines. The test registry takes `Auth::Open`.
`registry_message` reads `{"details":...}` (test
`a_registry_error_body_is_read_for_its_message`). With distribution
3.1.2: 8 passed in `--test distribution`; `cargo test -p pod-oci
--all-features`: 124 passed; clippy clean. Plants
`oci-t1580-ping-asks-a-scope` and
`oci-t1580-ping-basic-not-authenticated` are caught. podvm can drop
the local check of its `login` (it has no second path for this ask). No
public item changed its form.

# T-1581: `pod-supervise`: the exit code of a failed spawn of the entry is text, so podvm puts a marker in it (PodUtils/podvm#692, ask 3)

**Source:** PodUtils/podvm#692 (COORD-266 of podvm; author COLLABORATOR), ask 3
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

"`run -d IMAGE /nonexistent` must exit 127 (126 for a command that
cannot be invoked), as a foreground run and docker do.
`launcher::start` gives the failure as text with class `Unavailable`, so
podvm put a marked exit code in the text of the failed spawn and takes it
out again (`spawn_failure`, `take_code`, `start_coded` in
`PodUtils/podvm:crates/podvm-supervise/src/launcher.rs`)." The ask: `launcher::start`
carries the exit code of the entry (or a class that maps to 126 and 127)
through the ready pipe beside the text.

## Premise

- Read: `crates/pod-supervise/src/launcher.rs` (`start` reads `ok
  LAUNCHER PAYLOAD` or `err TEXT` from the ready pipe),
  `launcher/supervise.rs` (the entry's `Err(String)` becomes `err
  TEXT`), and podvm `main`: `CODE_MARK` (`\u{1}exit=`), `spawn_failure`
  (`podvm_enter::Error::exit_code`), `take_code` and `start_coded` in
  `PodUtils/podvm:crates/podvm-supervise/src/launcher.rs` and `src/lib.rs`.
- No crate of the workspace calls `pod_supervise::start`.

## Approach

A typed error `launcher::EntryFailure { text, code: Option<i32> }`
(`launcher/entry.rs`), with `From<String>` and `From<&str>`. The entry
returns `Result<Payload, E>` with `E: Into<EntryFailure>`, so an entry
that returns `String` builds with no change. The launcher writes `exit
CODE TEXT` for a failure with a code and `err TEXT` for one without.
`start` gives a `Failure` of class `Unavailable` whose text is the text
and whose cause is the `EntryFailure`; `EntryFailure::of(&failure)`
gives it back.

## Prove

```sh
cargo test -p pod-supervise --all-features
```

## Done

2026-11-27, commit `2d070845`. `pod_supervise::launcher::EntryFailure`
(`coded`, `of`, `From<String>`, `From<&str>`); `launcher::start`,
`pod_supervise::start` and the launcher take `E: Into<EntryFailure>`.
Tests: `launcher::entry::tests::an_entry_failure_crosses_the_ready_pipe_with_its_code`
(the line and its parse for 127, 126 and no code; a text that starts with
`exit 127` stays text), and the step
`an_entry_that_fails_gives_its_text` of `tests/lifecycle.rs`: a real
spawn of `/nonexistent/program` gives 127 and of `/` gives 126 through
`pod_supervise::start`, with no code in the text. `cargo test -p
pod-supervise --all-features`: 47 passed and the steps of `foreground`,
`lifecycle` and `tree`; clippy clean. Plant
`supervise-t1581-code-not-on-the-pipe` is caught. podvm drops
`CODE_MARK`, `spawn_failure`, `take_code` and `start_coded` in
`PodUtils/podvm:crates/podvm-supervise/src/launcher.rs` and `src/lib.rs`: its `enter`
returns `Result<Payload, EntryFailure>` with
`EntryFailure::coded(e.exit_code(), e.to_string())`, and its caller reads
`EntryFailure::of(&failure)`. An entry that returns `String` builds with
no change. A call that names the type parameters does not build: `start` has a third (`E`), so `pod_supervise::start::<table::Detail, _>` of
`PodUtils/podvm:crates/podvm-supervise/tests/restart_clears_end.rs` (twice) becomes
`start::<table::Detail, _, _>`.

# T-1582: `pod-rootfs`: the completion writes `/etc/hosts` each time, so an `exec` loses the edits of the payload (PodUtils/podvm#692, ask 4)

**Source:** PodUtils/podvm#692 (COORD-266 of podvm; author COLLABORATOR), ask 4
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

"The edits of a payload to `/etc/hosts` were lost at the next `exec`:
`pod_rootfs::complete` writes `/etc/hosts` at each completion, and
`exec` completes the run's root again. podvm now reads the file before
the completion and puts its bytes back after
(`PodUtils/podvm:crates/podvm-complete/src/keep.rs`), so the generated lines show for a
short time." The ask: a setting of `pod_rootfs::Settings` (for example
`keep_existing_hosts`) so that `net::hosts` leaves an existing regular
file alone.

## Premise

- Read: `crates/pod-rootfs/src/net.rs` (`run_hosts` writes through
  `Root::write`, which replaces a link and never follows it), and podvm's
  `keep.rs` on `main`: it keeps a regular file only (`Kind::Regular`), and
  a link is not kept (its test).
- Not measured: a directory at `etc/hosts` (the write fails, as without
  the setting).

## Approach

`Settings::keep_existing_hosts: bool`, default `false`. `run_hosts`
checks the names first, then, with the setting and a regular file at
`etc/hosts`, gives the row `Unchanged` and writes nothing. Each other
kind is written as without the setting (call C997).

## Prove

```sh
cargo test -p pod-rootfs --all-features --lib net::tests::keep_existing_hosts
cargo test -p pod-rootfs --all-features
```

## Done

2026-11-27, commit `cba7b71e`. `pod_rootfs::Settings::keep_existing_hosts`.
Test `net::tests::keep_existing_hosts_leaves_a_regular_file_alone`: a
regular file (also empty, mode 0600) keeps its bytes and its mode, row
`Unchanged`, not degraded; without the setting it is rewritten; no file
is created; a symlink to a file outside the root and one to a file of the
root are replaced, and neither target changes; a bad added host is
refused with the setting. `cargo test -p pod-rootfs --all-features`: 91
passed; clippy clean. Plant `rootfs-t1582-keep-ignored` is caught. podvm
drops `PodUtils/podvm:crates/podvm-complete/src/keep.rs` and sets the field for the
completion of an `exec`. A consumer that writes `Settings { .. }` with no
`..Default::default()` must add the field.

# T-1583: `pod-extract`: no reader of the extended attributes of a path, so podvm keeps its own with a bound of 4096 bytes (PodUtils/podvm#683)

**Source:** PodUtils/podvm#683 (COORD-261 of podvm, for PodUtils/podvm@T-1999; author COLLABORATOR)
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm reads the extended attributes of a file on disk in two places (the
import of the incus tier, `PodUtils/podvm:crates/podvm/src/incus/image.rs`, and the root
disk of the machine tier, `PodUtils/podvm:crates/podvm/src/machine/guest/disk/tree.rs`)
through `incus::xattrs::on_disk`. "Until today it read the list of names
into a buffer of 4096 bytes. Where a file had more, it returned an empty
list with no word ... On tmpfs a file with 60 names of 100 bytes gave 0
of 60." podvm fixed its copy (`on_disk_readable`). The ask: a reader in a
podcrates crate (for example `pod_extract::xattr::of_path(path) ->
io::Result<Vec<(String, Vec<u8>)>>`): the size from `llistxattr(path,
NULL, 0)`, a new try on `ERANGE`, the list bounded to 64 KiB, each error
names the path, `ENOTSUP` gives an empty list, a name removed between the
list and the read (`ENODATA`) is skipped; a table test (no names, a few,
a list over 4096 bytes, a list over 32 KiB on tmpfs, a missing path).

## Premise

- Read: podvm `main` `PodUtils/podvm:crates/podvm/src/incus/xattrs.rs` (`list_names`,
  `read_attrs`: libc `llistxattr` and `lgetxattr`, a 64 KiB value
  buffer, a name that is not UTF-8 is an error);
  `python3 -I scripts/codegraph.py similar xattr`: `pod-extract::xattr`
  reads PAX records and sets attributes; `pod-hostprobe::sys` has
  `fgetxattr`, `fsetxattr` and `lsetxattr`, no list call.
- Measured on this host (Linux 6.18): ext4 under the temporary directory
  and tmpfs at `/dev/shm`; tmpfs takes 300 `user.` names of 120 bytes.

## Approach

`pod-hostprobe::sys` takes `llistxattr`, `lgetxattr`, `ERANGE`,
`ENODATA` and `EOPNOTSUPP` (raw calls, as its other calls).
`pod_extract::xattr::of_path` (`xattr/on_disk.rs`) reads the list with
four tries, bounds it to `NAMES_MAX` and each value to `VALUE_MAX` (the
constants of the module), and gives the attributes in the order of the
file system. The home and the targets: call C998.

## Prove

```sh
cargo test -p pod-extract --all-features --lib xattr::on_disk
cargo test -p pod-hostprobe --all-features
```

## Done

2026-11-27, commit `90c2cede`. `pod_extract::xattr::of_path`, and
`pod_hostprobe::sys::{llistxattr, lgetxattr, ERANGE, ENODATA,
EOPNOTSUPP}`. Tests in `crates/pod-extract/src/xattr/on_disk/tests.rs`:
`the_attributes_of_a_path_are_read_in_full_for_each_size_of_the_list`
(no names, 3 names, 60 names of 100 bytes, 300 names of 120 bytes on
`/dev/shm`; a row with no directory that holds it is a skip line with the
reason), `a_missing_path_is_not_found_with_its_name` and
`a_symlink_is_read_as_the_link`. All rows ran here. `cargo test -p
pod-extract --all-features`: 173 passed; `-p pod-hostprobe`: 210 passed;
clippy clean. Plant `extract-t1583-names-in-4096-bytes` is caught. Not
proved by a test: the new try on `ERANGE` and the skip on `ENODATA` (a
race). podvm drops `on_disk_readable`, `list_names` and `read_attrs` of
`PodUtils/podvm:crates/podvm/src/incus/xattrs.rs` (it keeps its filter of names, its
owner-bit read again and `v2_of`).

# T-1560: `pod-enter`: the namespace rung enters the tree with `pivot_root`, and the payload of uid 0 gets a nested user and mount namespace, so it cannot leave the tree or remount a `:ro` volume (PodUtils/podvm#695, asks 1 to 4)

**Source:** PodUtils/podvm#695 (COORD-268 of podvm, PodUtils/podvm@T-2105 and PodUtils/podvm@T-2106; author COLLABORATOR), from PodUtils/podrunner#378 and PodUtils/podvm#693.
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

Two faults of the namespace rung (`NsEntry::Own`, `spawn_with` of
`crates/pod-enter/src/launch.rs`), measured by podvm with its release
binary on podcrates `v0.86.0`:

1. The payload remounts a `:ro` volume writable:
   `mount(NULL, "/x", NULL, MS_REMOUNT|MS_BIND, NULL)` returns 0, and a
   write changes the host file. The payload is uid 0 of the user
   namespace that made the binds. The kernel locks the flags of a mount
   (`MNT_LOCK_READONLY` and the others, `MNT_LOCKED` beneath) only when it
   copies a mount namespace into a less privileged user namespace. The
   same holds for a remount that clears `nosuid`, `nodev` or `noexec` of
   `/proc`, a remount of a `Plan::tmpfs` with another `size=`, and an
   unmount of a volume.
2. The payload leaves the tree. The rung enters it with
   `chroot(rootpath)`, so the host's `/` stays in the mount namespace of
   the payload. A payload of uid 0 holds `CAP_SYS_CHROOT`:
   `mkdir x; chroot x; chdir("..")` 64 times, then `chroot(".")`, and it
   opens host paths with its own ids (as host root in a `run -d` of root).

The asks:

1. `pivot_root` in place of `chroot` on the own-namespace path: a bind of
   `rootpath` onto itself (`MS_BIND|MS_REC`) unless it is a mount already
   (an overlay root); `chdir(rootpath)`, `pivot_root(".", ".")`,
   `umount2(".", MNT_DETACH)`, `chdir("/")`; the device and inode check
   stays.
2. A nested user and mount namespace for the payload on each
   own-namespace entry where the payload is uid 0 (the user namespace of
   the rung, and host root). The maps are the identity of each line of the
   outer `uid_map` and `gid_map`, written by a process that stays in the
   outer user namespace; for one id the child writes `0 0 1` itself. The
   unshare comes after the pivot (`current_chrooted()` refuses a chrooted
   process). For host root this removes the capabilities of the initial
   user namespace: podvm asks podcrates to decide whether that needs a
   setting.
3. Joins: `ns_join` joins the owner of the mount namespace of the run
   first (`NS_GET_USERNS` of `/proc/PID/ns/mnt`), then
   `setns(pidfd, CLONE_NEWUSER|CLONE_NEWNS[|CLONE_NEWPID])`.
4. Tests as root and as a user with no root, with a `read_only` volume, a
   `Plan::tmpfs` and `pid_namespace`: `EPERM` or `EINVAL` on the remount
   that clears `ro`, on a remount that clears `nosuid` or `nodev` of
   `/proc`, on a remount of the tmpfs with `size=64m` and on `umount2` of
   a volume; the way out of the tree reaches no host path; a join lands in
   the namespaces of the payload. A payload that calls the system calls
   directly (busybox `mount` does not send the bind remount).

## Premise

- Read: the body of PodUtils/podvm#695, PodUtils/podvm#693 and
  PodUtils/podrunner#378; podvm `main`:
  `PodUtils/podvm:crates/podvm-enter/src/lock.rs` (`payload_ids`: `Plan::userns_ids =
  0:0` where the map is one line `0 X 1`),
  `PodUtils/podvm:crates/podvm/src/userns/lock.rs`
  (`mount_owner`: `NS_GET_USERNS`, then the join of the owner),
  `PodUtils/podvm:crates/podvm-enter/src/read_only.rs`; `crates/pod-enter/src/launch.rs`,
  `ns_user.rs`, `ns_join.rs`, `ns_pid.rs`, `entry.rs`.
- Measured on this host (a cloud container, Linux 6.18, root of the
  initial user namespace, `max_user_namespaces` 64271):
  `unshare -U -r -m` passes as root and as uid 1000 (`setpriv
  --reuid=1000`); `pivot_root` in a user and mount namespace of uid 1000
  passes; a PID namespace of uid 1000 passes. The host has no static
  busybox, so the tests of `tests/userns.rs` skip here.
- The kernel (read, not measured here): `mntns_install` checks
  `CAP_SYS_ADMIN` over the owner of the mount namespace with the
  credentials before the join; `new_idmap_permitted` takes a map of more
  than one id only from a writer with `CAP_SETUID` in the parent user
  namespace; `create_user_ns` refuses a chrooted process.
- Not measured: a host whose root is the initial ramfs (`pivot_root`
  gives `EINVAL` there).

## Approach

1. In the child of the own-namespace entry, after the private remount of
   `/`: the overlay root, or a bind of the root path onto itself. Each
   mount of the rung goes on top of it. After the mounts: `chdir` to the
   root path, `pivot_root(".", ".")`, `umount2(".", MNT_DETACH)`,
   `chdir("/")`, and the device and inode check. A refusal is a setup
   step of the rung (the entry falls back to chroot, and a plan with a
   mount, a PID namespace or a host name refuses the fallback).
2. `ns_user::nested_for` gives the lock for each own-namespace entry
   where the payload is uid 0: the maps of one line of one id are written
   by the child (`a a 1`, `setgroups` `deny`); each other map (host root,
   a subordinate range) by the parent of the fork, which stays in the
   outer user namespace, with the identity of each line. After the maps,
   `unshare(CLONE_NEWNS)`. A refusal stops the payload and names its
   call; only a refused `unshare(CLONE_NEWUSER)` of host root is a setup
   step (a host with no user namespace keeps the rung of root with its
   fallback). The descriptor of `/proc/self` opens before the pivot.
3. `ns_join::Join::of` reads the owner of the mount namespace of the run
   (`NS_GET_USERNS`); where it is not the user namespace of the payload
   nor the one of the caller, the child joins it first.
4. A test target with no harness (`tests/locked.rs`): the binary is the
   payload, which calls `mount(2)`, `umount2(2)` and `chroot(2)` directly,
   as root and as uid 65534 (`pod_testkit::nobody`), and as uid 0 of a
   user namespace.

## Prove

```sh
cargo test -p pod-enter --all-features --test locked
cargo test -p pod-enter --all-features
```

## Done

2026-11-27, commits `d1e45b97`, `b89e62c3`, `72fbe48b`, `92236e09` and `5c2ead42` of the
branch `enter695` (merged by the lead).

- Ask 1 (`crates/pod-enter/src/ns_root.rs`, `ns_own.rs`): right after `/`
  is private, the child binds the root onto itself (an overlay root is a
  mount already); each mount of the rung goes on top of it; then `chdir`
  to the root, `pivot_root(".", ".")`, `umount2(".", MNT_DETACH)`,
  `chdir("/")` and the device and inode check (`ns_root::landed`). Setup
  steps 53 (bind), 54 (pivot) and 55 (detach), with the fallback of the
  rung (call C991). A join of a pivoted run takes its root from
  `setns(CLONE_NEWNS)`; a run with no pivot keeps the chroot by path.
- Ask 2 (`crates/pod-enter/src/ns_lock.rs`): on each own-namespace entry
  where the payload is uid 0 (the user namespace of the rung with the ids
  0, uid 0 of a user namespace of the caller with no ids, host root), a
  nested user namespace after the pivot with the identity of each line of
  the outer maps, then `unshare(CLONE_NEWNS)`. A map of one id that the
  child holds: the child writes it (`deny` into `setgroups`), through a
  descriptor of `/proc/self` opened before the pivot
  (`pod_hostprobe::userns::write_maps_at`). Each other map (host root, a
  subordinate range): the parent of the fork writes it into
  `/proc/PID/uid_map` and `gid_map` on an ask through two pipes
  (`ns_lock::Pipes`), and `setgroups` stays. With a PID namespace the init
  makes the nested namespace before it forks the payload: the init is not
  dumpable and its memory belongs to the outer namespace, so the payload
  cannot trace it. Steps: 58 (`unshare(CLONE_NEWUSER)` of host root, a
  setup step), 59 (`unshare(CLONE_NEWNS)`, a refusal), and 37 to 40 for the
  maps (a refusal; the text names the lock or the ids of the plan by the
  byte `at`). The plan ids of T-786 and T-787 keep their maps, and now get
  the mount namespace too on the namespace rung. Host root: no setting,
  call C990.
- Ask 3 (`crates/pod-enter/src/ns_join.rs`): `mount_owner` reads
  `NS_GET_USERNS` of `/proc/PID/ns/mnt` before the fork; where the owner is
  neither the user namespace of the payload nor of the caller, the child
  joins it first (`setns(owner, CLONE_NEWUSER)`, step 60), then the pidfd.
- Ask 4: `crates/pod-enter/tests/locked.rs` (no harness; the payload is
  the binary, `tests/locked/probe.rs`, with the image of
  `tests/confine/image.rs`), `tests/locked/cases.rs`. Each case with and
  with no PID namespace, a `read_only` volume, a writable volume and a
  `Plan::tmpfs`: `EPERM` on `mount(NULL, "/ro", NULL,
  MS_REMOUNT|MS_BIND, NULL)` and on the same of `/proc`, `EPERM` on
  `mount(NULL, "/t", NULL, MS_REMOUNT, "size=64m")`, `EINVAL` on
  `umount2("/ro")`, `EROFS` on a write to `/ro`, `ENOENT` on a host path
  after the way out of a chroot, the host file unchanged; a join lands in
  the user and the mount namespace of the payload (the inodes of
  `/proc/self/ns`) and gets the same results.
- `scripts/ci/root-enter-confine-tests.sh` runs `tests/locked.rs` as root
  from a directory of mode 755; `scripts/ci/userns-tests.sh` runs it as
  the user. Plants: `scripts/plants/enter-t1560-no-lock.plant` and
  `enter-t1560-chroot-not-pivot.plant`, each caught here
  (`sh scripts/plant-each.sh ...` as root with a static busybox). Eight
  plants of pod-enter written again for the new code
  (`sh scripts/plant-each.sh --apply`: 0 stale).
- The test on the code before the fix (the lock off and `chroot(2)` in
  place of the pivot): each case fails, with `remount:/ro gave 0`,
  `write:/ro/f gave 0`, `remount:/proc gave 0`, `size:/t gave 0` and the
  host marker reached (`escape gave 0`), as podvm measured.
- Results on this host (Linux 6.18, root): `tests/locked.rs` 18 cases
  passed as root (host root, uid 65534 in the user namespace of the rung,
  uid 0 of a user namespace of one id) and 12 as uid 1000; `tests/userns.rs`
  17 passed as root and as uid 1000 with a static busybox;
  `cargo test -p pod-enter -p pod-hostprobe -p pod-supervise
  --all-features`: each passed (pod-enter lib 288, confine 17).
  Test of the fix: `crates/pod-enter/tests/locked.rs` (`cases::locked`,
  `cases::joined`).
- A test that changed: `tests/userns/ids.rs` reads `0 0 1` in
  `/proc/self/uid_map` of a payload with no ids (the map of the nested
  namespace), in place of `0 <uid> 1`.
- Not measured: a subordinate range of a caller in a user namespace (the
  parent writes the identity; unit test only:
  `ns_lock::tests::the_child_writes_one_id_and_the_parent_each_other_map`);
  a join where the owner of the mounts is another user namespace (unit
  test only: `ns_join::tests::a_join_of_this_process_enters_no_owner_first`);
  a host whose root is the initial ramfs (the pivot gives `EINVAL`, and the
  rung falls back).
- Breaks of podvm (no compatibility): `podvm_enter::lock` and podvm's
  `userns/lock.rs` join step are no longer needed
  (`PodUtils/podvm:crates/podvm-enter/src/lock.rs`,
  `PodUtils/podvm:crates/podvm/src/userns/lock.rs`, and its calls in
  `PodUtils/podvm:crates/podvm-supervise/src/launcher.rs` and
  `PodUtils/podvm:crates/podvm/src/exec/enter.rs`; `userns_ids = 0:0`
  still works). A payload of host root now holds no capability of the
  initial user namespace (C990). A test of podvm that reads
  `/proc/self/uid_map` of a payload reads `0 0 1`.

# T-1561: `pod-enter`: `Plan::read_only_root`, a read-only root of the namespace rung (PodUtils/podvm#695, ask 5)

**Source:** PodUtils/podvm#695 (COORD-268 of podvm, ask 5, PodUtils/podvm@T-2108; author COLLABORATOR).
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm's `--read-only` on the namespace rung needs a root that the payload
cannot write. podvm `main` (`a55b176`) makes it itself
(`podvm_enter::read_only::seal`): a bind of the tree onto itself,
remounted `MS_RDONLY`, before the entry. The ask: `Plan::read_only_root:
bool` for `spawn_namespace`, `spawn_own`, the overlay root and the
fallback of `spawn_joined`. In the child, right after `/` is private, a
bind of `rootpath` onto itself (`MS_BIND|MS_REC`); each mount of the rung
on top of it (the tmpfs of `/tmp`, `/proc`, devpts, the devices,
`ns_volume`, `ns_tmpfs`), so mount points can still be made; optionally
`/dev` kept writable with a bind; last, before the nested user namespace
and the change of root, a remount `MS_REMOUNT|MS_BIND|MS_RDONLY` with
`volume_remount_flags`, a check of `ST_RDONLY`, and a new step byte on a
failure with no writable fallback. The chroot fallback and the userland
entries refuse a plan with the flag, as they refuse `pid_namespace` and
`tmpfs`.

## Premise

- Read: the body of PodUtils/podvm#695, ask 5;
  `PodUtils/podvm:crates/podvm-enter/src/read_only.rs` of podvm `main` (the seal binds
  `/dev` of the tree onto itself, so `/dev` stays writable as docker's
  tmpfs `/dev`).
- T-1560 gives the bind of the root onto itself on each own-namespace
  entry; this entry adds the remount.
- Not measured: an overlay root with a read-only remount on a host that
  podvm uses.

## Approach

1. `Plan::read_only_root`. The chroot rung, the ladder, the userland entry
   and a join refuse a plan with it before the fork (`ns_volume::first_mount`
   names it for the fallback of the namespace rung).
2. In the child, with the flag, after the root mount: a bind of `/dev` of
   the tree onto itself where it is a directory. After each mount of the
   rung: `statfs` of the root path, the remount with
   `volume_remount_flags`, then `statfs` again; a refusal, or a root that
   is not `ST_RDONLY`, is a new step byte that stops the payload.
3. Tests: the payload gets `EROFS` on a write to `/`, a write to `/tmp`,
   `/dev` and a writable volume passes, and the remount that clears `ro`
   of `/` fails for the payload.

## Prove

```sh
cargo test -p pod-enter --all-features --test locked
cargo test -p pod-enter --all-features plan
```

## Done

2026-11-27, commits `d1e45b97`, `b89e62c3`, `72fbe48b`, `92236e09` and `5c2ead42` of the
branch `enter695`. `Plan::read_only_root: bool`
(`crates/pod-enter/src/plan.rs`). `ns_root::RootMount`: with the flag, a
bind of `/dev` of the tree onto itself after the bind of the root (where
it is a directory, not a link), and after each mount of the rung and the
host name, before the pivot and the nested namespace: `statfs` of the
root, `MS_REMOUNT | MS_BIND | MS_RDONLY` with `volume_remount_flags`,
`statfs` again; a refusal or a root that is not `ST_RDONLY` stops the
payload (steps 56 and 57, `ns_root::failure`), never a fallback.
`ns_volume::first_mount` names "the read-only root", so the chroot rung,
the ladder, the userland entry and the fallback of the namespace rung
refuse the plan; a join lands on the root of the run. With the lock of
T-1560 the payload cannot remount the root writable, on root's paths too.

Results: `tests/locked.rs`, case `read_only` (with and with no PID
namespace, on each path of T-1560): `EROFS` on a write to `/`, `EPERM` on
the bind remount of `/`, a write to `/tmp`, `/dev`, the writable volume
and the tmpfs passes, the image is unchanged, and `pod_enter::spawn`
refuses the plan with "the read-only root needs the namespace rung". Unit
tests: `ns_root::tests::dev_stays_writable_only_for_a_read_only_root`,
`ns_root::tests::the_steps_of_the_root_have_names_and_kinds`. Plant:
`scripts/plants/enter-t1561-root-writable.plant`, caught here.

Breaks of podvm: each `pod_enter::Plan` literal adds `read_only_root`
(at podvm `main`: `PodUtils/podvm:crates/podvm-supervise/src/launcher.rs`,
`PodUtils/podvm:crates/podvm/src/exec/enter.rs`,
`PodUtils/podvm:crates/podvm-enter/src/confine/tests.rs`, and each other
one). podvm drops `podvm_enter::read_only::seal` and `own_mounts`
(`PodUtils/podvm:crates/podvm-enter/src/read_only.rs`) and sets the flag
in place of the seal (`PodUtils/podvm:crates/podvm/src/run/read_only.rs`).
Not measured: an overlay root with the flag.

# T-1610: `pod-enter`: the walk in a root refuses a `..` at the root, so podvm's `cp` cannot resolve a path as docker does (PodUtils/podvm#684)

**Source:** PodUtils/podvm#684 (COORD-262 of podvm, PodUtils/podvm@T-2087; author COLLABORATOR).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

"`podvm cp` now resolves a container path in the root of the container
with `pod_enter::abi::resolve_dir_in` (podvm commit `595f9bb`) ... But
`crates/pod-enter/src/abi/search.rs::walk_in` (podcrates `v0.85.0`)
returns `ResolveKind::Escapes` for a `..` at the root and for a relative
link that climbs above the root. The kernel (`openat2` with
`RESOLVE_IN_ROOT`) and docker keep both at the root: `docker cp
c:/etc/../../../../etc/shadow .` copies the container's `/etc/shadow`, and
a link `../../../lib/x` that climbs too far resolves inside the root." The
ask: a public clamp mode of the walk, where `..` at the root and a link
above the root stay at the root, with a table test: `/../../etc/x` resolves
to `ROOT/etc/x`; a link `tmp/up -> ../../..` with `tmp/up/etc/x` resolves to
`ROOT/etc/x`; `/a/../b` is unchanged; no row names a path outside the root.
The strict mode stays.

## Premise

- Read: the body of PodUtils/podvm#684;
  `PodUtils/podvm:crates/podvm/src/lifecycle/cp_root.rs` of podvm `main`
  (it calls `resolve_dir_in` only); `crates/pod-enter/src/abi/search.rs`
  (`walk_in`, `resolve_file`, `resolve_dir`).
- The walk keeps the guest path as components, so a clamp is one rule at
  the pop of `..`: an empty guest path stays empty. A link target goes
  through the same loop, so the rule holds for a link too.

## Approach

`abi::AtRoot { Escape, Clamp }` and `walk_in_at(root, guest, at_root)`;
`walk_in` is `walk_in_at(.., AtRoot::Escape)`. New public
`resolve_in_clamped` and `resolve_dir_in_clamped`, with the last checks of
`resolve_in` and `resolve_dir_in` shared. A table test of both modes, also
through a table of volumes (`Maps::of_binds`).

## Prove

```sh
cargo test -p pod-enter --all-features clamp
```

## Done

2026-11-27, the first commit of the branch `enter689` (named by its
subject, `pod-enter: a clamp mode of the walk in a root (T-1610)`).
`pod_enter::abi::{AtRoot, resolve_in_clamped, resolve_dir_in_clamped}` as
asked; `resolve_in` and `resolve_dir_in` keep the strict mode. Test of the
asks: `abi::tests::clamp::a_clamped_walk_keeps_dot_dot_at_the_root` (ten
rows, each in both modes: `/../../etc/x`, `tmp/up/etc/x` through
`tmp/up -> ../../..`, `/tmp/far -> ../../../etc/x`, an absolute link
`/../../etc`, `/a/../b` unchanged, `/../nothing` `Absent`; each result is
under the root) and
`abi::tests::clamp::a_clamped_walk_never_reads_the_host_parent_of_a_volume`
(through `Maps::of_binds`). `cargo test -p pod-enter --all-features --lib`:
293 passed. Plant: `scripts/plants/enter-t1610-clamp-escapes.plant`,
caught here (both tests fail). No break for podvm: a new function. podvm
then calls `resolve_dir_in_clamped` in
`PodUtils/podvm:crates/podvm/src/lifecycle/cp_root.rs` and drops its
refusal of a `..` above the root.

# T-1611: `pod-enter`: `TmpfsMount` has no mode, so podvm refuses `--tmpfs P:mode=M,size=N` (PodUtils/podvm#692, ask 2)

**Source:** PodUtils/podvm#692 (COORD-266 of podvm, ask 2, PodUtils/podvm@T-2079; author COLLABORATOR).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

"`--tmpfs P:mode=M,size=N` (docker gives the mode to the mount).
`TmpfsMount` at `v0.86.0` has `guest` and `bytes` only, and `ns_tmpfs.rs`
mounts with `size={bytes}`, so the mode is the kernel's 1777. podvm refuses
a mode other than 1777 with a size by name today." The ask:
`TmpfsMount.mode: Option<u32>`, passed as `mode=%o` in the mount data, with
a row of the test; a mode over `0o7777` is refused.

## Premise

- Read: the body of PodUtils/podvm#692, ask 2;
  `crates/pod-enter/src/ns_tmpfs.rs`, `tests/userns/tmpfs.rs`.
- The kernel takes `mode=` of a tmpfs in octal and shows it in
  `/proc/self/mountinfo` where it is not `1777`.

## Approach

`TmpfsMount::mode`; `ns_tmpfs::tmpfs_options` gives `size=N[,mode=M]`;
`prepare` refuses a mode over `MODE_MOST` (`0o7777`) by name;
`tmpfs_label` gives `GUEST:mode=M,size=N` with a mode. A row of the unit
test of `prepare`, and a run in `tests/userns/tmpfs.rs` that reads the mode
of the root of the tmpfs and the line of the mount.

## Prove

```sh
cargo test -p pod-enter --all-features ns_tmpfs
PODVM_T486_BUSYBOX=/path/to/busybox cargo test -p pod-enter --all-features --test userns a_tmpfs_of_the_plan_holds_its_byte_limit
```

## Done

2026-11-27, the second commit of the branch `enter689` (subject
`pod-enter: the mode of a tmpfs of the plan (T-1611)`).
`TmpfsMount::mode: Option<u32>`; the mount data is `size=N,mode=M` (octal,
`pod_enter::tmpfs_options`); a mode over `TMPFS_MODE_MOST` (`0o7777`) is a
refusal by name before the fork; `tmpfs_label` gives `GUEST:mode=M,size=N`.
Tests: `ns_tmpfs::tests::a_tmpfs_is_checked_before_the_fork` (the
refusal of `0o10000`, and the data `size=8192,mode=1750`);
`tests/userns/tmpfs.rs` (`a_tmpfs_of_the_plan_holds_its_byte_limit`): the
payload reads mode 750 of the root of the tmpfs and `mode=750` in its
mount line, as root, as uid 65534 and as uid 1000, with a static busybox
(17 passed each). Plant:
`scripts/plants/enter-t1611-tmpfs-mode-dropped.plant`, caught here.
Breaks of podvm (no compatibility): each `pod_enter::TmpfsMount` literal
adds `mode` (podvm names it `podvm_enter::TmpfsMount`; its users at podvm
`main` are `PodUtils/podvm:crates/podvm/src/run/tmpfs.rs` and
`PodUtils/podvm:crates/podvm-supervise/src/launcher/tmpfs.rs`, with their
tests, and the literal of
`PodUtils/podvm:crates/podvm-enter/src/read_only/tests.rs`). podvm then drops its refusal of a mode other than 1777 with a size.

# T-1612: `pod-enter`: no overlay kind of volume in `Plan::volumes`, so podvm mounts `-v HOST:GUEST:overlay` in a namespace step of its own (PodUtils/podvm#689)

**Source:** PodUtils/podvm#689 (COORD-264 of podvm, PodUtils/podvm@T-2101, from PodUtils/podrunner#368; author COLLABORATOR).
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podvm `main` (`74c3b46`) serves `-v HOST:GUEST:overlay` on the namespace
rung: "The lower layer is a held descriptor of HOST (under
`--podvm-volume-base` it opens beneath the base with `pod-beneath`). The
upper and work directories are in the tree of the container. The mount
uses pod-enter's own `overlay_options` with `lowerdir=.`, and `userxattr`
in a user namespace with no retry without it." `run -d`, `create` and
`start` cannot do that through `Plan::volumes`, so the launcher of
`podvm-supervise` enters a user and a mount namespace of its own, mounts
the layers, and then calls `spawn_namespace`: a second namespace step
beside pod-enter's. The ask:

- `VolumeBind` gets a kind or a field: `Overlay { upper, work }`.
- In the child, at the place of the bind in `ns_volume::bind_one`: open
  HOST (under `host_base` with `pod-beneath` where set), and mount
  overlayfs on the descriptor of the mount point with `overlay_options`
  (`lowerdir=` the held lower descriptor) and `userxattr` in a user
  namespace, with no fallback without it.
- Refuse `read_only` together with an overlay.
- Step bytes for the open, the mount, and overlapping layers (`ELOOP`,
  `EBUSY`).
- `check_workdir`'s `View` accepts a working directory in an overlay
  volume.
- A table test: a layer whose lower stays byte for byte after a write, a
  change, a removal with a whiteout; the refusals.

The overlay volume must be mounted before the nested user namespace of
T-1560, so that it is locked as the other mounts.

## Premise

- Read: the body of PodUtils/podvm#689; podvm `main`:
  `PodUtils/podvm:crates/podvm-enter/src/overlay.rs` (`mount_one`: the
  upper and the work directory at `<tree>/overlay/<n>/`, made by podvm with
  the mode of HOST; `enter_own_namespace`; `check_guests`),
  `PodUtils/podvm:crates/podvm/src/run/overlay.rs`;
  `crates/pod-enter/src/ns_volume.rs`, `ns_overlay.rs`, `ns_upper.rs`,
  `ns_own.rs`.
- The volumes are mounted after `/tmp`, `/proc` and `/dev` of the rung, so
  a layer under them is not hidden (podvm's `check_guests` refuses those
  guest paths for its own order). The nested user namespace of T-1560
  comes after each volume.
- Not measured: `EBUSY` of an upper directory that another overlay uses
  (the kernel gives it only with `index=on`); a kernel before 5.11.

## Approach

1. `VolumeBind::overlay: Option<OverlayLayers { upper, work }>` (a field:
   `VolumeBind` keeps `Default`). Call C1003.
2. A new module `ns_layer.rs`: the checks before the fork (not
   `read_only`, HOST a directory, `upper` and `work` absolute paths of
   directories, the options with `userxattr` in one page), the mount in the
   child (`fchdir` to the lower descriptor, `mount("overlay",
   /proc/self/fd/N, "overlay", 0, options)`), steps 61 (the lower layer),
   62 (the mount) and 63 (`ELOOP`, `EBUSY`), and the words of a refusal.
3. `ns_volume::bind_one` opens the lower layer (by `pod-beneath` under
   `host_base`, step 48 as a bind) and mounts the layer in place of the
   bind. `volume_label` gives `HOST:GUEST:overlay`.
4. `ns_upper::View`: the upper directory of an overlay volume over its host
   path, by the rules of the overlay root; `UpperDir::path` is optional,
   and `userxattr` is the one of the mounts.
5. Tests: unit tests of the checks, the steps and the view; a case of
   `tests/locked.rs` on each path (host root, the user namespace of the
   rung, uid 0 of a user namespace of the caller).

## Prove

```sh
cargo test -p pod-enter --all-features ns_layer
cargo test -p pod-enter --all-features ns_upper
cargo test -p pod-enter --all-features --test locked
```

## Done

2026-11-27, the third commit of the branch `enter689` (subject
`pod-enter: an overlay kind of volume, and the devices where a user
namespace owns the mounts (T-1612, T-1613)`).

- `VolumeBind::overlay: Option<OverlayLayers { upper, work }>`
  (`crates/pod-enter/src/plan.rs`), new module
  `crates/pod-enter/src/ns_layer.rs`. Before the fork: a `read_only`
  overlay, a host path that is not a directory, an upper or a work
  directory that is not an absolute path of a directory, layers that hold
  each other (with each link resolved: the kernel takes an upper directory
  in the host path with only a warning when `index` is off, and the writes
  then reach the host path; a finding of this work, fixed here), and
  options over one page are refusals that name the volume
  (`HOST:GUEST:overlay`). In the child, at the place of the bind: the lower
  layer opens (under `host_base` by `pod-beneath`, step 48; else step 61),
  `fchdir` to it, then overlayfs on `/proc/self/fd/N` with `lowerdir=.` and
  `userxattr` where a user namespace owns the mount namespace, no second
  try (step 62; `ELOOP` and `EBUSY` are step 63). The mount comes before
  the pivot and the nested user namespace, so it is locked. `ns_upper::View`
  shows the upper directory of an overlay volume over its host path for the
  working directory and the rules of the confinement. Call C1003.
- Tests: `ns_layer::tests::an_overlay_volume_is_checked_before_the_fork`,
  `ns_layer::tests::a_refused_overlay_volume_names_the_volume_and_the_step`,
  `ns_upper::tests::an_overlay_volume_shows_its_upper_layer_over_its_host_path`;
  `crates/pod-enter/tests/locked/layer.rs` (case `overlay_volume` of
  `tests/locked.rs`, with and with no PID namespace): the payload makes
  `/ov/made` and `/ov/sub/new`, changes `/ov/edit`, removes `/ov/gone`;
  the host path stays byte for byte (each path, mode and byte); the upper
  directory holds the new and the changed files and a whiteout (a character
  device 0:0) at `gone`, and no copy of a file that the payload only read;
  `umount2("/ov")` gives `EINVAL` (locked); a host path in the upper
  directory is refused by name. Results on this host (Linux 6.18, root):
  `tests/locked.rs` 30 cases passed as root (host root, uid 65534 in the
  user namespace of the rung, uid 0 of a user namespace of one id) and 20
  as uid 1000; `cargo test -p pod-enter -p pod-hostprobe -p pod-supervise
  --all-features`: each passed (pod-enter lib 293, pod-hostprobe lib 200,
  pod-supervise lib 46). Plant:
  `scripts/plants/enter-t1612-overlay-as-bind.plant` (the volume as a
  writable bind: "a write of the payload changed the lower layer" on each
  path), caught here.
- `pod_hostprobe::sys::EBUSY` is new.
- Not measured: the kernel's own `ELOOP` and `EBUSY` of step 63 (the check
  before the fork refuses the overlap first; unit test only); a kernel
  before 5.11; an upper directory on a file system with no `user.*`
  attributes.
- Breaks of podvm (no compatibility): each `pod_enter::VolumeBind` literal
  with no `..Default::default()` adds `overlay` (at podvm `main` `cd952a3`:
  `PodUtils/podvm:crates/podvm-supervise/src/launcher.rs`,
  `PodUtils/podvm:crates/podvm/src/initns/tests.rs`,
  `PodUtils/podvm:crates/podvm-enter/src/read_only/tests.rs`); the label of
  an overlay volume ends in `:overlay`. podvm then passes the layers as
  `VolumeBind`s and drops `overlay::enter_own_namespace`, `prepare` and
  `mount_all` (`PodUtils/podvm:crates/podvm-enter/src/overlay.rs`, and its
  call in `PodUtils/podvm:crates/podvm-supervise/src/launcher.rs`) and the
  mount in pid 2 of a foreground run. It keeps `check_guests` only where
  it wants its own refusals: pod-enter mounts the volumes after `/tmp`,
  `/proc` and `/dev`, so a layer there is not hidden.

# T-1613: `pod-enter`: the namespace rung of a caller in a user namespace binds no device of the host, so the image keeps regular files at `/dev/null` (PodUtils/podvm#689, PodUtils/podvm@T-2107)

**Source:** PodUtils/podvm#689 (COORD-264 of podvm, the part added for PodUtils/podvm@T-2107; author COLLABORATOR).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

"With the launcher's own user namespace, pod-enter's first
`unshare(CLONE_NEWNS)` works, so `spawn_own` never takes the second try,
the only path that sets `m.devices` and calls `ns_dev_bind::bind_each`. The
payload of an overlay `run -d` then kept the image's regular files for
`/dev/null`, `/dev/zero` and `/dev/urandom` and had no `/dev/ptmx`." podvm
(`1a6aeee`) binds the nodes itself in `podvm_enter::devices`. The ask:
pod-enter binds the devices in its first try too wherever a user namespace
owns the mount namespace. The same holds for podvm's foreground run (uid 0
of a user namespace of one id).

## Premise

- Read: the body of PodUtils/podvm#689;
  `PodUtils/podvm:crates/podvm-enter/src/devices.rs` (the six nodes of
  `pod_enter::DEVICES`, and a new devpts instance for `/dev/ptmx`);
  `crates/pod-enter/src/ns_user.rs` (`spawn_own`), `ns_optional.rs`
  (`mount_each`: the new devpts instance, the bind of the host's `/proc` at
  `EPERM`, and the devices, each only with `m.user`), `ns_dev_bind.rs`.
- In a user namespace that the caller made, the kernel refuses `mknod`
  (the image holds regular files) and a fresh proc of the PID namespace of
  the host, as in the user namespace of the rung.

## Approach

`NsMount::caller_userns` (set by `spawn_own` from `/proc/self/uid_map`)
and `NsMount::userns()`: the user namespace of the rung or the one of the
caller. Where the caller is in a user namespace, `spawn_own` builds the
devices for the first try. `ns_optional::mount_each` takes `userns()` for
the new devpts instance, the fallback of `/proc` and the devices. Call
C1004.

## Prove

```sh
cargo test -p pod-enter --all-features --test locked
```

## Done

2026-11-27, the third commit of the branch `enter689` (with T-1612).
`NsMount::caller_userns` and `NsMount::userns()`
(`crates/pod-enter/src/entry.rs`); `ns_user::spawn_own` builds the devices
for the first try where the caller is in a user namespace;
`ns_optional::mount_each` takes `userns()` for the new devpts instance,
the fallback of `/proc` and the binds of the devices. Call C1004. Test of
the fix: `crates/pod-enter/tests/locked/layer.rs` (case `devices` of
`tests/locked.rs`): an image with regular files at `/dev/null` and
`/dev/urandom` and a `/dev/pts` directory; where a user namespace owns the
mounts, the payload sees character devices there and opens `/dev/ptmx`; as
host root the files stay. On the code before the fix (the plant
`scripts/plants/enter-t1613-no-devices-first-try.plant`, caught here) the
path "uid 0 of a user namespace of one id" fails with `chr:/dev/null gave
0, not 1; chr:/dev/urandom gave 0, not 1; rdwr:/dev/ptmx gave -2, not 0`.
Results with T-1612 above. A change for podvm: its foreground run (uid 0
of a user namespace) now gets the host's devices, a new devpts instance
and the bind of the host's `/proc` from pod-enter, and an image with no
`/dev` directory gets the line "binds no device of the host" there. podvm
then drops `podvm_enter::devices`
(`PodUtils/podvm:crates/podvm-enter/src/devices.rs`, its use in
`PodUtils/podvm:crates/podvm-enter/src/overlay.rs`, and
`bind_devices` of `PodUtils/podvm:crates/podvm/src/userns/host.rs`).
With the merge of T-1635 to T-1641: both tries build the devices with
`fresh` for a read-only root (its tmpfs `/dev`), and
`ns_root::RootMount::after_optional` takes `NsMount::userns()`, so the
devices of that tmpfs are bound one time, by `ns_optional` where a user
namespace owns the mounts and by `ns_devfs` elsewhere.

# T-1635: `pod-enter`: a join holds the descriptors of the caller and stays dumpable in the user namespace of the payload, so a payload of uid 0 opens the host's root through `/proc/PID/fd`

**Source:** the review of the merge `0bc81d44` (T-1560, PodUtils/podvm#695), finding P1-1.
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The child of `spawn_joined` joins the user namespace of the payload
(`Join::enter`, `crates/pod-enter/src/launch.rs`) and stays dumpable until
its `execve`. It holds the descriptor of the root (a directory of the mount
namespace of the caller), and each other descriptor of the caller, and
`fchdir(root_fd)` makes that directory its working directory.
`set_dumpable(false)` runs only for an init or a relay (`title::Shown`),
so not for a join of a run with no PID namespace. A payload of uid 0 in
that user namespace opens `/proc/PID/fd/N` of the child and walks `..` to
the host's root; it can stop the child with SIGSTOP to hold it. The
reviewer measured it: after `setns(pidfd, CLONE_NEWUSER|CLONE_NEWNS)` the
descriptor of the host's `/` was reachable; with `PR_SET_DUMPABLE` 0
before the `setns`, `EACCES`.

## Premise

- Read: `launch.rs` (the order of the child), `ns_join.rs`, `title.rs`
  (`Shown::apply`), the kernel's `__ptrace_may_access` and
  `cap_ptrace_access_check`: after the join, the child and the payload are
  in one user namespace, and the payload holds each capability of the
  child there, so only the dumpable flag stops the access.
- The `execve` of the payload sets the flag again.
- Not measured: a kernel with Yama `ptrace_scope` 3 (it does not change
  the access of `/proc/PID/fd`, which is a read).

## Approach

1. `Join::enter`: `prctl(PR_SET_DUMPABLE, 0)` first, before each `setns`.
2. `launch.rs`: no `fchdir(root_fd)` for a join; a join that does not land
   on the root of the run takes the chroot by path, as before.
3. A case of `tests/locked.rs`: a run with no PID namespace, then a join
   of it; the test stops the child of the join after its `setns` and
   before its `execve`, and the payload of the run walks
   `/proc/PID/fd/N/..` to a host file. It must get `EACCES`.

## Prove

```sh
cargo test -p pod-enter --all-features --test locked
sh scripts/ci/root-enter-confine-tests.sh
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-27, commits `e99942b6` (the code), `395815e3` (the plants) and `57b52808` (the docs) of the branch `enter-sec2`.

- `crates/pod-enter/src/ns_join.rs`: `Join::enter` calls
  `prctl(PR_SET_DUMPABLE, 0)` before each `setns`; the `execve` of the
  payload sets the flag again. `launch.rs`: `fchdir(root_fd)` only where
  there is no namespace entry; a join changes its root by path.
- Test: `tests/locked/join_dump.rs`, `join_not_dumpable` (in
  `tests/locked.rs`): a thread stops the child of the join with SIGSTOP
  after its join and before its exec, and the payload of the run walks
  `/proc/PID/fd/N/../marker` (`probe::peek`). On the old code (the plant
  `enter-t1635-join-dumpable`) it reaches the host file on each path: as
  root (host root, uid 65534, uid 0 of a user namespace of one id and of a
  range) and as uid 1000 (the user namespace of the rung, uid 0 of a user
  namespace). With the fix: 0 failed on each path.
- Behaviour for podvm and podrunner: none visible; an `exec` into a run
  is not dumpable until its exec.

# T-1636: `pod-enter`: a payload of kuid 0 under the lock writes `/proc/sys` and `/proc/sysrq-trigger` of the host

**Source:** the review of the merge `0bc81d44` (T-1560, PodUtils/podvm#695), finding P1-2.
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The lock of host root (`ns_lock.rs`, the identity `0 0 4294967295`) keeps
the payload at kuid 0 with no capability of the initial user namespace.
The fresh proc of the rung (`ns_optional.rs`) is read-write and masks
nothing. The kernel checks the files of `/proc/sys` by `GLOBAL_ROOT_UID`:
the payload opens `/proc/sys/kernel/core_pattern` for a write (the
reviewer measured it) and can run a helper as real root;
`/proc/sysrq-trigger` takes a write too. With no PID namespace the
payload can also send a signal to each process of kuid 0 of the host.

## Premise

- Read: `ns_optional.rs`, `ns_lock.rs`, the kernel's `test_perm` of
  `proc_sysctl.c` (the owner bits only for `GLOBAL_ROOT_UID`),
  `kill_ok_by_cred` (the same uid passes with no capability), and the
  lists of docker (`ReadonlyPaths`, `MaskedPaths` of the default spec).
- The nested mount namespace locks each mount that the rung makes before
  it (`MNT_LOCK_READONLY`, `MNT_LOCKED`): the payload cannot remount a
  read-only bind writable, nor unmount a mask.
- Not measured: a host with `/proc/sys/fs/binfmt_misc` mounted under the
  fresh proc (a fresh proc has no mount under it).

## Approach

1. Where the effective uid of the caller maps to uid 0 of its parent user
   namespace (host root): after the mounts of `/proc` and before the
   pivot, bind `/proc/bus`, `/proc/fs`, `/proc/irq`, `/proc/sys` and
   `/proc/sysrq-trigger` of the image onto themselves and remount each one
   read-only with the flags of its mount; put a read-only tmpfs on the
   masked directories of docker and a bind of `/dev/null` on its masked
   files. A path that the proc does not have is skipped; each other
   refusal stops the payload.
2. Extend call C990: with no PID namespace, the payload of host root can
   send a signal to each process of kuid 0 of the host.
3. A case of `tests/locked.rs`: a write to `/proc/sys/kernel/core_pattern`
   and to `/proc/sysrq-trigger` fails (the probe opens, it never writes).

## Prove

```sh
cargo test -p pod-enter --all-features --test locked
sh scripts/ci/root-enter-confine-tests.sh
```

## Done

2026-11-27, commits `e99942b6` (the code), `395815e3` (the plants) and `57b52808` (the docs) of the branch `enter-sec2`.

- `crates/pod-enter/src/ns_mask.rs` (new): where the effective uid of the
  caller maps to uid 0, after the optional mounts and before the pivot,
  `PROC_READ_ONLY` (`bus`, `fs`, `irq`, `sys`, `sysrq-trigger`) are bound
  onto themselves and remounted read-only, and `PROC_MASKED` get a
  read-only tmpfs (a directory) or `/dev/null` (a file); a refusal is
  `NS_PROC_MASK_STEP` 70. Call C990 extended (the signals to host
  processes of kuid 0 with no PID namespace), call C1008.
- Test: `tests/locked.rs`, cases `locked` and `joined` (`lock_ops` adds
  the writes of `/proc/sys/kernel/core_pattern` and `/proc/sysrq-trigger`;
  host root also checks `/proc/timer_list` is a character device). On the
  old code (plant `enter-t1636-proc-unmasked`), as root: the open for a
  write of `core_pattern` gave 0. The paths that are not kuid 0 get
  `EACCES` with and with no fix. With the fix: 0 failed as root and as
  uid 1000.
- Behaviour for podvm and podrunner: a payload of host root on the
  namespace rung cannot write `/proc/sys`, and reads masked files empty.

# T-1637: `pod-enter`: the fallback of the namespace rung to chroot runs a payload of uid 0 with no pivot and no lock, and the image chooses it with no `/tmp`

**Source:** the review of the merge `0bc81d44` (T-1560, PodUtils/podvm#695), finding P1-3.
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`namespace_entry` (`crates/pod-enter/src/entry.rs`) enters chroot when the
setup of the rung fails, for a plan with no volume, tmpfs, PID namespace,
host name or read-only root. A payload of uid 0 then runs with no pivot
and no lock: it leaves the tree with the way out of a `chroot(2)`.
Conditions that an attacker controls reach it: the image has no `/tmp`
directory, or its `/tmp` is a link (`ns_tmp_target`); `ENOSPC` of
`max_user_namespaces` or `max_mnt_namespaces` that another run used up.

## Premise

- Read: `entry.rs` (the fallback closure), `ns_own.rs` (the tmpfs on
  `/tmp`), `ns_volume::walk` (a mount point made with no link followed).
- The chroot rung of a caller with no capabilities fails at `chroot(2)`
  already; the fallback changes for a payload of uid 0 only.
- Not measured: a host where the kernel refuses `unshare(CLONE_NEWNS)` to
  host root (a seccomp filter of a container runtime): the test makes one
  with a filter of its own.

## Approach

1. The fallback closure refuses where the payload of the chroot rung is
   uid 0 (the effective uid of the caller, or the ids of the plan for uid
   0 of a user namespace that is not the initial one), with the cause.
2. The child makes `/tmp` of the image where it is missing, with no link
   followed (`ns_volume::walk`), and mounts the tmpfs on its descriptor. A
   `/tmp` that is a link or a file is a refusal before the fork, and in the
   child a new step byte that stops the payload: never a fallback.
3. Cases of `tests/locked.rs`: an image with no `/tmp` runs locked; an
   image whose `/tmp` is a link is refused; a seccomp filter that refuses
   `unshare(CLONE_NEWNS)` with `ENOSPC` makes the fallback, which a
   payload of uid 0 refuses.

## Prove

```sh
cargo test -p pod-enter --all-features --test locked
cargo test -p pod-enter --all-features ns_tmpfs
sh scripts/ci/root-enter-confine-tests.sh
```

## Done

2026-11-27, commits `e99942b6` (the code), `395815e3` (the plants) and `57b52808` (the docs) of the branch `enter-sec2`.

- `crates/pod-enter/src/entry.rs`: the fallback closure refuses where the
  payload of the chroot rung is uid 0 (`ns_lock::chroot_payload_is_root`),
  with the cause. A `/tmp` of the image that is a link or a file is a
  refusal before the fork; `ns_own.rs` makes a missing `/tmp` with no
  link followed (`ns_devfs::point_dir`) and mounts the tmpfs on its
  descriptor (`NS_TMP_POINT_STEP` 71). Calls C991 (extended) and C1009.
- Tests: `tests/locked/fallback.rs`, `no_tmp`, `tmp_link` and
  `refused_fallback` (a seccomp filter on one thread refuses
  `unshare(CLONE_NEWNS)` with `ENOSPC`). On the old code (plants
  `enter-t1637-uid0-falls-back` and `enter-t1637-image-chooses-chroot`)
  the payload of uid 0 ran on the chroot rung, as root and as uid 1000
  (uid 0 of a user namespace). `ns_tmpfs::tests::an_entry_that_cannot_mount_refuses_a_tmpfs_by_name`
  now makes the fallback with the same filter.
- Behaviour for podvm and podrunner: a run of root (or of uid 0 of a user
  namespace) whose namespace rung fails at setup (no user namespace for
  the lock, a used-up namespace count, a host that refuses the pivot) is
  refused, not run on chroot. An image with no `/tmp` runs on the
  namespace rung, and the child makes `/tmp` in the image on the disk
  (podvm's clause ns-4, a fallback with no `/tmp`, changes). An image
  whose `/tmp` is a link or a file is refused.

# T-1638: `pod-enter`: host root cannot raise a hard limit of the payload after the lock

**Source:** the review of the merge `0bc81d44` (T-1560, PodUtils/podvm#695), finding P2-1.
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The child sets `Plan::limits` (`launch.rs`) after the nested user
namespace of the lock. `setrlimit` over the hard value needs
`CAP_SYS_RESOURCE` of the initial user namespace, which the payload of
host root lost. A run of root with `memlock=-1` or a higher `nofile` now
fails with `EPERM`.

## Premise

- Read: `launch.rs`, `limits.rs`, the kernel's `do_prlimit` (a raise of
  the hard value checks `CAP_SYS_RESOURCE` in the initial user namespace).
- A lower value needs no capability.

## Approach

1. In the child, first (before a join and before the lock): for each limit
   whose hard value is over the current one, raise the hard value and keep
   the current soft value. The final values stay where they are.
2. A case of `tests/locked.rs`: as host root, a limit of `memlock` over
   the hard value of the caller reaches the payload.

## Prove

```sh
cargo test -p pod-enter --all-features --test locked
sh scripts/ci/root-enter-confine-tests.sh
```

## Done

2026-11-27, commits `e99942b6` (the code), `395815e3` (the plants) and `57b52808` (the docs) of the branch `enter-sec2`.

- `crates/pod-enter/src/limits.rs`: `raise_hard` runs first in the child
  (before a join and the lock) and raises each hard value over the current
  one with the current soft value; `apply` sets the final values where
  they were. Call C1012.
- Test: `tests/locked/more.rs`, `limit_over_hard` (in `tests/locked.rs`):
  host root with `CAP_SYS_RESOURCE` lowers its own `memlock` to 1 MiB and
  asks 2 MiB; the payload must hold it. Each other caller gets the
  refusal by name. Not measured here: root of this host has no
  `CAP_SYS_RESOURCE` (`CapBnd` 000001fffeffffff), so the case takes the
  refusal branch on each path (0 failed as root and as uid 1000). The
  plant `enter-t1638-limit-after-lock` is for CI, where root holds the
  capability.
- Behaviour for podvm and podrunner: a run of root with a hard limit over
  its own (`memlock=-1`, a higher `nofile`) runs again.

# T-1639: `pod-enter`: the read-only root keeps `/dev` of the image writable on the disk

**Source:** the review of the merge `0bc81d44` (T-1561, PodUtils/podvm#695), finding P2-2.
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`ns_root.rs` binds `/dev` of the tree onto itself for a read-only root. A
write to `/dev` lands in the image and stays for the next run; a payload
can replace `/dev/null` with a link, and `ns_dev_bind::choose` binds
nothing over a link in the next run. The case `read_only` of
`tests/locked/cases.rs` checks only that the image has no `made` file at
its root. Also: `/dev` is checked by path before the fork and bound by
path in the child, so a link put there later sends the bind elsewhere.

## Premise

- Read: `ns_root.rs`, `ns_dev_bind.rs`, `ns_optional.rs`, and docker's
  `/dev` (a tmpfs of mode 755 with the device nodes, `pts`, `shm` and the
  links `fd`, `stdin`, `stdout`, `stderr` and `ptmx`).

## Approach

1. For a read-only root: a tmpfs (`nosuid`, `noexec`, mode 755) on `/dev`
   of the tree, on a descriptor from a walk with no link followed; in it
   the directories `pts` and `shm` (a tmpfs of mode 1777), the links of
   docker, and a bind of each host device of `ns_dev_bind::DEVICES` (made
   as for an image with no `/dev`). `/dev/pts` takes its mount where the
   image has that directory, as before.
2. A case of `tests/locked.rs`: a write to `/dev` passes, the image does
   not change, and `/dev/null` is the host's device.

## Prove

```sh
cargo test -p pod-enter --all-features --test locked
sh scripts/ci/root-enter-confine-tests.sh
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-27, commits `e99942b6` (the code), `395815e3` (the plants) and `57b52808` (the docs) of the branch `enter-sec2`.

- `crates/pod-enter/src/ns_devfs.rs` (new): for a read-only root, a tmpfs
  (mode 755, `nosuid`, `noexec`) on `/dev` of the tree, opened with no
  link followed, with `pts`, `shm` (a tmpfs of mode 1777), the links `fd`,
  `stdin`, `stdout`, `stderr`, and a bind of each host device
  (`ns_dev_bind::devices` with `fresh`, also for host root). A refusal is
  `NS_DEV_KEEP_STEP` 57. Call C1010.
- Test: `tests/locked/more.rs`, `dev_of_its_own` (in `tests/locked.rs`):
  a write to `/dev` and `/dev/shm` passes and the image does not change,
  and `/dev/null` is a character device where the image holds a link
  there. On the old code (plant `enter-t1639-dev-on-the-disk`) it fails on
  each path, as root and as uid 1000.
- Behaviour for podvm and podrunner: with `Plan::read_only_root`, `/dev`
  starts empty of the image's files each run; podvm's own `/dev` bind in
  `PodUtils/podvm:crates/podvm-enter/src/read_only.rs` is not needed.

# T-1640: `pod-enter`: more hosts refuse the pivot than call C991 names

**Source:** the review of the merge `0bc81d44` (T-1560, PodUtils/podvm#695), finding P2-3.
**Category:** docs
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pivot_root(2)` gives `EINVAL` also where the root of the caller is not
the root of a mount (a caller in a chroot), and where the parent of its
root mount is shared (`ns_own.rs` makes only `/` and below private). Call
C991 and the README name only the initial ramfs. The call of the lead:
keep the refusal (no fallback with a weaker lock), and record these hosts.

## Premise

- Read: the kernel's `pivot_root` checks (`path_mounted(&root)`, and
  `IS_MNT_SHARED` of the parent of the new root and of the old root).
- With T-1637, a payload of uid 0 does not fall back on such a host; a
  caller with no capabilities has no chroot rung to fall back to.

## Approach

1. Extend call C991 and the README of `pod-enter` with the hosts that
   refuse the pivot, and with what a payload of uid 0 gets there.

## Prove

```sh
cargo todo check
```

## Done

2026-11-27, commits `e99942b6` (the code), `395815e3` (the plants) and `57b52808` (the docs) of the branch `enter-sec2`.

- Call C991 and the README of `pod-enter` name the hosts that refuse the
  pivot (`EINVAL`): the initial ramfs, a caller in a `chroot(2)`, and a
  root mount with a shared parent. The refusal stays (the call of the
  lead): with T-1637 a payload of uid 0 does not fall back there.
- `cargo todo check`: the record agrees.

# T-1641: `pod-enter`: the small defects of the lock and of the read-only root (EINTR, SIGPIPE, the proc of the maps, the ambient set, the recursive bind) and the cases that the tests lack

**Source:** the review of the merge `0bc81d44` (T-1560, T-1561, PodUtils/podvm#695), the findings P3.
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

1. `ns_lock.rs`: the child does not try the ask and the answer again at
   `EINTR`; the answer of the parent can raise SIGPIPE where the child
   ended after its ask.
2. `ns_lock::serve` names the child by its pid under the `/proc` of the
   caller, and does not check that this proc is of the PID namespace of
   the caller.
3. The lock goes by the effective uid, not by a capability: a caller with
   an effective uid that is not 0, `CAP_SYS_ADMIN` and an ambient set gives
   the payload that capability with no lock.
4. `ns_root.rs`: the bind of the root is recursive and the read-only
   remount is not, so a mount under the tree stays writable.
5. `/dev` of a read-only root is checked by path (T-1639 removes it).
6. The tests have no case for a subordinate range, for the fallback, or
   for a limit as root on the namespace rung.

## Premise

- Read: `ns_lock.rs`, `ns_root.rs`, `ns_proc_bind::host_proc`, the
  kernel's `cap_bprm_creds_from_file` (the ambient set crosses `execve`
  for a uid that is not 0).

## Approach

1. Try the write of the ask and the read of the answer again at `EINTR`;
   the parent blocks SIGPIPE in its thread for its answer, and takes a
   pending one back.
2. `serve` checks that `/proc` is a proc of the PID namespace of the
   caller (`/proc/self` names its pid) before it writes; else the answer
   is a refusal.
3. The child of each entry of the namespace rung clears the ambient set
   before the exec.
4. The bind of the root is not recursive for a read-only root.
5. Cases of `tests/locked.rs`: the lock with a subordinate range (as
   root: uid 0 of a user namespace of 65536 ids), the fallback (T-1637),
   a limit as host root (T-1638), and a caller of uid 65534 with
   `CAP_SYS_ADMIN` in its ambient set.

## Prove

```sh
cargo test -p pod-enter --all-features --test locked
cargo test -p pod-enter --all-features ns_lock
sh scripts/ci/root-enter-confine-tests.sh
```

## Done

2026-11-27, commits `e99942b6` (the code), `395815e3` (the plants) and `57b52808` (the docs) of the branch `enter-sec2`.

- `ns_lock.rs`: `retry` at `EINTR` of the ask and the answer;
  `answer_with_no_sigpipe` blocks SIGPIPE in the thread and takes a
  pending one back from a signalfd; `serve` writes no map where
  `/proc/self` does not name its pid (`NS_LOCK_PROC_STEP` 72).
  `launch.rs`: `ambient_clear` before the exec on each entry of the rung.
  `ns_root.rs`: the bind of a read-only root is not recursive. The `/dev`
  checked by path: removed by T-1639. `pod-hostprobe`: `EPIPE`, `ENOSPC`,
  `SIGPIPE`, `SIGSTOP`, `SIGCONT`, `SYS_RT_SIGACTION`. `pod-testkit`:
  `nobody::again_as_root_of_a_range`, `again_with_ambient`,
  `again_in_a_pid_namespace`.
- Tests: `ns_lock::tests::a_call_runs_again_after_eintr`,
  `ns_lock::tests::an_answer_to_a_child_that_ended_raises_no_sigpipe`
  (the child ended by SIGPIPE, status 0xd, on the old code); in
  `tests/locked.rs` the paths "uid 0 of a user namespace of a range of
  ids" (each case, a subordinate range), "uid 65534 with CAP_SYS_ADMIN in
  its ambient set" (`more::ambient`: `remount:/ro` gave 0 on the old
  code), "host root in a PID namespace over the host's proc"
  (`more::foreign_proc`: the old code wrote `/proc/2/uid_map` of the host
  and gave another refusal), and `more::mount_under_the_tree`
  (`write:/sub/made` gave 0 on the old code). Each with its plant
  (`enter-t1641-*`), caught here.
- Behaviour for podvm and podrunner: a caller with an ambient capability
  does not pass it to a payload on the namespace rung.

# T-1652: `pod-enter`: `ns_user::tests::a_join_and_the_entry_with_no_chroot_take_no_nested_namespace` fails on the runners of GitHub and in each emulated nightly job

**Source:** `ci` 46000837884 at `04c5d29d` (2026-11-27, job `test`; the gates of #274); `nightly.yml` 46411305575 at `04c5d29d` (2026-11-30, the jobs `cross`).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The test fails in the job `test` of `ci` (x86_64) and in each job `cross`
of the nightly that ran its tests (arm64, arm, armv7, i686, ppc64le,
loong64). The line of each failure:

```text
panicked at crates/pod-enter/src/ns_user/tests.rs:145:5:
assertion failed: e.is_some_and(|e| e.contains("the kernel maps no id 4294967295"))
```

The test is new in `v0.87.0` (T-1560, T-1561). The red gate stops the
release `v0.87.0`.

## Premise

- Read: the logs of the job `test` of `ci` 46000837884 and of the jobs
  `cross` of `nightly.yml` 46411305575.
- The request #274 says that the test passed on the host of the session
  (6801 passed, 0 failed).
- Not measured: the error text that the runner gives in place of the
  expected text; whether the runner maps an id that the host of the
  session does not.

## Approach

1. Print the error text of the join on a runner (a dispatch of `ci`, or a
   temporary `eprintln!` in the test that a commit removes after).
2. When the code is right and the runner differs, make the test take each
   refusal that the kernel can give at that step, with its words. When
   the code is wrong, fix it and keep the test.
3. Name the cause in `## Done`, and the run of `ci` that passes.

## Prove

```sh
cargo test -p pod-enter --all-features --lib ns_user::tests
```

## Done

2026-12-02. Commits `245bb70` (the fix and the tests) and `c57d369` (the
patch of the plant `enter-t1560-no-lock` on the new context).

- Cause: `ns_lock::nested_for` returned `Ok(None)` for a caller whose
  effective uid is not 0 before it read the ids of the plan. The runners
  and the emulated nightly jobs run the tests as a user that is not root
  (uid 1001); the host of the session ran them as root. Reproduced on the
  host of the session as uid 65534 (`setpriv`), and on a Debian 13 machine
  as uid 1000 (the lead).
- Fix: the ids that the kernel cannot map are refused before the read of
  the effective uid, for each caller. The test
  `a_join_and_the_entry_with_no_chroot_take_no_nested_namespace` stays as
  it is.
- Result: `cargo test -p pod-enter --all-features --lib ns_user::tests`
  gives 9 passed; the whole lib suite gives 297 passed, 0 failed, as root
  and as uid 65534.
- Not verified: the runner itself. The run of `ci` follows the push.

# T-1653: `pod-enter`: `userland::runpath::tests::the_platform_of_glibc_follows_its_rule` gives no platform on the x86_64 runner and the arm64 nightly job

**Source:** `ci` 46000837884 at `04c5d29d` (2026-11-27, job `test`; the gates of #274); `nightly.yml` 46411305575 at `04c5d29d` (2026-11-30, the jobs `cross`), job `cross (aarch64-unknown-linux-musl, arm64)`.
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The test fails in the job `test` of `ci` (x86_64) and in the arm64 job
`cross` of the nightly. The other `cross` jobs do not fail on it. The
lines:

```text
panicked at crates/pod-enter/src/userland/runpath/tests.rs:186:9:
assertion `left == right` failed
  left: None
 right: Some("x86_64")
```

The arm64 job gives `Some("aarch64")` on the right. The test is new in
`v0.87.0`. The red gate stops the release `v0.87.0`.

## Premise

- Read: the logs of the two jobs.
- The request #274 says that the test passed on the host of the session.
- Not measured: the input that the test reads on a runner (the host's
  loader or its files); why the code gives `None` there.

## Approach

1. Read the test and the function that it calls; find each fact of the
   host that the result needs.
2. When the test reads the host, give it a fixed input. When the code
   reads the host wrong, fix it and keep the test.
3. Name the cause in `## Done`, and the run of `ci` that passes.

## Prove

```sh
cargo test -p pod-enter --all-features --lib userland::runpath::tests
```

## Done

2026-12-02. Commit `245bb70`.

- Cause: not glibc. The test
  `ns_join::tests::a_join_of_this_process_enters_no_owner_first` called
  `Join::enter` in the test process, and `enter` makes its process not
  dumpable. The files of `/proc/self` then belong to root, and
  `at_platform` could not open `/proc/self/auxv` and `/proc/self/mem` as
  a user that is not root. A filter on `userland::runpath::tests` alone
  does not run the join test, so it passed. Reproduced as uid 65534 here
  and as uid 1000 on a Debian 13 machine (the lead): the two tests alone
  with `--test-threads=1` give the failure. The same cause failed
  `the_tokens_agree_with_the_loader_of_the_host` on that machine.
- Fix: the test of the join calls `enter` in a forked child, and checks
  that the test process stays dumpable. `at_platform` reads
  `AT_PLATFORM` with `getauxval(3)`, with no file of `/proc`: an entry
  that is not dumpable gets its platform, and under qemu-user the string
  is the one of the guest.
- Result: `cargo test -p pod-enter --all-features --lib
  userland::runpath::tests` gives 9 passed; the platform test passes as
  uid 65534 in a process that is not dumpable.
- Not verified: the runner itself, and the arm64 job under qemu-user (no
  emulator in this session). The run of `ci` and the next nightly follow
  the push.

# T-1654: `pod-enter`: `ns_tmpfs::tests::an_entry_that_cannot_mount_refuses_a_tmpfs_by_name` unwraps `Errno(38)` in the emulated nightly jobs

**Source:** `nightly.yml` 46411305575 at `04c5d29d` (2026-11-30, the jobs `cross`).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The test fails in the nightly jobs `cross` of arm64, arm, armv7, ppc64le
and loong64. The i686 job and the job `test` of `ci` pass it. The lines:

```text
panicked at crates/pod-enter/src/ns_tmpfs/tests.rs:185:85:
called `Result::unwrap()` on an `Err` value: Errno(38)
panicked at crates/pod-enter/src/ns_tmpfs/tests.rs:189:10:
called `Result::unwrap()` on an `Err` value: Any { .. }
```

Errno 38 is `ENOSYS`: the emulator does not give a system call that the
test needs before it gets to the refusal.

## Premise

- Read: the logs of the five jobs.
- Not measured: the system call that gives `ENOSYS`; whether the code of
  the crate (not the test) needs it.

## Approach

1. Find the call at `crates/pod-enter/src/ns_tmpfs/tests.rs` that gives
   `ENOSYS` under the emulator.
2. When it is a step of the test, skip the test with a line where the
   call gives `ENOSYS` (as the emulated nightly jobs do for other calls,
   the ruling "Emulated nightly jobs"). When the code needs it, the entry
   gives a refusal with words, and the test takes that refusal.

## Prove

```sh
cargo test -p pod-enter --all-features --lib ns_tmpfs::tests
```

## Done

2026-12-02. Commit `c8b9de7`.

- The call: `sys::seccomp_set_filter` at `ns_tmpfs/tests.rs:185` (the
  second `unwrap` of the line, column 85). qemu-user gives `ENOSYS` to
  `seccomp(2)`. It is a step of the test, not of the code of the crate.
- The test skips the half with the filter with a line where the call gives
  `ENOSYS` and `pod_testkit::host::emulated()` is true. The job `test` of
  `ci` runs the same half on a kernel (the ruling "Emulated nightly
  jobs"). The half of the chroot rung runs in each job.
- Tests: `cargo test -p pod-enter --all-features --lib ns_tmpfs::tests`: 5
  passed on x86_64. Not verified: a run in an emulated nightly job.

# T-1656: `plants.yml`: the plants `enter-pipe-on-a-passed-number` and `enter-pass-onto-the-root` are not caught on the runner

**Source:** `plants` 46000848806 at `04c5d29d` (2026-11-27, job `plants (shard 3 of 6)`; beside the gates of #274).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The shard 3 of `plants` gives:

```text
MISSED enter-pass-onto-the-root (T-108): exit 0, and the output has no match of: fchdir onto the rootfs descriptor failed with ENOTDIR
MISSED enter-pipe-on-a-passed-number (T-108): exit 0, and the output has no match of: test a_passed_descriptor_takes_the_place_of_no_pipe \.\.\. FAILED
plant-each: 200 caught, 2 missed or stale
```

With each patch on, `cargo test -p pod-enter --all-features --test
confine` gives "17 passed; 0 failed". The two plants keep the fixes of
T-108 (a passed descriptor on the number of the readiness pipe or of the
root).

## Premise

- Read: the log of the shard 3; `scripts/plants/enter-pipe-on-a-passed-number.plant`.
- The request #274 says that `plant-each.sh --apply` gave 0 stale on the
  host of the session.
- Not measured: whether the two tests of `crates/pod-enter/tests/confine.rs`
  skip on the runner (they can need a rung that the runner does not give).

## Approach

1. Read the output of the two tests on a runner with the patch on: a
   skip line or a pass.
2. When the test skips on the runner, make the test reach the step on a
   runner, or move the plant to a job that has the rung. When the test
   passes with the patch, make the test fail on the patched code.
3. A plant that a run misses once with no change of its crate runs its
   test five times in its `.plant`.

## Prove

```sh
sh scripts/plant-each.sh --apply
```

## Done

2026-12-02. Commit `245bb70`.

- Cause: not a skip of the runner. Since `limits::raise_hard` (T-1638),
  the child raises a hard limit first, before the passes and the root
  change. The test `a_passed_descriptor_takes_the_place_of_no_pipe` set a
  hard limit over the one of the caller, so the child failed at the
  raise, with the same words, before either planted step. Each host
  misses the two plants: the test has no skip on that path. At `fef697f`
  the host of the session (root) gives "0 caught, 2 missed or stale".
- Fix: the test sets a soft limit over the hard one. The child refuses it
  with `EINVAL` in `limits::apply`, after the passes and the root change.
  The pass onto the number of the root takes a descriptor of `/dev/null`,
  not descriptor 0 of the caller, which can be closed. The test has no
  branch for root and no skip. T-1710 gives the raise its own step.
- Result: `sh scripts/plant-each.sh --apply` gives 0 stale;
  `sh scripts/plant-each.sh enter-pipe-on-a-passed-number
  enter-pass-onto-the-root` gives 2 caught; `--test confine` gives 17
  passed as root and as uid 65534.
- Not verified: the runner itself. The run of `plants` follows the push.

# T-1672: `pod-guest`: the closure of the modules of a driver list from the text of `modules.dep` and `modules.builtin`, with compressed modules (PodUtils/podvm#697)

**Source:** PodUtils/podvm#697 (COORD-269 of podvm, for PodUtils/podvm@T-1994 part 2; author of the team).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm boots a machine guest with the kernel of its image and needs the
closure of a driver list (virtio_pci, virtio_blk, ext4, overlay, 9p,
virtio_net, virtio_console, crc32c_generic) from the image's
`/lib/modules/RELEASE`. `pod_guest::modloop::modules` (`v0.86.0`) gives a
closure only for a squashfs modloop, so podvm keeps a second copy. The
ask: a closure over a module tree: input the text of `modules.dep`, of
`modules.builtin` (optional), of the kernel config (optional, `=y`) and a
driver list; output the module paths to load (dependencies first), the
built-in drivers, and each missing driver with what needs it and its
config symbol. A reader that gives the bytes of a module of `.ko`,
`.ko.gz`, `.ko.xz` or `.ko.zst`, decompressed within a bound. A table
test: built in, a module, a missing driver, each suffix, a loop in
`modules.dep`. podvm then drops its copy.

## Premise

- Read: the body of PodUtils/podvm#697; `crates/pod-guest/src/modloop.rs`
  exists.
- Not read: podvm's `engine::closure`.

## Approach

Move the closure of `modloop` to a function over the texts, so that the
modloop and a tree on a file system use one closure. Add the reader of
the four suffixes (the bounded decompressors that the crate has, else
`pod-gzip` and the others). Answer PodUtils/podvm#697 with the tag.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Done

2026-12-02. Commit `bbf3bc0` (the code, the tests and the plant) and the
commit of this record.

- `pod_guest::modloop::closure(dep, builtin, config, &wants)` and
  `Tree::parse(dep, builtin, config)` with `Tree::closure`, `have`,
  `config`: `Closure { load, builtin, missing }`, each `Load { name,
  path }` in load order, each `Missing { name, by, symbol, config }` (it
  shows as `ext4 (CONFIG_EXT4_FS is not set) for the root disk`).
  `Want::need`, `Want::optional`, `Want::with_symbol`, `symbol(name)` (the
  config symbols of the drivers of podvm and their dependencies). A
  driver is built in by `modules.builtin` or by `=y`.
- The modloop takes its set by the same `Tree` (`modloop/table.rs` holds
  the one parser of `modules.dep` and the walk). The text of a
  `modloop::Fault` starts with `modules: ` (call C1039).
- `read_module(path)`, `read_module_within(path, max)` and
  `decompress(name, raw, max)`: `.ko`, `.ko.gz`, `.ko.xz` (crc32 and
  crc64), `.ko.zst`, at most `MAX_MODULE` (64 MiB) in the file and
  decompressed; `Fault::Module` and `Fault::ModuleTooLarge`.
- Tests: `modloop::tests_tree` (10 tests: the table of built in, a module
  of each suffix, missing with its symbol and config, a shared
  dependency once, optional, a symbol of the caller, a loop, a path out
  of the release, the read of each suffix, the ceilings, a module that
  does not decompress). Plant `guest-t1672-config-y-not-built-in`
  (caught). `cargo test -p pod-guest --all-features`: 228 passed.
- The plant `guest-modloop-dependency-not-followed` (T-206) follows the
  walk to `modloop/table.rs` (caught).
- Not done here: podvm's `Drivers::base` (the console checks) stays in
  podvm; it reads `Tree::config` and `Tree::have`.

# T-1674: `pod-enter` and `pod-supervise`: the argv and the environment of the payload as bytes, so that a word that is not UTF-8 reaches `execve` (PodUtils/podvm#701)

**Source:** PodUtils/podvm#701 (COORD-271 of podvm; author of the team).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

docker gives each word of the payload to `execve` as bytes. podvm cannot:
`pod_enter::Plan` keeps `argv` and `env` as `Vec<String>`, `launch` makes
each C string from that text, and `pod-supervise` keeps argv and env as
text in its JSON record. The ask: (1) `Plan::argv`, `Plan::env`,
`Plan::argv_for` and `Plan::env_for` take bytes (`Vec<OsString>` or
`Vec<Vec<u8>>`), and `launch` makes each C string from the bytes; a word
with a NUL byte stays a refusal with one line. (2) `pod-supervise` keeps
argv and env in an encoding that keeps each byte (base64 for a word that
is not UTF-8, or an array of numbers), and gives back the same bytes.

## Premise

- Read: the body of PodUtils/podvm#701.
- Not read: `crates/pod-enter/src/plan.rs`; the record of
  `crates/pod-supervise/src/table.rs`.

## Approach

1. Change the types of `Plan` and `launch`, with a test of a word that is
   not UTF-8 through each rung that a host can run.
2. Change the record of `pod-supervise` with a test that a word goes in
   and comes back with the same bytes. Answer PodUtils/podvm#701 with the
   tag (a breaking change of the API).

## Prove

```sh
cargo test -p pod-enter -p pod-supervise --all-features
```

## Done

2026-12-02. Commits `a8ae74b` (the code and the tests), the two commits
of the plants, and the commit of this record.

- `pod_enter::Plan::argv` and `Plan::env` are `Vec<OsString>`.
  `argv_for` and `env_for` take slices of any `AsRef<OsStr>` (the image
  gives text, the caller bytes); `launch` makes each C string from the
  bytes (`launch::c_words`), and a word with a NUL byte is a refusal with
  one line. The rest of the path of a word follows: `program_candidates`
  (bytes), `spawn_userland` / `run_userland`, `loader_argv_for`,
  `host_env`, `check_exec_argv` / `check_exec_guest`, `set_active_mode`,
  `path_from` and the device variables. A guest path that is not UTF-8 does
  not resolve through the table of the run (its paths are text), and
  `path_from` leaves out such a directory of `PATH`: the program of the
  ladder and of the entry with no chroot stays a UTF-8 name, and the
  chroot rungs try each candidate with its bytes.
- `pod_supervise::table::Container::argv` and `env` keep each word: text
  as a JSON string, another word as an array of its bytes
  (`table/words.rs`); a record of `v0.87.0` reads with no change.
- Tests: `tests/confine.rs` `a_word_that_is_not_utf8_reaches_the_payload`
  (the entry with no chroot, the chroot sequence and the namespace rung,
  each run here) and `a_word_with_a_nul_byte_is_refused`; `plan::tests`,
  `userland::tests`; `pod-supervise`
  `table::tests::a_word_that_is_not_utf8_comes_back_with_the_same_bytes`.
  Plants `enter-t1674-words-made-lossy` and
  `supervise-t1674-record-words-lossy` (caught); three plants of `launch.rs`
  and `confine/program.rs` follow the changed code (caught).

# T-1675: A shared crate for docker's `--format` templates, a bounded part of Go's text/template (PodUtils/podvm#703)

**Source:** PodUtils/podvm#703 (COORD-272 of podvm, rule 2a; author of the team).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The ask: take podvm's template engine (PodUtils/podvm:crates/podvm/src/format/ at
podvm `2497a26`; it depends only on `serde_json`) as a shared crate (for
example `pod-gotmpl`). The language: fields with dots, `.`, string and
integer literals, `( )`, pipes, `range ... end`, the trim markers and
comments; the functions `json`, `index`, `join`, `upper`, `lower`, `len`,
`println`; `if`, `with`, `else`, variables and other functions are
refused by name with one line. The `table` prefix with docker's header
and the alignment of docker's tabwriter (at least 10 wide, 3 spaces of
padding). Each refusal is one line (for example `in {{index .Config.Cmd
9}}: the index 9 is out of range: the list has 2`). The bounds: 64 KiB of
template, 16 levels, 16 MiB of output, 1,000,000 steps; no input panics
or loops. The tests: about 55 templates, and one table of the alignment.
`if` and `with` go next into the shared crate.

## Premise

- Read: the body of PodUtils/podvm#703.
- Not read: the code of podvm's module.

## Approach

Import the module by the procedure for one crate (`docs/design.md`),
with its `SOURCES` block, its tests and a fuzz target. Answer
PodUtils/podvm#703 with the tag.

## Prove

```sh
cargo todo check
```

## Done

2026-12-02. Commits `aec4db7` (the import of
`PodUtils/podvm:crates/podvm/src/format.rs` and
`PodUtils/podvm:crates/podvm/src/format/` at `2497a26`, with `SOURCES`), `dc52c06` (the
adaptation), `dc60794` (the plants), `69f7fa6` (the README, the row of
`docs/design.md`, the static probes) and the commit of this record.

- The new crate `pod-gotmpl` (the name is reserved on crates.io): the
  language, the `table` prefix and the bounds of the ask, over
  `serde_json` and `pod-core` with no default feature. The API keeps
  podvm's names; `check_with_documents` is gone, `render` and
  `render_typed` are public (call C1065).
- Fixed in the import (podvm's module has each defect): a letter that is
  not ASCII (`{{é}}`) made the lexer stop with no progress and fill the
  memory; the value of one function had no bound (a pipeline of `json`
  doubles a text at each step, and `len` consumes it); the line of
  `println` had no bound before its join; the aligned table had no bound
  (one wide cell pads each line of its block) and took a square of the
  lines and the columns; a chain of fields read each prefix again; a
  refusal held the new line of its action or the control characters of a
  key. Each refusal is one line through `pod_core::text::one_line`.
- Tests: `cargo test -p pod-gotmpl --all-features`, 10 tests and 1 doc
  test pass: podvm's two tables (57 templates, the alignment) with their
  names, and `src/tests_bounds.rs` (each bound, the lexer, the one line, 20,000
  generated templates; a run of 3,000,000 found the lexer and the line).
  Plants `gotmpl-value-unbounded`, `gotmpl-table-unbounded`,
  `gotmpl-refusal-lines`: caught. A plant of the bound of `println` is
  missed by the test (the bound of the value refuses the line after it),
  so no plant guards that bound; it bounds the memory only. `check-sources.py`
  against podvm `main`: 0 changes. `check-probe.py`, `check-design-paths.py`,
  `check-crates-io-names.py`, `codegraph.py dups`: pass.
- Not done here: the fuzz target in `fuzz/` (T-1910), the borrow of the
  values in the evaluator (T-1911), `if`, `with` and `else` (T-1912).

# T-1676: `pod-guest`: take podvm's ext4 writer of a root disk from an image tree (PodUtils/podvm#705, ask 1)

**Source:** PodUtils/podvm#705 (COORD-273 of podvm, rule 2a; author of the team), ask 1.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The ask: take podvm's ext4 writer (PodUtils/podvm@T-1994:
PodUtils/podvm:crates/podvm/src/machine/guest/disk.rs and
PodUtils/podvm:crates/podvm/src/machine/guest/disk/ at podvm `f609146`) into
`pod-guest`, so that podvm and a sibling (podrunner's hosted snapshot)
use one copy. It writes an ext4 root from an extracted image tree with
no root and no tool of the host: the owners, modes, links, devices and
`security.capability` xattrs of the tree, a label and a free space of
the caller (`image::plan_with`), and files that the caller adds
(`Tree::put`). Its tests check the image with `e2fsck -fn` and `debugfs`
where the host has them.

## Premise

- Read: the body of PodUtils/podvm#705. `crates/pod-guest/src/ext4.rs`
  holds a copy of an earlier form of that writer (T-1500).
- Not read: the code at podvm `f609146`.

## Approach

Compare podvm's writer with `crates/pod-guest/src/ext4.rs`; take the
difference by the procedure for one crate, with the tests. T-1658 reads
the same files for `upstream.yml`. Answer PodUtils/podvm#705 with the
tag.

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Done

2026-12-02. Commit `276a0f8` (the code, the tests, `SOURCES` and the
plant) and the commit of this record.

- `pod_guest::ext4::tree` (`Tree`, `Node`, `Kind`, `Attr`, `Meant`,
  `Tree::walk(rootfs, &meant)`, `Tree::put`, `of_image`) and
  `pod_guest::ext4::image` (`Plan`, `plan`, `plan_with`, `write`) from
  podvm `f609146` (`disk/tree.rs`, `image.rs`, `inode.rs`), fit to the
  crate: `ext4::Names`, `Counts`, `write_heads`, `Layout::fit` and
  `bitmap` of the crate, each error a `Failure`. The walk takes `Meant`
  from the caller, not the sidecar (call C1040; T-1810), and reads the
  attributes on the tree with `pod_extract::xattr::of_path`.
- Tests: `ext4::tests_image` (7 tests): each kind of file and each
  attribute through `debugfs` and `e2fsck -fn`; the walk with the owners
  and the attributes of the image; one tree gives the same bytes twice;
  the refusals of the plan; the extents of each count of runs; `put` and
  a spare of `plan_with` through `debugfs` and `e2fsck`; a file that
  changed after the walk. Plant `guest-t1676-unset-attributes-dropped`
  (caught). `scripts/check-sources.py` against podvm `main`: 0 changes.
- Not taken: `disk/root.rs` (the cache of a root disk by digest),
  `disk.rs` and `guest.rs` stay in podvm.

# T-1677: `pod-guest`: take podvm's qcow2 writer of a raw disk (PodUtils/podvm#705, ask 2)

**Source:** PodUtils/podvm#705 (COORD-273 of podvm, rule 2a; author of the team), ask 2.
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask: take podvm's qcow2 writer (PodUtils/podvm@T-1998:
PodUtils/podvm:crates/podvm/src/incus/vm/qcow2.rs) into `pod-guest`. It writes a raw
disk as qcow2 version 3 (incusd takes only qcow2 for a VM image). Its
test reads the image back and compares the bytes and the reference
counts, and runs `qemu-img check` and `qemu-img compare` where the host
has `qemu-img`.

## Premise

- Read: the body of PodUtils/podvm#705.
- Not read: the code of the writer.

## Approach

Import the file by the procedure for one crate, with its test and a
`SOURCES` block. Answer PodUtils/podvm#705 with the tag (with T-1676).

## Prove

```sh
cargo test -p pod-guest --all-features
```

## Done

2026-12-02. Commit `034d762` (the code, the tests, `SOURCES` and the
plant) and the commit of this record.

- `pod_guest::qcow2` (`write`, `Layout`, `used_clusters`, `CLUSTER`,
  `CLUSTER_BITS`, `L2_ENTRIES`, `REFS_PER_BLOCK`, `COPIED`) from podvm
  `f609146` (`incus/vm/qcow2.rs`). `write` gives a `Failure`; `SEEK_DATA`
  and `SEEK_HOLE` go through `rustix` (call C1040).
- Tests: `qcow2::tests` (3 tests): the reader of the test gives the
  bytes back and checks each reference count; `qemu-img check` and
  `qemu-img compare` (qemu-utils 8.2.2) found no fault; a disk of zeros;
  a bad size; the counts past one block. Plant
  `guest-t1677-data-clusters-not-counted` (caught).

# T-1678: `pod-hostprobe`: the census names the paths of a test fixture in the lines of `probe` and `doctor` (PodUtils/podvm#708)

**Source:** PodUtils/podvm#708 (COORD-274 of podvm; author of the team).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`p_write_squash` of `crates/pod-hostprobe/src/probes/census.rs` prints the
paths of a test fixture, `/workspace/.fixtures/squash-probe` and
`/tmp/squash-probe`, in the lines that `podvm probe` and `podvm doctor`
show. A user has no such fixture. The ask: the caller gives the candidate
paths, or the skip line names no fixture path (for example "no squashfs
image to probe").

## Premise

- Read: the body of PodUtils/podvm#708; `crates/pod-hostprobe/src/probes/census.rs`
  holds the constant `CANDIDATES` with the two paths.

## Approach

Make the skip line name no path, and let a test give its own candidates.
A test that fails on the code before the fix: the skip line holds no
`squash-probe`. Answer PodUtils/podvm#708 with the tag.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
```

## Done

2026-12-02. Commit `036a0d8` (the code and the test), `bccd480` (the
plant, the release notes) and the commit of this record.

- `probes/census.rs`: `p_write_squash` is `write_squash(&SQUASH_FIXTURES)`.
  The skip line is "no directory of an unmapped owner to write into": it
  names no path. A row that found a fixture still says "wrote into DIR"
  (a directory that the user staged). The probe body runs in a re-executed
  child (`fn() -> Outcome`), so the caller cannot give the candidates
  through the API with no channel to the child; a test gives its own
  candidates to `write_squash`.
- Test: `probes::tests::the_root_squash_row_names_no_fixture_path_in_its_skip`
  (a missing candidate is not in the skip line; with no fixture on the
  host, `p_write_squash` names no `squash-probe`; a temp directory is
  written and left empty). Plant `hostprobe-t1678-skip-names-the-fixture`
  is caught.
- `cargo test -p pod-hostprobe --all-features`: 206 unit tests and the
  test targets pass (`userns_leg` skips as root). Clippy and fmt are clean.

# T-1679: `pod-supervise`: a list of the containers that needs no lock, so that `ps -a` works on a read-only store (PodUtils/podvm#709)

**Source:** PodUtils/podvm#709 (COORD-275 of podvm; author of the team).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

On a store that the caller cannot write (mode 555, or a read-only bind
mount), `podvm images` exits 0 but `podvm ps -a` exits 125: the list of
the table of containers takes the lock of the table, and the open of the
lock file gives `EROFS` or `EACCES`. The ask: a read of the table with no
lock where the lock file cannot be opened for a write; it gives each
record that parses (a record in the middle of a write is skipped or read
again). A write keeps its lock.

## Premise

- Read: the body of PodUtils/podvm#709.
- Not read: the list of `crates/pod-supervise/src/table.rs`.

## Approach

Give the list a read with no lock when the open of the lock gives
`EROFS` or `EACCES`, with a test on a directory of mode 555. Answer
PodUtils/podvm#709 with the tag.

## Prove

```sh
cargo test -p pod-supervise --all-features
```

## Done

2026-12-02. Commit `b9b061b` (the code and the tests), `bccd480` (the
plant, the README, the release notes) and the commit of this record.

- `table::reconcile` (in `src/table/reconcile.rs`): where the open of the
  lock of the table gives `EROFS` or `EACCES` (`lock::is_read_only`), it
  reads the table with no lock and writes nothing. The lock of each
  running container is probed with `Lock::try_exclusive_existing` (a
  read-only open that makes no file) where the normal open is refused, so
  a gone launcher reads `Dead` or its end in the answer. `list`, `get` and
  `matching` take this path, so `podvm ps -a` works on a read-only store.
- Each reconcile writes only a change (a store of mode 0555 that holds a
  lock file fails at the rename, not at the lock). `end_note::take` became
  `end_note::read` and `end_note::remove`: the note goes only after the
  table that holds its end is on disk. Call C1054.
- Tests: `table::tests::a_store_that_the_caller_cannot_write_lists_with_no_lock`
  (a store of mode 0555 with no lock file, or, for root, a table lock on
  sysfs, which refuses each create; it fails on the code before the fix
  with "opening the lock ...: EACCES"), run as root and as uid 65534;
  `a_reconcile_that_changes_nothing_writes_nothing`;
  `lock::tests::the_read_only_probe_sees_a_holder_and_makes_no_file`.
  Plant `supervise-t1679-read-only-store-locked` is caught.
- `cargo test -p pod-supervise --all-features`: 49 unit tests, the
  lifecycle (10 steps), tree (8), foreground (8) and sweep pass. Clippy
  and fmt are clean.
- Not verified: a read-only bind mount (`EROFS`); the test reaches the
  same branch with `EACCES`.

# T-1730: `pod-hostprobe`: `binfmt::find_for_header` in a named directory, and `machine_for` tells ppc64 from ppc64le (PodUtils/podvm#719, ask 1)

**Source:** PodUtils/podvm#719 (COORD-278 of podvm, ask 1; author of the team).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm registers a static qemu-user in binfmt_misc of its own user
namespace for a foreign image. The child that does it has no binfmt_misc
mount in its `/proc`, so podvm reads the registrations of the host
through a descriptor of a named directory. `pod-hostprobe` reads
`BINFMT_DIR` alone. `machine_for` gives 21 for ppc64 and for ppc64le, so
`support_for` takes a ppc64le registration for a ppc64 image.

## Premise

- Read: PodUtils/podvm#719 and its patch against `v0.86.0`;
  `crates/pod-hostprobe/src/binfmt.rs` (`machine_for`, `registrations`).
- Not measured: the patch on `main`.

## Approach

1. `binfmt::find_for_header(dir, head)`: the registrations of `dir`
   whose magic and mask match the first bytes of a file, by the rule of
   the kernel (`head[i] & mask[i] == magic[i]`).
2. `machine_for` and `support_for` tell the two byte orders of ppc64
   apart (class and byte order with the machine).
3. Tests from the table tests of podvm; a test that a ppc64le
   registration does not serve a ppc64 image.

## Prove

```sh
cargo test -p pod-hostprobe --all-features binfmt
```

## Done

2026-12-02. Commit `c8b9de7` (the code and the tests) and the commit of
the plants and this record.

- `pod_hostprobe::binfmt`: `registrations_in(dir)` and
  `find_for_header(dir, head)` (the first enabled registration that
  selects `head`, and the count of the enabled ones), one parser for
  `registrations()` too. `Registration` holds `offset`, `magic` and `mask`;
  `Registration::selects(head)` is the rule of the kernel
  (`head[offset + i] & mask[i] == magic[i] & mask[i]`; a byte past `head`
  matches only where the mask frees it). `elf_header(machine, class64,
  big_endian)` and `SELF_HEADER`.
- The defect: `Registration::machine` read each magic as little endian,
  so a ppc64 registration gave `0x1500`; `support_for` compared machine
  numbers, so a ppc64le registration (21) served a ppc64 image (21). The
  machine is now read in the byte order of the magic, and `support_for`
  (and `interp::detect`) match the whole header, not the number.
- `machine_for` left pod-hostprobe: its one caller was `pod-enter`, whose
  `machine_for` now reads the table of T-1731 (one table). The Approach
  said "`machine_for` tells the two apart": a machine number cannot (both
  are 21), so the header match does it.
- Tests: `cargo test -p pod-hostprobe --all-features --lib binfmt`: 7
  passed (`a_ppc64le_registration_does_not_serve_a_ppc64_image`,
  `a_registration_reads_its_machine_in_its_own_byte_order`,
  `a_named_directory_gives_its_registrations_in_the_order_of_the_names`, ...);
  `pod-enter` `binfmt::tests::a_named_directory_serves_the_architecture_whose_header_it_selects`.
  Plants `hostprobe-t1730-machine-read-little-endian` and
  `enter-t1730-support-by-the-machine-number`.

# T-1731: `pod-enter`: `binfmt::arch` (one table of the foreign architectures) and `binfmt::register` in a user namespace of the caller (PodUtils/podvm#719, ask 2)

**Source:** PodUtils/podvm#719 (COORD-278 of podvm, ask 2; author of the team).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm keeps a local copy of the table of the architectures of a foreign
image (OCI name, qemu name, `e_machine`, class, byte order, and the
magic and the mask of qemu 8.2.2) and of the registration in a
binfmt_misc instance of its own user namespace (Linux 6.7 and later)
until a tag of podcrates has them (`crossarch.rs` of the crate `podvm` of PodUtils/podvm).

## Premise

- Read: PodUtils/podvm#719 and its patch against `v0.86.0`.
- Not measured: the patch on `main`; the registration on a host of CI.

## Approach

1. Take the patch of PodUtils/podvm#719 for `crates/pod-enter/src/binfmt/`
   on `main`, with the table tests of podvm.
2. `binfmt::register`: mount the instance, register with flags `POF`,
   read the registration back, and refuse the initial user namespace with
   words.
3. A test of each row of the table against its own class, byte order and
   machine; a test of `register` that skips with a line where the host
   gives no user namespace.

## Prove

```sh
cargo test -p pod-enter --all-features --lib binfmt
```

## Done

2026-12-02. Commit `c8b9de7` (the code and the tests) and the commit of
the plants and this record.

- `pod_enter::binfmt::arch`: `Arch`, `ARCHES` (9 rows: amd64, 386, arm64,
  arm, riscv64, loong64, ppc64le, ppc64, s390x), `by_name`, `machine_for`,
  `Arch::selects`, `Arch::register_line`, `MAX_LINE`. The magic is
  `elf_header` of the row, so it cannot drift from the machine, the class
  and the byte order; the masks are the ones of qemu 8.2.2.
  `register_line` also refuses the names `.` and `..` and flags other than
  `P`, `O`, `C` and `F`.
- `pod_enter::binfmt::register`: `register(arch, interpreter, prefix,
  made)`, `own_namespace(made)` (with `pod_hostprobe::userns::is_initial_map`,
  not a second copy), `Prepared` (the paths and the line before a fork;
  `apply` does system calls alone, for T-1732), `Step`, `FLAGS` (`POF`).
  Changes against the patch of PodUtils/podvm#719: the mount is always
  made (with no check of an existing `register`): a copied mount namespace
  shows the host's instance there, and a root caller whose user namespace
  maps 0 to 0 could write to it. Measured on Linux 6.18: a second mount of
  the same instance on the same path gives `EBUSY`, which `apply` takes as
  "the instance of this user namespace is there". The read back also
  checks the interpreter. The mount goes through `pod_hostprobe::sys::mount`
  (the `flags` of the C `mount` is 32 bits on a 32-bit target).
- `binfmt::support_in(dir, arch, host_arch)`; `support_for` calls it with
  `BINFMT_DIR`.
- Tests: `cargo test -p pod-enter --all-features --lib binfmt`: 11 passed
  (the table tests of podvm: each row against the text of qemu, its class,
  byte order and machine, and no other row; the line; the read back; the
  refusal of the initial user namespace). `tests/userns.rs`
  `a_registration_of_qemu_goes_to_the_instance_of_the_user_namespace`:
  passed here as uid 65534 mapped to 0 (the binary in a directory of mode
  755); it registers, reads back, registers again, refuses another
  interpreter of the same name, and the host gets no registration.
  `scripts/ci/userns-tests.sh` runs it (it runs the whole binary); a skip
  fails there. Plant `enter-t1731-read-back-ignores-the-interpreter`.

# T-1732: `pod-enter`: the namespace rung registers the qemu of a foreign image after its user namespace and before the chroot (PodUtils/podvm#719, ask 3)

**Source:** PodUtils/podvm#719 (COORD-278 of podvm, ask 3, "later"; author of the team).
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

podvm registers the qemu of a foreign image in pid 2 of a foreground
`run` alone. `run -d`, `create` and a root caller do not get it. A step
in the child of the namespace rung, after its user namespace and before
the chroot, gives it to each path.

## Premise

- Read: PodUtils/podvm#719, ask 3.
- T-1731 gives `binfmt::register::Prepared`: the paths and the line are
  built before the fork, and `Prepared::apply` does system calls alone (no
  allocation), so the child of the rung can call it. `own_namespace` reads
  `/proc/self/uid_map` with an allocation: the rung knows that it made the
  user namespace and does not need it.
- Not measured: the place of the step in the rung.

## Approach

1. After T-1731: an option of the namespace rung that names a qemu and
   its architecture; the child registers it with `binfmt::register`.
2. A test with a foreign static binary where the host gives a user
   namespace and binfmt_misc in it; a skip line elsewhere.

## Prove

```sh
cargo test -p pod-enter --all-features --lib ns_binfmt
sh scripts/ci/userns-tests.sh
```

## Done

2026-12-03. Commits `2c11feb` (the code and the tests) and `fbacf24` (the
plant).

- `Plan::qemu: Option<Qemu>` (`Qemu { arch, interpreter }`, `NS_BINFMT_STEP`
  73): `ns_binfmt::prepare` builds `binfmt::register::Prepared` before the
  fork as `PRODUCT-qemu-NAME` and refuses the architecture of this process,
  a relative path and a path that is not a regular file. `OwnSteps::run`
  calls `Prepared::apply` after the private remount of `/` and before the
  root mount and the pivot, so the kernel opens the interpreter in the
  host's root. A refused step stops the payload with the words of
  `Prepared::refusal` and is not a setup step of the rung: no fallback to
  chroot.
- A caller in the initial user namespace (a host root) gets the user
  namespace of the rung at once where the plan has a qemu (call C1071).
  The cost: the one-line map shows each other owner as 65534; T-1925
  gives a host root the identity map.
- A join of a run registers nothing (the instance of the run serves it);
  the chroot rung and the entry with no chroot refuse the plan, also as
  the fallback of the rung.
- The Prove of the entry named `--test confine`; the test is in
  `tests/userns.rs`, because `scripts/ci/userns-tests.sh` runs that binary
  as root and as uid 65534 and fails on a skip.
- Tests: `cargo test -p pod-enter --all-features --lib ns_binfmt`: 4 passed.
  `tests/userns.rs` `the_namespace_rung_registers_the_qemu_of_a_foreign_image`:
  passed here as the host root and again as uid 65534 (the static busybox
  of the image is the "qemu", `/x/echo` holds the ELF header of s390x
  alone; strace showed the mount and the registration in the child before
  the bind of the root, and no registration on the host). The same program
  with no qemu does not run; `run` (the chroot rung) refuses the plan.
  `cargo test -p pod-enter --all-features`: each target passed. Plant
  `enter-t1732-the-chroot-rung-takes-a-qemu` (caught here).

# T-1710: `pod-enter`: the raise of a hard limit and the final limits report the same step, so a refusal does not tell which call failed

**Source:** the work of T-1656 (2026-12-02).
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

The child reports step 12 for `limits::raise_hard` (the first step, before
the join, the passes and the root change) and for `limits::apply` (after
the root change, before the exec). `status::step_failure` gives
`setrlimit(RESOURCE): ERRNO` for both. A refusal thus does not tell
whether the child failed before or after the passes and the root change.
The plants of T-108 did not find their defects for this reason: the test
failed at the raise, before each planted step, with the same words.

## Premise

- Read: `crates/pod-enter/src/launch.rs` (the two calls of `report_at(12,
  ...)`), `crates/pod-enter/src/limits.rs`, `crates/pod-enter/src/status.rs`.
- Not measured: whether a consumer reads the words of step 12.

## Approach

1. Give the raise of a hard limit its own step byte and its own words
   (`raising the hard limit of RLIMIT_NOFILE to N`), with a free byte of
   the table of steps.
2. Keep step 12 for `limits::apply`.
3. A unit test of `status` gives the words of each of the two steps.

## Prove

```sh
cargo test -p pod-enter --all-features --lib status
cargo test -p pod-enter --all-features --test locked
```

# T-1736: `ci`: the root path of `tests/locked.rs` skips on the runner: `root-enter-confine-tests.sh` keeps AppArmor's rule on user namespaces

**Source:** `ci` 46877144500 at `c36d269` (2026-12-02, job `test`, step "The confinement tests of pod-enter as root"; the gates of `v0.87.0`).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** open

## Problem

The step fails: "root-enter-confine-tests: a test of tests/locked.rs
skipped as root", after the lines "skipping, the user namespace of the
rung (uid 65534): the kernel gives this caller no user namespace for the
rung: this host refuses a write of /proc/self/uid_map in a new user
namespace" and "skipping, uid 0 of a user namespace of one id:
/tmp/tmp.KBAINyVvrG/locked over a fresh proc as uid 65534: Permission
denied (os error 13)". The step had not run on a runner since T-1635 to
T-1641: in the gates of #274 an earlier step failed first.

## Premise

- Read: the log of the job; `scripts/ci/userns-tests.sh` turns off
  `kernel.apparmor_restrict_unprivileged_userns` first, and
  `scripts/ci/root-enter-confine-tests.sh` does not.
- Not measured: that the second skip has the same cause (a guess: the
  exec of uid 65534 in a new user namespace that AppArmor refuses).

## Approach

1. `root-enter-confine-tests.sh` turns the rule off, as
   `userns-tests.sh` does.
2. When the second skip stays, read the test of the fresh `/proc` on a
   runner and fix it or its reach of the binary.

## Prove

```sh
sh scripts/ci/root-enter-confine-tests.sh
```

The step of `ci` passes on the runner.

# T-1737: `watch.py`: an old closed issue that the sync edits shows as `NEW issue`

**Source:** the watcher of the session, 2026-12-02 (the sync of `0eaefa9` wrote the new block words of `request` into about 40 closed issues `[gh action] requested`).
**Category:** defect
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The watcher keeps the state of the items that it saw. An item that it
never saw and that changes (the sync writes its status block) gives a
line `NEW issue PodUtils/podcrates#5 [closed] ...`. A session reads it as
a new issue. A change of the block words of a kind makes one line for
each closed issue of that kind.

## Premise

- Read: the log `.work/watch.log` of 2026-12-02 (the lines of #5 to #255).
- Not read: how `watch.py` tells a new item from one it did not keep.

## Approach

1. An item that is new to the state and whose `created_at` is before the
   start of the state (or before the last poll) is not `NEW`: show it as
   `CHANGED` when it is open, and give no line when it is closed.
2. A self-test with a closed old issue whose `updated_at` moves.

## Prove

```sh
python3 -I scripts/agent/watch.py --self-test
```

## Done

2026-12-02, commit `0e0e9be`. `words` of `scripts/agent/watch.py` takes
SINCE, the start of the last poll. An item that the state does not hold
and that was created before SINCE is old: it is `CHANGED` when open and
gives no line when closed. An item with no `created_at` stays `NEW`.
`scripts/agent/watch_test.py` has 4 new checks (an old closed issue, its
next edit, an old open issue, an issue created after the last poll). The
plant `watch-old-issue-is-new` removes the test of the age; the self-test
fails on it with 2 checks.

```sh
python3 -I scripts/agent/watch.py --self-test
sh scripts/plant-each.sh watch-old-issue-is-new
```

# T-1739: `pod-enter`: the test of a join that is not dumpable misses its window once under load ("no try of 40 stopped the child")

**Source:** the full check of `main` at `9b288fc` (2026-12-02, `tests/locked.rs`, as uid 65534 in the user namespace of the rung).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The test "a join is not dumpable between its join and its exec, with no
PID namespace" failed once: "no try of 40 stopped the child of the join
between its join and its exec". Three runs of `--test locked` after it
passed. The test needs to stop the child in a short window, and a busy
host can miss each of its 40 tries. A flaky gate stops a release.

## Premise

- Read: the line of the failure; the test passed in each full check of
  2026-12-02 before this one.
- Not read: how the test finds the window (a signal, a poll of
  `/proc/PID/status`), and whether a pause in the child under the test
  can make the window wide on purpose.

## Approach

1. Read the test (`crates/pod-enter/tests/locked/join_dump.rs`).
2. Make the window deterministic: a test hook that holds the child
   between its join and its exec until the test has read its dumpable
   flag (a pipe the test closes), so no try can miss it.
3. Run the test 50 times under a parallel build to show it is stable.

## Prove

```sh
for i in $(seq 1 50); do cargo test -p pod-enter --all-features --test locked || break; done
```

## Done

2026-12-02. Commit `e7a8b96` (the test), and the commit of this record.

- `tests/locked/join_dump.rs`: the thread of the join puts on itself a
  seccomp filter that stops `execve` and `execveat` for a user
  notification (`no_new_privs` of the thread alone). The child of the join
  gets the filter, and stops at its first exec, after its join. The test
  process reads the notification, checks that the child is in the user
  namespace of the run or not readable (`EACCES`), asks the payload of the
  run to walk from it, and only then lets each exec go on
  (`SECCOMP_USER_NOTIF_FLAG_CONTINUE`). No try and no SIGSTOP: the window
  stays open until the check ends. Not the hook of the Approach: no change
  of the crate is necessary (call C1041).
- Proof: 50 runs of the binary of `--test locked` as root (each path:
  host root, uid 65534 in the user namespace of the rung, uid 0 of a user
  namespace of one id and of a range), each with the 4 lines of the case
  `ok`, while `cargo` built `pod-enter` (the tests of T-927 and T-1430):
  `done fail=0 runs=50`.
- The plant `enter-t1635-join-dumpable` is caught on each path ("the
  payload of the run walked from a descriptor of the join to a host
  file").

# T-1810: `pod-extract`: no reader of its sidecar `.meta.jsonl`, so the owners, the modes and the unset attributes of a disk of a tree come from podvm's parser

**Source:** finding of T-1676 (PodUtils/podvm#705, ask 1)
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_guest::ext4::tree::Tree::walk(rootfs, &Meant)` takes the owner and
the mode of each path, and each attribute that the extraction could not
set, from the caller. `pod-extract` writes these facts into the sidecar
`.meta.jsonl` (`sidecar::Meta`, `xattr::Unset`), but it has no reader of
the sidecar. podvm reads it with its own parsers over `serde_json`
(`incus::image::intended`: path, uid, gid, mode; `incus::xattrs::unset_of`:
the `xattrs` of a row with a value in the hex form `0x..`). A second
consumer of the disk writer (podrunner's hosted snapshot) must copy them.

## Premise

- Read: podvm `f609146` `PodUtils/podvm:crates/podvm/src/incus/image.rs` (`intended`) and
  `PodUtils/podvm:crates/podvm/src/incus/xattrs.rs` (`unset_of`, `hex`);
  `crates/pod-extract/src/sidecar.rs` (`Meta::to_json`) and
  `crates/pod-extract/src/xattr.rs` (`Unset::to_json`).
- Not read: the rule of a later row of one path (a later layer) in the
  writer of `pod-extract`.

## Approach

Add a reader of the sidecar to `pod-extract` (`sidecar::read(text)`: each
row as a `Meta`, a later row of one path wins), with a test that reads
back each form that `Meta::to_json` writes. Add
`Meant::from_sidecar(text)` to `pod_guest::ext4::tree` on it. podvm then
drops `intended` and `unset_of` (or keeps them on the reader for its
incus tier).

## Prove

```sh
cargo test -p pod-extract --all-features
cargo test -p pod-guest --all-features
```

## Done

2026-12-02. Commits `0a13450` (the code and the tests), the commit of the
plants, and the commit of this record.

- `pod_extract::sidecar::read(text) -> Result<Vec<Meta>, Failure>`
  (`sidecar/read.rs`, on `serde_json`): each row as a `Meta`, with its
  unset attributes as `xattr::Unset` (the hex value back to bytes, no value
  for a record past a bound), in the order of the first row of each path; a
  later row of a path wins. A row that does not parse is
  `Class::Protocol` with its line: podvm's parsers skip such a row, and a
  disk then gives the owner and the mode of the tree to the path.
- `pod_guest::ext4::tree::Meant::from_sidecar(text)`: the owners and the
  modes of each row, and each unset attribute with a value, by the path
  with no leading `/`. podvm's `intended` gives the same map as
  `Meant::owners`, and `unset_of` the same as `Meant::unset` (a later row
  wins in place of a sum of the rows of a path).
- Tests: `sidecar::read::tests` (4: each form of `Meta::to_json`, a later
  row, a row that does not parse, a file of `Sidecar`);
  `ext4::tests_image::the_meant_of_a_sidecar`. Plants
  `extract-t1810-first-row-wins` and
  `guest-t1810-sidecar-attributes-dropped` (caught).

# T-1895: `pod-enter`: a program name that is not UTF-8 does not resolve on the ladder and on the entry with no chroot

**Source:** finding of T-1674 (PodUtils/podvm#701)
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

T-1674 gives the argv and the environment of the payload to `execve` as
bytes. The chroot rungs try each candidate path of the program with its
bytes. The ladder (`ladder::resolve_payload`, `guest_exe`,
`guest_invoked`, `payload_head`) and the table of the run
(`userland::Maps`, `abi::resolve_in`) resolve a guest path as text, so a
program name that is not UTF-8 (`argv[0]`, or a directory of `PATH`) does
not resolve there: the caller must refuse it. `Plan::path_from` leaves out
a directory of `PATH` that is not UTF-8. docker runs such a program.

## Premise

- Read: `crates/pod-enter/src/ladder.rs`, `userland.rs`,
  `confine/program.rs` (`check_exec_guest`) and `plan.rs` after T-1674.
- Not measured: an image with such a name; podvm's calls of the ladder
  with `argv[0]`.

## Approach

Give the guest paths of the walk (`abi::search`, `GuestRoot`, `Maps`,
`ns_upper`) bytes in place of text, from `argv[0]` and `Plan::path_dirs`
to the open of the file, with a test of a program whose name is not
UTF-8 on the ladder and on the entry with no chroot.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Done

2026-12-02. Commits `8bfeace` (the code, the tests, the README), `022e531` (the
plants) and the commit of this record.

- The walk of a guest path (`abi::walk_in_at`, `resolve_in`,
  `resolve_dir_in`, the clamped forms) takes any `AsRef<OsStr>` and keeps
  its components as `OsString`; `GuestRoot::host_of`, `above_mount` and
  `hidden`, `Maps` and the overlay `View` take them as bytes; the target of
  a link is split as bytes.
- The ladder (`resolve_payload`, `guest_exe`, `guest_invoked`,
  `payload_head`) and the entry with no chroot (`invocation_path`,
  `loader_plan`, `loader_argv_for`) take the name and the directories of
  `PATH` as any `AsRef<OsStr>` and give bytes (`PathBuf`, `OsString`;
  `Payload::path` and `LoaderPlan::payload_host` are `PathBuf`).
  `Plan::path_dirs` and `Plan::path_from` keep a directory that is not
  UTF-8; `check_exec_guest` resolves such a name. A guest directory that is
  not UTF-8 gives no `RUNPATH` entry and no `guest_of` (call C1066).
- Tests: `cargo test -p pod-enter --all-features` passes (315 unit tests and
  each integration test); the new `ladder::tests_bytes` (a name on `PATH`,
  by path, through a link whose target is not UTF-8, a directory of `PATH`
  that is not UTF-8; the loader plan, the path that the loader opens and
  its argv through `Maps`; the candidates of the child). Plant
  `enter-t1895-guest-path-as-text`: caught. Four plants of `pod-enter`
  took the new lines (`enter-interp-from-the-head-alone`,
  `enter-runpath-not-in-the-plan`, `enter-t1610-clamp-escapes`,
  `enter-upper-volume-under-the-layers`): each caught again.
- Not measured: an image with such a name in podvm; podvm's calls with
  `&str` compile as before, and its uses of the answers change type.

# T-1905: A release of podcrates carries gVisor's `runsc` and `gvisor-bin/` as a mirror of the pinned fetch

**Source:** T-977 (the release part of its Approach; PodUtils/podvm#604); the ruling "Assets of other licences" (2026-11-25)
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod_release::tool` takes more than one URL for an asset
(`Asset::mirror`), and the service `gvisor-release` pins the archives of
gVisor on `storage.googleapis.com` alone. A host whose way out allows
`github.com` and not `storage.googleapis.com` gets no `runsc`. The release
of podcrates carries no copy of gVisor.

## Premise

- Read: the T-977 Approach ("a release of podcrates can carry `runsc`
  (Apache-2.0) as an asset, with its licence file and its SHA-256 in
  `SHA256SUMS` and `release-index.json`"); `crates/pod-services/services/gvisor-release.toml`.
- Not read: the release workflow of podcrates for an asset that it does
  not build.

## Approach

The release workflow downloads `gvisor.tar.bz2` of each architecture of
`gvisor-release`, checks its SHA-256 against the service, and publishes it
unchanged as `gvisor-20261102.0-ARCH.tar.bz2` with gVisor's `LICENSE` as
`gvisor-20261102.0.LICENSE`, each in `SHA256SUMS` and `release-index.json`.
`gvisor-release` gets an endpoint of the asset for each host, and the
README of `pod-release` shows `Asset::mirror` with it.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

2026-12-03, commit `5bfe962`. `release.yml` has the step "The archives of gVisor" before the assets of podlab, in each run (the dry run too): an inline Python of the standard library reads `gvisor-release.toml` (`tomllib`) and gives the URL, the SHA-256, the length and the name of three files; `curl` (through `scripts/retry.sh`) fetches each into `dist/`, and a SHA-256 or a length that is not the fact's fails the run. The files are `gvisor-20261102.0-x86_64.tar.bz2`, `gvisor-20261102.0-aarch64.tar.bz2` and `gvisor-20261102.0.LICENSE`; the release index and `SHA256SUMS` take `gvisor-*`, so `pod-release sums --all`, the signature and `pod-release verify --all` on the tag cover them, and Publish sends `dist/*`. `gvisor-release` has the endpoints `mirror-amd64` and `mirror-arm64` (`github.com/PodUtils/podcrates/releases/download/v0.89.0/...`, call C1076) and `licence-file` (gVisor's `LICENSE` at `release-20261102.0`, 14110 bytes, SHA-256 `0fbab5c5...`, with an `http-sha256` watch). The README of `pod-release` shows `Asset::mirror` with the URL of the asset. Proved: the step, taken out of the workflow by PyYAML, ran here with `shellcheck` clean, fetched the three files and matched each pin; `scripts/release-index.py` takes the three names; `check-workflows.py` passes; `cargo test -p pod-services --all-features` passes (the test of `gvisor-release` checks the mirror and licence endpoints); `pod-services-watch --service gvisor-release` holds 3 of 3. Not verified: a run of `release.yml` on GitHub (the lead dispatches the dry run). The watch of the mirror endpoints waits for the tag (T-1935).

# T-1935: `pod-services`: a watch of the mirror endpoints of `gvisor-release` after the tag v0.89.0

**Source:** T-1905 (call C1076), a finding.
**Category:** chore
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** blocked

## Problem

The endpoints `mirror-amd64` and `mirror-arm64` of `gvisor-release` name
the assets of the release `v0.89.0` of podcrates. The tag does not exist
yet, so the endpoints have no watch: a watch now fails each run of
`services.yml`. With no watch, a release that does not carry the archives
or carries other bytes is not seen.

## Premise

- Read: `crates/pod-services/services/gvisor-release.toml`, the step "The
  archives of gVisor" of `.github/workflows/release.yml`.
- Not read: how the watch `http-sha256` follows the redirect of a GitHub
  release asset to `release-assets.githubusercontent.com` or
  `objects.githubusercontent.com`.

## Approach

When the release `v0.89.0` exists, add a watch `http-sha256` for each
mirror endpoint, with the facts `archive-ARCH-sha256` and
`archive-ARCH-bytes`. Run it once by hand; if the watch does not follow the
redirect, fix the watch in `pod-services-watch`. Blocked until the tag
`v0.89.0` exists.

## Prove

```sh
cargo run -q -p pod-services-watch -- --service gvisor-release
```

## Blocker

The release `v0.89.0` of podcrates (the lead makes it): the endpoints name
its assets. The tag unblocks the entry.

# T-1906: `pod-release`: the pinned fetch of a tool does not resume a broken download

**Source:** T-977 (2026-12-02); PodUtils/podvm@T-2009 asks for "a partial file, a resume"
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`pod_release::tool` removes its partial file after each failure. A break
of the transfer of gVisor's archive (75 MB) on a slow link starts the
next call from byte 0. `pod_guest::fetch::store` resumes with
`Range: bytes=N-`, but it is synchronous over its own `Origin`.

## Premise

- Read: `crates/pod-release/src/tool/download.rs`;
  `crates/pod-guest/src/fetch.rs` (the policy of a `206` and a `200`,
  the partial file under its fixed name, the ceilings).
- Not measured: how often a transfer of the store breaks on podvm's hosts.

## Approach

Keep the partial file after a break (not after a refusal of the bytes),
with the SHA-256 state rebuilt from its bytes. The next call under the
lock sends `Range: bytes=N-`: a `206` with a `Content-Range` that starts
at N continues it, a `200` starts it again. Take the parse of
`pod_core::http1::parse_content_range`. Test against a stand-in that cuts
the body once.

## Prove

```sh
cargo test -p pod-release --all-features tool
```

## Done

2026-12-03, commits `31c798f` and `8d04f5f`. `pod_release::tool` keeps the partial file after a break (an error of the read, a body that ends before the pinned length, an HTTP failure or a 404 of a later URL); a refusal of the bytes, a full disk and a success remove it. The next URL, or the next call under the lock, takes a partial file of 1 to `bytes - 1` bytes (a regular file; another file at the name is removed), hashes its bytes into the SHA-256, and sends `Range: bytes=N-`. A `206` must have a `Content-Range` (the parse of `pod_core::http1::parse_content_range`) from N to the end of the pinned length, with no other total, and a `Content-Length` of the rest; else `Refused`. A `200` starts the file again; a `416` removes it and sends the request again with no range. The open of the partial file has `O_NOFOLLOW`. `src/tool/tests/resume.rs` (4 tests): a stand-in that cuts the body after 100 bytes, then a call that resumes with `bytes=100-`; a mirror that resumes the break of the first URL in the same call; a `200`, a `416` and a partial file of the pinned length start again; old bytes that the pin refuses, a `206` from byte 99 and a `206` of another total end the partial file. `cargo test -p pod-release --all-features` passes (87; five runs); clippy is clean. The plant `release-t1906-range-unchecked` (a `range_holds` that takes each `206`) fails `a_wrong_range_or_wrong_old_bytes_end_the_partial_file`. The policy is the policy of `pod_guest::fetch::store`; the two stay apart, as that one is synchronous over its own `Origin`.

# T-1910: `pod-gotmpl`: a fuzz target of the parser and the evaluator in `fuzz/`

**Source:** finding of T-1675 (PodUtils/podvm#703)
**Category:** chore
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The procedure for one crate gives each parser a fuzz target. `pod-gotmpl`
reads untrusted templates, and its own test generates 20,000 templates
from a list of words. The fuzz workspace `fuzz/` has no target of the
crate: T-1675 did not change the files of `fuzz/`.

## Premise

- Read: `crates/pod-gotmpl/src/tests_bounds.rs`
  (`generated_templates_never_panic`), `fuzz/Cargo.toml`,
  `fuzz/src/targets/actions.rs`.

## Approach

Add the target `gotmpl_template` in `fuzz/` (its dependency line, the
binary, `fuzz/src/targets`, the table of `fuzz/src/lib.rs`, the seeds of
podvm's tables, the row of `fuzz/README.md`): parse the data as a
template, check it against a fixed list of names, render it against one
row and a list of three rows with `table`; no panic, and each refusal is
one line.

## Prove

```sh
cargo check --manifest-path fuzz/Cargo.toml --bins
cargo test --manifest-path fuzz/Cargo.toml --lib
```

## Done

2026-12-03. Commit `b4ca362`.

- `fuzz/src/targets/gotmpl.rs` `gotmpl_template`: the input as text;
  `check` and `list_template` against six names; `Template::parse`, the
  render of one row two times (the same answer) and `render_list` of three
  rows with the header of `table`. Each refusal is one line
  (`is_one_line`). The rows hold each kind of value: a text, an empty
  text, a list, an empty list, a map, a null and a field with a text of
  its own.
- The dependency line of `pod-gotmpl`, the binary, the row of `TARGETS`,
  `fuzz/Cargo.lock`, the two rows of `fuzz/README.md`, and 12 seeds from
  the tables of the tests of the crate (with `if`, `with` and `else` of
  T-1912, and a seed of refusals). `scripts/fuzz.sh` takes the target from
  `cargo fuzz list`: no change.
- Tests: `cargo check --manifest-path fuzz/Cargo.toml --bins` and
  `cargo clippy --manifest-path fuzz/Cargo.toml --all-targets -- -D
  warnings`: clean. `cargo test --manifest-path fuzz/Cargo.toml --lib`: 17
  passed (`each_target_has_a_binary_and_seeds`,
  `each_target_survives_mutations`: the seeds and 2000 mutations). Not
  run here: libFuzzer on a nightly Rust (`fuzz.yml`).


# T-1911: `pod-gotmpl`: the evaluator copies the value of each field it reads

**Source:** finding of T-1675 (PodUtils/podvm#703)
**Category:** defect
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`eval::Run` gives each operand an owned `Val`: a field at the root clones
its JSON value (`{{len .}}` clones the whole object), `range` clones its
list, and `index` clones its first argument. The steps have a bound
(1,000,000), but the copies have none: a template of 7,000 `{{len .}}`
over a document of 10 MB copies 70 GB. The time of a render is the steps
times the size of the data.

## Premise

- Read: `crates/pod-gotmpl/src/eval.rs`, `data.rs`.
- Not measured: the time of such a template.

## Approach

Make `Val` hold a borrowed or an owned value (`Cow<'a, Value>`): a field,
an element of `range` and a step of `index` borrow from the data; only a
function that makes a value owns it. Add a test that a template of many
reads of a large field ends in a bounded time, and a plant.

## Prove

```sh
cargo test -p pod-gotmpl --all-features
```

## Done

2026-12-03. Commits `014df08` (the code and the test) and `864d2a8` (the
plants and the README).

- `eval::Val<'v>` holds `Cow<'v, Value>` and a borrowed plain text. A
  field at the root and `.` borrow from the data (`Data::resolve`,
  `navigate`); the dot of `range` and `with` is a borrowed value, and a
  read of `.` borrows from it (`Val::by_ref`); `range` walks the list or
  the keys of the map in place, with no copy of the items; a step of
  `index` borrows its part (`index_one`); a string literal is a `Value` of
  the template that the run borrows (`Arg::Str`). Only a function makes a
  value of its own. `Val::shown` borrows a text.
- Measured with a list of 200,000 strings (about 13 ms for one copy in a
  debug build), 200 reads each: `{{len .L}}` 2.73 s before and 0.19 ms
  after (debug; 2.04 s and 0.07 ms in release); `{{len .}}` 5.45 s and
  0.12 ms; `{{index .L 7}}` 2.75 s and 0.15 ms; `{{with .L}}{{len .}}{{end}}`
  6.12 s and 0.24 ms.
- Found in the work and fixed here: `json`, `upper`, `join` and
  `println` of a large field at each step are work of the size of the
  field with no bound but the steps. `MAX_MADE` (256 MiB, new public
  const, call C1072) bounds the text that the functions of one render make together;
  a refusal is "the functions of the template made more than N bytes of
  text".
- Tests: `cargo test -p pod-gotmpl --all-features`: 12 passed and the doc
  test. `many_reads_of_a_large_field_copy_nothing`: 700 times five reads
  of the list end under 5 s (milliseconds here; about 50 s with the
  plant), and `MAX_MADE` refuses 17 `println` of a field of 16 MiB. Plant
  `gotmpl-a-read-copies-the-field` (caught here, 49.6 s); the plant
  `gotmpl-value-unbounded` of T-1675 is made again on the new evaluator
  (caught here).


# T-1912: `pod-gotmpl`: `if`, `with` and `else` (PodUtils/podvm#703, the next part)

**Source:** PodUtils/podvm#703 (COORD-272 of podvm, rule 2a; author of the team), "What podvm does next".
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

podvm asks that `if` and `with` go into the shared crate next, not into
podvm. `pod-gotmpl` refuses `if`, `else` and `with` by name.

## Premise

- Read: the body of PodUtils/podvm#703; `crates/pod-gotmpl/src/parse.rs`
  (`REFUSED`, the stack of `range`), `eval.rs`.
- Not read: the rules of truth of Go's `text/template` for each kind
  (empty string, zero, empty list or map, nil, false).

## Approach

Parse `if PIPELINE` ... `else` ... `end`, `else if`, and `with PIPELINE`
... `else` ... `end` on the stack of `range` (and `range` ... `else`),
with the depth bound; evaluate with Go's rules of truth (a JSON `false`,
`0`, `""`, `[]`, `{}` and `null` are empty); `with` sets the dot. Add the
templates of each form and of each refusal to the table of the tests, and
`true` and `false` as literals.

## Prove

```sh
cargo test -p pod-gotmpl --all-features
```

## Done

2026-12-03. Commit `37a1d3e` (the code and the tests) and the commit of the
plant.

- The parser keeps its open blocks in `blocks::Stack`: `Node::Block`
  (`Block { kind, pipe, body, other }`, `Kind::{Range, If, With}`) in the
  place of `Node::Range`. `{{else}}` starts the `else` part of the
  innermost `range`, `if` or `with`; `{{else if P}}` (in an `if`) and
  `{{else with P}}` (in a `with`) open a chained block that the one
  `{{end}}` closes, as Go's parser does. Each block and each link of a
  chain counts toward `MAX_DEPTH`. A second `else`, an `else` or an `end`
  with no block, `else` with other words, and a block with no `end` are
  refused with one line.
- `eval::truth`: `false`, a zero, `""`, an empty list or map and a null
  are empty. `if` walks its body or its `else` part with the same dot;
  `with` gives its value to the body as the dot ("the value of with" in a
  refusal); `range` walks its `else` part for an empty list or map.
  `true` and `false` are literals (`Arg::Bool`). `check` reads the body of
  `if` and each `else` part at the root.
- `REFUSED` keeps `define`, `template`, `block`, `break`, `continue` and
  `nil`; `range`, `if`, `with`, `else` and `end` in a pipeline are "the
  first word of an action, not a function". The words of
  `Bad::Unsupported` and `Bad::TooDeep` name the new parts.
- Tests: `cargo test -p pod-gotmpl --all-features`: 11 passed and the doc
  test (`the_blocks_follow_the_rules_of_go`: 35 templates, the check and
  a table header; the generator takes `with`, `else`, `true` and
  `false`). Plant `gotmpl-zero-is-not-empty` (caught here).
- Not done here: the row of `pod-gotmpl` in `docs/design.md` still lists
  the language before this entry (the file is not in the scope of this
  work; the lead updates it).

# T-1925: `pod-enter`: the user namespace of the rung of a host root maps one id, so each other owner of the image shows as 65534

**Source:** finding of T-1732 (PodUtils/podvm#719).
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

A host root whose plan has a qemu gets a user namespace of the rung for
the registration (`ns_user::spawn_own`). Its maps are the one-line maps
of the caller (`Maps::of_caller_inside`): `0 0 1`. Each file of the image
of another owner (for example uid 33) shows as 65534, and the payload of
uid 0 has no capability over it.

## Premise

- Read: `crates/pod-hostprobe/src/userns.rs` (`Maps` makes one line
  alone), `crates/pod-enter/src/ns_user.rs`.
- Not measured: whether podvm's images of a host root hold files of other
  owners.

## Approach

1. `pod_hostprobe::userns::Maps::identity()`: the lines `0 0 4294967295`
   for the uid and the gid (a holder of `CAP_SETUID` and `CAP_SETGID` in
   the parent namespace writes them).
2. `spawn_own` gives it to a host root with a qemu, with no ids of the
   plan; with ids, the one-line maps stay.
3. A test as root: a file of uid 33 in the image shows as 33.

## Prove

```sh
sh scripts/ci/userns-tests.sh
```

## Done

2026-12-03. Commits `3712ba1` (the code and the tests) and `1275381` (the
fork of the nested maps, the plant and the root tests).

- `pod_hostprobe::userns::Maps::identity()`: `0 0 4294967295` for the uid
  and the gid, with no `deny` in `setgroups`; `Maps::needs_privilege()`.
- `ns_user::rung_maps`: a host root with a qemu and no ids of the plan
  gets the identity in the user namespace of the rung; with ids, the maps
  of one id stay.
- The Approach was not enough: the child cannot write a map of more than
  one id for its own namespace, and the lock of the payload (`ns_lock`)
  made a nested namespace of one id under the rung's, so each other owner
  showed as 65534 again. The kernel takes such a map only from a writer
  with `CAP_SETUID` in the parent of the namespace that is in that parent
  or in the namespace itself (call C1079). The parent of the fork writes
  the maps of the rung through `/proc/PID` (`ns_lock::Served`, the pipes
  of the lock); a fork of the child in the namespace of the rung writes
  the identity of the nested namespace through the child's descriptor of
  `/proc/self` (`ns_lock::by_fork`).
- Tests: `cargo test -p pod-enter --all-features --lib`: the new
  `the_parent_writes_the_identity_of_the_rung_and_a_fork_the_nested_one`,
  `a_fork_writes_the_maps_of_the_nested_namespace` (a real fork and
  namespace), `a_host_root_with_no_ids_gets_the_identity_for_the_rung`;
  `pod-hostprobe` `the_identity_maps_each_id_to_itself`.
  `tests/userns.rs` `a_host_root_with_a_qemu_keeps_each_owner_of_the_image`
  as the host root here: a file of 33:33 shows as 33:33, a file of root as
  0:0, `uid_map` is the identity, the foreign program runs through the
  qemu, and `umount /tmp` fails with `EINVAL` (the lock holds). With the
  old map the test fails with exit 5 (the file shows as 65534). As another
  user it says "not seen here": `scripts/ci/root-enter-confine-tests.sh`
  runs the tests of the qemu of `tests/userns.rs` as root (passed here,
  no skip). `sh scripts/ci/userns-tests.sh`: passed here as root. Plant
  `enter-t1925-a-host-root-maps-one-id` (caught here).
