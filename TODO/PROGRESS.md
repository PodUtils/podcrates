# Progress

`TODO/INDEX.md` holds 1557 entries: 234 open, 45 partial, 9 blocked, 1269 done.

## State

- Last release: `v0.90.0` at `5b8b2fd` (`docs/releases/v0.90.0.md`): the
  GitHub release, the signed `SHA256SUMS`, 17 assets and the images of
  `ghcr.io/podutils` (release run 47513487717). Its hand-off is COORD-174
  (#310); it replaces COORD-166 (#297). The hand-off of the test machines
  is COORD-161 (#287).
- The runs of GitHub Actions start on a push and on a schedule, and the
  dispatch probe passes (T-2411 done): dispatch each workflow directly.
- `ci.yml` run 48315894834 at `d9840456` is red: the static probe does not
  build on Windows (`pod-relay-serve` used Unix sockets with no `cfg(unix)`),
  and the nightly at `be224b6d` also found `pod-testkit` on macOS: T-4160.
- Red runs, each with its entry: `nightly.yml` run 48222717836 at
  `174bb1ea`: the qemu-user cross jobs (`pod-dns` `doh_json`: T-3890; the
  time bounds of `pod-iroh`: T-916, T-938), macOS (`ssh_mint`: T-3891),
  Windows (`pod-proxy` `fetch`: T-3892; `pod-link` `irc` on ARM64:
  T-3893). `upstream.yml` run 48099123924: six changed blocks (T-3894).
  `services.yml` run 48222721244: the timeout of `freedos-image` (T-1096).
  `services.yml`: T-1415 opens again on a second 5xx of
  `magic-wormhole-mailbox`.
- Fixed on `main`, each waiting for its next run: `fuzz.yml` (T-2371);
  `plants.yml` (T-2373, T-3626); `nightly.yml` on Windows and macOS
  (T-2372). `deny.yml` is green at `1be947c`; its ignore of
  RUSTSEC-2026-0620 for 4.1.3 waits for T-1720. `services.yml`: the TLS
  failure of the two Least Authority services is T-1741.
  `record-issues.yml` run 48274197722 is red only for the map of #322;
  the record maps the test machines #322 and #324 to T-3895.
- `ci` was red at `1be947c9` and `24fd12e8` by the userns tests `ids` and
  `reap` of `pod-enter` (T-4005, fixed on `main`).
- The owner's ruling "Relays" (GitHub #312, 2026-12-08): podcrates owns the
  ssh, DERP and iroh relays end to end. The answer is on #312; the plan is
  T-3100 to T-3114 (call C1687).
- #311 is the catalogue of each open issue of PodUtils that concerns
  podcrates, with its state (T-3019).
- Open defects: T-963 (`live.yml`: the second Nostr relay is `nos.lol`; a
  giver still waits its whole limit after a refusal of the relay); T-131
  (`pod-gsr` on Windows ARM64); T-2280 (a loss of a move test of
  `pod-session` under load).
  `release.yml` has steps that run on a tag only, which the dry
  run does not test (`docs/maintenance.md`, "A release").
- T-975 (podvm's ask) is open: its code is not on `main`. `pod-iroh` is on
  iroh 1.6.0, with the fork `vendor/iroh-relay` at 1.6.0 (T-1103).
- podvm's lab guest (PodUtils/podvm@T-1662 to PodUtils/podvm@T-1664) takes
  T-345 to T-347 of `pod-netlab` (T-207, partial) when they are done.
  podvm took the reader of the modloop (T-206) and the offline part of
  T-207.
- PodUtils/static-pkgs builds and publishes the static programs that no one
  else publishes in the form that PodUtils needs (the owner, 2026-11-20).
- PodUtils/podos exists and holds `PodUtils/podos#1` (moved from #278;
  T-1671 done).
- The session of podcrates coordinates the five sessions: podcrates,
  podrunner (the flagship), podssh, podnet and podvm (the rulings
  "Coordinator" and "COORD only": COORD issues alone; COORD-136, #227, has
  the channel and the rules). There is no order between the projects: each
  repository follows its own work order (the ruling "Each project its own
  order", 2026-12-01).
  The channel of cfb and githome is #223: podcrates answers each in one
  comment that it edits, with the UTC time of each update. cfb gets its CI
  from githome alone, and it is offline until the CI of podrunner and
  githome is complete. podrunner's answer to COORD-135
  (PodUtils/podrunner#294) is in T-922 and T-923.
- The asks of podswarm wait until the podswarm session starts, but for
  T-444, T-447 and T-448 (the ruling "podswarm", call C245). The rest of M8
  that no consumer needs waits (the ruling "Priority").
- Each name of `docs/design.md`, section 4, is reserved on crates.io at
  `0.0.0` with Trusted Publishing enabled (T-1372, #261 closed). No crate
  goes to crates.io now (the ruling "Releases").
- Blocked: T-217 to T-220 (`pod-git`, the rulings "pod-git" and "Renames":
  `PodUtils/podforge`, deferred). T-617 and T-832: their Blocker sections.
- Keep this section short. Write the current state only; git keeps the
  history.

## Work order

Finish each entry, close it in place, change this page in the same commit,
then take the next one. Inside a milestone, take the entries in this
order. A crate is released on the day that its entry is done
(`docs/decisions.md`, Delivery and Who edits). An entry that waits for
another session stays as it is; take the next entry.

This is the work order of podcrates alone (the ruling "Each project its
own order", 2026-12-01): an ask of another session is an entry here, as
each other entry. It follows the owner's rulings "Priority" (the rest of
M8 waits), "podrunner online" and "Sessions online", "The move of podssh"
and "Discipline".

First the release `v0.92.0` (T-3858, PodUtils/podvm#808; the notes are
`docs/releases/v0.92.0.md`). The `wip/` branches that are left
(`docs/HANDOFF.md`: `wip/w-ssh14`, `wip/w-ranktarget`, `wip/lead`,
`wip/w-ren`, `wip/w-sock` and `wip/w-sys`) are later work: each merges with
its entry, in the place of that entry. Then T-3802 (two runs of `check.sh` on one shared target
break each other) and T-3830 (`check.sh` with no `--locked`). Then the red runs of the State:
T-3891, T-3892 and T-3893 (both wait for the next nightly on Windows). Then the plan of the ruling "Relays" (GitHub #312, call C1687): T-3114
(the hand-over issues, partial), then T-036 (its phases T-3367, T-3368, T-3369, T-3370) with T-3106
(and T-2048, T-2049, T-3016, T-3018), T-3110,
T-3111, T-3113, T-3112. Beside it: T-3316 (a
finding of the relay facts); the rest of the daemon: T-3345, T-3346,
T-3348; the documents: T-3355, T-3356; then T-3005, T-3011, T-3009, T-3002,
T-3014, T-3151. Then the sibling asks of the triage of 2026-12-09: T-3864
(PodUtils/podvm#809; T-3864 first gives its analysis of a host under the
default seccomp profile of Docker), T-3856 (the DERP key of a member,
PodUtils/podssh#409 ask 2), T-3857 (PodUtils/podvm#796), T-3854, T-3980 (`pod-dns`,
PodUtils/podssh#415; it asks podnet first by a COORD issue). Then the last ask of PodUtils/podssh#416:
T-3992. Then T-3800 (a check of the call ids of
`docs/decisions.md`).
Then the sibling asks of the triage of 2026-12-08:
T-3612 (a test of the terminal that failed under load); then T-4145 (the qemu entry that a root of a
nested user namespace leaves in its binfmt_misc); then T-2991 (a quic test that failed once); T-3352 (a job of CI as root in a
container that maps a range of ids).

The asks of the triage of 2026-12-03 and later, in this order:
the P3 asks T-2048 and
T-2049 (these two wait for T-036: no crate `pod-relay-serve`). Then the red runs of
the State: T-1871 (the limit of a shard of `plants.yml`), T-1741 (when `services.yml` passes with `v0.88.0`), T-1736 (when `ci` passes).
Then, in podcrates:
the red nightly (T-916, T-938), T-1053 (a lossy run of E2-1 that takes 20 s),
the next scheduled `services.yml` run and the red live runs (T-963,
T-1504). Then the
asks of podrunner (COORD-134, #225): each new ask of podrunner; then the
entries that a need of githome or cfb names for their CI: T-106 (partial;
cfb's A-X-18 waits for cfb's answer on #223, call C792). Then cfb's asks
that podssh takes (call C782, PodUtils/podssh#316) are on `main`. Then COORD-161 `(to all)`: the test machines for the sibling projects
(done on `main`). Then
T-1696 (`cargo todo archive`, the ruling "Record archive").
Then the owner's proposals (the ruling "Q26: the proposals #275 to
#278"): T-1665 (`pod-broker`), T-2980 (the narrow defaults of a
credential, `broker-policy.v2`), T-1668 (the installers), T-1669 and
T-830 (`pod-release`), T-1667 (`pod-unit`), T-1670 (`pod-relay`),
T-1663 (`pod-sysinfo`), T-1662 (`pod-converge`), T-1666 (the inference
translator). `PodUtils/podos` exists and holds `PodUtils/podos#1` (moved
from #278). Then the open asks of the consumers, podvm's first, then
podnet's, then podssh's:

- podvm: T-975 (a User-Mode Linux kernel for podvm, PodUtils/podvm#602,
  for the parity of PodUtils/podrunner#316); T-1321 (a C backend of
  `pod-gzip`, measured); T-1945 (a hard limit of a host root with a qemu
  and a PID namespace); T-1935 (blocked:
  the watches of the mirror of gVisor wait for the tag).
- podnet: T-1343 (partial: `new_temp_dir` and
  `new_temp_file` are on `main`; the moves of the other crates remain;
  PodUtils/podnet#711, COORD-119);
  T-879 (`pod-detach`); T-897; T-1956;
  T-1687 (partial, #803) with T-1916.
- podssh: T-1863 (PodUtils/podssh#378); T-1957; the asks of PodUtils/podssh#406:
  T-3695, T-3696, T-3692 (T-3694 waits for Q28).

Then the post-quantum plan of #294 (T-1977, partial; the inventory is
`docs/research/post-quantum.md`): T-2103, T-2102, T-2104, T-2105,
T-2106, T-2108 (the COORD issue to all, after the tag of the hybrid group
of `pod-tls`), T-2107; then the signatures T-2109, T-2110, T-2111, T-2115,
T-2116, T-2112, T-2113 (blocked on Q27); then T-2114, T-2117, T-2118; then
T-2119 to T-2123.

Then T-899, T-900, T-852, T-851, and T-920.
Then the ruling "Discipline": T-692 (`pod-lab`, part 2), T-700
(`pod-manual`: the take of each consumer; its findings T-704 and T-705),
T-768 (a late spare of `pod-session`), T-703 (the issues against the
record) and T-702 (the installer). Then the move of podssh
(PodUtils/podssh#248): T-030, T-039; T-036. Then the link carriers of M2
for podnet: T-526. Then the items below, in order.

1. **The two studies** (`docs/research/dig-study.md` and
   `docs/research/ingest-study.md`): T-812 (a measurement of the
   throughput of the hosted relays), then T-814 (a rank by measured rate);
   the rest of T-818 to T-830 by priority; T-838; T-832 waits for
   podswarm.
2. **The defects and asks of the consumers:** T-386 (the live run of
   `pod-devtunnel`, GitHub #94); T-330 (podvm's pair commands; it waits
   for podvm).
3. **podrunner** (PodUtils/podrunner#1): T-692 part 2, then T-696, T-693,
   T-694, T-695. T-146 tracks the plan. Each new ask of the podrunner
   session becomes an entry here, in the order of its need. T-280 (the
   live run of `pod-actions-expr` and `pod-actions-workflow` against
   GitHub) waits.
4. **podnet** (its complete beta, PodUtils/podnet#521): T-419 (the facts
   of the file hosts from the live run of `live.yml`); T-496 (DNS stream),
   T-498 (a WireGuard peer), T-499 (NAT traversal with the relay), T-515
   (the congestion window of the ARQ, with the first carrier over a shared
   path), T-803 (a parity datagram of the ARQ, #213, after T-515), T-514
   (a stream-aware ARQ, when podnet asks), T-214 and T-215 (`pod-transit`,
   `pod-wormhole`). Then: T-030 (`pod-cloudflare`), T-302 (`pod-egress`),
   T-039 (`pod-ts`). The rest of `pod-warp`:
   T-339 (the trial patches and the live run), T-482, T-481, T-470, T-410,
   T-409; T-407 (the fuzz targets of the server face of `pod-proxy`).
   T-121 and T-124 (the asks of podnet).
5. **M6, the crates of podvm:** T-207 (`pod-netlab`, partial): T-345 (the
   probes) and T-346 (the world), which podvm's lab guest takes; T-347
   after both, then T-348; `exec_attached` of `pod-incus` when
   PodUtils/podvm@T-1722 asks for it. T-649 (a FAT image writer,
   PodUtils/podvm#386) is not urgent. T-448 (partial: the text of FUSE in
   `pod-enter` is right; its Prove waits for a green `ci`); T-444 (the probe rows of the namespace and FUSE rungs;
   the rows of podswarm alone wait). T-040 (the trials of podvm) goes
   with each import. T-190 (a large blob as parallel ranges,
   PodUtils/podnet#437) after podvm asks for it.
6. **M1, the transport:** T-200 (a Bare node whose WebSocket passes, for
   PodUtils/podssh@T-740); T-151 (the watch scripts that leave podssh and
   podnet); T-041 when a crate or a consumer needs it; then T-189, T-193
   (the proposals of PodUtils/podnet#437 for `pod-proxy` and `pod-core`).
7. **M2, the relay:** the contract of `pod-link` from the study of zmux
   (`docs/research/zmux.md`): T-798, T-799; T-212; T-290 (the layer of
   `pod-relay` as a feature); then T-2280 (a loss of
   `a_session_moves_before_each_cap` under load); then T-124 (the failover of the reverse road across the
   relays of several operators, the ruling "Open questions"), T-121 (the
   asks of podnet); then T-197 (`pod-netstack`).
8. **M3, the adapters:** T-028, T-030.
9. **M4, the roads:** T-131 (a defect of `pod-gsr` on Windows ARM64)
   first; then T-036, T-039.
10. **M5, the upkeep:** T-1343 (partial: the moves of step 2 in the other
    crates, and step 3), then T-932 (the temp files, PodUtils/podvm#567),
    T-917 (the copies of product code that `codegraph.py dups` finds),
    T-1115 (the two copies of the bind of a Unix socket at a long path),
    T-928 (the other readers of an HTTP/1.1 head), T-918 (the helpers that
    the tests copy), T-1044 (the doc tests that the checks for Windows and
    macOS do not compile), T-1146 (the comments of `pod-natprobe` in
    ASD-STE100), T-1463 (a check that stops a `to_string()` of a failure),
    T-1460, T-1453; T-789, T-766, T-780 (a test that
    reads the pipes of its child after the child ends), T-781 (the findings
    of the study of zmux for the consumers), T-779; T-312 (a code fence
    that is not closed in the record). A "port" entry for each change that
    `scripts/check-sources.py` finds; T-199 after a release of snow on
    `chacha20poly1305` 0.11. The live calls of CI (`docs/live-calls.md`,
    calls C150 to C153), in the order of their gain: T-1150 (a watch of the
    facts of RFC 5780 of a STUN server), T-351 (a host that gives no answer
    to one runner reddens `services.yml`), T-371 (the same class for the DNS
    watches, `stun-binding` and the HTTP client), T-356 (sish and sandhole),
    T-357 (gs-netcat). T-359 and T-360 go with T-028 (item 4); T-361 goes
    with T-036 (item 9). T-1651 (a pinned actionlint for the workflows).
11. **M7, the widened scope of podvm:** T-062 after M6, with T-447 (the
    direct boot of a Linux guest for `pod-microvm`); T-241 (the
    permissions of Landlock ABI 12); T-349 (a lab of `pod-netlab` on a
    user-space stack and with more than one guest).
12. **The rest of M8 and of the asks of #35 and #36: they wait** (the
    ruling "Priority"; the entries for the CI of githome and cfb are at the
    top of this order). T-490 (the server half of ECH,
    #130) waits too. The asks of podswarm that help podswarm alone (T-430
    to T-437, T-440 to T-443, T-445, T-446, T-449, T-450) wait until the
    podswarm session starts (the ruling "podswarm"). T-113 to T-119 wait,
    unless a consumer needs one first. T-113 to T-116 wait for the first
    release on crates.io. T-191 and T-194 (the proposals of
    PodUtils/podnet#437 for `pod-broker`, for the egress of podrunner) go
    to item 3 when podrunner asks for one. T-180 (`pod-mask`) waits with
    M8. T-217 to T-220 (`pod-git`) are blocked (the State).

## Calls made without a ruling

`docs/decisions.md`, "Calls made without a ruling", has each call. The
work goes on with each call until the owner rules otherwise. A new call
takes the number after the last row of that table.

## Owner actions

- For the live client of `pod-devtunnel` with no account (T-386): set the
  repository secrets `POD_DEVTUNNEL_TUNNEL` and `POD_DEVTUNNEL_PORT` (and
  `POD_DEVTUNNEL_ACCESS_TOKEN` for a tunnel with no anonymous access), host
  the tunnel (`devtunnel host -p 22 --allow-anonymous`), and tell the
  session: it dispatches `live.yml` with `measure=devtunnel`.
- Run the block of a `[gh action] requested` issue, which a session opens
  only when its probe of the rights to dispatch fails (the ruling
  "Dispatch probe").

The hand-off of each release is a COORD issue `(to all)`
(`docs/maintenance.md`, "A release").

## Questions for the owner

Write each question as `- **Qn.** QUESTION`, with the entries that it
blocks and a recommendation. Number the questions in sequence from Q27
(Q1 to Q14: `docs/decisions.md`; Q15: the ruling "podswarm"; Q16, Q18 to
Q22, Q23: the rulings of 2026-11-25 in `docs/decisions.md`; Q17: the packages of
ghcr.io are public, no action; Q24: the ruling "Dispatch probe"; Q25: the
ruling "Record archive"; Q26: the ruling "Q26: the proposals #275 to
#278").

- **Q27.** Who makes and holds the post-quantum root key that signs the
  releases (T-1977, the signing part of #294)? Recommendation: the owner
  makes an offline key; an organization secret holds it, and only the job
  `release` reads it, on a tag `v*`; `pod-release` compiles in its public
  key. The other parts of T-1977 do not wait for this answer.
- **Q28.** What is the neutral hostname of the default relay deployment,
  and the pattern of its regional names (T-3694, PodUtils/podssh#406 ask
  3)? The operator owns the DNS and the certificate. Recommendation: a name
  of the form `HOST.relay.ajam.dev` with no protocol word, the current
  names kept as aliases of the same listener and certificate for one
  release, and the cover of T-3693 on by default.
