# Handoff

The state of unfinished work, for a session with no memory of the last
one. Read this page first, then `AGENTS.md`, `TODO/PROGRESS.md` (the
state, the work order, the questions), `docs/maintenance.md` (the
procedures, the tools and the rules of the work), `docs/design.md` and
`docs/decisions.md`. Keep this page current: remove a line when its work
is done. Git and the record keep finished work.

## The first steps of the next session

0. The release of `v0.90.0` first. `main` stays at the release commit
   `5b8b2fda` until the tag exists: the block of #300 (`[gh action]
   requested`) refuses another head. Read #300 and its comments.
   - When the tag `v0.90.0` exists: merge `origin/wip/lead` into `main`
     (it holds the merges of T-1667, T-1668 and T-1669, the entry T-3061
     and this page), run the full check and push. Then do the steps of
     "Releases" below.
   - When the block of #300 stopped at a red run: read its log, fix the
     cause on top of `origin/wip/lead`, and open the next request with the
     new head. Add the lines of T-1667, T-1668 and T-1669 to
     `docs/releases/v0.90.0.md` when that head holds them.
1. Start (`docs/hosted-sessions.md`, "Start"). The Claude Code hook runs
   `scripts/session-start.sh`; in another harness, run it by hand, then
   `sh scripts/cloud-setup.sh` on a new host and `. ./scripts/cloud-env.sh`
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
5. Follow the work order of `TODO/PROGRESS.md`.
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

- `v0.89.0` is out (tag at `8d47a4c`, signed `SHA256SUMS`, the images of
  `ghcr.io/podutils`). Its hand-off is COORD-166 (#297): amend its section
  "Takes" at each take of a consumer; it closes when each consumer names
  the tag (call C780). It replaces COORD-164 (#295) and COORD-162 (#286),
  which are closed.
- `v0.90.0` is the next tag. Its notes are `docs/releases/v0.90.0.md`, and
  the version of `[workspace.package]` is `0.90.0`. A green `ci` of the
  release commit, then `release.yml` (a dry run, then `version=0.90.0`),
  cut it ("A release" of `docs/maintenance.md`). Pushes of the session
  start no run (T-2411), so a `[gh action] requested` issue dispatches
  them; push nothing to `main` from its open until the tag exists. The
  request is #300 (the gates, a dry run, then `version=0.90.0`); #299 is
  closed (`ci` green at `40031474`). Its
  hand-off is a new COORD issue `(to all)` with the draft lines below; it
  replaces COORD-166 (#297). After the tag: verify the release (the
  images, `SHA256SUMS` and its signature, a dry run of `publish.yml`);
  write #299 closed and #300 in `TODO/github.txt`, `TODO/issues.md` and
  T-2411; open the COORD issue; close #297 with a line that names it.

## Unfinished work on wip branches

Take a `wip/` branch by `origin/wip/NAME`, never by `FETCH_HEAD`: each
worktree shares it. Each entry has a section on the state of its work in
its Approach.

- `wip/lead`: local `main` after the release commit: the merges of
  T-1667 (`pod-unit`: OpenRC, runit, s6, mount, swap, drop-in, nftables,
  fstab), T-1668 (the installer guards) and T-1669 (the CA of
  `pod-release`), the entry T-3061 and this page. The full check did not
  run on its head. Merge it into `main` after the tag (step 0).
- `wip/w-sock`: T-1665 (partial): the egress socket of each box in
  `pod-broker` (`Broker::add_box`, `remove_box`, the control rows
  `box-add` and `box-remove`) and the gid rows of `pod-control`; calls
  C1690 to C1692; new entries for `gateway.sock` (after T-1666) and for a lab run under `DynamicUser=yes`.
  Left: the whole test of `pod-broker`, `cargo fmt --all --check`, the
  five plants, `cargo todo check`.
- `wip/w-ren`: T-1670 (open): the sliding renewal and the bootstrap lease
  of `pod-relay`, wire version 4 (`renewals.json`), calls C1700 to C1703,
  four plants, a new entry for a sans-IO crate for wasm32. Left: the whole
  test of `pod-relay`, the four plants, `cargo todo check`, the Done
  section.
- `wip/w-sys`: T-1663 (open): the reading and the plan of `pod-sysinfo`
  alone, no code. The next step is the guard of a blank disk. Call C1720
  is not written yet.

The other remote `wip/` branches hold no work that `main` lacks
(`wip/w-enter2` is replaced by the work of w-enter3 on `main`). The owner
deletes them.

## Draft lines for the hand-off of `v0.90.0`

Copy them into the COORD issue `(to all)` of the tag, by consumer.

### On `main`

#### podssh
- PodUtils/podssh#388, ask 1 (T-2180): `pod_e2e::ends::Node` has the field `chunk` (default `MAX_DATA`). `serve_asked` and `hold::resume` apply it, so a handover keeps the chunk of the node. For the operator's end, use `ends::Operator::new(identity).chunked(n).bound(app, check, mint, told)`; set `route` and `docs` on the struct when you need them. `operator_bound`, `operator_told` and the other operator functions do not change. `pod_relay::blocking` gives the channel `OperatorLimits::chunk`. Set `Node::chunk` and `Operator::chunked` to `SLOW_CHUNK` on a slow link, and add `chunk` to each literal `Node { .. }`.
#### podvm
- PodUtils/podvm#742, ask 2 (T-2271): `pod_supervise::table::reconcile` removes each record of `--rm` whose launcher is gone, and its directory, as at the end of a run. A store that refuses the write keeps both. Remove that removal from `podvm-supervise` (QA-B42-19).
- PodUtils/podvm#742, ask 3 (T-2272): `pod_core::files::entry_home(uid)` is public. It reads the first 16 MiB of `/etc/passwd`; on macOS it reads the directory of the system first. Replace the bounded read of `/etc/passwd` in `podvm-image/src/store/root.rs` with this call (QA-B42-18).
- PodUtils/podvm#749 ask 1 (T-2320): on the namespace rung, the child mounts the `binfmt_misc` instance of `Plan::qemu` read-only on `/proc/sys/fs/binfmt_misc` of the tree, after the proc mount. The registration stays after the pivot, also with a PID namespace (`run -d`). A tree with no proc stops the payload with `NS_BINFMT_STEP`. Remove the read-only bind of `/proc/sys/fs/binfmt_misc` from `fit` (PodUtils/podvm@T-2219).
- PodUtils/podvm#749 ask 2 (T-2321): `pod-hostprobe` `shed_registered_fds` clears each slot of the child after it closes the descriptor, so a second `clone_fork` of the child (the writer of `ns_lock::by_fork`) does not close a number that the child used again. Remove the step of `fit` for the identity user namespace (PodUtils/podvm@T-2219).
#### Each consumer of pod-session (podssh, podnet; no action)
- (T-204) `pod-session`: a far end with several resumes that wait for one session does not let an older resume stop the link of a newer one. A client does not report a false loss and resume after quick moves under load. A resume at the far end wakes as soon as the old link ends; it does not wait up to 50 ms.

#### Other lines (each names its consumer)

- PodUtils/podvm#752 ask 1 (T-2325, call C1230): `pod-release` `tool::fetch_from(&fetcher, &tool, arch, store, &limits, &source)` asks a `Source` of the caller for the bytes of an asset before its URLs. A closure `Fn(&Asset, &Path) -> Result<bool, String> + Sync` is a `Source`: it writes the bytes into the new file `into` and gives `Ok(true)`. The crate checks the length and the SHA-256, then unpacks the bytes as for a URL. Other bytes stop the fetch with `Refused`, and no URL is tried. `Ok(false)` or `Err(why)` gives the fetch to the URLs. Put `gh release download` in a source and remove your own check and placement of wasmtime (podvm T-1667).
- PodUtils/podvm#752 ask 2 (T-2326, call C1231): one tool can hold several plain files: give one `Asset::file` for each file, all of one architecture. The crate places them in one directory under one lock; a bad digest of a later file leaves no directory and no earlier file. `Tool::for_arch` is now `Tool::of_arch(arch) -> Vec<&Asset>`. Make the kernel, the initramfs and the root archive of the unkernel tier one tool, and replace each call of `for_arch`. The directory name of a tool of several files changes, so the first run after the change fetches the files one more time.
- (T-2370) `pod-guest`: `qcow2::{Part, Disk, write_disk}` write a qcow2 file of a disk of parts (bytes, or the first bytes of a file, each at an offset). `Disk::new` gives a `Failure` (`Usage`) for a part that does not fit its clusters. podvm: remove your own `Part`, `Disk` and `write_disk` from `incus/vm/qcow2.rs` and use these; `disk.size` becomes `disk.size()`.
- (T-2370) `pod-core`: `names::NODE_NAME_RULE` gives the words of the rule of `check_node_name`. podssh: replace your own `NODE_NAME_RULE` in `podssh-ws/src/names.rs` with a `pub use`.
- (T-2371) `pod-wormhole`: an ntfy refusal with an empty `error` and a code is "HTTP N: code C". No action.

### Merged from the wip branches

- w-trial (T-2064, calls C1250, C1251): PodUtils/podvm#730: the new crate `pod-trial` gives one trial record, a runner and a validator. Write a manifest for each rung, run `pod-trial run MANIFEST DIR`, and call `pod_trial::check(manifest, &evidence::load(dir)?)` before the probe shows a cost. Show only the cells with the status `measured`. podinit (PodUtils/podinit#5): `bench` can use the same manifest and records, and `pod-trial check`.
- w-podos (T-2279, T-2260): podos: `pod_release::manifest` reads the 12 hypervisor manifests of `podos-20261204-30d303b` with no change of the format; podos can close PodUtils/podos#16. podvm, podinit: take the hypervisors with `manifest::load` and the pin from `SHA256SUMS`; find the archives with `of_role(Role::Binary)`; `vcpus_max` and `tuning` are `Option` (read them from `Kind::Kernel` only). Bind each podos release to its tag: `Identity::github_branch("PodUtils/podos", "release.yml", "main").at_commit(SHORT)` or `pod-release verify --branch main --commit SHORT`; a literal `Identity { .. }` names `commit: None`.
- w-enter3 (T-2324, T-2065, T-2277, T-2278): podvm: map `--cap-drop` and `--cap-add` to `Plan::caps` (`CapSet::EMPTY`, `DOCKER`, `ALL`, `with`, `without`); add `caps: None` to each `Plan` literal; without `CAP_SETPCAP`, a drop from the bounding set needs `no_new_privs` or a confinement. Read the census row `probes::DISPATCH` in place of `probe_prctl` (item `sysctl 0|1|absent|unreadable`, call C1271). The rung maps `0 UID 1` and `1 START COUNT` with `newuidmap`/`newgidmap`; drop `userns/range.rs` and the three one-id runs (podvm T-2220). With ids that the caller's namespace maps, no nested namespace: drop the change of ids in the interposer; a join of such a run starts as uid 0 until the new entry of the branch is done.
- w-lines (T-2344 to T-2347): podssh: `NameError` and `check_named` replace `node_name_cause`, `node_name_refusal` and `shown`; no "(os error N)" in the lines of the node: remove the `plain` of `node_health::pair_say`; `Failure::attempts` is `Vec<Tried>` and `Failure::lines_unsaid(target)` replaces `podssh_relay::open::Heard`.
- w-cap (T-2276): podvm (PodUtils/podvm#753): `pod-guest` `ext4::tree::Tree::walk` writes each `security.capability` of the tree as v2 (a v3 value loses its root id and keeps its flags and sets); a value that `Meant` gives stays byte for byte; a malformed value of the tree is `Data`, with its path. Remove `capabilities_of_the_tree_as_v2` from `crates/podvm/src/machine/guest/disk.rs`.
- w-podnet3 (T-2340, T-2341, T-2327): podnet: PodUtils/podnet#884: `pod-offline` `Spool::existing(dir)` makes no directory; `Error::SpoolMissing`, `SpoolNotDirectory`, `SpoolUnreadable` (map to exit 66; add the arms in `store_error`; remove `existing_spool`). PodUtils/podnet#885: `pod-ws` `ConnectError::Roots(pod_tls::Error)` (stage Tls, class Config, exit 78; remove `trust::roots_fault`). PodUtils/podnet#883 ask 1 (C1235): show `Failure::chain`; remove `podnet_core::network::with_dial_words`.
- w-link (T-2050): podnet (PodUtils/podnet#823): `pod_core::Profile` (also `pod_link::Profile`) has the profiles `default` and `degraded`; `Profile::named(name)` gives the one for `--link-profile`. Set `link::Settings::default().for_profile(&p)`, `ArqSettings::default().for_profile(&p)` and `pod_session::Settings::default().for_profile(&p)`, and the handshake time of each carrier with `pod_link::handshake_timeout(&p, CARRIER::HANDSHAKE_TIMEOUT)`. Select the same profile at both ends; `default` keeps each present value. podssh: `pod_session::Settings` has `ping_every` (10 s) and `dead_after` (30 s); `SpareWait::wait` takes the dead time as its third argument.
- w-p3 (T-2328): podnet (PodUtils/podnet#883 ask 2): `pod_derp::far::home` records the miss of a failed handshake with the chain of its failure, so the miss names the cause. No change; a test that matches the old text of a miss accepts the longer text.

### Merged after the wip branches

- podvm (PodUtils/podvm#742, T-2066): `pod-services` pins `podos-kernels` at `podos-20261204-30d303b` (the TCG and PVM guest kernels changed); `static-pkgs-qemu`, `-user` and `-system` are now `podos-qemu`, `podos-qemu-user` and `podos-qemu-system` (the same endpoint names and sums: change the id only); new `podos-qemu-pcache` (amd64) and `podos-qemu-pcid` (amd64, arm64). podos (PodUtils/podos#8): the QEMU of `podos-20261204-30d303b` replaces static-pkgs; Cloud Hypervisor, Firecracker, r64m and arm64emu-user wait for a consumer.
- podvm (PodUtils/podvm#755 ask 1, T-2348): `pod_guest::rdp::ready(addr, deadline)` replaces `podvm_windows::rdp::confirm`, `parse_confirm`, `REQUEST` and `MAX_REPLY`; remove `crates/podvm-windows/src/rdp.rs`. `Answer::Ready(p)` and `Answer::Refused(code)` are the two confirms; `Error` gives the step.
- podvm (PodUtils/podvm#755 ask 2, T-2349): `pod_guest::argv` gives a Windows guest the TCG line (`tb-size=512`) and the RAM line of the Linux guests; `plan::has_vnc` and `Plan::fit_vnc` replace `windows::plan::has_vnc` and `help_has_vnc`; call `plan.fit_vnc()` after the plan is built.
- podvm (T-2400, T-2761): a join of a run in a user namespace that maps more than one id changes to the ids of its plan or of the run; under the lock of a subordinate range the payload of a PID namespace is pid 2 again. No action.
- podnet (PodUtils/podnet#824, T-2051): `pod_offline::jobs::{Queue, Runner, Job, JobId, Limits}` replace the queue of T-688: `job submit` calls `Queue::open(DIR)?.submit(&identity, &Job { .. })`; the link service `jobs` calls `Runner::open(Queue::existing(DIR)?, allow, Limits { output, time })?.run_pending()`; `job collect ID` calls `JobId::parse`, `Queue::collect`, then `Queue::forget`.
- podnet (PodUtils/podnet#883 ask 3, T-2329): `get("cloudflare-dns").endpoints_of("dot")` gives `dot-1`, `dot-2`, `dot-v6-1` and `dot-v6-2` (scheme `tls`, port 853, `server_name()` `one.one.one.one`); build `tls://IP` from them in place of the `udp` endpoints.
- podnet (PodUtils/podnet#886, T-2342): `pod_core::Listen` (also `pod_warp::forward::Listen`); a bad form is `Usage` of the stage `Host`.
- podnet (PodUtils/podnet#887, T-2343): `TunnelBuilder::start` sends an Info event of kind `tunnel.wait` at the start of each step, with its target.
- podnet (PodUtils/podnet#820, T-2046): `pod_egress::standin::via::serve(Face, Plan)` with `Face::{Tls, Plain, Socks5}`, `Mode::NamesOnly`, `Plan::names` and `Plan::mitm`; `Seen::intercepted`.
- podnet, podssh (PodUtils/podnet#816 ask 3, PodUtils/podssh#381 ask 4, T-2043): `pod_hostprobe::net::{resolv, routes_v4, routes_v6, connected}` and `net::cloud::{Dmi, cloud, TABLE}`; remove your own parsers of `resolv.conf`, the route tables and the DMI cloud.
- podnet (PodUtils/podnet#819, T-2044, T-2045): `pod-link` features `irc` and `syncthing`. `irc::Irc::new(way)` on `[irc://]HOST[:PORT]/CHANNEL[?nick=&stream=]` and `irc::session::open(io, &Session)` replace `IrcStream::from_stream`; the frame text is podnet's, with length limits and a refused sequence gap. `syncthing::Syncthing` on `relay://HOST:PORT/?id=RELAY_ID[&to=DEVICE_ID][&token=]` speaks the Relay Protocol v1 of Syncthing: podnet's codec sent the device ID as text and TLS on the session connection, which a public relay refuses. Remove `src/roads/third_party/irc.rs` and `syncthing.rs`.
- podssh (PodUtils/podssh#380, T-2057): the facts of `hostc` (`create-rate-limit`, `create-rate-period-seconds`, `free-max-*`) by `Service::int`, each with a watch of its line of `limits.ts`.
- podssh (PodUtils/podssh#381 ask 5, T-2060): `pod_link::vsock::{VsockAddr, connect, VsockStream, probe}` (feature `vsock`; Linux; `Unsupported` elsewhere).
- podssh (PodUtils/podssh#381 ask 6, T-2061): each release note lists the public structs that gained, lost or retyped a field (`scripts/check-api-fields.py`).
- podssh (PodUtils/podssh#388 ask 2, T-2181): the texts of `pod_tpm::Error` say no "crate"; the line of `create_signing_kept` keeps "has a password" and "no storage key kept at 0x81000001".
- podssh (GitHub #35, A-S-04, T-112): `own` in a service file, `Party` and `of_party` filter the own and third-party services, and `json::document` (feature `json`) gives the set as JSON (`services-set.v1`, `{"schema": 1, "services": [...]}`) for `podssh status --json`.
- podssh (GitHub #35, A-N-07, T-117): `pod_egress::cloudflare::{Tunnel, serve}` are the listener of the Access TCP client, with `Access::service_token_files`; the command binds the local port, gives its `Way` and `Trust`, and exits with `failure.class.exit_code()` (77 or 78).
- podssh (GitHub #35, A-C-08, T-110; `PodUtils/podssh@T-719`): `pod_session::held`: bind PATH with `pod_link::unix::Unix` (mode 0600, the same uid), build a `WsDial` from the URL, `--header-file NAME=PATH` (`Upgrade::file`), `--header-cmd` (`Upgrade::command` with the declared names) and `--ca-file` (`Trust`), run `held::run(&Held::default(), || dial.link(), app, note)`, give each accepted client to `Frames::serve`, and exit with `HeldEnd::exit_code()`.
- podssh (GitHub #35, A-S-14, A-C-04, T-111; `PodUtils/podssh@T-722`, `@T-718`): `pod_relay::lease` (`mint`, `Leases::verify` for the relay role, `read_file` for `--lease-file`); `Settings::lease` sends the lease in `X-Relay-Lease` in place of each token, to its audience alone (wire version 3, `leases.json`); `pod_relay::access` (`service_token` from the `_FILE` variables, `ServiceToken::headers` for `Way::with_headers`, `refusal` for exit 77 with the variables). Move the `access` module of podssh onto the crate.
- podrunner (GitHub #276, T-1664): a mismatch of the CONNECT target, the SNI and the `Host` gets 403 (was 421), and a CONNECT of a name needs an SNI; a credential takes the optional keys `ports`, `paths` and `headers` (give `"ports": [443]` and `"headers": ["authorization"]` for a bearer token); with no `headers`, the swap skips `host` and the framing headers (C1640, C1641). The narrow defaults wait for `broker-policy.v2` (T-2980).
- podvm (PodUtils/podvm#775, COORD-315, T-2763): `pod-gotmpl` has `printf` as in Go's `text/template`: the verbs `%s`, `%d`, `%v` and `%q`, the flags, width and precision, and `%%`; a verb that does not fit gives Go's text (`%!d(string=x)`); another verb is refused with one line that names it. Change `format_templates::each_verb_reads_dockers_templates_or_refuses_with_one_line` from the refusal of `printf` to the values.
- podvm (T-2762): a join finds the payload of a PID namespace as the first child of the init, not by pid 2, also where `/proc` is read-only. No action.
- Each consumer (T-2160): a FIFO, a device or a directory at the path of a file that a user names is refused at once with "not a regular file"; new bounds (`docs/releases/v0.90.0.md`, "Breaking changes"). `pod_core::files::open_public` and `read_up_to` are public.
- podnet (PodUtils/podnet#899, T-2374): answered on `main`: `scripts/agent/watch.py` and `runs.py` read GitHub through `gh api` when the mirror answers 403.
- Each project with an installer (GitHub #277, T-1668; on `wip/lead`): take `core.sh`, `core-net.sh`, `core-files.sh` and `pins.py` of the tag, add the include of `core-files.sh` to the block of the core, keep `inst_main "$@"` as the last line, tell a user of `--offline` to keep `SHA256SUMS` and `SHA256SUMS.sigstore.json` next to the bundle, and call `inst_secret_ok` before a hook reads or writes a credential.
- Each consumer of `pod-release` (GitHub #277, T-1669; on `wip/lead`): a fetch behind a proxy that signs TLS again takes the CA file of the consumer's flag, else of `SSL_CERT_FILE` (`pod_tls::CaFile::from(env_bundle)`), used alone; plain HTTP reaches the loopback alone.
- podinit (GitHub #277, T-1667; on `wip/lead`): `pod-unit` renders OpenRC, runit and s6 services, systemd mount, swap and drop-in units, `podinit-nftables.service` with no cycle and a marked fstab block, and relabels an install with `install::restorecon` on a host that enforces SELinux. The install of the three new forms is T-3060.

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
