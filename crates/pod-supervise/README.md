# pod-supervise

Detached payloads on Linux. One launcher process for each payload holds
the lock of its container, the pidfd of the payload and a control socket,
and writes the state into a table. The verbs of the lifecycle (create,
start, kill, stop, wait, remove, the logs) work on that table and talk to
the launcher. Four rules:

1. The running state is the state of the launcher, or of a foreground
   hold (`foreground`) for a payload that the caller waits for itself.
   Nothing reads it from `/proc`, and nothing decides "running" by a
   sleep and a look.
2. A launcher (or a hold) holds the lock of its container for its whole
   life. A lock that another process can take is a launcher that is
   gone: the record becomes `Dead`, with the time of the notice, no
   exit code and no `pid` or `launcher_pid` (a pid is used again).
   A record that runs (a launcher or a hold) has no `exit_code`,
   `finished_at`, `end` or `noticed` of the run before.
3. Nothing waits on a timer. Readiness is a pipe that the `execve` of the
   payload closes; the end of the payload is `ppoll` on its pidfd; each
   wait has a bound and its own result for the bound.
4. Nothing on the path that forks, enters and execs starts a thread
   (`PR_SET_PDEATHSIG` fires at the exit of a thread). The entry of the
   caller sets `PR_SET_PDEATHSIG(SIGKILL)` in the child of the payload
   (`pod-enter`: `Plan.die_with_parent`), so a payload ends with a
   launcher that is killed (T-205). The one thread of the crate is the
   server of a foreground hold, and `start` refuses while a hold lives in
   the process.
5. The launcher is the child subreaper of the payload's tree: a
   descendant whose parent ends comes to the launcher, also after a
   `setsid` or a double fork. At the end of the payload the launcher
   kills each descendant (`Settings::kill_tree`) and waits in one
   `ppoll` over the pidfd of each, with a reap after each wake: the init
   of a PID namespace ends only after the reap of each process of its
   namespace, and such a process can be a child of the launcher. Then it
   writes the end
   into the record before a waiter gets the code: the reason, the run
   time, the use of the tree and the count of the processes that stayed
   (`residual_processes`: a number, or `unknown`, never 0 when it is not
   known). The crate sets no `RLIMIT_FSIZE`.
6. The state is private: the table and each log are 0600 from their first
   byte, and each container directory and `staging/` are 0700, under any
   umask. The table holds the environment of each record.

The crate is Linux only (`#![cfg(target_os = "linux")]`): on another
target it is empty. It takes the raw system calls from `pod-hostprobe`
(`sys`).

## API

| Item | What |
| --- | --- |
| `Settings` | `root` (the state directory), `table_lock` (the lock of each write of the table), `table_key` (the key of the version in the table file), `name_prefix` (of a generated name), `list_command` (named in the message of a name that is not found), `failed_code` (the exit code of a payload that cannot be reaped; docker's 125), `kill_tree` (kill each descendant at the end of the payload), `proc` (the mount of procfs that gives the descendants). `Settings::new(root)` gives `root/lock`, `pod_supervise`, `pod`, none, 125, true, `/proc` |
| `set_wall(&s, want, wall_ms)` | the wall bound of a container that does not run: at `wall_ms` after the start the launcher kills the payload and its tree, and the end reads `wall` |
| `end` | `End { reason, run_ms, user_ms, system_ms, max_rss_kib, residual_processes }` in `Container::end`; `Reason` (`exit`, `signal`, `wall`); `Residual` (`Count(n)` or `Unknown`, JSON a number or `"unknown"`). `user_ms`, `system_ms` and `max_rss_kib` are `getrusage(RUSAGE_CHILDREN)` of the launcher after the kill; `max_rss_kib` is the largest one process, not a sum |
| `create(&s, name, argv, env, working_dir, of) -> Container<X>` | a `created` record with the fields `of` of the caller, and its directory; a name that is in use is refused. `argv` and `env` are `Vec<OsString>`: the record keeps a UTF-8 word as a JSON string and another word as an array of its bytes |
| `start(&s, want, enter) -> Container<X>` | forks a detached launcher and returns when the payload runs; `enter(&Container<X>, Launch) -> Result<Payload, E>` (`E: Into<EntryFailure>`, a `String` too) runs in the launcher and starts the payload; the exit code of a failed spawn comes back with `EntryFailure::of` |
| `foreground(&s, want, payload_pid) -> Foreground<X>` | the hold of a payload that the caller started and waits for (no launcher): the lock of the container, the control socket on one thread (`SIG` through a pidfd of the payload, `WAIT` answered at `finish`), then the record `Running` with `pid`, `launcher_pid` (this process) and `started_at`. `Foreground::finish(code)` writes `Exited` and the code, answers each waiter, then releases the lock; a drop with no `finish` writes `Dead`. `id()`. Start the payload first; the caller reaps it. The thread of a hold blocks each signal that a waiter forwards (`sys::PROXIED_SIGNALS`, `pod_enter::WAIT_FORWARDED`; blocked around its spawn), so a signal to the process goes to a thread of the caller. A hold applies no `wall_ms`, kills no tree and writes no `end`; `start` refuses while a hold lives |
| `kill`, `stop`, `wait`, `remove`, `list`, `get`, `matching` | the verbs; `stop(&s, want, ms)` is SIGTERM, a bounded wait, then SIGKILL (a zero bound is SIGKILL at once), and gives `true` when SIGKILL ended it; `wait` gives `None` at the bound, never a guess |
| `logs`, `follow`, `follow_from`, `follow_from_limit`, `follow_tail`, `tail_offset` | the log of the payload's stdout and stderr; a follow polls each 100 ms until a terminal state, with one last read; `follow_from_limit(&s, want, out, start, limit)` ends with `Ok` at `limit` bytes, also while the payload runs, and gives the count. No read of a follow holds more than one piece of `stream::CHUNK`; `logs` gives the whole log as a `Vec`. Each read refuses a link at the log |
| `stream` | the log as a stream, one buffer of `CHUNK` (64 KiB): `open(path)` (`O_NOFOLLOW`; no file is `None`), `open_log(&s, want)` (the file and its length at the open), `tail_start(f, len, n)` and `tail_start_by` (the start of the last `n` lines by the rule of `tail_offset`, from reads back from the end), `copy_range(f, start, end, limit, out)`, `copy_tail(f, len, tail, limit, out)`, `Fault` (`Read`, `Write`: the caller names a closed output apart), `Capped` (a writer that passes `left` bytes, then refuses; `full`, `left`) |
| `new_id`, `generated_name(&s, id)`, `KILL_WAIT_MS` | a random id of 64 hex characters; `PREFIX_` and 12 characters of it |
| `table` | `Container<X>` (the fields of the crate; `of: X` flattened into the same JSON object, and `Deref` to `X`), `State` (`Created`, `Running`, `Exited`, `Dead`), `Table<X>`, `Any` (each unknown key kept), `read`, `update`, `reconcile` (writes only a change; on a store that the caller cannot write, no lock and no write; a record of `--rm` (`auto_remove`) whose launcher is gone goes from the table, then its directory goes, as at the end of its run), `reconcile_removed` and `Reconciled` (the reconciled table and each record of `--rm` that the reconcile removed, for the state of the consumer), `find`, `encode`, `decode`, `dir`, `lock_path`, `log_path`, `control_path`, `control_via_fd`, `contained`, `now` |
| `launcher::tree` | `descendants(proc, pid)` (the `children` files, else a scan of each `stat`), `parent_of(stat)`, `TREE_KILL_MS` (the bound of the kill of the tree after the end of the payload, 5 s) |
| `launcher` | `Launch { pass, log }` (the descriptors of the payload: 0 on `/dev/null`, 1 and 2 on the log; a writer to the log), `Payload { pid, keep }`, `EntryFailure { text, code }` (`coded`, `of`: the exit code of a failed spawn of the entry, 127 or 126 as docker gives them, carried on the ready pipe as a value), `start`, `signal`, `wait`, `WaitError { Gone, Failed }`, `exit_status`, the control lines `SIG` and `WAIT`. The launcher catches `sys::PROXIED_SIGNALS` from its first step until its block, and gives each caught signal to the payload after the block; the entry runs with the list unblocked, so a payload of `std::process::Command` takes no block of the caller |
| `lock` | `Lock`: `try_exclusive`, `exclusive`, `try_acquire(path, op)`, `try_acquire_noting` (a hook at the refusal), `acquire` (`ATTEMPTS` tries, `PAUSE` between), `fd`, `hand_to_payload`, `try_exclusive_existing` (a read-only open that makes no file); `is_read_only(&failure)` (`EROFS` or `EACCES`); `O_CLOEXEC`, closed in each child of `clone_fork`, an explicit `LOCK_UN` at the drop |

Each failure is a `pod_core::Failure` at `Stage::Host`. A failure of I/O
keeps its cause, with the text `PATH: CAUSE`. The classes: `Usage` (a
name in use, a state that refuses the verb, a prefix of two ids, a path
with a NUL, a start while a hold lives), `NotFound` (no such container), `Unavailable` (no launcher
listens, a fork failed, no slot for a lock, no pidfd for a hold), `TempFail` (a lock held after
the bound), `Protocol` (a table that does not parse, an answer of a
launcher that does not parse).

The crate reads no variable of the environment and prints nothing. A
caller that keeps other records in `root` gives their lock as
`table_lock`, so that the two writers do not interleave. A type `X` of
fewer fields than the file drops the others at the next write: use
`table::Any` to keep each key.

## Parity

Against podvm `crates/podvm-supervise` and `crates/podvm-image/src/store/files.rs`
at `27ae993`:

| Capability of podvm | Here |
| --- | --- |
| [x] The table, `State`, the record, the paths, the write by rename under a lock, `reconcile`, `find` | `table` (the fields of podvm are `X`; the version key is a setting) |
| [x] `create`, `kill`, `stop`, `wait`, `remove`, `list`, `get` | the same verbs, with `&Settings` in place of `&Store` |
| [x] `referencing` | `matching(&s, keep)` |
| [x] The logs, the follow, the tail | `logs` |
| [x] The stream of a log of PodUtils/podvm@T-2046 (`stream.rs` at `6ab9e93`): `CHUNK`, `Fault`, `open`, `open_log`, `tail_start`, `tail_start_by`, `copy_range`, `Capped`, and its 5 tests | `stream`, with `copy_tail`, `Capped::left` and `logs::follow_from_limit` new; `follow_tail` and the poll of a follow read through it (T-1045) |
| [x] The launcher: the double fork, the ready pipe, `/dev/null` stdio, the lock, the control socket through `/proc/self/fd`, the pidfd, the forward of each signal of `sys::PROXIED_SIGNALS` by the rule of the waiter of `pod-enter`, the waiters | `launcher` |
| [x] The fix of podvm#215 (`stop -t 0`): `WaitError { Gone, Failed }`, a zero bound, `KILL_WAIT_MS` | yes, with its test and a lifecycle step that fails without it |
| [x] The start of podvm: the probe, the rung, the plan of `podvm-enter`, the image hold, the devices, the ownership memo | the `enter` of the caller (stays in podvm) |
| [x] `table/memo.rs`, `MEMO_FD_VAR`, `MEMO_CHILD_FD`, `memo_path` | stay in podvm (the format of podvm-interpose) |
| [x] `Lock` of `podvm-image` | `lock::Lock`; the instrument of PodUtils/podvm@T-0215 is the `note` of `try_acquire_noting` |
| [x] `EXIT_RUNTIME_ERROR` | `Settings::failed_code` |
| [x] The tests: 13 unit tests of the moved parts, with their names (`a_table_without_the_userland_drive_still_parses` with `X`); the memo and tally tests stay in podvm | yes; 10 new unit tests; `tests/lifecycle.rs` runs 5 steps with real payloads |
| [ ] The kill of the tree that podvm asks (PodUtils/podvm@T-1655) and podrunner's shim (PodUtils/podrunner#23) | new here (T-162): the subreaper, `kill_tree`, `set_wall`, `end`; podvm's launcher takes it with the tag |

Differences: the status of a dead record says "the launcher was not
watching" (podvm: "podvm was not watching"); a removal checks its
directory against the directory of the containers, not the containment
gate of podvm's store; the times come from `pod_core::clock::rfc3339`
(the same form as podvm's `clock::now`).

## Adoption map (podvm)

| Old path | New path |
| --- | --- |
| `podvm_supervise::{create, start, kill, stop, wait, remove, list, get, logs, follow, follow_tail}(&store, ...)` | `pod_supervise::*(&settings, ...)`; podvm keeps its functions as calls with `settings(store)` |
| `podvm_supervise::referencing(&store, digest)` | `pod_supervise::matching(&settings, \|c\| c.manifest_digest == digest)` |
| `podvm_supervise::{new_id, tail_offset}` | `pod_supervise::{new_id, tail_offset}` |
| `podvm_supervise::stream::{CHUNK, Fault, open, tail_start, tail_start_by, copy_range, Capped}` | `pod_supervise::stream::*`; podvm drops `stream.rs` and its tests |
| `podvm_supervise::stream::open_log(&store, want)` | `pod_supervise::stream::open_log::<Detail>(&settings, want)` |
| `podvm_supervise::stream::follow_from(&store, want, &mut Capped, len)` and the check of `full()` | `pod_supervise::follow_from_limit::<Detail>(&settings, want, out, len, left)`; with no bound, `pod_supervise::follow_from` |
| `copy_log` of `podvm logs` (the tail, then the copy) | `pod_supervise::stream::copy_tail(f, len, tail, limit, out)`; podvm keeps its words for each `Fault` |
| `podvm_supervise::generated_name(id)` | `pod_supervise::generated_name(&settings, id)`, `name_prefix` podvm |
| `podvm_supervise::Error(String)` | `pod_core::Failure`; podvm keeps `Error` with `From<Failure>` (the text of the chain) |
| `podvm_supervise::EXIT_RUNTIME_ERROR` (125) | `Settings::failed_code`, podvm's value `EXIT_RUNTIME_ERROR` |
| `table::Container` | `pod_supervise::table::Container<Detail>`; podvm's `Detail` holds `image`, `manifest_digest`, `rootfs`, `rung`, `userland_exec`, `completion`, `completion_degraded` and `completion_note`; a literal puts them in `of` |
| `table::Table { podvm_containers, containers }` | `Table<Detail> { version, containers }`; `Settings::table_key` = `podvm_containers` keeps the file |
| `table::{read, update, reconcile, find, dir, lock_path, log_path, control_path}` | `pod_supervise::table::*` with `&settings`; podvm keeps calls with `&Store` |
| `table::update` under `store.lock()` | `Settings::table_lock` = the store's `lock` file |
| `table::{memo_path, MEMO_FD_VAR, MEMO_CHILD_FD, memo_fd_env, memo_fd_of, open_memo, ensure_memo_file, emulated_counts, EmulatedCounts}` | stay in podvm |
| `launcher::start(store, &c, record)` | `pod_supervise::launcher::start(&settings, &c, enter)`; podvm's `launcher::enter(store, record)` opens the memo and the devices, holds the image, builds the `Plan` and spawns |
| `launcher::{signal, wait, WaitError, CTL_SIGNAL, CTL_WAIT}` | `pod_supervise::launcher::*` |
| `podvm_image::store::Lock` | `pod_supervise::lock::Lock` (re-exported by `podvm_image::store`); `Lock::try_acquire`, `Lock::acquire` become podvm's `try_lock_at`, `lock_at` (podvm's errors, the note of PodUtils/podvm@T-0215 in test builds); `held.fd` is `held.fd()` |
| `LOCK_ATTEMPTS`, `LOCK_SLEEP` of `podvm-image` | `pod_supervise::lock::{ATTEMPTS, PAUSE}` (the same 100 and 50 ms) |
| `crates/podvm-supervise/src/launcher/supervise.rs` | leaves podvm |

## Tests

`cargo test -p pod-supervise`. The unit tests use a temporary directory
each. `tests/lifecycle.rs` and `tests/tree.rs` have no libtest
(`harness = false`): the launcher forks from the test process, and a fork
from a process with more than one thread can stop in a lock that another
thread held. Each skips with a line `skipping, REASON` on a host with no
`/bin/sh` or `sleep` (and `tree` with no `/proc`). `tree` runs a
grandchild that calls `setsid` and ignores SIGTERM: the kill leaves 0
processes; with `kill_tree` false the count is 1 or more (the positive
control); with no `/proc` the count is `unknown`; a wall bound of 800 ms
ends the tree within the bound and `TREE_KILL_MS`; the payload has the
`RLIMIT_FSIZE` of its starter; a payload that is the parent of the init of
a PID namespace and of a second process of it (an `unshare` of a user and
a PID namespace before its `exec`) ends with the count 0 in less than half
of `TREE_KILL_MS` (it skips with no user namespace;
`scripts/ci/userns-tests.sh` runs it with one). `foreground` (no libtest: a step forks)
runs a payload that the test reaps under a hold: `list` gives it `Up`
and `reconcile` keeps it; a second hold and a `start` are refused while
it lives; `kill` reaches it; `stop` with a grace of 10 s ends it with no
SIGKILL; a wait before `finish` gets the bound, and a wait at `finish`
gets its code, also after a `kill` of the reaped payload; a drop with no
`finish` writes `Dead`; a holder process that is killed leaves a `Dead`
record; a holder that blocks the list of the waiter in its own thread
after the start of the hold keeps each signal of it pending when it comes,
and does not end; a waiter of `pod-enter` with a hold gives a SIGUSR1 of
the process to the payload, and the record gets the code of the payload.
It skips on a kernel with no `pidfd_open`. `lifecycle` sends SIGUSR1 and
SIGHUP to a launcher: each reaches the payload, and the record gets its
code.

The end fields (PodUtils/podvm#343): a `start` again after an exit of 143
(`lifecycle`) and a hold again (`foreground`) give a `Running` record
with no exit code, end time, `end` or notice; each `Dead` record (a
killed launcher, a killed holder, a drop) has no pid; the unit test
`table::tests::a_new_run_clears_the_end_and_a_dead_record_names_no_pid`
checks both rules, also for a record with no lock file. The plants:
`supervise-t582-run-keeps-the-exit-code`,
`supervise-t582-dead-keeps-the-pid`,
`supervise-t582-launcher-keeps-the-end`.

## Sources

`SOURCES` lists each imported file of podvm with its blob, and the
`check-sources.py` check compares them with podvm's `main`. The file of
podvm that stayed (`table/memo.rs`) is a `skip` line.
