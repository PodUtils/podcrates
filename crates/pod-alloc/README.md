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

On Linux with musl, `Alloc` is mimalloc 3.7.3 in its secure mode. On each
other target it is the allocator of the system. `pod_alloc::NAME` says which
one a build has. A C compiler builds the sources of mimalloc, which the
pinned version of the binding carries, with Zig and in `rust:1-alpine`.

## API

- `Alloc`: the allocator for `#[global_allocator]`. It sets itself before the
  first allocation.
- `runtime(&mut Builder)` (feature `tokio`): the runtime of the builder. Its
  workers give free memory back one second after the work pauses, at most each
  five seconds, and each ten seconds under a load. It works with each flavour
  and with more than one runtime. It takes `on_thread_park` of the builder.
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
  the limit. Each arena that the kernel refuses is tried again at half the
  size, with no message.
- With `vm.overcommit_memory=2` the arena is not writable at first, so it does
  not count as memory in use.
- A fault that mimalloc finds writes one line to the error output and ends the
  process with `SIGABRT`. The line takes no allocation.
- No variable `MIMALLOC_*` of the user changes a program in the secure mode:
  the crate sets the four options that this mode still reads
  (`tests/child.rs`).

## Features

| Feature | Effect |
| --- | --- |
| `secure` (default) | mimalloc with guard pages and the checks of each free |
| `mimalloc` | mimalloc with no checks: for a program that needs each part of the CPU, with `default-features = false` |
| `secure-basic`, `secure-checked` | fewer checks; the highest level of a build wins |
| `jemalloc` | jemalloc 5.4.0 in place of mimalloc; its build needs `make`, which `rust:1-alpine` does not have |
| `system` | the allocator of the C library: the crate is off |
| `tokio` | `runtime` |

## What the secure mode finds

`tests/faults.rs` has the first four rows.

| Fault | The process |
| --- | --- |
| A block freed two times | ends at the second free |
| A write behind a block of 24 bytes | ends at the free of the block |
| A pointer to the stack, to a static or to another mapping | ends at the free (`SIGSEGV`) |
| A write behind a block of 64 KiB | goes on; the bytes go to unused space behind the block, and no other block changes |
| A pointer into a block | goes on; mimalloc frees the block that holds it |
| A write to a freed block | ends later, or goes on |

## Limits

- On a host whose huge pages are `always`, memory outside the first arena can
  have huge pages.
- With `mimalloc` and no `secure` feature, a variable `MIMALLOC_*` of the user
  can change an option that the crate does not set. jemalloc reads
  `_RJEM_MALLOC_CONF` and `/etc/malloc.conf`.
- C code of the program keeps the allocator of the C library.
