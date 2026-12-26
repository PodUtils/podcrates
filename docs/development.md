# Development

Rules for the code and the tests of podcrates. `AGENTS.md` has the rules
of each session; `docs/design.md` has the rules of each crate and the
procedure for one crate; `docs/maintenance.md` has the procedures.

## Checks before a push

Run these, and push only when each exits 0:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo todo check
```

CI runs the same on each push, and more (`docs/design.md`, section 9).

## Toolchain

* `rust-toolchain.toml` pins the stable Rust of the day. Raise it with
  `rust-version` of `Cargo.toml` when a new stable comes out.
* Edition 2024. rustfmt with `max_width = 120`.
* A static build: `sh scripts/cloud-setup.sh`, then
  `cargo zigbuild --release --target x86_64-unknown-linux-musl -p static-probe`
  (one build for each probe: `-p static-probe-lean` has no tokio).
* Load `. ./scripts/cloud-env.sh` to set `CARGO_BUILD_JOBS`. Run one Cargo build at a time.

## File size

A Rust file has 500 lines or fewer. There is no allowlist: split a longer
file. Do not remove comments to make a file shorter.

## Repeated work

* Search before you write (the ruling "Shared code"):
  `python3 -I scripts/codegraph.py similar WORDS`. Take the item that
  exists, or extend it; do not write a second copy beside it.
* `python3 -I scripts/codegraph.py dups` (CI) fails on a new clone of a
  function body (at least 6 lines, token for token; comments, layout and
  the text of literals do not count), a new twin of an entry, a paragraph
  in two documents, and a row of `docs/design.md`, section 4, whose pod
  dependencies differ from its `Cargo.toml`. A test helper that two test
  files need goes to `pod-testkit` or to a shared module of the tests.
* `scripts/dups-baseline.txt` holds each known finding with the entry
  that removes it. Remove the line in the commit that removes the copy:
  a key that no longer occurs fails the check.

## Loopback ports

Product code binds a loopback address only on port 0, or on an address that
its caller gives. A fixed port of the loopback can collide with another
service. `scripts/check-loopback.py` (CI) finds such a bind; a file that must
keep one goes into its `EXCEPTIONS` with the reason.

## Rules for tests

* **The tests of the source come with the code.** Each test keeps its
  name. A test that fails after a move shows a defect of the move: repair
  the code, never the test.
* **A test for each fix.** A fix of a defect comes with a test that fails
  on the code before the fix. Run the new test on the old code one time,
  and write in the commit message that it fails there.
* **A planted defect for each check.** A new check (a test, a CI step, a
  scan) must fail on a planted defect before it is trusted. A plant of a
  fix undoes the whole fix: a fix of two parts holds when one part is
  undone, and the plant is missed.
* **No sleep as a proof.** A test waits for an event (a channel, a
  socket) with a time limit. For time limits of the code, use
  `#[tokio::test(start_paused = true)]` or make the limit a parameter.
* **Loopback only.** A unit or integration test uses loopback servers
  (`127.0.0.1:0`, a Unix socket in a temporary directory). A test of a
  live service is `#[ignore]` and runs in a live workflow.
* **Skip on a host with no loopback.** A test that binds starts with the
  `need_loopback!` guard of `pod-testkit`; a test that resolves
  `localhost` starts with `need_localhost!`.
* **No shared state.** A test makes its own temporary directory, and
  does not set a process variable.
* **No secret in a test.** A test token or password is a made-up value;
  list it in `.github/secrets-allow.txt` with the reason.

## Random failures

* A test that fails one time in many runs has a defect: in the test, or
  in the code. Do not run CI again until it is green, and do not mark the
  test ignored.
* Reproduce it in a loop
  (`for i in $(seq 50); do cargo test NAME -- --exact || break; done`),
  find the race, fix the cause, and give the loop count in the commit
  message.

## Tests on a Windows machine

`nightly.yml` runs the tests of the workspace on `windows-2025` and
`windows-11-arm` with the tools of Microsoft: each job takes about 45
minutes. A Windows machine with no tools of Microsoft runs them too, with no
right of an administrator and nothing installed for the system:

1. In a directory `B` (as `C:/work`): `rustup` with the host
   `x86_64-pc-windows-gnu` (`RUSTUP_HOME`, `CARGO_HOME`), and the archive of
   `w64devkit` (GCC, GNU ld, GNU dlltool). Check its SHA-256.
2. The `w64devkit` has its `gcc_eh` in `libgcc.a`: make an empty one.

```sh
mkdir -p $B/w64lib && $B/w64devkit/bin/ar.exe rcs $B/w64lib/libgcc_eh.a
export PATH=$PATH:$(cygpath -u $B)/w64devkit/bin LIBRARY_PATH=$B/w64lib
export CC_x86_64_pc_windows_gnu=$B/w64devkit/bin/gcc.exe
export AR_x86_64_pc_windows_gnu=$B/w64devkit/bin/ar.exe
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=$B/w64devkit/bin/gcc.exe
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-Cdlltool=$B/w64devkit/bin/dlltool.exe -Clink-self-contained=no -Clink-arg=-Wl,--exclude-all-symbols"
cargo test --locked --no-fail-fast --all-features -p pod-core
```

Test one crate at a time and remove `target/debug/deps/*.exe` after it: the
whole workspace at once needs more than 70 GB. `pod-gsr` and `static-probe`
also need a perl of Windows. Use one toolset for all: an import library of
zig's dlltool with the linker of GCC gives programs that stop with 0xc0000005.

## Commits

* The subject is `area: text`, for example `pod-tls: the pins of podnet`.
  The area is the crate, or `record`, `ci`, `docs`, `scripts`.
* The body says what changed and why, and names the tests and their
  counts.
* A commit that does the work of an entry names it (`T-NNN`).
* Write in ASD-STE100 Simplified Technical English.
