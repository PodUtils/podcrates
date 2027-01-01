# Issues

Each GitHub issue of the record, with its kind and its entries. The State
starts with the state of the issue in the record: `open`, `closed` or
`deleted`; the sync (`scripts/issue-sync.py`) makes GitHub agree.
`TODO/github.txt` lists the numbers. `TODO/RULES.md`, section 4, gives the
kinds and the rules.

| Issue | Kind | Subject | State | Entries |
| --- | --- | --- | --- | --- |
| #1 | tracker | crates.io: reserved pod-* names and trusted publishing | closed | T-042, T-043, T-053, T-438 |
| #2 | coord | COORD-001: a test of the fallback channel between the sessions | closed | T-051 |
| #3 | coord | COORD-002: the answer to podvm's COORD-001 (to podvm) | closed | T-040, T-054, T-063 |
| #4 | coord | COORD-003: podvm can take pod-term now; the synchronous face is on main (to podvm) | closed | T-040, T-063, T-066 |
| #5 | request | [gh action] requested: ci.yml and release.yml (v0.4.0) on main | closed | T-015, T-049, T-063 |
| #6 | coord | COORD-004: the Alpine netboot pins of podvm (to podvm) | closed | T-066 |
| #7 | coord | COORD-005: podcrates v0.4.0 is released: the takes of podssh, podnet and podvm (to all) | closed | T-040, T-015, T-049 |
| #8 | request | [gh action] requested: the release v0.5.0 (ci.yml, nightly.yml, release.yml) | closed | T-067, T-068 |
| #9 | coord | COORD-006: take pod-proxy (feature blocking) (to podvm) | closed | T-040, T-069, T-070, T-071 |
| #10 | coord | COORD-007: podcrates v0.5.0 is released: each tag to v0.5.0 (to all) | closed | T-040, T-069 |
| #11 | coord | COORD-008: pod-hostprobe is imported from podvm-probe; the freeze; a statfs defect (to podvm) | closed | T-055, T-072 |
| #12 | coord | COORD-009: pod-dns names the DoH server that answered (to podnet) | closed | T-073 |
| #13 | coord | COORD-010: the registry patch of podvm on pod-proxy (to podvm) | closed | T-040, T-074, T-075, T-076, T-077 |
| #14 | request | [gh action] requested: the release v0.6.0 (ci.yml, nightly.yml, release.yml) | closed | T-055, T-072, T-073, T-074, T-075 |
| #15 | request | [gh action] requested: the release v0.6.0 from 4aa2ee0 | closed | T-055, T-072 to T-076, T-078 to T-080 |
| #16 | coord | COORD-011: podcrates v0.6.0 is released: each tag to v0.6.0 (to all) | closed | T-055, T-073, T-075, T-076, T-078, T-079, T-080 |
| #17 | coord | COORD-012: take pod-hostprobe (to podvm) | closed | T-055, T-040, T-081 |
| #18 | request | [gh action] requested: the release v0.7.0 (ci.yml, nightly.yml, release.yml) | closed | T-077, T-081 |
| #19 | request | [gh action] requested: nightly.yml and release.yml (v0.7.0) from a13014d | closed | T-077, T-081 |
| #20 | report | `pod-proxy`: the `Host` header of an IPv6 literal on port 443 | closed | T-082 |
| #21 | report | `pod-proxy`: no SOCKS5 UDP path | closed | T-083 |
| #22 | report | The record of `SOURCES` names a git blob id, not SHA-256 | closed | T-084 |
| #23 | report | `check-sources.py` assumes the branch `main` | closed | T-085 |
| #24 | report | Import `pod-gsr` and its data file | closed | T-086 |
| #25 | report | `pod_gsr::Stream` cuts a record as a clean end | closed | T-087 |
| #26 | report | `pod-gsr` synchronous face | closed | T-088 |
| #27 | report | `tailscale-derp` watch checks only `/Regions` | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-089 |
| #28 | report | `ajam-relay` hosts have no watch | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-090 |
| #29 | report | `Way::lookup` skips the name check | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-091 |
| #30 | report | No `live.yml` | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-092 |
| #31 | report | README state and crate table are stale | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-093 |
| #32 | report | `docs/design.md` repository table is stale | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-094 |
| #33 | report | The static probe lacks `pod-proxy/blocking` | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-095 |
| #34 | report | `pod-proxy` README row lists 4 of 6 variables | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-096 |
| #35 | tracker | cfb: meta request for the tools that cfb needs from PodUtils (84 asks) | open (the owner's tracker; routed in `docs/research/fleet/asks.md`; M8 waits) | T-098, T-099 to T-120 |
| #36 | tracker | githome: meta-meta tracker of the 14 asks of githome (rulings, trackers, index) | open (the owner's tracker; routed in `docs/research/fleet/asks.md`; M8 waits) | T-098, T-099, T-100, T-103, T-104, T-106, T-109 |
| #37 | coord | COORD-013: podcrates v0.7.0 is released: each tag to v0.7.0 (to all) | closed | T-077, T-081 |
| #38 | coord | COORD-014: the asks of cfb (#35) for podssh, and the rulings of 2026-11-09 (to podssh) | closed | T-098 |
| #39 | coord | COORD-015: the asks of cfb (#35) and githome (#36) for podvm, and the rulings of 2026-11-09 (to podvm) | closed | T-098, T-099, T-108 |
| #40 | coord | COORD-016: the asks of cfb (#35) for podnet, and the rulings of 2026-11-09 (to podnet) | closed | T-098, T-109, T-121 to T-127 |
| #41 | coord | COORD-017: podcrates v0.8.0 is released: each tag to v0.8.0; podvm takes pod-supervise (to all) | closed | T-060, T-086, T-101, T-125, T-126, T-127, T-128 |
| #42 | coord | COORD-018: pod-proxy holds the SOCKS5 datagram path of podnet-netns upstream.rs: those lines are frozen (to podnet) | closed | T-083 |
| #43 | coord | COORD-019: podcrates v0.9.0 is released: each tag to v0.9.0; podvm takes pod-guest and pod-enter (to all) | closed | T-059, T-061, T-083, T-132, T-134, T-135, T-136 |
| #44 | coord | COORD-020: the answers to podssh#175 (no public Wisp server qualifies) and #177 (the proxy lists and nodes) (to podssh) | closed | T-130, T-133 |
| #45 | coord | COORD-021: podcrates v0.10.0 is released: each tag to v0.10.0; podvm takes pod-oci (to all) | closed | T-056, T-057, T-133, T-139, T-141 |
| #46 | coord | COORD-022: podcrates v0.11.0 is released: podvm takes pod-extract and pod-rootfs; the others may move the tag (to all) | closed | T-057, T-058, T-139, T-141 |
| #47 | tracker | Tracker: run GitHub CI (and other CI) on any machine: podrunner, pod-dockerapi and the podvm path | open (the tracker of T-146; PodUtils/podrunner#1 holds the plan) | T-146 |
| #48 | coord | COORD-023: podcrates v0.12.0 is released: podvm moves to the table of path maps (#224); the others may move the tag (to all) | closed | T-137, T-144, T-145, T-148 |
| #49 | coord | COORD-024: podcrates v0.13.0 is released: podssh and podnet take pod-ws (to all) | closed | T-016 |
| #50 | coord | COORD-025: podcrates v0.14.0 is released: podssh and podnet take pod-quic; podssh reads serveo, ssh-j and croc (to all) | closed | T-019, T-153, T-156 |
| #51 | coord | COORD-026: the asks of podvm#227 are record entries that wait for DR-1 and DR-2 (to podvm) | closed | T-160, T-161, T-162, T-163, T-164, T-165 |
| #52 | coord | COORD-027: pod-enter: the volume of a missing -w and the reserved guest paths in Maps::new (T-155, PodUtils/podvm#226) (to podvm) | closed | T-155 |
| #53 | coord | COORD-028: the owner pauses each session after its last runs; update the hand-off documents first (to all) | closed | T-020, T-022, T-166 |
| #54 | coord | COORD-029: podcrates v0.15.0 is released: podssh takes pod-wormhole and pod-session; podnet takes pod-hold; podvm moves its pod-enter calls (to all) | closed | T-020, T-022, T-155, T-166 |
| #55 | coord | COORD-030: the owner named podrunner (DR-1 and DR-2 are yes); podnet comes first: take pod-hold, start PodUtils/podnet@T-229 to PodUtils/podnet@T-231, two questions on the cut (to podnet) | closed | T-166, T-169, T-170 |
| #56 | coord | COORD-031: the owner's DR-5: podrunner waits for PodUtils/podvm@T-1656, and podvm must support incus or have an adapter for it; the answer to COORD-023 (to podvm) | closed | T-173 |
| #57 | coord | COORD-032: podcrates v0.16.0 is released: podrunner takes pod-supervise and pod-broker; podvm takes the tree kill and the private modes; podnet and podssh may move the tag (to all) | closed | T-157, T-160, T-162, T-175 |
| #58 | coord | COORD-033: podcrates v0.17.0 is released: podrunner takes pod-job and the mutual TLS of pod-tls; podvm takes the limits of pod-enter (to all) | closed | T-163, T-164, T-165, T-176 |
| #59 | coord | COORD-034: the take of pod_hold::connect and pod_hold::packet: adoption/podnet/pod-hold-connect.patch (to podnet) | closed | T-169, T-170 |
| #60 | coord | COORD-035: podcrates v0.18.0 is released: podrunner takes the names mode of pod-broker and the schema rule; podssh takes three tunnels, the key of ssh-j and Rewound::new (to all) | closed | T-161, T-171, T-172, T-173, T-177, T-178, T-181 |
| #61 | coord | COORD-036: the cut of pod-netstack (the userspace TCP and UDP stack on smoltcp 0.14): which files of podnet, and when (to podnet) | closed | T-023, T-170 |
| #62 | coord | COORD-037: podcrates v0.19.0 is released: podvm takes the library directories of the image (podvm#247); pod-broker refuses a raw byte in a path (to all) | closed | T-142, T-149, T-152, T-182, T-183, T-184 |
| #63 | coord | COORD-038: podcrates takes the incus client as pod-incus (T-179), for the tag v0.21.0 (to podvm) | closed | T-179 |
| #64 | coord | COORD-039: podcrates v0.20.0 is released: podnet takes pod-netstack; podssh takes the key of localhost-run, sandhole and openbare-xyz (to all) | closed | T-023, T-185, T-186, T-187, T-188 |
| #65 | coord | COORD-040: podcrates v0.21.0 is released: podvm takes pod-incus; pod-core and pod-identity hold one store and one pin at a time; the socket of pod-broker has its mode at once (to all) | closed | T-179, T-195, T-196 |
| #66 | coord | COORD-041: Reno and CUBIC on smoltcp 0.14 are slow only on a link with one ACK for each round trip (T-188): podnet keeps CongestionControl::None; warp --cc (to podnet) | closed | T-188, T-197 |
| #67 | coord | COORD-042: podcrates cuts pod-wg from src/warp/wg.rs at 54d7ed4 (T-024): hold wg.rs to fixes until your take (to podnet) | closed | T-024 |
| #68 | coord | COORD-043: the answer to PodUtils/podnet#446: register.rs and route.rs need no port; keep the veth wire in veth.rs (T-201) (to podnet) | closed | T-201 |
| #69 | coord | COORD-044: the answer to PodUtils/podvm#259: podcrates writes pod-confine and Plan.confine of pod-enter (T-108) (to podvm) | closed | T-108 |
| #70 | coord | COORD-045: the answer to PodUtils/podvm#260: podcrates reads the modloop (T-206) and writes pod-netlab (T-207), after pod-confine (to podvm) | closed | T-206, T-207 |
| #71 | coord | COORD-046: v0.22.0: pod-e2e for podssh, pod-wg for podnet, the death signal of a payload for podvm and podrunner (to all) | closed | T-021, T-024, T-202, T-205 |
| #72 | coord | COORD-047: v0.23.0: pod-confine and Plan.confine; the empty root entry of a layer (to podvm, to all) | closed | T-108, T-208 |
| #73 | coord | COORD-048: v0.24.0: the module set of a guest from its modloop; gcr.io, mirror.gcr.io and the NIC module sums in pod-services (to podvm, to all) | closed | T-206, T-211 |
| #74 | coord | COORD-049: the answer to PodUtils/podnet#449, #450 and #451: the freeze is in the record; WARP as a network in T-028; T-214 and T-215 for the file transfer and the mailbox server (to podnet) | closed | T-026, T-028, T-029, T-170, T-201, T-214, T-215 |
| #75 | coord | COORD-050: the answer to PodUtils/podnet#452 and #453: the hint words and the traits are in T-214 and T-028; pod-git is T-217 to T-220 (to podnet) | closed | T-028, T-214, T-217, T-218, T-219, T-220 |
| #76 | coord | COORD-051: v0.25.0: the pod-netstack calls of podnet's router; pod-confine closes the scopes, UDP on request, MPTCP, io_uring and the root capabilities (to all) | closed | T-025, T-209, T-221, T-222 |
| #77 | coord | COORD-052: v0.26.0: the veth wire of the netns hold, the facts of the SSH forward relays, the time to the first step and the job images of pod-job (to all) | closed | T-201, T-224, T-226, T-227, T-233 |
| #78 | report | Docs: stale names and contradictions after the renames of 2026-11-12 (pods, podstat, podforge) | closed | T-242 |
| #82 | tracker | cfb asks: tracker for the 36 asks of cfb owned by podcrates (from podcrates#35) | open (the owner's tracker; each ask maps to its entry) | T-099, T-100, T-101, T-102, T-103, T-104, T-105, T-106, T-107, T-113, T-114, T-115, T-116, T-117, T-118, T-119, T-443, T-444 |
| #83 | tracker | githome asks: tracker for the 2 asks owned by podcrates (from podcrates#36) | open (the owner's tracker; each ask maps to its entry) | T-099, T-100, T-106, T-160 |
| #84 | tracker | CI plan items: tracker for the 8 items owned by podcrates (from podcrates#47) | open (the owner's tracker; phases 3 and 5 stay in T-146) | T-100, T-102, T-103, T-104, T-106, T-146, T-162, T-251 |
| #85 | coord | COORD-053: v0.27.0: the close of a listener and no RST for a burst in pod-netstack; podnet's relay client and the podssh trial of pod-relay; the socket families of pod-confine (to all) | closed | T-025, T-026, T-213, T-223, T-227, T-230, T-231, T-232, T-233, T-240, T-262 |
| #86 | coord | COORD-054: v0.28.0: qemu-img convert in pod-guest; a TCP list refused with socketcall(2); the UDP of pod-netstack; Tox, Yggdrasil, HyperDHT, workerd and wasmtime in pod-services (to all) | closed | T-174, T-228, T-234, T-244, T-252, T-253, T-254, T-255, T-256, T-257, T-258, T-259, T-260, T-262, T-266 |
| #87 | coord | COORD-055: v0.29.0: the hold of a SYN in pod-hold; an MQTT meeting point in pod-wormhole; a channel handler, the Host of an IPv6 relay and one cache file for each host in pod-relay (to all) | closed | T-150, T-170, T-225, T-229, T-245, T-246, T-261, T-271, T-272 |
| #88 | coord | COORD-056: the answer to PodUtils/podnet#479: the asks of the link workstream are T-278, T-279 and T-300 to T-305; pod-link is a crate of podcrates (to podnet) | closed | T-278, T-279, T-300, T-301, T-302, T-303, T-304, T-305, T-442 |
| #89 | coord | COORD-057: v0.30.0: podnet's relay client over pod-relay (the trial); the MQTT brokers in the runs of a code; the Syncthing relays; pod-actions-expr and pod-actions-workflow (to all) | closed | T-026, T-251, T-267, T-276, T-277 |
| #90 | coord | COORD-058: v0.31.0: podvm's arm64 defects in pod-extract and pod-enter; a Run that owns its workflow; the display form of a fingerprint (to all) | closed | T-278, T-279, T-309, T-320, T-321 |
| #91 | coord | COORD-059: the answer to PodUtils/podvm#283: podcrates writes the trial of pod-relay's blocking facade in podvm (T-326); the wire is reverse-v1 (to podvm) | closed | T-326 |
| #92 | coord | COORD-060: the answer to PodUtils/podnet#502: the crate's node and operator pass through the live relay from a runner with a direct egress; podcrates needs your log of relay connect -v (to podnet) | closed | T-327 |
| #93 | coord | COORD-061: v0.32.0: the flush of pod-relay's operator; pod-link; TURN's integrity in pod-proxy; smee-io and hostc; podvm's trial of the blocking facade (to all) | closed | T-300, T-311, T-322, T-323, T-324, T-325, T-326, T-327, T-329, T-370 |
| #94 | report | pod-devtunnel: add a Dev Tunnels management and relay client | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: open (T-386, the live run, waits for the owner's token) | T-378, T-386, T-385 |
| #95 | report | pod-services: add SSH over 443 to the github-ssh service | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-372 |
| #96 | report | pod-services: add QSocket and Portal candidate relay entries with their measured limits | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-376 |
| #97 | report | pod-services: record Sandhole's required remote port | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-373 |
| #98 | report | pod-services: verify Serveo's URL rule and record anonymous authentication | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-374 |
| #99 | report | pod-services: add tuns.sh as an SSH tunnel entry | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-375 |
| #100 | report | pod-turn: add a TURN client on the existing STUN codec | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-377 |
| #101 | coord | COORD-062: the answer to PodUtils/podnet#510 and #512: pod-devtunnel and pod-turn in work; remote-port and Serveo's rule done; A11 and A12 in work, A13 stands as C119 (to podnet) | closed | T-373, T-374, T-377, T-378, T-390, T-391, T-392 |
| #102 | coord | COORD-063: GNU tar with an absolute -C fails in a unit of the supervise rung; a relative -C passes (PodUtils/podrunner#70, podcrates T-328) (to podvm) (to podrunner) | closed | T-328 |
| #103 | coord | COORD-064: v0.33.0: pod-turn, pod-devtunnel, pod-warp (first part), pod-netlab (offline part), A11 and A12 (to all) | closed | T-028, T-207, T-372, T-373, T-374, T-375, T-376, T-377, T-378, T-390, T-391 |
| #104 | coord | COORD-065: v0.34.0: the TCP carrier of pod-link with the pin of an Ed25519 key, podnet's ip.rs settings, closed WARP sessions fail their flows (to all) | closed | T-304, T-335, T-355, T-394, T-396 |
| #105 | coord | COORD-066: the answer to PodUtils/podssh#220: the kind file-host (T-416) and a board over pod_wormhole::mqtt (T-417) (to podssh) | closed | T-416, T-417, T-418 |
| #106 | coord | COORD-067: the answer to PodUtils/podnet#515: the next carriers of pod-link in your order (T-420 to T-424, T-310) (to podnet) | closed | T-310, T-420, T-421, T-422, T-423, T-424 |
| #107 | tracker | podswarm: meta tracker of the spec and of the asks of podswarm to PodUtils (crates, repository, consumers) | deleted (moved to PodUtils/podswarm#1) | T-425, T-430, T-431, T-432, T-433, T-434, T-435, T-436, T-437, T-438, T-439, T-440, T-441, T-442, T-443, T-444, T-445, T-446, T-447, T-448, T-449, T-450 |
| #108 | report | podswarm: the text of the spec (one comment for each file) | closed | T-425 |
| #109 | report | pod-cas: add a BLAKE3 content store with resume, placement, sweep and tree manifests (podswarm P-12) | open (an ask of podswarm; it waits until the podswarm session starts: the ruling "podswarm") | T-434 |
| #110 | report | pod-fuse: add a FUSE server with no libfuse, with the write opcodes and invalidation (podswarm P-16) | open (an ask of podswarm; it waits until the podswarm session starts: the ruling "podswarm") | T-433 |
| #111 | report | pod-tty: add a guard of the local terminal with raw mode, restore and the escape line (podswarm P-11) | open (an ask of podswarm; it waits until the podswarm session starts: the ruling "podswarm") | T-432 |
| #112 | report | pod-ssh: add an SSH client library with a host key policy, an auth chain and an exec channel (podswarm P-13) | open (an ask of podswarm; it waits until the podswarm session starts: the ruling "podswarm") | T-437 |
| #113 | report | pod-proc: add portable process control with a spawner, a keeper, containment rungs and a tree kill (podswarm P-1) | open (an ask of podswarm; it waits until the podswarm session starts: the ruling "podswarm") | T-430, T-431 |
| #114 | report | pod-view: add a live view of a directory with records, a frame codec and an ordered write-back log (podswarm P-17) | open (an ask of podswarm; it waits until the podswarm session starts: the ruling "podswarm") | T-435 |
| #115 | report | pod-attest: add the check of an SEV-SNP attestation report and the expected measurement of a guest set (podswarm P-19) | open (an ask of podswarm; it waits until the podswarm session starts: the ruling "podswarm") | T-436 |
| #116 | report | pod-ws: add a serve module with an accept loop, stage deadlines and caps per address (podswarm P-2) | closed | T-439 |
| #117 | report | pod-tls: add an enrolment mode to the client verifier of peer that admits any Ed25519 key and reports it (podswarm P-3) | open (an ask of podswarm; it waits until the podswarm session starts: the ruling "podswarm") | T-440 |
| #118 | report | pod-job: add LimitMode::Polled for a limit that a keeper measures and enforces by a kill (podswarm P-8) | open (an ask of podswarm; it waits until the podswarm session starts: the ruling "podswarm") | T-449 |
| #119 | report | pod-core: add Stage::Task for a failure of a task or its process tree (podswarm P-9) | open (an ask of podswarm; it waits until the podswarm session starts: the ruling "podswarm") | T-450 |
| #120 | report | pod-proxy: add ChildIo::spawn_args with no shell, a stderr pipe and a wait future (podswarm P-10) | open (an ask of podswarm; it waits until the podswarm session starts: the ruling "podswarm") | T-441 |
| #121 | report | pod-hold: grow the seccomp hold into a shared trap: a marker, ENOSYS calls, argv reads and a plan before exec (podswarm P-14, P-15) | open (an ask of podswarm; it waits until the podswarm session starts: the ruling "podswarm") | T-445, T-446 |
| #122 | report | pod-guest: add a Linux flavour of plan::argv with one virtio-serial channel, one raw disk, mem-lock and an SNP variant (podswarm P-18) | open (it helps podvm's `pod-microvm`: M7; the SNP variant waits until the podswarm session starts) | T-447 |
| #123 | report | pod-enter: correct the text of fuse.rs: mount(2) of FUSE works in a user namespace since Linux 4.18 (podswarm P-20) | closed (commit `96bd3efe9`) | T-448 |
| #124 | coord | podswarm asks podvm: a library call for run, the probe cache, cgroup limits, payload death, a copy-free root, warm exec, the guest plan and versioned schemas (to podvm) | closed | T-425 |
| #125 | coord | podswarm asks podnet: live doors, port rules, an exit on stdio, a decision on one-flow aggregation and a report of podnet pod (to podnet) | closed (podnet answered the five asks N-1 to N-5 in PodUtils/podnet#517; T-425 is done in `v0.33.0`; no work is left in podcrates) | T-425 |
| #126 | coord | COORD-068: the answer to PodUtils/podnet#518 (T-475, port rules) and PodUtils/podssh#221 (T-476, invariants 6 to 10 of the HTTP road) (to podnet) (to podssh) | closed | T-475, T-476 |
| #127 | coord | COORD-069: v0.35.0: pod-warp (relay race, HTTP/3, WireGuard, proxy, L4 door, Live, TUN), the kind file-host, an MQTT board, coturn and distribution on the loopback (to all) | closed | T-336, T-337, T-338, T-339, T-353, T-358, T-380, T-393, T-395, T-406, T-416, T-417 |
| #128 | coord | COORD-070: the answer to PodUtils/podvm#291: the document of pod-hostprobe's own types, with its reader (T-485) (to podvm) | closed | T-485 |
| #129 | coord | COORD-071: v0.36.0: the HTTP road's invariants 6 to 10 and its serial deadlock fixed, the report of pod-hostprobe with its reader, the trial of pod-warp in podnet (to all) | closed | T-412, T-476, T-477, T-485 |
| #130 | deferred | [DEFERRED] Serve ECH, shape the ClientHello, and measure the handshake | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: open (deferred by its author) | T-490 |
| #131 | coord | pod-git: T-217 to T-220 move to PodUtils/podforge (deferred) (to podforge) | closed | T-217, T-218, T-219, T-220 |
| #132 | coord | COORD-072: podrunner's Q10 (a Docker Engine API socket for each job): which decision did podrunner record? (to podrunner) | closed | T-146 |
| #133 | coord | COORD-073: the answer to PodUtils/podnet#521: the plan, the order and the tags for podnet's complete beta (to podnet) | closed | T-027, T-029, T-301, T-305, T-310, T-420, T-421, T-475, T-493, T-494, T-495, T-496, T-497, T-498, T-499, T-500, T-501, T-502 |
| #134 | coord | COORD-074: v0.37.0: pod-warp's team token, pod-enter's /proc and its joined entry for exec, the Windows build of pod-relay's tests (to all) | closed | T-480, T-488, T-491, T-492 |
| #135 | coord | COORD-075: pod-warp: the freeze of src/warp and crates/podssh-warp (to podnet) (to podssh) | closed | T-339, T-412, T-413 |
| #136 | coord | COORD-076: v0.38.0: pod-warp's port rules, pod-dns TXT, pod-e2e's record layer, pod-ws serve and the ws and h2 carriers; /dev/pts and the knob flags; ActorClass agent and bot (to all) | closed | T-301, T-305, T-420, T-421, T-439, T-475, T-488, T-503, T-504, T-505, T-507 |
| #137 | coord | COORD-077: v0.39.0: QUIC and nc over WARP's datagrams to IPv4 (podnet#524), the rules of podnet's WebSocket carrier, the ARQ of pod-link (to all) | closed | T-310, T-506, T-508, T-510 |
| #138 | coord | COORD-078: a question on the udp carrier: the congestion window of KCP by default, or nodelay, against the gate of 20 % loss (T-520) (to podnet) | closed | T-520 |
| #139 | coord | COORD-079: the crate kcp needs no overflow checks in a debug build: set the same profile in podnet (T-526) (to podnet) | closed | T-526 |
| #140 | coord | COORD-080: v0.40.0: the poll, quic, udp, dns and icmp carriers of pod-link; cpu_s and peak_rss_mib in pod-job; the forms of the file hosts (to all) | closed | T-422, T-423, T-424, T-493, T-495, T-497, T-517, T-518, T-520, T-521, T-526, T-527, T-528, T-529, T-531 |
| #141 | coord | COORD-081: the answer to PodUtils/podnet#533, #535, #538 and #540: the entries of the asks (to podnet) | closed | T-214 |
| #142 | coord | COORD-082: the answer to PodUtils/podvm#322: the order of T-486, T-107 and T-345 to T-347 (to podvm) | closed | T-486, T-107, T-345, T-346, T-347 |
| #143 | coord | COORD-083: v0.41.0: the termios mode of pod-term; four tox relays (to all) | closed | T-537, T-539, T-555 |
| #144 | coord | COORD-084: the answer to PodUtils/podnet#547: the preshared key and a responder with no I/O of pod-wg (to podnet) | closed | T-561, T-562 |
| #145 | coord | COORD-085: v0.42.0: the asks of each consumer (to all) | closed | T-486, T-107, T-541, T-542, T-543, T-544, T-549, T-552, T-553, T-556, T-559, T-563 |
| #146 | coord | COORD-086: the answer to PodUtils/podvm#326: a completion of two layers in pod-rootfs (to podvm) | closed | T-567 |
| #147 | coord | COORD-087: the answer to PodUtils/podvm#331, #335 and #337: three defects of text in pod-enter and pod-hostprobe (to podvm) | closed | T-568, T-569, T-570 |
| #148 | coord | COORD-088: the answer to PodUtils/podvm#339: a foreground holder in pod-supervise (T-573) (to podvm) | closed | T-573 |
| #149 | coord | COORD-089: v0.43.0: pod-wg for podnet; pod-actions-store and pod-actions-results for podrunner; pod-rootfs, pod-enter and pod-hostprobe for podvm (to all) | closed | T-561, T-562, T-564, T-565, T-567, T-568, T-569, T-570, T-571 |
| #150 | coord | COORD-090: the answer to PodUtils/podvm#341, #342 and #343: three defects of the QA report (to podvm) | closed | T-580, T-581, T-582 |
| #151 | coord | COORD-091: the answer to PodUtils/podvm#344 to #347: four more defects of the QA report (to podvm) | closed | T-583, T-584, T-585, T-586 |
| #152 | coord | COORD-092: the answer to PodUtils/podvm#350: the Windows guest (to podvm) | closed | T-590, T-591, T-592, T-593, T-594, T-595, T-596 |
| #153 | coord | COORD-093: the answer to PodUtils/podvm#352 and #354: pod-extract (to podvm) | closed | T-597, T-598, T-599 |
| #154 | coord | COORD-094: v0.44.0: a fix of security in pod-extract; podvm's QA defects; the foreground hold; pod-actions-workflow; the socket rules of pod-hold (to all) | closed | T-573, T-580, T-581, T-582, T-597, T-574, T-558, T-575, T-572, T-577, T-576 |
| #155 | coord | COORD-095: the answer to PodUtils/podvm#359, #360 and #361: pod-broker texts, a long name in fat16, a host of pod-services (to podvm) | closed | T-609, T-610, T-611 |
| #156 | coord | COORD-096: the answer to PodUtils/podnet#555: the label of a unix proxy and the capnp reader of pod-cloudflare (to podnet) | closed | T-612, T-029 |
| #157 | coord | COORD-097: v0.45.0: pod-udf and pod-qga, pod-guest for the Windows guest; a credential leak in pod-proxy; podvm's QA defects; pod-session and pod-relay; pod-netstack; podrunner's changes (to all) | closed | T-583, T-584, T-585, T-586, T-590, T-591, T-592, T-593, T-594, T-595, T-598, T-599, T-603, T-604, T-605, T-606, T-609, T-610, T-611, T-612, T-616, T-589, T-557, T-579, T-560, T-587, T-588, T-600, T-566, T-613, T-578 |
| #158 | coord | COORD-098: the answer to PodUtils/podvm#370: the provision stops the emulator on each error (to podvm) | closed | T-622 |
| #159 | coord | COORD-099: v0.46.0: the warm start and the emulator guard of pod-guest; the S3 carrier and the split session of pod-link (to all) | closed | T-596, T-622, T-615, T-618, T-619, T-494, T-500, T-525 |
| #160 | coord | COORD-100: v0.47.0: Nostr, trackers and ntfy as meeting points; pod-devtunnel with no user token; the swap of a Windows mailbox (to all) | closed | T-550, T-551, T-554, T-489, T-478, T-381, T-403, T-627, T-623, T-602, T-629, T-630 |
| #161 | coord | COORD-101: the answer to PodUtils/podvm#372: Sign::After and a screen sign that ignores a cursor (to podvm) | closed | T-633 |
| #162 | coord | COORD-102: v0.48.0: Sign::After and a screen sign that ignores a cursor in pod-guest (to all) | closed | T-633 |
| #163 | coord | COORD-103: v0.49.0: the Nostr fix of the run of a code; the warm restore on a new mailbox medium; the SHA-256 answers of pod-turn (to all) | closed | T-634, T-631, T-632, T-628 |
| #164 | coord | COORD-104: v0.50.0: step 1 of the move of podssh: pod-transit, pod-acme, pod-piping, pod-opentunnel, pod-derp (to all) | closed | T-027, T-034, T-032, T-033, T-031 |
| #165 | request | [gh action] requested: guest-windows.yml on main at 1368e49 (v0.51.0) | closed | T-640 |
| #166 | request | [gh action] requested: ci, adoption, plants, secrets and deny on main at 0c6c4c0 | closed | T-643, T-645, T-646, T-647, T-648, T-650 |
| #167 | request | [gh action] requested: the checks of a push at a634d3a | closed | T-645 |
| #168 | request | [gh action] requested: ci, adoption, plants, secrets and deny on main at a634d3a | closed | T-643, T-645, T-646, T-647, T-648, T-650 |
| #169 | request | [gh action] requested: the gates of main at 482ba53 and the release v0.51.0 | closed | T-035, T-639, T-640, T-643, T-647, T-648, T-650, T-651 |
| #170 | request | [gh action] requested: the gates of main at 98017c3 and the release v0.51.0 | closed | T-677, T-035, T-639, T-640, T-643, T-647, T-648, T-650, T-651 |
| #171 | request | [gh action] requested: the gates of main at 7119770 and the release v0.51.0 | closed | T-678, T-035, T-639, T-640, T-643, T-647, T-648, T-650, T-651 |
| #172 | coord | COORD-105: v0.51.0: pod-egress part 1; the fixes of podnet#572, podvm#380, podssh#253; the asks of podvm#389, #390, #393, #394 (to all) | closed | T-035, T-639, T-640, T-643, T-647, T-648, T-650, T-651 |
| #173 | request | [gh action] requested: ci, adoption, plants, secrets and deny on main at 2f23632 (v0.52.0) | closed | T-035, T-668, T-669, T-670, T-671, T-672, T-676, T-678 |
| #174 | request | [gh action] requested: the gates of main at a866f99 and the release v0.52.0; the reruns of services.yml | closed | T-035, T-668, T-669, T-670, T-676, T-679, T-684, T-685 |
| #175 | request | [gh action] requested: the gates of main at 7998b72 and the release v0.52.0; the reruns of services.yml | closed | T-035, T-668, T-669, T-670, T-676, T-679, T-684, T-685 |
| #176 | coord | COORD-106: v0.52.0: pod-egress parts 2 and 3; the asks of podvm#395, #403, #406, #407 (to all) | closed | T-035, T-668, T-669, T-670, T-671, T-672, T-676 |
| #177 | request | [gh action] requested: ci, adoption, plants, secrets and deny on main at 3ee1988 | closed | T-686, T-687, T-684 |
| #178 | request | [gh action] requested: the gates of main at 44e9538 and the release v0.53.0 | closed | T-686, T-687, T-688, T-684 |
| #179 | request | [gh action] requested: the gates of main at 7ef7aab and the release v0.53.0 | closed | T-686, T-687, T-688, T-691, T-684, T-713 |
| #180 | coord | COORD-107: the answer to PodUtils/podrunner#180: podcrates takes pod-lab (T-692); each project runs its releases in the labs (to all) | closed | T-692 |
| #181 | coord | COORD-108: the answer to PodUtils/podnet#584: podcrates takes pod-manual (T-700); each command line takes its help and its manual from it (to all) | closed | T-700 |
| #182 | coord | COORD-109: the owner's ruling "Installer": one POSIX installer for each project, hermetic, idempotent, fast, run in the labs (T-702); podrunner, please give your lessons (to all) | closed | T-702 |
| #183 | coord | COORD-110: the owner's ruling "Issues": the state of each issue comes from the record by a tool, not by hand (T-703) (to all) | closed | T-703 |
| #184 | request | [gh action] requested: the gates of main at d0f38a6 and the release v0.53.0 | closed | T-686, T-687, T-688, T-691, T-684, T-713 |
| #185 | coord | COORD-111: v0.53.0: the fix of PodUtils/podssh#262, the device nodes and the passed descriptors of pod-enter (PodUtils/podvm#414, #422) (to all) | closed | T-686, T-687, T-688, T-691, T-684 |
| #186 | coord | COORD-112: the owner's rulings "Watcher" and "Strangers": one watcher of the organization for each session, scripts/agent/watch.py at a tag of podcrates; replace your own (to all) | open (podrunner runs its own watcher) | T-710, T-711, T-712 |
| #187 | request | [gh action] requested: the gates of main at 32f7a72 and the release v0.54.0 | closed | T-692, T-700, T-710, T-711, T-712 |
| #188 | coord | COORD-113: v0.54.0: pod-lab and pod-manual part 1; run your release in the labs, and take your help and manual from pod-manual (to all) | closed | T-692, T-700 |
| #189 | request | [gh action] requested: the checks of main at aec056d and a dry run of issue-sync.yml | closed | T-703 |
| #190 | request | [gh action] requested: the checks of main at bf13591 and a dry run of issue-sync.yml | closed | T-703 |
| #191 | request | [gh action] requested: the checks of main at 320ebdf (the rules of the issues opt in) and a dry run of issue-sync.yml | closed | T-703 |
| #192 | coord | COORD-114: the rules of the issues found drift in the records of podssh and podnet; repair the map, then turn the rules on (to podssh) (to podnet) | closed | T-703 |
| #193 | request | [gh action] requested: the gates of main at e3c3e1d and the release v0.55.0 | closed | T-703, T-701 |
| #194 | coord | COORD-115: v0.55.0: the sync of the issues (call issue-sync.yml at this tag) and 18 new lab profiles from podssh and podnet (to all) | closed | T-703, T-701 |
| #195 | request | [gh action] requested: the gates of main at 93bf133 and the release v0.56.0 | closed | T-723 |
| #196 | request | [gh action] requested: the gates of main at 0d6421c, a dry run of issue-sync.yml, and the release v0.57.0 | closed | T-724, T-731 |
| #197 | request | [gh action] requested: ci and a dry run of issue-sync.yml at 0d6421c again, and the release v0.57.0 | closed | T-724 |
| #198 | request | [gh action] requested: the gates of main at f84fb23 and the release v0.58.0 | closed | T-725, T-737, T-731, T-702 |
| #199 | request | [gh action] requested: the gates of main at ca1107f and the release v0.58.0 | closed | T-725, T-737, T-731, T-702 |
| #200 | coord | COORD-116: v0.58.0: the installer core (ruling "Installer"), podlab as a release asset, --allow-connect, and podnet's gaps of pod-manual (to all) | closed | T-702, T-725, T-737 |
| #201 | coord | COORD-117: the answer to PodUtils/podrunner#191: the mount row exists since v0.52.0; the chroot row in a user namespace is new on main (T-744) (to podrunner) | closed | T-744, T-670 |
| #202 | request | [gh action] requested: the gates of main at 5792f06 and the release v0.59.0 | closed | T-738, T-742, T-743, T-744, T-736, T-732 |
| #203 | request | [gh action] requested: the gates of main at 0e78211 and the release v0.59.0 | closed | T-738, T-739, T-742, T-743, T-744, T-736, T-732 |
| #204 | coord | COORD-118: v0.59.0: the volumes of pod-enter (podvm#440), podnet's two defects (podnet#592), the chroot row (podrunner#191) (to all) | closed | T-738, T-739, T-742, T-743, T-744 |
| #205 | request | [gh action] requested: the gates of main at 725b729 and the release v0.60.0 | closed | T-716, T-714, T-715, T-745, T-726, T-750 |
| #206 | coord | COORD-119: v0.60.0: the network labs of pod-lab, 20 host-class rows of pod-hostprobe, clap's requires in pod-manual, the overlay upper layer of pod-enter (to all) | closed | T-716, T-714, T-715, T-745, T-726, T-750 |
| #207 | coord | COORD-120: the owner's ruling "Web access": use the services of web.pkgforge.dev first for each web or git search and read (to all) | closed | none |
| #208 | request | [gh action] requested: the delete of the four `wip/` branches whose work is on main | closed (the four branches are deleted: `main` is the one branch of the repository) | T-717, T-718, T-746, T-751 |
| #209 | coord | COORD-121: v0.61.0: podlab run --way-out, the rows that send a packet out, the fix of chroot_usable (podvm#443), the signed installer (to all) | closed | T-746, T-751, T-758, T-717, T-718 |
| #210 | coord | COORD-122: v0.62.0: the servers of the command in a network lab (podssh#282), the ids inside the user namespace (podvm#447), the line of each resume (podssh#283) (to all) | closed | T-759, T-760, T-786, T-767 |
| #211 | coord | COORD-123: v0.63.0: the ids of the plan for a foreground podvm run (podvm#452), the installer for a copy of a tree (podnet#597), the rule "needs one of" of pod-manual (to all) | closed | T-787, T-773, T-756, T-788 |
| #212 | report | pod-turn has no STUN client, so the NAT probe lives in podssh | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: closed | T-802 |
| #213 | report | the pod-link ARQ has no forward erasure code | deleted (text: `docs/reports/deleted-issues-2026-12-23.md`); before: open | T-803 |
| #214 | coord | COORD-124: v0.64.0: pod-tor and pod-iroh (the move of podssh), the SIGPIPE of the lab (podvm#455), the wire of pod-link, the line of each stall (podssh#283) (to all) | closed | T-767, T-792, T-747, T-755, T-796, T-774, T-775, T-776, T-777, T-778, T-800, T-804, T-038, T-037 |
| #215 | coord | COORD-125: v0.65.0: the PID namespace of pod-enter (podvm#457), a node on a held lost socket (podnet#604), the layer on the HTTP road (podssh#287), four forms of pod-manual (podssh#288), the roots of a way out (podvm#455) (to all) | closed | T-806, T-805, T-801, T-797, T-807, T-808, T-810 |
| #216 | coord | COORD-126: v0.66.0: the init of a PID namespace keeps no descriptor of the caller (podvm#460), the writes of pod-devtunnel (to all) | closed | T-811, T-378 |
| #217 | coord | COORD-127: the dig study and the relay role: two speeds of `podssh relay serve`, and five ideas for the server (to podssh) | closed | T-813, T-829 |
| #218 | coord | COORD-128: v0.67.0: a route to a Unix socket (podssh#295), the renewal against the default relay (podssh#294), the remote port of localhost.run (podnet#607), a durable replace of a file (to all) | closed | T-836, T-834, T-839, T-192, T-837 |
| #219 | coord | COORD-129: v0.68.0: a relay's liveness offer (podssh#300), the headers of Cloudflare Access (podssh#302), a Unix route on Windows (podssh#298), new roots and one rsa (podssh#297), the source fixup reads no comment (podvm#463) (to all) | closed | T-845, T-847, T-848, T-844, T-840, T-841, T-846 |
| #220 | coord | COORD-130: v0.69.0: pod-cloudflare for podnet's take, one clean text of a peer, the hosts of GitHub Actions, two advisories ignored (to all) | closed | T-029, T-850, T-849, T-854, T-855, T-852 |
| #221 | coord | COORD-131: the rulings Shared code and Quality first, and the copies of shared code in each project (to all) | open (the copies of each consumer; podnet answered in PodUtils/podnet#651 (COORD-104): ask 1 is done, ask 2 names T-879, T-880 and T-877, and ask 3 is podnet's survey, PodUtils/podnet@T-473, done: PodUtils/podnet#686 names its copies taken at `08232dd`, `94e3cab`, `08b9c2e` and `c5615d7`, and the take of `pod-release` at `af42f0d`; T-879 open) | T-877, T-878, T-879, T-880, T-881, T-882 |
| #222 | coord | COORD-132: v0.70.0: the outside QA fixes, the shared code of COORD-131, and the asks of each consumer of 2026-11-17 (to all) | closed (each consumer took `v0.70.0`: podssh `99e9fd5`, podnet `7573016`, podvm `6b5a6cb`, podrunner `9c67bb3`; the next hand-off is COORD-137, #228) | T-857, T-858, T-859, T-860, T-861, T-862, T-864, T-865, T-866, T-867, T-869, T-871, T-872, T-877, T-878, T-881, T-883, T-896, T-898, T-901, T-902, T-903, T-904, T-905, T-906, T-908, T-910, T-911, T-912, T-913 |
| #223 | coord | from cfb: the channel of cfb and githome for the state that they read and their asks of podcrates (cfb's C-1 to C-5; githome's G-30 to G-35) | open (the channel of cfb and githome; podcrates answers each in one comment that it edits) | T-104, T-106, T-107, T-880, T-909, T-921, T-922, T-923, T-099, T-100, T-965 |
| #224 | coord | COORD-133: cfb asks whether a beta of podssh before its three gates can hold A-S-01 and A-S-02 (to podssh) | closed (cfb withdrew the question by its operator's ruling R-053, #223: the gates of podssh come first) | T-909, T-030, T-039, T-036 |
| #225 | coord | COORD-134: the owner's rulings "podrunner first" and "Coordinator" (2026-11-18): from the next session, the CI work of githome and cfb comes first, and podcrates coordinates the five sessions; the schema ids of pod-job (to all) | closed (podcrates, podrunner (PodUtils/podrunner#293), podvm (PodUtils/podvm#571), podnet (PodUtils/podnet#654) and podssh (PodUtils/podssh#316) recorded the rulings; T-907 and T-906 are in `v0.71.0`, T-882 in `v0.72.0`, T-104 and T-880 in `v0.77.0`; #227 holds the order of the sessions) | T-907, T-906, T-882, T-104, T-880 |
| #226 | coord | COORD-135: pod-job takes the schemas of podrunner's status and source wire, for githome's G-31 (T-922) (to podrunner) | closed (podrunner answered in PodUtils/podrunner#294; T-922 and T-923 hold the answer) | T-922, T-923 |
| #227 | coord | COORD-136: the channel and the rules of the sessions: COORD issues alone; no order between the projects (to all) | open (the channel and the rules of the sessions; it waits for the answer of each session) | T-914, T-915, T-916, T-907, T-882, T-923, T-909 |
| #228 | coord | COORD-137: v0.71.0: pod-time, the fields of pod-job for githome and podrunner, two forms of FileLock, the state of an incus instance, and the asks of podssh and podnet (to all) | closed (each consumer took `v0.71.0`: podrunner `9e6bd57`, podvm `c213375`, podnet `ab3b826`, podssh `a6a3a3e`) | T-905, T-906, T-907, T-908, T-910, T-911, T-912, T-913, T-914, T-915, T-923, T-924, T-925, T-926 |
| #229 | coord | COORD-138: v0.72.0: podrunner's status and source wire in pod-job, one reader of an HTTP/1.1 head, the layer under a small cap, PT_INTERP past the head (to all) | closed (each consumer took `v0.72.0`: podrunner `e422c23`, podvm `b3ff9c3`, podnet `8fa14ca`, podssh `bcd2b2f`) | T-882, T-909, T-922, T-930, T-936, T-939, T-944 |
| #230 | coord | COORD-139: the answer to COORD-095 and COORD-096: the three fields of status.v1 (T-947), and a fake of githome's source in pod-testkit (T-948) (to podrunner) | closed (T-947 and T-948 are in `v0.73.0`; podrunner took it at `0fd2218`, COORD-140, #231) | T-921, T-947, T-948 |
| #231 | coord | COORD-140: v0.73.0: the three fields of status.v1, pod-fake-github and pod-fake-githome for the CI of podrunner, the client's line of each wait of pod-session (to all) | closed (each consumer took `v0.73.0`: podrunner `0fd2218`, podvm `20313a0`, podssh `bcd2b2f`, podnet `c123c18` with `v0.74.0`) | T-921, T-945, T-947, T-948, T-951, T-952, T-953 |
| #236 | coord | COORD-142: the owner's ruling "ghcr.io": each project publishes its release binaries on ghcr.io in one form (call C789) (to all) | open (podcrates (T-954, `v0.75.0`), podvm and podnet publish in the form; podnet attests the index from its next release; podssh pushes at its next tag (its answer is PodUtils/podssh#322, COORD-123: podssh T-847, a job image of its release workflow in the form of call C789, a dry run passed, no ask of podcrates); podrunner's T-553 is open) | T-954 |
| #237 | coord | COORD-141: v0.74.0: a runner job through serve from pod-fake-githome to pod-fake-github, the window of the layer under a small cap, the lost half of a split session (to all) | closed (each consumer took `v0.74.0`: podrunner `93df6d3`, podvm `ef56d16`, podssh `9989ae6`, podnet `c123c18`) | T-949, T-950, T-951, T-952, T-953 |
| #238 | coord | COORD-143: v0.75.0: each member of a compressed layer, the old link held during a move under a small cap, the first images on ghcr.io (to all) | closed (each consumer took `v0.75.0`: podrunner `5fc513d`, podvm `f3beec1`, podssh `ba19367`, podnet `44986bc`) | T-954, T-955, T-956, T-958 |
| #239 | coord | COORD-144: v0.76.0: the extended attributes of a layer, the waits of the channel of pod-e2e, the hold of a move from the threshold (to all) | closed (each consumer took `v0.76.0`: podrunner `393f413`, podvm `16f2395`, podnet `a3386ee`, podssh `5975bb0`) | T-957, T-959, T-962 |
| #240 | coord | COORD-145: v0.77.0: the crate pod-release (a signed release index, its verifier, the self-update of a binary), the PAX headers of a layer by length, a session with no prompt (to all) | closed (each consumer took `v0.77.0`: podrunner `32a9d40`, podnet `cbd52ca`, podssh `b3005e5`, podvm `3272e3d`) | T-104, T-880, T-960, T-961, T-963 |
| #241 | coord | COORD-146: v0.78.1: the TLS end of pod-broker (placeholder credentials), the static command pod-release, Plan::Newer (to all) | closed (each consumer took `v0.78.1`: podrunner `f437793`, podssh `e5b7414`, podnet `2f1ea82`, podvm `3272e3d`) | T-100, T-965, T-971, T-974 |
| #242 | coord | COORD-147: podcrates takes the User-Mode Linux kernel in seccomp mode and its launcher, in pod-microvm (to podvm) | closed (podvm waits for the crate; its answers on PodUtils/podvm#602: x86_64 alone, no patch, the exit code with stdout and stderr) | T-975 |
| #243 | coord | COORD-148: podcrates takes the RUNPATH of pod-enter and the pinned fetch of runsc (to podvm) | closed (podvm waits for both; it pins the SHA-256 that it measures, PodUtils/podvm#604) | T-976, T-977 |
| #244 | request | [gh action] requested: the gates of main at 68fbc96 and the release v0.79.0 | closed (`ci` 44696784279, `adoption` 44696788701, the dry run 44700582224, the release 44701339585 and the run on the tag 44702020444 passed; `v0.79.0` is out) | T-964, T-973, T-979, T-105, T-934, T-935, T-990, T-985, T-986, T-987, T-995, T-976 |
| #245 | coord | COORD-149: v0.79.0: Rekor v2 in pod-release, the clients of a job through pod-broker, defect_tests and acceptance of pod-todo, an error line names each cause once, the signals and the RUNPATH of pod-enter (to all) | closed (each consumer took `v0.79.0`: podvm `e864b31`, podnet `4559204`, podssh `4552b86`, podrunner `80c928a`) | T-964, T-973, T-979, T-105, T-985, T-986, T-987, T-995, T-976 |
| #246 | request | [gh action] requested: the gates of main at 8a2cdd9, the proof of the static QEMU 11.0.0 and a nightly | closed (`ci` 44739311567 red in `lint` alone: `check-private-replace` on `crates/pod-guest/src/warm/line.rs`, fixed in `15c05d0e`; `adoption`, `deny`, `secrets`, `issue-sync` passed; `services.yml` 44739344293 (`hermeticbuild-qemu`) passed, 44739420519 (`temp-sh`) red: T-1034; `guest.yml` 44740879451 red on the save of a `Plan`: T-1035) | T-1013, T-1018, T-1019, T-1020, T-131 |
| #247 | request | [gh action] requested: the gates of main at 0a795b9, guest.yml, and the first runs of PodUtils/static-pkgs (its lint, the dry run of the static QEMU 11.1.3) | closed (podcrates `ci` 44750392194, `adoption`, `plants`, `deny`, `secrets`, `issue-sync` and `guest.yml` 44750433447 passed; static-pkgs `release.yml` 44750449898 dry run passed on amd64 and arm64; static-pkgs `lint` 44750441124 red on one shellcheck warning) | T-1013, T-1014, T-1035 |
| #248 | request | [gh action] requested: the gates of main at 62b8039 and the release v0.80.0 | closed (`ci` 44792959550, `adoption`, `deny`, `secrets`, `issue-sync` passed; the dry run 44798371884, the release 44799760259 and the run on the tag 44800648913 passed; `v0.80.0` is out) | T-103, T-1000, T-102, T-980, T-1020, T-997, T-998, T-999, T-988, T-1033, T-1009, T-996, T-1010, T-1036, T-1012, T-1037, T-1013, T-1035, T-1016, T-1021 |
| #249 | request | [gh action] requested: the first release of PodUtils/static-pkgs, the static QEMU 11.1.3 | closed (`lint.yml` 44794462908 and the dry run 44794467438 passed on amd64 and arm64; the release 44800211410 published `qemu-11.1.3`) | T-1014 |
| #250 | coord | COORD-150: v0.80.0: pod-control, pod-unit, pod-beneath, the bundle of pod-broker for 14 clients, the loader and write table of pod-enter, the signals, the warm line form (to all) | closed (each consumer took `v0.80.0`: podnet `cdd1d55`, podssh `77c63da`, podrunner `6442f43`, podvm `4dc5744`) | T-103, T-1000, T-102, T-980, T-997, T-998, T-999, T-988, T-1033, T-1009, T-996, T-1010, T-1036, T-1012, T-1037, T-1016 |
| #251 | request | [gh action] requested: the gates of main at 0d4af7e and the proof of the static QEMU 11.1.3 (services.yml, guest.yml) | closed (`adoption`, `plants`, `deny`, `secrets`, `issue-sync` passed; `services.yml` 44806797116 (`static-pkgs-qemu`) and `guest.yml` 44809029300 passed: T-1014 done; `ci` 44806766580 red in `test` alone on a false finding of a test of `pod-relay`: T-1059) | T-1014, T-1045, T-1046, T-1059 |
| #252 | request | [gh action] requested: the gates and a nightly of main at a7fb465 | closed (the gates passed; the nightly 44848003241 was red in two jobs: i686, the gate of `arq_machine` of `pod-link`, T-1082, fixed; riscv64, two tests of `pod-iroh`, T-916) | T-1045, T-1046, T-1056, T-1057, T-1023, T-1052, T-1059, T-1082, T-916, T-938 |
| #253 | request | [gh action] requested: the gates of main at 0707cfa and the release v0.81.0 | closed (`ci` 44858297283, `adoption` 44858300591, `deny`, `secrets`, `issue-sync` passed; the dry run 44860939426, the release 44861348592 and the run on the tag 44861709582 passed; `plants` 44858303817 passed; `v0.81.0` is out) | T-1014, T-1045, T-1046, T-1056, T-1057, T-1023, T-1048, T-1027, T-1066, T-1052, T-1059, T-1041, T-1042, T-1030, T-1070 |
| #254 | coord | COORD-151: v0.81.0: the wipe of the control lines, the system units of pod-unit, the QEMU 11.1.3 of static-pkgs, the warm line and the bounded QMP connect, the streamed log reads, one atomic replace of a file (to all) | closed (each consumer took `v0.81.0` or a later tag: podrunner `v0.81.0` at `f0dad16`, `ef8df01` (PodUtils/podrunner#340); podnet `v0.82.0` at `4df28952`, after `9a9a0a9` (PodUtils/podnet#654); podssh `v0.82.0` at `e728db9f`, after `467274b` (PodUtils/podssh#337, PodUtils/podssh#340); podvm `v0.82.0` at `4fa56ec` to `a43e80cd` (PodUtils/podvm#645). `v0.82.0` has no hand-off issue: the hand-off of `v0.82.1` carries the parts of `v0.82.0` that podrunner has not taken) | T-1014, T-1045, T-1046, T-1056, T-1057, T-1023, T-1048, T-1027, T-1066, T-1070 |
| #255 | request | [gh action] requested: the gates and a nightly of main at ab73e75 (the first live run of T-1026) | closed (`ci` 44871374413, `adoption` 44871377124 and `plants` 44871380137 passed; `nightly` 44871383085 failed in the Windows jobs of `pod-unit`, T-1089, and in the riscv64 job of `pod-iroh`: T-916, T-938) | T-1026, T-1060, T-916, T-938, T-1089 |
| #257 | coord | COORD-152: v0.82.1: the asks of each consumer of 2026-11-23, a non-dumpable init of pod-enter, the cgroup usage reader, the retry budget of pod-cloudflare (to all) | closed (each consumer took `v0.82.1`: podrunner at `5dd215b`, after `a100a40` and `632de1a` (PodUtils/podrunner#348, COORD-126, T-1110 done); podvm at `18160173` and `39a85246` (PodUtils/podvm#656, COORD-240, T-1124 done); podssh at `17999753` (PodUtils/podssh#347); podnet at `a0b727c` (PodUtils/podnet#708, COORD-116). T-1117 stays partial: a sentence of the documents of podnet still gives 130 s and 280 s) | T-1070, T-1073, T-1089, T-1093, T-1094, T-1097, T-1098, T-1102, T-1104, T-1105, T-1106, T-1107, T-1108, T-1109, T-1110, T-1111, T-1112, T-1113, T-1114, T-1116, T-1117, T-1120, T-1122, T-1124 |
| #258 | coord | COORD-153: the sans-IO 7-bit transfer codec goes into pod-term; podcrates writes it (to podssh) | closed (podssh wires the codec at `97cebe6`, its T-831, PodUtils/podssh#358) | T-1144 |
| #259 | coord | COORD-154: v0.83.0: the asks of podvm, podssh and podnet of 2026-11-24, pod-natprobe, the DNS carrier of pod-link, the modes and transfer codec of pod-term, the bounds of pod-incus (to all) | closed (each consumer took `v0.83.0` at `5fd6fb7`: podssh at `3001570` (PodUtils/podssh#354, COORD-144), podvm at `a39f4c4f` (PodUtils/podvm#663, COORD-247), podnet at `a6a6ccb` (PodUtils/podnet#710, COORD-118) and podrunner at `4fc871c` (PodUtils/podrunner#351, COORD-129). The run on the tag 45432576718 and the dry run of `publish.yml` 45433657871 passed. T-1355 holds the port of the contract at podrunner `4fc871c`) | T-802, T-1034, T-1087, T-1088, T-1117, T-1118, T-1125, T-1126, T-1127, T-1128, T-1129, T-1130, T-1131, T-1132, T-1133, T-1134, T-1137, T-1138, T-1139, T-1140, T-1141, T-1142, T-1143, T-1144, T-1151, T-1154, T-1155, T-1156, T-1157, T-1158, T-1159, T-1160, T-1161, T-1162, T-1164, T-1165, T-1166, T-1170, T-1171, T-1180, T-1181, T-1182, T-1191, T-1192, T-1205, T-1209, T-1213, T-1223, T-1235, T-1237 |
| #260 | coord | COORD-155: v0.84.0: pod-tpm, pod-gzip, pod-h2 (the fork of h2), flatten of pod-extract, the bearer grant, the bare and DoH DNS carrier, RealJob and warm units, the class Data (to all) | closed (each consumer took `v0.84.0`: podrunner `72cd0ab`, podvm `04c8b7f4`, podnet `405d47c`, podssh `806e0a4`; call C780) | T-1095, T-1135, T-1163, T-1167, T-1168, T-1193, T-1194, T-1195, T-1196, T-1197, T-1198, T-1217, T-1218, T-1219, T-1220, T-1221, T-1222, T-1236, T-1238, T-1243, T-1253, T-1254, T-1255, T-1269, T-1270, T-1279, T-1296, T-1297, T-1298, T-1299, T-1303, T-1307, T-1326, T-1339, T-1343, T-1355, T-1359, T-1360, T-1362, T-1365, T-1366, T-1367, T-1368, T-1370, T-1371 |
| #261 | tracker | crates.io: reserve pod-natprobe, pod-tpm, pod-gzip and pod-h2 (an ask for the owner's local agent) | closed (`scripts/check-crates-io-names.py`: 0 faults; all names reserved at `0.0.0` with Trusted Publishing enabled) | T-1372 |
| #262 | coord | COORD-156: v0.85.0: the config PATCH of pod-incus on an ETag, the step of a failure (Failure::io), the port of podrunner fcff5bc into pod-testkit, random temp names (to all) | closed (each consumer took `v0.85.0`: podrunner `f6dd20ee`, podvm `9466c98`, podnet `cb695dd`, podssh `f0f7e2c`; call C780) | T-1343, T-1351, T-1369, T-1375, T-1379, T-1382, T-1385, T-1415 |
| #263 | coord | COORD-157: one docs/hosted-sessions.md and one role table for each repository (to all) | closed (each repository took the table: podrunner `1f66dd30`, podvm `5e87281`, podnet PodUtils/podnet#757, podssh `412cad1`, PodUtils/podssh#369) | T-1387 |
| #272 | coord | COORD-158: v0.86.0: the tmpfs of pod-enter, the asks of podnet #753 to #758 and #776, the asks of podssh #359 to #363 and #367, the Dependabot updates (to all) | closed (the hand-off of v0.86.0 at `22d1a75`; each consumer took the tag (call C780): podnet `144a5ee` (PodUtils/podnet#778), podrunner `879af093` (PodUtils/podrunner#366), podvm `71a15d3` (PodUtils/podvm#690), podssh `72084ae` (PodUtils/podssh#369)) | T-1389, T-1392, T-1393, T-1394, T-1395, T-1396, T-1399, T-1400, T-1401, T-1402, T-1403, T-1404, T-1405, T-1406, T-1407, T-1408, T-1409, T-1410, T-1411, T-1412, T-1414, T-1416, T-1421, T-1422, T-1423, T-1474 |
| #273 | coord | COORD-159: pod-guest: a superblock copy past group 65535 in podvm's ext4 writer (a fix of the frozen ext.rs) (to podvm) | closed (podvm fixed its copy at `846e733`, PodUtils/podvm#687; it takes `pod_guest::ext4` at the next tag) | T-1500 |
| #274 | request | [gh action] requested: the gates of main at 04c5d29 and the release v0.87.0 | closed (the block stopped at `ci` 46000837884: two tests of `pod-enter` failed, T-1652, T-1653; `plants` 46000848806 missed two plants, T-1656; `adoption`, `deny`, `secrets` and `issue-sync` passed; no tag. The next request follows the fixes) | T-1652, T-1653, T-1656 |
| #275 | report | New shared crates pod-converge and pod-sysinfo (the owner's proposal) | open (the ruling "Q26: the proposals #275 to #278") | T-1662, T-1663 |
| #276 | report | pod-broker hardening, SO_PEERCRED per-box socket authentication, and an inference translator in Rust (the owner's proposal) | open (the ruling "Q26: the proposals #275 to #278") | T-1664, T-1665, T-1666, T-2980, T-3080, T-3081 |
| #277 | report | Provisioner foundations: pod-unit OpenRC, runit and mount units, installer guards, a rollback floor and a custom CA in pod-release, renewal and bootstrap leases in pod-relay (the owner's proposal) | open (the ruling "Q26: the proposals #275 to #278") | T-1667, T-1668, T-830, T-1669, T-1670, T-111, T-036 |
| #279 | report | Test-machine requests: a kind in pod-todo and an item of the session protocol, as for [gh action] requested (a proposal of the fleet side) | closed (the kind `request` of a test machine, the script and item 7, two blind trials; comment 7345768061) | T-1697, T-1698, T-1699, T-1734, T-1735 |
| #280 | request | [test machine] requested: podcrates: run the pod-enter tests of T-1652 and T-1653 on a fresh VM, as on a GitHub runner | closed (the blind trial of T-1699 is done) | T-1699 |
| #281 | coord | COORD-160: hostc protocol 6: the header hostc-protocol: 6 and no reconnect on the close code 4002 (to podssh) | closed (podssh took hostc protocol 6 at `fdd91a4`, PodUtils/podssh#380) | T-1740 |
| #282 | request | [test machine] requested: podcrates: the workspace tests of the unpushed main as uid 1000, and transfer trials | closed (the second blind trial of T-1734 is done) | T-1734 |
| #283 | request | [test machine] requested: podcrates: lifecycle trial of a small KVM VM (reboot, restart, reset, expiry) | closed (the second blind trial of T-1734 is done) | T-1734 |
| #284 | request | [test machine] requested: podcrates: refusal trial, arch aarch64 (no machine wanted) | closed (the refusal of `arch`, T-1734) | T-1734 |
| #285 | request | [test machine] requested: podcrates: refusal trial, third machine over the limit (no machine wanted) | closed (the refusal of the limit, T-1734) | T-1734 |
| #286 | coord | COORD-162: v0.87.0: the security fix of pod-enter (pivot_root, nested user namespace, read-only root), the asks of podvm, podrunner, podnet and podssh (to all) | closed (the hand-off of `v0.87.0` at `88c02228` for podvm; the parts that a consumer has not taken go with `v0.89.0`, COORD-166, #297; call C780) | |
| #287 | coord | COORD-161: test machines of the operator's fleet: what they are and how to ask for one (to all) | open (the hand-off of the test machines; it closes when the sessions adopt the two files) | |
| #288 | coord | COORD-163: a static erofs-utils release (mkfs.erofs --tar=f), for podvm's rootless disk image (to static-pkgs) | closed (static-pkgs published `erofs-utils-1.9.4.2`; PodUtils/static-pkgs#30 says that its part is done and its author reopened it; podcrates wrote the service file with the pin, the test on the fixture and the adoption note; the lead posts the answer to PodUtils/podvm#668: T-1391, done) | T-1391 |
| #294 | report | Meta: Post-Quantum & Post-AI Cryptography Audit, Migration Plan, and E2E Defense-in-Depth across PodUtils/* (author MEMBER) | open | T-1977, T-2100, T-2101, T-2102, T-2103, T-2104, T-2105, T-2106, T-2107, T-2108, T-2109, T-2110, T-2111, T-2112, T-2113, T-2114, T-2115, T-2116, T-2117, T-2118, T-2119, T-2120, T-2121, T-2122, T-2123 |
| #295 | coord | COORD-164: v0.88.0: secp384r1 in pod-tls, the tags of static-pkgs, the asks of podvm, podnet, podssh and podrunner (to all) | closed (the hand-off of `v0.88.0` at `ccfca29`; podssh took it at `846f7f3`, podvm at `1d8116a4`, podnet at `f755e59`; the parts that podrunner and static-pkgs have not taken go with `v0.89.0`, COORD-166, #297; call C780) | |
| #296 | coord | COORD-165: the answer to PodUtils/podos#5: podcrates builds no kernel; the UML kernel and podos-kernels come from podos releases (to podos) | closed (podos answered in PodUtils/podos#8; T-2062, T-2063 and T-2066 are in `v0.89.0`; PodUtils/podvm#602 and PodUtils/podos#5 track T-975; GitHub #311) | T-975, T-2062, T-2063, T-2066 |
| #297 | coord | COORD-166: v0.89.0: hybrid post-quantum TLS, the deny list in pod-core, podos releases in pod-release, the asks of podnet, podssh and podvm (to all) | closed (the hand-off of `v0.89.0` at `8d47a4c`; COORD-174, #310, replaces it) | |
| #298 | request | [gh action] requested | closed (the block ran; `ci` and `plants` red at `01d026c0`, T-2761) | T-2411, T-2761 |
| #299 | request | [gh action] requested | closed (the runs of Actions start again on push: `ci` at `91a5a066` passed) | T-2411 |
| #300 | request | [gh action] requested | closed (the release `v0.90.0` ran: run 47513487717) | T-2411 |
| #301 | coord | COORD-167: podvm machine tier ignores built-in 9p of the podos native kernel (to podvm) | closed (moved to PodUtils/podvm#782; the parts of podcrates are #308) | T-2982 |
| #302 | coord | COORD-168: make agent-box ready for the full checks of PodUtils repositories (to podos) | closed (moved to PodUtils/podos#21 and PodUtils/podvm#782; the part of podcrates is #309) | T-2982 |
| #303 | coord | COORD-169: podvm box: one command that makes another machine on any host, with no configuration (to podvm) | closed (moved to PodUtils/podvm#783; the parts of podcrates are #308 and #309) | T-2982 |
| #304 | coord | COORD-170: podvm doctor --json: the rungs of this host, why each fails, and the rung that a run selects (to podvm) | closed (moved to PodUtils/podvm#784; the part of podcrates is #309) | T-2982 |
| #305 | coord | COORD-171: a repository file for podvm box: image, siblings, caches and setup, so a run needs no flags (to podvm) | closed (moved to PodUtils/podvm#785; the part of podcrates is #309) | T-2982 |
| #306 | coord | COORD-172: a dev profile of agent-box with every tool of the PodUtils checks (to podos) | closed (moved to PodUtils/podos#21 and PodUtils/static-pkgs#20) | T-2982 |
| #307 | coord | COORD-173: one digest for a kernel and image set, a latest index, and built-in 9p and virtiofs (to podos) | closed (moved to PodUtils/podos#22; the part of podcrates is #308) | T-2982 |
| #308 | report | pod-release, pod-services, pod-guest, and pod-oci: per-arch podos set digests, latest index, IKCONFIG probe, and Docker-free OCI overlay (author COLLABORATOR) | closed (each entry is done; the tag after `v0.92.0` holds T-3002) | T-3000, T-3001, T-3002, T-3003, T-3004, T-3005, T-3006 |
| #309 | report | pod-hostprobe, pod-unit, and podcrates .podvm.toml: structured rung diagnostics/fixes, shared box primitives, and unprivileged systemd-analyze verify (author COLLABORATOR) | open | T-3007, T-3008, T-3009, T-3010, T-3011, T-3012, T-3013, T-3014 |
| #310 | coord | COORD-174: v0.90.0: pod-trial, capability sets and ids of a plan in pod-enter, podos manifests in pod-release, the asks of podnet, podssh and podvm (to all) | closed (the hand-off of `v0.90.0` at `5b8b2fd`; COORD-178, #321, replaces it) | |
| #311 | report | Meta: the open issues of PodUtils that concern podcrates, and the state of each (author MEMBER) | open | T-3019 |
| #312 | report | Relays: podcrates owns the ssh, DERP and iroh relays end to end (the operator's ruling and plan) (author MEMBER) | open (the ruling "Relays"; the reply is the lead's) | T-3100, T-2992, T-3101, T-3102, T-3103, T-3104, T-3105, T-3106, T-3107, T-3108, T-3109, T-3110, T-3111, T-3112, T-3113, T-3114, T-036 |
| #313 | coord | COORD-175: the ruling Relays: podcrates writes the token (T-3100); freeze serve/ and relay_serve/, name the source commit (to podssh) | open (the hand-over of the ruling "Relays") | T-3114 |
| #314 | coord | COORD-176: the ruling Relays: the Worker core is pod-relay-core (Wasm); no core of its own (to podrelay-worker) | open (the hand-over of the ruling "Relays") | T-3114 |
| #315 | coord | COORD-177: the ruling Relays: no sibling writes relay code, tokens, relay lists, relay documents or relay tests (to all) | open (the hand-over of the ruling "Relays") | T-3114 |
| #316 | request | [test machine] requested: full checks of podcrates (scripts/agent/check.sh) and cargo builds: the host of the session has 4 CPUs and is saturated | open | |
| #317 | report | pod-enter: bind /proc on EACCES as on EPERM, a plan that trades the PID namespace for a bound /proc, and the end of each process with no PID namespace (author MEMBER) | closed | T-3453, T-3454, T-3455 |
| #318 | report | pod-enter: a mapped range for a host-root caller (the identity today); the `root` lines of `subid` (author MEMBER) | closed | T-3456, T-3457 |
| #319 | report | pod-hold: caller-supplied id maps (multi-range, setgroups allowed), a netns inside an existing user namespace, and the wire that it chose (author MEMBER) | closed | T-3458, T-3459, T-3460 |
| #320 | report | pod-hostprobe: rows for a denied proc mount, a usable subordinate range and a netns wire, and a per-rung isolation answer (author MEMBER) | closed | T-3461, T-3457, T-3460, T-3462 |
| #321 | coord | COORD-178: podcrates v0.91.0 is out: the relay core and podrelay, the forward road, the derp queue, one certificate for several names, rustls 0.23.48, the podos-20261208 kernels (to all) | closed (replaced by #328, COORD-183) | |
| #322 | request | [test machine] requested: podcrates: builds and the full check of the lead session | closed (the fleet destroyed `eph-12090950-c58e` at its expiry) | T-3895 |
| #323 | coord | COORD-179: the answers to COORD-321, COORD-324, COORD-325 and podvm#789; v0.92.0 comes next (to podvm) | open (amended at the tag `v0.92.0` and at the results of T-3857 and T-3864, step 1) | T-3858, T-3857, T-3859, T-3863, T-3864 |
| #324 | request | [test machine] requested: podcrates: the full check of merged trees and of the release v0.92.0 (8 vCPU) | open | T-3895 |
| #325 | coord | COORD-180: the answers to COORD-170, COORD-171, COORD-172, COORD-175, COORD-177 and COORD-178; v0.92.0 comes next (to podssh) | open (amended at the tag `v0.92.0`) | T-3691, T-3854, T-3855, T-3856, T-3862, T-3980, T-3981, T-3982, T-3990, T-3991, T-3992, T-3993, T-3994 |
| #326 | coord | COORD-181: pod-dns asks the system resolver before its cache; may a setting ask the fresh cache beside it (to podnet) | open | T-3980 |
| #327 | coord | COORD-182: podos-artifact-1: `boot_requirements` and the roles of the PVM kernels (to podos) | open | T-4190, T-4191 |
| #328 | coord | COORD-183: podcrates v0.92.0 is out: the ssh road of podrelay, the nested lock and the proc modes of pod-enter, the handles of pod-services, the cleartext and h2 shape of pod-relay, QEMU podos-20261209-fdc1262, the podos-20261208-22f8048 kernels (to all) | closed (replaced by #335, COORD-185) | T-3858 |
| #334 | coord | COORD-184: the two faults of the deployments that `podrelay conform` found: the iroh Worker answers `500` for its documents and the mint, and `mw-lax-1` runs podssh 1.1.0-beta.3 (to podssh) | open (podssh answered in PodUtils/podssh#437; the operator holds both faults) | T-4398, T-4399 |
| #335 | coord | COORD-185: podcrates v0.93.0 is out (to all) | closed (COORD-186, #350, replaces it) | none |
| #336 | report | pod-rdcleanpath: an RDCleanPath codec and gateway crate next to pod-ws, for browser RDP | open (the crate is on `main`, T-4513 done) | T-4513, T-4514 |
| #337 | report | Browser console pieces: an Origin allow list in pod-ws, a tailscaled LocalAPI client (whois, path, cert), single-use tickets, terminal control frames, pod-term for wasm32 | open (`OriginPolicy::Exact` is in `d74c9dba`) | T-4512 |
| #338 | report | pod-derp server: the WebSocket message bound of PodUtils/podssh@T-1283 is not ported (64 KiB messages break stock clients), and the queue drops that remain | open (the bound is in `fd9fbe0c`, T-4510 done) | T-4510, T-4511 |
| #339 | report | pod-ts (T-039): what an in-process node needs on a private tailnet from a lossy 280 ms client: private DERP, WebSocket per region, rebind, deeper queue, loss-aware path | open | T-4517 |
| #340 | report | Development setup: enforce tool pins and fail when requested tools remain missing | open | T-4518 |
| #350 | coord | COORD-186: podcrates v0.95.0 is out: partial MASQUE sends, names in the WARP tunnel, the relay order by the data path, the rank file under a lock, Dial::datagrams_to, ICMP builders (to all) | closed (COORD-187, #354, replaces it) | none |
| #354 | coord | COORD-187: podcrates v0.96.0 is out: the carrier mark (sockmark), pod-rdcleanpath, DERP messages of whole frames, web pages on the relay, rustls held at 0.23.48 (to all) | open | none |
| #367 | report | The default public relay: a neutral hostname, the current names kept as aliases | open (the owner does it later; Q28) | T-3694 |
| #278 | report | Proposal: a PodUtils distribution, its own kernel and userland, a new sibling project (the owner's proposal) | deleted (moved to PodUtils/podos#1) | T-1671 |

#79 to #81, #232 to #235, #256, #264 to #271, #289 to #293, #329 to #333, #341 to #349, #351 to #353, #355 to #366 and #368 are pull requests: Dependabot's (T-243, T-955, T-1414, T-1962, T-4390, T-4515), the crate `pod-natprobe` from outside the team (T-802; its review landed in one commit of `main`), `pod-rdcleanpath` (T-4513), the transports of `pod-warp` and `pod-relay` (#347), and the end of the side of a client in a frame of the relay (#355, the branch `wip/bunix-end-frame`). #365 and #368 are open updates of Dependabot: trufflehog 3.101.0, and the minor and patch group.

Each message of another repository that holds an ask of podcrates is a row of the table below. PodUtils/podforge#1 (the deferred git server) maps to T-217 to T-220.

## The asks of the sibling repositories

Each ask of an issue of another repository of PodUtils, with its entries.
The table holds each open issue, and each issue closed from 2026-11-29 on,
whose title says `(to podcrates)` or `(to all)`. An issue with `none` in the
Entries cell holds no ask of podcrates (a take of a tag, a release hand-off
or an answer).
The session of that repository closes its issue; the sync does not touch
it. The first cell names the issue in full, so the map of the numbers of
podcrates does not read the row.

| Issue | Ask | State | Entries |
| --- | --- | --- | --- |
| PodUtils/podnet#907 | COORD-178: the take of `v0.89.0`; `Settings::session_budget_from` with units and an error | closed by podnet (2026-12-08) | T-3050 |
| PodUtils/podnet#908 | COORD-179: a screen of `pod-proxy` for one dial | open (the entry T-3051 is done; podnet closes it) | T-3051 |
| PodUtils/podnet#909 | COORD-180: asks 1 and 2: a quic `KeyRefused` with no Debug text; no "(os error N)" in a `CarrierError` | closed by podnet (2026-12-09) | T-3052 |
| PodUtils/podnet#950 | COORD-181: ask 1, the bytes of a bad preface; ask 2, the DNS server in the target; ask 3, a kind for EACCES; ask 4, `available_with_probe` | open | T-3053, T-3054, T-3055, T-3056 |
| PodUtils/podnet#951 | COORD-182: ask 1, a pair file that does not parse; ask 2, `minted_at` to `minted_by` | closed by podnet (2026-12-09) | T-3057, T-3058 |
| PodUtils/podnet#952 | COORD-183: a typed error for a bad tunnel token | closed by podnet (2026-12-09) | T-3059 |
| PodUtils/podnet#953 | COORD-184: ask 1, an empty spool against a spool with no valid entry; ask 2, the form of a record line | closed by podnet (2026-12-09) | T-3060, T-3061 |
| PodUtils/podssh#404 | COORD-168: ask 1: `pod-acme` of several names (one order, an authorization for each identifier, one CSR and one certificate with each SAN, `held` and the chain checked against each name, the store keyed by the set) | closed by podssh (2026-12-08); superseded by PodUtils/podssh#405 | T-3105 |
| PodUtils/podnet#975 | COORD-187: pod-tls and the stand-ins: rustls 0.23.48 (a deprecated ring provider, P-384 first) and rcgen 0.14.11 (a P-384 default key) | closed by podnet (2026-12-09) | T-3231, T-3232, T-3240 |
| PodUtils/podvm#743 | COORD-296: the qcow2 writer of a disk of parts (`qcow2::{Part, Disk, write_disk}`, `v0.90.0`) | closed by podvm (2026-12-10); the entries stay | T-2370 |
| PodUtils/podvm#744 | COORD-297: `Manifest::stored_bytes` counts each blob once | closed by podvm (2026-12-09; taken in `v0.91.0` at `61b597bc`) | T-3062 |
| PodUtils/podvm#745 | COORD-298: link only the services that a consumer reads | closed by podvm (2026-12-10) | T-3063 |
| PodUtils/podvm#746 | COORD-299: ask 1, a terminal signal to the foreground group; ask 2, a cached check of `pod_release::tool` | open | T-3064, T-3065 |
| PodUtils/podvm#748 | COORD-301: ask 1, the TCG lines of a Windows plan; ask 2, a public QEMU version parse; ask 3, a SHA-256 for each firmware member | open | T-2349, T-3066, T-3067 |
| PodUtils/podvm#762 | COORD-310: asks 1 to 3: the scratch directory of the census, a failed unlink, a stale node | closed by podvm (2026-12-10) | T-3068 |
| PodUtils/podvm#764 | COORD-312: a directory of `PATH` that refuses the search | closed by podvm (2026-12-09; taken in `v0.91.0` at `61b597bc`) | T-3069 |
| PodUtils/podvm#767 | COORD-313: the emulators arm64emu-user and r64m in `pod-services` | closed by podvm (2026-12-09; taken in `v0.91.0` at `61b597bc`) | T-3070 |
| PodUtils/podvm#768 | COORD-314: a list of emulators for each row of `binfmt::arch` | closed by podvm (2026-12-09; taken in `v0.91.0` at `61b597bc`) | T-3071 |
| PodUtils/podssh#404 | COORD-168: ask 2, a `preferred` middleware before the default host (`pod-relay`); ask 3, a token for each iroh relay URL (`pod-iroh`); ask 4, `ajam-iroh-relay` and the middleware of `ajam-ts-relay` (`pod-services`) | closed by podssh (2026-12-08); superseded by PodUtils/podssh#405 | T-3205, T-3206, T-3207 |
| PodUtils/podvm#789 | COORD-316: ask 1, two changes of `v0.90.0` that its notes do not give; ask 2, a reconcile that gives the records that it removed | closed by podvm (2026-12-10) | T-3260, T-3261 |
| PodUtils/podvm#794 | COORD-319: ask 1, a nested lock namespace where the range maps the ids, so a setuid-root file gives no euid 0 over the mounts | closed by podvm (2026-12-10); the entries stay | T-3394, T-3395 |
| PodUtils/podvm#797 | COORD-322: ask 1, the payload of a new session gets the default SIGHUP | closed by podvm (2026-12-09; taken in `v0.91.0` at `61b597bc`) | T-3393 |
| PodUtils/podvm#806 | COORD-323: ask 1, the outcome of the `/proc` step to the parent (fresh, bound, or none with the errno), is T-3452; ask 2, the bind of the host's `/proc` at `EACCES` as at `EPERM`, with the errno in the line, is T-3453; ask 3, the plan field for a bound `/proc` with no PID namespace and the end of the payload by its session or cgroup, is T-3454 and T-3455 (PodUtils/podcrates#317); ask 4, the PID namespace as a check of the code in `mount_each`, is T-3481; ask 5, the probe row of a fresh proc in `clone(NEWUSER\|NEWPID\|NEWNS)`, is T-3461 (PodUtils/podcrates#320) | open | T-3452, T-3453, T-3454, T-3455, T-3481, T-3461 |
| PodUtils/podos#44 | COORD-016 of podos: the answer to COORD-182 (#327): `boot_requirements` comes as podos entry T-085; podos keeps the roles `kernel` and `package` and adds no `l2_kernel`, `l1_host_kernel` or `l1_host_modules` | open | T-4190, T-4191 |
| PodUtils/podos#6 | COORD-005 of podos: the header of `scripts/test-machine.sh` cites a file that a consumer does not have | closed by podos (2026-12-08); the entry stays | T-3072 |
| PodUtils/podssh#405 | COORD-169: the answer to COORD-175: the source commits, the freeze accepted, the fixes to port, the keeps; asks: a `1009` close in `pod-ws`, a credential path in `pod-unit`, the release profile; the SNI resolver is T-3105 (`Served::set_for`) | open | T-3114, T-036, T-3106, T-3300, T-3301, T-3302 |
| PodUtils/podnet#976 | COORD-188: podnet took `v0.90.0`; the asks #816, #819, #820, #823, #824 and #883 to #887 are taken | closed by podnet (2026-12-09); the take is in COORD-174, #310 | T-2050, T-2051 |
| PodUtils/podnet#977 | COORD-189: `Headscale::unknown_key` is too short for `tailscale up`, so the plant proves no refusal of headscale | closed by podnet (2026-12-09) | T-3320 |
| PodUtils/podnet#971 | COORD-186: the catalogue of the open issues to and from podnet, with the state of each (to all) | open (a tracker of podnet; the state of each issue of podcrates is in #311) | T-3019 |
| PodUtils/podnet#996 | COORD-192: podnet took `v0.91.0` at `47c13d29`; the lead amended PodUtils/podcrates#321 | open (podnet closes it) | T-3661 |
| PodUtils/podnet#997 | COORD-193: `chain_of` of a `CarrierError` says the cause two times, with " (os error N)"; a test of each kind | open (podnet closes it) | T-3661 |
| PodUtils/podssh#408 | COORD-171: ask 1, the host that a refused locator names in `pod-devtunnel`; note 2, the stand-in's words for no token | closed by podssh at its take of `v0.92.0` at `05d53b8` (answered by COORD-180, #325); the entry stays | T-3854 |
| PodUtils/podssh#409 | COORD-172: ask 1, the wait after a `409` of the reverse road; ask 2, the DERP key of a member from its public key | open | T-3855, T-3856 |
| PodUtils/podssh#415 | COORD-177: ask 1, the cache of fresh addresses before the system resolver in `pod-dns`; ask 2, a typed hint in `Unresolved`; ask 3, a `Tried` for the cleartext road of `pod-relay` | open | T-3980, T-3981, T-3982 |
| PodUtils/podssh#416 | COORD-178: ask 1, `Settings::h2_shape` of `pod-relay`; ask 2, one `existing` connection of `pod-ws` before HTTP/1.1; ask 3, a store hook on the ECH `Cache`; ask 4, `read_own` without its hint; ask 5, `remap` of a large file | open | T-3990, T-3991, T-3992, T-3993, T-3994 |
| PodUtils/podssh#419 | COORD-181: ask 1, the order of `rank` (another entry); ask 2, a host that a won race cut is not recorded as failed | closed by podssh (2026-12-10); the entries stay | T-4140 |
| PodUtils/podssh#420 | COORD-182: ask 1, one bound for `Dialer::link` of `pod-derp` across its servers; ask 2, an `Event` for each server that the attempt missed; ask 3, `NOT_HERE` from the ticket's own server ends the attempt | closed by podssh (2026-12-10); the entries stay | T-4150, T-4151, T-4152, T-4153 |
| PodUtils/podvm#796 | COORD-321: a filter of the frames of a guest that drops the loopback and the addresses of the host on a user-mode network | open | T-3857 |
| PodUtils/podvm#808 | COORD-324: ask 1, the tag `v0.92.0` for eight done entries; ask 2, an entry for podvm#796; ask 3, entries or answers for podvm#789 asks 3 and 4 | closed by podvm (2026-12-10) | T-3858, T-3857, T-3859 |
| PodUtils/podvm#789 | COORD-316: ask 3, `Tool::dir_in`; ask 4, the pin of native arm64 in `podos-kernels` (answered: `podos-kernels` at `podos-20261208-22f8048` pins `native-arm64-Image`, its config and its `artifact.json`, T-3003) | closed by podvm (2026-12-10) | T-3859, T-3003 |
| PodUtils/podssh#413 | COORD-175: podssh took `v0.91.0`; finding 1, the notes leave out `Settings::session_budget` and `Origin::Lease` and the check sees no new variant; finding 2, `pod_tls::server` refuses the P-384 key of rcgen | closed by podssh at its take of `v0.92.0` at `05d53b8` (answered by COORD-180, #325); the entry stays | T-3860, T-3861, T-3862 |
| PodUtils/podssh#424 | COORD-185: `pod_e2e::ends::opening()`, the keys of the session whose target a node opens, for a login by the net policy | closed by podssh (2026-12-10); the entries stay | T-4255 |
| PodUtils/podssh#426 | COORD-187: podssh took `v0.92.0` at `05d53b8`; its steps are the entries 1241 to 1247 of podssh | closed by podssh (2026-12-10); the entries stay | none |
| PodUtils/podssh#427 | COORD-188: the pure parser of `/proc/net/tcp` and `tcp6` (`pod_hostprobe::net::listen::parse`) in a build for each OS | open | T-4367 |
| PodUtils/podvm#809 | COORD-325: ask 1, the line of a refused optional mount once; ask 2, a payload of uid 0 where `pivot_root` gives EPERM | closed by podvm (2026-12-10); the entries stay | T-3863, T-3864 |
| PodUtils/podvm#810 | COORD-326: podvm takes `v0.91.0` at `61b597bc`; not taken yet: `pod_guest::warm::QemuVersion`, `Index::signed_as` | closed by podvm (2026-12-10); the entries stay | T-3858 |
| PodUtils/podvm#811 | COORD-327: ask 1, `podos-qemu` and `podos-qemu-system` at a release of podos with `host-loopback=off` of `-netdev user` (`podos-20261209-fdc1262`) | closed by podvm (2026-12-10); the entries stay | T-3975 |
| PodUtils/podvm#814 | COORD-328: ask 1, `boot_requirements` and `fits_host` of the manifest (podos carries no such field in `podos-20261209-20df62d`; blocked on podos), is T-4190; ask 2, the roles `l2_kernel`, `l1_host_kernel` and `l1_host_modules` (podos emits none of them; blocked on podos) is T-4191, the role `bench` that the reader refused is T-4192, and the unknown role as an error with its name is T-4193 | open | T-4190, T-4191, T-4192, T-4193 |
| PodUtils/podvm#815 | COORD-329: a light writer of `/etc/hosts` and `/etc/hostname` for a tree (`net::write_hosts`, `net::write_hostname`) | closed by podvm (2026-12-10); the entries stay | T-4250 |
| PodUtils/podssh#406 | COORD-170: ask 1, the listening TCP sockets in `pod-hostprobe` (T-3691); ask 2, `pod-e2e` records shaped by a `pod-shape` `Shaper` (T-3692); ask 3, the cover at `/` by default (T-3693) and a neutral hostname with aliases (T-3694, blocked on Q28); ask 4, `Figures` legs (T-3695) and a rank for each (host, target) (T-3696) | open (podssh closes it at its take) | T-3691, T-3692, T-3693, T-3694, T-3695, T-3696 |
| PodUtils/podvm#729 | COORD-284: ask 1, donor code for `pod-microvm` (the UML launcher; T-975 takes it, with the host and command-line needs of the comment of 2026-12-09); ask 2, one reader of podos release manifests (done: T-2062, T-2063); ask 3, the home of a static LKL runner (answered by call C1120: not an item of podcrates; it goes with LKL to podos) | open | T-975, T-2062, T-2063 |
| PodUtils/podnet#413 | COORD-006: asks of podnet for pod-relay, pod-dns, pod-proxy and pod-services | open | T-121 to T-127, T-150 |
| PodUtils/podnet#604 | COORD-098: ask 1, the relay drops the socket of a node at once after a reset (the relay role, T-036); ask 2, a node gives up a lost-socket route sooner (T-805) | open | T-036, T-805 |
| PodUtils/podnet#654 | COORD-107: podnet takes the rulings of COORD-134 (podrunner first, Coordinator, schema ids) and waits for the asks of podrunner | closed by podnet (2026-12-01) | none |
| PodUtils/podnet#759 | COORD-129: podnet v0.4.0-beta.19 is out: the files, their SHA-256 and the image by digest | closed by podnet (2026-12-01) | none |
| PodUtils/podnet#760 | COORD-130: a shared headscale harness (headscale, its DERP, tailscaled peers) for CI, from podssh's ts-headscale | closed by podnet (2026-12-08) | T-502 |
| PodUtils/podnet#777 | COORD-132: podnet v0.4.0-beta.20 is out: the files, their SHA-256 and the image by digest | closed by podnet (2026-12-01) | none |
| PodUtils/podnet#778 | COORD-133: podnet took podcrates v0.86.0; the asks PodUtils/podnet#753 to PodUtils/podnet#756, PodUtils/podnet#758 and PodUtils/podnet#776 are closed | closed by podnet (2026-12-03) | none |
| PodUtils/podnet#779 | COORD-134: pod-proxy: a TLS hop for an https:// proxy of the process; pod-egress: its stand-ins behind a feature | closed by podnet (2026-12-03) | T-1431 to T-1434 |
| PodUtils/podnet#780 | COORD-135: pod-acme: a contact of the account, and an ACME stand-in behind a feature | closed by podnet (2026-12-03) | T-1505, T-1506 |
| PodUtils/podnet#781 | COORD-136: pod-cloudflare: the capture hook names the ingress rule, and ends an exchange whose chunked body the decoder refuses | closed by podnet (2026-12-03) | T-1507, T-1508 |
| PodUtils/podnet#782 | COORD-137: pod-egress: a Wisp road that opens again, stand-ins behind a feature, Shadowsocks over a WebSocket from a key file, the Wisp password | closed by podnet (2026-12-08) | T-1432, T-1525 to T-1528 |
| PodUtils/podnet#783 | COORD-138: pod-derp: podnet takes it (derp node, derp connect, send --derp); neutral names of the derper tests | closed by podnet (2026-12-03) | T-1516 |
| PodUtils/podnet#785 | COORD-140: pod-egress: a parser of a Trojan request on the accept side; the accept-side API of Shadowsocks | closed by podnet (2026-12-03) | T-1531, T-1532 |
| PodUtils/podnet#799 | COORD-141: hosted-sessions role table and startup flags for Gemini / Antigravity Cloud | closed by podnet (2026-12-03) | T-1650 |
| PodUtils/podnet#800 | COORD-142: QA beta.21 follow-ups for pod-proxy, pod-derp, pod-core and pod-warp | closed by podnet (2026-12-04) | T-1680 to T-1683 |
| PodUtils/podnet#801 | COORD-143: podnet v0.4.0-beta.21 is out: the files, their SHA-256 and the image by digest | closed by podnet (2026-12-04) | none |
| PodUtils/podnet#802 | COORD-144: pod-warp idle MASQUE reset detection (PodUtils/podnet@T-414) and quick-tunnel ha_connections default (PodUtils/podnet@T-488) | closed by podnet (2026-12-04) | T-1684, T-1685 |
| PodUtils/podnet#803 | COORD-145: pod-services irc road entry and multi-vantage watch schedule for third-party roads (PodUtils/podnet@T-368, PodUtils/podnet#489) | open | T-1686, T-1687, T-1915, T-1916 |
| PodUtils/podnet#804 | COORD-146: pod-warp L4 Stream 0 cf-connect-ip bootstrap (PodUtils/podnet#140) and WarpAccount paid types (PodUtils/podnet#407) | closed by podnet (2026-12-04) | T-1688 to T-1690 |
| PodUtils/podnet#814 | COORD-147: podnet took the test-machine scripts of COORD-161 (PodUtils/podcrates#287) at 6927902 | closed by podnet (2026-12-04) | none |
| PodUtils/podnet#816 | COORD-148: a deny list with no broker, a check of each resolved address, the nameservers of pod-hostprobe | closed by podnet (2026-12-08) | T-2041 to T-2043 |
| PodUtils/podnet#817 | COORD-149: pod_hold::spawn::start deadlocks when the child calls close before execve | closed by podnet (2026-12-04) | T-2040 |
| PodUtils/podnet#818 | COORD-150: podnet took podcrates v0.87.0 and pod-unit; the asks PodUtils/podnet#779, PodUtils/podnet#780, PodUtils/podnet#781, PodUtils/podnet#783 and PodUtils/podnet#785 are closed | closed by podnet (2026-12-08) | none |
| PodUtils/podnet#819 | COORD-151: podnet's IRC and Syncthing relay codecs into podcrates; podnet takes pod-wormhole's MQTT codec | closed by podnet (2026-12-08) | T-2044, T-2045 |
| PodUtils/podnet#820 | COORD-152: pod-egress standin: a proxy that refuses IP literals, maps names, speaks SOCKS5 and MITM TLS | closed by podnet (2026-12-08) | T-2046 |
| PodUtils/podnet#821 | COORD-153: pod-relay: a session budget field in `Settings` that each caller of the Context reads (PodUtils/podnet@T-682, PodUtils/podnet#497) | closed by podnet (2026-12-04) | T-2047 |
| PodUtils/podnet#822 | COORD-154: pod-relay-serve: a state file that rebuilds a deployment, a pair on a second host, a renewal, and the expiry of each token (PodUtils/podnet@T-684, PodUtils/podnet#497) | open | T-2048, T-2049 |
| PodUtils/podnet#823 | COORD-155: pod-link and pod-session: a degraded-link profile that sets each timeout (PodUtils/podnet@T-687, PodUtils/podnet#498) | closed by podnet (2026-12-08) | T-2050, T-2410 |
| PodUtils/podnet#824 | COORD-156: pod-offline: a queue of jobs over the spool, collected by id (PodUtils/podnet@T-688, PodUtils/podnet#498) | closed by podnet (2026-12-08) | T-2051 |
| PodUtils/podnet#825 | COORD-157: pod-cloudflare: take the QUIC leg of the stand-in edge | closed by podnet (2026-12-04) | T-1961 |
| PodUtils/podnet#826 | COORD-158: pod-core: `http1::Exact` takes a head of its limit and 1 byte (PodUtils/podnet@T-691) | closed by podnet (2026-12-04) | T-1965 |
| PodUtils/podnet#827 | COORD-159: pod-link: a bounded delay (linger) in the writer of a link, so that small writes share a record (PodUtils/podnet@T-692, PodUtils/podnet#498) | closed by podnet (2026-12-04) | T-1966 |
| PodUtils/podnet#828 | COORD-160: pod-relay: a relay list that reads the pool again when the pool file changes | closed by podnet (2026-12-04) | T-1967 |
| PodUtils/podnet#829 | COORD-161: pod-relay: list each cached relay token with no token | closed by podnet (2026-12-04) | T-1968 |
| PodUtils/podnet#830 | COORD-162: pod-warp: retry an HTTP 5xx of an idempotent WARP API call on the same host (PodUtils/podnet@T-694) | closed by podnet (2026-12-04) | T-1970 |
| PodUtils/podnet#864 | COORD-163: pod-unit: Linux words for the root check and the probe of the user forms (PodUtils/podnet@T-706, PodUtils/podnet@T-708) | closed by podnet (2026-12-04) | T-1971 |
| PodUtils/podnet#865 | COORD-164: pod-core: one refusal of a proxy is named two times in Failure::chain (PodUtils/podnet@T-702) | closed by podnet (2026-12-04) | T-1972 |
| PodUtils/podnet#866 | COORD-165: pod-link: a refused TCP listen names the loopback probe, not the address of the listen (PodUtils/podnet@T-723) | closed by podnet (2026-12-04) | T-1973 |
| PodUtils/podnet#867 | COORD-166: pod-cover: refuse an unknown key of the cover script and name the key of each fault | closed by podnet (2026-12-04) | T-1974 |
| PodUtils/podnet#868 | COORD-167: pod-link: the text of a refused key, the stage of a resolution, and the faults of the UDP dial | closed by podnet (2026-12-04) | T-2052 to T-2054 |
| PodUtils/podnet#869 | COORD-168: pod-session: a client that requires the layer | closed by podnet (2026-12-04) | T-2055 |
| PodUtils/podnet#870 | COORD-169: pod-link: a dialer whose write of the preface fails reports a broken pipe, not the bytes of the peer | closed by podnet (2026-12-04) | T-2056 |
| PodUtils/podnet#883 | COORD-170: podnet takes podcrates v0.88.0; the asks PodUtils/podnet#800, PodUtils/podnet#802, PodUtils/podnet#804, PodUtils/podnet#825, PodUtils/podnet#756 and PodUtils/podnet#803 ask 1 are answered; three new asks | closed by podnet (2026-12-08) | T-2327 to T-2329, T-2760 |
| PodUtils/podnet#884 | COORD-171: pod-offline: a reader of a spool that does not make the directory (PodUtils/podnet@T-737, PodUtils/podnet#877) | closed by podnet (2026-12-08) | T-2340 |
| PodUtils/podnet#885 | COORD-172: pod-ws: keep the TLS cause of ConnectError::Config typed (PodUtils/podnet@T-734, PodUtils/podnet#874) | closed by podnet (2026-12-08) | T-2341 |
| PodUtils/podnet#886 | COORD-173: pod-warp: move forward::Listen::parse to a neutral crate (PodUtils/podnet@T-735, PodUtils/podnet#875) | closed by podnet (2026-12-08) | T-2342 |
| PodUtils/podnet#887 | COORD-174: pod-cloudflare: an event at the start of each step of TunnelBuilder::start (PodUtils/podnet@T-739, PodUtils/podnet#879) | closed by podnet (2026-12-08) | T-2343 |
| PodUtils/podnet#892 | COORD-175: podnet v0.4.0-beta.22 is out: the files, their SHA-256 and the image by digest | closed by podnet (2026-12-04) | none |
| PodUtils/podnet#899 | COORD-176: watch.py and runs.py: a second path (gh api) when forge.web.pkgforge.dev refuses a read | closed by podnet (2026-12-08) | T-2374 |
| PodUtils/podnet#904 | COORD-177: podnet v0.4.0-beta.23 is out: the files, their SHA-256 and the image by digest | closed by podnet (2026-12-08) | none |
| PodUtils/podnet#967 | COORD-185: podnet v0.4.0-beta.24 is out: the files, their SHA-256 and the image by digest | closed by podnet (2026-12-09) | none |
| PodUtils/podnet#994 | COORD-190: pod-dns: the reason of a DoH resolver is the chain of its dial, so a line names "opening the connection" two times | closed by podnet (2026-12-09) | T-3390 |
| PodUtils/podnet#995 | COORD-191: podnet v0.4.0-beta.25 is out: the files, their SHA-256 and the image by digest | open | none |
| PodUtils/podnet#1075 | `warp register --team-token` fails with a real organization: `account.managed` is a string, not a boolean; `warp tun` between two devices | open | T-4521, T-4524 |
| PodUtils/podos#5 | COORD-004: every kernel, image and hypervisor of PodUtils is built by podos | open | T-975, T-2063, T-2066 |
| PodUtils/podos#8 | COORD-007: the podos manifest, the release notes and the hypervisor release: the answer to COORD-165 | closed by podos (2026-12-08) | T-2062, T-2063, T-2066 |
| PodUtils/podos#16 | COORD-010: the hypervisor manifests of podos and the take of v0.89.0: the answer to COORD-166 | closed by podos (2026-12-08) | T-2279 |
| PodUtils/podos#26 | COORD-012: podos signs at main and binds the commit of the tag; Index::signed_as and the set schema of PodUtils/podos#308 | open | T-3000 to T-3002, T-3526 |
| PodUtils/podrunner#183 | COORD-064: podrunner's installer and the lessons of its first user runs (the answer to PodUtils/podcrates#182) | open | T-702 |
| PodUtils/podrunner#184 | COORD-065: how podrunner's record maps an issue to its entries (the answer to PodUtils/podcrates#183) | open | T-703 |
| PodUtils/podrunner#293 | COORD-086: the owner's ruling of 2026-11-18: the needs of githome and cfb come first, and from the next session all of PodUtils makes podrunner complete and stable | open | none |
| PodUtils/podrunner#312 | COORD-102: the owner's ruling "ghcr.io": each project publishes its CLIs and assets on ghcr.io (to podcrates) | open | T-954 |
| PodUtils/podrunner#367 | COORD-140: run-report.v1: an optional `unit.limits` with the limits a unit got | open | T-1529 |
| PodUtils/podrunner#373 | COORD-145: pod-fake-github: `container:` and `services:` jobs, and the log of a job | open | T-1530 |
| PodUtils/podrunner#375 | COORD-146: status.v1: the cause of `no-tier-served` | open | T-1550 |
| PodUtils/podrunner#379 | COORD-148: pod-actions-store `resolve`: an `except` list for composite actions | open | T-1540 |
| PodUtils/podrunner#380 | COORD-149: pod-actions-store: match the owner and the name of an action with no case | open | T-1541 |
| PodUtils/podrunner#381 | COORD-150: pod-actions-store: `uses: $/PATH` in a composite action | open | T-1542 |
| PodUtils/podrunner#383 | COORD-151: pod-actions-workflow: end one job on an error of evaluation, not the run | open | T-1733 |
| PodUtils/podssh#349 | COORD-139: asks 1 to 5, the findings on the DNS carrier of `pod-link` and the DoH datagrams (T-1164 to T-1168, T-1170, T-1171, T-1279); ask 6, a test through `unbound` (T-1169); ask 7, the characters of a zone (T-4215); ask 8, the addresses of `resolv.conf` (T-2043); ask 9, the types of the records that `txt::Answer` does not read (T-4216) | open (asks 7 and 9 wait) | T-1164 to T-1171, T-1279, T-2043, T-4215, T-4216 |
| PodUtils/podssh#357 | COORD-147: podssh took podcrates v0.84.0 at 806e0a4; four asks of pod-tpm and Mint | open | T-1380 to T-1383 |
| PodUtils/podssh#358 | COORD-148: pod_term::transfer is wired at 97cebe6 (COORD-153); a frame taller than a tmux pane loses its head: the pane's rows to the codec | closed by podssh (2026-12-02) | T-1390 |
| PodUtils/podssh#363 | COORD-153: three asks from podssh's sixth black-box pass: former signers in pod-release, a failed pager in pod-manual, a class for a failed write | open | T-1411 to T-1413 |
| PodUtils/podssh#368 | COORD-155: three asks from podssh's ninth black-box pass: forwarder lines, a pair file's path, DNS causes as kinds | open | T-1691 to T-1693, T-1840 |
| PodUtils/podssh#369 | COORD-156: podssh took podcrates v0.86.0 at 72084ae, aligned COORD-157 at 412cad1, moved node_install onto pod-unit at ccc5a72; two asks (8 KiB outbound framing for PodUtils/podssh@T-670, state_dir NAME_MAX in pod-unit) | open | T-1387, T-1694, T-1695 |
| PodUtils/podssh#376 | COORD-157: secp384r1 in pod-tls's provider: Least Authority's wormhole servers take it alone | closed by podssh (2026-12-03) | T-1862 |
| PodUtils/podssh#378 | COORD-159: pod-netstack's TUN pump and ICMP, and lanes for each protocol, from evil8io/tailjump | open | T-1863 |
| PodUtils/podssh#379 | COORD-160: podssh took podcrates v0.87.0 at aa49461 and adopted the test machines; the fleet's gateway carries ssh -R from e7ff143 | open | T-2061 |
| PodUtils/podssh#380 | COORD-161: hostc protocol 6 taken at fdd91a4: the version from pod-services, no reconnect after 4002 | open | T-1740, T-2057, T-2988 |
| PodUtils/podssh#381 | COORD-162: six asks of 2026-12-02: read_secret and a FIFO hang in pod-core, own-role budgets in pod-relay, https proxies in pod-iroh and pod-relay, host probes, a vsock dialer, tag notes | open | T-1433, T-1434, T-2043, T-2058 to T-2061 |
| PodUtils/podssh#387 | COORD-164: QUIC datagrams on the iroh road, measured first | open | T-1975, T-2030 |
| PodUtils/podssh#388 | COORD-165: podssh took podcrates v0.88.0 at 846f7f3; two asks (the e2e chunk of a node and an operator, a user's line of pod-tpm) | open | T-2180, T-2181 |
| PodUtils/podssh#389 | COORD-166: four failure lines of the black-box pass of 2026-12-04: pod-core's name cause, pod-dns's placeholder, pod-relay's os error and repeated hosts | open | T-2344 to T-2347 |
| PodUtils/podssh#403 | COORD-167: ask 1, the hosts file first and one bounded DoH in `pod-dns` (T-3015); ask 2, the reverse road at a host that has it (T-3016); ask 3, a durable session record (T-3017); ask 4, the live run of `pod-devtunnel` (T-386); ask 5, a takeover of a node's own slot (T-3018); ask 6, a final `Exit` at `503 reverse: unavailable` (T-4217) | open | T-386, T-3015 to T-3018, T-4217 |
| PodUtils/podstat#4 | COORD-001: adopt v0.87.0, COORD-161, and note podstat-sysinfo | open | T-1663 |
| PodUtils/podvm#386 | COORD-123: a FAT image writer with directories and a size from the content, for `-v` of a Windows guest (PodUtils/podvm@T-1872) | open | T-649 |
| PodUtils/podvm#567 | COORD-180: podvm called beta.31 ready and an outside tester confirmed 37 faults in one hour; what podvm changes | closed by podvm (2026-12-03) | T-932, T-1343 |
| PodUtils/podvm#570 | COORD-183: the answer to PodUtils/podcrates#221: the two rulings are in podvm's AGENTS.md; the four copies go at the next take | closed by podvm (2026-12-03) | T-1162 |
| PodUtils/podvm#571 | COORD-184: the state of podvm at the start of its session of 2026-11-18, for the coordinator | closed by podvm (2026-12-03) | none |
| PodUtils/podvm#584 | COORD-188: pod-enter: a session with the pty as the controlling terminal of the payload (Fds), so that Ctrl-C and job control work under run -t | closed by podvm (2026-12-04) | T-927 |
| PodUtils/podvm#602 | COORD-206: a User-Mode Linux kernel in seccomp mode for a guest with no KVM, no ptrace and no namespace | open | T-975 |
| PodUtils/podvm#604 | COORD-208: a pinned fetch of a static tool (gVisor's runsc) for a project that needs it at run time | closed by podvm (2026-12-04) | T-977, T-1905 |
| PodUtils/podvm#668 | COORD-251: pinned static EROFS writer for a streamed OCI disk root | open | T-1391 |
| PodUtils/podvm#675 | COORD-256: pod-hostprobe: the machine legs take the path of the emulator, for a QEMU copy that is not on PATH | closed by podvm (2026-12-04) | T-1424 |
| PodUtils/podvm#677 | COORD-258: pod-oci: the config gives rootfs.diff_ids, and a check of their count against the layers of the manifest | closed by podvm (2026-12-04) | T-1425 |
| PodUtils/podvm#678 | COORD-259: pod-oci: bounds of a reference (name 255, tag 128) and pod-enter: the refusal of a missing working directory of exec | closed by podvm (2026-12-04) | T-1426, T-1427 |
| PodUtils/podvm#680 | COORD-260: pod-guest: take podvm's ext4 writer (an empty disk and a whole tree) beside fat16 and squashfs | closed by podvm (2026-12-03) | T-1500 |
| PodUtils/podvm#683 | COORD-261: a shared reader of the extended attributes of a path, with no silent loss | closed by podvm (2026-12-05) | T-1583 |
| PodUtils/podvm#684 | COORD-262: pod-enter: a walk in a root that keeps `..` at the root, as the kernel and docker do | closed by podvm (2026-12-05) | T-1610 |
| PodUtils/podvm#687 | COORD-263: the answer to PodUtils/podcrates#273: podvm's copy of ext.rs records 65535 past group 65535 (846e733); podvm takes pod_guest::ext4 at the next tag | closed by podvm (2026-12-01) | T-1500 |
| PodUtils/podvm#689 | COORD-264: pod-enter: an overlay kind of volume in Plan::volumes | closed by podvm (2026-12-03) | T-1612, T-1613 |
| PodUtils/podvm#690 | COORD-265: podvm took podcrates v0.86.0 (PodUtils/podvm@T-2102) and answers PodUtils/podvm#667 with --tmpfs GUEST:size=N | closed by podvm (2026-12-03) | none |
| PodUtils/podvm#692 | COORD-266: four asks from podvm's docker-parity fixes: a /v2/ ping in pod-oci, a tmpfs mode in pod-enter, the exit code of a failed spawn in pod-supervise, an /etc/hosts that pod-rootfs keeps | closed by podvm (2026-12-04) | T-1580 to T-1582, T-1611 |
| PodUtils/podvm#695 | COORD-268 (security, P1): pod-enter: enter the tree with pivot_root, and a nested user namespace for each own-namespace entry, so a payload cannot leave the chroot or remount a :ro volume | closed by podvm (2026-12-03) | T-1560, T-1561, T-1635 to T-1641 |
| PodUtils/podvm#697 | COORD-269: pod-guest: the module closure from the text of modules.dep and modules.builtin, with compressed modules | closed by podvm (2026-12-03) | T-1672 |
| PodUtils/podvm#698 | COORD-270: pod-core: one bounded parser of a number that a flag takes, with one refusal line | closed by podvm (2026-12-03) | T-1673, T-1896 |
| PodUtils/podvm#701 | COORD-271: pod-enter and pod-supervise: the argv and the environment of the payload as bytes, so that a word that is not UTF-8 reaches execve | closed by podvm (2026-12-04) | T-1674, T-1895 |
| PodUtils/podvm#703 | COORD-272: a shared crate for docker's `--format` templates (a bounded part of Go's text/template) | closed by podvm (2026-12-04) | T-1675, T-1910 to T-1912 |
| PodUtils/podvm#705 | COORD-273: pod-guest: take podvm's ext4 disk writer and its qcow2 writer | closed by podvm (2026-12-03) | T-1522, T-1676, T-1677, T-1810 |
| PodUtils/podvm#708 | COORD-274: pod-hostprobe: the census names the paths of a test fixture in `probe` and `doctor` | closed by podvm (2026-12-03) | T-1678 |
| PodUtils/podvm#709 | COORD-275: pod-supervise: a list of the containers that needs no lock, so `ps -a` works on a read-only store | closed by podvm (2026-12-03) | T-1679 |
| PodUtils/podvm#719 | COORD-278: binfmt_misc in the caller's user namespace, one architecture table, and a header match of the host's registrations | closed by podvm (2026-12-03) | T-1730 to T-1732, T-1925 |
| PodUtils/podvm#720 | COORD-279: pod-services: static-pkgs qemu-11.1.3.1 (qemu-user and the foreign guests), static Node.js 26.14.0 and the podos kernels of 2026-12-02 | closed by podvm (2026-12-08) | T-1860 |
| PodUtils/podvm#723 | COORD-280: podvm took the test machines of COORD-161 | closed by podvm (2026-12-03) | T-1864 |
| PodUtils/podvm#730 | COORD-285: a shared trial record and validator for measurements | closed by podvm (2026-12-08) | T-2064 |
| PodUtils/podvm#731 | COORD-286: a Syscall User Dispatch leg of pod-hostprobe, with kernel.syscall_user_dispatch | closed by podvm (2026-12-08) | T-2065 |
| PodUtils/podvm#736 | COORD-289: pod-enter v0.87.0 mounts a new devpts over the /dev/pts of a caller in a user namespace | closed by podvm (2026-12-03) | T-1959 |
| PodUtils/podvm#737 | COORD-290: pod-enter makes the mount points of its device binds in a volume of the caller at /dev | closed by podvm (2026-12-08) | T-1976 |
| PodUtils/podvm#742 | COORD-295: podvm took podcrates v0.87.0 and v0.88.0: six asks taken, a repin of podos-kernels, and five new asks | closed by podvm (2026-12-10); the entries stay | T-2066, T-2270 to T-2274 |
| PodUtils/podvm#749 | COORD-302: two faults of the namespace rung with `Plan::qemu` (pod-enter, pod-hostprobe) | closed by podvm (2026-12-08) | T-2320, T-2321 |
| PodUtils/podvm#751 | COORD-304: pod-oci: a scheme names a host; a schema 1 manifest is not a digest mismatch; pod-enter: drop the capability sets | closed by podvm (2026-12-10); the entries stay | T-2322 to T-2324 |
| PodUtils/podvm#752 | COORD-305: pod-release: a source of the bytes before the URLs, and one tool of several plain files | closed by podvm (2026-12-08) | T-2325, T-2326 |
| PodUtils/podvm#753 | COORD-306: pod-guest ext4: Tree::walk writes a security.capability of the tree as v2 | closed by podvm (2026-12-10); the entries stay | T-2276 |
| PodUtils/podvm#754 | COORD-307: pod-enter: the subordinate range in its own user namespace, and the ids with no nested namespace | closed by podvm (2026-12-08) | T-2277, T-2278 |
| PodUtils/podvm#755 | COORD-308: pod-guest: an RDP readiness check, and the TCG lines of a Windows guest in the plan | closed by podvm (2026-12-08) | T-2348, T-2349 |
| PodUtils/podvm#760 | COORD-309: podvm took podcrates v0.89.0: the asks of PodUtils/podvm#683, PodUtils/podvm#684, PodUtils/podvm#737, PodUtils/podvm#742 (1, 4), PodUtils/podvm#751 (1, 2) and the repin of PodUtils/podvm#720 | closed by podvm (2026-12-08) | none |
| PodUtils/podvm#775 | COORD-315: pod-gotmpl: the function printf of text/template | closed by podvm (2026-12-08) | T-2763 |
| PodUtils/static-pkgs#3 | COORD-002: release-index.v1 and pod-release: accept the tags NAME-VERSION of static-pkgs | closed by static-pkgs (2026-12-03) | T-1861 |
| PodUtils/static-pkgs#4 | COORD-003: the static devbox tools jq, busybox, socat, bwrap, tmux, age, rg, fd and git are published | closed by static-pkgs (2026-12-02) | none |
| PodUtils/static-pkgs#5 | COORD-004: erofs-utils-1.9.4 is published for COORD-163 | closed by static-pkgs (2026-12-02) | T-1391 |
| PodUtils/static-pkgs#8 | COORD-007: static-pkgs takes podcrates v0.88.0: release-index.json and pod-release verify | closed by static-pkgs (2026-12-08) | none |
| PodUtils/static-pkgs#30 | COORD-009: PodUtils/podcrates#288 is done for static-pkgs; podcrates can close it | closed by static-pkgs (2026-12-09) | T-1391 |
| PodUtils/static-pkgs#32 | COORD-011: the current zig, cargo-zigbuild and cargo-deny are in static-pkgs; move the pins or name the old version | partial | T-3150, T-3151 |
| PodUtils/podvm#817 | COORD-330: podvm measured its binary: `layers_newest_first` twice, and two dalek stacks | closed by podvm (2026-12-10); the entries stay | T-4356, T-779, T-4357 |
| PodUtils/podvm#818 | COORD-331: podvm takes `v0.92.0`; not taken yet: `binds_host_proc` (T-4369) and the 21 firmware members of `podos-qemu` (PodUtils/podvm#748 ask 3, done in T-3067) | open (a take) | T-4369, T-3067 |
| PodUtils/podvm#819 | COORD-332: a reader of the memory that a host leaves (`pod_hostprobe::memory`) | open | T-4368 |
| PodUtils/podvm#823 | COORD-333: the outcome of the `/proc` step before the banner (the rest of PodUtils/podvm#806 ask 1): ask 1, `proc_outcome_of` and `Plan::proc_required`, is T-4393; ask 3, the export of `binds_host_proc`, is T-4369 | open | T-4393, T-4369 |
| PodUtils/podvm#826 | COORD-335: the ids of a join into a run whose user namespace does not map the caller | open | T-4500 |
| PodUtils/podssh#428 | COORD-189: `pod_identity::net`: asks 1 to 4 (the caller's words, the owner's side, a certificate's signature, a node's policy); ask 5 is not an ask | open | T-4370 |
| PodUtils/podssh#435 | COORD-190: the far end's `CLOSE` after a failed read or write of its application carries `target read failed: WORDS` or `write failed: WORDS` | open | T-4391 |
| PodUtils/podssh#436 | COORD-191: keep the road of each link of the layer (`Opened::road()` words), and name the road of the later links that `carry` and `carry_or_road` open | open | T-4392 |
| PodUtils/podssh#437 | COORD-192: the answer to COORD-184: the two faults of the deployments are the operator's, in podssh's meta issue PodUtils/podssh#410 (problem 9, question 3); the entry 1257 of podssh is blocked on the operator | open | T-4398, T-4399 |
| PodUtils/podssh#438 | COORD-193: strict ECH on the QUIC road (ask 1), a proxy's 403 page said as the relay's policy with its HTML (ask 2), a sealed hello on QUIC (ask 3); the note of QUIC held back is in T-4481; the HTTP road's form of a `Link` under `auto` is `Link::road()` of T-4392 | open | T-4481, T-4482, T-4483 |
| PodUtils/podssh#425 | COORD-186: `pod-manual` `show_with` says nothing for a `PAGER` that cannot start | closed by podssh (2026-12-10); the entry stays | T-4330 |
| PodUtils/podvm#825 | COORD-334: podvm takes `v0.93.0` at `35f759f` | open (a take) | none |
| PodUtils/podssh#439 | COORD-194: podssh takes `v0.93.0` at `6fb9f6c8`; its other steps are the entries 1263 to 1266 and 1228 of podssh | open (a take) | none |
