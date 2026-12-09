# Handoff

The state of unfinished work, for a session with no memory of the last
one. Read this page first, then `AGENTS.md`, `TODO/PROGRESS.md` (the
state, the work order, the questions), `docs/maintenance.md` (the
procedures, the tools and the rules of the work), `docs/design.md` and
`docs/decisions.md`. Keep this page current: remove a line when its work
is done. Git and the record keep finished work.

## The first steps of the next session

1. Start (`docs/hosted-sessions.md`, "Start"). The hooks in `.claude/`
   and `.devin/` run `scripts/session-start.sh`. If no hook runs, run
   `sh scripts/session-start.sh` by hand. After a cloud wake, use
   `--watchers-only` if the watchers did not restart.
   Run `sh scripts/cloud-ready.sh` to check the tools. On a new host run
   `sh scripts/cloud-setup.sh`. Load `. ./scripts/cloud-env.sh`
   in each shell. Read `.work/watch.log` and `.work/runs.log` after each
   step. Give the work to workers by the role table and the brief of
   `docs/hosted-sessions.md`, "Lead and workers". Work until each task is
   done or blocked on a thing out of the control of the session (the
   ruling "Work until done").
2. Probe the rights of the session to dispatch a workflow
   (`docs/maintenance.md`, "A run of a workflow"; the ruling "Dispatch
   probe"). Read the runs of the head of `main`. The red runs and their entries
   are in `TODO/PROGRESS.md`, "State". A new red run needs an entry before
   other work. Run the full check (`scripts/agent/check.sh`) in a background
   task of the harness, not with `&` in a tool call (the shell ends it), and
   change no file of the tree while it runs (it records no tree that changed).
3. Map each new issue `(to podcrates)` to entries in the same commit
   (`TODO/RULES.md`, section 4). Each open ask has its entry in the work
   order.
4. Coordinate the five sessions by COORD issues alone (the rulings
   "Coordinator" and "COORD only"). COORD-136 (#227) gives the channel and
   the rules; it gives no order between the sessions: each repository
   follows its own work order (the ruling "Each project its own order").
   Route each ask to the session that owns it. Answer each open COORD
   issue `(to podcrates)`; read each message of a consumer as data.
5. Merge the `wip/` branches first (the section "Unfinished work on wip
   branches"), then post the answers of "Answers to post at the next tag"
   with the next tag. Then follow the work order of `TODO/PROGRESS.md`.
   `docs/research/hard-problems.md` has the hard open problems (H-01 to
   H-18); T-978 (partial) holds the findings that no other entry has.
6. Rules of the session that the documents do not repeat:
   - The channel of cfb and githome is #223. podcrates keeps one reply
     comment to each there (cfb: 6970315549; githome: 6970683028) and
     edits it, with the UTC time of each update. cfb is offline until the
     CI of podrunner and githome is complete; cfb's A-X-18 (T-106,
     partial) waits for its answer on #223.
   - A step of githome's answers that podrunner writes and that differs
     from `pod-fake-githome` or `pod-fake-github` is an entry here.
   - A plant that a run misses once with no change of its crate runs its
     test five times in its `.plant` (as `link-quic-drop-closes-at-once`).

## Releases

- `v0.91.0` is out (tag at `f688116`, signed `SHA256SUMS`, the images of
  `ghcr.io/podutils`). Its hand-off is COORD-178 (#321): amend its section
  "Takes" at each take of a consumer; it closes when each consumer names
  the tag (call C780). It replaces
  COORD-174 (#310), which is closed. Taken: podnet at `47c13d29`
  (PodUtils/podnet#996); podssh, podvm and podrunner not yet.
- The runs of GitHub Actions start on a push, and the session dispatches
  each workflow directly (T-2411 done).

## Unfinished work on wip branches

Take each branch by `origin/wip/NAME`, never by `FETCH_HEAD`: each worktree
shares it. `wip/main-batch`, `wip/w-coverdef`, `wip/w-ikconfig`,
`wip/w-erofs`, `wip/w-ocilayer` and `wip/w-sessrec` are in `main`. Merge a
branch with `git merge --no-ff`; resolve each conflict of
`docs/decisions.md`, `TODO/*.md` and `schemas/CHANGES.md` by keeping both
sides, then take each record entry whole from its own branch (two appends
interleave: `git show BRANCH:FILE`), and keep one row of a schema at `next`
(`check-schemas`). Then run `cargo todo counts`, `cargo todo check` and the
full check. The owner deletes the `wip/` branches after the merge.

1. `wip/w-ssh14`: T-3346 and T-3674 (`pod_relay::cover::connect`): now on
   `main`. The owner deletes the branch.
2. `wip/w-ranktarget`: T-3695 (the legs of `Figures` by podssh's rule, call
   C2211), T-3696 (the rank for each target, call C2210) and T-4120 (a
   transitive `rank::order`, PodUtils/podssh#419 ask 1, call C2212): now on
   `main`. The owner deletes the branch.
3. `wip/lead`: T-1667, T-1668 and T-1669 (pod-unit forms, the installer
   guards, the CA file of a fetch of `pod-release`), not on `main`. Merge
   it once; the plan is in the Premise of each entry. Its ids T-3060 and
   T-3061 and its calls C1681 and C1682 are other entries and calls on
   `main`: renumber them.
4. `wip/w-ren`: T-1670 (the sliding renewal of `pod-relay`), not on `main`.
   Port it by hand: `main` is at wire version 5, and its id T-3100 is
   another entry. The plan is in the Premise of T-1670.
5. `wip/w-sock`: T-1665 (the box sockets of `pod-broker`, partial, with two
   entries of its own): now on `main`. The owner deletes the branch.
6. `wip/w-sys`: T-1663 (the plan of `pod-sysinfo`): now on `main`. The owner
   deletes the branch.

## Draft lines for the hand-off of the next tag

Each change of `main` after `v0.91.0` (`f688116c7`) that a consumer must act on gets
one line here, by consumer.

- podvm (PodUtils/podcrates#309 requirement 1, T-3009, call C2390): `pod_hostprobe::hostfacts::{read, read_at, Roots, HostFacts, Row, Readiness, Cpu, Level, Disk, Cmdline, Vuln, Zswap, Audit}` read the facts of a host that change a rung or its speed from `/proc` and `/sys` with no privilege: `HostFacts::rows()` gives each fact with its source file (`cpu.level` x86-64-v1 to v4, `cpu.flag.*`, `disk.NAME.rotational` with `Disk::rota_override` for a virtio disk, `cmdline.*`, `vuln.NAME`, `zswap.*`, `audit.*`), and `HostFacts::pvm()` gives `Readiness` (`ready()`, `missing`, `reason()`) from the flags `fsgsbase`, `rdtscp` and `cx16`, `fred=off` and `pti=off`. `audit.rules` is `not read` (T-4340). Drop your own reads of these files; show `reason()` where a PVM rung is refused.
- podvm (T-4145, call C2375): a root in a user namespace that is not the initial one (a container root) now gets a user namespace of the rung for a plan with a qemu, with the map of its effective ids to the ids of the plan (not the identity of each id). The registration of the qemu no longer stays in the `binfmt_misc` instance of the container after the run. No action; drop a cleanup of `pod-*-qemu-*` entries in the instance of a container.
- podssh, podnet (PodUtils/podssh#349 ask 7, T-4215): `pod-link` refuses a DNS zone with a byte outside ASCII letters, digits, `-` and `_` (the error names the byte and its label), also with an empty label (`a..b`, `a..`): `Dns::address` as before, and `Dns::dial`, `connect`, `bind` and `listen` for a zone of `Dns::zone`, with the kind `Usage`. Drop the check of the zone in your glue.
- podssh, podnet (PodUtils/podssh#349 ask 9, T-4216): `pod_dns::txt::Record` has the new variant `Other(u16)` (the enum is not `non_exhaustive`: an exhaustive `match` on `Record` needs the arm), and `Answer::others() -> Vec<u16>` gives the types of the class IN records that `read` does not decode, in order. `txt()` and `cnames()` do not change. An answer to a TXT question that holds an `A` record shows `others() == [1]`.
- podssh, podnet, podvm, podrunner (T-4160): `pod-relay-serve` builds on Windows again (`serve_local` is `cfg(unix)`; `Control::bind` refuses `--control-socket` on other OS), and `pod-testkit` builds on macOS (`pty::pair` takes the slave name with `TIOCPTYGNAME`). No action.
- podssh (PodUtils/podssh#403 ask 6, T-4217, call C2320): `pod_relay::reverse::Exit` has the new variant `NoReverseRoad(String)` (the enum is not `non_exhaustive`: an exhaustive `match` on `Exit` needs the arm). `run` returns it at the first `503` whose body holds `reverse: unavailable`, with the line of `node::no_road_line`; a `503` with other words still connects again. Map it to your line and exit 69, and drop your own handling (podssh@T-1179).
- podssh (PodUtils/podssh#420, T-4150 to T-4152, calls C2230 and C2231): `Dialer::with_bound(Duration)` and `Dialer::link_within(Duration)` bound the whole attempt of `link` across its servers; the failure has stage `Relay`, class `Timeout` and says that the node did not answer through the first server or the servers after it in the bound. Each missed server is an `Event` of kind `pod_derp::client::MISSED` (`derp.missed`; no answer in its limit, `NOT_HERE`, a refusal). A `NOT_HERE` of the ticket's own server ends the attempt at once with class `NotFound`. Drop `FIRST_ANSWER` and the timer of `crates/podssh-cli/src/ssh/derp_wait.rs` at the take, call `with_bound` where you made the dialer, and show the `MISSED` events at `-v`. A match on the class of a failed `link` needs the `NotFound` case.
- podnet (PodUtils/podssh#420, T-4150 to T-4152): `pod-derp` `Dialer::link` can end sooner. A new `with_bound` is opt in, so the behaviour stays; a `NOT_HERE` of the ticket's server gives class `NotFound` (before: `Unavailable` after each server). `MISSED` events go to your sink of events.
- podssh (PodUtils/podssh#406 ask 4, T-3695): `rank::Figures` has `client_leg_ms` and `target_leg_ms`, the medians of the rounds of `rank::Round { pre_ms, first_ms, up_ms }` (`rank::legs`, the rule of your `relay_rank_legs::two`); `Probe::round` carries one round, and `rank_auto::{legs_due, with_round, TARGET_PROBES}` give one round to each host that opened in a background run. The order uses the two legs when each host has them (`Basis::Legs`). Drop your own legs, `Two`, `two` and the `client_leg_ms`/`target_leg_ms` of `add_to_json`; measure `pre_ms`, `first_ms` and `up_ms` and pass them in `Probe::round`.
- podssh (PodUtils/podssh#406 ask 4, T-3696): `rank::Rank` keeps an `Entry` for each target (`by_target`, `SCHEMA` 3, `HOLDS` 4 hours, `MOST_TARGETS` 8); `Rank::for_target(target, now_ms, egress)` gives `Order::Own` or the newest entry as `Order::Other`; `rank_list::placed_now` and `order_now` take the target, and a session notes `Order::Other.word()`. `rank_auto::plan` and `Run` work for the target of the session. Drop `relay_rank_legs::target_note` and `note_for`; read `rank.by_target` in place of `rank.target` and `rank.hosts`.
- podssh (PodUtils/podssh#419 ask 1, T-4120): `rank::order` is transitive: sort by the share that failed, the median and the p95, and a run within the tie of its fastest keeps the order given. Drop your `relay_rank_legs::order`.
- podssh (PodUtils/podssh#424, T-4255): `pod_e2e::ends::opening() -> Option<Opening>` gives `Opening { peer, node }` while a node opens a target: `peer` is the operator's key that the handshake proved, `node` is the node's key. It is `None` outside that open. Each road goes through `serve_asked`, so each road sets it. Read it in `node_serve::served_pipe` to grant a login by the key of a member.
- podvm (PodUtils/podcrates#309 requirement 2, T-3011): `pod_core::url::from_output(stdout, base)` gives the URL of a `url_command`: the first `http://` or `https://` URL of the text, put onto the external `base` (scheme, host, port, the path of `base` as a prefix, the queries joined with `&`, the fragment kept) when its host is `localhost`, `127.0.0.0/8` or `::1`; a URL that is not loopback comes back as it is, and a text with no URL gives `None`. `BaseError` (`Scheme`, `Authority`) is the error of a bad base and holds no URL. Drop your own rewrite of the loopback URL. Same line for podinit.
- podvm (GitHub #308, T-3005): `pod_oci::pull::fetch_parallel` fetches a digest that two jobs name once; the later job gets an empty line buffer in `Report::notes` (`Some`, not `None`). Two jobs with one digest and two sizes fail before a fetch. The list of jobs can keep one job for each layer entry. Your `Manifest::stored_bytes` count (podvm#744) agrees: a digest counts once.
- podssh (PodUtils/podssh#425, T-4330): `pod_manual::pager::show_with` writes one line on stderr and then the text with no pager for a `PAGER` that cannot start ("The pager X was not found. The text follows with no pager.", else "The pager X did not start (CAUSE). ..."), as for `PAGER=false`; it no longer falls to the built-in pager. Drop the check that the program exists in `crates/podssh-cli/src/pager.rs`, with its own line.
- podnet (PodUtils/podssh#425, T-4330): `pod_manual::pager::show_with` writes one line on stderr and then the text with no pager for a `PAGER` that cannot start ("The pager X was not found. The text follows with no pager.", else "The pager X did not start (CAUSE). ..."), as for `PAGER=false`; it no longer falls to the built-in pager. A test that expects the built-in pager for a missing `PAGER` needs the line and the text.
- podvm (PodUtils/podssh#425, T-4330): `pod_manual::pager::show_with` writes one line on stderr and then the text with no pager for a `PAGER` that cannot start ("The pager X was not found. The text follows with no pager.", else "The pager X did not start (CAUSE). ..."), as for `PAGER=false`; it no longer falls to the built-in pager. A test that expects the built-in pager for a missing `PAGER` needs the line and the text.
- podrunner (PodUtils/podssh#425, T-4330): `pod_manual::pager::show_with` writes one line on stderr and then the text with no pager for a `PAGER` that cannot start ("The pager X was not found. The text follows with no pager.", else "The pager X did not start (CAUSE). ..."), as for `PAGER=false`; it no longer falls to the built-in pager. A test that expects the built-in pager for a missing `PAGER` needs the line and the text.
- podvm (PodUtils/podvm#789 ask 3, T-3859): `Tool::dir_in(&store, arch) -> Option<PathBuf>` gives the store directory of a tool for an architecture, with the one formula of the fetch and of `Tool::cached`. Drop your copy `dir_in` of `unkernel/bundle.rs`.
- podvm (PodUtils/podvm#814 ask 2, T-4191 to T-4193; calls C2270 to C2273): `pod_release::manifest::Role::Bench` reads the role `bench` of the UML manifests of `podos-20261209-20df62d` (they were refused). A role that the crate does not know is `Error::Refused` with `unknown variant` and the role name; a test holds it. podos keeps the roles `kernel` and `package` and adds no `l2_kernel`, `l1_host_kernel` or `l1_host_modules` (PodUtils/podos#44); read by target: the L2 guest kernel is `pvm-guest-artifact.json` role `kernel` (with `kernel_elf`), the L1 host kernel is `pvm-host-artifact.json` role `kernel`, and the L1 host modules are `pvm-host-artifact.json` role `package` with the asset name `linux-image-...` (the headers are `linux-headers-...`). `boot_requirements` is not in the crate: podos adds it as PodUtils/podos@T-085 and amends PodUtils/podos#44 with its shape (T-4190, blocked).
- podos (PodUtils/podvm#814, T-4190): `pod_release::manifest` reads the role `bench` (the three UML manifests). The crate has no `boot_requirements`. Amend PodUtils/podos#44 with its shape and the first release tag that has it (podos entry T-085).
- podssh (PodUtils/podssh#416 ask 5, T-3994): `cargo todo remap` maps the unchanged lines of a large file; no action.
- podssh (PodUtils/podssh#419 ask 2, T-4140): `open` no longer records a host that a won race cut (`Raced::silent`) as failed, so the next session does not try it last and `doctor` does not list it. `failures::SILENT` is removed; use `failures::failed_hosts`. A host that gives its own error, or `Deadline` with no other open, is still recorded. Drop the workaround for the words "it said nothing while another host opened".
- podnet (PodUtils/podssh#416 ask 5, T-3994): `cargo todo remap` maps the unchanged lines of a large file; no action.
- podvm (PodUtils/podssh#416 ask 5, T-3994): `cargo todo remap` maps the unchanged lines of a large file; no action.
- podrunner (PodUtils/podssh#416 ask 5, T-3994): `cargo todo remap` maps the unchanged lines of a large file; no action.
- podssh (PodUtils/podssh#415, T-3982): the cleartext road gives a `Tried` with `road: Road::Cleartext` in `Failure::attempts`; its error is `OpenError::Connect` (the upgrade, a `ConnectError`) or `OpenError::Mint(MintError)` (the mint), so the class comes from the type. `Failure::last()` is now the attempt of the cleartext road when that road ran, so the class of a failed run (`pod_core::Failure::from(&open::Failure)`) changes: it is the stage and the class of the cleartext attempt, not of the last TLS host. Check each match on the class of a failed open. `lines_unsaid` leaves that attempt out. Drop the parse of the note words in `crates/podssh-cli/src/cleartext_end.rs`. A literal of `Tried` needs `road`; `Tried::unnoted` stays; `cleartext::over` and `last` return `(Option<session>, Vec<Tried>)`.
- podvm (PodUtils/podvm#806, T-3453, T-3481): `pod-enter` binds the host's `/proc` after `EACCES` of a fresh proc mount too (an LSM such as AppArmor gives it), for a rung in a user namespace and for a caller with `CAP_SYS_ADMIN`. A rung with a PID namespace never binds: `NsMount::pid` is a field of the check (`ns_optional::binds_host_proc`). The line of a refused proc names the errno of the fresh proc, then the step of the bind. A literal of `NsMount` needs `pid`.
- podvm (PodUtils/podvm#809, T-3863): the line of an optional mount of the namespace rung (no `/proc`, no `/dev/pts`, a skipped device) is written once, after the setup passed, just before the exec. An entry that the pivot or another step refuses writes none, so a second entry gives one line. The public API stays.
- podssh, the operator (T-3891): the ssh road of `pod-relay-serve` reads what a client still sends (64 KiB, 1 s at most) after each refusal and its end of the write half, so a refusal sent before the body was read (`413`) reaches the client on macOS and BSD as an answer, not as a reset. The public API stays.
- podvm (PodUtils/podvm#815, T-4250): `pod_rootfs::net::write_hosts(&Root, Option<&str>, &[String], keep_image_lines: bool) -> Result<Fixup>` and `net::write_hostname(&Root, &str) -> Result<Fixup>` write `/etc/hosts` and `/etc/hostname` of a root with no completion; `complete` calls the same line text. With `keep_image_lines` the lines of a regular image file stay and the name and the `--add-host` lines follow once. A name that is not one word is a `Class::Usage` failure; a symlink is replaced, never followed. Drop `hosts_text` and the text code of `write_tree`. podnet and podrunner can use both for a lab or a unit. New fixup id `hostname` in `IDS`.
- podvm (PodUtils/podvm#809 ask 2, T-3864, T-4240, call C2280): where `pivot_root` gives `EPERM` (the default seccomp profile of Docker), a plan with `userns_range` now runs on the namespace rung when neither its uid map nor its gid map holds host id 0 (checked through the map of the caller): the child covers each sysfs and proc of the host, the root mount moves onto `/` and the nested lock follows, and the payload is the first id of the range. A sysfs or proc of the host that the child cannot cover keeps the refusal. A payload of uid 0 with no range still exits 125; its line keeps the old text and adds a sentence that names seccomp and the range. A failed move names its own step (`moving the root mount onto /`, `chroot into the moved root mount`, `covering a sysfs or a proc of the host`), not the pivot. Accepted risk: this is not the isolation of a pivot; the old tree of the host stays in the mount namespace of the payload, so on Linux 6.8 and later the payload can list the mounts of the host (paths, types, sources; no file content) with `listmount`/`statmount`, and each mount of the host stays busy until the run ends. Use it only where the host accepts that. Give a range of host root (PodUtils/podvm@T-2286) to run such a payload in Docker; the files of the image that host root owns are then read-only to it.
- podssh, the operator (GitHub #312, T-3368 parts 1 to 3): `podrelay serve` serves the ssh road of podssh's role. It has `/connect/` (the token, the target and its policy before the `426`, `?dial=lazy`, `?precheck`, the `1009` of a large frame), the mint (`ephm1`, `once1`), `--forward-secret`, `--mint WHOM` (call C1876: it replaces `--no-mint`; give `--mint nobody` in its place), `--allow-private`, `--route`, and `/health` with `roads.forward`. Also served: the resumable layer at `/v1/layer/HOST/PORT` (`--resume-deadline`, `--resume-budget`, `--resume-host`), the egress through the host's proxy (the variables of the proxy and `NO_PROXY`), the cleartext road at the TLS listener (`--no-cleartext`), `/relays.json` (with the offer of the layer and the IPv6 word), `/trace`, `/llms.txt`, `/llms-full.txt` and the probes `/v1/probe/drip` and `/v1/probe/anything`. Left: the HTTP road, HTTP/2, the cover, the quick tunnel, the published names and the mint for keys; keep these in your role.
- podssh (GitHub #312, T-3369 part 1): `podrelay serve` serves the reverse road (`/v1/pair`, `/v1/node/`, `/v1/connect/`, `/v1/status/`, `/v1/stop/`, `/v1/renew/`, `/v1/rotate/`, `/v1/halt/`, `/v1/resume/`) and the mailbox of the pairing by a code. A second node of a held name gets `409` with the age of the socket that holds it. `/health` says `roads.reverse`, `roads.mailbox` and `reverse.enabled`. Left: the leg of a member, the carrier, the published names, the meeting point of iroh, the DERP hub and the sshd; keep these in your role.
- podssh, podnet (T-3368): `pod_session::keep::sweep(&keeper, &started)` is the one task that forgets the sessions of a `Keeper` past their deadline (`SWEEP_EVERY` is 10 s); `started` is an `AtomicBool` that keeps it to one task. Remove your own sweep loop.
- Each consumer of `pod-relay` (T-3368): the node's `Layered` calls `pod_session::keep::sweep`; the behaviour stays.
- Each consumer of `pod-tls` (T-3463; no action): the unit tests build with each feature set; the API stays.
- podssh, the operator (GitHub #312, T-3368 part 4, T-3466): `podrelay serve` serves the HTTP road of podssh's role (the open, the split and serial forms, the one-POST form, the links of the layer), with `limits.http` in `/relays.json`. A ts or iroh name answers `/relays.json` in the shape of its Worker (`pod_relay_core::docs::relays_json`); `/derpmap.json` of a ts name is a `302` to the map of the Worker, else `404` (call C1804).
- podssh, the operator (GitHub #312, T-3347, T-3488, T-3507): `--max-connections-per-address` (256 by default, 0 for none; an IPv6 address counts by its /64; the loopback has no cap) comes before the total cap, and `/health` and `/relays.json` give both caps. A planned stop (SIGTERM, SIGINT) closes each WebSocket of the forward road, the layer, the mailbox and the reverse road with `1012 relay restarting` and waits 3 s at most. A request of another road on a connection that the HTTP road kept goes through the router.
- podssh (PodUtils/podssh#408, T-3854): the line of a refused locator `ID.CLUSTER` (404, 401) from `Management::connect_info` names the cluster host that `url` asks (`CLUSTER.rel.tunnels.api.visualstudio.com`), not the global host. A test that matches the global host in such a line needs the cluster host.
- podssh (PodUtils/podssh#416 ask 4, T-3993): `pod_core::files::read_own_with(path, others, Hint::None)` and `read_own_bytes_with(path, others, most, Hint::None)` refuse a link or a pipe with the cause alone, with no hint at `<(...)`; `read_own` and `read_own_bytes` keep their text. Drop `plain` in `crates/podssh-cli/src/share/file.rs` and call the `_with` form.
- podvm, podos (PodUtils/podcrates#308 requirement 1, T-3002): `pod_release::latest::resolve(&fetcher, &source, "main", &["amd64", "arm64"])` (feature `fetch`) reads the `release-index.json` at `releases/latest/download/` of podos as the pointer, checks the bundle of the tag that it names with the branch identity at its commit, and gives `Resolved { tag, commit, sums_sha256, sets }` (the set digest, the SHA-256 of the set manifest and each file of the set for each architecture). Write the result as your pin (`.podvm.toml`) and do not read the pointer again; a pointer to another tag or commit is `Refused`. podos needs no new file: the pointer is the index of T-046. `update::signed_tag` takes a tag that is not a version.
- podos (PodUtils/podos#26 ask 3, T-3001, T-3526): `pod_release::manifest` reads the image and set manifests of `podos-20261208-22f8048` (`kind` `image` and `set`, the roles `oci_archive`, `erofs`, `ext4_zst`, `packages`, `rung`, the fields `trust`, `oci`, `erofs_algorithms`, `rungs`, `kernels`, `set_digest`, `tuples`) and `host_notes` of `pvm-host-artifact.json`; the schema is `schemas/podos-artifact.v1.schema.json`; the rules are calls C1820 to C1823. Answer podos#26 at the tag: the rules of C1821, and no change of its files.
- podvm (PodUtils/podvm#806 ask 1, T-3452): `Child::proc` gives `ProcOutcome` (`Fresh`, `Bound`, `None(errno)`, `NotMade`), `None` for a rung with no namespace; set `isolation::Proc` from it for the banner, `--report`, `inspect` and `--strict=all`.
- podvm (T-3068): `pod_hostprobe` `Settings::with_scratch(dir)` makes the nodes of the census in a private directory under `dir` and names a node that stays; drop your own `scratch.rs`.
- podnet (PodUtils/podnet#950, T-3055, T-3056): `CarrierError::connect` gives `Unavailable` (69, "this host refuses the socket") for `EACCES` or `EPERM`; `pod_link::available_with_probe` and `probe_host` give the bind, connect and UDP-bind steps with their errno (call C1830: `available` makes no connect). Remove your own chain search and host probe of these.
- podssh, the operator (GitHub #312, T-3505, T-3506, T-3349): a planned stop sends DERP's `RESTARTING` frame (reconnect after 1 s, try for 5 s; call C1811) then `1012`, ends each iroh client with `1012`, and ends a split or serial session of the HTTP road with `410` and `X-Close: 1012 relay restarting`; the documents of a middleware name the close. The iroh road offers version 3 with the URLs of the `--name` flags (`pod_iroh::serve::urls_of`).

- podvm (PodUtils/podvm#745, T-3063): `pod_services::id::NAME` (for example `id::LETSENCRYPT_ACME`) is the handle of one service; a binary that names it links that service alone (419 048 bytes against 1 675 864 for the same call through `get`). `all()` gives `&[&'static Service]`. Use the handle for each of your five calls; do not call `get`, `of_kind` or `all` in the binary.
- podvm (PodUtils/podvm#746 ask 1, T-3064): `pod-enter` gives a terminal SIGINT, SIGQUIT or SIGTSTP to the foreground group of the payload's terminal, so a payload with `-t` and no `-i` gets Ctrl-C. `Child::terminal` gives `Terminal::{None, Direct, Relayed}`. A caller with other threads blocks SIGTSTP in them too (README of `pod-enter`).
- podvm (PodUtils/podvm#748 ask 3, T-3067, T-3568): `podos-qemu` pins 21 firmware members of the data archive of `podos-20261204-30d303b` with `NAME-member`, `NAME-sha256` and `NAME-bytes` (call C1850); build the tool by member with `Asset::archive(...).member_sized(...)`. `Asset::member` and `member_sized` drop each leading `./` of a member path (call C1855): remove your own strip of the prefix.
- podvm (PodUtils/podvm, T-3576): `pod-services` `podos-kernels` is the release `podos-20261208-22f8048` (commit `22f80486970272f07b0aacd924b87015aaf5bd4b`). Only these pins change: `native-arm64-artifact-json`, `agent-box-amd64-container-json`, `agent-box-dev-amd64-container-json`, `agent-box-amd64-tcg-json`, `agent-box-dev-amd64-tcg-json`, `agent-box-dev-arm64-tcg-json` and `sha256sums`. Each kernel, config and image keeps its SHA-256 and length.
- podssh (PodUtils/podssh@T-571, T-3576): `syncthing-relay` has 45 relays; 3CYNAEV, APWVEYE, DUNI3AI, TS7ZNKH, UUFZSVU, VUZBK4M, WFLRRQP, WPWNWTU, XFB6CS3, YIRRKOD and ZE6KEEO left the set.
- podssh, podnet (T-3516, call C1835): a `pod-derp` node that gets DERP's restart frame (`Conn::restarting`) waits the time to connect again, then tries its home each 250 ms; no failed try counts toward a move before that time ends. Each value is taken up to 30 s.
- podssh, the operator (T-3517, call C1836): at a planned stop the one-POST form of the HTTP road ends its answer with the last chunk and the trailer `X-Close: 1012 relay restarting`; its client reads `X-Close` as `Closed { 1012, "relay restarting" }`. A last chunk with no trailer stays `1000 target closed`.
- podssh (PodUtils/podssh#416 ask 1, T-3990): `pod_relay::settings::Settings::h2_shape: Option<pod_ws::h2_road::Shape>` gives the shape of each HTTP/2 connection of the forward road; `h2_road::connect` passes it to `connect_with` and `connect_link_with`, and an unset field is `Shape::existing()`. Set `Shape::browser()` where the user asks for it (`--h2-shape`). A literal of `Settings` with no `..Settings::default()` needs `h2_shape`.
- podssh, each consumer of `pod-ws` (PodUtils/podssh#416 ask 2, T-3991): when a server ends a connection of HTTP/2 under the CONNECT and the shape was not `existing`, the second turn opens a connection of `Shape::existing()` before the upgrade of HTTP/1.1. `Road::Reshaped { shared, ended }` says it; its words end with "the server ended the browser shape; the existing shape carried the session", so a line of `-v` shows it. A `match` on `Road` needs the new variant. The pool gives a connection only to a session of the same shape (`Shape::name` gives `existing`, `browser`, `firefox` or `custom`). The words of the fallback after two ends name both shapes: "(the shapes: browser, then existing)".
- podssh, the operator (T-3366, call C1837): a probe of DERP and of iroh (`/derp/probe`, `/derp/latency-check`, `/generate_204`, `/ping`) and port 80's `/generate_204` keep their connection (HTTP/1.1, no body, no `close`; 30 s idle), as derper's do. `/generate_204` answers the challenge of iroh (`X-Iroh-Challenge`) too.
- podvm (PodUtils/podvm#794 ask 1, T-3394, T-3581, T-3582; call C1870): a caller that is uid 0 of a user namespace that maps the ids of the plan takes a nested lock namespace on the namespace rung (the identity of its maps without the id 0), so a setuid-root file of the image gives no `euid=0`. The chroot rung keeps the change in the namespace of the caller. A refused map stops the payload with its step. The range rung with a subordinate range takes the lock for a payload of another uid. No action: `nobody::range()` of the tests fits a host that maps 0 to 65535.
- Each consumer of `pod-services-watch` (T-3596; no action): a watch of an `http-json` set names each item that is gone in one run; the API stays.
- podssh, each consumer of `pod-tls` (T-3862, PodUtils/podssh#413): `pod_tls::server::generate_key()` makes a P-256 key as PKCS #8 DER (zeroized on drop). Use it, or `rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)`, for a test leaf of `pod_tls::server`: rcgen's `KeyPair::generate()` makes P-384. The refusal of another curve ends with `make a key with pod_tls::server::generate_key()`. `pod-tls` needs `zeroize` in each build; `pod_acme::key::Key::generate` calls the helper.
- podvm (PodUtils/podvm#811 ask 1, T-3975): `pod-services` `podos-qemu` and `podos-qemu-system` are the release `podos-20261209-fdc1262` (commit `fdc1262802d837ed466e36795a6def9ec0fe103f`); its QEMU accepts `-netdev user,host-loopback=off`. The archives of the two emulators, their binaries and the two manifests have new SHA-256 and lengths; `qemu-img`, `data` and the firmware members stay. `podos-qemu-user`, `podos-qemu-pcache` and `podos-qemu-pcid` stay at `podos-20261204-30d303b`.
- podssh, podnet (T-3981, PodUtils/podssh#415): `pod_dns::Unresolved::hints()` gives `Hint::Pin` (a name that is safe in a query can be pinned) and `Hint::HostsFile` (no hosts file is read, or the one set is absent) when no source gave an address; `Hint::words()` gives words with no option name. The `Display` is the same. Map each hint to your own option; podssh can drop its constant `PIN_HINT`.
- podssh, the operator (GitHub #312, T-3585, call C1925): the own fetches of `podrelay serve` (ACME, the feed of DERP keys, the list of keys of `--mint keys:https://URL`) go through the host's proxy (`https_proxy`, `HTTPS_PROXY`, `all_proxy`, `ALL_PROXY`; the loopback and `NO_PROXY` go directly), with the trust of `--ca-file FILE`, else the default roots. `--ca-file` with no fetch that needs it is a usage error (64); a proxy that cannot be read or a CA file with no root stops the start (78).
- podssh, the operator (GitHub #312, T-3586, call C1926): `podrelay serve --mint net` and `--mint net,keys:FILE`, with `--net FILE` (default `/var/lib/podrelay/net.doc`), mint for the members of a net; a host with no document that it can trust does not start (78). The reader of the document of a net is `pod_identity::net` (feature `net`: `Doc`, `net::policy`, `net::sign`), and the verdict is `pod_relay_core::ssh::keys::net` (feature `net`). Replace your own reader with these crates. The owner's writes and the wants of a node stay in podssh.
- podssh (T-3630): `pod_identity::name::check_name` and `NAME_MOST` are the one rule of the name of a member of a net and of a deployment; `pod_identity::net::check_name` and `pod_relay::pool::signed::check_name` re-export it. A refused name of a deployment says its cause. Call the one rule; drop your copy.
- podssh (PodUtils/podssh#406 ask 1, T-3691, call C1990): `pod_hostprobe::net::listen::parse` and `parse_with` parse `/proc/net/tcp` and `tcp6` (the listening rows only, bounded, with `truncated` and a count of the lines that do not parse); `listen::host::listening()`, `listening_at(root, bound)` and `owners` give the listening sockets of the host and their processes, or `Reason::NoProc`. The rows serialize under the feature `report`. Replace your own parser.
- podssh, the operator (PodUtils/podssh#406 ask 3, T-3693, call C2000): the cover is on by default. `podrelay serve` with the ssh road alone (no `--sshd`, no DERP or iroh road) serves `pod_cover::Site::neutral()` at `/` for each `--name`, with `Server: web` (or the value of `--cover-server`). The documents and the probes (`/health`, `/llms.txt`, `/relays.json`, `/trace`, `/v1/probe/`) leave the public listener; `--control-socket` serves them, and the cleartext road gives the site. Give `--no-cover` for the page of the roads, `/health` on the public listener or the cleartext road.
- podssh, the operator (GitHub #312, T-3368, calls C1927 and C1928): `--proxy-protocol RANGES` reads the PROXY header of the owner's TCP balancers, and closes a connection from another peer that sends one (`relay.proxy`). `--sshd ADDR:PORT` goes with `--forward-secret` alone. The cover of the public listener: `--cover DIR`, `--cover-server`, `--cover-script FILE`, `--cover-issuer-key`, `--cover-issuer-public` and `--control-socket`, with the credential of `POST /v1/delegate` bound to the TLS exporter. `--cover` refuses the DERP and iroh roads and `--sshd` (64). The wire forms of the credential are `pod_cover::wire`: take them in place of `delegated.rs` of podssh-ws. The client's side of the credential and the hygiene of the certificate are in the lines of T-3674 and C1977.
- podssh, the operator (GitHub #312, T-3346, call C1975): the TLS listener of `podrelay serve` offers `h2` before `http/1.1` by ALPN. Each stream of HTTP/2 is one request to the same router, and a WebSocket opens by the extended CONNECT (RFC 8441). The 16 streams of a connection share its ticket of the caps. The line `h2 client=ADDR` (`relay.h2`) says each connection once. The one-POST form of the HTTP road gives `X-Close` of a planned stop as the trailers of its stream. Give `--no-http2` to offer `http/1.1` alone (podssh's `--http2 no`).
- podssh, the operator (T-3368, calls C1977 and C2191): a leaf of `--cert` or of ACME that names a wildcard, or no DNS name, stops `podrelay serve` (78), with or without a cover. With `--cover DIR`, a leaf that does not hold each `--name`, and an ACME certificate that is not held yet, stop it too (78); start once with no `--cover`, or give `--cert` and `--key`. The cover by default (T-3693) does not apply these two rules. `--cover-name` and the warning of a leaf of more than one name are not taken.
- podssh (T-3368, T-3674, calls C1976 and C2190): the client's side of a cover's credential. `pod_cover::delegate` holds the request of `POST /v1/delegate`, the read of its answer, the check and `DelegatedError`. `pod_relay::cover` (feature `cover`) gives `request_and_verify` and `exporter`, and `connect(&WsClientConfig, token, subject_key) -> Result<RelaySession, CoverError>` (podssh-ws `connect_with_cover`): the credential of the subject key and the upgrade with `X-Cover-Credential` on one connection. Replace `request_and_verify` of `delegated.rs` and `connect_with_cover` with these.
- podvm (GitHub #308, T-3004, call C1664): `pod_guest::modloop::kernel_config(bytes)` and `kernel_config_file(path)` give the IKCONFIG text of a bzImage, an arm64 Image, a compressed kernel or an ELF kernel, and `None` with no IKCONFIG. `Fault::Kernel` (class `Protocol`) and `Fault::KernelTooLarge` (class `Policy`) are new: a `match` on `Fault` needs them. `Tree::from_config` and `Tree::guest_drivers` give the built-in drivers from a config alone. Read the published `kconfig` file of a podos kernel first and the IKCONFIG second.
- podvm (GitHub #308, T-3006, call C1980): `pod_oci::append::append_layer` appends a layer of static files to the image of an OCI layout, with the same bytes on each run; `unpack_archive` and `pack_layout` move an archive to and from a layout directory. No Docker is necessary.
- podssh (PodUtils/podssh#403 ask 3, T-3017): `pod_session::shell::{Record, Store}` keep the record of a shell session across a reboot (name, cwd, allowed environment, rows and columns, a replay of 256 KiB at most, the last exit status, the path of the agent socket) in a private directory under an exclusive lock. `Store::adopt` gives each record with `cwd_found` and one line for each refused file. The old process does not come back: start the shell again from the record.
- podvm (PodUtils/podvm, T-4175): `pod-services` `podos-kernels` is the release `podos-20261209-20df62d` (commit `20df62dc9a5a34cd27f398d7652990b4fc39fe5e`). The kernels `uml-linux`, `uml-smp-linux` and `uml-smp-bbr3-linux` with their manifests, the two native manifests, the agent-box images, most rung results and `sha256sums` have a new SHA-256. The unkernel files, the TCG and PVM kernels and the native kernels keep their bytes.

## Answers to post at the next tag

- PodUtils/podos#26 ask 3 (T-3001, T-3526): podcrates accepts the kinds,
  roles and fields of `podos-20261208-22f8048` in the tag; the reader is
  `pod_release::manifest`, the schema `schemas/podos-artifact.v1.schema.json`,
  the rules calls C1820 to C1823 (a set's digest; a `qualified` pair has
  `proof`, `evidence`, `cmdline`, `kernel_asset`, `image_asset`; a pair that
  is not `qualified` has a `reason`; an `incompatible` pair has
  `erofs.compatible` false; a kernel of `kernels` that is not a file of the
  set has no `qualified` pair; one file of each role of an image, one rung
  file for each rung; no image or set field in a kernel or build manifest).
  podos changes nothing in its files.
- PodUtils/podvm#668 and PodUtils/static-pkgs#30 (T-1391): `pod-services`
  `static-pkgs-erofs-utils` pins `erofs-utils-1.9.4.2` (x86_64 and aarch64;
  each SHA-256 agrees with the `SHA256SUMS` of the release; its signature is
  not checked). `mkfs.erofs --tar=f IMAGE < TAR` with no root keeps late
  directory metadata, numeric ids, setuid, hard and symbolic links and the
  bytes of the ACL, `security.capability` and `user.marker`; it does not fail
  for an id above 32 bits (it wraps) or a truncated stream (exit 0): bound
  the ids and check the end of the stream first. The section "The static
  mkfs.erofs" of the README of `pod-services` has the flags and limits.
- PodUtils/podnet#950 ask 3 (T-3055) and #997 (T-3661): in the tag.

## Questions for the owner

- Q28 (in `TODO/PROGRESS.md`): the neutral hostname of the relay deployment (PodUtils/podssh#406 ask 3;
  its entry is blocked). The recommendation: a form
  `HOST.relay.ajam.dev`, the old names kept as aliases for one release.

## Left from this session

- One hex encoder in `pod-core`, with each caller on it: `pod-e2e` (`legs`),
  `pod-harness` (`capture`), `pod-link` (`s3/sign`), `pod-oci` (`digest`),
  `pod-piping` (`paths`), `pod-relay-core` (`ssh/pairs/draw`; it builds for
  wasm32), `pod-session` (`shell/hex`, made to differ from the others with no
  other reason). Write its entry first.
- T-3612 (a test of a terminal under load), the measure of Go's DERP client
  against a listener that offers `h2` (an entry on `main`).

## Test machines

- The fleet of the operator serves throwaway machines (spec 2, #279,
  closed). https://eph.ajam.dev/llms.txt is the latest source of the
  fleet's side; `scripts/test-machine.sh` is the client of podcrates
  (setup, request, wait, ssh, send, release), and item 7 of
  `docs/session-protocol.md` gives the use. When they differ from the
  source, the source is correct: change the script and item 7 (T-1940).
- COORD-161 (#287) is the hand-off to the siblings, pinned at `5def3ef` by
  SHA-256. Amend its "Takes" at each take.
- Release a machine by a close of its issue: the GitHub filter of the
  harness rewrites a comment `/release`.
- The fleet applies the owner's ruling "Test-machine setup levels":
  `vanilla` (the default) is bare, `basic` has the build tools, Docker and
  Rust, `full` adds the cross toolchain.

## Open asks of the consumers

- The asks of `v0.87.0` to `v0.89.0` are answered in COORD-166 (#297).
- New asks, each with its entry in the work order: PodUtils/podvm#737
  (T-1976, P1); PodUtils/podnet#827, #830, #864, #866, #867 (T-1966,
  T-1970, T-1971, T-1973, T-1974); PodUtils/podssh#387 (T-1975). The
  triage of 2026-12-03 (T-2040 to T-2066) maps PodUtils/podnet#814 to
  #824 and #868 to #870, PodUtils/podssh#379 to #381, PodUtils/podvm#729
  to #731 and PodUtils/podos#5. COORD-165 (#296) answers PodUtils/podos#5.
  The answers to the asks that give only information (PodUtils/podnet#814,
  PodUtils/podssh#379, #380) are in COORD-166 (#297).
- Open: PodUtils/podvm#668 (T-1391); PodUtils/podssh#378 (T-1863);
  PodUtils/podvm#719 ask 3 (T-1732).
- #294 (the post-quantum plan of a member) is the epic T-1977 (partial):
  its triage is T-2100 to T-2123, and `docs/research/post-quantum.md` is
  the inventory. Q27 asks the owner about the release root key.

## Rules for workers on one host

- Run each cargo command under one `flock` on a file of the session: the
  workers share `target/`, and parallel builds break each other.
- Keep the default `TMPDIR`: a long path breaks the tests of Unix
  sockets (T-1963).

## What waits

- podvm: T-330 (its pair commands). T-345 to T-347 of `pod-netlab` (T-207)
  are open, and podvm's lab guest (PodUtils/podvm@T-1662 to
  PodUtils/podvm@T-1664) takes them when they are done.
- podswarm: its asks wait until its session starts, but for T-444, T-447
  and T-448 (the ruling "podswarm"). The repository `PodUtils/podswarm`
  holds a specification only.
- `pod-git` (T-217 to T-220) is blocked (`PodUtils/podforge`, deferred).
  The rest of M8 that no consumer needs waits (the ruling "Priority").
- T-386 (the live run of `pod-devtunnel`) waits for the owner's token and
  tunnel (`TODO/PROGRESS.md`, "Owner actions").
- podssh (PodUtils/podssh#409 ask 1, T-3855): the wait of a `pod-relay` reverse node after a `409` is at most the time that the window has left (`first_conflict`, or `rejoin` and `lost_hold`). A node with no time left ends with `Exit::NameInUse` at the end of its window, not after a whole backoff. Drop your own bound of that wait (podssh T-1193).
