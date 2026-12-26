# pod-alloc

The one memory allocator of the static Linux binaries of PodUtils, with one
pin and one setting (T-4558).

## Use

```rust
#[global_allocator]
static ALLOC: pod_alloc::Alloc = pod_alloc::Alloc;

let mut builder = tokio::runtime::Builder::new_multi_thread();
let runtime = pod_alloc::runtime(builder.enable_all())?; // in place of builder.build()
```

On Linux with musl, `Alloc` is mimalloc 3.7.3 in its secure mode. On
powerpc64, whose pages of 64 KiB that mode refuses, and on each other target
it is the allocator of the system. `pod_alloc::NAME` says which
one a build has. A C compiler builds the sources of mimalloc, which the
pinned version of the binding carries, with Zig and in `rust:1-alpine`.
mimalloc is MIT: a release that has a binary with it carries its licence text
(`libmimalloc-sys`, `mimalloc/LICENSE`).

## API

- `Alloc`: the allocator for `#[global_allocator]`. It sets itself before the
  first allocation.
- `runtime(&mut Builder)` (feature `tokio`): the runtime of the builder. Its
  workers give free memory back one second after the work pauses, at most each
  five seconds, and each ten seconds under a load. It works with each flavour
  and with more than one runtime. It takes `on_thread_park` of the builder.
- `secure_level()`: ask the allocator of the running program for its level, and
  `SHIPS`, the level of a binary that ships. A test of each binary compares
  the two.
- `idle()`: a program with no tokio gives the free memory of the calling
  thread back. Call it when the work ends.

mimalloc's own timed purge runs at an allocation only: with threads that
sleep, the memory of a peak stays. `runtime` starts no thread and no timer
while nothing is freed, so an idle program does not wake.

## Settings

- Huge pages are off for the memory of the allocator alone
  (`MADV_NOHUGEPAGE`). mimalloc's own switch is `PR_SET_THP_DISABLE`, which
  each child process inherits; the crate does not use it.
- The first arena has the address space of the memory of the host, or two
  times the limit of the container (`/sys/fs/cgroup`) when that is less, so
  that a program needs no second one. It is 64 GiB at most.
- With a limit of the address space (`ulimit -v`), the arena is a quarter of
  the limit, and the next ones are small. The first arena is tried again at
  half the size when the kernel refuses it, with no message.
- With `vm.overcommit_memory=2`, and with a limit of the data (`ulimit -d`),
  the arena is 1 GiB at most, and each part of it is made writable at its
  first use, so that it does not count before.
- A fault that mimalloc finds writes one line to the error output and ends the
  process with `SIGABRT`. The line takes no allocation.
- No variable `MIMALLOC_*` of the user changes a program in the secure mode:
  the crate sets the four options that this mode still reads
  (`tests/child.rs`).

## Features

| Feature | Effect |
| --- | --- |
| `secure` (default) | mimalloc with guard pages and the checks of each free |
| `mimalloc` | with `default-features = false`: mimalloc with no checks |
| `tokio` | `runtime` |

No feature turns the allocator off, so `--all-features` tests the one that
ships. A crate that wants the allocator of the C library takes pod-alloc with
`default-features = false` and no `mimalloc`. One build takes it with
`RUSTFLAGS='--cfg pod_alloc="system"'`, for a sanitizer; Miri has it always.

## What the secure mode finds

`tests/faults.rs` has the first four rows.

| Fault | The process |
| --- | --- |
| A block freed two times | ends at the second free; a block of 64 KiB goes on with 32 bits |
| A write behind a block of 24 bytes | ends at the free of the block |
| A pointer to the stack, to a static or to another mapping | ends at the free (`SIGSEGV`) |
| A write behind a block of 64 KiB | goes on; the bytes go to unused space behind the block, and no other block changes |
| A pointer into a block | goes on; mimalloc frees the block that holds it |
| A write to a freed block | ends later, or goes on |

## Limits

- On a host whose huge pages are `always`, memory outside the first arena can
  have huge pages.
- With `mimalloc` and no `secure` feature, a variable `MIMALLOC_*` of the user
  can change an option that the crate does not set, and `MIMALLOC_PROFILE`
  can make it write a profile.
- C code of the program keeps the allocator of the C library.
- A child process after a `fork` of a program with threads: mimalloc holds its
  locks across the `fork`, so the child can allocate, but the thread that gives
  memory back is not there. Call `exec` or `_exit` soon, as POSIX asks.
