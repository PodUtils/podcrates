# pod-alloc

The one memory allocator of the static Linux binaries of PodUtils, with one
pin and one setting (T-4558).

```rust
#[global_allocator]
static ALLOC: pod_alloc::Alloc = pod_alloc::Alloc;
```

On Linux with musl, `Alloc` is mimalloc, or jemalloc with the feature
`jemalloc`. On each other target it is the allocator of the system.
`pod_alloc::NAME` says which one a build has.

## Rules

- The crate changes no attribute of the process. mimalloc's own switch for
  huge pages is `PR_SET_THP_DISABLE`, which each child process inherits;
  the crate does not use it. It gives `MADV_NOHUGEPAGE` to the memory of the
  allocator alone.
- The crate starts no thread. An allocator keeps the memory that a program
  freed: call `pod_alloc::idle()` on each thread that did the work, when the
  work ends.
- With a limit of the address space (`ulimit -v`), the first arena takes a
  quarter of it.

## Features

| Feature | Effect |
| --- | --- |
| `mimalloc` (default) | mimalloc 3.7.3 |
| `jemalloc` | jemalloc 5.4.0, in place of mimalloc: two arenas, a purge after one second |
| `secure-basic`, `secure-checked`, `secure` | the checks of mimalloc; the highest one wins |
| `system` | the allocator of the C library: the crate is off |

A C compiler builds the sources, which the pinned version of the binding
carries. jemalloc needs `make` and a shell too, which the image
`rust:1-alpine` does not have.

## Limits

- An arena after the first one (more than 1 GiB in use) can have huge pages.
- With mimalloc and no `secure` feature, a variable `MIMALLOC_*` of the user
  can change an option that the crate does not set. jemalloc reads
  `_RJEM_MALLOC_CONF` and `/etc/malloc.conf`.
