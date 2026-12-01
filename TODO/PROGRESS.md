# Progress

`TODO/INDEX.md` holds 1163 entries: 218 open, 31 partial, 6 blocked, 908 done.

## State

- Last release: `v0.86.0` (`docs/releases/v0.86.0.md`): the GitHub release,
  the signed `SHA256SUMS`, 14 assets and the images of
  `ghcr.io/podutils`. The `main` of each consumer names `v0.86.0`; its
  hand-off COORD-158 (#272) and COORD-157 (#263, T-1387) are closed.
- `v0.87.0` is prepared on `main` (`docs/releases/v0.87.0.md`) and has no
  tag. The block of #274 stopped at `ci` 46000837884: two tests of
  `pod-enter` fail on the runner (T-1652, T-1653), and `plants` missed two
  plants (T-1656). Fix them, then open the next `[gh action] requested`
  (Q24).
- Red scheduled runs, each with its entry: `nightly.yml` (the jobs `cross`:
  T-1652, T-1653, T-1654, T-1655; riscv64 meets its time limit: T-916,
  T-938); `deny.yml` (RUSTSEC-2026-0620: T-1657); `upstream.yml` (job
  `sources`: T-1658; job `mirrors`: T-1659); `services.yml` (T-1660,
  T-1661). `services.yml`: T-1415 opens again on a second 5xx of
  `magic-wormhole-mailbox`, T-1096 when `freedos-image` times out again.
- Open defects: T-963 (`live.yml`: the second Nostr relay is `nos.lol`; a
  giver still waits its whole limit after a refusal of the relay); T-131
  (`pod-gsr` on Windows ARM64); T-204 (a random failure of `pod-session`);
  T-1325 (`ci.yml`: the macOS rows of `static` run near their limit of 60
  minutes). `release.yml` has steps that run on a tag only, which the dry
  run does not test (`docs/maintenance.md`, "A release").
- T-975 and T-977 (podvm's asks) are open: their code is not on `main`.
  T-1103 (iroh 1.5) follows the fork `vendor/iroh-relay` at 1.4.2.
- podvm's lab guest (PodUtils/podvm@T-1662 to PodUtils/podvm@T-1664) takes
  T-345 to T-347 of `pod-netlab` (T-207, partial) when they are done.
  podvm took the reader of the modloop (T-206) and the offline part of
  T-207.
- PodUtils/static-pkgs builds and publishes the static programs that no one
  else publishes in the form that PodUtils needs (the owner, 2026-11-20).
- The session of podcrates coordinates the five sessions: podcrates,
  podrunner (the flagship), podssh, podnet and podvm (the rulings
  "Coordinator" and "COORD only": COORD issues alone; COORD-136, #227, has
  the order of the sessions). The CI work of githome and cfb (the work of
  podrunner) comes first in each project (the ruling "podrunner first").
  The channel of cfb and githome is #223: podcrates answers each in one
  comment that it edits, with the UTC time of each update. cfb gets its CI
  from githome alone, and it is offline until the CI of podrunner and
  githome is complete. podrunner's answer to COORD-135
  (PodUtils/podrunner#294) is in T-922 and T-923.
- The asks of podswarm wait until the podswarm session starts, but for
  T-444, T-447 and T-448 (the ruling "podswarm", call C245). The rest of M8
  that no consumer needs waits (the ruling "Priority").
- The names of `docs/design.md`, section 4, are reserved on crates.io but
  `pod-natprobe`, `pod-tpm`, `pod-gzip` and `pod-h2`: PodUtils/podcrates#261
  (T-1372) asks the owner's local agent. No crate goes to crates.io now (the
  ruling "Releases").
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

The order comes from the owner's rulings "Coordinator", "podrunner first"
(the CI work of githome and cfb, the work of podrunner, comes first),
"Priority" (podvm, podnet and podssh next; the rest of M8 waits),
"podrunner online" and "Sessions online", "The move of podssh" and
"Discipline".

First, the red runs of the State: T-1652, T-1653 and T-1656 (they stop
`v0.87.0`), then T-1657, T-1654, T-1655, T-1658, T-1659, T-1660, T-1661.
Then, in podcrates:
the red nightly (T-916, T-938), the macOS job of `ci` (T-1325), T-1159 (the
ruling "A close by hand": `scripts/issue-sync.py` does not open again an
issue that the owner closed), T-1053 (a lossy run of E2-1 that takes 20 s),
the next scheduled `services.yml` run and the red live runs (T-963,
T-1504). Then the
asks of podrunner (COORD-134, #225): each new ask of podrunner; then the
entries that a need of githome or cfb names for their CI: T-106 (partial;
cfb's A-X-18 waits for cfb's answer on #223, call C792). Then cfb's asks
that podssh takes (call C782, PodUtils/podssh#316): T-112, T-110, T-111,
T-117. Then the owner's proposals (the ruling "Q26: the proposals #275 to
#278"): T-1664, T-1665 (`pod-broker`), T-1668 (the installers), T-1669 and
T-830 (`pod-release`), T-1667 (`pod-unit`), T-1670 with T-111 (`pod-relay`),
T-1663 (`pod-sysinfo`), T-1662 (`pod-converge`), T-1666 (the inference
translator). T-1671 (#278) is a project of its own: it waits for its
repository. Then the open asks of the consumers, podvm's first, then
podnet's, then podssh's:

- podvm: T-975 (a User-Mode Linux kernel for podvm, PodUtils/podvm#602,
  for the parity of PodUtils/podrunner#316); T-977 (a pinned fetch of
  `runsc`, PodUtils/podvm#604); T-1032 (the launcher of `pod-supervise`
  blocks before the start of the payload); T-927 (PodUtils/podvm#584);
  T-1391 (a pinned static `mkfs.erofs`, PodUtils/podvm#668, COORD-251);
  T-1321 (a C backend of `pod-gzip`, measured); T-1428 and T-1430
  (`pod-enter`); T-1522 (podvm's writer of a read-only ext4 disk);
  T-1679 (PodUtils/podvm#709), T-1678 (#708), T-1674 (#701), T-1672
  (#697), T-1673 (#698), T-1676 and T-1677 (#705), T-1675 (#703).
- podnet: T-502 (a headscale harness in podcrates, from podssh's
  `ts-headscale`; PodUtils/podnet#760, COORD-130); T-1451 (`Offer::fit` of
  `pod-relay` takes `Settings::under_cap`), T-1450 (the record heads against
  the window of a link), T-1452; T-1343 (partial: `new_temp_dir` and
  `new_temp_file` are on `main`; the moves of the other crates remain;
  PodUtils/podnet#711, COORD-119); T-1377 and T-1378 (a failure whose text
  holds the words of its cause: `pod-proxy`, the enrolment of `pod-warp`);
  T-879 (`pod-detach`); T-897; T-1433 and T-1434 (an `https` proxy in
  `pod-iroh` and `pod-relay`); T-1528 (a wait for the answer of a VLESS
  server); T-1688, T-1689 and T-1690 (PodUtils/podnet#804); T-1684 and
  T-1685 (#802); T-1680 to T-1683 (#800); T-1686 and T-1687 (#803).
- podssh: T-1169 (`pod-link`, the DNS carrier; PodUtils/podssh#349,
  COORD-139: a test through `unbound`); T-1103 (iroh 1.5 and its fork of
  iroh-relay); T-941 (PodUtils/podssh#319); T-1340 (a key file of `pod-tpm`
  in tpm2-openssl and in go-tpm-keyfiles against swtpm;
  PodUtils/podssh#351); T-1380 (the `Tbs` transport of `pod-tpm` loaded at
  run time, with a time limit), T-1381 (an owner's password in `SoftTpm`,
  and the fallback to the kept storage key) and T-1383 (`Mint` with an
  issuer that is not Ed25519), all of PodUtils/podssh#357; T-1413 (a class
  for a failed write, optional, PodUtils/podssh#363); T-1694 and T-1695
  (PodUtils/podssh#369); T-1691 to T-1693 (PodUtils/podssh#368).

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
   T-039 (`pod-ts`), T-502 (a headscale harness). The rest of `pod-warp`:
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
   `pod-relay` as a feature); then T-204 (a random failure of
   `pod-session`); then T-124 (the failover of the reverse road across the
   relays of several operators, the ruling "Open questions"), T-121 (the
   asks of podnet); then T-197 (`pod-netstack`).
8. **M3, the adapters:** T-028, T-030.
9. **M4, the roads:** T-131 (a defect of `pod-gsr` on Windows ARM64)
   first; then T-036 (with T-856, the vectors of `tokens.json`), T-039.
10. **M5, the upkeep:** T-1343 (partial: the moves of step 2 in the other
    crates, and step 3), then T-932 (the temp files, PodUtils/podvm#567),
    T-917 (the copies of product code that `codegraph.py dups` finds),
    T-1115 (the two copies of the bind of a Unix socket at a long path),
    T-928 (the other readers of an HTTP/1.1 head), T-918 (the helpers that
    the tests copy), T-1044 (the doc tests that the checks for Windows and
    macOS do not compile), T-1146 (the comments of `pod-natprobe` in
    ASD-STE100), T-1463 (a check that stops a `to_string()` of a failure),
    T-1460, T-1453, T-1484 (iroh 1.5); T-789, T-766, T-780 (a test that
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
    top, by the ruling "podrunner first"). T-490 (the server half of ECH,
    #130) waits too. The asks of podswarm that help podswarm alone (T-430
    to T-437, T-440 to T-443, T-445, T-446, T-449, T-450) wait until the
    podswarm session starts (the ruling "podswarm"). T-110 to T-119 wait,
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
- Reserve the names `pod-natprobe`, `pod-tpm`, `pod-gzip` and `pod-h2` on
  crates.io, as for each name of `docs/design.md`, section 4:
  PodUtils/podcrates#261 (T-1372) has the steps.
- Run the block of the last `[gh action] requested` issue, until Q24 is
  answered.

The hand-off of each release is a COORD issue `(to all)`
(`docs/maintenance.md`, "A release").

## Questions for the owner

Write each question as `- **Qn.** QUESTION`, with the entries that it
blocks and a recommendation. Number the questions in sequence from Q27
(Q1 to Q14: `docs/decisions.md`; Q15: the ruling "podswarm"; Q16, Q18 to
Q22, Q23: the rulings of 2026-11-25 in `docs/decisions.md`; Q17: the packages of
ghcr.io are public, no action; Q26: the ruling "Q26: the proposals #275 to
#278"; Q24 and Q25 below).

- **Q24.** The GitHub account of the session has no Actions: a dispatch
  answers "Actions has been disabled for this user" and its pushes start no
  run, so each gate and release goes through an issue
  `[gh action] requested` that the owner's local agent runs. Can the
  account get Actions (or can the session run `gh workflow run` with a
  token that has it)? Blocks: each release; the last request (#274) ended
  red and needs a new one after the fixes. Options: (a) enable Actions for
  the account; (b) keep the request issues; (c) give the session the
  `gh` token of the owner's agent for `workflow_dispatch` only.
  Recommendation: (a).
- **Q25.** The record holds 907 done entries in about 4 MB, and no entry
  may be removed but by a ruling of the owner (`TODO/RULES.md`). Git keeps
  each done entry. May a session move the done entries of the released
  tags out of the area files and the index (the checker then counts the
  rows that stay)? Blocks: nothing; it needs a change of `pod-todo`.
  Options: (a) yes, with a `cargo todo archive` that keeps the counts
  of the removed entries; (b) no, keep the record whole. Recommendation:
  (a). Until the owner rules, the record stays whole (the owner,
  2026-12-01).
