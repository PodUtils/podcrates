# Index

Each entry of the work record, one row each, sorted by id. The entry is in
the area file that its row links. It closes there, with its Prove run and
the result written.

`TODO/PROGRESS.md` has the only work order. `TODO/RULES.md` gives the rules
of the record. `TODO/issues.md` maps each GitHub issue to its entries.

`cargo todo set` and `cargo todo counts` derive the counts from the rows.
`cargo todo check` makes sure that the counts, the rows and the entries
agree.

## Values

**Priority.**

- **P0**: correctness fails, data is lost, or the process stops.
- **P1**: a crate that a consumer waits for, or a check that the rules
  need.
- **P2**: worth doing; nothing is wrong without it.
- **P3**: worth recording, so that nobody must find it again.

**Effort.** S is less than one day. M is some days. L is one week. There
is no XL: make two entries.

**Status.** `open`, `partial`, `blocked` or `done` (`TODO/RULES.md`).

**Milestone.** `M0` to `M8`, as in `TODO/ROADMAP.md`: M0 Foundation, M1
Transport, M2 Relay, M3 Adapters, M4 Roads, M5 Upkeep, M6 The crates of
podvm, M7 The widened scope of podvm, M8 The fleet.

**Category.** `defect`, `feature`, `measurement`, `release`, `chore`,
`research` or `docs`.

## Entries

**1807 entries: 250 open, 85 partial, 11 blocked, 1461 done.**

| Priority | open | partial | blocked | done | total |
| --- | --- | --- | --- | --- | --- |
| P0 | 0 | 2 | 0 | 6 | 8 |
| P1 | 17 | 35 | 0 | 403 | 455 |
| P2 | 124 | 29 | 7 | 773 | 933 |
| P3 | 109 | 19 | 4 | 279 | 411 |
| **All** | 250 | 85 | 11 | 1461 | 1807 |

| ID | Priority | Effort | Milestone | Category | Status | Item |
| --- | --- | --- | --- | --- | --- | --- |
| [T-001](foundation.md) | P1 | S | M0 | chore | done | `pod-todo`: one checker for the records of podssh, podnet and podcrates |
| [T-002](foundation.md) | P1 | S | M0 | docs | done | The record, the design and the procedures of podcrates |
| [T-003](foundation.md) | P1 | M | M0 | chore | done | The checks of each push, each with its plant |
| [T-004](foundation.md) | P1 | M | M0 | chore | done | The static probe on each target |
| [T-005](foundation.md) | P1 | M | M0 | feature | done | `pod-core`: the traits, the errors, the events and the helpers that each crate shares |
| [T-006](foundation.md) | P1 | S | M0 | chore | done | `pod-testkit`: the guards of a test host |
| [T-007](foundation.md) | P1 | M | M0 | chore | done | The workflows of podcrates |
| [T-008](foundation.md) | P1 | M | M0 | chore | done | Adoption trials in CI, and the trial of `pod-todo` in podssh and podnet |
| [T-009](foundation.md) | P1 | S | M0 | release | done | The first release |
| [T-010](transport.md) | P1 | S | M1 | feature | done | `pod-identity`: the Ed25519 identity, the key files and the entropy |
| [T-011](transport.md) | P2 | S | M1 | feature | done | `pod-term`: the line discipline and the grammar of a terminal's output |
| [T-012](transport.md) | P1 | L | M1 | feature | done | `pod-tls`: trust, the TLS configurations, the pure-Rust provider and ECH |
| [T-013](transport.md) | P1 | M | M1 | feature | done | `pod-proxy`: the dial, the proxies, the race of addresses and the HTTP client (the base of podssh) |
| [T-014](transport.md) | P1 | M | M1 | feature | done | `pod-proxy`: podnet's proxy chain, Digest and fetch |
| [T-015](transport.md) | P1 | M | M1 | feature | done | `pod-dns`: the resolver: system, DoH in both forms, pins, HTTPS records |
| [T-016](transport.md) | P1 | M | M1 | feature | done | `pod-ws`: the WebSocket client and server, HTTP/2 and cleartext roads |
| [T-017](transport.md) | P2 | S | M1 | chore | done | The fuzz workspace and its weekly workflow |
| [T-018](relay.md) | P1 | M | M2 | research | done | One QUIC stack: quinn against noq, measured |
| [T-019](relay.md) | P1 | M | M2 | feature | done | `pod-quic`: the QUIC endpoint, the probe and QUIC over datagrams |
| [T-020](relay.md) | P1 | L | M2 | feature | done | `pod-session`: the resumable layer and UDP in a stream |
| [T-021](relay.md) | P1 | M | M2 | feature | done | `pod-e2e`: the end-to-end channel (Noise XX) |
| [T-022](relay.md) | P1 | S | M2 | feature | done | `pod-wormhole`: the mailbox client, SPAKE2 and the code words |
| [T-023](relay.md) | P1 | M | M2 | feature | done | `pod-netstack`: the userspace TCP and UDP stack on smoltcp 0.14 |
| [T-024](relay.md) | P2 | S | M2 | feature | done | `pod-wg`: the WireGuard initiator |
| [T-025](relay.md) | P1 | L | M2 | feature | done | `pod-relay`: the relay client, the pool, the roads and the reverse road (the base of podssh) |
| [T-026](relay.md) | P1 | M | M2 | feature | done | `pod-relay`: podnet's relay client and its plain reverse mode |
| [T-027](adapters.md) | P2 | S | M3 | feature | done | `pod-transit`: the transit relay carrier |
| [T-028](adapters.md) | P1 | L | M3 | feature | done | `pod-warp`: the WARP adapter |
| [T-029](adapters.md) | P1 | L | M3 | feature | done | `pod-cloudflare`: the edge client, the tunnel and the quick tunnels (the base of podnet) |
| [T-030](adapters.md) | P1 | M | M3 | feature | partial | `pod-cloudflare`: podssh's quick tunnels onto the edge client |
| [T-031](roads.md) | P2 | M | M4 | feature | done | `pod-derp`: the DERP client and the DERP carrier of a node |
| [T-032](roads.md) | P3 | S | M4 | feature | done | `pod-piping`: the Piping Server carrier |
| [T-033](roads.md) | P3 | S | M4 | feature | done | `pod-opentunnel`: the OpenTunnel carrier |
| [T-034](roads.md) | P2 | S | M4 | feature | done | `pod-acme`: the ACME client |
| [T-035](roads.md) | P2 | L | M4 | feature | done | `pod-egress`: the other roads out (via, VLESS, wstunnel, Wisp, Shadowsocks and more) |
| [T-036](roads.md) | P1 | L | M4 | feature | partial | `pod-relay-serve`: the relay role and its mailbox |
| [T-037](roads.md) | P2 | M | M4 | feature | done | `pod-iroh`: the iroh road |
| [T-038](roads.md) | P3 | S | M4 | feature | done | `pod-tor`: the Tor road through arti |
| [T-039](roads.md) | P2 | L | M4 | feature | open | `pod-ts`: a Tailscale node in the process |
| [T-040](upkeep.md) | P2 | S | M5 | chore | partial | The trial of podvm |
| [T-041](transport.md) | P3 | S | M1 | chore | open | `pod-testkit`: the SSH test server of podssh (the feature `ssh`) |
| [T-042](foundation.md) | P1 | S | M0 | chore | done | `publish.yml`: the publish to crates.io, apart from the release |
| [T-043](foundation.md) | P2 | S | M0 | chore | done | The names of the crates on crates.io and their trusted publishers (GitHub #1) |
| [T-044](transport.md) | P2 | S | M1 | chore | done | The tests of the system stores of `pod-tls` with a root in the store, on Windows and macOS |
| [T-045](transport.md) | P2 | M | M1 | chore | done | The adoption trials check the static binaries of the consumer and build each feature |
| [T-046](foundation.md) | P2 | S | M0 | chore | done | The shared CI scripts: the zig fetch, its mirrors and their weekly check |
| [T-047](foundation.md) | P2 | S | M2 | chore | done | The weekly watch of the relay contract, in `pod-relay` |
| [T-048](transport.md) | P1 | S | M1 | research | done | `pod-services`: the inventory of the relays and services of other parties in podssh and podnet |
| [T-049](transport.md) | P1 | L | M1 | feature | done | `pod-services`: the schema, the data of each service and the library |
| [T-050](transport.md) | P1 | L | M1 | feature | done | `pod-services`: the watches, their workflows and the measurement scripts |
| [T-051](foundation.md) | P1 | S | M0 | chore | done | The fallback channel between the sessions, tested (GitHub #2) |
| [T-052](transport.md) | P1 | S | M1 | defect | done | The tests of a closed port of `pod-proxy` race with the other tests |
| [T-053](foundation.md) | P2 | S | M6 | chore | done | The names of the crates of podvm on crates.io (GitHub #1) |
| [T-054](transport.md) | P2 | S | M1 | research | done | `pod-services`: the inventory of podvm |
| [T-055](podvm.md) | P2 | M | M6 | feature | done | `pod-hostprobe`: the host probes of podvm |
| [T-056](podvm.md) | P2 | M | M6 | feature | done | `pod-oci`: the OCI registry client of podvm |
| [T-057](podvm.md) | P2 | M | M6 | feature | done | `pod-extract`: the rootless apply of a layer |
| [T-058](podvm.md) | P2 | M | M6 | feature | done | `pod-rootfs`: the completion of a root file system |
| [T-059](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: the entry of a payload |
| [T-060](podvm.md) | P2 | M | M6 | feature | done | `pod-supervise`: detached payloads |
| [T-061](podvm.md) | P2 | M | M6 | feature | done | `pod-guest`: a disposable QEMU guest |
| [T-062](podvm.md) | P3 | L | M7 | research | open | The studies of the crates of the widened scope of podvm |
| [T-063](transport.md) | P2 | M | M1 | feature | done | The synchronous face for podvm: `pod-tls` with no tokio, a blocking `pod-proxy` |
| [T-064](foundation.md) | P1 | S | M0 | defect | done | `watch-org.sh` reads no repository but the last on Windows (PodUtils/podvm#195) |
| [T-065](transport.md) | P0 | S | M1 | defect | done | A vectored write through `pod_proxy::Stream` sends only its first buffer |
| [T-066](transport.md) | P2 | M | M1 | feature | done | `pod-services`: the data files of podvm |
| [T-067](transport.md) | P1 | S | M1 | defect | done | Two tests fail on macOS and Windows in the nightly |
| [T-068](transport.md) | P2 | S | M1 | defect | done | The hint of an unknown issuer names a CA that replaces the roots, which podvm has not |
| [T-069](transport.md) | P2 | M | M1 | feature | done | `pod-proxy`: a streamed body for `blocking::Client` (and the async one) |
| [T-070](transport.md) | P2 | S | M1 | defect | done | `pod-proxy`: the drop of a `blocking::Dialer` waits for a name lookup that the dial left |
| [T-071](transport.md) | P3 | S | M1 | feature | done | `pod-proxy`: a read limit for `blocking::Stream::Exec` |
| [T-072](podvm.md) | P2 | S | M6 | defect | done | `pod-hostprobe`: `sys::statfs` gives wrong values on 32-bit targets |
| [T-073](transport.md) | P2 | S | M1 | feature | done | `pod-dns` names the DoH server that answered in its diagnostics |
| [T-074](transport.md) | P2 | S | M1 | defect | done | `pod-proxy`: the words of a failed dial name the target twice |
| [T-075](transport.md) | P2 | S | M1 | feature | done | `pod-proxy`: `HTTP_PROXY` for a target of `http://` |
| [T-076](transport.md) | P3 | M | M1 | feature | done | `pod-proxy`: redirects in the client |
| [T-077](transport.md) | P3 | M | M1 | feature | done | `pod-proxy`: keep-alive connections in the client |
| [T-078](transport.md) | P2 | S | M1 | feature | done | `pod-services`: a second public Piping Server |
| [T-079](transport.md) | P2 | S | M1 | feature | done | `pod-services`: Tailscale's main DERP fleet after tailcat's |
| [T-080](podvm.md) | P0 | S | M6 | defect | done | `pod-hostprobe`: a failed system call reads as a success on a 32-bit target |
| [T-081](foundation.md) | P2 | S | M1 | feature | done | `pod-core`: a `Failure` gives its I/O cause, and "not found" is not "unavailable" |
| [T-082](transport.md) | P2 | S | M1 | defect | done | `pod-proxy`: the `Host` header of an IPv6 literal on port 443 (GitHub #20) |
| [T-083](transport.md) | P2 | M | M1 | feature | done | `pod-proxy`: the SOCKS5 datagram path (UDP ASSOCIATE and command 0x83) (GitHub #21) |
| [T-084](foundation.md) | P3 | S | M0 | docs | done | The record of `SOURCES` names a git blob id (GitHub #22) |
| [T-085](foundation.md) | P2 | S | M0 | defect | done | `check-sources.py`: the default branch of a source repository (GitHub #23) |
| [T-086](roads.md) | P2 | L | M4 | feature | done | Import `pod-gsr` and `hackerschoice-gsr.toml` (GitHub #24) |
| [T-087](roads.md) | P2 | S | M4 | feature | done | `pod_gsr::Stream` records how it ended (GitHub #25) |
| [T-088](roads.md) | P2 | M | M4 | feature | done | `pod-gsr`: the synchronous face (GitHub #26) |
| [T-089](transport.md) | P2 | S | M1 | defect | done | `pod-services`: `tailscale-derp` watches the hosts and holds the four missing servers (GitHub #27) |
| [T-090](transport.md) | P2 | S | M1 | defect | done | `pod-services`: `ajam-relay` watches its seven hosts and the pool (GitHub #28) |
| [T-091](transport.md) | P2 | S | M1 | defect | done | `pod-dns`: `Way::lookup` refuses a name that is not DNS-safe (GitHub #29) |
| [T-092](foundation.md) | P2 | M | M0 | chore | done | The live workflow `live.yml` (GitHub #30) |
| [T-093](foundation.md) | P3 | S | M0 | docs | done | README: the state and the table of crates (GitHub #31) |
| [T-094](foundation.md) | P3 | S | M0 | docs | done | `docs/design.md`: the repository table matches the tree (GitHub #32) |
| [T-095](foundation.md) | P2 | S | M0 | chore | done | The static probe turns on `pod-proxy/blocking` and the builds with no tokio (GitHub #33) |
| [T-096](transport.md) | P3 | S | M1 | docs | done | `pod-proxy` README: the six variables of `Rules::http_proxy_vars` (GitHub #34) |
| [T-097](upkeep.md) | P3 | S | M5 | chore | done | Ports and snapshot moves of the drift of `pod-core` and `pod-services` |
| [T-098](upkeep.md) | P1 | M | M5 | chore | done | The asks of cfb (GitHub #35) and githome (GitHub #36) go to their owners |
| [T-099](fleet.md) | P1 | L | M8 | feature | done | `pod-broker`: the egress broker: per-job policy, one resolve, the upstream chain, the audit and the drop (GitHub #35, #36) |
| [T-100](fleet.md) | P1 | L | M8 | feature | done | `pod-broker`: TLS end with a CA for each job, placeholder credentials and the scrub of answers (GitHub #35, #36) |
| [T-101](foundation.md) | P1 | S | M1 | feature | done | `pod-core`: the classes Revoked, Policy and Unsupported, one exit code for each class, one JSON log schema (GitHub #35) |
| [T-102](fleet.md) | P1 | M | M8 | feature | done | `pod-unit`: hardened service units for systemd, launchd and Windows, with no secret in a unit (GitHub #35) |
| [T-103](fleet.md) | P1 | M | M8 | feature | done | `pod-control`: one JSON control API on a Unix socket or a named pipe (GitHub #35, #36) |
| [T-104](fleet.md) | P1 | M | M8 | feature | done | `pod-release`: the release index, its writer for CI and its verifier (GitHub #35, #36) |
| [T-105](foundation.md) | P1 | M | M8 | feature | done | `pod-todo`: an acceptance registry of ask ids and their tests (GitHub #35) |
| [T-106](fleet.md) | P2 | M | M8 | feature | partial | `pod-testkit`: the stand-ins of the edge, the relay and the WARP API as binaries for a consumer's CI (GitHub #35, #36) |
| [T-107](podvm.md) | P2 | S | M6 | feature | done | `pod-hostprobe`: a JSON report with a published schema (GitHub #35) |
| [T-108](podvm.md) | P1 | M | M7 | feature | done | `pod-confine`: Landlock, a seccomp deny filter, no_new_privs and rlimits from one profile (GitHub #35) |
| [T-109](podvm.md) | P2 | S | M7 | research | done | Research: the hold of each connect of a payload, from the `podnet-netns` of podnet, for podvm (GitHub #35, #36) |
| [T-110](relay.md) | P1 | M | M2 | feature | done | `pod-session`: the held link to a server that is not a podssh relay (GitHub #35) |
| [T-111](relay.md) | P2 | M | M2 | feature | done | `pod-relay`: a lease header, Access headers from files on each WebSocket road, a heartbeat that a relay offers (GitHub #35) |
| [T-112](transport.md) | P1 | S | M1 | feature | done | `pod-services`: the party of each service as a filter, and the effective set as JSON (GitHub #35) |
| [T-113](adapters.md) | P1 | L | M3 | feature | open | `pod-cloudflare`: the connector of the fleet, part 1: remote config, readiness, drain, revoked token, Access JWT, colos (GitHub #35) |
| [T-114](adapters.md) | P2 | L | M3 | feature | open | `pod-cloudflare`: the connector of the fleet, part 2: several tunnels, pools, a Workers runtime ingress, VPC allow list, rate and meter, post-quantum (GitHub #35) |
| [T-115](adapters.md) | P2 | L | M3 | feature | open | `pod-warp`: the rate of `quic+warp`, team enrolment with a service token, a Mesh node in user space, posture (GitHub #35) |
| [T-116](adapters.md) | P2 | M | M3 | measurement | open | The live and bench workflows of the tunnel with a test account (GitHub #35) |
| [T-117](roads.md) | P2 | M | M4 | feature | done | `pod-egress`: the Access TCP client as a local listener (GitHub #35) |
| [T-118](foundation.md) | P2 | M | M5 | chore | open | Supply chain: an SBOM for each release and a planted advisory that fails `deny.yml` (GitHub #35) |
| [T-119](podvm.md) | P3 | L | M7 | feature | open | `pod-netlab`: the CI matrix of restricted hosts (GitHub #35) |
| [T-120](relay.md) | P2 | M | M2 | docs | done | The wire documents of the layer, the reverse dialect and the role's extensions, with test vectors (GitHub #35) |
| [T-121](relay.md) | P2 | M | M2 | feature | open | `pod-relay`: renew a pair (PodUtils/podnet#413) |
| [T-122](relay.md) | P2 | S | M2 | feature | done | `pod-relay`: a health memory of the relay hosts (PodUtils/podnet#413) |
| [T-123](relay.md) | P2 | S | M2 | feature | done | `pod-relay`: the session budget from the pool document (PodUtils/podnet#413) |
| [T-124](relay.md) | P2 | M | M2 | feature | open | `pod-relay`: failover on the reverse road (PodUtils/podnet#413) |
| [T-125](transport.md) | P2 | S | M1 | feature | done | `pod-dns`: one kept connection for each DoH server (PodUtils/podnet#413) |
| [T-126](transport.md) | P3 | S | M1 | feature | done | `pod-dns`: a pin table that the caller can replace (PodUtils/podnet#413) |
| [T-127](transport.md) | P3 | S | M1 | feature | done | `pod-services`: the file host of PyPI (PodUtils/podnet#413) |
| [T-128](podvm.md) | P1 | S | M6 | defect | done | `pod-hostprobe`: `waitid` and `ppoll` read the kernel layouts of a 64-bit target on a 32-bit target |
| [T-129](roads.md) | P1 | S | M4 | defect | done | `pod-gsr`: the tests over `AF_UNIX` do not build on Windows |
| [T-130](transport.md) | P2 | M | M1 | feature | done | `pod-services`: the public Wisp servers, a kind `wisp-public` (PodUtils/podssh#175) |
| [T-131](roads.md) | P1 | M | M4 | defect | partial | `pod-gsr`: the handshake tests crash on Windows ARM64 |
| [T-132](podvm.md) | P1 | S | M6 | defect | done | `pod-hostprobe`: the id calls are the 16-bit forms on x86 and arm |
| [T-133](transport.md) | P3 | M | M1 | feature | done | `pod-services`: the public proxy lists and nodes, the kinds `proxy-list` and `proxy-node` (PodUtils/podssh#177) |
| [T-134](podvm.md) | P1 | S | M6 | defect | done | `pod-hostprobe`, `pod-enter`: the open flags are the x86 values on arm, aarch64 and powerpc |
| [T-135](transport.md) | P3 | S | M1 | feature | done | `pod-services`: Pinggy's SSH inside TLS, its host key and its facts (PodUtils/podssh#178) |
| [T-136](podvm.md) | P2 | S | M6 | chore | done | Port of PodUtils/podvm@T-1646 into `pod-enter`: the library path of the interposer |
| [T-137](podvm.md) | P3 | S | M6 | chore | done | `pod-enter`: the notes of podvm's PodUtils/podvm@T-1649 and PodUtils/podvm@T-1650 (PodUtils/podvm#220) |
| [T-138](podvm.md) | P3 | M | M6 | chore | done | `pod-guest`: the run of a real guest in CI |
| [T-139](podvm.md) | P1 | M | M6 | defect | done | `pod-enter`: classify and stage a payload over 128 MiB with bounded memory (PodUtils/podvm#222) |
| [T-140](podvm.md) | P1 | S | M6 | defect | done | `pod-oci`: the test of the host name fails where Rust and OCI say the same word |
| [T-141](podvm.md) | P1 | S | M6 | defect | done | `pod-extract`: port podvm's fix of the whiteout escape and its tests; remake the patch on podvm's main |
| [T-142](podvm.md) | P3 | S | M6 | measurement | done | `pod-oci`: a live pull from a public registry |
| [T-143](foundation.md) | P1 | S | M5 | defect | done | `plants.yml`: four plants are stale and two miss |
| [T-144](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: the volume pairs in the maps table; the workdir and the first program through a guest-to-host resolver (PodUtils/podvm#224) |
| [T-145](podvm.md) | P2 | S | M6 | feature | done | `pod-hostprobe`: `Statfs::f_flags` (PodUtils/podvm#224) |
| [T-146](fleet.md) | P2 | L | M8 | research | open | `podrunner`: run GitHub CI and other CI on any machine (the plan, GitHub #47) |
| [T-147](podvm.md) | P3 | S | M5 | chore | done | `pod-services`: podvm took `pod-oci`: the SOURCES block of podvm reads the take |
| [T-148](podvm.md) | P2 | S | M6 | defect | done | `pod-hostprobe`: `fstatat` has no fallback to `statx` (loongarch64 before Linux 6.11) |
| [T-149](podvm.md) | P3 | S | M6 | defect | done | `pod-enter`: three tests fail under qemu-user only |
| [T-150](relay.md) | P3 | S | M2 | feature | done | `pod-relay`: a handler target for the relay node (PodUtils/podnet#413) |
| [T-151](transport.md) | P2 | M | M1 | feature | open | `pod-services`: the watch scripts of podssh and podnet that the watches replace leave them |
| [T-152](transport.md) | P3 | M | M1 | feature | done | `pod-services-watch`: `proxy-banner` speaks no VLESS over XHTTP |
| [T-153](transport.md) | P2 | S | M1 | feature | done | `pod-services`: the services `serveo` and `ssh-j` (PodUtils/podssh#182) |
| [T-154](foundation.md) | P2 | S | M5 | defect | done | Timed tests under an emulator: one bound of the test kit and a sweep |
| [T-155](podvm.md) | P3 | S | M6 | feature | done | `pod-enter`: the refusal of a missing `-w` names its volume; the reserved guest paths and the bound of pairs in `Maps::new` (PodUtils/podvm#226) |
| [T-156](transport.md) | P2 | S | M1 | feature | done | `pod-services`: the service `croc` (PodUtils/podssh#183) |
| [T-157](transport.md) | P2 | S | M1 | defect | done | `pod-services`: four public Trojan nodes fail the live check |
| [T-158](transport.md) | P2 | S | M1 | defect | done | `pod-services`: the watch of `croc` upgrades with no relay, and the bridge refuses it |
| [T-159](relay.md) | P2 | S | M2 | defect | done | podnet: two QUIC connections on one WARP socket share one waker of the full send queue |
| [T-160](fleet.md) | P2 | S | M8 | feature | done | `pod-broker`: a listener bound to one job, with no token in the unit (PodUtils/podvm#227) |
| [T-161](fleet.md) | P3 | M | M8 | feature | done | `pod-broker`: send the name to an upstream that takes names only (PodUtils/podvm#227) |
| [T-162](podvm.md) | P2 | M | M8 | feature | done | `pod-supervise`: kill the tree, a wall timeout, rusage and the count of residual processes (PodUtils/podvm#227) |
| [T-163](fleet.md) | P2 | M | M8 | feature | done | Schemas and types: job offer, unit capability, run report and public report (PodUtils/podvm#227) |
| [T-164](transport.md) | P3 | S | M8 | feature | done | `pod-services`: the Actions control-plane hosts and the pin of `actions/runner`, with watches (PodUtils/podvm#227) |
| [T-165](transport.md) | P3 | M | M8 | feature | done | `pod-tls`: mutual TLS with pinned keys (PodUtils/podvm#227) |
| [T-166](podvm.md) | P2 | L | M1 | feature | done | `pod-hold`: the hold of each connect of a payload, from podnet's `podnet-netns` (PodUtils/podnet#422) |
| [T-167](relay.md) | P2 | S | M2 | defect | done | `pod-session`: a link meets its cap under qemu-user in `a_session_moves_before_each_cap` |
| [T-168](upkeep.md) | P3 | S | M5 | defect | done | Tests that bind a Unix socket under the temporary directory fail when its path is long |
| [T-169](podvm.md) | P2 | M | M1 | feature | done | `pod-hold`: the dial state of a held `connect` of the seccomp hold, from podnet's `connect.rs` |
| [T-170](podvm.md) | P2 | M | M1 | feature | done | `pod-hold`: the netns hold of a SYN (dial first, then accept or RST), from podnet's netns router |
| [T-171](transport.md) | P2 | S | M1 | feature | done | `pod-services`: the services `localhost-run`, `localtunnel` and `bore` (PodUtils/podssh#186) |
| [T-172](transport.md) | P3 | S | M2 | feature | done | `pod-session`: `Rewound::new`, a public constructor (PodUtils/podssh#186) |
| [T-173](podvm.md) | P2 | M | M6 | feature | done | Fuzz targets of four parsers of untrusted input: `pod-oci` (two), `pod-extract`, `pod-enter` (PodUtils/podvm#241) |
| [T-174](transport.md) | P3 | S | M1 | feature | done | `pod-services`: a public Trojan node of the lists that passes the live check |
| [T-175](podvm.md) | P1 | S | M6 | defect | done | `pod-supervise`: private modes for the table, the logs and each container directory (PodUtils/podvm#244) |
| [T-176](podvm.md) | P1 | M | M6 | feature | done | `pod-enter`: resource limits and `no_new_privs` in the child before the exec (PodUtils/podvm#245) |
| [T-177](fleet.md) | P2 | S | M8 | defect | done | One rule for the version field of each schema of `schemas/`: the log line and the broker policy |
| [T-178](fleet.md) | P2 | S | M8 | defect | done | `pod-job`: the `policy` of an offer is a `broker-policy.v1` policy |
| [T-179](fleet.md) | P2 | M | M7 | feature | done | `pod-incus`: a client of the incus REST API (the owner's name, 2026-11-11) |
| [T-180](fleet.md) | P3 | M | M8 | feature | open | `pod-mask`: the confidential execution of pmask as a crate (the owner's name, 2026-11-11) |
| [T-181](transport.md) | P3 | S | M1 | feature | done | `pod-services`: the host key of `ssh-j` as a fact (podssh's message, 2026-11-11) |
| [T-182](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: `lib_dirs` takes `/usr/local/lib` and the image's loader configuration (PodUtils/podvm#247) |
| [T-183](fleet.md) | P2 | S | M8 | defect | done | `pod-broker`: a raw byte that is not visible ASCII in a path is read as Latin-1 |
| [T-184](relay.md) | P3 | S | M1 | defect | done | `pod-wormhole`: the words of a mailbox can end with a space |
| [T-185](transport.md) | P3 | S | M1 | feature | done | `pod-services`: the host key of `localhost-run` as a fact (podssh's message, 2026-11-11) |
| [T-186](transport.md) | P3 | S | M1 | feature | done | `pod-services`: the service `sandhole`, the demo of Sandhole (podssh's message, 2026-11-11) |
| [T-187](transport.md) | P3 | S | M1 | feature | done | `pod-services`: the kind `bare-node` and the node `openbare-xyz` (podssh's message, 2026-11-11) |
| [T-188](relay.md) | P2 | S | M2 | measurement | done | `pod-netstack`: Reno and CUBIC of smoltcp 0.14 grow by one segment for each round trip on a link that gives one ACK for each round trip |
| [T-189](transport.md) | P3 | S | M1 | feature | open | `pod-proxy`: a TCP congestion controller on request for each dialed socket, read back (PodUtils/podnet#437) |
| [T-190](podvm.md) | P3 | M | M6 | feature | open | `pod-oci`: one large blob as parallel ranges, kept only by the digest of the whole blob (PodUtils/podnet#437) |
| [T-191](fleet.md) | P2 | M | M8 | feature | open | `pod-broker`: a listener that takes a plain request in origin form and opens verified TLS to its `Host` (PodUtils/podnet#437) |
| [T-192](foundation.md) | P3 | M | M1 | feature | done | `pod-core`: one replace of a private file with a durable commit and three outcomes (PodUtils/podnet#437) |
| [T-193](foundation.md) | P3 | S | M1 | feature | open | `pod-core`: a bounded tail of a log that starts at a line (PodUtils/podnet#437) |
| [T-194](fleet.md) | P2 | S | M8 | feature | open | `pod-broker`: a hash of the policy in the load answer, the list answer and each audit line (PodUtils/podnet#437) |
| [T-195](foundation.md) | P2 | S | M1 | defect | done | `pod-core`: two threads that store one private file at once share one temporary name |
| [T-196](fleet.md) | P2 | S | M8 | defect | done | `pod-broker`: `bind_unix` leaves a window with the mode of the umask (PodUtils/podnet#444) |
| [T-197](relay.md) | P3 | S | M2 | measurement | open | `pod-netstack`: the reactor gives one ACK for the segments that one poll takes |
| [T-198](transport.md) | P3 | S | M1 | feature | done | `pod-services`: the WebSocket of `openbare-xyz` fails (podssh's messages, 2026-11-11) |
| [T-199](upkeep.md) | P3 | S | M5 | chore | open | `pod-e2e`: snow on the line of `chacha20poly1305` 0.11 |
| [T-200](transport.md) | P3 | S | M1 | feature | open | `pod-services`: a public Bare node whose WebSocket passes (PodUtils/podssh@T-740) |
| [T-201](podvm.md) | P3 | M | M1 | feature | done | `pod-hold`: the veth wire of the netns hold when the namespace has no `/dev/net/tun` (PodUtils/podnet#446) |
| [T-202](podvm.md) | P3 | S | M1 | measurement | done | `pod-supervise`: a payload that kills its launcher leaves a `Dead` record with no count of 0 (podrunner's T-063) |
| [T-203](transport.md) | P3 | S | M1 | feature | done | `pod-services`: the TCP relay of ZeroTier (PodUtils/podssh#190) |
| [T-204](relay.md) | P1 | S | M2 | defect | done | `pod-session`: `a_session_moves_while_both_ends_send_at_full_speed` lost its link one time in a run of the workspace's tests |
| [T-205](podvm.md) | P2 | S | M1 | defect | done | `pod-supervise`, `pod-enter`: a payload outlives its launcher; no code sets `PR_SET_PDEATHSIG` |
| [T-206](podvm.md) | P2 | M | M6 | feature | done | `pod-guest`: the module set of a guest kernel from its modloop (PodUtils/podvm#260) |
| [T-207](podvm.md) | P3 | L | M6 | feature | partial | `pod-netlab`: the network lab of podvm's guest (PodUtils/podvm#260, issue 178) |
| [T-208](podvm.md) | P1 | S | M6 | defect | done | `pod-extract`: a root directory entry with an empty name refuses its layer (PodUtils/podvm#261) |
| [T-209](podvm.md) | P2 | S | M7 | feature | done | `pod-confine`: the Landlock scopes (signals, abstract Unix sockets) and UDP stay open to a confined payload |
| [T-210](upkeep.md) | P2 | S | M5 | chore | done | A plant whose file changed goes stale, and only `plants.yml` finds it |
| [T-211](transport.md) | P2 | S | M1 | feature | done | `pod-services`: gcr.io, mirror.gcr.io and the NIC modules of podvm's guest (PodUtils/podvm#263) |
| [T-212](relay.md) | P2 | M | M2 | chore | open | `pod-relay`: the lines for the user as events, and the words of podssh's commands as the caller's |
| [T-213](podvm.md) | P2 | M | M7 | defect | done | `pod-confine`: under a TCP list or a closed UDP, a payload still makes sockets that Landlock and the filter do not see |
| [T-214](relay.md) | P2 | L | M2 | feature | open | `pod-wormhole`, `pod-transit`: the file transfer of magic-wormhole (PodUtils/podnet#450) |
| [T-215](relay.md) | P3 | M | M2 | feature | open | `pod-wormhole`: the mailbox server (PodUtils/podnet#450) |
| [T-216](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: `a_descriptor_passed_onto_its_own_number_reaches_the_payload` failed one time in a run of the workspace's tests |
| [T-217](roads.md) | P2 | M | M4 | research | blocked | Research: the base of `pod-git`, a git server in Rust with no installed git (PodUtils/podnet#453) |
| [T-218](roads.md) | P2 | L | M4 | feature | blocked | `pod-git`: upload-pack (v0, v1, v2) and the pack writer (PodUtils/podnet#453) |
| [T-219](roads.md) | P2 | L | M4 | feature | blocked | `pod-git`: receive-pack, the policy and the hook (PodUtils/podnet#453) |
| [T-220](roads.md) | P2 | M | M4 | feature | blocked | `pod-git`: stateless smart HTTP, the repository calls, the budgets and podnet's trial (PodUtils/podnet#453) |
| [T-221](podvm.md) | P2 | S | M7 | defect | done | `pod-confine`: a payload that runs as root keeps its capabilities, and reads the environment of its unconfined ancestors past the Landlock domain |
| [T-222](relay.md) | P1 | M | M2 | feature | done | `pod-netstack`: any IP, a TCP listener and a UDP socket on any address, and the checksums of a link device (PodUtils/podnet#454) |
| [T-223](relay.md) | P3 | S | M2 | defect | done | `pod-netstack`: a SYN sent again can reach a newer listen socket of the pool of a listener |
| [T-224](transport.md) | P2 | M | M1 | feature | done | `pod-services`: the facts of an SSH forward relay, and a reader of its banner across chunks (PodUtils/podnet#455) |
| [T-225](transport.md) | P1 | M | M1 | feature | done | `pod-services-watch`: a watch that reads the banner of each SSH forward relay and holds its URL rule |
| [T-226](fleet.md) | P2 | S | M8 | feature | done | `pod-job`: the time to the first step, the job images and the exit reason `limit` in a report (podrunner's T-075) |
| [T-227](podvm.md) | P1 | M | M6 | defect | done | `pod-enter`: a rule of `Plan.confine` misses a path that the child mounts after the compile (PodUtils/podvm#267) |
| [T-228](relay.md) | P2 | S | M2 | chore | done | `pod-relay`: the live tests of the relay client in `live.yml` |
| [T-229](relay.md) | P2 | M | M2 | defect | done | `pod-relay`: a test of the crate for each of six plants of podssh whose tests stay in podssh |
| [T-230](relay.md) | P1 | S | M2 | defect | done | `pod-netstack`: a listener frees its listen sockets, its port and its address at its close and at its drop (PodUtils/podnet#457) |
| [T-231](relay.md) | P1 | S | M2 | defect | done | `pod-netstack`: a dropped or closed stream sends its queued bytes, then the FIN, and frees its socket (PodUtils/podnet#457) |
| [T-232](relay.md) | P1 | M | M2 | defect | done | `pod-netstack`: a burst of SYNs to one port gets no RST: a listener adds a listen socket for each SYN (PodUtils/podnet#457) |
| [T-233](transport.md) | P2 | S | M1 | feature | done | `pod-services`: the registry mcr.microsoft.com of podvm's profile playwright-chromium (PodUtils/podvm#269) |
| [T-234](relay.md) | P2 | M | M2 | feature | done | `pod-relay`: a relay host as an IPv6 address in brackets, and plain `ws://` to a loopback relay on the forward road |
| [T-240](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: `release_tmpfs` leaves a busy tmpfs mounted and its directory in the store |
| [T-241](podvm.md) | P3 | M | M7 | feature | open | `pod-confine`: the permissions and the quiet flags of Landlock ABI 11 and 12 |
| [T-242](fleet.md) | P2 | S | M8 | chore | done | Docs: the names of the renames of 2026-11-12 (`pods`, `podstat`, `podforge`) and the stale text of `pod-git` and of the podrunner plan (GitHub #78) |
| [T-243](upkeep.md) | P3 | S | M5 | chore | done | Dependabot of 2026-11-12: trufflehog 3.99.8, toml 1.2.1, and foreign-types 0.5.0 declined (GitHub #79, #80, #81) |
| [T-244](transport.md) | P2 | S | M1 | feature | done | `pod-services`: the public TCP relays of Tox on port 443, with the key of each node and a watch of the list (PodUtils/podssh#196) |
| [T-245](relay.md) | P2 | S | M2 | defect | done | `pod-ws`, `pod-relay`: the `Host` of an HTTPS request to an IPv6 relay on port 443 has no brackets |
| [T-246](relay.md) | P3 | S | M2 | defect | done | `pod-relay`: two relay hosts can have one name of a cache file |
| [T-250](podvm.md) | P2 | S | M6 | defect | done | `pod-supervise`: the test of a payload that kills its launcher raced the launcher's word of the start |
| [T-251](fleet.md) | P3 | L | M8 | feature | done | `pod-actions-expr` and `pod-actions-workflow`: the expressions and the workflow files of GitHub Actions, for podrunner's local mode (GitHub #84) |
| [T-252](transport.md) | P3 | S | M1 | chore | done | podnet's change of `src/doctor.rs` for the lanes of A-C-10 (PodUtils/podnet#462) |
| [T-253](transport.md) | P2 | S | M1 | feature | done | `pod-services`: a watch of the relay contract that `pod-relay` implements (PodUtils/podnet#463) |
| [T-254](transport.md) | P2 | S | M1 | feature | done | `pod-services`: the npm archive of workerd for podvm's profile workerd-test (PodUtils/podvm#274) |
| [T-255](transport.md) | P2 | S | M1 | feature | done | `pod-services`: the release archive of wasmtime for podvm's profile wasmtime-wasi (PodUtils/podvm#275) |
| [T-256](transport.md) | P2 | S | M1 | feature | done | `pod-services`: the public wss:// peers of Yggdrasil on port 443 (PodUtils/podssh#203) |
| [T-257](relay.md) | P2 | S | M2 | feature | done | `pod-netstack`: UDP counters for a datagram lost at a slow app, at a full queue or buffer, and over the size that the stack carries (PodUtils/podnet#464) |
| [T-258](relay.md) | P2 | S | M2 | defect | done | `pod-netstack`: a UDP send over what the stack carries is `Ok` and lost; the IPv4 fragmentation of smoltcp as a feature (PodUtils/podnet#464) |
| [T-259](relay.md) | P1 | S | M2 | defect | done | `pod-netstack`: the reactor loses a datagram that comes while the channel to the app is full (PodUtils/podnet#464) |
| [T-260](transport.md) | P2 | S | M1 | feature | done | `pod-services`: the public bootstrap nodes of HyperDHT (PodUtils/podssh#204) |
| [T-261](relay.md) | P2 | M | M2 | feature | done | `pod-wormhole`: a meeting point of the pairing over public MQTT brokers on 443 (PodUtils/podssh#205) |
| [T-262](podvm.md) | P2 | S | M7 | defect | done | `pod-confine`: a TCP list is refused on a target with `socketcall(2)` (PodUtils/podvm#276) |
| [T-263](relay.md) | P3 | S | M2 | defect | done | `pod-wormhole`: no workflow runs the tests against magic-wormhole's own mailbox server and Python library |
| [T-266](podvm.md) | P1 | S | M6 | defect | done | `pod-guest`: the provision writes its image with `qemu-img convert`; `qemu-img commit` takes no output file (PodUtils/podvm#277) |
| [T-267](transport.md) | P2 | M | M1 | feature | done | `pod-services-watch`: `forward-url` proves the URL of the tunnel with a request through it |
| [T-271](transport.md) | P2 | S | M1 | chore | done | `pod-services`: the VLESS node `node-xhttp-78-17-39-129` leaves (PodUtils/podssh#207) |
| [T-272](transport.md) | P2 | S | M1 | defect | done | `pod-services-watch`: `forward-url` tries keyboard-interactive, which Serveo's anonymous tunnel takes |
| [T-276](transport.md) | P2 | S | M1 | feature | done | `pod-services`: the public Syncthing relays on port 443, with their device IDs (PodUtils/podssh#209) |
| [T-277](relay.md) | P2 | S | M2 | feature | done | `pod-relay`: the runs of a code meet at the MQTT brokers after the mailboxes (PodUtils/podssh#210) |
| [T-278](transport.md) | P3 | S | M1 | feature | done | `pod-identity`: a display form of a fingerprint: base32 in five groups with a checksum of 4 bytes (PodUtils/podnet#479) |
| [T-279](relay.md) | P3 | S | M2 | feature | done | `pod-session`: the resume window and the single use of a resume token as settings (PodUtils/podnet#479) |
| [T-280](fleet.md) | P3 | M | M8 | measurement | open | `pod-actions-expr` and `pod-actions-workflow` against GitHub: a live run of the conformance vectors |
| [T-290](relay.md) | P3 | M | M2 | feature | open | `pod-relay`: the resumable layer and the end-to-end channel as a feature, so that a plain client builds without them |
| [T-300](relay.md) | P3 | L | M2 | feature | done | `pod-link`: the stream multiplexer with credit flow control, the carriers and the ARQ, as a shared crate (PodUtils/podnet#479) |
| [T-301](relay.md) | P2 | M | M2 | feature | done | `pod-e2e`: the handshake hash and an exporter, and the record layer (PodUtils/podnet#479) |
| [T-302](roads.md) | P3 | M | M4 | feature | open | `pod-egress`: the accept side of the SIP004 (Shadowsocks AEAD) and Trojan codecs (PodUtils/podnet#479) |
| [T-303](relay.md) | P3 | S | M2 | chore | done | `pod-relay`: research: the relay contract and an exchange of NAT traversal candidates between two peers (PodUtils/podnet#479) |
| [T-304](transport.md) | P2 | S | M1 | feature | done | `pod-tls`: a verifier that pins an Ed25519 identity of the peer (PodUtils/podnet#479) |
| [T-305](transport.md) | P3 | S | M1 | feature | done | `pod-dns`: a reader of TXT and CNAME answers with EDNS0 and the TC bit, for DNS carriers (PodUtils/podnet#479) |
| [T-306](upkeep.md) | P1 | S | M5 | chore | done | `pod-services`: six podvm files of its block changed after `2be31b2` (`upstream.yml` red since 2026-11-10) |
| [T-307](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `0edd703` is red: a test of `pod-guest` with no Linux gate, the TCP-list tests on targets with `socketcall(2)`, a bound of 1 s under riscv64 |
| [T-308](upkeep.md) | P1 | S | M5 | chore | done | `pod-core` and `pod-relay`: three podssh files of their blocks changed (`upstream.yml` at `c553207`) |
| [T-309](fleet.md) | P2 | S | M8 | feature | done | `pod-actions-workflow`: a `Run` that owns its workflow (podrunner's ask) |
| [T-310](relay.md) | P2 | L | M2 | feature | done | `pod-link`: a selective-repeat ARQ for a carrier that loses frames, with a test at 3 % loss (PodUtils/podnet#480) |
| [T-311](relay.md) | P3 | M | M2 | feature | done | `pod-link`: a test of a link over a resumable session of `pod-session` across the loss of its carrier (PodUtils/podnet#480) |
| [T-312](foundation.md) | P2 | S | M0 | defect | open | `pod-todo`: a code fence that is not closed in a file of the record is an error by name |
| [T-320](podvm.md) | P1 | S | M6 | defect | done | `pod-extract`: a correct plain-tar layer is refused: the hash stops at the end marker (PodUtils/podvm#281) |
| [T-321](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: `libc_beside` misses the aarch64 glibc of a Debian image: the search is depth-first from the end (PodUtils/podvm#282) |
| [T-322](fleet.md) | P2 | S | M8 | feature | done | `pod-actions-expr`: a public view of the parts of a `Template` (podrunner's ask) |
| [T-323](upkeep.md) | P1 | S | M5 | defect | done | `services.yml` at `613058c` is red: Serveo's banner names its console, a text watch of shiftr names an endpoint, no RDAP for `.me`, and openbare.xyz in 66 days |
| [T-324](upkeep.md) | P2 | M | M5 | defect | done | `pod-services-watch`: no offline test checks the arguments of each watch of the data |
| [T-325](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `613058c` is red: the stage of a socket does not fit on macOS, and four bounds under riscv64 are not scaled |
| [T-326](podvm.md) | P1 | L | M6 | feature | done | `pod-relay`: the trial of the blocking facade in podvm, for PodUtils/podvm@T-1678 (PodUtils/podvm#283) |
| [T-327](relay.md) | P1 | M | M5 | defect | done | `pod-relay`: podnet's `relay connect` hangs on a runner with a direct egress after its take (PodUtils/podnet#502) |
| [T-328](podvm.md) | P2 | S | M6 | research | done | GNU `tar -xz -C DIR` fails with "Cannot open" right after `mkdir -p DIR` in a podvm unit (podrunner's note) |
| [T-329](transport.md) | P2 | S | M1 | feature | done | `pod-services`: the services `smee-io` and `hostc` (PodUtils/podssh#213) |
| [T-330](podvm.md) | P2 | M | M6 | feature | open | `pod-relay`: podvm's members that make, ask about and stop a pair, in place of the curl of its drives |
| [T-335](adapters.md) | P1 | M | M3 | feature | done | `pod-warp`: podnet's stack of `ip.rs` onto `pod-netstack` (congestion control, TCP burst, link counters, the check of the data path) |
| [T-336](adapters.md) | P1 | M | M3 | feature | done | `pod-warp`: the relay leg and the race of the direct path and the relay, with the leg file |
| [T-337](adapters.md) | P1 | L | M3 | feature | done | `pod-warp`: MASQUE over HTTP/3, the WireGuard leg and the carried device |
| [T-338](adapters.md) | P1 | L | M3 | feature | done | `pod-warp`: the proxy, the forward, nc and the L4 door, with loopback tests |
| [T-339](adapters.md) | P1 | L | M3 | feature | done | `pod-warp`: the live session as a value, TUN and routes, the live step in `live.yml`, and the adoption trials of podnet and podssh |
| [T-345](podvm.md) | P3 | M | M6 | feature | open | `pod-netlab`: the probe program of the guest, which measures each probe of issue 178 |
| [T-346](podvm.md) | P3 | M | M6 | feature | open | `pod-netlab`: the world's services (`world.py`) over `pod-dns` and `pod-proxy` |
| [T-347](podvm.md) | P3 | M | M6 | feature | open | `pod-netlab`: each offline scenario on a real kernel as root, with the planted flush |
| [T-348](podvm.md) | P3 | M | M6 | feature | open | `pod-netlab`: the VPN and the live scenarios of issue 178 (12 of 39) |
| [T-349](podvm.md) | P3 | L | M7 | feature | open | `pod-netlab`: a lab on a user-space stack, and a lab with more than one guest |
| [T-350](transport.md) | P1 | M | M5 | defect | done | `pod-dns`: the daily DoH test to the public resolvers fails on Quad9's connect from a runner; CoreDNS on the loopback takes its place |
| [T-351](upkeep.md) | P1 | M | M5 | defect | partial | `services.yml`: a host that gives no answer to one runner fails the daily run |
| [T-352](upkeep.md) | P2 | S | M5 | chore | done | `live.yml` runs each week, and no step of `ci.yml` reaches a host of another party |
| [T-353](podvm.md) | P2 | M | M5 | feature | done | `pod-oci`: a pull from the CNCF distribution registry on the loopback; the live pull from ECR Public each week |
| [T-354](relay.md) | P2 | S | M5 | chore | done | `pod-wormhole`, `pod-relay`: magic-wormhole's mailbox server and transit relay from a hashed requirements file, on each push |
| [T-355](upkeep.md) | P2 | M | M5 | chore | done | The downloads of each job come from a cache, and the tools from their release binaries |
| [T-356](transport.md) | P3 | M | M5 | feature | open | `pod-services-watch`: `forward-url` against sish and sandhole on the loopback |
| [T-357](roads.md) | P3 | S | M5 | feature | open | `pod-gsr`: gs-netcat as the other end, through the stand-in of the relay |
| [T-358](transport.md) | P3 | S | M5 | feature | done | `pod-proxy`: the STUN client against coturn on the loopback |
| [T-359](adapters.md) | P2 | M | M3 | feature | open | `pod-warp`: the stand-ins of each push and one live run each week |
| [T-360](adapters.md) | P2 | M | M3 | feature | open | `pod-cloudflare`: a stand-in edge of each push and one quick tunnel each week |
| [T-361](roads.md) | P3 | M | M4 | feature | open | `pod-relay`: its end-to-end tests against the self-hosted relay of `pod-relay-serve`, then against workerd |
| [T-370](transport.md) | P2 | S | M1 | feature | done | `pod-proxy`: MESSAGE-INTEGRITY, FINGERPRINT and the long-term key in `stun`, for TURN (PodUtils/podssh#214) |
| [T-371](upkeep.md) | P2 | M | M5 | defect | open | `pod-services-watch`: the DNS watches, `stun-binding` and the TLS of the HTTP client give no class "no answer" |
| [T-372](transport.md) | P2 | S | M1 | feature | done | `pod-services`: `github-ssh` names SSH over port 443 (GitHub #95) |
| [T-373](transport.md) | P2 | S | M1 | feature | done | `pod-services`: Sandhole's remote port as a fact, and `Relay::remote_port` (GitHub #97) |
| [T-374](transport.md) | P1 | S | M1 | defect | done | `pod-services`: Serveo's tunnels are under `serveousercontent.com`; the anonymous login (GitHub #98) |
| [T-375](transport.md) | P3 | S | M1 | feature | done | `pod-services`: `tuns-sh`, the hosted SSH tunnel of pico.sh, as data (GitHub #99) |
| [T-376](transport.md) | P3 | S | M1 | feature | done | `pod-services`: QSocket's relay and Portal's public relays as candidates, with their measured limits (GitHub #96) |
| [T-377](transport.md) | P2 | L | M1 | feature | done | `pod-turn`: a TURN client (RFC 8656) over UDP and TLS, on the STUN codec moved out of `pod-proxy` (GitHub #100) |
| [T-378](transport.md) | P2 | L | M1 | feature | done | `pod-devtunnel`: a client of Microsoft Dev Tunnels: the management API and the relay (GitHub #94) |
| [T-380](transport.md) | P2 | M | M1 | feature | done | `pod-turn`: the client against coturn on the loopback, over UDP and TLS |
| [T-381](transport.md) | P3 | M | M1 | feature | done | `pod-turn`: the options of RFC 8489 and RFC 8656 that the client does not use |
| [T-385](transport.md) | P3 | S | M1 | defect | done | `pod-ws`: a client upgrade checks the subprotocol of the answer |
| [T-386](transport.md) | P2 | S | M1 | measurement | open | `pod-devtunnel`: the live run against the service with the owner's own token |
| [T-387](transport.md) | P2 | S | M1 | release | done | `pod-devtunnel`: the name on crates.io before the release |
| [T-390](relay.md) | P2 | S | M2 | feature | done | `pod-identity`: a limit of entries for `Allowlist`, and a line in the display form (PodUtils/podnet#512 A11) |
| [T-391](relay.md) | P2 | S | M2 | feature | done | `pod-session`: a typed cause in `End::GaveUp` (PodUtils/podnet#512 A12) |
| [T-392](relay.md) | P3 | S | M2 | research | done | `pod-session`: the single use of the resume secret as a setting (PodUtils/podnet#512 A13) |
| [T-393](adapters.md) | P2 | S | M3 | feature | done | `pod-netstack`: the TCP timeout, the keepalive and no Nagle of each socket as settings, for `WarpNet` (podnet issue 125, podssh) |
| [T-394](adapters.md) | P1 | M | M3 | feature | done | `pod-warp`: the streams of a `WarpNet` fail at once when its session closes, and a close by the caller (podnet issues 125, 112, 185) |
| [T-395](adapters.md) | P2 | S | M3 | defect | done | `pod-warp`: a UDP datagram of `WarpNet` to a family that the device lacks is refused (podnet issue 112) |
| [T-396](transport.md) | P2 | M | M2 | feature | done | `pod-link`: a TCP carrier with TLS 1.3 that pins the Ed25519 key of the peer, and its accept side (PodUtils/podnet#513) |
| [T-403](transport.md) | P3 | M | M1 | feature | done | `pod-turn`: the SHA-256 credentials against a TURN server of another party |
| [T-406](adapters.md) | P1 | M | M3 | feature | done | `pod-warp`: the L4 door of `--l4` and its proxy, after HTTP/3 |
| [T-407](transport.md) | P2 | S | M3 | chore | open | `pod-proxy`: fuzz targets of the server face of a proxy |
| [T-409](adapters.md) | P2 | S | M3 | feature | open | `pod-warp`: HTTP/3 on a socket of the system takes the UDP socket of noq (GSO, GRO) |
| [T-410](adapters.md) | P2 | S | M3 | feature | open | `pod-warp`: the L4 door reads the device record again on a new key, and tries the other door |
| [T-412](adapters.md) | P1 | L | M3 | feature | done | `pod-warp`: the adoption trial of podnet (its src/warp on the crate) |
| [T-413](adapters.md) | P2 | L | M3 | feature | done | `pod-warp`: the adoption trial of podssh (crates/podssh-warp retires onto the crate) |
| [T-416](transport.md) | P2 | M | M1 | feature | done | `pod-services`: the kind `file-host` and four public file hosts, for PodUtils/podssh@T-738 (PodUtils/podssh#220) |
| [T-417](relay.md) | P2 | S | M2 | feature | done | `pod-wormhole`: a board of retained messages over `mqtt::Point`, for PodUtils/podssh@T-738 (PodUtils/podssh#220) |
| [T-418](transport.md) | P2 | S | M1 | docs | done | Tell podssh the terms of the file hosts that the catalog records (PodUtils/podssh#220) |
| [T-419](transport.md) | P3 | S | M1 | feature | open | `pod-services`: the facts of the file hosts that podcrates did not read, from podssh's first live run |
| [T-420](relay.md) | P2 | M | M2 | feature | done | `pod-link`: the WebSocket carrier with its server half (PodUtils/podnet#515) |
| [T-421](relay.md) | P2 | M | M2 | feature | done | `pod-link`: the HTTP/2 carrier, one bidirectional POST (PodUtils/podnet#515) |
| [T-422](relay.md) | P2 | L | M2 | feature | done | `pod-link`: the HTTP/1.1 long-poll carrier, and the SSE and chunked-stream carrier (PodUtils/podnet#515) |
| [T-423](relay.md) | P2 | M | M2 | feature | done | `pod-link`: the QUIC carrier (PodUtils/podnet#515) |
| [T-424](relay.md) | P2 | L | M2 | feature | done | `pod-link`: the UDP carrier with KCP (PodUtils/podnet#515) |
| [T-425](fleet.md) | P2 | M | M8 | chore | done | podswarm: record each ask of #107 and each file of the spec of #108 as entries, when the index of #107 is complete |
| [T-430](fleet.md) | P2 | L | M8 | feature | open | `pod-proc`: a spawner with keepers, the containment rungs, a fence and the tree kill on each target (GitHub #113) |
| [T-431](fleet.md) | P3 | M | M8 | feature | open | `pod-proc`: the exec takeover of a new process (`PTRACE_SEIZE`, the stop at the exec, the stub) (GitHub #113) |
| [T-432](fleet.md) | P2 | M | M8 | feature | open | `pod-tty`: the guard of the caller's terminal (raw mode, size, restore, escape line) on Unix and Windows (GitHub #111) |
| [T-433](fleet.md) | P2 | L | M8 | feature | open | `pod-fuse`: a FUSE server with no libfuse, with the write opcodes, `READDIRPLUS` and invalidation (GitHub #110) |
| [T-434](fleet.md) | P3 | L | M8 | feature | open | `pod-cas`: a BLAKE3 content store with resume, placement, sweep and tree manifests (GitHub #109) |
| [T-435](fleet.md) | P3 | L | M8 | feature | open | `pod-view`: a live view of a directory (records, a frame codec, an ordered write-back log) (GitHub #114) |
| [T-436](fleet.md) | P3 | L | M8 | feature | open | `pod-attest`: the check of an SEV-SNP report and the expected measurement of a guest set (GitHub #115) |
| [T-437](fleet.md) | P3 | L | M8 | feature | open | `pod-ssh`: an SSH client library on `russh` (host key policy, auth chain, exec channel) (GitHub #112) |
| [T-438](fleet.md) | P2 | S | M8 | release | done | The names `pod-proc`, `pod-tty`, `pod-fuse`, `pod-cas`, `pod-view`, `pod-attest` and `pod-ssh` on crates.io (GitHub #1) |
| [T-439](transport.md) | P3 | M | M1 | feature | done | `pod-ws`: a module `serve` with an accept loop, stage deadlines and caps for each address (GitHub #116) |
| [T-440](transport.md) | P3 | S | M8 | feature | open | `pod-tls`: an enrolment mode of the client verifier of `peer` that admits any Ed25519 key and reports it (GitHub #117) |
| [T-441](transport.md) | P2 | S | M8 | feature | open | `pod-proxy`: `ChildIo::spawn_args` with no shell, a stderr pipe and a wait future (GitHub #120) |
| [T-442](relay.md) | P2 | M | M8 | feature | open | `pod-link`: a first stream whose frames go before the data of the others, and a change of the windows on a live link (GitHub #88) |
| [T-443](podvm.md) | P2 | M | M8 | feature | open | `pod-hostprobe`: a map from the findings to capabilities, and a cache across runs keyed by the kernel, the boot and the probe binary (GitHub #82) |
| [T-444](podvm.md) | P2 | M | M6 | feature | open | `pod-hostprobe`: the probe rows that `PROBES` lacks (user and PID namespace, cgroup2 delegation, FUSE in a user namespace, and more) (GitHub #82) |
| [T-445](podvm.md) | P3 | M | M8 | feature | open | `pod-hold`: the marker, the calls that fail with `ENOSYS`, and the reads of a path and an argv of a stopped task (GitHub #121) |
| [T-446](podvm.md) | P3 | M | M8 | feature | open | `pod-hold`: a plan that the child applies before `execve` (`PreExec` and `Program::with_plan`) (GitHub #121) |
| [T-447](podvm.md) | P3 | M | M7 | feature | open | `pod-guest`: a Linux flavour of the plan (kernel and initramfs, one virtio-serial socket, one raw disk, mem-lock) and an SNP variant (GitHub #122) |
| [T-448](podvm.md) | P3 | S | M6 | docs | done | `pod-enter`: the text of `fuse.rs` says that `mount(2)` of FUSE fails in a user namespace; it works since Linux 4.18 (GitHub #123) |
| [T-449](fleet.md) | P2 | S | M8 | feature | open | `pod-job`: `LimitMode::Polled`, a limit that a keeper measures and enforces by a kill (GitHub #118) |
| [T-450](foundation.md) | P2 | S | M8 | feature | open | `pod-core`: `Stage::Task` for a failure of a task that a tool runs for its user (GitHub #119) |
| [T-470](adapters.md) | P3 | S | M3 | feature | open | `pod-warp`: a change of the settings of a `Warp` keeps the state of its doors and legs |
| [T-475](adapters.md) | P3 | S | M3 | feature | done | `pod-warp`: the rules `port:N=WAY` and `tcp:HOST:PORT=WAY` in the reader of the rules (PodUtils/podnet#518) |
| [T-476](relay.md) | P2 | M | M2 | feature | done | `pod-relay`: the invariants 6 to 10 of the HTTP road, client and server, with a test of lost acknowledgements (PodUtils/podssh#221) |
| [T-477](relay.md) | P1 | S | M2 | defect | done | `pod-relay`: the serial form of the HTTP road deadlocks when the bytes down block the bytes up (PodUtils/podssh#222) |
| [T-478](relay.md) | P3 | S | M2 | defect | done | `pod-relay`: the client of the HTTP road never sends `close`, so a caller that drops its stream leaves the session at the role |
| [T-480](adapters.md) | P2 | S | M3 | feature | done | `pod-warp`: the API sends a team's token with a registration and names the base that answered |
| [T-481](adapters.md) | P2 | M | M3 | feature | open | `pod-warp`: a session to a connect-ip server of the user's own over HTTP/3 (RFC 9484) |
| [T-482](relay.md) | P2 | S | M2 | defect | open | `pod-netstack`: a stream dropped before its handshake ends finishes the handshake later |
| [T-485](podvm.md) | P2 | S | M6 | feature | done | `pod-hostprobe`: a reader of the report beside its writer, so that `podvm run` reads its probe cache (PodUtils/podvm#291) |
| [T-486](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: an overlay root in the namespace rung, the image read-only under a tmpfs upper layer (PodUtils/podvm#294) |
| [T-488](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `613058c` fails to compile on Windows: `reverse_plain.rs` of `pod-relay` binds a Unix socket with no `cfg(unix)` |
| [T-489](transport.md) | P2 | S | M1 | feature | done | `pod-devtunnel`: a client with no user token, for a tunnel with anonymous access or with a connect token |
| [T-490](transport.md) | P3 | L | M8 | feature | open | `pod-tls`: the server half of ECH, a ClientHello in the shape of a browser, and the measure of the handshake (GitHub #130, deferred) |
| [T-491](podvm.md) | P2 | S | M6 | feature | done | `pod-enter`: a fresh proc on the `/proc` of the image in the namespace rung (PodUtils/podvm#296) |
| [T-492](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: an entry that joins the mount namespace of a running payload, for exec (PodUtils/podvm#297) |
| [T-493](relay.md) | P2 | M | M2 | feature | done | `pod-link`: the DNS simplex carrier (PodUtils/podnet#521) |
| [T-494](relay.md) | P2 | M | M2 | feature | done | `pod-link`: the object-storage (S3) simplex carrier (PodUtils/podnet#521) |
| [T-495](relay.md) | P2 | M | M2 | feature | done | `pod-link`: the HTTP poll simplex carrier (PodUtils/podnet#521) |
| [T-496](relay.md) | P2 | L | M2 | feature | open | `pod-link`: the DNS stream carrier with a pipelined window of queries (PodUtils/podnet#521) |
| [T-497](relay.md) | P2 | M | M2 | feature | done | `pod-link`: the ICMP echo carrier (PodUtils/podnet#521) |
| [T-498](relay.md) | P2 | M | M2 | feature | open | `pod-link`: a WireGuard peer as a carrier, over `pod-wg` (PodUtils/podnet#521) |
| [T-499](relay.md) | P2 | L | M2 | feature | open | `pod-link`: NAT traversal with a fall back to the relay (PodUtils/podnet#521) |
| [T-500](relay.md) | P2 | M | M2 | feature | done | `pod-link`: one session over an up carrier and a down carrier (PodUtils/podnet#521) |
| [T-501](transport.md) | P2 | M | M1 | feature | done | `pod-turn`: the TCP relay of RFC 6062 (PodUtils/podnet#521) |
| [T-502](transport.md) | P3 | M | M1 | feature | done | `pod-testkit`: a headscale harness for the tests of a Tailscale node (PodUtils/podnet#521) |
| [T-503](podvm.md) | P3 | S | M6 | defect | done | `pod-netlab`: three fixes of the knob flags: an empty `--udp`, the range of a number, the words of a flag (PodUtils/podvm#298) |
| [T-504](podvm.md) | P2 | S | M6 | feature | done | `pod-enter`: a bind of the host's `/dev/pts` on the `/dev/pts` of the image in the namespace rung (PodUtils/podvm#296) |
| [T-505](fleet.md) | P1 | S | M8 | feature | done | `pod-job`: the actor classes `agent` and `bot` in `job-offer.v1` (PodUtils/podrunner#80) |
| [T-506](relay.md) | P2 | S | M2 | feature | done | `pod-link`: the ws carrier with the rules of podnet's WebSocket carrier: a subprotocol, a text message as a protocol error, a Ping each 20 s with a Pong within 10 s (PodUtils/podnet#515) |
| [T-507](upkeep.md) | P1 | S | M5 | defect | done | The tests of `pod-services-watch` fail on Windows: a reset loses the bytes of a stand-in, and a runner with no `SystemRoot` has no Winsock |
| [T-508](adapters.md) | P1 | S | M3 | defect | done | `pod-warp`: QUIC over the datagrams of a session reaches no IPv4 peer: an IPv4-mapped destination leaves as an IPv6 packet (PodUtils/podnet#524) |
| [T-510](relay.md) | P2 | S | M2 | chore | done | `pod-e2e`: a fuzz target of the opener of the records |
| [T-514](relay.md) | P3 | L | M2 | feature | open | `pod-link`: a stream-aware ARQ, in which `arq-timeout` closes one stream and the link lives (PodUtils/podnet#468) |
| [T-515](relay.md) | P2 | M | M2 | feature | open | `pod-link`: a congestion window for the ARQ on a shared path (UDP, WireGuard, NAT traversal) |
| [T-516](relay.md) | P2 | S | M2 | chore | done | `pod-link`: a fuzz target of the datagrams of the ARQ |
| [T-517](relay.md) | P3 | S | M2 | feature | done | `pod-link`: a cap of the bytes that the sessions of a poll listener hold |
| [T-518](relay.md) | P3 | S | M2 | chore | done | `pod-link`: a fuzz target of the HTTP/1.1 of the poll carriers |
| [T-520](relay.md) | P2 | S | M2 | feature | done | `pod-link`: the default of the congestion window of KCP against podnet's gate of 20 % loss (PodUtils/podnet#515) |
| [T-521](relay.md) | P2 | S | M2 | chore | done | `pod-link`: a fuzz target of the datagrams of the udp carrier (the input of KCP) |
| [T-525](relay.md) | P3 | S | M2 | feature | done | `pod-link`: the bytes of a poll listener outside `max_bytes` (the pipes of each session, the connections after their handshake) |
| [T-526](relay.md) | P3 | S | M2 | chore | done | `pod-link`: the arithmetic of the crate `kcp` wraps by design: no overflow checks for it, and the fix kept as a patch |
| [T-527](fleet.md) | P1 | S | M8 | feature | done | `pod-job`: the CPU time and the peak of resident memory of a job in `run-report.v1` (githome's G-06, #83) |
| [T-528](transport.md) | P2 | M | M1 | defect | done | `pod-services`: three of the four file hosts fail live from GitHub: the download URL of tmpfiles.org, the upload form of litterbox, the busy answer of 0x0.st (PodUtils/podssh#230) |
| [T-529](transport.md) | P2 | S | M1 | defect | done | `pod-services`: the result of the first live round trip of the file hosts; the text of litterbox's 412 |
| [T-531](relay.md) | P2 | S | M2 | chore | done | `pod-netstack`: tests of a far end that closed first and of the packets held while the queue out is full (PodUtils/podssh#231) |
| [T-532](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `d8c8ae6` is red on riscv64: the bounds of the tests of `pod-warp` are not scaled |
| [T-533](upkeep.md) | P2 | S | M5 | chore | done | `scripts/agent/check-macos.sh`: a local check of the build for macOS, as `check-windows.sh` does for Windows |
| [T-534](upkeep.md) | P1 | S | M5 | defect | done | `ci.yml` at `3d6bbf0` is red: the registry of `pod-oci`'s test took a port that a parallel test held |
| [T-535](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `72632b2` is red on riscv64 and armv7: the bounds of the tests of `pod-link` are not scaled under an emulator |
| [T-536](upkeep.md) | P2 | S | M5 | defect | done | `pod-oci`: the test of the distribution registry with a bearer token fails at random: the registry refuses the connection |
| [T-537](upkeep.md) | P2 | S | M5 | defect | done | `services.yml` at `4c2d17c` is red: the tox node `node-3091c6be` gives no TCP relay |
| [T-538](upkeep.md) | P3 | S | M5 | docs | done | The rule of attribution of a comment on GitHub: the documents of podcrates and the practice of its sessions differ |
| [T-539](transport.md) | P2 | M | M3 | feature | done | `pod-term`: a line discipline that follows a termios state, for the tty of `podssh serve` with no /dev/ptmx (PodUtils/podssh#232) |
| [T-540](transport.md) | P3 | S | M3 | chore | done | `pod-term`: a test of `termios::Tty` against a pty of the kernel, where one opens |
| [T-541](relay.md) | P1 | S | M2 | defect | done | `pod-link`: the dns and icmp carriers stop at the wrap of the sequence of the ARQ: `dgram_tls` never calls `rekeyed` (PodUtils/podnet#540) |
| [T-542](relay.md) | P2 | S | M2 | feature | done | `pod-link`: one typed marker for "the peer refused the key of this end" on each carrier (PodUtils/podnet#533) |
| [T-543](relay.md) | P2 | S | M2 | defect | done | `pod-link`: the dns carrier and the TC bit: each answer keeps to the size of its query, and a cut answer does not stall the link (PodUtils/podnet#533) |
| [T-544](podvm.md) | P2 | S | M1 | feature | done | `pod-hold`: a seccomp rule that refuses a raw socket and an ICMP socket, with an opt-in (PodUtils/podnet#538) |
| [T-545](relay.md) | P1 | S | M2 | feature | done | `pod-wormhole`: `Wormhole::derive_key`, magic-wormhole's derived key, for the transit key of podnet's transfer (PodUtils/podnet#535) |
| [T-546](relay.md) | P2 | S | M2 | feature | done | `pod-wormhole`: the stand-in mailbox behind the feature `standin`, for the tests of a consumer (PodUtils/podnet#535) |
| [T-547](relay.md) | P2 | S | M2 | feature | done | `pod-wormhole`: the count of words of a new code in `Config`, as magic-wormhole's `--code-length` (PodUtils/podnet#535) |
| [T-548](relay.md) | P2 | S | M2 | feature | done | `pod-services`: magic-wormhole's TCP transit relay as a service of the kind `transit`, with the watch `transit-relay` (PodUtils/podnet#535) |
| [T-549](adapters.md) | P2 | S | M3 | feature | done | `pod-warp`: name the certificate that the front door showed when its key is not the pinned one (PodUtils/podssh#234) |
| [T-550](relay.md) | P3 | M | M2 | feature | done | `pod-wormhole`: Nostr's ephemeral events as a meeting point of the pairing by a code (PodUtils/podssh#235) |
| [T-551](relay.md) | P3 | M | M2 | feature | done | `pod-wormhole`: WebTorrent's trackers as a meeting point of the pairing by a code (PodUtils/podssh#235) |
| [T-552](transport.md) | P2 | S | M1 | feature | done | `pod-services`: the services `srv-us` and `tunnl-gg` of the kind `ssh-tunnel` (PodUtils/podssh#236) |
| [T-553](fleet.md) | P2 | S | M8 | feature | done | `pod-job`: the container route `engine` and the need `container_engine`, for a container engine inside the unit (PodUtils/podrunner#91) |
| [T-554](relay.md) | P3 | M | M2 | feature | done | `pod-wormhole`: an ntfy topic as a meeting point of the pairing where a proxy refuses the WebSocket upgrade (PodUtils/podssh#237) |
| [T-555](upkeep.md) | P1 | S | M5 | defect | done | `adoption.yml` at `7122cc7` is red for podssh: its test pins five tox relays, and T-537 left four |
| [T-556](transport.md) | P2 | S | M1 | feature | done | `pod-services`: serv00's public Piping Server as the third of the kind `piping` (PodUtils/podssh#238) |
| [T-557](relay.md) | P3 | S | M2 | defect | done | `pod-link`: the listener of the dns, icmp, udp and ws carriers gets no `KeyRefused` when the dialer refuses its key |
| [T-558](relay.md) | P2 | S | M6 | defect | done | `pod-hold`: the rule of raw sockets leaves `AF_PACKET` open |
| [T-559](relay.md) | P2 | M | M2 | feature | done | `pod-relay`: the client of the HTTP road's one-POST form (PodUtils/podssh#239) |
| [T-560](relay.md) | P3 | S | M2 | feature | done | `pod-relay`: the one-POST form of the HTTP road over HTTP/2 |
| [T-561](relay.md) | P1 | S | M2 | feature | done | `pod-wg`: the preshared key of a handshake (PodUtils/podnet#547) |
| [T-562](relay.md) | P2 | M | M2 | feature | done | `pod-wg`: a responder sans I/O for a list of peers (PodUtils/podnet#547) |
| [T-563](upkeep.md) | P1 | S | M5 | defect | done | `adoption.yml` at `b0533d0` is red for podssh: `Route::One` of `pod-relay` breaks a match of its role |
| [T-564](fleet.md) | P2 | M | M8 | feature | done | `pod-actions-store`: the actions by tag, a sorted lock of commits and digests, a store of tarballs and a git forge (PodUtils/podrunner#94) |
| [T-565](fleet.md) | P2 | M | M8 | feature | done | `pod-actions-results`: the ArtifactService of the results API and its blob routes, one store for each run (PodUtils/podrunner#95) |
| [T-566](fleet.md) | P3 | S | M8 | chore | done | `pod-actions-results`: a fuzz target of the input of a stranger |
| [T-567](podvm.md) | P2 | M | M6 | feature | done | `pod-rootfs`: the completion of a root of two layers, the lower layer read-only (PodUtils/podvm#326) |
| [T-568](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: a reason of `abi` carries its own verdict label, and a static object reads "names  in DT_NEEDED" (PodUtils/podvm#331) |
| [T-569](podvm.md) | P2 | S | M6 | defect | done | `pod-hostprobe`: `probe_dir_exec` names the filesystem on each `EACCES`, also on a mount that is not noexec (PodUtils/podvm#335) |
| [T-570](podvm.md) | P2 | S | M6 | defect | done | `pod-hostprobe`: the refusal of the machine tier runs its legs together (PodUtils/podvm#337) |
| [T-571](upkeep.md) | P1 | S | M5 | defect | done | `adoption.yml` at `e830136` is red for podnet: the field `preshared` of `pod_wg::Keys` |
| [T-572](fleet.md) | P2 | M | M8 | feature | done | `pod-actions-workflow`: the filters of `on:` (types, branches, tags, paths and their -ignore forms) (PodUtils/podrunner#97) |
| [T-573](podvm.md) | P1 | M | M6 | feature | done | `pod-supervise`: a foreground holder, so that a run that the caller waits for is Running (PodUtils/podvm#339) |
| [T-574](relay.md) | P2 | S | M6 | feature | done | `pod-hold`: a filter that refuses raw sockets and lets ping sockets reach the supervisor (PodUtils/podnet#550) |
| [T-575](transport.md) | P3 | S | M1 | docs | done | `pod-services`: the README names the scheme `tcp` of an endpoint (PodUtils/podnet#550) |
| [T-576](fleet.md) | P2 | L | M8 | feature | done | `pod-actions-workflow`: the calls of reusable workflows in `Run` (inputs, secrets, outputs, limits) (PodUtils/podrunner#98) |
| [T-577](fleet.md) | P3 | S | M8 | feature | done | `pod-actions-workflow`: the `workflows` filter of `workflow_run` |
| [T-578](fleet.md) | P3 | S | M8 | feature | done | `pod-actions-workflow`: a check of the keys and the filters of `on:`, as GitHub refuses a file |
| [T-579](relay.md) | P2 | S | M2 | defect | done | `pod-session`: a spare link that moved no byte backs off before the next (PodUtils/podssh#242) |
| [T-580](podvm.md) | P1 | S | M6 | defect | done | `pod-rootfs`: an image with no CA bundle gets the host bundle when `host_cas` is false (PodUtils/podvm#341) |
| [T-581](podvm.md) | P1 | S | M6 | defect | done | `pod-extract`: a file of mode 4755, 2755 or 6755 loses its setuid and setgid bits (PodUtils/podvm#342) |
| [T-582](podvm.md) | P2 | S | M6 | defect | done | `pod-supervise`: `start` keeps the end fields of the run before, and a `Dead` record keeps its pid (PodUtils/podvm#343) |
| [T-583](podvm.md) | P1 | M | M6 | defect | done | `pod-confine` and `pod-enter`: an `exec=` rule does not deny a program that the image's loader starts (PodUtils/podvm#344) |
| [T-584](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: a plan with two limits of one resource fails with `EPERM` (PodUtils/podvm#345) |
| [T-585](podvm.md) | P2 | S | M6 | defect | done | `pod-oci`: the grammar of an insecure registry host, and a platform list with no repeat and no attestation (PodUtils/podvm#346) |
| [T-586](podvm.md) | P3 | M | M6 | defect | partial | `pod-netlab`: the texts of a knob give the value as written, with its unit and range; the differences from sand-net (PodUtils/podvm#347) |
| [T-587](fleet.md) | P2 | M | M8 | feature | done | `pod-actions-store`: podrunner's additions since the import (image lines of the lock, checkouts, `HEAD`, images by tag) (PodUtils/podrunner#99) |
| [T-588](fleet.md) | P2 | M | M8 | feature | done | `pod-actions-results`: the CacheService and the replacement of an artifact on a rerun (PodUtils/podrunner#99) |
| [T-589](relay.md) | P2 | S | M2 | feature | done | `pod-netstack`: `bind_udp` with port 0 takes an ephemeral port (PodUtils/podnet#552) |
| [T-590](podvm.md) | P1 | M | M7 | feature | done | `pod-guest`: `fetch::store` resumes a download by Range, checks the size and the sha256, and has a ceiling for each entry (PodUtils/podvm#350, item 1) |
| [T-591](podvm.md) | P1 | M | M7 | feature | done | `pod-udf`: a new crate that reads UDF and gives the extent of a file in an ISO (PodUtils/podvm#350, item 2) |
| [T-592](podvm.md) | P1 | S | M7 | defect | done | `pod-guest`: the agent runs the command in a child `cmd /c`, writes a `WQREADY` marker, and has a keep-alive mode (PodUtils/podvm#350, item 3) |
| [T-593](podvm.md) | P1 | M | M7 | feature | done | `pod-guest`: the options of a plan: a NIC with `hostfwd`, virtio devices, CD-ROM and USB media, VNC, a serial channel, the Hyper-V flags (PodUtils/podvm#350, item 4) |
| [T-594](podvm.md) | P2 | M | M7 | feature | done | `pod-qga`: a new crate, a client of the QEMU Guest Agent over a Unix socket (PodUtils/podvm#350, item 5) |
| [T-595](podvm.md) | P2 | M | M7 | feature | done | `pod-guest`: the provision waits for a ready guest in place of a fixed sleep (PodUtils/podvm#350, item 6) |
| [T-596](podvm.md) | P3 | M | M7 | feature | done | `pod-guest`: a warm start from a saved state, with a fingerprint and a fallback to a cold boot (PodUtils/podvm#350, item 7) |
| [T-597](podvm.md) | P2 | S | M6 | defect | done | `pod-extract`: the umask of the process changes the modes of the tree, and the sidecar does not record it |
| [T-598](podvm.md) | P1 | S | M6 | defect | done | `pod-extract`: each directory has the mode of the image after the last layer, and a directory entry replaces a non-directory of an earlier layer (PodUtils/podvm#354) |
| [T-599](podvm.md) | P2 | S | M6 | defect | done | `pod-extract`: the `./` member of an archive is not counted as an entry that the crate could not make (PodUtils/podvm#352) |
| [T-600](fleet.md) | P3 | S | M8 | defect | done | `pod-actions-results`: an upload directory of a crashed run stays under `.pending` of the cache |
| [T-601](podvm.md) | P2 | S | M7 | chore | done | `pod-udf`: a test against images that a real mastering tool made |
| [T-602](podvm.md) | P2 | S | M7 | research | done | `pod-guest`: the next command of a guest in keep-alive mode reaches the agent through a mounted FAT mailbox |
| [T-603](podvm.md) | P2 | S | M7 | defect | done | `pod-guest`: the host removes a file of the FAT mailbox, and a poll of the outcome reads an old token as no result yet |
| [T-604](podvm.md) | P1 | S | M6 | defect | done | `pod-rootfs`: the completion of a tree whose `/etc` is closed (`0555`) fails as a user that is not root, after T-598 |
| [T-605](podvm.md) | P3 | S | M6 | defect | done | `pod-extract`: the sidecar does not record the mode that the kernel kept on a directory |
| [T-606](podvm.md) | P3 | S | M6 | defect | done | `pod-extract`: a second extraction over a closed tree fails on a directory with no owner read or under a closed parent that the layer does not name |
| [T-607](upkeep.md) | P1 | S | M5 | defect | done | the nightly run at `f6479c7` is red on `windows-11-arm`: the ARQ of a test of `pod-link` through a resolver gives up in 7 s |
| [T-608](upkeep.md) | P1 | S | M5 | defect | done | `upstream.yml` is red: the sources of `pod-warp`, `pod-netstack` and `pod-gsr` changed |
| [T-609](podvm.md) | P2 | S | M6 | defect | done | `pod-broker`: a 502 names the status of the upstream proxy or the dial error, and a 403 of `no-rule` names the half of the rule that failed (PodUtils/podvm#359) |
| [T-610](podvm.md) | P1 | S | M7 | feature | done | `pod-guest`: `Fat16::put` writes a long name of up to 32 characters with VFAT entries and an 8.3 alias (PodUtils/podvm#360) |
| [T-611](transport.md) | P2 | S | M1 | feature | done | `pod-services`: the host `software-download.microsoft.com` of the Windows evaluation media (PodUtils/podvm#361) |
| [T-612](relay.md) | P1 | S | M2 | defect | done | `pod-proxy`: the label of a unix proxy shows the user info of its URL (PodUtils/podnet#555) |
| [T-613](fleet.md) | P2 | S | M8 | feature | done | `pod-actions-store` and `pod-actions-results`: podrunner's changes after `872b43f` (T-139, T-149, T-154 of podrunner) |
| [T-614](upkeep.md) | P3 | S | M5 | chore | done | CI: a job that runs as root the tests that start a worker of uid 1000 |
| [T-615](podvm.md) | P3 | S | M6 | defect | done | `pod-extract`: `open_tree` and the removal hold one descriptor for each level of depth |
| [T-616](podvm.md) | P2 | S | M6 | defect | done | `pod-supervise`: the thread of the foreground hold blocks the shutdown signals |
| [T-617](podvm.md) | P3 | M | M7 | feature | blocked | `pod-guest`: an NTFS and hive writer for an offline setup of a Windows guest |
| [T-618](podvm.md) | P3 | S | M6 | defect | done | `pod-hostprobe`: the signal calls on mips and mips64 |
| [T-619](podvm.md) | P3 | S | M6 | defect | done | `pod-hostprobe`: the open flags and the errno numbers of mips and sparc |
| [T-620](podvm.md) | P3 | S | M7 | chore | done | `pod-udf`: a live test against a Windows ISO by Range requests |
| [T-621](upkeep.md) | P2 | S | M5 | defect | done | `pod-warp`: the test `a_close_by_the_caller_fails_the_flows_of_the_session` fails at times with a refused connection to the edge stand-in |
| [T-622](podvm.md) | P1 | S | M7 | defect | done | `pod-guest`: the provision stops the emulator on each error after the spawn (PodUtils/podvm#370) |
| [T-623](relay.md) | P2 | S | M2 | chore | done | `pod-link`: the S3 carrier against a real S3-compatible server |
| [T-624](relay.md) | P2 | S | M2 | defect | done | `pod-warp`: after a key that is not the pinned one, the client tries each door of the new record and names the mismatch |
| [T-625](podvm.md) | P3 | S | M6 | chore | done | `pod-hostprobe`: the test of the report runs the probes in a child that libtest refuses |
| [T-626](podvm.md) | P3 | M | M7 | chore | open | `pod-udf`: the metadata partition of UDF 2.50 against an image of a real tool |
| [T-627](relay.md) | P3 | S | M2 | feature | done | `pod-link`: the stand-in of the S3 API behind the feature `s3-standin` (PodUtils/podnet#564) |
| [T-628](podvm.md) | P2 | S | M7 | defect | done | `pod-guest`: the warm restore gives the next command on a new mailbox medium after the load |
| [T-629](podvm.md) | P1 | S | M7 | defect | done | `pod-guest`: a plan with a boot medium gives the root disk no `bootindex`, so OVMF deletes the boot entry of the installed system |
| [T-630](podvm.md) | P1 | S | M7 | defect | done | `pod-guest`: the swap of a USB mailbox fails while Windows locks the medium |
| [T-631](transport.md) | P3 | M | M1 | chore | done | `pod-turn`: the check of a MESSAGE-INTEGRITY-SHA256 answer against a server of another party |
| [T-632](podvm.md) | P3 | S | M7 | chore | done | `pod-guest`: the QMP commands of the mailbox name the drive by `id`, not by the deprecated `device` |
| [T-633](podvm.md) | P1 | S | M7 | defect | done | `pod-guest`: the screen sign of the readiness fails on Validation OS, so the provision never types into a Windows guest |
| [T-634](relay.md) | P1 | S | M2 | defect | done | `pod-relay`: the run of a code fails over the Nostr relays alone, though `pod_wormhole::nostr` pairs (PodUtils/podssh#247) |
| [T-635](podvm.md) | P3 | S | M7 | feature | open | `pod-guest`: a setting of the bus of the root disk, so that a warm start runs on QEMU 8.2 |
| [T-636](roads.md) | P3 | S | M4 | chore | open | `pod-derp`: the tests of the DERP link against Tailscale's derper on the loopback in CI |
| [T-637](roads.md) | P3 | S | M4 | chore | open | `pod-acme`: a whole order against Pebble on the loopback in CI |
| [T-638](roads.md) | P3 | S | M4 | feature | open | `pod-opentunnel`: the stand-in of OpenTunnel behind the feature `standin` |
| [T-639](relay.md) | P2 | S | M2 | defect | done | `pod-link`: a closed half of a split session can end the listener with "the carrier of the link ended" in place of the lost half |
| [T-640](podvm.md) | P1 | S | M7 | defect | done | `pod-guest`: a cold boot of a Windows guest under KVM reaches no shutdown on one run of two, and a run that times out keeps no trace |
| [T-641](podvm.md) | P3 | S | M7 | defect | open | `pod-guest`: the installer tries its shutdown again, and `dos::run` keeps the evidence of a run that times out |
| [T-642](roads.md) | P3 | S | M4 | chore | open | `pod-egress`: the Python packages of `forwarder-live.yml` by a hashed lock |
| [T-643](relay.md) | P2 | S | M1 | defect | done | `pod-quic`: a way whose reads keep failing spins a core, and the drop of the endpoint hangs (PodUtils/podssh#253) |
| [T-644](podvm.md) | P3 | S | M6 | feature | open | `pod-enter`: a form of `run_ladder` that gives the caller the child before its wait (PodUtils/podvm#384) |
| [T-645](upkeep.md) | P1 | S | M5 | defect | done | `secrets.yml` is red on each push: three made-up URLs of `pod-broker` read as unknown |
| [T-646](upkeep.md) | P1 | S | M5 | defect | done | `adoption.yml`: the trial of `pod-egress` in podssh fails, as podssh's record cites the files that leave podssh |
| [T-647](podvm.md) | P2 | S | M6 | feature | done | `pod-services`: the host `api.ghcr.pkgforge.dev` of the static QEMU of podvm's store (PodUtils/podvm#389) |
| [T-648](podvm.md) | P2 | S | M6 | feature | done | `pod-hostprobe`: a leg that reports a delegated cgroup2 subtree with no root (PodUtils/podvm#390) |
| [T-649](podvm.md) | P3 | M | M6 | feature | open | `pod-guest`: a FAT image writer with directories, long names and a size from the content (PodUtils/podvm#386) |
| [T-650](podvm.md) | P2 | S | M7 | feature | done | `pod-qga`: `guest-get-osinfo` (PodUtils/podvm#393) |
| [T-651](podvm.md) | P2 | S | M6 | feature | done | `pod-services`: the aarch64 netboot of Alpine 3.22.6 and the static `qemu-system-aarch64` (PodUtils/podvm#394) |
| [T-652](roads.md) | P3 | S | M4 | feature | open | `pod-egress`: the stage of a failed TLS or upgrade on the roads of VLESS, VMess and Trojan |
| [T-668](upkeep.md) | P2 | S | M6 | feature | done | `pod-oci`: the token of the manifest for the parallel blob fetches of a pull (PodUtils/podvm#395) |
| [T-669](podvm.md) | P2 | S | M6 | feature | done | `pod-enter`: a UTS namespace and a host name on the namespace rung (PodUtils/podvm#403) |
| [T-670](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: the namespace rung through a user namespace, and its leg in `pod-hostprobe` (PodUtils/podvm#406) |
| [T-671](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: the join of a run that entered the namespace rung through a user namespace |
| [T-672](podvm.md) | P3 | S | M6 | feature | done | `pod-enter`: a `/proc` for the namespace rung through a user namespace |
| [T-673](roads.md) | P1 | S | M1 | defect | done | `pod-egress`: the features `vless`, `vmess`, `trojan` and `shadowsocks` are in no static probe |
| [T-676](podvm.md) | P2 | S | M6 | defect | done | `pod-hostprobe`: the KVM leg is a yes only for a device that runs a guest of the build's architecture (PodUtils/podvm#407) |
| [T-677](upkeep.md) | P1 | S | M5 | defect | done | `plants.yml` passes its limit of 60 minutes: the plants run in shards |
| [T-678](upkeep.md) | P1 | S | M5 | defect | done | three plants of `pod-extract` no longer catch: a second guard holds their check |
| [T-679](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `98017c3` is red on Windows: a test of `pod-actions-store` reads a removed variable by the wrong case |
| [T-680](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `98017c3` is red on macOS: a port that a socket holds with no listen does not refuse there |
| [T-681](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `98017c3` is red on windows-2025: a test of `pod-link` reads the answer of a POST before the rest of its body in the link |
| [T-682](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `98017c3` is red on riscv64 and ppc64le: the upper bound of the split form of `pod-relay` over HTTP/2 is not scaled under an emulator |
| [T-683](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `98017c3` is red on ppc64le: the kernel test of `pod-term` gives the numbers of `asm-generic` to a powerpc kernel |
| [T-684](upkeep.md) | P2 | S | M1 | defect | done | `services.yml` at `98017c3`: the Trojan node `node-trojan-149-28-130-108` ends the TLS handshake |
| [T-685](upkeep.md) | P2 | S | M1 | defect | done | `services.yml` at `98017c3`: both RDAP servers answer 403 for the `.xyz` names to the runner |
| [T-686](relay.md) | P1 | S | M2 | defect | done | `pod-relay`: a new link of the resumable layer rides the pooled HTTP/2 connection of the silent link it replaces (PodUtils/podssh#262) |
| [T-687](relay.md) | P2 | S | M2 | defect | done | `pod-ws`: a silent connection of the HTTP/2 pool takes the first link of each new session until its TCP fails |
| [T-688](podvm.md) | P2 | S | M6 | feature | done | `pod-enter`: the device nodes of the host on the namespace rung through a user namespace (PodUtils/podvm#414) |
| [T-689](upkeep.md) | P2 | S | M5 | defect | done | the plant `enter-userns-proc-no-remount` misses where the host's `/proc` has `nosuid`, `nodev` and `noexec` already |
| [T-691](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: the root directory and the memfd move clear of the numbers of the passed descriptors (PodUtils/podvm#422) |
| [T-692](fleet.md) | P1 | L | M8 | feature | partial | `pod-lab`: the hostile host classes as shared profiles, `podlab check` and `podlab run` (PodUtils/podrunner#180) |
| [T-693](fleet.md) | P2 | S | M8 | feature | partial | `pod-hostprobe`: the rows of the socket class (AF_INET6, connect, AF_UNIX, getsockname) |
| [T-694](fleet.md) | P2 | S | M8 | feature | open | `pod-hostprobe`: the rows of `TMPDIR` and of the inherited descriptors |
| [T-695](fleet.md) | P2 | S | M8 | feature | open | `pod-hostprobe`: the rows of the machine, the cgroup version and the `/proc` mount |
| [T-696](fleet.md) | P2 | S | M8 | feature | open | `pod-lab`: `bind-denied` refuses UDP bind and connect of AF_INET and AF_INET6 |
| [T-700](fleet.md) | P1 | L | M8 | feature | partial | `pod-manual`: one crate for the help and the manual of each command line of PodUtils (PodUtils/podnet#584) |
| [T-701](fleet.md) | P1 | M | M8 | feature | done | `pod-lab`: the host classes of podssh and podnet as profiles, with the lane of each project (PodUtils/podssh#268, PodUtils/podnet#585) |
| [T-702](fleet.md) | P1 | M | M8 | feature | partial | one POSIX installer for each project, hermetic, idempotent and fast, run in the labs (the ruling "Installer") |
| [T-703](fleet.md) | P1 | M | M8 | feature | partial | a mechanical check of the open issues and their comments against the record, for each project (the ruling "Issues") |
| [T-704](fleet.md) | P2 | S | M8 | feature | open | `podlab`: the usage errors of clap in the form of `pod_manual::error::fault` |
| [T-705](fleet.md) | P2 | S | M8 | feature | open | `check-strings.py`: the strings of Mach-O and PE binaries |
| [T-710](foundation.md) | P1 | S | M0 | chore | done | one watcher of the organization for each session: issues, pull requests and Actions runs (the ruling "Watcher") |
| [T-711](foundation.md) | P1 | S | M0 | chore | done | a message from outside the team: its own session verifies and confirms it; each other session checks the author (the ruling "Strangers") |
| [T-712](foundation.md) | P1 | S | M0 | chore | done | the watcher reports each comment that is new or edited (the owner's ask) |
| [T-713](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: the tests of `tests/userns.rs` race on `ETXTBSY` as a user with no root |
| [T-714](fleet.md) | P2 | S | M8 | feature | done | `pod-hostprobe`: the rows of the socket classes of podssh and podnet (bind alone, listen, UDP, raw and packet sockets, the loopback) |
| [T-715](fleet.md) | P2 | S | M8 | feature | done | `pod-hostprobe`: the rows of the file classes of podssh (absent paths, the terminal, the lines of the ids, `HOME`, read-only mounts) |
| [T-716](fleet.md) | P2 | M | M8 | feature | done | `pod-lab`: the labs of the network classes of podssh and podnet (podnet's hand-off) |
| [T-717](fleet.md) | P2 | S | M8 | feature | done | the installer core: a signature of the release assets, checked where `cosign` is there |
| [T-718](fleet.md) | P2 | S | M8 | feature | done | the installer core: the test on macOS and Windows |
| [T-723](fleet.md) | P1 | S | M8 | feature | done | `pod-todo`: a kind `reference` for an issue that holds no work (PodUtils/podvm#435) |
| [T-724](fleet.md) | P1 | S | M8 | defect | done | `issue-sync.yml` builds `pod-todo` under the caller's `.cargo/config.toml` (PodUtils/podvm#437) |
| [T-725](fleet.md) | P1 | M | M8 | defect | done | `pod-manual`: four gaps that podnet's take found, and false positives of `check-man.sh` and `check-strings.py` (PodUtils/podnet#589) |
| [T-726](fleet.md) | P2 | S | M8 | defect | done | `pod-manual`: the reader of clap gives no `Rule::Needs` (clap's `requires`) |
| [T-731](relay.md) | P1 | S | M2 | defect | done | `pod-transit`: `two_ends_meet_and_carry_one_mib_each_way` failed once in CI: the client paired with a node connection that the relay stub closed |
| [T-732](foundation.md) | P2 | S | M0 | defect | done | `pod-testkit`: a server of a test harness is up only when its own child listens on its port |
| [T-736](upkeep.md) | P2 | S | M5 | defect | done | the plant `enter-userns-dev-no-remount` misses where the host's `/dev` has `nosuid` and `noexec` already |
| [T-737](fleet.md) | P1 | S | M8 | feature | done | `podlab run --allow-connect PORT`: the way out to a proxy in `bind-denied` (PodUtils/podssh#278) |
| [T-738](podvm.md) | P1 | M | M6 | feature | done | `pod-enter`: bind the volumes of a plan on the namespace rung, also through a user namespace (PodUtils/podvm#440) |
| [T-739](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: a rule of the confinement on a guest path of a volume is checked in the image, not in the volume |
| [T-742](relay.md) | P1 | S | M2 | defect | done | `pod-link`: the unix carrier fails under Landlock: the move of its staged socket gives `EXDEV` (PodUtils/podnet#592) |
| [T-743](relay.md) | P1 | S | M2 | defect | done | `pod-hold`: the netns backend needs a UDP socket for its interface ioctls, which `udp-denied` refuses (PodUtils/podnet#592) |
| [T-744](podvm.md) | P2 | S | M6 | feature | done | `pod-hostprobe`: the row `chroot(/tmp) in unshare(NEWUSER+maps)`, the chroot of a driver with no root (PodUtils/podrunner#191) |
| [T-745](fleet.md) | P2 | M | M8 | feature | done | `pod-hostprobe`: the probe rows of the network classes (a CONNECT through the proxy, the CA of a handshake, a lookup, a direct connect, a ClientHello) |
| [T-746](fleet.md) | P2 | M | M8 | feature | done | `pod-lab`: a way out through the stand-in proxy of a proxy class, for the live lanes of the consumers |
| [T-747](fleet.md) | P3 | M | M8 | feature | done | `pod-lab`: the direct network classes on each address: an SNI filter by `nf_tables`, an IPv6 device with a default route |
| [T-750](podvm.md) | P2 | M | M6 | defect | done | `pod-enter`: on an overlay root with an upper directory, the working directory and the paths of the rules are checked in the lower layer alone |
| [T-751](fleet.md) | P3 | M | M8 | feature | done | `pod-hostprobe`: the rows of the network classes that send a packet out, behind a setting of the caller that is off by default |
| [T-755](podvm.md) | P3 | S | M6 | measurement | done | `pod-enter`: the opaque attribute that overlayfs reads on an overlay root in a user namespace is not measured |
| [T-756](fleet.md) | P3 | S | M8 | feature | done | `pod-manual`: the model has no rule "needs one of" for clap's `requires` of a group |
| [T-757](transport.md) | P2 | S | M1 | defect | done | `pod-term`: the tmux oracle of the calibration test fails at random with "server exited unexpectedly" |
| [T-758](podvm.md) | P1 | S | M6 | defect | done | `pod-hostprobe`: `chroot_usable` takes the row of the leg through a user namespace as the caller's chroot (PodUtils/podvm#443) |
| [T-759](fleet.md) | P1 | M | M8 | feature | done | `pod-lab`: the stand-in proxy of a network lab reaches a server of the command on the loopback of the lab, with the rules of its class (PodUtils/podssh#282) |
| [T-760](fleet.md) | P2 | S | M8 | defect | done | `pod-lab`: a network lab keeps the other proxy variables of the host (PodUtils/podssh#282) |
| [T-761](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `1739b5f` is red on each cross target: the lab test of `pod-lab` expects a seccomp lab to run where its filter cannot hold |
| [T-762](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `1739b5f` is red under qemu-user: the test of the rows of `pod-hostprobe` expects no value of a mount flag that the kernel did not fill |
| [T-763](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `1739b5f` is red on windows-2025: a test of `pod-link` writes a POST on TLS and reads the answer with no flush |
| [T-764](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `1739b5f` is red on windows-2025: the lower bound of a silence of `pod-link`'s split test does not allow the tick of the timer of Windows |
| [T-765](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `1739b5f` is red on macos-15-intel: a dial of `pod-proxy` to a freed port gets a reset, not a refusal |
| [T-766](upkeep.md) | P2 | S | M5 | defect | done | The nightly at `1739b5f` is red on riscv64: two time limits of tests that the emulation of QEMU outruns |
| [T-767](relay.md) | P1 | M | M2 | defect | done | `pod-session`: a resume that the client calls done, after which the session never moves (PodUtils/podssh#283) |
| [T-768](relay.md) | P2 | S | M2 | defect | open | `pod-session`: a spare waits 20 s, not 1 s to 3 s, when the client's writer is held by a full link |
| [T-773](fleet.md) | P2 | S | M8 | defect | done | the installer core: a tree copy with no pins stops on a host with cosign (PodUtils/podnet#597) |
| [T-774](relay.md) | P2 | S | M2 | docs | done | `pod-link`: a normative document of the wire, with the order of the checks and the rule of the timers, held to the code by a test |
| [T-775](relay.md) | P2 | S | M2 | chore | done | `pod-link`: a table of frames in bytes with the result of each, read by one test |
| [T-776](relay.md) | P2 | M | M2 | chore | done | `pod-link`: scripted cases of a link on a paused clock, and the table of the classes of defects |
| [T-777](relay.md) | P2 | S | M2 | measurement | done | `pod-link`: a committed measurement of the link: throughput, round trips, allocations for each frame and memory |
| [T-778](relay.md) | P3 | M | M2 | feature | done | `pod-link`: no allocation for each `DATA` frame, and fewer copies of each byte |
| [T-779](upkeep.md) | P3 | S | M5 | chore | done | `pod-identity`: one stack of curve25519 and of SHA-2: take `ed25519-dalek` 3 |
| [T-780](upkeep.md) | P2 | S | M5 | defect | open | A test reads the pipes of its child only after the child ends: a child that writes more than a pipe holds stops (`pod-term` calibration) |
| [T-781](upkeep.md) | P2 | S | M5 | chore | open | The findings of the study of zmux for the tests of podssh, podnet and podvm, by COORD issues |
| [T-786](podvm.md) | P1 | S | M6 | feature | done | `pod-enter`: the ids inside the user namespace of the namespace rung, so that a payload runs as the user of its image (PodUtils/podvm#447) |
| [T-787](podvm.md) | P1 | S | M6 | feature | done | `pod-enter`: the ids of the plan for a caller that makes the namespace rung with no user namespace (root) |
| [T-788](upkeep.md) | P2 | S | M5 | defect | done | The nightly at `f309b07` is red on ppc64le: a test of `pod-enter`'s `pass_clear` reads a closed number that another test thread can take |
| [T-789](upkeep.md) | P2 | S | M5 | defect | done | The nightly at `f309b07` is red on armv7: two tests of the MQTT board of `pod-wormhole` against the stand-in |
| [T-790](upkeep.md) | P2 | S | M5 | chore | done | `pod-services`: the Syncthing relay of the device DVWOU27 moved to 1.168.112.83 |
| [T-791](podvm.md) | P3 | S | M6 | feature | open | `pod-enter`: the ids of the plan for a host root (a change of ids with no user namespace) |
| [T-792](fleet.md) | P2 | S | M8 | feature | done | `pod-lab`: with a way out, the certificate file of the lab holds the roots that the host trusts for its way out (PodUtils/podssh#285) |
| [T-793](upkeep.md) | P1 | S | M5 | defect | done | `check-sources.py` reads a file that a part take names at the commit of the take of its dir: `pod-egress` shows 3 changes |
| [T-794](upkeep.md) | P1 | S | M5 | chore | done | `pod-manual`: podnet took the crate at `9217b0b`; the `taken` line is not in `SOURCES` |
| [T-795](upkeep.md) | P1 | S | M5 | chore | done | `pod-manual`: the text fixes of podssh in `data.rs` and `flags.rs` change no form that the crate took |
| [T-796](fleet.md) | P1 | S | M8 | defect | done | `pod-lab`: the stand-in and the way out ignore SIGPIPE, so that a client that resets does not end them (PodUtils/podvm#455) |
| [T-797](fleet.md) | P3 | S | M8 | defect | done | `pod-lab`: the certificate file of a way out on a host with no bundle, and an `SSL_CERT_FILE` that cannot be read (PodUtils/podvm#455) |
| [T-798](relay.md) | P3 | S | M2 | measurement | open | `pod-link`: the tcp carrier allocates about 3 times for each `DATA` frame |
| [T-799](relay.md) | P3 | M | M2 | feature | open | `pod-link`: two copies less of each byte: a read into the buffer of the decoder, and a writer queue of bytes |
| [T-800](podvm.md) | P2 | S | M6 | feature | done | `pod-services`: the host of the virtio-win guest tools, fedorapeople.org (PodUtils/podvm#456) |
| [T-801](relay.md) | P2 | M | M2 | feature | done | `pod-relay`: a link of the resumable layer over the HTTP road, where the way refuses the upgrade of a link (PodUtils/podssh#287) |
| [T-802](relay.md) | P2 | M | M2 | feature | done | `pod-natprobe`: a NAT probe (the mapping, the filtering and the port of RFC 5780) on the caller's datagrams (GitHub #212) |
| [T-803](relay.md) | P3 | M | M2 | feature | open | `pod-link`: an adaptive parity datagram for the ARQ, off on a clean link (GitHub #213) |
| [T-804](podvm.md) | P1 | S | M5 | defect | done | `pod-qga` has no `LICENSE` beside its manifest; a check of each crate that cargo packs (PodUtils/podvm#456) |
| [T-805](relay.md) | P2 | S | M2 | feature | done | `pod-relay`: a node that gets `409` for its own lost socket gives up on that route sooner than `rejoin`, and says so (PodUtils/podnet#604) |
| [T-806](podvm.md) | P1 | M | M6 | feature | done | `pod-enter`: a PID namespace with its own `/proc` on the namespace rung, which a join enters (PodUtils/podvm#457) |
| [T-807](fleet.md) | P2 | M | M5 | feature | done | `pod-manual`: four forms that podssh's manual needs before its text, help and JSON move to the crate (PodUtils/podssh#288) |
| [T-808](roads.md) | P2 | S | M4 | defect | done | `pod-iroh`: the fork of iroh-relay sends the name of the relay to a `socks5://` proxy (T-037) |
| [T-809](roads.md) | P3 | M | M4 | feature | open | `pod-iroh`: the relay dial of iroh takes a proxy URL, not the caller's dialer (T-037) |
| [T-810](roads.md) | P2 | M | M4 | chore | done | `pod-iroh`: the adoption trial of podssh (T-037) |
| [T-811](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: the init of a PID namespace keeps the descriptors of the caller, so `run -d` never returns (PodUtils/podvm#460) |
| [T-812](relay.md) | P2 | M | M2 | measurement | partial | `pod-relay`: a measurement by hand of the throughput of the hosted relays (the default host and its seeds) |
| [T-813](relay.md) | P3 | S | M2 | research | done | `pod-ws`: the speed of a relay path in two modes (75 and 330 MiB/s) that the dig study saw |
| [T-814](relay.md) | P3 | M | M2 | feature | partial | `pod-relay`: the bytes and the time of each session for each host, and an order by measured rate in shadow |
| [T-815](relay.md) | P3 | S | M2 | research | done | `pod-relay`: the budget of a session under a relay whose caps are larger than the default relay's |
| [T-816](upkeep.md) | P2 | S | M5 | docs | done | The dig study and the ingest study of 2026-11-16 as research documents, with their corrections |
| [T-817](upkeep.md) | P2 | S | M5 | chore | done | A call on references under GPL or AGPL: their designs, never their code |
| [T-818](relay.md) | P3 | L | M2 | feature | open | `pod-link`: forward error correction and a NACK backstop (TR-1, TR-2 of the ingest study) |
| [T-819](relay.md) | P3 | M | M2 | feature | partial | `pod-netstack`: a ladder of the path MTU, a clamp of the MSS, and a class for each flow (TR-3, TR-4 of the ingest study) |
| [T-820](relay.md) | P3 | L | M2 | feature | open | The datapath: GSO with a fate rule, rings for each worker, a pool of source ports, the offload of TUN, a table of MAC addresses in O(1) (DP-1 to DP-5 of the ingest study) |
| [T-821](relay.md) | P3 | L | M2 | feature | open | The wire: a keyed mask of the header of `pod-e2e`, cover traffic, a JA4 audit of the hello of `pod-tls`, an ML-KEM hybrid (WR-1 to WR-5 of the ingest study) |
| [T-822](transport.md) | P3 | L | M1 | feature | open | `pod-identity`: a threshold CA of the grants, an authorization of enrollment, a refresh of the shares (PK-1 to PK-7 of the ingest study) |
| [T-823](transport.md) | P3 | M | M1 | feature | partial | Routing: tokens in a proxy credential, sticky selection by HRW with tiers, a chain length, a quota that reserves before a write (RT-1 to RT-5 of the ingest study) |
| [T-824](foundation.md) | P3 | M | M0 | chore | done | Verification gates: no allocation in `pod-e2e`, bounded steps, no blocking call, exhaustive checksum equivalence, a record of results, test runs with each feature (VF-1 to VF-5 of the ingest study) |
| [T-825](transport.md) | P3 | M | M1 | feature | partial | `pod-proxy`: a plan of the dial by address family, with the families of both ends and a timeout for each attempt |
| [T-826](transport.md) | P3 | M | M1 | feature | partial | `pod-identity`: a rotation of the identity key with two slots and a retire step |
| [T-827](foundation.md) | P3 | S | M0 | feature | done | `pod-core`: a type for the text of a peer in a field of an error |
| [T-828](transport.md) | P3 | S | M1 | research | done | `pod-services`: the DIG relay, its measured limits and its framing, or a call that names it unfit |
| [T-829](relay.md) | P3 | S | M2 | chore | done | A COORD issue to podssh: the ideas of the dig study for the relay server (a ban after strikes, the PROXY header, a STUN responder, a sweep of liveness) |
| [T-830](fleet.md) | P3 | M | M8 | feature | open | Updates: a gate of health with a rollback, a check of loadability, a store of logs, scheduled updates, a floor of rollback in the feed (report 15 of the dig study, with T-104) |
| [T-831](foundation.md) | P3 | S | M0 | feature | done | `pod-core`: one table of the loopback addresses that a process takes, with a test that it can fail |
| [T-832](fleet.md) | P3 | L | M8 | research | blocked | The intake of the dig study for podswarm: NAT traversal, a DHT, gossip, sealed messages, content addressing, storage, sealed secrets |
| [T-833](fleet.md) | P3 | S | M8 | feature | done | `pod-control`: a test that the catalogue is the dispatch, tiers of surfaces, a budget of callbacks (reports 03, 11, 12 of the dig study, with T-103) |
| [T-834](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: a renewal reads the default relay's `400` for an unknown reverse path as an error, not as no renewal (PodUtils/podssh#294) |
| [T-835](relay.md) | P3 | S | M2 | measurement | done | `pod-relay`: the cost of a move of a session for a copy on the default relay |
| [T-836](relay.md) | P2 | S | M2 | feature | done | `pod-relay`: a route of a node to a Unix socket (PodUtils/podssh#295) |
| [T-837](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: a node ends a session whose local side still reads, at the first MiB that waits for it |
| [T-838](foundation.md) | P3 | M | M0 | chore | partial | Gates of a bounded step and of no blocking call in a hot path (VF-2, VF-3 of the ingest study) |
| [T-839](transport.md) | P2 | S | M1 | defect | done | `pod-services`: localhost.run's remote forward takes port 80, not 0 (PodUtils/podnet#607) |
| [T-840](transport.md) | P2 | S | M1 | chore | done | `pod-tls`: webpki-roots 1.0.12 and its date (PodUtils/podssh#297) |
| [T-841](transport.md) | P3 | S | M1 | chore | done | `pod-tls`: rsa 0.10, so that a consumer has one version of rsa (PodUtils/podssh#297) |
| [T-842](adapters.md) | P3 | S | M3 | defect | open | `pod-cloudflare`: a shutdown of a tunnel on the QUIC leg closes its connection before `shutdown` returns |
| [T-843](adapters.md) | P3 | S | M0 | chore | done | `static-probe`: its `main.rs` is at the limit of 500 lines |
| [T-844](relay.md) | P2 | S | M2 | feature | done | `pod-relay`: a route to a Unix socket on Windows (PodUtils/podssh#298) |
| [T-845](relay.md) | P2 | M | M2 | feature | done | `pod-relay` and `pod-session`: a relay's liveness offer, so a relay that sleeps between frames can sleep (PodUtils/podssh#300) |
| [T-846](podvm.md) | P2 | S | M6 | defect | done | `pod-rootfs`: the source fixup reads the URLs of comment lines, so it probes `help.ubuntu.com` (PodUtils/podvm#463) |
| [T-847](relay.md) | P2 | M | M2 | feature | done | `pod-ws`, `pod-relay` and `pod-egress`: headers of the caller for a host on each WebSocket road, for Cloudflare Access (PodUtils/podssh#302) |
| [T-848](relay.md) | P3 | S | M2 | feature | done | `pod-relay`: the headers of the caller on the fetches of `/relays.json` |
| [T-849](adapters.md) | P2 | S | M3 | chore | done | `pod-cloudflare`: the watches that podnet ran: the pin of cloudflared, the header oracle, the planted loop of Cap'n Proto |
| [T-850](adapters.md) | P3 | S | M0 | chore | done | `pod-core`: one clean text of a peer: the strip of escape sequences and the words of a TLS failure |
| [T-851](adapters.md) | P3 | S | M3 | chore | partial | `pod-cloudflare`: the pin of cloudflared moves to 2026.11.0 |
| [T-852](transport.md) | P3 | S | M1 | chore | open | The ignores of the unmaintained chrono and humantime (RUSTSEC-2026-0543, RUSTSEC-2026-0542) |
| [T-853](adapters.md) | P3 | S | M3 | chore | done | `pod-cloudflare`: two `Protocol` types, one of them with no user in the crate |
| [T-854](upkeep.md) | P2 | S | M1 | chore | done | `pod-services`: GitHub Actions has two more hosts (the watch of 2026-11-17) |
| [T-855](upkeep.md) | P3 | S | M1 | chore | done | `pod-services`: the node `node-trojan-167-88-61-175` fails the TLS handshake |
| [T-856](relay.md) | P3 | S | M4 | feature | done | The wire vectors of `tokens.json` through the relay role's tokens |
| [T-857](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: a copy of a tree refuses the device nodes of the fixups, so a run of root on `rundir` or `tmpfs` never stages (PodUtils/podvm#467) |
| [T-858](transport.md) | P1 | S | M1 | defect | done | `pod-tls`: `Trust::Default` does not read the CA file of the settings (PodUtils/podnet#608) |
| [T-859](fleet.md) | P2 | S | M5 | defect | done | `pod-actions-workflow`: the error of an unknown need gives the place of the job, not of the need (PodUtils/podrunner#214) |
| [T-860](relay.md) | P2 | S | M2 | defect | done | `pod-piping`: the probe of a node's upgrade sends no header of the caller (PodUtils/podssh#306) |
| [T-861](podvm.md) | P1 | S | M7 | defect | done | `pod-guest`: a mailbox run that times out before `WQREADY` tells nothing of the agent (PodUtils/podvm#468) |
| [T-862](upkeep.md) | P1 | S | M5 | defect | done | `pod-broker`: names mode still resolves each name on the host, so a host whose names resolve only through its proxy refuses each CONNECT (PodUtils/podrunner#215) |
| [T-863](fleet.md) | P2 | S | M0 | chore | done | `pod-manual`: the changes of podssh to the imported files before its take (port review) |
| [T-864](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: a new devpts instance and `/dev/ptmx` on the namespace rung, so that `openpty` works in a unit (PodUtils/podvm#469) |
| [T-865](relay.md) | P2 | S | M2 | feature | done | `pod-relay`: keep a relay member's `meet` from its `/relays.json` (PodUtils/podssh#307) |
| [T-866](fleet.md) | P2 | S | M0 | feature | done | `pod-lab`: a profile of the three limits together: no `AF_INET` bind, no network namespace, no write of another process's memory (PodUtils/podnet#649) |
| [T-867](fleet.md) | P2 | S | M0 | feature | done | `pod-manual`: a check of each example of the model against the consumer's parser (PodUtils/podnet#649) |
| [T-868](podvm.md) | P3 | S | M6 | chore | done | `pod-enter`: a test of the fallback where the kernel refuses the devpts instance of the unit |
| [T-869](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: `OpenError::lines` says the cause of a refusal twice (PodUtils/podssh#309) |
| [T-870](upkeep.md) | P2 | S | M0 | chore | done | CI: each crate builds alone with its default features |
| [T-871](roads.md) | P1 | S | M2 | defect | done | `pod-ws`: a shared HTTP/2 connection dies with the runtime that opened it (PodUtils/podssh#310) |
| [T-872](podvm.md) | P1 | S | M6 | defect | done | `pod-supervise`: the temp file of the table of containers keeps no lock, so a sweep of another process deletes it before its rename (PodUtils/podvm#568) |
| [T-873](podvm.md) | P1 | S | M6 | defect | done | `pod-hostprobe`: the probe file of `probe_dir_exec` has a name that two processes of two PID namespaces share (PodUtils/podvm#568) |
| [T-874](podvm.md) | P2 | S | M6 | defect | done | `pod-oci`: a credential helper gets `ServerURL` `https://HOST/v2/`, not the key of the configuration (PodUtils/podvm#568) |
| [T-875](podvm.md) | P2 | S | M6 | feature | done | `pod-supervise`: `run -d --rm` keeps the record and the tree after the end (PodUtils/podvm#568) |
| [T-876](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: a volume whose source a link cannot redirect between the check of the caller and the bind (PodUtils/podvm#568) |
| [T-877](foundation.md) | P1 | M | M0 | feature | done | `pod-core`: one advisory file lock for each system, in place of four copies in the consumers |
| [T-878](foundation.md) | P2 | S | M0 | feature | done | `pod-core`: one injectable clock, in place of the copies of podrunner and of three crates |
| [T-879](foundation.md) | P2 | M | M0 | feature | open | `pod-detach`: the detach of a command by a re-exec, from podnet, in place of podssh's near copy |
| [T-880](foundation.md) | P2 | M | M0 | feature | done | `pod-release`: the self-update of a binary (fetch, verify, replace, trial run), from podnet and podssh |
| [T-881](foundation.md) | P2 | S | M0 | feature | done | `pod-tls`: the CA bundle that the environment names, in place of three lists in the consumers |
| [T-882](foundation.md) | P3 | M | M0 | chore | done | One reader and writer of an HTTP/1.1 head, in place of the copies in podrunner and in five crates |
| [T-883](fleet.md) | P2 | S | M0 | defect | done | the installer core: one proxy line for one proxy, and a default prefix on a noexec mount (PodUtils/podnet#650) |
| [T-884](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: SIGHUP is not blocked and forwarded to the payload (PodUtils/podvm#569) |
| [T-885](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: a fallback to chroot is not returned to the caller (PodUtils/podvm#569) |
| [T-886](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: a working directory under `/tmp` gives ENOENT (PodUtils/podvm#569) |
| [T-887](podvm.md) | P2 | S | M6 | defect | done | `pod-supervise`: `logs -f` ends at a restart (PodUtils/podvm#569) |
| [T-888](podvm.md) | P1 | S | M6 | defect | done | `pod-supervise`: the log, the lock and the memo of a container follow a symbolic link (PodUtils/podvm#569) |
| [T-889](podvm.md) | P2 | S | M6 | defect | done | `pod-rootfs`: `run_mtab` says /proc is not mounted, where the entry mounts it (PodUtils/podvm#569) |
| [T-890](podvm.md) | P2 | S | M6 | defect | done | `pod-hostprobe`: the confinement key reads the namespaces of the reading process (PodUtils/podvm#569) |
| [T-891](podvm.md) | P1 | S | M6 | defect | done | `pod-hostprobe`: the census probe of exec uses the fixed path `/tmp/execprobe` (PodUtils/podvm#569) |
| [T-892](podvm.md) | P3 | S | M6 | defect | done | `pod-hostprobe`: the never-claim text of the namespace rung is out of date (PodUtils/podvm#569) |
| [T-893](podvm.md) | P1 | S | M6 | defect | done | `pod-guest`: QEMU starts in its own process group with no `PR_SET_PDEATHSIG` (PodUtils/podvm#569) |
| [T-894](podvm.md) | P2 | S | M6 | defect | done | `pod-oci`: a wanted platform variant matches an entry with no variant (PodUtils/podvm#569) |
| [T-895](podvm.md) | P3 | S | M6 | defect | done | `pod-extract`: a hard link to a later member says "already extracted" (PodUtils/podvm#569) |
| [T-896](foundation.md) | P2 | S | M3 | feature | done | `pod-proxy`: the handshake of SOCKS5 and of CONNECT on a stream that the caller holds (a hop of a chain) (PodUtils/podnet#652) |
| [T-897](foundation.md) | P2 | M | M3 | feature | open | `pod-proxy`: the server checks a user and a password by a callback; one SOCKS server for podnet and podssh (PodUtils/podnet#652) |
| [T-898](foundation.md) | P3 | S | M3 | feature | done | `pod-dns`: an answer with an RCODE that copies the flags of the request (PodUtils/podnet#652) |
| [T-899](fleet.md) | P2 | M | M3 | feature | open | `pod-hostprobe`: rows of a network namespace with a veth, a write of another process's memory, and the binds of AF_UNIX, abstract, VSOCK and NETLINK sockets (PodUtils/podnet#652) |
| [T-900](fleet.md) | P3 | S | M3 | feature | open | The installer core: more downloaders, or a ruling, and the newest tag with an optional token (PodUtils/podnet#652) |
| [T-901](roads.md) | P3 | S | M3 | feature | done | `pod-ws`: a request of the upgrade with no token header, for a probe (PodUtils/podnet#652) |
| [T-902](fleet.md) | P2 | S | M5 | defect | done | `pod-actions-store`: `Lock::parse` keeps a digest in uppercase, and each fetch then fails (PodUtils/podrunner#288) |
| [T-903](roads.md) | P2 | S | M2 | defect | done | `pod-dns`: one line of 1000 characters, where each resolver of DNS over HTTPS failed alike (PodUtils/podssh#313) |
| [T-904](relay.md) | P3 | S | M2 | defect | done | `pod-relay`: a relay that issues no token names no way to give one (PodUtils/podssh#313) |
| [T-905](fleet.md) | P2 | S | M0 | feature | done | `pod-lab`: a row of a failure in a lane: `podlab run --expect-exit CODE --expect-stderr TEXT` (PodUtils/podnet#649) |
| [T-906](fleet.md) | P1 | S | M0 | defect | done | `pod-actions-store`: the ref of a checkout of another repository: empty, a full ref, a commit SHA (PodUtils/podrunner#290) |
| [T-907](fleet.md) | P2 | M | M0 | feature | done | A reader of the zone files (TZif) and the cron of `on.schedule` in its `timezone` (PodUtils/podrunner#291) |
| [T-908](relay.md) | P2 | S | M0 | defect | done | `pod-session`: the Close of the relay in the drain wins over the error of a write (PodUtils/podssh#314, ask 1) |
| [T-909](relay.md) | P2 | S | M0 | defect | done | `pod-relay`: the link budget of the layer under a small cap of the relay; the cap in `forward_layer::Offer` (PodUtils/podssh#314, ask 2) |
| [T-910](foundation.md) | P2 | S | M0 | defect | done | `pod-testkit`: an address that refuses each connect and that no other test can take (PodUtils/podnet#653) |
| [T-911](roads.md) | P2 | S | M0 | defect | done | `pod-proxy`: the same address twice in a race and in its error line (PodUtils/podssh#315, ask 1) |
| [T-912](relay.md) | P2 | S | M0 | defect | done | `pod-session`: a far end that lost a session by a restart is said as one that timed it out (PodUtils/podssh#315, ask 2) |
| [T-913](relay.md) | P2 | S | M0 | defect | done | `pod-relay`: the cleartext road does not say why the TLS of the relay failed (PodUtils/podssh#315, ask 3) |
| [T-914](upkeep.md) | P1 | S | M5 | defect | done | `pod-cloudflare`: the reader of Cap'n Proto multiplies with overflow on a 32-bit target (the nightly at `62ce717`) |
| [T-915](upkeep.md) | P2 | S | M5 | defect | done | `pod-cloudflare`: the test of the quick tunnel stand-in does not build on Windows and counts two registrations on macOS (the nightly at `62ce717`) |
| [T-916](upkeep.md) | P2 | M | M5 | defect | partial | The gate of no blocking call and eight time bounds fail under the emulation of QEMU (the nightly at `62ce717`) |
| [T-917](upkeep.md) | P2 | M | M5 | chore | open | The copies of product code that `codegraph.py dups` finds: one place for each |
| [T-918](upkeep.md) | P3 | M | M5 | chore | open | The helpers that the tests copy from file to file: one place for each |
| [T-919](upkeep.md) | P1 | M | M0 | chore | done | A code graph, a check of repeated work and a check of narrative history in the documents |
| [T-920](upkeep.md) | P2 | S | M5 | defect | open | `pod-guest`: a monitor socket path longer than `sun_path` waits for the whole bound, then fails with a wrong reason |
| [T-921](fleet.md) | P1 | L | M8 | feature | done | A fake GitHub as a binary for a consumer's CI: the App, the JIT configuration, the `workflow_job` webhooks and the runner broker (GitHub #223) |
| [T-922](fleet.md) | P1 | M | M8 | feature | done | The schemas of `schemas/` with one source each, a check of each against its types, and a line of each change (GitHub #223) |
| [T-923](fleet.md) | P1 | M | M8 | feature | done | `pod-job`: the fields of the job that githome and podrunner need (`trust_inputs.forge`, `limits.disk`, `cache`, the facts of a run report) (GitHub #223) |
| [T-924](foundation.md) | P1 | S | M0 | feature | done | `pod-core`: a lock wait that a signal ends, and a lock file that the caller cannot write (PodUtils/podrunner#295) |
| [T-925](fleet.md) | P1 | S | M7 | feature | done | `pod-incus`: the state of an instance, a profile with its devices, and the OOM count (PodUtils/podvm#582) |
| [T-926](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: a refusal of the relay's policy no longer says the relay's cause (PodUtils/podssh#318) |
| [T-927](fleet.md) | P2 | S | M6 | feature | done | `pod-enter`: a new session with the pty as the controlling terminal of the payload (PodUtils/podvm#584) |
| [T-928](foundation.md) | P3 | M | M0 | chore | open | The other readers of an HTTP/1.1 head take `pod_core::http1` |
| [T-929](fleet.md) | P1 | S | M8 | defect | done | `static-probe`: the report of `pod-job` lacks the new fields of `RunReport`, so the workspace does not build |
| [T-930](services.md) | P2 | S | M5 | defect | done | `pod-services`: the Syncthing relay DVWOU27 moved to 61.223.4.2; cloudflared 2026.11.1 changed `quick_tunnel.go` (services 44282821174) |
| [T-931](adapters.md) | P3 | S | M3 | defect | done | `pod-cloudflare`: a quick tunnel opens two edge connections; cloudflared opens one |
| [T-932](upkeep.md) | P2 | M | M5 | chore | partial | A check of the temp files that the crates of podcrates make (PodUtils/podvm#567, lesson 5) |
| [T-933](upkeep.md) | P2 | S | M5 | defect | done | `pod-cloudflare`: three tests fail on Windows, where they ran for the first time (nightly 44275593101) |
| [T-934](transport.md) | P2 | S | M1 | defect | done | `pod-proxy`: an exec proxy runs `sh -c`, which breaks a Windows path and needs `sh` on Windows |
| [T-935](foundation.md) | P2 | S | M0 | defect | done | `pod-core`: two renames onto one name at once give "Access is denied" on Windows |
| [T-936](foundation.md) | P1 | S | M0 | defect | done | `pod-testkit`: `refused()` gives a timeout on macOS, not a refusal |
| [T-937](transport.md) | P3 | S | M1 | defect | done | `pod-dns`: a test of the resolver asks the resolver of the host (nightly 44275593101) |
| [T-938](upkeep.md) | P2 | S | M5 | defect | partial | The riscv64 job of `nightly.yml` meets its limit of 90 minutes |
| [T-939](relay.md) | P2 | M | M2 | defect | done | `pod-iroh` with `pod-session`: after a new address of the client on the relay-only path, no end resumes, and the bytes in flight are never sent again (PodUtils/podssh#283, ask 4) |
| [T-940](fleet.md) | P2 | S | M8 | feature | open | `pod-job`: a fuzz target for one line of the source wire |
| [T-941](foundation.md) | P2 | S | M0 | feature | done | `pod-core`: a lock of a file that other programs read, which on Windows refuses no reader (PodUtils/podssh#319) |
| [T-942](relay.md) | P3 | S | M0 | defect | open | `pod-relay`: a kept offer of the layer loses `forward.liveness` |
| [T-943](upkeep.md) | P2 | S | M5 | defect | done | The static job of `aarch64-apple-darwin` in `ci.yml` gets no runner, four runs in a row |
| [T-944](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: the head of a payload cannot give a `PT_INTERP` path that lies past it, so Fedora 42's programs do not run on the userland rung (PodUtils/podvm#589) |
| [T-945](relay.md) | P2 | M | M2 | feature | done | `pod-session`: the client says no wait of its own, so a hang with the node's `session.stall` cannot tell a loss on the link from bytes held for the client's application (PodUtils/podssh#283, ask 4) |
| [T-946](fleet.md) | P2 | S | M8 | feature | open | `pod-fake-github` and `pod-fake-githome`: the help and the manual from `pod-manual`, with the checks of each drift |
| [T-947](fleet.md) | P1 | S | M8 | feature | done | `pod-job`: `status.v1` has no `draining` of a source, no `max_units` and no `units` of a host, so podrunner keeps its own `Status` (PodUtils/podrunner#305) |
| [T-948](fleet.md) | P1 | M | M8 | feature | done | `pod-testkit`: a fake of githome's source, as a program that podrunner's CI can pin (PodUtils/podrunner#306, githome's G-38 and G-40) |
| [T-949](upkeep.md) | P2 | S | M2 | defect | done | `pod-link`: the gate of E2-1 at 20 % drop divides by a clean time of some 50 ms, so the noise of one run moves the factor past its bound (nightly 44388345504) |
| [T-950](upkeep.md) | P2 | M | M2 | defect | done | `pod-link`: when one half of a split session goes silent, the end that sees the far end close first names the other half as lost (windows-2025) |
| [T-951](fleet.md) | P1 | S | M8 | feature | done | `pod-testkit`: `pod-fake-githome` passes the 14 tests of podrunner's `source-conformance`, not its test 15 of a cancelled job (PodUtils/podrunner#310) |
| [T-952](fleet.md) | P1 | M | M8 | feature | done | `pod-testkit`: `pod-fake-githome` mints made-up files, so no runner of a job through podrunner's `serve` reaches the broker of `pod-fake-github` (PodUtils/podrunner#311) |
| [T-953](relay.md) | P1 | S | M2 | defect | done | `pod-relay`: under a small cap of the relay, a new link sends again more bytes than the cap, so the relay still ends links with 1009 (PodUtils/podssh#320) |
| [T-954](upkeep.md) | P1 | M | M8 | feature | done | The release binaries of podcrates are not on ghcr.io (the owner's ruling "ghcr.io", PodUtils/podrunner#312) |
| [T-955](upkeep.md) | P2 | S | M0 | chore | done | Dependabot of 2026-11-19: coturn 4.19.0, TruffleHog 3.99.9, rand 0.10.4 and rustls-pki-types; simple-dns 0.13.0 declined (GitHub #232, #233, #234, #235) |
| [T-956](podvm.md) | P1 | S | M6 | defect | done | `pod-extract`: a layer of more than one gzip member or zstd frame is cut short after the first, with no error (PodUtils/podrunner#317, ask 2) |
| [T-957](podvm.md) | P1 | M | M6 | feature | done | `pod-extract`: no extended attribute of a layer is applied, so `security.capability` of `ping` is lost (PodUtils/podrunner#317, ask 1) |
| [T-958](relay.md) | P1 | M | M2 | defect | done | `pod-relay` with `pod-session`: a move at three quarters of a small cap of the relay still passes the cap, so the relay ends most links with 1009 (PodUtils/podssh#325) |
| [T-959](relay.md) | P1 | S | M2 | feature | done | `pod-e2e`: the channel says no wait of its own, so a hang where the layer holds bytes for the channel cannot tell the channel from its reader (PodUtils/podssh#283, ask 5) |
| [T-960](relay.md) | P3 | S | M2 | feature | done | `pod-term`: a cooked session always draws its prompt, so an exec'd command on podssh's server shows `$ ` between and after its lines (PodUtils/podssh#326) |
| [T-961](podvm.md) | P2 | M | M6 | defect | done | `pod-extract`: the `tar` crate reads a PAX header or a GNU long name whole with no bound, and cuts the PAX records at each newline byte |
| [T-962](relay.md) | P1 | S | M2 | defect | done | `pod-session`: the hold of a move starts when the task beside the link wakes, not when the bytes pass the threshold, so on Windows the old link still meets a small cap (PodUtils/podssh#327) |
| [T-963](relay.md) | P2 | S | M2 | defect | partial | `live.yml`: public services of other parties fail from a runner of GitHub and pass from a cloud session (the Nostr relay `offchain.pub`, the WebTorrent tracker `tracker.openwebtorrent.com`) |
| [T-964](fleet.md) | P1 | M | M8 | feature | done | `pod-release`: the bundle of Rekor v2: the inclusion proof with its signed checkpoint, and the RFC 3161 timestamp |
| [T-965](fleet.md) | P1 | M | M8 | feature | done | `pod-release`: the verifier as a static command for the CI of a product and for an installer |
| [T-966](fleet.md) | P2 | M | M8 | chore | done | `pod-release`: the adoption trials of podnet and podssh, and the hand-off of the crate |
| [T-967](fleet.md) | P3 | S | M8 | feature | open | `pod-release`: a minisign signature beside the Sigstore bundle |
| [T-968](upkeep.md) | P2 | S | M5 | defect | done | The fuzz run of 2026-11-19 cannot build `russh`: the pinned nightly of 2026-11-01 meets a cycle in its query of async drop on `ssh-key` 0.7.0-rc.11 |
| [T-969](upkeep.md) | P1 | M | M5 | chore | done | `upstream.yml` is red: the sources of `pod-job`, `pod-manual` and `pod-testkit` changed in podrunner and podssh |
| [T-970](upkeep.md) | P2 | S | M5 | defect | done | `pod-wormhole`: the stand-in tracker test reads the announces before the `stopped` of an end arrived (macos-15) |
| [T-971](fleet.md) | P3 | S | M8 | defect | done | `pod-release`: `update::plan` answers `UpToDate` both for the version of this build and for an older release |
| [T-972](fleet.md) | P3 | S | M8 | chore | open | `pod-lab`: the CAs of a lab take the P-256 key and the PEM writer of `pod-acme` |
| [T-973](fleet.md) | P2 | M | M8 | chore | done | `pod-broker`: the CA bundle of a job with curl, git, Python and Node.js in a lab |
| [T-974](upkeep.md) | P1 | S | M5 | defect | done | The run on the tag `v0.78.0` failed after the signature: two steps of `release.yml` share the scratch path `$RUNNER_TEMP/changed` |
| [T-975](podvm.md) | P2 | L | M6 | feature | open | `pod-microvm`: a User-Mode Linux kernel in seccomp mode and its launcher, for a guest with no KVM, no ptrace and no namespace |
| [T-976](podvm.md) | P2 | M | M6 | defect | done | `pod-enter`: the library path of the loader family has no `DT_RUNPATH` or `DT_RPATH` directory of a program or its libraries |
| [T-977](podvm.md) | P2 | M | M6 | feature | done | `pod-release`: the pinned fetch of a static tool that a project runs (gVisor's `runsc` for podvm) |
| [T-978](upkeep.md) | P1 | M | M5 | defect | partial | The findings of the report of the hard problems that the record does not have |
| [T-979](foundation.md) | P1 | S | M0 | feature | done | `pod-todo`: an opt-in rule that a done defect names its test (PodUtils/podnet#657) |
| [T-980](fleet.md) | P2 | M | M8 | chore | done | `pod-broker`: the bundle of a job for Go, Java, Deno, pip, npm and Hex |
| [T-985](adapters.md) | P2 | S | M3 | defect | done | `pod-cloudflare`: an error line names the request two times with a proxy that does not answer (PodUtils/podnet#658) |
| [T-986](adapters.md) | P2 | S | M3 | defect | done | `pod-warp`: an error of the WARP API names a proxy that does not answer once for each host (PodUtils/podnet#658) |
| [T-987](roads.md) | P2 | S | M2 | defect | done | `pod-ws`: the dial error of a dialer of the caller names its target two times (PodUtils/podnet#658) |
| [T-988](podvm.md) | P2 | S | M6 | feature | done | `pod-enter`: the check of `exec=` for the first program of a caller with guest paths: `PATH`, a relative name and each `#!` line (PodUtils/podvm#613) |
| [T-990](relay.md) | P2 | S | M2 | defect | done | `pod-quic`: an endpoint on `[::]` is IPv6 only on Windows, so the QUIC leg of `pod-cloudflare` sends nothing to an edge of IPv4 |
| [T-995](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: `Child::wait_forwarding` forwards SIGHUP, SIGINT and SIGTERM only, so a SIGUSR1 or a SIGQUIT kills the waiter and the payload stays |
| [T-996](podvm.md) | P3 | S | M6 | defect | done | `pod-supervise`: a SIGQUIT, SIGUSR1, SIGUSR2, SIGALRM or SIGPWR ends the detached launcher, and the launcher reads SIGHUP and gives it to nobody |
| [T-997](podvm.md) | P2 | S | M6 | feature | done | `pod-beneath`: one open of a path under a base with no link and no allocation, for the volume base of podvm and pod-enter |
| [T-998](podvm.md) | P2 | S | M6 | feature | done | `pod-confine` and `pod-enter`: the program that a dynamic loader runs takes the rule of `exec=` (PodUtils/podvm#613) |
| [T-999](podvm.md) | P2 | S | M6 | feature | done | `pod-confine`: a table of any access in the shape of the exec table, and `pod-enter` gives the payload a write table (PodUtils/podvm#613) |
| [T-1000](fleet.md) | P2 | S | M8 | feature | done | `pod-broker`: the control of a broker on the wire and the tiers of `pod-control` |
| [T-1005](fleet.md) | P3 | S | M8 | chore | open | `pod-broker`: the clients of a job in the versions that no test runs |
| [T-1009](podvm.md) | P1 | S | M6 | defect | done | `pod-supervise` and `pod-enter`: the thread of a foreground hold blocks only SIGHUP, SIGINT, SIGQUIT and SIGTERM, so a SIGUSR1 to a waiter with a hold ends the process and leaves the payload |
| [T-1010](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: the child of the payload keeps the signal mask of the caller, so a payload of a caller that blocked a signal never gets it |
| [T-1012](podvm.md) | P2 | M | M7 | feature | done | `pod-guest`: a saved state of the caller's machine line with no UEFI `Plan`, for podvm's Linux guest (PodUtils/podvm#618) |
| [T-1013](podvm.md) | P2 | S | M6 | feature | done | `pod-services`: the pinned static QEMU at 11.0.0, with the fix of the use-after-free of `address_space_translate_for_iotlb` (PodUtils/podvm#618) |
| [T-1014](podvm.md) | P2 | M | M6 | feature | done | `pod-services`: a static QEMU of the newest stable point release; the pin of T-1013 is 11.0.0, and 11.0.5 and 11.1.3 are out |
| [T-1016](fleet.md) | P2 | S | M8 | defect | done | `pod-release`: a line of the chain names a certificate by its subject, and a leaf of Fulcio has none |
| [T-1018](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: `the_tokens_agree_with_the_loader_of_the_host` fails where the test binary is of another machine than the `/bin/true` of the host |
| [T-1019](fleet.md) | P2 | S | M8 | defect | done | `pod-broker`: the cargo leg of `tls_clients` runs the proxy of rustup in a temporary directory, where it finds no toolchain |
| [T-1020](fleet.md) | P1 | S | M8 | defect | done | `pod-broker`: cargo on macOS does not read `SSL_CERT_FILE`, so the cargo of a job refuses the leaf of the job |
| [T-1021](foundation.md) | P2 | S | M0 | defect | done | `pod-testkit`: `host::tool` finds no program on Windows, so a test that needs git skips on the Windows runners |
| [T-1022](fleet.md) | P2 | S | M8 | defect | done | `pod-broker`: Go on macOS reads no variable of a CA file, so `go_takes_the_bundle_by_ssl_cert_file` can fail on the macOS jobs |
| [T-1023](fleet.md) | P2 | S | M8 | defect | done | `pod-control`: the bytes of a line that holds a token or a secret are not wiped |
| [T-1026](fleet.md) | P2 | M | M8 | feature | done | `pod-unit`: a dispatcher of the service control manager, so that a static program runs as a Windows service |
| [T-1027](fleet.md) | P2 | M | M8 | feature | done | `pod-unit`: the install and the removal of a unit of the system |
| [T-1028](fleet.md) | P3 | S | M8 | chore | open | `pod-release`: the trial run of a new binary on `pod_core::process::run_bounded` |
| [T-1030](fleet.md) | P3 | S | M8 | measurement | done | `pod-actions-store`: the git tests on the Windows jobs, with the forge URL of a Windows path |
| [T-1031](fleet.md) | P3 | S | M8 | measurement | open | `pod-broker`: a Go job on macOS refuses the leaf of the job, and no variable gives Go the CA |
| [T-1032](podvm.md) | P3 | S | M6 | defect | done | `pod-supervise`: a signal of the list to the detached launcher between the start of the payload and its block ends the launcher |
| [T-1033](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: podvm's two rules for the take of `check_exec_argv` and `check_exec_guest`: a rule over a volume, and the `#!` chain (PodUtils/podvm#613) |
| [T-1034](transport.md) | P2 | S | M1 | defect | done | `pod-services`: the watch `http-status` of the upload of `temp-sh` gets 429 from a runner of GitHub, not 405 |
| [T-1035](podvm.md) | P1 | S | M7 | defect | done | `pod-guest`: the live test of the warm start expects QEMU 11.0 to save the NVMe root disk of the plan, and only QEMU 11.1.0 and later migrate an NVMe device |
| [T-1036](podvm.md) | P3 | S | M6 | defect | done | `pod-supervise`: `end_tree` waits on one pidfd at a time, so a tree with the init of a PID namespace and a second process of it waits the whole `TREE_KILL_MS` (PodUtils/podvm#624) |
| [T-1037](podvm.md) | P2 | S | M7 | defect | done | `pod-guest`: `qmp::Monitor` waits 5 s for one answer with no bound of the caller and no read of a late answer, so a slow `query-migrate` fails a save (PodUtils/podvm#618) |
| [T-1040](fleet.md) | P2 | S | M8 | defect | done | `pod-control`: the doc test of `conformance` calls `Client::connect_unix`, which Windows does not have |
| [T-1041](fleet.md) | P1 | S | M8 | defect | done | `pod-control`: on macOS the timeout of a Unix socket whose peer closed fails with EINVAL, so a read of the end is an error |
| [T-1042](fleet.md) | P2 | S | M8 | defect | done | `pod-broker`: the Node.js of Homebrew reads `SSL_CERT_FILE`, so the node and npm legs of `tls_clients` fail on macOS |
| [T-1043](upkeep.md) | P2 | S | M2 | defect | done | `pod-link`: the EDNS test of `dns_resolver` compares two counts that the resolver still moves (armv7) |
| [T-1044](upkeep.md) | P3 | S | M5 | defect | open | `check-windows.sh` and `check-macos.sh` compile no doc test, so a doc test with an item of Unix fails only in the nightly |
| [T-1045](podvm.md) | P2 | S | M6 | feature | done | `pod-supervise`: a streamed read of a log: a copy of a range in pieces, the tail found from the end, a byte bound of a follow (PodUtils/podvm#631) |
| [T-1046](podvm.md) | P2 | S | M6 | feature | done | `pod-incus`: a read of a file in pieces to a writer, with a `Range` and a byte bound of the caller (PodUtils/podvm#631) |
| [T-1048](fleet.md) | P3 | M | M8 | defect | done | `pod-control`: the scratch buffer of `serde_json` keeps a string of a line with an escape, with no wipe |
| [T-1052](upkeep.md) | P2 | S | M2 | defect | done | `pod-link`: the gate of E2-1 at 20 % drop divides by a clean time that the CPU of the host sets, so a fast runner gives a factor above its bound (nightly 44792996234) |
| [T-1053](upkeep.md) | P3 | S | M2 | measurement | open | `pod-link`: a transfer of KCP with `nodelay` at 20 % drop can take ten times its median, as the RTO of a segment grows by half at each timeout |
| [T-1056](podvm.md) | P1 | S | M7 | defect | done | `pod-guest`: `qmp::Monitor::connect` puts no bound on the `connect()` itself, so a connect to the full queue of the monitor of QEMU waits in the kernel with no end (PodUtils/podvm#633) |
| [T-1057](podvm.md) | P2 | S | M7 | defect | done | `pod-guest`: the tests of `warm::line` have no stand-in of the monitor of QEMU with one client and a queue of one connection (PodUtils/podvm#633) |
| [T-1059](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: the test of a code in no line takes a part of a word for a word of the code (`ci` 44806766580) |
| [T-1060](fleet.md) | P3 | S | M8 | defect | done | `pod-control`: an answer that the server drops on a side path, after a timeout or a spent budget, is not wiped |
| [T-1066](foundation.md) | P2 | S | M0 | feature | done | `pod-core`: one atomic replace of a file at a path that the caller names, with `Mode::Keep`, a followed link, a made directory and errors that name the step (PodUtils/podnet#677) |
| [T-1070](fleet.md) | P3 | S | M8 | defect | done | `pod-control`: podrunner's test of a ninth client fails 6 of 30 runs, as the place of the call before it is not back yet |
| [T-1073](fleet.md) | P3 | S | M8 | defect | done | `pod-control`: the wait of `Context::call` can end before the server reads the answer of the client |
| [T-1080](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: `E2BIG` at `execve` gives 127 ("not found"), and a search of the path keeps the errno of its last candidate, so a program that was found and refused does not give 126 (PodUtils/podvm#639) |
| [T-1082](upkeep.md) | P2 | S | M5 | defect | done | The gate of no blocking call counts the waits that the other test threads of its binary cause (i686, nightly 44848003241) |
| [T-1086](podvm.md) | P1 | S | M6 | defect | done | `pod-extract`: a layer of GNU tar `--acls` is refused whole, as the PAX record `SCHILY.acl.access` holds a newline byte (PodUtils/podvm#643) |
| [T-1087](podvm.md) | P3 | M | M6 | defect | done | `pod-extract`: a GNU sparse file of the PAX form (`GNU.sparse.`) refuses its layer, as the `tar` reader does not read it |
| [T-1088](podvm.md) | P3 | S | M6 | defect | done | `pod-extract`: the attributes of an archive of libarchive with `xattrheader=LIBARCHIVE` are dropped with no word |
| [T-1089](fleet.md) | P1 | S | M8 | defect | done | `pod-unit`: a second call of `windows::serve` in a program that the manager did not start gets `Class::Unavailable` (error 1056), not `Class::Usage` (nightly 44871383085) |
| [T-1093](services.md) | P2 | S | M5 | defect | done | `services.yml` 45009160652: three `.xyz` RDAP records refused, three Trojan nodes gone, the Syncthing relay DVWOU27 at a new address, and two hosts dark to the runner |
| [T-1094](podvm.md) | P1 | S | M7 | chore | done | `pod-confine`: the changes of podvm to the files of the loader (port review, `upstream.yml` 45024358679) |
| [T-1095](relay.md) | P2 | M | M2 | feature | done | `pod-ws`: the order of the request's pseudo-fields of the browser shape is a patch of h2 in podssh, not a part of the crate (PodUtils/podssh#340) |
| [T-1096](services.md) | P2 | S | M5 | measurement | open | `pod-services`: `localtunnel.me` and `download.freedos.org` give no answer to the runners of GitHub on each run, but answer other networks |
| [T-1097](foundation.md) | P2 | S | M0 | chore | done | `pod-testkit`: the change of podnet to `tests/test_host/mod.rs` (port review) |
| [T-1098](fleet.md) | P1 | S | M8 | feature | done | `pod-job`: `run-report.v1` refuses a reason of a time that the report does not know (`start_s`) (PodUtils/podrunner#342) |
| [T-1102](roads.md) | P1 | S | M4 | chore | done | `pod-iroh`: the fork of iroh-relay at 1.4.2, so that iroh 1.4.2 builds it (PodUtils/podssh#341) |
| [T-1103](roads.md) | P2 | M | M4 | chore | done | `pod-iroh`: iroh 1.5 and iroh-relay 1.5, past the range of the crate (T-1102) |
| [T-1104](fleet.md) | P1 | S | M8 | defect | done | `pod-unit`: a path after a `.` reads as a long random word, so a config under a directory of `mktemp -d` is refused (PodUtils/podrunner#343) |
| [T-1105](fleet.md) | P2 | S | M8 | defect | done | `pod-unit`: the check of a secret refuses a public key of OpenSSH and a fingerprint as a long random word (PodUtils/podssh#342 ask (a)) |
| [T-1106](fleet.md) | P1 | S | M8 | feature | done | `pod-unit`: a removal and an install refuse what an older version of the program wrote, as its mark differs (PodUtils/podssh#342) |
| [T-1107](fleet.md) | P1 | S | M8 | defect | done | `pod-unit`: a unit of the system that runs as a named account removes the IPC of that account at its stop (`RemoveIPC=yes`) (PodUtils/podssh#342) |
| [T-1108](fleet.md) | P1 | S | M8 | defect | done | `pod-unit`: a unit of systemd has no limit of starts for systemd older than 230 (`StartLimitInterval=0`) (PodUtils/podssh#342) |
| [T-1109](foundation.md) | P1 | S | M0 | feature | done | `pod-core`: an atomic replace has no check of the temporary file before the rename (PodUtils/podssh#342) |
| [T-1110](fleet.md) | P2 | S | M8 | chore | done | `pod-unit`: podrunner's unit of the system loses `RemoveIPC=yes` at its take of the tag of T-1107, and its test of the unit fails |
| [T-1111](foundation.md) | P2 | S | M0 | chore | done | `pod-guest`, `pod-release`, `pod-supervise`: the changes of podvm and podnet at their heads (port review) |
| [T-1112](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: the init of a PID namespace and the relay of a join show the command line and the environment of the caller to the payload, and a payload of the same user can trace them (PodUtils/podvm#646) |
| [T-1113](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: the init of a PID namespace in a user namespace of the rung stays dumpable, so a payload of the same caller can trace it and read the memory of the caller |
| [T-1114](upkeep.md) | P1 | S | M5 | defect | done | `pod-core`: `bind_staged` binds at the path when the stage does not fit in `sun_path`, and macOS refuses a path in its temporary directory (PodUtils/podssh#343) |
| [T-1115](upkeep.md) | P2 | S | M5 | chore | open | Two more copies of the bind of a Unix socket at a long path: `pod-link` (`bind_private`) and `pod-supervise` (`control_via_fd`) |
| [T-1116](adapters.md) | P1 | S | M3 | defect | done | `pod-cloudflare`: the edge refuses a new quick tunnel with "Tunnel not found" for more than three tries, and the start exits 69 (PodUtils/podnet#685) |
| [T-1117](adapters.md) | P3 | S | M3 | docs | done | podnet's documents give the serial limits of the legs of `pod-cloudflare` as 130 s and 280 s; T-1116 makes them 110 s and 210 s |
| [T-1118](fleet.md) | P3 | S | M8 | chore | done | `pod-release`: podnet writes `release-index.json` in its release workflow (PodUtils/podnet#686) |
| [T-1120](podvm.md) | P1 | S | M6 | feature | done | `pod-hostprobe`: the CPU time, the peak of memory and the OOM kills of a cgroup at the end of a run (PodUtils/podvm#650) |
| [T-1122](foundation.md) | P1 | S | M0 | chore | done | `pod-testkit`, `pod-unit`: the changes of podrunner and podssh at their heads (port review) |
| [T-1124](podvm.md) | P2 | S | M6 | chore | done | podvm opens `/proc/PID` and the pidfd of the init of a run, which is not dumpable after T-1113, so its `exec -t`, `cp` and the join of the UTS namespace fail for a caller with no capabilities |
| [T-1125](relay.md) | P1 | S | M2 | defect | done | `pod-hold`: a failed `execve` of `spawn::start` exits 127 with no errno, and `spawn::resolve` does not check a path with a `/` (PodUtils/podnet#707) |
| [T-1126](relay.md) | P2 | S | M2 | defect | done | `pod-wormhole`: `Failed::Expired` rounds the life of the code up to whole minutes ("within its 1 minutes" for 5 s) (PodUtils/podnet#707) |
| [T-1127](relay.md) | P2 | S | M2 | defect | done | `pod-wormhole`: `Failed::Unreachable` keeps only the words of each meeting point, so a caller loses the stage Proxy or Dns (PodUtils/podnet#707) |
| [T-1128](fleet.md) | P3 | S | M8 | defect | done | `pod-unit`: podnet's `autostart remove` of an unknown name exits 69, and the import of `autostart.rs` is behind (PodUtils/podnet#707) |
| [T-1129](roads.md) | P2 | S | M2 | defect | done | `pod-ws`: a refusal of the proxy from a dialer of the caller loses the stage Proxy, and its line names the target two times (PodUtils/podnet#707, ask 5) |
| [T-1130](roads.md) | P2 | S | M2 | defect | done | `pod-proxy`: the line of a proxy that does not answer names the proxy two times (PodUtils/podnet#707, ask 6) |
| [T-1131](roads.md) | P2 | S | M2 | defect | done | `pod-dns`: the line of a name that does not resolve holds the list of each resolver of DNS over HTTPS, 567 bytes and more (PodUtils/podnet#707, ask 7) |
| [T-1132](transport.md) | P2 | S | M1 | defect | done | `pod-tls`: the text of a certificate for another name holds the Debug form `DnsName("x")` of rustls-webpki (PodUtils/podnet#707, ask 8) |
| [T-1133](adapters.md) | P2 | S | M3 | defect | done | `pod-warp`: an enrolment through a dead proxy loses the stage Proxy, and an answer that is not JSON shows no word of its body (PodUtils/podnet#707, ask 9) |
| [T-1134](adapters.md) | P2 | S | M3 | defect | done | `pod-cloudflare`: the chain of a refused origin says the error of I/O two times (PodUtils/podnet#707, ask 10) |
| [T-1135](adapters.md) | P3 | M | M3 | defect | done | `pod-cloudflare`: each failure of `fail::caused`, `or_fail` and `wrap` holds the text of its cause and the cause, so a reader that joins each text of the chain says the cause two times |
| [T-1137](transport.md) | P1 | S | M1 | feature | done | `pod-proxy`: a body over the bound is refused with no status, no size, no bound and no byte of the body (PodUtils/podvm#651) |
| [T-1138](podvm.md) | P1 | S | M6 | feature | done | `pod-incus`: an answer over `max_body` is an I/O error with the words of pod-proxy alone, and the caller cannot tell it from another fault (PodUtils/podvm#651) |
| [T-1139](podvm.md) | P1 | S | M6 | feature | done | `pod-incus`: an `error` envelope over `max_body` is refused by size, and the words of incusd go (PodUtils/podvm#651) |
| [T-1140](podvm.md) | P1 | S | M6 | defect | done | `pod-incus`: a text of incus cut at 512 characters loses the cause after a long command line and a path (PodUtils/podvm#651) |
| [T-1141](podvm.md) | P2 | S | M6 | feature | done | `pod-incus`: no read of a storage pool, of the room of a pool, or of an image that incus has (PodUtils/podvm#651) |
| [T-1142](podvm.md) | P2 | S | M6 | feature | done | `pod-hostprobe`: `sys::Statfs` has no `f_bfree`, so a check for a daemon of root cannot name the blocks kept for root (PodUtils/podvm#651) |
| [T-1143](podvm.md) | P2 | S | M6 | chore | done | podvm's class of a refusal by size reads the words of an `Io` error, and finds none after T-1138 |
| [T-1144](transport.md) | P2 | M | M3 | feature | done | `pod-term`: a sans-IO 7-bit transfer codec for a pty that damages ZMODEM (PodUtils/podssh#346) |
| [T-1146](relay.md) | P3 | S | M2 | docs | open | `pod-natprobe`: the comments of the code are not in ASD-STE100 |
| [T-1150](services.md) | P2 | S | M5 | feature | open | `pod-services-watch`: a watch of the facts of RFC 5780 of a STUN server (OTHER-ADDRESS, CHANGE-REQUEST, RESPONSE-PORT) |
| [T-1151](relay.md) | P3 | S | M2 | chore | done | `pod-natprobe`: the ignored live test runs in `live.yml` |
| [T-1152](relay.md) | P1 | S | M2 | defect | done | `pod-natprobe`: the SSRF guards of UPnP and of the STUN replies take a host from an untrusted reply |
| [T-1153](relay.md) | P2 | S | M2 | defect | done | `pod-natprobe`: each stray datagram adds one observation, with no bound |
| [T-1154](relay.md) | P3 | S | M2 | defect | done | `pod-natprobe`: the resolver of the servers is the system's, a setting is never read, and a doc names two servers |
| [T-1155](podvm.md) | P1 | S | M6 | defect | done | `pod-incus`: an exec whose command ends with 126 or 127 ends the wait as an error of incusd, and `exec_recorded` and `Attached::wait` give no exit code, no output and no operation id (PodUtils/podvm#653) |
| [T-1156](podvm.md) | P1 | S | M6 | feature | done | `pod-incus`: no bound of the answer of a call: a socket that takes the connection and never answers holds the caller (PodUtils/podvm#653) |
| [T-1157](podvm.md) | P2 | S | M6 | defect | done | `pod-incus`: after a failed write of a body, the answer that incusd already sent is read with no bound and no test, and the documentation does not tell the caller about SIGPIPE (PodUtils/podvm#653) |
| [T-1158](podvm.md) | P2 | S | M6 | chore | done | podvm removes its work-arounds for `pod-incus` at its take of the tag of T-1155 to T-1157 |
| [T-1159](fleet.md) | P2 | S | M8 | defect | done | `issue-sync`: a close of an issue by a person is reverted at the next push, before a session can change the record |
| [T-1160](foundation.md) | P1 | S | M0 | chore | done | `pod-testkit`: the fork fact of a job in the fake githome follows podrunner's rule of `e629fa8` (the second port after T-1122) |
| [T-1161](upkeep.md) | P2 | S | M5 | defect | done | `pod-control`: `a_call_back_meets_one_deadline_for_its_write` fails on riscv64 under the emulation of QEMU (the nightly at `0f5dad6`) |
| [T-1162](fleet.md) | P3 | S | M8 | chore | done | Answer PodUtils/podvm#570 (COORD-183): name the commit of the sections "Shared code first" and "Quality first" of `docs/session-protocol.md` |
| [T-1163](upkeep.md) | P3 | S | M5 | chore | done | Two more readers of a `Retry-After` value: `pod-cloudflare` and `pod-oci` keep their own copy of `pod_core::clock::retry_after_secs` |
| [T-1164](relay.md) | P2 | S | M2 | defect | done | `pod-link`: the DNS listener sends no answer to a query that is not TXT or whose name does not decode, so a resolver retries and serves SERVFAIL (PodUtils/podssh#349) |
| [T-1165](relay.md) | P2 | M | M2 | defect | done | `pod-link`: a query with a new session id takes a handshake slot of the DNS listener for 20 s before any key is checked (PodUtils/podssh#349) |
| [T-1166](relay.md) | P3 | M | M2 | feature | done | `pod-link`: the DNS listener answers each poll at once; a held poll (dnstt's 1 s) halves the idle queries and cuts the latency of data down (PodUtils/podssh#349) |
| [T-1167](relay.md) | P3 | M | M2 | feature | done | `pod-link`: an option to carry the ARQ of the DNS carrier with no TLS for a caller that seals above (PodUtils/podssh#349) |
| [T-1168](relay.md) | P3 | M | M2 | feature | done | `pod-link`: the datagrams of the DNS carrier over DNS over HTTPS (RFC 8484), for a dialer behind an HTTP proxy with no UDP (PodUtils/podssh#349) |
| [T-1169](relay.md) | P3 | M | M2 | chore | done | `pod-link`: a test of the DNS carrier through `unbound` with its default settings, in the box of CI (PodUtils/podssh#349) |
| [T-1170](relay.md) | P2 | S | M2 | defect | done | `pod-link`: the DNS listener answers with the question in lower case, so a resolver that uses 0x20 rejects the answer |
| [T-1171](relay.md) | P3 | S | M2 | defect | done | `pod-link`: a late query of an ended DNS session starts a new handshake and holds a permit |
| [T-1180](foundation.md) | P1 | S | M0 | chore | done | `pod-testkit`: the contract of the source and the driver at podrunner `aab63e5` (the third port of `source-driver.md`) |
| [T-1181](fleet.md) | P1 | S | M0 | chore | done | `pod-unit`: the words of the forms at podssh `ea4c290` (port review of `text.rs`) |
| [T-1182](fleet.md) | P2 | S | M0 | feature | done | `pod-unit`: the name of a unit has at most 64 characters, so podssh's longer node names are refused at `--install` |
| [T-1191](transport.md) | P2 | M | M1 | feature | done | `pod-term`: `modes::Modes`, a sans-IO tracker of the modes of a terminal's output with `restore` (PodUtils/podssh#350) |
| [T-1192](transport.md) | P2 | M | M1 | feature | done | `pod-term`: `Ring::modes_at`, the modes that the stream set before an offset, with an oracle test on the captures of vim, less and top (PodUtils/podssh#350) |
| [T-1193](podvm.md) | P2 | L | M6 | feature | done | `pod-extract`: `flatten`, the final tree of the layers of an image as one tar stream with no tree on the disk (PodUtils/podvm#657) |
| [T-1194](podvm.md) | P2 | M | M6 | feature | done | `pod-extract`: `flatten` keeps the hard links across layers, with the target before the link (PodUtils/podvm#657) |
| [T-1195](podvm.md) | P2 | M | M6 | feature | done | `pod-extract`: `flatten` keeps the PAX records of the image, and takes a prefix and the entries of the caller (PodUtils/podvm#657) |
| [T-1196](podvm.md) | P2 | M | M6 | feature | done | `pod-gzip`: a writer of gzip members, one member for each block, by up to eight threads, with the same bytes for any count of threads (PodUtils/podvm#657) |
| [T-1197](transport.md) | P3 | S | M5 | chore | done | CRC-32 has three hand copies in the workspace; each crate takes `crc32fast` |
| [T-1198](transport.md) | P2 | S | M3 | defect | done | `pod-term`: the transfer codec loses the `KEPT` that ends a session, and the far sender's 20 s wait runs while a person answers the offer |
| [T-1205](podvm.md) | P1 | S | M6 | feature | done | `pod-hostprobe`: `usage::Mounts`, the three cgroup directories of a process from the text of `/proc/self/mountinfo`, where a mount of cgroup is refused (PodUtils/podvm#659) |
| [T-1209](upkeep.md) | P2 | S | M5 | defect | done | `pod-core`: one probe of a Unix socket that a forked child can hold, for `pod-control`, `pod-link` and `pod-warp` (PodUtils/podnet#709) |
| [T-1213](upkeep.md) | P2 | S | M5 | chore | done | One watcher of the Actions runs of a repository: `scripts/agent/runs.py` with podvm's surface, in place of `watch-runs.sh` and the copies of podvm and podnet |
| [T-1217](fleet.md) | P2 | M | M8 | feature | done | `pod-tpm`: the crate, the TPM 2.0 command frame, the response codes and the commands of podssh's module, and the trait `Transport` (PodUtils/podssh#351) |
| [T-1218](fleet.md) | P2 | S | M8 | feature | done | `pod-tpm`: the PCR selection and the policy digest of `TPM2_PolicyPCR` (PodUtils/podssh#351) |
| [T-1219](fleet.md) | P2 | M | M8 | feature | done | `pod-tpm`: the key file `TSS2 PRIVATE KEY`, read and write in DER and PEM, with bounds on an untrusted file (PodUtils/podssh#351) |
| [T-1220](fleet.md) | P2 | M | M8 | feature | done | `pod-tpm`: the sequences over a `Transport` (create a primary, create a key under a PCR policy, load, sign) that flush each handle on each path (PodUtils/podssh#351) |
| [T-1221](fleet.md) | P2 | M | M8 | feature | done | `pod-tpm`: the transports of Linux (`/dev/tpmrm0`, an swtpm socket) and of Windows (TBS), each command bounded in size and time (PodUtils/podssh#351) |
| [T-1222](fleet.md) | P2 | M | M8 | feature | done | `pod-tpm`: a TPM in software (feature `soft`) and a CI lane against swtpm and the reference simulator, with the key of PCR 7 as the proof (PodUtils/podssh#351) |
| [T-1223](services.md) | P2 | S | M5 | defect | done | `services.yml` 45394042840: the Syncthing relay WMYMARB at a new address, the Trojan node `node-trojan-45-63-30-142` gone, and two hosts with a first no answer |
| [T-1235](foundation.md) | P2 | S | M0 | feature | done | `pod-core`: the classes `CantCreate` (73) and `Internal` (70) (PodUtils/podssh#352) |
| [T-1236](foundation.md) | P2 | S | M0 | docs | done | `pod-core`: the codes that a consumer keeps where its class gives another, in the README (PodUtils/podssh#352) |
| [T-1237](foundation.md) | P2 | S | M0 | feature | done | `pod-release`: `Error::CantWrite` has the class `CantCreate` (73) (PodUtils/podssh#352) |
| [T-1238](foundation.md) | P3 | S | M0 | research | done | `pod-core`: no class for `EX_DATAERR` (65), which podssh uses (PodUtils/podssh#352) |
| [T-1243](foundation.md) | P1 | S | M0 | chore | done | `pod-testkit`: the auth of the fake broker at podrunner `2a55cd9` (port review of `auth.rs`) |
| [T-1253](podvm.md) | P2 | S | M6 | defect | done | `pod-extract`: the sidecar row of a removed path holds for a directory that an entry below it makes again |
| [T-1254](podvm.md) | P2 | S | M6 | chore | done | `pod-extract`: a fuzz target of `flatten`, the reader of untrusted layers into one tar stream |
| [T-1255](podvm.md) | P3 | S | M6 | defect | done | `pod-extract`: the umask of the process cuts the mode of a directory that an entry below it makes |
| [T-1269](podvm.md) | P3 | S | M6 | defect | done | `pod-extract`: `flatten` fails with `Unsupported` for a hard link to an inode that no name of the stream holds after a second entry of its path in one layer |
| [T-1270](podvm.md) | P3 | S | M6 | defect | done | `pod-extract`: `flatten` drops the extended attributes of a hard-link entry, which `extract` sets on the inode |
| [T-1279](relay.md) | P3 | S | M2 | defect | done | `pod-dns`: a `Pipe` asks Cloudflare and Google over HTTP/1.1, so the queries of the DNS carrier over DoH go one at a time behind a held poll |
| [T-1295](upkeep.md) | P1 | S | M6 | defect | done | `pod-extract`: `flatten` tests fail for a user that is not root: GNU tar cannot open `usr/bin/sh`, and `walk` cannot read a directory with no search mode |
| [T-1296](upkeep.md) | P2 | S | M6 | defect | done | `pod-enter`: the two title tests of the init and the relay fail under qemu-user on each emulated job (the nightly at `f39b8e2`) |
| [T-1297](upkeep.md) | P2 | S | M2 | defect | done | `pod-link`: `dns_hold` gives a hold that is longer than its query timeout under an emulator, and `a_server_that_never_answers_a_command_is_the_named_timeout` of `mail` ends with no error on arm |
| [T-1298](upkeep.md) | P1 | M | M6 | defect | done | `pod-incus`: two tests of `images` hang on macOS, and the job `test (macos-15)` and `test (macos-15-intel)` meet their limit of 60 minutes |
| [T-1299](upkeep.md) | P3 | S | M6 | feature | done | `pod-extract`: a stream of `flatten` that GNU tar as a user that is not root can unpack |
| [T-1303](upkeep.md) | P2 | S | M5 | defect | done | The step "Test" of the jobs `test` of `nightly.yml` has no limit for each test binary, so one hung binary hides the later binaries of macOS and Windows |
| [T-1307](podvm.md) | P3 | S | M6 | feature | done | `pod-incus`: a cut `error` envelope has no flag, so a caller reads the words of its text to know that the answer was over `max_body` (PodUtils/podvm#663) |
| [T-1321](podvm.md) | P3 | S | M6 | measurement | open | `pod-gzip`: measure a C backend of deflate against `miniz_oxide` at four threads |
| [T-1325](upkeep.md) | P2 | S | M5 | defect | done | `ci.yml`: the job `static (aarch64-apple-darwin, macos-15-intel)` met its limit of 40 minutes in "Build the probe" |
| [T-1326](upkeep.md) | P3 | S | M5 | chore | done | Three readers of the fields after the name in `/proc/PID/stat`: `pod-hostprobe`, `pod-supervise` and `pod-enter` |
| [T-1339](fleet.md) | P2 | S | M8 | chore | done | `pod-tpm`: the fuzz targets of the response reader and of the key file reader, and a plant for each bound of T-1217 and T-1219 |
| [T-1340](fleet.md) | P2 | M | M8 | measurement | done | `pod-tpm`: a key file that the crate writes loads and signs in tpm2-openssl and in go-tpm-keyfiles against swtpm |
| [T-1343](upkeep.md) | P2 | M | M5 | feature | partial | `pod-core`: one temp directory and one temp file with a random name (PodUtils/podnet#711, lesson 5 of PodUtils/podvm#567) |
| [T-1347](relay.md) | P3 | S | M2 | chore | open | `pod-h2`: a command that reproduces the need of each patch of `vendor/patches/h2/`, and the check of each h2 release |
| [T-1351](adapters.md) | P3 | M | M3 | defect | done | `pod-cloudflare`, `pod-core`, `pod-proxy`: a failure whose text holds the words of its typed cause says them two times to a reader that joins the chain |
| [T-1355](foundation.md) | P1 | S | M0 | chore | done | `pod-testkit`: the contract of the source and the driver at podrunner `4fc871c` (the fourth port of `source-driver.md`) |
| [T-1359](upkeep.md) | P2 | S | M5 | defect | done | `pod-core`: three tests of `files::socket` fail on macOS because the temporary directory is longer than their directory of 40 bytes |
| [T-1360](upkeep.md) | P3 | S | M5 | defect | done | `pod-cloudflare`: `quick_tunnel_standin_falls_back_to_http2_when_udp_is_dropped` cannot bind its UDP socket on Windows ARM64 (WSAEACCES) |
| [T-1361](upkeep.md) | P1 | S | M8 | defect | done | adoption/podssh/pod-tpm.run: the check of the moved names reads all of `podssh-ssh/src`, and it finds two other structs named `Out` |
| [T-1362](fleet.md) | P1 | S | M8 | feature | done | `pod-job`: `RealJob` takes the optional fields `ref` and `repo_id` (PodUtils/podrunner#352) |
| [T-1363](upkeep.md) | P1 | S | M8 | defect | done | `adoption/podssh`: the trial `pod-tpm` does not build, because podssh's relay role gives a stream of the h2 of crates.io to `h2_road::duplex`, which takes the types of `pod-h2` |
| [T-1365](adapters.md) | P2 | S | M3 | defect | done | `pod-warp`: a client of the proxy with no WARP session gets a reset, not a SOCKS5 or HTTP failure reply (PodUtils/podnet#712) |
| [T-1366](adapters.md) | P2 | S | M3 | defect | done | `pod-warp`: a pin mismatch names the cause by the issuer of the door certificate, and says each cause once (PodUtils/podnet#726) |
| [T-1367](relay.md) | P1 | S | M2 | feature | done | `pod-e2e`: the binding of the channel to the check of a grant, at the node and at the operator (PodUtils/podssh#355) |
| [T-1368](relay.md) | P1 | S | M2 | feature | done | `pod-relay`: a bearer grant bound to the channel, and its verifier (PodUtils/podssh#355) |
| [T-1369](relay.md) | P2 | S | M2 | chore | done | `pod-relay`: a fuzz target of `grant::bearer::Bearer::read`, the reader of a bearer from the peer |
| [T-1370](fleet.md) | P1 | S | M8 | feature | done | `pod-job`: warm and cold units in `run-report.v1` and `status.v1` (PodUtils/podrunner#353) |
| [T-1371](relay.md) | P2 | S | M2 | feature | done | `pod-relay`: the `Mint` of a grant writes no extension, so a stock sshd gives its certificate no pty and no forward (PodUtils/podssh#356) |
| [T-1372](fleet.md) | P3 | S | M8 | release | done | crates.io: the names `pod-natprobe`, `pod-tpm`, `pod-gzip` and `pod-h2` (GitHub #261) |
| [T-1373](fleet.md) | P3 | M | M8 | feature | open | `pod-release`: an opt-in fetch of newer Sigstore roots from TUF at run time |
| [T-1374](upkeep.md) | P2 | M | M5 | chore | done | One session start for each harness and host: `scripts/session-start.sh` sets the identity, the hooks path and `main`, and starts both watchers |
| [T-1375](foundation.md) | P2 | S | M0 | chore | done | `pod-testkit`: the contract of the source and the driver after podrunner `4fc871c` (the fifth port of `source-driver.md`) |
| [T-1377](adapters.md) | P3 | M | M3 | defect | done | `pod-proxy`: the failure of a dial and of a request holds the words of its `DialError` or its cause, so a reader that joins the chain says them two times |
| [T-1378](adapters.md) | P3 | S | M3 | defect | done | `pod-warp`: the failure of an enrolment with no answer says the text of the path three times to a reader that joins the chain |
| [T-1379](podvm.md) | P1 | S | M6 | feature | done | `pod-incus`: a typed config PATCH of an instance with an ETag condition, for live limits (PodUtils/podvm#664) |
| [T-1380](fleet.md) | P2 | M | M8 | feature | done | `pod-tpm`: the transport `Tbs` loads `tbs.dll` when the process starts and bounds no command, so podssh keeps its own copy (PodUtils/podssh#357, ask 1) |
| [T-1381](fleet.md) | P2 | S | M8 | feature | done | `pod-tpm`: `SoftTpm` has no owner's hierarchy with a password, and `flow` has no fallback to the kept storage key, so podssh wraps the model and keeps the fallback itself (PodUtils/podssh#357, ask 2) |
| [T-1382](upkeep.md) | P2 | S | M8 | chore | done | `adoption/podssh`: the trials `pod-tpm` and `pod-h2` stay after podssh took `v0.84.0`, and the list of the files of `tpm/` in `pod-tpm.run` is not podssh's (PodUtils/podssh#357, ask 3) |
| [T-1383](relay.md) | P3 | M | M2 | feature | done | `pod-relay`: `Mint` signs a certificate with an Ed25519 issuer alone, so a gateway whose CA is ECDSA or RSA keeps its own signer (PodUtils/podssh#357, ask 4) |
| [T-1384](upkeep.md) | P1 | S | M5 | defect | done | `scripts/agent/check.sh`: a full check in the main checkout runs test binaries that a worktree built in the shared target |
| [T-1385](upkeep.md) | P1 | M | M8 | chore | done | agent tooling: read the latest commits of the sibling repositories and take each improvement of their agent tooling (Q23) |
| [T-1386](upkeep.md) | P3 | S | M5 | chore | open | `scripts/agent/check.sh`: the tests run in a temp directory of their own, and an entry that a test leaves there is a fault |
| [T-1387](upkeep.md) | P2 | S | M8 | chore | done | COORD `(to all)`: one `docs/hosted-sessions.md` with one role table for each repository of PodUtils |
| [T-1388](upkeep.md) | P3 | S | M5 | chore | open | The debug info of the dev and test profiles, measured for the size of the target |
| [T-1389](podvm.md) | P1 | M | M6 | feature | done | `pod-enter`: a required tmpfs with a byte limit at a guest path of the namespace rung (PodUtils/podvm#667) |
| [T-1390](transport.md) | P2 | M | M1 | feature | done | `pod-term`: the transfer codec keeps each frame within the rows of the pane, with a floor of the chunk under 1 KiB and a resend at the floor (PodUtils/podssh#358) |
| [T-1391](podvm.md) | P2 | M | M6 | feature | done | A pinned static `mkfs.erofs` for a rootless disk image from a streamed OCI tar (PodUtils/podvm#668) |
| [T-1392](transport.md) | P2 | S | M1 | defect | done | `pod-dns`: the line of a name that does not resolve is cut inside the text of a cause, and it names the cause of one group of resolvers only (PodUtils/podnet#753) |
| [T-1393](transport.md) | P2 | M | M1 | defect | done | `pod-proxy`: a proxy at a command that does not exist floods the stderr of the process, gives a wrong cause and is started again for each dial (PodUtils/podnet#754) |
| [T-1394](adapters.md) | P2 | S | M3 | defect | done | `pod-cloudflare`: the DNS over HTTPS of the edge discovery waits about 35 s behind a proxy with no line, and with no cause at `-v` (PodUtils/podnet#755) |
| [T-1395](relay.md) | P2 | S | M2 | feature | done | `pod-session`: `resume::move_under`, the largest move under the cap of a relay, and `Settings::under_cap` (PodUtils/podnet#756) |
| [T-1396](transport.md) | P2 | S | M1 | feature | done | `pod-ws`: `ConnectError::Ended`, a final end of a stream with no relay and no HTTP, shown in its own words (PodUtils/podssh#359) |
| [T-1397](foundation.md) | P2 | S | M0 | chore | done | `pod-testkit`: the contract of the source and the driver after podrunner `7bf541c` (the sixth port of `source-driver.md`) |
| [T-1398](fleet.md) | P2 | S | M0 | chore | done | `pod-unit`: podnet's `autostart.rs` after `34f0d30` (port review) |
| [T-1399](relay.md) | P2 | S | M2 | defect | done | `pod-quic` and `pod-relay`: a failed UDP socket of QUIC reads "no UDP socket for QUIC" with no cause, as the race of handshakes and the QUIC road say the failure with `to_string()` (PodUtils/podssh#360) |
| [T-1400](adapters.md) | P2 | S | M3 | defect | done | `pod-warp`: the failure of each door keeps the stage of the first door, so a refusal at a proxy of the second door alone is not seen by a reader that looks for the stage `Proxy` (PodUtils/podssh#360) |
| [T-1401](upkeep.md) | P2 | S | M5 | defect | done | `pod-core`: the drop of a `FileLock` only closes its descriptor, so a copy of the descriptor in a child that a spawn makes keeps the lock after the drop |
| [T-1402](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: the node looks for the relay's Close behind a failed ping only 8 frames or 200 ms ahead, so a relay that sends data first gives "the link to the relay ended with no Close" (PodUtils/podssh#360) |
| [T-1403](relay.md) | P2 | S | M2 | defect | done | `pod-e2e`: a failure of the node's target reads as "the stream under the channel failed", and the node's line does not name the target |
| [T-1404](adapters.md) | P2 | M | M3 | feature | done | `pod-cloudflare`: a capture sink of the HTTP exchanges of a tunnel, for `podnet tunnel --inspect` (PodUtils/podnet#758) |
| [T-1405](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: `reverse::operator::exchange` leaves its two tasks alive when it is dropped, so a dropped leg keeps its socket open (PodUtils/podssh#361) |
| [T-1406](relay.md) | P2 | M | M2 | defect | done | `pod-identity`: an allowlist refuses the line that `podssh keygen -y` prints, a bad line does not name the forms of a key, and a key with `routes=` alone also reaches the target with no route |
| [T-1407](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: the refusals of a pair: the body of a 403, a refusal of a new pair, a spent token of `--once`, and a doubled subject in `file_name` (PodUtils/podssh#362, ask 2) |
| [T-1408](relay.md) | P2 | S | M2 | defect | done | `pod-e2e`: `Redeem` does not say whether a bearer or a grant was refused or let in, and the node says "a grant" for a bearer (PodUtils/podssh#362, ask 3) |
| [T-1409](transport.md) | P2 | M | M1 | defect | done | `pod-tls`: a refused certificate reaches the user in rustls's `Debug` names (`Other(OtherError(CaUsedAsEndEntity))`) |
| [T-1410](relay.md) | P2 | S | M2 | defect | done | `pod-session`: a far end that closes the link before its first byte is said as one that "said nothing within 30 s" |
| [T-1411](fleet.md) | P2 | S | M8 | feature | done | `pod-release`: former signers of a moved repository, and the hint of Sigstore's roots only for a chain that failed |
| [T-1412](fleet.md) | P1 | S | M8 | defect | done | `pod-manual`: a pager program that fails at once (`PAGER=false`) leaves the text unshown, with exit 0 |
| [T-1413](foundation.md) | P3 | S | M0 | feature | done | `pod-core`: a class for an output that could not be written (exit 74, `EX_IOERR`) (PodUtils/podssh#363, ask 3) |
| [T-1414](upkeep.md) | P2 | M | M0 | chore | done | Dependabot of 2026-11-26: coturn 4.19.2, Mosquitto 2.1.4, TruffleHog 3.100.0, two actions, eight crates and saphyr-parser 0.4.1; iroh-dns 1.5.0, rand 0.10.4 in `pod-h2` and simple-dns 0.13.1 declined (GitHub #264 to #271) |
| [T-1415](services.md) | P2 | S | M5 | defect | done | `services.yml` 45603028501: the Trojan node `node-trojan-64-176-7-205` gone, and the mailbox of magic-wormhole with an HTTP 500 |
| [T-1416](relay.md) | P2 | S | M2 | defect | done | `pod-link`: the error of the loopback bind names each family, so "Address family not supported by protocol" no longer hides a refused IPv4 bind (PodUtils/podnet#776) |
| [T-1420](fleet.md) | P3 | S | M8 | chore | open | `pod-job`: the rule of a plain name of a file of a credential, shared by the source and podrunner |
| [T-1421](relay.md) | P2 | S | M2 | defect | done | `pod-core`, `pod-relay`: a line of a grant file that is not there says "No such file or directory (os error 2)" |
| [T-1422](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: the line of a mint that gave no answer says "Connection reset by peer (os error 104)" |
| [T-1423](relay.md) | P2 | S | M2 | defect | done | `pod-tls`: the error of a CA bundle names the path twice ("CA bundle /x: /x: No such file or directory") |
| [T-1424](podvm.md) | P2 | S | M6 | feature | done | `pod-hostprobe`: `Settings::emulator`, the path of the emulator that the machine legs run (PodUtils/podvm#675) |
| [T-1425](podvm.md) | P2 | S | M6 | feature | done | `pod-oci`: `Config` reads `rootfs`, and `spec::check_layers` checks the count of layers (PodUtils/podvm#677) |
| [T-1426](podvm.md) | P2 | S | M6 | defect | done | `pod-oci`: `Reference::parse` bounds the name and the tag, and refuses a path component outside docker's grammar (PodUtils/podvm#678) |
| [T-1427](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: the refusal of a missing working directory says "docker creates it" only for `run` (PodUtils/podvm#678) |
| [T-1428](podvm.md) | P3 | S | M6 | defect | done | `pod-enter`: a file where the working directory should be says "docker creates it", which is false for `run` too |
| [T-1430](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: a rule of the confinement on a tmpfs of the plan that the image does not hold is refused before the fork |
| [T-1431](transport.md) | P2 | M | M1 | feature | done | `pod-proxy`: a proxy of the scheme `https`, TLS to the proxy with the caller's trust and then CONNECT, in `Dialer` and in each dial (PodUtils/podnet#779, ask 1) |
| [T-1432](roads.md) | P2 | S | M4 | feature | done | `pod-egress`: the stand-ins of the second proxy over TLS, of a wstunnel server and of VLESS, Trojan, Shadowsocks and Wisp servers, behind the feature `standin` (PodUtils/podnet#779, ask 2; PodUtils/podnet#782, ask 2) |
| [T-1433](roads.md) | P2 | S | M4 | defect | done | `pod-iroh`: an `https` proxy goes to iroh's relay dial by its address, so TLS checks the proxy's certificate for the address and not the name |
| [T-1434](relay.md) | P3 | S | M2 | defect | done | `pod-relay`: the dial of a reverse TCP target takes a plain TCP connection only, so a proxy over TLS, on a Unix socket or at a command is refused |
| [T-1444](upkeep.md) | P1 | S | M5 | defect | done | `pod-core`: `a_path_that_is_there_is_never_opened_truncated_or_removed` fails on Windows: a file made at the name of a directory gives "Access is denied", not `AlreadyExists` |
| [T-1445](upkeep.md) | P1 | S | M5 | defect | done | `pod-tpm`: two tests of `tests/socket.rs` fail on macOS: `set_read_timeout` on a stream whose peer closed gives an error, so the call says `Unavailable`, not `Protocol` |
| [T-1446](upkeep.md) | P1 | S | M5 | defect | done | `pod-warp`: `warp_exec_finds_warp_up_of_another_state_directory` fails on macOS: its socket path is longer than 104 bytes |
| [T-1447](upkeep.md) | P1 | S | M5 | defect | done | `nightly.yml`: the step of the doc tests runs the doc tests of `pod-h2`, which name `h2` and not `pod_h2`, so 41 fail on each system |
| [T-1450](relay.md) | P2 | M | M2 | defect | done | `pod-session`: the window of a link bounds the payload in flight, not the bytes of its records, so small records pass the relay's hold for a slow receiver and the cap of a leg |
| [T-1451](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: `Offer::fit` moves at three quarters of the cap with a window of an eighth, which `pod_session::resume::move_under` does not allow |
| [T-1452](relay.md) | P3 | S | M2 | defect | done | `pod-session`: a window under 64 KiB waits 200 ms for each window, as the far end acknowledges each 64 KiB or after 200 ms |
| [T-1453](fleet.md) | P3 | S | M8 | chore | open | `pod-control`: take `pod_core::sockopt::shut_needs_no_limit` in place of `frame::shut_needs_no_timeout`, a twin of it |
| [T-1460](fleet.md) | P3 | S | M8 | defect | open | `pod-unit`: an install accepts a program in a directory that the host clears at a reboot or a logout, so the unit fails after the next reboot |
| [T-1463](upkeep.md) | P3 | M | M5 | chore | open | `pod-core`: no check stops a new `to_string()` or `{}` of a `Failure` that drops its cause, and the `{}` of a `Failure` in a `format!` was not searched |
| [T-1473](relay.md) | P3 | S | M2 | chore | done | `pod-relay`: `grant::openssh_public` and `grant::parse_public` are a second encoder and reader of OpenSSH's public line of an Ed25519 key |
| [T-1474](transport.md) | P2 | S | M1 | defect | done | `pod-dns`: after the plain certificate words of T-1409, the line of a name that does not resolve shortens the second cause to "could not connect" |
| [T-1480](upkeep.md) | P3 | S | M5 | chore | done | three crates keep their own guard that aborts a tokio task on drop |
| [T-1484](upkeep.md) | P3 | M | M0 | chore | done | `pod-iroh`: the move to iroh 1.5, iroh-dns 1.5 and simple-dns 0.13 together |
| [T-1488](relay.md) | P3 | S | M2 | defect | done | `pod-link`: the line of the loopback bind keeps " (os error 13)" after the rule of T-1421 |
| [T-1500](podvm.md) | P2 | M | M6 | feature | done | `pod-guest`: `ext4::write_empty`, an empty ext4 file system in a sparse file with no tool of the host (PodUtils/podvm#680) |
| [T-1504](transport.md) | P3 | S | M5 | defect | open | `live.yml` 45797952128: the upload of temp.sh answered HTTP 500 |
| [T-1505](roads.md) | P2 | S | M4 | feature | done | `pod-acme`: the contacts of the account, sent in newAccount, a refused contact named |
| [T-1506](roads.md) | P2 | M | M4 | feature | done | `pod-acme`: a stand-in of an ACME CA behind the feature `standin` |
| [T-1507](adapters.md) | P2 | S | M3 | feature | done | `pod-cloudflare`: the capture names the ingress rule that matched and the hostname of the visitor (PodUtils/podnet#781) |
| [T-1508](adapters.md) | P2 | S | M3 | defect | done | `pod-cloudflare`: an exchange that the capture started always ends, also when the chunk decoder refuses the request body (PodUtils/podnet#781) |
| [T-1513](services.md) | P2 | S | M5 | defect | done | `services.yml` 45805546683: the Tailscale DERP region 24 gone, and the runner pin of GitHub Actions past 30 days with no newer release |
| [T-1516](roads.md) | P3 | S | M4 | chore | done | `pod-derp`: the derper tests read `PODSSH_DERP_TEST_*`, and the adoption map says that podnet has no DERP road (PodUtils/podnet#783) |
| [T-1517](upkeep.md) | P2 | S | M5 | chore | done | `pod-core`: podssh's words of an I/O error with no "(os error N)" in the files of the cache and in `text.rs` (port of podssh's T-952) |
| [T-1518](foundation.md) | P2 | S | M0 | chore | done | `pod-guest`: the parts of podvm's `ext.rs` for a disk of the tree of an image, after `a00e3a4` (port) |
| [T-1519](upkeep.md) | P2 | S | M5 | chore | done | `pod-gzip`: podvm took `Members` at `04c8b7f`, and the block of `SOURCES` has no `taken` line |
| [T-1520](foundation.md) | P2 | S | M0 | chore | done | `pod-testkit`: the contract of the source and the driver after podrunner `7e79860` (the seventh port of `source-driver.md`) |
| [T-1521](fleet.md) | P2 | S | M0 | chore | done | `pod-unit`: podssh's words of an I/O error with no "(os error N)" in podssh's node install after `9f788985` (port) |
| [T-1522](podvm.md) | P3 | M | M6 | feature | done | `pod-guest`: podvm's writer of a read-only ext4 disk of the tree of an image stays in podvm (podvm `a00e3a4`) |
| [T-1525](roads.md) | P2 | M | M4 | feature | done | `pod-egress`: a Wisp road that opens a new connection on the next dial after its connection ended, with a bound on the tries and a backoff (PodUtils/podnet#782, ask 1) |
| [T-1526](roads.md) | P2 | M | M4 | feature | done | `pod-egress`: a Shadowsocks node that a key file builds whole (an Outline key with a `wss://` URL), and the salt prefix of Outline's keys (PodUtils/podnet#782, ask 3) |
| [T-1527](roads.md) | P2 | S | M4 | feature | done | `pod-egress`: the password extension of Wisp v2, from a secret of the caller (PodUtils/podnet#782, ask 4) |
| [T-1528](roads.md) | P3 | S | M4 | feature | done | `pod-egress`: a wait for the answer of a VLESS server that does not delay a protocol where the client speaks first (PodUtils/podnet#782, ask 5) |
| [T-1529](fleet.md) | P1 | S | M8 | feature | done | `pod-job`: the limits that a unit got, as `unit.limits` in `run-report.v1` (PodUtils/podrunner#367) |
| [T-1530](fleet.md) | P1 | M | M8 | feature | done | `pod-testkit`: `container:` and `services:` jobs and the step logs of a job in the fake of GitHub (PodUtils/podrunner#373) |
| [T-1531](roads.md) | P2 | S | M4 | feature | done | `pod-egress`: a parser of a Trojan request on the accept side (PodUtils/podnet#785, ask 1) |
| [T-1532](roads.md) | P3 | S | M4 | feature | done | `pod-egress`: the accept-side API of Shadowsocks: `Decoder::salt` and the docs of `parse_address` and `Decoder::new` (PodUtils/podnet#785, ask 2) |
| [T-1540](fleet.md) | P1 | S | M8 | feature | done | `pod-actions-store`: `resolve` takes an `except` list at each depth of a composite action (PodUtils/podrunner#379) |
| [T-1541](fleet.md) | P1 | S | M8 | feature | done | `pod-actions-store`: the owner and the name of an action match with no case (PodUtils/podrunner#380) |
| [T-1542](fleet.md) | P1 | S | M8 | feature | done | `pod-actions-store`: `uses: $/PATH` in a composite action is the repository and the ref of that action (PodUtils/podrunner#381) |
| [T-1550](fleet.md) | P1 | S | M8 | feature | done | `pod-job`: the causes of `no_tier_served`, as `no_tier_served_causes` in `status.v1` (PodUtils/podrunner#375) |
| [T-1560](podvm.md) | P1 | M | M6 | defect | done | `pod-enter`: the namespace rung enters the tree with `pivot_root`, and the payload of uid 0 gets a nested user and mount namespace, so it cannot leave the tree or remount a `:ro` volume (PodUtils/podvm#695, asks 1 to 4) |
| [T-1561](podvm.md) | P1 | S | M6 | feature | done | `pod-enter`: `Plan::read_only_root`, a read-only root of the namespace rung (PodUtils/podvm#695, ask 5) |
| [T-1580](podvm.md) | P2 | S | M6 | feature | done | `pod-oci`: no `GET /v2/` ping, so `podvm login` checks no password (PodUtils/podvm#692, ask 1) |
| [T-1581](podvm.md) | P2 | S | M6 | feature | done | `pod-supervise`: the exit code of a failed spawn of the entry is text, so podvm puts a marker in it (PodUtils/podvm#692, ask 3) |
| [T-1582](podvm.md) | P2 | S | M6 | feature | done | `pod-rootfs`: the completion writes `/etc/hosts` each time, so an `exec` loses the edits of the payload (PodUtils/podvm#692, ask 4) |
| [T-1583](podvm.md) | P2 | S | M6 | feature | done | `pod-extract`: no reader of the extended attributes of a path, so podvm keeps its own with a bound of 4096 bytes (PodUtils/podvm#683) |
| [T-1600](upkeep.md) | P1 | S | M5 | defect | done | `pod-core`, `pod-relay`: two tests take the error codes and the words of Linux, and fail on Windows and macOS |
| [T-1601](relay.md) | P2 | S | M2 | defect | done | `pod-session`: `a_cap_of_1_mib_takes_a_smaller_window` fails on a target of 32 bits: `after_mark(usize::MAX)` does not saturate there |
| [T-1610](podvm.md) | P2 | S | M6 | feature | done | `pod-enter`: the walk in a root refuses a `..` at the root, so podvm's `cp` cannot resolve a path as docker does (PodUtils/podvm#684) |
| [T-1611](podvm.md) | P2 | S | M6 | feature | done | `pod-enter`: `TmpfsMount` has no mode, so podvm refuses `--tmpfs P:mode=M,size=N` (PodUtils/podvm#692, ask 2) |
| [T-1612](podvm.md) | P1 | M | M6 | feature | done | `pod-enter`: no overlay kind of volume in `Plan::volumes`, so podvm mounts `-v HOST:GUEST:overlay` in a namespace step of its own (PodUtils/podvm#689) |
| [T-1613](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: the namespace rung of a caller in a user namespace binds no device of the host, so the image keeps regular files at `/dev/null` (PodUtils/podvm#689, PodUtils/podvm@T-2107) |
| [T-1635](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: a join holds the descriptors of the caller and stays dumpable in the user namespace of the payload, so a payload of uid 0 opens the host's root through `/proc/PID/fd` |
| [T-1636](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: a payload of kuid 0 under the lock writes `/proc/sys` and `/proc/sysrq-trigger` of the host |
| [T-1637](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: the fallback of the namespace rung to chroot runs a payload of uid 0 with no pivot and no lock, and the image chooses it with no `/tmp` |
| [T-1638](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: host root cannot raise a hard limit of the payload after the lock |
| [T-1639](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: the read-only root keeps `/dev` of the image writable on the disk |
| [T-1640](podvm.md) | P2 | S | M6 | docs | done | `pod-enter`: more hosts refuse the pivot than call C991 names |
| [T-1641](podvm.md) | P3 | S | M6 | defect | done | `pod-enter`: the small defects of the lock and of the read-only root (EINTR, SIGPIPE, the proc of the maps, the ambient set, the recursive bind) and the cases that the tests lack |
| [T-1650](upkeep.md) | P1 | M | M8 | chore | done | agent tooling: the start, the watchers and the role table for Gemini / Antigravity Cloud (PodUtils/podnet#799) |
| [T-1651](upkeep.md) | P3 | S | M8 | chore | open | CI and `scripts/agent/check.sh`: lint each workflow with a pinned actionlint |
| [T-1652](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: `ns_user::tests::a_join_and_the_entry_with_no_chroot_take_no_nested_namespace` fails on the runners of GitHub and in each emulated nightly job |
| [T-1653](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: `userland::runpath::tests::the_platform_of_glibc_follows_its_rule` gives no platform on the x86_64 runner and the arm64 nightly job |
| [T-1654](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: `ns_tmpfs::tests::an_entry_that_cannot_mount_refuses_a_tmpfs_by_name` unwraps `Errno(38)` in the emulated nightly jobs |
| [T-1655](fleet.md) | P2 | S | M8 | defect | done | `pod-manual`: `pager::tests::pager_false_writes_the_text_with_no_pager_after_one_line` writes no text in the i686 nightly job |
| [T-1656](podvm.md) | P1 | S | M6 | defect | done | `plants.yml`: the plants `enter-pipe-on-a-passed-number` and `enter-pass-onto-the-root` are not caught on the runner |
| [T-1657](upkeep.md) | P1 | S | M5 | defect | done | `deny.yml` is red: RUSTSEC-2026-0620, the AVX-512 backend of `curve25519-dalek` 4.1.3 and 5.0.0 |
| [T-1658](upkeep.md) | P1 | M | M5 | chore | done | `upstream.yml` is red: the sources of `pod-core`, `pod-guest`, `pod-testkit` and `pod-unit` changed in podssh, podvm and podrunner |
| [T-1659](upkeep.md) | P2 | S | M5 | chore | done | `upstream.yml` is red: the community mirror `https://zig.karearl.com/zig` left the list of ziglang.org |
| [T-1660](services.md) | P2 | S | M5 | defect | done | `services.yml`: `hostc` now holds `PROTOCOL_VERSION = 6`; the watch holds 5 |
| [T-1661](services.md) | P2 | S | M5 | measurement | done | `services.yml`: four services gave no answer or a 503 (openwebtorrent-tracker, litterbox, quad9-doh, node-xhttp-193-160-208-240) |
| [T-1662](fleet.md) | P2 | L | M8 | feature | open | `pod-converge`: a manifest, plan and diff engine of four classes for podinit and its siblings (GitHub #275) |
| [T-1663](fleet.md) | P2 | L | M8 | feature | open | `pod-sysinfo`: the census of the OS, the hardware, the disks, cgroup `memory.low` and the listeners, in Rust alone (GitHub #275) |
| [T-1664](fleet.md) | P2 | M | M8 | feature | done | `pod-broker`: the swap of a secret held to its host, port, path and header; no redirect; one name across CONNECT, SNI and Host; a pinned resolve; a streamed scrub (GitHub #276) |
| [T-1665](fleet.md) | P2 | M | M8 | feature | partial | `pod-broker`: a run under `DynamicUser=yes`, a control socket that checks `SO_PEERCRED`, and a socket of each box (GitHub #276) |
| [T-1666](fleet.md) | P2 | L | M8 | feature | open | An inference translator in Rust for `/v1/messages`, `/v1/responses`, `/v1/chat/completions` and `/v1/models` (GitHub #276) |
| [T-1667](fleet.md) | P2 | M | M8 | feature | open | `pod-unit`: OpenRC, runit and s6 services; systemd `.mount`, `.swap` and drop-ins; an nftables unit with no cycle; an fstab block; a `restorecon` hook (GitHub #277) |
| [T-1668](fleet.md) | P2 | S | M8 | feature | open | The installers: a body that runs only when the stream is whole, a check of the binary before it runs, a check of a signed offline bundle, a check of secret files (GitHub #277) |
| [T-1669](fleet.md) | P2 | S | M8 | feature | open | `pod-release`: a CA bundle of the host or of `--ca-bundle` for a proxy that opens TLS, with no switch that turns the check off (GitHub #277) |
| [T-1670](relay.md) | P2 | M | M2 | feature | open | `pod-relay`: the sans-IO types of a sliding renewal of a pair and of a `bootstrap-pair` lease of one use (GitHub #277) |
| [T-1671](fleet.md) | P3 | L | M8 | research | done | A distribution of PodUtils, its own kernel and userland for each rung of podvm: a new sibling project (GitHub #278) |
| [T-1672](podvm.md) | P2 | M | M6 | feature | done | `pod-guest`: the closure of the modules of a driver list from the text of `modules.dep` and `modules.builtin`, with compressed modules (PodUtils/podvm#697) |
| [T-1673](foundation.md) | P2 | S | M5 | feature | done | `pod-core`: one bounded parser of the number of a flag, with one refusal line (PodUtils/podvm#698) |
| [T-1674](podvm.md) | P2 | M | M6 | feature | done | `pod-enter` and `pod-supervise`: the argv and the environment of the payload as bytes, so that a word that is not UTF-8 reaches `execve` (PodUtils/podvm#701) |
| [T-1675](podvm.md) | P2 | M | M6 | feature | done | A shared crate for docker's `--format` templates, a bounded part of Go's text/template (PodUtils/podvm#703) |
| [T-1676](podvm.md) | P2 | M | M6 | feature | done | `pod-guest`: take podvm's ext4 writer of a root disk from an image tree (PodUtils/podvm#705, ask 1) |
| [T-1677](podvm.md) | P2 | S | M6 | feature | done | `pod-guest`: take podvm's qcow2 writer of a raw disk (PodUtils/podvm#705, ask 2) |
| [T-1678](podvm.md) | P2 | S | M6 | defect | done | `pod-hostprobe`: the census names the paths of a test fixture in the lines of `probe` and `doctor` (PodUtils/podvm#708) |
| [T-1679](podvm.md) | P2 | S | M6 | defect | done | `pod-supervise`: a list of the containers that needs no lock, so that `ps -a` works on a read-only store (PodUtils/podvm#709) |
| [T-1680](transport.md) | P2 | S | M1 | defect | done | `pod-proxy`: a TLS peer that says nothing gives `Stage::Connect` in place of `Stage::Tls` (PodUtils/podnet#800, ask 1) |
| [T-1681](roads.md) | P2 | S | M4 | defect | done | `pod-derp`: `far::home` tries each DERP server after a failure of the proxy hop, and gives each cause again (PodUtils/podnet#800, ask 2) |
| [T-1682](foundation.md) | P2 | S | M5 | defect | done | `pod-core`: `names::check_node_name` takes upper-case ASCII letters, which the relay refuses with HTTP 400 (PodUtils/podnet#800, ask 3) |
| [T-1683](adapters.md) | P2 | S | M3 | defect | done | `pod-warp`: `files::check_private_as` gives `Class::Config` (exit 78) for a loose mode or a foreign owner of an identity file (PodUtils/podnet#800, ask 4) |
| [T-1684](adapters.md) | P2 | M | M3 | defect | done | `pod-warp`: a reset of an idle MASQUE TCP connection is seen only when a client sends a packet (PodUtils/podnet#802, ask 1) |
| [T-1685](adapters.md) | P2 | S | M3 | measurement | done | `pod-cloudflare`: one connection of a quick tunnel by default, as cloudflared, against the 530 answers that podnet saw with two (PodUtils/podnet#802, ask 2) |
| [T-1686](transport.md) | P2 | S | M1 | feature | done | `pod-services`: a service and a watch of the kind `irc` (PodUtils/podnet#803, ask 1) |
| [T-1687](transport.md) | P3 | M | M1 | feature | partial | `pod-services-watch`: the watch of the third-party roads from more than one network, with new verified dates for five kinds (PodUtils/podnet#803, ask 2) |
| [T-1688](adapters.md) | P2 | M | M3 | defect | done | `pod-warp`: the L4 door opens a `cf-connect-ip` session on stream 0 first, and each flow takes an IP literal (PodUtils/podnet#804, ask 1) |
| [T-1689](adapters.md) | P2 | S | M3 | defect | done | `pod-warp`: `identity::warp_plus_label` follows the closed set of account types of `warp-svc` (PodUtils/podnet#804, ask 2) |
| [T-1690](adapters.md) | P3 | S | M3 | feature | done | `pod-warp`: `device::Account` keeps `managed` and `organization` of a team account (PodUtils/podnet#804, note 3) |
| [T-1691](roads.md) | P2 | S | M4 | defect | done | `pod-egress`: `ForwarderError::line` carries "(os error N)" (PodUtils/podssh#368, ask 1) |
| [T-1692](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: `read_file` and `read_operator_file` put the path before the words of the system, so a caller names the file twice (PodUtils/podssh#368, ask 2) |
| [T-1693](transport.md) | P2 | S | M1 | feature | done | `pod-dns`: the cause of each source of a name that does not resolve as a kind, not as one joined line (PodUtils/podssh#368, ask 3) |
| [T-1694](relay.md) | P2 | M | M2 | feature | done | `pod-e2e`, `pod-session`, `pod-relay`: chunks of 8 KiB on a slow link, so that an echo does not wait behind a frame of 64 KiB (PodUtils/podssh#369, ask 1) |
| [T-1695](fleet.md) | P3 | S | M8 | defect | done | `pod-unit`: `Unit::state_dir` takes 64 characters while `Unit::name` takes 200 (PodUtils/podssh#369, ask 2) |
| [T-1696](foundation.md) | P2 | M | M0 | feature | open | `pod-todo`: `cargo todo archive` moves the done entries out of the area files into an archive that the checker still reads |
| [T-1697](foundation.md) | P1 | S | M0 | feature | done | `pod-todo`: the title `[test machine] requested` gives the kind `request`, whose block words fit each ask to the operator (#279, item 1) |
| [T-1698](foundation.md) | P1 | S | M5 | feature | done | the setup of a test machine: `scripts/test-machine.sh` with podssh, and the item of `docs/session-protocol.md` (#279, item 3) |
| [T-1699](foundation.md) | P1 | S | M5 | chore | done | a blind trial of the test-machine request: a worker with the documents alone asks for a machine and builds on it (#279) |
| [T-1700](upkeep.md) | P2 | S | M0 | defect | done | `scripts/agent/watch.py`: a title `(to podvm, podcrates)` or `(to podvm and podcrates)` is not meant for podcrates |
| [T-1710](podvm.md) | P3 | S | M6 | defect | open | `pod-enter`: the raise of a hard limit and the final limits report the same step, so a refusal does not tell which call failed |
| [T-1720](upkeep.md) | P2 | M | M5 | chore | open | Drop the ignore of RUSTSEC-2026-0620: move the holders of `curve25519-dalek` 4.1.3 to dalek 5 |
| [T-1730](podvm.md) | P1 | S | M6 | defect | done | `pod-hostprobe`: `binfmt::find_for_header` in a named directory, and `machine_for` tells ppc64 from ppc64le (PodUtils/podvm#719, ask 1) |
| [T-1731](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: `binfmt::arch` (one table of the foreign architectures) and `binfmt::register` in a user namespace of the caller (PodUtils/podvm#719, ask 2) |
| [T-1732](podvm.md) | P3 | M | M6 | feature | done | `pod-enter`: the namespace rung registers the qemu of a foreign image after its user namespace and before the chroot (PodUtils/podvm#719, ask 3) |
| [T-1733](fleet.md) | P1 | S | M8 | feature | done | `pod-actions-workflow`: an error of evaluation of one job ends that job with a reason, not the run (PodUtils/podrunner#383) |
| [T-1734](foundation.md) | P1 | M | M5 | chore | done | a second blind trial of the test machines: large transfers, cut lanes, expiry and the other failures of unattended work |
| [T-1735](foundation.md) | P2 | S | M5 | feature | done | `scripts/test-machine.sh`: the fields of spec 2 and the reply block of #279 |
| [T-1736](podvm.md) | P1 | S | M6 | defect | open | `ci`: the root path of `tests/locked.rs` skips on the runner: `root-enter-confine-tests.sh` keeps AppArmor's rule on user namespaces |
| [T-1737](podvm.md) | P3 | S | M5 | defect | done | `watch.py`: an old closed issue that the sync edits shows as `NEW issue` |
| [T-1738](foundation.md) | P1 | S | M5 | feature | done | `scripts/test-machine.sh` and item 7 ready for the sibling projects: the gaps of the second blind trial |
| [T-1739](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: the test of a join that is not dumpable misses its window once under load ("no try of 40 stopped the child") |
| [T-1740](services.md) | P2 | S | M5 | defect | done | podssh: the hostc carrier sends `hostc-protocol: 6` and stops at the close code 4002 |
| [T-1741](services.md) | P2 | S | M5 | measurement | open | `services.yml` 46724439663: `leastauthority-mailbox` and `leastauthority-transit` fail the TLS handshake |
| [T-1742](services.md) | P3 | S | M5 | chore | open | `pod-services-watch`: the kind `proxy-banner` has no service of the catalog: a live public proxy node, or the removal of the kind |
| [T-1750](upkeep.md) | P2 | S | M5 | chore | done | `upstream.yml`: the podssh reader of the variables changed after the pin of `pod-manual` (podssh `3d7a04ab`) |
| [T-1760](foundation.md) | P3 | S | M5 | defect | done | `scripts/test-machine.sh`: the replies after the first 100 comments of an issue are not read |
| [T-1780](fleet.md) | P2 | S | M8 | defect | done | `pod-actions-workflow`: an error of the outputs of a called workflow leaves its call running, and the run never ends |
| [T-1810](podvm.md) | P3 | S | M6 | feature | done | `pod-extract`: no reader of its sidecar `.meta.jsonl`, so the owners, the modes and the unset attributes of a disk of a tree come from podvm's parser |
| [T-1830](transport.md) | P3 | S | M1 | defect | done | `pod-ws`: `ConnectError` has no cause, so a reader of the chain of a failure does not find its `DialError` or its error of I/O |
| [T-1840](transport.md) | P2 | S | M1 | feature | done | `pod-proxy`: `DialError::Resolve` keeps the line of the resolver and drops its typed cause, so the kinds of `pod_dns::Unresolved` do not reach a consumer that dials |
| [T-1841](fleet.md) | P3 | S | M8 | chore | done | `scripts/ci/tpm-tests.sh` does not ask for the lines of the owner's password (T-1381), and the test of the simulator of the reference did not run |
| [T-1850](foundation.md) | P3 | S | M5 | defect | done | No check runs the self-test of `scripts/issue-sync.py` on a clean tree |
| [T-1860](services.md) | P1 | M | M6 | feature | done | `pod-services`: static-pkgs `qemu-11.1.3.1` (the qemu-user emulators and the foreign guests), the service `static-pkgs-node` and the service `podos-kernels` (PodUtils/podvm#720) |
| [T-1861](fleet.md) | P1 | S | M5 | feature | done | `pod-release` and the release index: the release tags `NAME-VERSION` of static-pkgs (PodUtils/static-pkgs#3) |
| [T-1862](transport.md) | P1 | S | M1 | defect | done | `pod-tls`: the key exchange group secp384r1 in the provider, for the wormhole servers of Least Authority (PodUtils/podssh#376) |
| [T-1863](transport.md) | P3 | M | M2 | feature | open | `pod-netstack`: a TUN pump and ICMP echo as a flow (PodUtils/podssh#378, ask 1) |
| [T-1864](services.md) | P3 | S | M5 | chore | done | `scripts/test-machine.sh`: the usage names `OWNER/REPO#N`, a word that the placeholder check of podvm flags (PodUtils/podvm#723) |
| [T-1865](upkeep.md) | P1 | S | M5 | defect | done | `plants.yml`: the shards 0 and 2 meet their limit of 60 minutes |
| [T-1866](upkeep.md) | P2 | S | M5 | defect | done | `vmess-interop.yml` builds the test `vmess` with no feature `standin`, which the test requires |
| [T-1867](upkeep.md) | P1 | S | M5 | defect | done | `deny.yml`: `pin-project-lite` 0.2.17 is yanked |
| [T-1868](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: the test of the chunk of the operator's input asks a large frame of the default, which a socket does not promise |
| [T-1869](upkeep.md) | P1 | S | M5 | defect | done | the gates of `eea6387`: the static probe on Windows and the plant of the byte budget of the layer |
| [T-1870](adapters.md) | P2 | S | M3 | defect | done | `pod-warp`: the test of an idle session that a proxy cut reads the count of the reconnects before `Live` writes it |
| [T-1871](upkeep.md) | P1 | S | M5 | defect | done | `plants.yml`: a group of plants heavier than its share (the relay group) needs a limit of 90 minutes for its shard |
| [T-1895](podvm.md) | P3 | M | M6 | feature | done | `pod-enter`: a program name that is not UTF-8 does not resolve on the ladder and on the entry with no chroot |
| [T-1896](foundation.md) | P3 | S | M5 | chore | done | `pod-warp` and `pod-netlab`: the number of a flag through `pod_core::number`, not a parser of their own |
| [T-1900](transport.md) | P3 | S | M1 | defect | done | `pod-derp`: `at_proxy` reads `ConnectError::Dial` by name, and the chain holds the dial now |
| [T-1905](podvm.md) | P3 | S | M6 | feature | done | A release of podcrates carries gVisor's `runsc` and `gvisor-bin/` as a mirror of the pinned fetch |
| [T-1906](podvm.md) | P3 | M | M6 | feature | done | `pod-release`: the pinned fetch of a tool does not resume a broken download |
| [T-1910](podvm.md) | P3 | S | M6 | chore | done | `pod-gotmpl`: a fuzz target of the parser and the evaluator in `fuzz/` |
| [T-1911](podvm.md) | P3 | M | M6 | defect | done | `pod-gotmpl`: the evaluator copies the value of each field it reads |
| [T-1912](podvm.md) | P3 | M | M6 | feature | done | `pod-gotmpl`: `if`, `with` and `else` (PodUtils/podvm#703, the next part) |
| [T-1915](services.md) | P3 | S | M5 | chore | done | `pod-services`: a new read of the Syncthing pool by call C104, for a new date of `syncthing-relay` |
| [T-1916](services.md) | P3 | M | M5 | feature | open | `services.yml`: a run of the third-party roads from a second network, each result with its network |
| [T-1920](fleet.md) | P3 | S | M8 | defect | done | `pod-tpm`: the harness of the simulator of the reference checks its command port and not its platform port, and one run of the lane waited 20 s for the platform port |
| [T-1925](podvm.md) | P3 | S | M6 | feature | done | `pod-enter`: the user namespace of the rung of a host root maps one id, so each other owner of the image shows as 65534 |
| [T-1930](relay.md) | P3 | S | M2 | defect | done | `pod-relay`: a roost's check of the SSH version line refuses a target through a proxy that gives no plain TCP connection |
| [T-1935](podvm.md) | P3 | S | M6 | chore | blocked | `pod-services`: a watch of the mirror endpoints of `gvisor-release` after the tag v0.88.0 |
| [T-1940](foundation.md) | P1 | S | M5 | chore | done | the test machines follow https://eph.ajam.dev/llms.txt |
| [T-1941](foundation.md) | P3 | S | M5 | chore | done | no check runs shellcheck on `scripts/test-machine.sh` and its self-test |
| [T-1945](podvm.md) | P3 | S | M6 | defect | open | `pod-enter`: a host root with a qemu and a PID namespace cannot raise a hard limit of its plan |
| [T-1955](relay.md) | P1 | S | M2 | defect | done | `pod-relay`: the handover of a session of `Routed` fails since its target is a `pod_proxy::Stream` |
| [T-1956](upkeep.md) | P3 | S | M5 | chore | open | Three twins of `pod_core::Prefixed`: a stream that gives back the bytes that a reader took |
| [T-1957](upkeep.md) | P2 | S | M5 | defect | open | Two test binaries take a third of the riscv64 shards of `nightly.yml`: `modes` of `pod-term` and `pairing` of `pod-offline` |
| [T-1958](upkeep.md) | P1 | S | M5 | chore | done | `codegraph.py dups` fails on `main`: `carries` of the tests through a proxy over TLS is in two files |
| [T-1959](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: a caller in its own user namespace gets a new devpts instance since `v0.87.0`, so the pty that it opened for the payload has no name there (PodUtils/podvm#736) |
| [T-1960](upkeep.md) | P1 | S | M5 | chore | done | `upstream.yml` is red: the sources of `pod-core`, `pod-gsr` and `pod-unit` changed in podssh, gsocket and podnet |
| [T-1961](adapters.md) | P2 | M | M3 | feature | done | `pod-cloudflare`: the QUIC leg of the stand-in edge (PodUtils/podnet#825) |
| [T-1962](upkeep.md) | P2 | S | M0 | chore | done | Dependabot of 2026-12-03: TruffleHog 3.100.1, cosign-installer 4.1.4 and five crates; env_logger 0.11.12 in `pod-h2` declined (GitHub #289 to #293) |
| [T-1963](upkeep.md) | P2 | S | M5 | defect | open | Tests of `pod-core` and `pod-enter` fail when `TMPDIR` is a long path |
| [T-1964](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: two plants of T-1641 are missed since their tests are gone, and `plant-each.sh` calls a run of 0 tests MISSED |
| [T-1965](foundation.md) | P2 | S | M5 | defect | done | `pod-core`: `http1::Exact` takes a head of its limit and 1 byte (PodUtils/podnet#826) |
| [T-1966](relay.md) | P2 | M | M2 | feature | done | `pod-link`: a bounded delay (`linger`) in the writer of a link, so that small writes share a record (PodUtils/podnet#827) |
| [T-1967](relay.md) | P2 | M | M2 | feature | done | `pod-relay`: a relay list that reads the pool again when the pool file changes (PodUtils/podnet#828) |
| [T-1968](relay.md) | P2 | S | M2 | feature | done | `pod-relay`: `Cache::peek_all` lists each cached relay token with no token (PodUtils/podnet#829) |
| [T-1969](relay.md) | P1 | S | M2 | defect | done | `pod-relay`: the input that came before `ready` goes in frames of 64 KiB, not of the chunk of the operator |
| [T-1970](adapters.md) | P2 | S | M3 | feature | done | `pod-warp`: retry an HTTP 5xx of an idempotent WARP API call one time on the same host (PodUtils/podnet#830) |
| [T-1971](fleet.md) | P3 | S | M8 | defect | done | `pod-unit`: the root check names Windows on each platform, and the probe runs `launchctl` on Linux (PodUtils/podnet#864) |
| [T-1972](foundation.md) | P2 | S | M5 | defect | done | `pod-core`: one refusal of a proxy is named two times in `Failure::chain` (PodUtils/podnet#865) |
| [T-1973](relay.md) | P2 | S | M2 | defect | done | `pod-link`: a refused TCP listen names the loopback probe, not the address of the listen (PodUtils/podnet#866) |
| [T-1974](relay.md) | P2 | S | M2 | defect | done | `pod-cover`: the cover script skips an unknown key, and its faults do not name their key (PodUtils/podnet#867) |
| [T-1975](roads.md) | P2 | M | M4 | feature | done | `pod-iroh`: a lossy loopback harness to measure keys and echoes on the iroh road; QUIC datagrams only if the measure asks (PodUtils/podssh#387) |
| [T-1976](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: the entry makes the mount points of its device binds in a volume of the caller at `/dev` (PodUtils/podvm#737) |
| [T-1977](upkeep.md) | P1 | L | M5 | feature | partial | The post-quantum plan of PodUtils/podcrates#294: hybrid key exchange first, then hybrid signatures and release co-signatures |
| [T-1978](roads.md) | P1 | S | M4 | defect | done | `pod-egress`: the Wisp stand-in registers a connection after its CONTINUE, so `Stand::end_all` can miss it and `wisp_more` fails on a busy runner |
| [T-1979](upkeep.md) | P1 | S | M5 | defect | done | `pod-enter`: two unit tests share one scratch directory, and `ci` fails at random |
| [T-2030](roads.md) | P3 | M | M4 | feature | open | `pod-iroh`: QUIC datagrams beside the session's stream, named in the layer's features, when podssh's measure asks (PodUtils/podssh#387) |
| [T-2040](relay.md) | P1 | S | M2 | defect | done | `pod-hold`: `spawn::start` waits for the exec before it gives back the listener, so a stopped call of the child before its `execve` deadlocks (PodUtils/podnet#817) |
| [T-2041](foundation.md) | P2 | S | M5 | feature | done | `pod-core`: the deny list of addresses and names with no broker, with a mode that denies each IPv4-mapped and NAT64 net (PodUtils/podnet#816, ask 1) |
| [T-2042](transport.md) | P1 | S | M1 | feature | done | `pod-proxy`: a check of each resolved address before the connect of a `Dialer` (PodUtils/podnet#816, ask 2) |
| [T-2043](fleet.md) | P3 | S | M8 | feature | done | `pod-hostprobe`: parsers of the networks of a host: the nameservers of `resolv.conf`, the connected nets of the route tables, and the cloud by DMI (PodUtils/podnet#816 ask 3, PodUtils/podssh#381 ask 4) |
| [T-2044](relay.md) | P3 | M | M2 | feature | done | The IRC client codec of podnet's third-party road, with its loopback stand-in (PodUtils/podnet#819, ask 1) |
| [T-2045](relay.md) | P3 | M | M2 | feature | done | The Syncthing Relay Protocol v1 codec of podnet's third-party road, with its stand-in (PodUtils/podnet#819, ask 2) |
| [T-2046](roads.md) | P2 | M | M4 | feature | done | `pod-egress`: a stand-in proxy that refuses IP literals, maps names, and has plain TCP, SOCKS5 and MITM TLS faces (PodUtils/podnet#820) |
| [T-2047](relay.md) | P2 | S | M2 | feature | done | `pod-relay`: a session budget in `Settings` that `byte_budget`, `meter_for` and the edge leg of `pod-cloudflare` read (PodUtils/podnet#821) |
| [T-2048](roads.md) | P3 | M | M4 | feature | partial | `pod-relay-serve`: a state file that a second host of the deployment reads, so that it serves the pairs of the first (PodUtils/podnet#822, asks 1, 2 and 5) |
| [T-2049](roads.md) | P3 | M | M4 | feature | partial | `pod-relay-serve` and `pod-relay`: the renewal of a pair with the node token, and the expiry of each token (PodUtils/podnet#822, asks 3 and 4) |
| [T-2050](relay.md) | P2 | M | M2 | feature | done | `pod-link` and `pod-session`: a link profile from which each timeout comes, with the profiles `default` and `degraded` (PodUtils/podnet#823) |
| [T-2051](relay.md) | P2 | M | M2 | feature | done | `pod-offline`: a queue of jobs over the spool, run one time with no shell and collected by id (PodUtils/podnet#824) |
| [T-2052](relay.md) | P2 | S | M2 | defect | done | `pod-link`: the text of a key that the pin refused names the key two times and keeps a Debug dump as its source (PodUtils/podnet#868, ask 1) |
| [T-2053](relay.md) | P2 | S | M2 | defect | done | `pod-link`: `pin::of_failure` hides the `Failure` of the way out from the error chain, and a failed resolution reads as a connect (PodUtils/podnet#868, ask 2) |
| [T-2054](relay.md) | P2 | S | M2 | defect | done | `pod-link`: the udp and quic dials wait 10 s after an ICMP refusal, since they send from a socket that is not connected (PodUtils/podnet#868, ask 3) |
| [T-2055](relay.md) | P2 | S | M2 | feature | done | `pod-session`: a setting that makes `client::start` fail when the far end offers no layer (PodUtils/podnet#869) |
| [T-2056](relay.md) | P2 | S | M2 | defect | done | `pod-link`: a dialer whose write of the preface fails reports a broken pipe, not the bytes that the peer sent (PodUtils/podnet#870) |
| [T-2057](services.md) | P3 | S | M5 | feature | done | `pod-services`: the limits of a free hostc tunnel as facts of the service `hostc` (PodUtils/podssh#380) |
| [T-2058](foundation.md) | P2 | S | M5 | defect | done | `pod-core`: a secret file that is a FIFO hangs the read; one reader `files::read_secret` that checks the open file (PodUtils/podssh#381, ask 1) |
| [T-2059](relay.md) | P3 | S | M2 | feature | done | `pod-relay`: the budget and the layer offer at the user's own relay role, with no cap of the default deployment (PodUtils/podssh#381, ask 2) |
| [T-2060](relay.md) | P3 | S | M2 | feature | done | `pod-link`: a dialer of `AF_VSOCK` streams for Linux (PodUtils/podssh#381, ask 5) |
| [T-2061](upkeep.md) | P3 | S | M5 | chore | done | The notes of a release name each public struct that gained or lost a field (PodUtils/podssh#381, ask 6) |
| [T-2062](fleet.md) | P2 | S | M8 | feature | done | `pod-release`: verify a release of podos (its signed `SHA256SUMS`, each asset by SHA-256) for podvm and podinit (PodUtils/podvm#729, ask 2) |
| [T-2063](fleet.md) | P3 | M | M8 | feature | done | `pod-release`: one reader of a podos `artifact.json` v1, with a streaming hash, a size limit, a pinned digest and an open file for the launcher (PodUtils/podvm#729, ask 2) |
| [T-2064](upkeep.md) | P2 | M | M5 | feature | done | One trial record and one validator of measurements, with a small CLI (PodUtils/podvm#730) |
| [T-2065](podvm.md) | P2 | S | M6 | feature | done | `pod-hostprobe`: a leg that arms Syscall User Dispatch in a child, with the value of `kernel.syscall_user_dispatch` (PodUtils/podvm#731) |
| [T-2066](services.md) | P2 | S | M5 | feature | done | `pod-services`: `podos-kernels` at the latest release of podos, with its UML kernels; the hypervisors of podos in place of static-pkgs later (PodUtils/podos#5, ask 2) |
| [T-2100](transport.md) | P1 | M | M1 | feature | done | `pod-tls`: the hybrid group X25519MLKEM768 first in the pure provider (GitHub #294) |
| [T-2101](transport.md) | P1 | S | M1 | feature | done | `pod-tls`: a function that puts X25519MLKEM768 first in any provider, a kept hint that does not put a classical group first, and the name of the group taken (GitHub #294) |
| [T-2102](relay.md) | P1 | M | M2 | feature | open | `pod-quic` and `pod-cloudflare`: QUIC handshakes with X25519MLKEM768 (GitHub #294) |
| [T-2103](upkeep.md) | P1 | M | M5 | chore | partial | The post-quantum inventory and a check that fails on a new classical-only key exchange (GitHub #294) |
| [T-2104](relay.md) | P1 | L | M2 | feature | open | `pod-e2e` wire 2: a hybrid ML-KEM-768 and X25519 handshake, with an optional 256-bit PSK (GitHub #294) |
| [T-2105](relay.md) | P1 | M | M2 | feature | open | `pod-session`: the resume secret from a hybrid ML-KEM-768 and X25519 exchange (GitHub #294) |
| [T-2106](roads.md) | P1 | M | M4 | feature | open | `pod-wormhole` and the code pairing of `pod-relay`: an ML-KEM-768 exchange under the SPAKE2 key, so a recorded mailbox gives no secret (GitHub #294) |
| [T-2107](relay.md) | P1 | M | M2 | feature | open | `pod-wg`: a preshared key from an ML-KEM-768 exchange, rotated at each rekey, between two ends of PodUtils (GitHub #294) |
| [T-2108](upkeep.md) | P1 | S | M5 | chore | open | A COORD issue to all: the post-quantum work of the other repositories of PodUtils (GitHub #294) |
| [T-2109](transport.md) | P2 | M | M1 | feature | open | `pod-identity` v2: a hybrid Ed25519 and ML-DSA-65 identity from the same seed (GitHub #294) |
| [T-2110](relay.md) | P2 | M | M2 | feature | open | `pod-e2e` wire 2: the hybrid proof of each end (Ed25519 and ML-DSA-65) (GitHub #294) |
| [T-2111](relay.md) | P2 | M | M2 | feature | open | `pod-relay`: grants and bearers with a hybrid signature (GitHub #294) |
| [T-2112](fleet.md) | P2 | M | M8 | feature | open | `pod-release`: the check of a post-quantum co-signature of `SHA256SUMS` beside the Sigstore bundle (GitHub #294) |
| [T-2113](upkeep.md) | P2 | S | M5 | release | blocked | The release job signs `SHA256SUMS` with the post-quantum root key (GitHub #294) |
| [T-2114](transport.md) | P2 | S | M1 | feature | open | `pod-tls`: the TLS 1.3 suite ChaCha20-Poly1305 in the pure provider and its QUIC header protection (GitHub #294) |
| [T-2115](transport.md) | P2 | M | M1 | feature | open | `pod-tls::peer` and `pod-cover`: a hybrid proof of the key of each end (GitHub #294) |
| [T-2116](upkeep.md) | P2 | S | M5 | feature | open | `pod-offline`: hybrid signatures of the discovery, the bundles and the log (GitHub #294) |
| [T-2117](roads.md) | P2 | M | M4 | chore | open | Each road with a classical protocol carries `pod-e2e`: a test for each road, and the list in the inventory (GitHub #294) |
| [T-2118](fleet.md) | P2 | M | M8 | feature | open | `pod-tpm`: seal a 32-byte seed under a PCR policy (GitHub #294) |
| [T-2119](relay.md) | P3 | S | M2 | defect | open | russh 0.65.4 does not wipe the hybrid secret of `mlkem768x25519-sha256` (`pod-devtunnel`, `pod-services-watch`) (GitHub #294) |
| [T-2120](relay.md) | P3 | S | M2 | measurement | open | `pod-wg`: ChaCha20-Poly1305 of RustCrypto in place of ring (call C8) (GitHub #294) |
| [T-2121](transport.md) | P3 | S | M1 | feature | open | `pod-tls`: the hybrid groups SecP256r1MLKEM768 and SecP384r1MLKEM1024 for servers that take NIST curves alone (GitHub #294) |
| [T-2122](transport.md) | P3 | M | M1 | feature | open | `pod-tls` ECH: a post-quantum HPKE KEM (GitHub #294) |
| [T-2123](fleet.md) | P3 | S | M8 | feature | open | `pod-acme` and `pod-broker`: keys of a type that can change, for ML-DSA certificates (GitHub #294) |
| [T-2160](foundation.md) | P3 | S | M5 | defect | done | the readers of a secret or a config file that a user names outside `pod-core` wait on a FIFO or check the path before the open |
| [T-2180](relay.md) | P2 | S | M2 | defect | done | `pod-e2e`: a chunk of the node's end and of the operator's end, kept by a handover (PodUtils/podssh#388, ask 1) |
| [T-2181](fleet.md) | P3 | S | M8 | defect | done | `pod-tpm`: the lines that a user reads say no "crate" (PodUtils/podssh#388, ask 2) |
| [T-2220](foundation.md) | P3 | S | M5 | chore | open | `pod-warp`: the net of a `cidr` rule is `pod_core::deny::Net`, not a copy of it |
| [T-2240](upkeep.md) | P1 | S | M5 | defect | done | `ci`: the test job passes its limit of 40 minutes; the stable test of the fuzz targets goes to a job of its own |
| [T-2260](fleet.md) | P2 | S | M8 | feature | done | `pod-release`: bind a release of a branch signer to its tag by the commit of the leaf (podos) |
| [T-2270](podvm.md) | P2 | S | M6 | feature | done | `pod-enter`: `ns_join` opens the mount namespace of the target before the join of its user namespace (PodUtils/podvm#742, ask 1) |
| [T-2271](podvm.md) | P2 | S | M6 | feature | done | `pod-supervise`: `reconcile` removes a record of `--rm` that it marks `Dead`, with its tree (PodUtils/podvm#742, ask 2) |
| [T-2272](podvm.md) | P3 | S | M6 | feature | done | `pod-core`: `files::entry_home(uid)` is public (PodUtils/podvm#742, ask 3) |
| [T-2273](podvm.md) | P2 | S | M6 | feature | done | `pod-enter`: a field `umask` of `Plan` (PodUtils/podvm#742, ask 4) |
| [T-2274](fleet.md) | P3 | S | M8 | defect | done | `scripts/test-machine-test.sh` writes the placeholder `OWNER/REPO` in its own check (PodUtils/podvm#742, ask 5) |
| [T-2275](adapters.md) | P2 | S | M5 | defect | done | `pod-services`: cloudflared 2026.12.0 changed `features/features.go` (services 47257270945) |
| [T-2276](podvm.md) | P2 | S | M6 | defect | done | `pod-guest`: `ext4::tree::Tree::walk` writes a `security.capability` of the tree as v2 (PodUtils/podvm#753) |
| [T-2277](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`, `pod-hostprobe`: the subordinate range of the caller in the user namespace of the rung (PodUtils/podvm#754, ask 1) |
| [T-2278](podvm.md) | P2 | S | M6 | feature | done | `pod-enter`: the ids of `Plan::userns_ids` with no nested user namespace where the caller's namespace maps them (PodUtils/podvm#754, ask 2) |
| [T-2279](fleet.md) | P2 | S | M8 | feature | done | `pod-release`: `manifest` reads the hypervisor manifests of podos (`podos-artifact-1` with `version`, `release`, `arch`, the roles `binary`, `data`, `components`, `linked`, `source`) (PodUtils/podos#16) |
| [T-2280](relay.md) | P2 | S | M2 | defect | partial | `pod-session`: `a_session_moves_before_each_cap` said a loss two times in 244 runs under load |
| [T-2320](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: the `binfmt_misc` instance of `Plan::qemu` ends with the old root, so a foreign program of the payload gives `ENOEXEC` (PodUtils/podvm#749, ask 1) |
| [T-2321](podvm.md) | P1 | S | M6 | defect | done | `pod-hostprobe`: `shed_registered_fds` in a second `clone_fork` closes descriptors that the child reused, so the writer of `ns_lock::by_fork` reads `EBADF` (PodUtils/podvm#749, ask 2) |
| [T-2322](podvm.md) | P2 | S | M6 | defect | done | `pod-oci`: `Reference::parse` reads the component after a scheme by the rule of a bare name, so `http://x/y` names `registry-1.docker.io` (PodUtils/podvm#751, ask 1) |
| [T-2323](podvm.md) | P2 | S | M6 | defect | done | `pod-oci`: a schema 1 manifest gets a digest mismatch before its schema 1 refusal (PodUtils/podvm#751, ask 2) |
| [T-2324](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: a field of `Plan` that sets the capability sets of the payload (PodUtils/podvm#751, ask 3) |
| [T-2325](fleet.md) | P2 | S | M8 | feature | done | `pod-release`: `tool::fetch` takes the bytes of an asset from a source of the caller before the URLs (PodUtils/podvm#752, ask 1) |
| [T-2326](fleet.md) | P2 | S | M8 | feature | done | `pod-release`: one tool of several plain files, placed in one directory under one lock (PodUtils/podvm#752, ask 2) |
| [T-2327](roads.md) | P2 | S | M4 | defect | done | `pod-proxy`, `pod-egress`: a failure of `Dial::dial` from a `DialError` has the text "opening the connection" alone, so a consumer that shows the text loses the words of the dial (PodUtils/podnet#883, ask 1) |
| [T-2328](roads.md) | P3 | S | M4 | defect | done | `pod-derp`: `far::home` records a miss with `why.to_string()`, so the cause of a miss is lost (PodUtils/podnet#883, ask 2) |
| [T-2329](services.md) | P3 | S | M5 | feature | done | `pod-services`: a DoT endpoint (`tls`, port 853) of `cloudflare-dns` (PodUtils/podnet#883, ask 3) |
| [T-2340](relay.md) | P2 | S | M2 | defect | done | `pod-offline`: `Spool::open` makes the directory, so a reader of a missing spool sees an empty one (PodUtils/podnet#884) |
| [T-2341](roads.md) | P2 | S | M4 | defect | done | `pod-ws`: `ConnectError::Config(String)` loses the typed TLS cause of a roots file that does not load (PodUtils/podnet#885) |
| [T-2342](roads.md) | P3 | S | M4 | chore | done | `pod-warp`: `forward::Listen::parse` moves to a neutral crate (PodUtils/podnet#886) |
| [T-2343](adapters.md) | P3 | S | M4 | feature | done | `pod-cloudflare`: an Info event at the start of each step of `TunnelBuilder::start` (PodUtils/podnet#887) |
| [T-2344](foundation.md) | P2 | S | M5 | feature | done | `pod-core`: `names::check_node_name` gives a typed cause, says the cause of the first character, and does not say "the relay takes" for a local label (PodUtils/podssh#389, ask 1) |
| [T-2345](transport.md) | P2 | S | M1 | defect | done | `pod-dns`: `without_address` puts its placeholder inside a quoted name of the TLS library (PodUtils/podssh#389, ask 2) |
| [T-2346](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: the line of the node "could not connect to the relay" keeps "(os error N)" (PodUtils/podssh#389, ask 3) |
| [T-2347](relay.md) | P2 | S | M2 | feature | done | `pod-relay`: `open` marks each attempt that a note already said, so an embedder drops it with no match of words (PodUtils/podssh#389, ask 4) |
| [T-2348](podvm.md) | P2 | S | M6 | feature | done | `pod-guest`: an RDP readiness check (an X.224 Connection Request and its Confirm, with a deadline) (PodUtils/podvm#755, ask 1) |
| [T-2349](podvm.md) | P2 | S | M6 | feature | done | `pod-guest`: `plan` gives the TCG lines (`tb-size`, the RAM floor) to a Windows guest, and passes `-vnc` only where the emulator lists it (PodUtils/podvm#755, ask 2) |
| [T-2370](upkeep.md) | P1 | S | M5 | chore | done | `upstream.yml` is red: the sources of `pod-core`, `pod-gotmpl`, `pod-guest` and `pod-services` changed in podssh and podvm |
| [T-2371](relay.md) | P2 | S | M2 | defect | done | `pod-wormhole`: an ntfy refusal with an empty `error` and a code gives a line with two blanks (the fuzz target `ntfy_message`) |
| [T-2372](upkeep.md) | P1 | S | M5 | defect | done | The nightly at `2f93a0ac` is red on Windows and macOS: four tests take the paths, the words or the refused port of Linux |
| [T-2373](upkeep.md) | P1 | S | M5 | defect | done | `plants.yml` misses four plants that `plant-each.sh` catches here |
| [T-2374](upkeep.md) | P1 | S | M5 | defect | done | `watch.py` and `runs.py` read through `gh api` when the mirror refuses a read (PodUtils/podnet#899) |
| [T-2400](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: a join of a run whose payload changed to the ids of its plan with no nested namespace runs as uid 0 of the namespace of the caller |
| [T-2410](relay.md) | P2 | M | M2 | feature | open | `pod-session` and `pod-link`: the other fixed timeouts of a session and of the carriers from the link profile |
| [T-2411](upkeep.md) | P1 | S | M5 | defect | done | No run of GitHub Actions starts after 2026-12-04 15:19 UTC: the pushes and the schedules of `main` have no run (GitHub #298) |
| [T-2760](services.md) | P3 | S | M5 | feature | open | `pod-services-watch`: a watch kind that sends one DNS query over TLS (port 853) to a DoT endpoint |
| [T-2761](podvm.md) | P1 | S | M6 | defect | done | `ci` and `plants.yml` are red at `01d026c0`: a join and the payload of the user-namespace rung under a PID namespace say "setns(pidfd, CLONE_NEWNS) (EPERM)" on the runner |
| [T-2762](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: a join finds the payload of a PID namespace by its pid 2, which a refused write of `ns_last_pid` makes false |
| [T-2763](podvm.md) | P2 | S | M6 | feature | done | `pod-gotmpl`: the function `printf` of `text/template` (PodUtils/podvm#775) |
| [T-2980](fleet.md) | P2 | S | M8 | feature | open | `broker-policy.v2`: the narrow defaults of a credential (port 443, the header `authorization`) |
| [T-2981](upkeep.md) | P2 | S | M5 | chore | done | Hosted session setup and build limits |
| [T-2982](upkeep.md) | P2 | M | M5 | defect | open | Run the full hosted check on the podos agent-box with podvm |
| [T-2983](upkeep.md) | P2 | S | M5 | defect | done | Diagnose the long-poll plant miss on Actions |
| [T-2984](upkeep.md) | P1 | S | M5 | defect | done | `deny.yml` fails on RUSTSEC-2026-0649 and RUSTSEC-2026-0650 in `serde_json` 1.0.154 |
| [T-2985](upkeep.md) | P1 | S | M5 | defect | done | `pod-session` `held_link.rs` does not compile on Windows (nightly, windows-2025 and windows-11-arm) |
| [T-2986](upkeep.md) | P2 | S | M5 | defect | done | `pod-enter` `ns_caller::tests::the_mount_of_a_file` fails under qemu-user (statx gives one mount key) |
| [T-2987](services.md) | P2 | S | M5 | chore | done | `services.yml` 47811268483: `podos-kernels` at the release podos-20261205-1ba8863, three Syncthing relays leave the set |
| [T-2988](services.md) | P2 | S | M5 | defect | done | `services.yml`: the free limits of `hostc` moved to other values (`limits.ts` doubled them, the byte limit is null) |
| [T-2989](relay.md) | P1 | S | M2 | defect | done | `pod-link`: on macOS each udp and quic dial with no way out ends at its time limit, since it sends with an address on a connected socket (EISCONN) |
| [T-2990](relay.md) | P1 | S | M2 | defect | done | `pod-hold`: under an i686 build, `spawn::start` of an x86_64 program gives a program that dies with SIGSEGV (nightly cross i686) |
| [T-2991](relay.md) | P3 | S | M2 | defect | done | `pod-link`: the two key-refusal tests of `quic.rs` failed once on a clean tree |
| [T-2992](roads.md) | P1 | S | M4 | defect | done | `pod_relay_core::token`: verify allows 5 minutes of clock skew, and `token::plain` gives the API of the operator's Worker (GitHub #312) |
| [T-2996](upkeep.md) | P1 | S | M5 | defect | done | `pod-oci` `tests/manifest.rs` does not compile on macOS and Windows (nightly) |
| [T-2997](podvm.md) | P1 | M | M6 | defect | done | In an unprivileged Incus container, three tests of `pod-confine` and `pod-enter` fail as root in a user namespace of a range |
| [T-2998](podvm.md) | P2 | M | M6 | defect | done | In an unprivileged Incus container, more tests fail as root: a device node, an id above 65535, the inode check and a lab |
| [T-2999](transport.md) | P0 | S | M1 | defect | done | `pod-dns`: the race of two operators asks the second operator after an NXDOMAIN of the first |
| [T-3000](fleet.md) | P2 | S | M8 | feature | done | `pod-release`: `Index::signed_as` takes the branch identity of podos, bound to the commit of the index (GitHub #308) |
| [T-3001](fleet.md) | P2 | M | M8 | feature | done | `pod-release`: the images of podos and one set of a kernel and an image for each architecture, with one digest (GitHub #308) |
| [T-3002](fleet.md) | P2 | M | M8 | feature | done | `pod-release`: resolve the `latest` pointer of podos to a pinned tag and set digest (GitHub #308) |
| [T-3003](services.md) | P2 | S | M5 | feature | done | `pod-services`: `podos-kernels` gives the native kernels, their configs and the agent-box images of podos (GitHub #308) |
| [T-3004](podvm.md) | P2 | M | M6 | feature | done | `pod-guest`: the config of a standalone kernel (IKCONFIG of a bzImage or an Image), and the built-in drivers from a config alone (GitHub #308) |
| [T-3005](podvm.md) | P3 | S | M6 | feature | done | `pod-oci`: the fetch pool with a layer digest that comes two times, and a blob whose size does not agree (GitHub #308) |
| [T-3006](podvm.md) | P2 | M | M6 | feature | done | `pod-oci`: append a layer of static files to an OCI image with no Docker, with the same bytes on each run (GitHub #308) |
| [T-3007](podvm.md) | P1 | M | M6 | feature | done | `pod-hostprobe`: the KVM backend, the route of the PVM tier and the cgroup leaf of a run, moved from podvm-probe (GitHub #309) |
| [T-3008](podvm.md) | P2 | M | M6 | feature | done | `pod-hostprobe`: one assessment of each rung of a box (available, grade, reason, fix) and the rung that a run selects (GitHub #309) |
| [T-3009](fleet.md) | P3 | M | M8 | feature | done | `pod-hostprobe`: the facts of a host that change a rung or its speed (PVM readiness, CPU level, a rotational flag of virtio, zswap, mitigations, audit rules) (GitHub #309) |
| [T-3010](foundation.md) | P2 | S | M5 | feature | done | `pod-core`: a size with a fraction that must be whole in its unit, and a span of time (`30m`, `8h`, `2d`), in `number` (GitHub #309) |
| [T-3011](foundation.md) | P3 | S | M5 | feature | done | `pod-core`: put the URL of a guest's loopback onto an external base URL, with its path and query (GitHub #309) |
| [T-3012](foundation.md) | P2 | S | M5 | feature | done | `pod-core`: a provision that a signal stops removes what it made, before the state is written (GitHub #309) |
| [T-3013](upkeep.md) | P2 | S | M5 | defect | done | `pod-unit`: `systemd_analyze_verify_accepts_each_unit` reads the units of the host and needs `/run/systemd` (GitHub #309) |
| [T-3014](upkeep.md) | P2 | S | M5 | chore | partial | podcrates: a `.podvm.toml` of fewer than 20 lines, and `podvm box -- sh scripts/agent/check.sh` in place of the podvm recipe of the hosted sessions (GitHub #309) |
| [T-3015](transport.md) | P2 | M | M1 | feature | done | `pod-dns`: the hosts file before the system resolver, and one bound for the whole step of DNS over HTTPS (PodUtils/podssh#403, ask 1) |
| [T-3016](relay.md) | P2 | S | M2 | feature | open | `pod-relay`: the reverse road goes to a host whose `/health` says that its reverse road is on (PodUtils/podssh#403, ask 2) |
| [T-3017](relay.md) | P2 | M | M2 | feature | done | `pod-session`: a record of a shell session that a reboot keeps (name, cwd, allowed environment, pty size, replay, last exit status) (PodUtils/podssh#403, ask 3) |
| [T-3018](relay.md) | P2 | M | M2 | feature | open | `pod-relay`: a node takes over its own held reverse slot with its node token, and the `409` says the age of the slot (PodUtils/podssh#403, ask 5) |
| [T-3019](upkeep.md) | P2 | M | M5 | chore | partial | Act on the catalogue of the open issues of PodUtils that concern podcrates (GitHub #311) |
| [T-3050](relay.md) | P3 | S | M2 | feature | done | `pod-relay`: `Settings::session_budget_from` takes bytes only and gives no reason for a bad value, so podnet keeps its own parser of KiB, MiB and GiB (PodUtils/podnet#907) |
| [T-3051](transport.md) | P2 | M | M1 | feature | done | `pod-proxy`: a screen for one dial, so that each guest flow of podnet has its own policy and a server of a road is not screened (PodUtils/podnet#908) |
| [T-3052](relay.md) | P3 | S | M2 | defect | done | `pod-link`: a refused key on quic keeps the Debug text of rustls as its source, and the line of a `CarrierError` keeps "(os error N)" (PodUtils/podnet#909) |
| [T-3053](relay.md) | P3 | S | M2 | feature | done | `pod-link`: `FrameError::Preface` keeps no byte of the far end, so a consumer cannot say what answered (PodUtils/podnet#950, ask 1) |
| [T-3054](relay.md) | P3 | S | M2 | defect | done | `pod-link`: the target and the lines of `Dns::connect` name `ZONE:53`, not the server that gets the queries (PodUtils/podnet#950, ask 2) |
| [T-3055](relay.md) | P3 | S | M2 | feature | done | `pod-link`: a connect that gets EACCES or EPERM has the kind `Refused`, the same as a refused peer (PodUtils/podnet#950, ask 3) |
| [T-3056](relay.md) | P3 | M | M2 | feature | done | `pod-link`: `available` of the TCP and UDP carriers makes no socket, so it is true on a host that refuses each socket (PodUtils/podnet#950, ask 4) |
| [T-3057](relay.md) | P3 | S | M2 | defect | done | `pod-relay`: `pair::read_file` says "is not readable" for a file whose content does not parse (PodUtils/podnet#951, ask 1) |
| [T-3058](relay.md) | P3 | S | M2 | chore | done | `pod-relay`: the field `minted_at` of a cache entry, `Cached` and `Peek` holds the host that minted the token, not a time (PodUtils/podnet#951, ask 2) |
| [T-3059](adapters.md) | P3 | S | M4 | feature | done | `pod-cloudflare`: `config::parse_token` gives the text of the parser for a bad tunnel token, not the part that is wrong (PodUtils/podnet#952) |
| [T-3060](relay.md) | P3 | S | M2 | feature | done | `pod-offline`: `Spool::receive` gives `None` for an empty spool and for a spool where no entry verifies (PodUtils/podnet#953, ask 1) |
| [T-3061](relay.md) | P3 | S | M2 | defect | done | `pod-offline`: the `Error::Log` of `Record::decode` says "a bad actor" and does not give the form of a line (PodUtils/podnet#953, ask 2) |
| [T-3062](podvm.md) | P2 | S | M6 | defect | done | `pod-oci`: `Manifest::stored_bytes` counts a layer blob once for each entry of `layers`, so a manifest that names one blob twice gives too many bytes (PodUtils/podvm#744) |
| [T-3063](services.md) | P2 | M | M5 | feature | done | `pod-services`: a consumer that calls `get` links each of the 98 services, so podvm carries 569 344 bytes of services that it does not read (PodUtils/podvm#745) |
| [T-3064](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: the waiter forwards a terminal SIGINT, SIGQUIT or SIGTSTP to the payload, not to the foreground group of its terminal, so a payload with `-t` and no `-i` misses Ctrl-C (PodUtils/podvm#746, ask 1) |
| [T-3065](fleet.md) | P3 | M | M8 | feature | done | `pod-release`: `tool::fetch` hashes each member at each call, so a warm run of podvm hashes 124 MB of `bin/node` (PodUtils/podvm#746, ask 2) |
| [T-3066](podvm.md) | P3 | S | M6 | feature | done | `pod-guest`: no public parse of the QEMU version, so podvm parses `--version` itself (PodUtils/podvm#748, ask 2) |
| [T-3067](services.md) | P2 | M | M5 | feature | done | `pod-services`: the firmware of the static QEMU is pinned as one archive, so `pod_release::tool` cannot take it by member (PodUtils/podvm#748, ask 3) |
| [T-3068](podvm.md) | P2 | M | M6 | defect | done | `pod-hostprobe`: the census makes its device nodes under the shared `/tmp` and ignores a failed unlink, so a host where the unlink fails fills `/tmp` (PodUtils/podvm#762) |
| [T-3069](podvm.md) | P2 | S | M6 | defect | done | `pod-hostprobe`: a directory of `PATH` that refuses the search makes an absent emulator read as one that cannot run (PodUtils/podvm#764) |
| [T-3070](services.md) | P2 | S | M5 | feature | done | `pod-services`: no service pins the emulators arm64emu-user and r64m of `podos-20261204-30d303b`, so podvm runs them from `PATH` only (PodUtils/podvm#767) |
| [T-3071](podvm.md) | P2 | S | M6 | feature | done | `pod-enter`: `binfmt::arch` has one emulator name (`qemu`) for each row, so podvm keeps its own table of r64m and arm64emu-user (PodUtils/podvm#768) |
| [T-3072](foundation.md) | P3 | S | M5 | docs | done | `scripts/test-machine.sh`: the header cites `docs/session-protocol.md`, item 7, a file that a consumer of the client does not have (PodUtils/podos#6) |
| [T-3080](fleet.md) | P2 | S | M8 | feature | open | `pod-broker`: the gateway socket of each box serves the inference translator (GitHub #276) |
| [T-3081](fleet.md) | P3 | M | M8 | feature | open | `pod-unit`: `Group=`, `RuntimeDirectory=` and `RuntimeDirectoryMode=` for a service of its own, and a lab run of the box broker under `DynamicUser=yes` (GitHub #276) |
| [T-3100](roads.md) | P1 | M | M4 | feature | done | `pod-relay-core`: the new sans-IO crate, and its `ephm1` token of one form for each deployment and middleware, with the vectors (GitHub #312) |
| [T-3101](roads.md) | P1 | S | M4 | feature | done | The target class `wasm32-unknown-unknown`: the build, the check of the imports and the tests of the crates that a Worker links (GitHub #312) |
| [T-3102](roads.md) | P1 | M | M4 | feature | done | `pod-relay-core::contract` and `pod-services`: the facts of the three relays from one model, the copies made from it, and a check of drift (GitHub #312) |
| [T-3103](roads.md) | P1 | M | M4 | feature | done | `pod-relay-core::middleware`: the list of middlewares, the health judgement, the order (preferred, own hosts, slow) and the shapes of `/relays.json` and the DERP map, with a Wasm build (GitHub #312) |
| [T-3104](roads.md) | P2 | M | M4 | feature | done | `pod-relay-core::docs`: the contract, `llms.txt` and `llms-full.txt` of each relay and each host, made from the model (GitHub #312) |
| [T-3105](roads.md) | P1 | M | M4 | feature | done | `pod-acme` and `pod-tls`: one order with several identifiers (one certificate with several SANs) and the certificate chosen by the server name (GitHub #312) |
| [T-3106](roads.md) | P1 | L | M4 | feature | partial | `pod-relay-serve`: the daemon of a middleware: one listener for several names, ports 443, 80, 3478 and 7842, `/health` with `roads`, budgets for a host of 1 GB, and the binary `podrelay` (GitHub #312) |
| [T-3107](roads.md) | P1 | M | M4 | feature | done | `pod-derp`: the server road (the hub from podssh's `serve/derp*.rs`), its admission by a key list from a URL, and a sans-IO hub (GitHub #312) |
| [T-3108](roads.md) | P1 | S | M4 | feature | done | `pod-turn` and `pod-relay-serve`: a STUN responder on 3478/udp with a rate bound for each source (GitHub #312) |
| [T-3109](roads.md) | P1 | M | M4 | feature | done | `pod-iroh`: the server road over `vendor/iroh-relay` with the gate of an `iroh` token and QUIC address discovery on 7842/udp (GitHub #312) |
| [T-3110](roads.md) | P1 | M | M4 | feature | done | `podrelay conform`: one conformance harness for the three relays, against any `https://HOST` (GitHub #312) |
| [T-3111](roads.md) | P2 | M | M4 | feature | open | The test bed of the three relays: a stock `tailscaled` pair forced through region 900, an iroh 1.6 pair relay-only and a TCP target (GitHub #312) |
| [T-3112](roads.md) | P2 | L | M4 | feature | open | The Worker cores: the Wasm builds that the three Workers run, with the rules of the platform (writes of 32 KiB, a bound on queued bytes, IPv6, `1012`), and a run in workerd (GitHub #312) |
| [T-3113](roads.md) | P2 | M | M2 | feature | done | The clients: `pod-relay` puts a `preferred` middleware before the default host, `pod-iroh` takes the operator's relays then n0's, and the DERP host list comes from `pod-services` (GitHub #312) |
| [T-3114](roads.md) | P1 | S | M4 | chore | partial | The hand-over of the relay code: COORD issues to podssh, podrelay-worker and all, the freeze of podssh's `serve/`, and the takes (GitHub #312) |
| [T-3150](upkeep.md) | P3 | S | M5 | chore | done | `deny.yml`: cargo-deny 0.22.2 from the static-pkgs release (PodUtils/static-pkgs#32) |
| [T-3151](upkeep.md) | P3 | M | M5 | chore | done | Move zig and cargo-zigbuild to the static-pkgs builds, or name the old version (PodUtils/static-pkgs#32) |
| [T-3170](roads.md) | P2 | S | M4 | release | open | The names `pod-relay-core` and `pod-trial` on crates.io before the release |
| [T-3171](roads.md) | P2 | S | M4 | feature | open | `pod_relay_core::token`: the `once1` token and the `c1` challenge, each with its domain string and its vectors |
| [T-3190](roads.md) | P2 | S | M4 | chore | open | cargo-deny checks no dependency that only the Worker class `wasm32-unknown-unknown` links |
| [T-3205](roads.md) | P1 | S | M2 | feature | done | `pod-relay`: a `preferred` middleware of `/relays.json` goes before the default host at the dial (PodUtils/podssh#404 ask 2) |
| [T-3206](roads.md) | P1 | S | M2 | feature | done | `pod-iroh`: a token for each relay URL, sent as `Authorization: Bearer` (PodUtils/podssh#404 ask 3) |
| [T-3207](roads.md) | P1 | S | M4 | feature | done | `pod-services`: the service `ajam-iroh-relay` and the middleware `mw-lax-1` of `ajam-ts-relay` (PodUtils/podssh#404 ask 4) |
| [T-3230](services.md) | P2 | S | M5 | chore | done | `services.yml` 47983676783: `ajam-relay` moved to the version 2026-12-08-r8 and a new contract of 25434 bytes |
| [T-3231](upkeep.md) | P2 | S | M5 | feature | done | `pod-tls`: `crypto::ring_hybrid()` and `crypto::ring_classical()`, so no consumer calls the deprecated ring provider (PodUtils/podnet#975) |
| [T-3232](upkeep.md) | P3 | M | M5 | chore | done | Raise rustls to 0.23.48 and replace each call of the deprecated ring provider in the workspace (PodUtils/podnet#975) |
| [T-3240](upkeep.md) | P2 | S | M5 | defect | done | Each test key of rcgen is P-256 by name, so rcgen 0.14.11 (a P-384 default key) does not break the stand-ins (PodUtils/podnet#975) |
| [T-3260](podvm.md) | P2 | S | M6 | defect | done | The notes of `v0.90.0` do not give two changes, and `scripts/check-api-fields.py` does not compare functions (PodUtils/podvm#789, ask 1) |
| [T-3261](podvm.md) | P2 | S | M6 | feature | done | `pod-supervise`: a reconcile gives the records of `--rm` that it removed (PodUtils/podvm#789, ask 2) |
| [T-3291](roads.md) | P2 | S | M4 | chore | open | Check `vectors/middlewares.json` against the operator's `middlewares.js` and the live shapes of the three relays (GitHub #312) |
| [T-3300](roads.md) | P2 | S | M4 | defect | done | `pod-ws`: a frame past the receive cap closes the session with `1009` and its words, not `1002` (PodUtils/podssh#405) |
| [T-3301](roads.md) | P2 | S | M4 | defect | done | `pod-unit`: `Unit::secret_file` gives the program a path that systemd 249 keeps (`/run/credentials/UNIT/NAME`) (PodUtils/podssh#405) |
| [T-3302](roads.md) | P2 | S | M4 | defect | done | The release profile: `opt-level = 3` for `pod-tls` and the RustCrypto crates in each binary that is not built at `opt-level = "z"` by default, and the line for the consumers (PodUtils/podssh#405) |
| [T-3315](roads.md) | P2 | S | M4 | chore | done | `pod-relay`: take the caps and the closes of the reverse road from `pod_relay_core::contract::ssh`, not from a copy |
| [T-3316](roads.md) | P2 | S | M4 | feature | done | `pod-services`: the pin of the contract documents of the ts and iroh relays |
| [T-3320](roads.md) | P2 | S | M1 | defect | done | `pod-testkit`: `Headscale::unknown_key` has the form and the length of a real pre-auth key of headscale, so the plant proves the refusal of headscale (PodUtils/podnet#977) |
| [T-3335](roads.md) | P2 | M | M4 | feature | open | `pod-derp`: the frames, the keys and the sans-IO hub of the server road build for `wasm32-unknown-unknown`, with the client and the server road as features |
| [T-3345](roads.md) | P2 | S | M4 | feature | done | `podrelay mint` and `podrelay docs`: a token of a scope from a secret file, and the documents of the relays of a host |
| [T-3346](roads.md) | P2 | M | M4 | feature | done | `pod-relay-serve`: HTTP/2 on port 443, with the extended CONNECT of a WebSocket |
| [T-3347](roads.md) | P2 | S | M4 | feature | done | `pod-relay-serve`: a cap of each source address, and the close `1012` of each WebSocket at a planned stop |
| [T-3348](roads.md) | P2 | M | M4 | release | partial | `podrelay` in the release: static Linux musl x86_64 and aarch64, the installer and the lab |
| [T-3349](roads.md) | P2 | S | M4 | feature | done | `pod-relay-serve`: the iroh road offers version 3 with the URLs of the names of the host |
| [T-3350](podvm.md) | P2 | S | M6 | defect | done | In an Incus container, the case of a join held at its exec fails: the kernel refuses a second seccomp listener |
| [T-3351](podvm.md) | P1 | S | M6 | defect | done | `pod-testkit`: `again_as_root_of_a_range` hangs where the kernel refuses the maps of the range |
| [T-3352](podvm.md) | P2 | M | M6 | chore | open | CI runs the tests of `pod-confine` and `pod-enter` as root of a user namespace of a range |
| [T-3355](roads.md) | P2 | S | M4 | chore | open | podssh and the Workers serve the documents of `pod_relay_core::docs` in place of their own (GitHub #312) |
| [T-3356](roads.md) | P3 | M | M4 | feature | open | the facts of the live relay documents that the model does not hold go into the contract, the facts or `Live` (GitHub #312) |
| [T-3360](services.md) | P2 | S | M5 | chore | done | `services.yml` 48026893449: the contract of `ajam-relay` moved again; its pin leaves out the live line of the middleware probe |
| [T-3361](services.md) | P2 | S | M5 | defect | done | `pod-services-watch`: `http-sha256` has no way to leave out the live lines of a document |
| [T-3365](roads.md) | P1 | M | M4 | feature | done | `pod-relay-core`: the pure decisions of podssh's relay role in `ssh`: the routes, the request-target, the target and its policy, the brake and the slots (T-036, phase 1) |
| [T-3366](roads.md) | P1 | S | M4 | defect | done | `pod-relay-serve`: a probe of DERP and of iroh and port 80's `/generate_204` keep their connection, as derper's do (podssh `78629a0a`, `3a7306b9`) |
| [T-3367](roads.md) | P1 | L | M4 | feature | partial | `pod-relay-core`: the pure state of podssh's relay role in `ssh`: the pairs, the mailbox table, the spares, the usage counts and the window of the HTTP road (T-036, phase 2) |
| [T-3368](roads.md) | P1 | L | M4 | feature | partial | `pod-relay-serve`: the forward roads of the ssh contract: the router, `/connect/`, the cleartext road, the resumable layer, the HTTP road and HTTP/2 (T-036, phase 3) |
| [T-3369](roads.md) | P1 | L | M4 | feature | partial | `pod-relay-serve`: the reverse road, the mailbox, the leg, the meeting point of iroh and the DERP hub of the ssh contract (T-036, phase 4) |
| [T-3370](roads.md) | P1 | L | M4 | feature | open | `podrelay serve` takes the command of `podssh relay serve`, its tests and its three plants (T-036, phase 5) |
| [T-3371](roads.md) | P3 | S | M4 | chore | done | `pod-relay` takes the paths of the HTTP road and of the layer from `pod_relay_core::ssh::routes::path` |
| [T-3390](transport.md) | P2 | S | M1 | defect | done | `pod-dns`: the reason of a resolver whose dial failed repeats the lead "opening the connection" of the dial of the target (PodUtils/podnet#994) |
| [T-3393](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: the payload of a new session gets the default SIGHUP (PodUtils/podvm#797, ask 1) |
| [T-3394](podvm.md) | P2 | M | M6 | defect | done | `pod-enter`: a caller in a namespace that maps the ids changes to them with no nested lock namespace (PodUtils/podvm#794, ask 1) |
| [T-3395](podvm.md) | P2 | M | M6 | defect | done | `pod-enter`: a join of a run whose payload changes to the ids of its plan takes no lock of the mounts (PodUtils/podvm#794, ask 1) |
| [T-3400](upkeep.md) | P1 | S | M5 | chore | done | `upstream.yml` 48099123924 is red: the sources of `pod-derp`, `pod-iroh`, `pod-link`, `pod-relay`, `pod-relay-core` and `pod-services` moved in podssh, podnet and podvm |
| [T-3401](services.md) | P2 | S | M5 | chore | done | `services.yml`: `podos-kernels` at the release `podos-20261205-1ba8863`, the newest is `podos-20261208-766fa28` |
| [T-3402](roads.md) | P2 | S | M5 | defect | done | `pod-derp`: `a_fetched_copy_admits_nobody_before_its_first_answer_and_past_its_grace` fails where the file system keeps fine times |
| [T-3403](relay.md) | P2 | M | M2 | defect | done | `pod-link`: three tests of the closed port and of the preface fail on Windows (os error 10053, a QUIC handshake over 10 s, a reset of the UDP carrier) |
| [T-3404](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: `pair.rs:262` and `forward_plain.rs:241` fail on Windows |
| [T-3405](fleet.md) | P1 | S | M6 | defect | done | `pod-unit`: the credential path of a unit has backslashes when the host is Windows (`a_unit_of_the_system_is_its_golden_text`, `a_secret_of_a_unit_of_the_system_is_a_credential_of_systemd`) |
| [T-3406](roads.md) | P1 | S | M4 | defect | done | `pod-relay-serve`: the unit text of `podrelay print-unit` has the credential path of the host (`unit.rs:90`, `tests.rs:133`) |
| [T-3407](fleet.md) | P2 | S | M6 | defect | done | `pod-release`: `a_tool_of_two_files_lands_both_in_one_directory` fails on Windows ("/initrd has SHA-256" is not in the text) |
| [T-3408](relay.md) | P2 | S | M2 | defect | done | `pod-session`: `an_idle_websocket_link_holds_through_a_connect_proxy` times out on Windows |
| [T-3409](roads.md) | P2 | S | M4 | defect | done | `pod-iroh`: `an_attempt_past_the_burst_of_its_source_gets_no_answer` fails on powerpc64le under emulation |
| [T-3410](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: `ns_pid::the_parent_check_of_pid_1_reads_a_pidfd` fails on loongarch64: the pidfd is still open after the check |
| [T-3427](relay.md) | P3 | S | M2 | defect | done | `pod-link`: a UDP listener on Windows pauses 50 ms at each reset of a gone peer, and a dial over an unconnected socket ends at it |
| [T-3452](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: give the outcome of the `/proc` step to the parent: fresh, bound from the host, or none with the errno (PodUtils/podvm#806, ask 1) |
| [T-3453](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: take `EACCES` like `EPERM` for the bind of the host's `/proc`, and name the errno in the line (PodUtils/podcrates#317, ask 1) |
| [T-3454](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: a plan option `proc` with `Fresh`, `Bind` or `Auto` that trades the PID namespace for a bound `/proc` where a fresh procfs is denied (PodUtils/podcrates#317, ask 2) |
| [T-3455](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: end every process of a payload that has no PID namespace (PodUtils/podcrates#317, ask 3) |
| [T-3456](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: a mapped range for a host-root caller, with the identity as the default (PodUtils/podcrates#318, asks 1, 3 and 4) |
| [T-3457](podvm.md) | P2 | S | M6 | feature | done | `pod-hostprobe`: `subid` returns the lines of `root`, and rows for a usable range of the caller and of root (PodUtils/podcrates#318, ask 2; PodUtils/podcrates#320, ask 2) |
| [T-3458](podvm.md) | P2 | M | M6 | feature | done | `pod-hold`: a netns with maps that the caller gives, multi-range, with `setgroups` allowed (PodUtils/podcrates#319, ask 1) |
| [T-3459](podvm.md) | P2 | M | M6 | feature | done | `pod-hold`: make only the net namespace and its wire inside a user namespace that the caller owns (PodUtils/podcrates#319, ask 2) |
| [T-3460](podvm.md) | P3 | M | M6 | feature | done | `pod-hold`, `pod-hostprobe`: return the wire of a netns (`tun` or `veth`), document why, and add the row `netns wire` (PodUtils/podcrates#319, ask 3; PodUtils/podcrates#320, ask 3) |
| [T-3461](podvm.md) | P2 | M | M6 | feature | done | `pod-hostprobe`: rows for a denied proc mount and for the bind of `/proc` in a new user namespace (PodUtils/podcrates#320, ask 1 and ask 5) |
| [T-3462](podvm.md) | P2 | M | M6 | feature | done | `pod-hostprobe`: a per-rung isolation answer from the rows (`user`, `pid`, `proc`, `net`) in `Findings` and `Selection` (PodUtils/podcrates#320, ask 4) |
| [T-3463](foundation.md) | P1 | S | M5 | defect | done | `cargo test -p pod-tls --lib` does not compile with the default features: four test modules call `crate::crypto::ring_classical()`, which needs the feature `ring` |
| [T-3466](roads.md) | P2 | S | M4 | feature | done | `pod-relay-serve`: `/relays.json` of the ts and iroh relays and `/derpmap.json` at a middleware |
| [T-3481](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: `mount_each` never binds the host's `/proc` in a PID namespace, by a check of the code (PodUtils/podvm#806, ask 4) |
| [T-3488](roads.md) | P3 | S | M4 | defect | done | `pod-relay-serve`: a request of another road on a connection that the HTTP road kept gets the ssh road's answer |
| [T-3489](upkeep.md) | P1 | S | M5 | chore | done | The locks take serde 1.0.230: crates.io yanked serde, serde_core and serde_derive 1.0.229 |
| [T-3505](roads.md) | P2 | M | M4 | feature | done | `pod-relay-serve`: the DERP road, the iroh road and the HTTP road end their sessions at a planned stop with no word of a restart |
| [T-3506](roads.md) | P3 | S | M4 | docs | done | `pod-relay-core`: the documents of the ssh relay at a middleware name no close `1012` of a planned stop |
| [T-3507](roads.md) | P3 | S | M4 | defect | done | `pod-relay-serve`: `/relays.json` takes the caps of connections from fields of `Ssh`, not from the daemon's budget |
| [T-3516](roads.md) | P3 | S | M4 | defect | done | `pod-derp`: a node takes DERP's restart frame as a lost link, and a planned stop of its home can move it to another server |
| [T-3517](roads.md) | P3 | S | M4 | feature | done | `pod-relay-serve`: the one-POST form of the HTTP road ends at a planned stop as a cut, with no word of a restart |
| [T-3526](fleet.md) | P3 | S | M8 | defect | done | `pod-release`: the manifest `pvm-host-artifact.json` of podos has the field `host_notes`, which the reader refuses |
| [T-3551](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: a leg of the userns tests that runs 0 tests passes |
| [T-3552](upkeep.md) | P3 | M | M5 | chore | done | `scripts/ci/userns-tests.sh` fails in an unprivileged Incus container: whiteout, uid_map range and binfmt_misc (host limit or defect, not compared) |
| [T-3568](fleet.md) | P2 | S | M8 | defect | done | `pod-release`: `tool` refuses a member path with a leading `./`, the form that the facts of `podos-qemu` have |
| [T-3576](services.md) | P2 | S | M5 | chore | done | `services.yml` 48222721244: `podos-kernels` at the release `podos-20261208-22f8048`, eleven Syncthing relays leave the set |
| [T-3581](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: the user namespace of the rung with a subordinate range takes no lock for a payload of another uid (PodUtils/podvm#794, ask 1) |
| [T-3582](podvm.md) | P3 | S | M6 | defect | done | `pod-testkit`: the range of `again_as_root_of_a_range` follows the ids that the host maps (T-3552) |
| [T-3585](roads.md) | P3 | S | M4 | defect | done | `podrelay`: the fetches of the daemon (the feed of DERP keys, the list of keys of `--mint keys:https://`, ACME) dial directly, not through the host's proxy |
| [T-3586](roads.md) | P3 | M | M4 | feature | done | `podrelay serve --mint net`: the daemon mints for the members of a net |
| [T-3596](services.md) | P2 | S | M5 | defect | done | `pod-services-watch`: the form `key` of `http-json` must name each item of a set that is gone in one run |
| [T-3612](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: `the_payload_in_a_pid_namespace_leads_the_session_of_its_terminal` failed under load in two runs |
| [T-3625](relay.md) | P2 | S | M2 | defect | done | `pod-link` without the feature `dns` fails clippy with dead code: `CarrierError::renamed` has no caller |
| [T-3626](relay.md) | P2 | S | M2 | defect | done | The plant `link-udp-no-fast-resend` is MISSED when the planted test fails by the silence of the peer (T-1052) |
| [T-3627](upkeep.md) | P3 | S | M5 | chore | done | The hand-off draft lines miss the done entries T-3063 to T-3596, T-3394, T-3581 and T-3582 |
| [T-3630](roads.md) | P3 | S | M4 | chore | done | one rule of the name of a net's member and of a deployment: `pod_relay::pool::signed::check_name` and `pod_identity::net::check_name` |
| [T-3661](relay.md) | P2 | S | M1 | defect | done | `pod-core`, `pod-link`: `chain_of` of a `CarrierError` says the cause two times, the second time with " (os error N)" (PodUtils/podnet#997) |
| [T-3673](roads.md) | P3 | S | M4 | measurement | open | `podrelay`: Go's DERP client (tailscaled, derpprobe) against a TLS listener that offers `h2` |
| [T-3674](roads.md) | P3 | S | M4 | feature | done | `pod-relay`: the upgrade that carries a cover's credential (podssh-ws `connect_with_cover`) |
| [T-3691](fleet.md) | P2 | M | M2 | feature | done | `pod-hostprobe`: the listening TCP sockets of a host, and a pure parser of `/proc/net/tcp` (PodUtils/podssh#406, ask 1) |
| [T-3692](relay.md) | P2 | L | M4 | feature | open | `pod-e2e`: the records are shaped by a `pod-shape` `Shaper`, and the hello offers shaping (PodUtils/podssh#406, ask 2) |
| [T-3693](roads.md) | P2 | M | M4 | feature | done | `podrelay serve`: a cover page at `/` by default, with no word that names a protocol (PodUtils/podssh#406, ask 3, part 1) |
| [T-3694](roads.md) | P2 | S | M4 | feature | blocked | The relay deployment: a neutral hostname, and the current names kept as aliases (PodUtils/podssh#406, ask 3, part 2) |
| [T-3695](roads.md) | P2 | M | M4 | feature | done | `pod-relay`: `Figures` gives the client leg and the target leg, timed to the first byte of the target round by round (PodUtils/podssh#406, ask 4, part 1) |
| [T-3696](roads.md) | P2 | L | M4 | feature | done | `pod-relay`: a rank for each (host, target), with a short TTL and a bounded number of targets (PodUtils/podssh#406, ask 4, part 2) |
| [T-3708](fleet.md) | P3 | S | M2 | chore | done | `pod-hold` has its own `parse_socket_link`, a copy of the one in `pod_hostprobe::net::listen::host` |
| [T-3712](roads.md) | P3 | S | M4 | defect | open | Under a cover the open mint answers a GET and an empty POST in its own words, with no `Server` header |
| [T-3800](upkeep.md) | P3 | S | M5 | chore | done | No check finds two rows of one call id in docs/decisions.md |
| [T-3801](upkeep.md) | P3 | S | M5 | chore | done | The hand-off draft lines miss the entries of the merged wip branches |
| [T-3802](upkeep.md) | P2 | S | M5 | defect | done | Two runs of `scripts/agent/check.sh` on one shared target break the build of each other |
| [T-3830](upkeep.md) | P2 | S | M5 | defect | done | `scripts/agent/check.sh` passes a tree whose `Cargo.lock` does not match its manifests |
| [T-3854](transport.md) | P3 | S | M1 | defect | partial | `pod-devtunnel`: the line of a refused locator names the host that was asked, not the global host (PodUtils/podssh#408) |
| [T-3855](relay.md) | P1 | S | M2 | defect | done | `pod-relay`: the wait after a `409` of the reverse road is at most the time that the window has left (PodUtils/podssh#409, ask 1) |
| [T-3856](roads.md) | P2 | M | M4 | feature | done | `pod-derp`: a client makes the DERP key of a member from its Ed25519 public key, or the join request carries the ticket (PodUtils/podssh#409, ask 2) |
| [T-3857](transport.md) | P2 | L | M2 | feature | done | `pod-netstack`: a filter of the frames of a guest that drops the packets to the loopback and to the addresses of the host on a user-mode network (PodUtils/podvm#796) |
| [T-3858](upkeep.md) | P1 | M | M5 | release | done | The release `v0.92.0`: the done asks of podvm (T-3063, T-3068, T-3394, T-3395, T-3452, T-3453, T-3454, T-3481) go into a tag (PodUtils/podvm#808) |
| [T-3859](fleet.md) | P3 | S | M8 | feature | done | `pod-release`: `Tool::dir_in(store, arch)`, the name of the store directory of a tool of several assets (PodUtils/podvm#789, ask 3) |
| [T-3860](upkeep.md) | P2 | S | M5 | docs | done | The notes of `v0.90.0` and `v0.91.0` leave out `pod_relay::Settings::session_budget` and the variant `pod_relay::token::Origin::Lease` (PodUtils/podssh#413, finding 1) |
| [T-3861](upkeep.md) | P2 | S | M5 | defect | done | `scripts/check-api-fields.py` sees a new, a lost or a retyped variant of a public enum (PodUtils/podssh#413, finding 1) |
| [T-3862](transport.md) | P2 | S | M1 | feature | done | `pod-tls`: `server` takes a P-384 key, or a helper makes a key that it takes (PodUtils/podssh#413, finding 2) |
| [T-3863](podvm.md) | P2 | M | M6 | defect | done | `pod-enter`: the line of a refused optional mount is written once, after the last step of the setup passes (PodUtils/podvm#809, ask 1) |
| [T-3864](podvm.md) | P2 | L | M6 | feature | done | `pod-enter`: a payload of uid 0 where `pivot_root` gives EPERM enters a nested user namespace and tries again (PodUtils/podvm#809, ask 2) |
| [T-3890](upkeep.md) | P1 | S | M1 | defect | done | `pod-dns`: `a_fast_nxdomain_of_the_first_operator_gives_the_second_no_connection` still fails on each target of qemu-user after the head start of T-2999 |
| [T-3891](upkeep.md) | P2 | S | M4 | defect | partial | `pod-relay-serve`: `a_minted_token_opens_the_forward_road_and_a_get_of_the_mint_is_405` gets a connection reset on macOS |
| [T-3892](upkeep.md) | P2 | S | M1 | defect | partial | `pod-proxy`: `a_silent_tls_peer_ends_at_the_stage_of_tls` gives the plain text of the dial on Windows |
| [T-3893](upkeep.md) | P2 | S | M2 | defect | partial | `pod-link`: `one_mib_each_way_through_the_standin` of the IRC road meets its limit of 60 s on Windows ARM64 |
| [T-3894](upkeep.md) | P1 | S | M5 | chore | done | `upstream.yml` is red: six blocks changed in podssh, podnet and podvm after their pins |
| [T-3895](upkeep.md) | P3 | S | M5 | chore | open | A test machine for the builds and the full check of the lead session (GitHub #322) |
| [T-3975](services.md) | P1 | S | M5 | feature | done | `pod-services`: `podos-qemu` and `podos-qemu-system` at the release `podos-20261209-fdc1262`, with `host-loopback=off` of `-netdev user` (PodUtils/podvm#811) |
| [T-3980](transport.md) | P2 | S | M1 | feature | open | `pod-dns`: the cache of fresh addresses before the system resolver, or beside it (PodUtils/podssh#415, ask 1) |
| [T-3981](transport.md) | P3 | S | M1 | feature | done | `pod-dns`: a typed hint in `Unresolved` (PodUtils/podssh#415, ask 2) |
| [T-3982](relay.md) | P2 | M | M2 | feature | done | `pod-relay`: a `Tried` for the cleartext attempt, with its road and its `ConnectError` (PodUtils/podssh#415, ask 3) |
| [T-3985](upkeep.md) | P2 | S | M5 | defect | done | No git conflict marker in a tracked file passes the checks |
| [T-3990](relay.md) | P2 | S | M2 | feature | done | `pod-relay`: `Settings::h2_shape` gives the shape of the HTTP/2 connections of the forward road (PodUtils/podssh#416, ask 1) |
| [T-3991](transport.md) | P2 | S | M1 | feature | done | `pod-ws`: a connection that a server ends under a shape other than `existing` gets one `existing` connection before HTTP/1.1 (PodUtils/podssh#416, ask 2) |
| [T-3992](transport.md) | P3 | S | M1 | feature | done | `pod-tls`: a store hook on the ECH `Cache` loads and saves the hits and the misses with their time to live (PodUtils/podssh#416, ask 3) |
| [T-3993](foundation.md) | P2 | S | M0 | feature | done | `pod-core`: `read_own` refuses a link with no hint at `<(...)` for a caller that reads the same file again (PodUtils/podssh#416, ask 4) |
| [T-3994](foundation.md) | P2 | S | M0 | defect | done | `pod-todo`: `remap` of a large file with changes far apart marks each line between the hunks as changed, because the middle is above `MAX_CELLS` (PodUtils/podssh#416, ask 5) |
| [T-4005](podvm.md) | P1 | S | M6 | defect | done | `pod-enter` live tests `ids` and `reap` fail in CI: the lock of a range and the NOFORK `sleep` of busybox 1.36 |
| [T-4075](podvm.md) | P3 | S | M6 | defect | done | `pod-enter`: the payload of a terminal keeps SIGINT and SIGQUIT as ignored where the caller ignores them |
| [T-4120](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: `rank::order` is not transitive: a chain of ties puts a fast host behind a slow one (PodUtils/podssh#419, ask 1) |
| [T-4140](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: a host that a won race cut is not recorded as failed, so the next session does not try it last (PodUtils/podssh#419, ask 2) |
| [T-4145](upkeep.md) | P3 | S | M5 | defect | done | A root in a user namespace that the caller made leaves its qemu registration in the `binfmt_misc` instance of that namespace |
| [T-4150](roads.md) | P2 | M | M4 | feature | done | `pod-derp`: `Dialer::link` takes one bound for the whole attempt across its servers (PodUtils/podssh#420, ask 1) |
| [T-4151](roads.md) | P2 | S | M4 | feature | done | `pod-derp`: an `Event` for each server that an attempt of `Dialer::link` missed, with its reason (PodUtils/podssh#420, ask 2) |
| [T-4152](roads.md) | P2 | S | M4 | feature | done | `pod-derp`: a `NOT_HERE` from the ticket's own server ends the attempt of `Dialer::link` at once (PodUtils/podssh#420, ask 3) |
| [T-4153](roads.md) | P2 | S | M4 | feature | done | `pod-derp`: the stand-in server answers a packet to a key that is not connected with `PEER_GONE` and `NOT_HERE`, as derper does (PodUtils/podssh#420) |
| [T-4155](upkeep.md) | P2 | S | M5 | defect | done | `scripts/agent/check.sh` passes a run in which the `userns` suite skipped its tests |
| [T-4160](upkeep.md) | P1 | M | M5 | defect | partial | The nightly does not compile `pod-relay-serve` on Windows and `pod-testkit` on macOS |
| [T-4165](upkeep.md) | P2 | S | M5 | defect | partial | Under qemu-user riscv64 the flood of `a_slow_operator_meets_the_bound_and_the_nodes_other_session_goes_on` and the linger of `the_bytes_before_a_drop_reach_the_peer` outrun their bounds |
| [T-4170](upkeep.md) | P2 | S | M5 | defect | done | `ci.yml` builds Linux only, so a compile break on Windows or macOS reaches `main` |
| [T-4175](services.md) | P2 | S | M5 | chore | done | `services.yml` 48329226094: `podos-kernels` at the release `podos-20261209-20df62d` |
| [T-4190](fleet.md) | P2 | M | M8 | feature | blocked | `pod-release`: `Manifest::boot_requirements()` and `Manifest::fits_host(&HostCpu)`, the refusal of a kernel that a host cannot boot (PodUtils/podvm#814, ask 1) |
| [T-4191](fleet.md) | P2 | S | M8 | feature | done | `pod-release`: the roles `l2_kernel`, `l1_host_kernel` and `l1_host_modules` that podvm names (PodUtils/podvm#814, ask 2, names) |
| [T-4192](fleet.md) | P2 | S | M8 | defect | done | `pod-release`: the role `bench` of `uml-artifact.json`, which the reader refused |
| [T-4193](fleet.md) | P3 | S | M8 | feature | done | `pod-release`: a role that podos does not emit is an error with its name, and a test holds it (PodUtils/podvm#814, ask 2, unknown role) |
| [T-4195](upkeep.md) | P2 | S | M5 | defect | done | `plant-each.sh --apply` does not see a test EXPECT with two dots |
| [T-4196](upkeep.md) | P1 | M | M5 | defect | done | Two plants of the group `enter` run `userns-tests.sh` to its limit of 30 minutes |
| [T-4215](relay.md) | P3 | S | M2 | defect | done | `pod-link`: a zone of the DNS carrier that holds a character outside letters, digits, `-` and `_` is refused (PodUtils/podssh#349, ask 7) |
| [T-4216](transport.md) | P3 | S | M1 | feature | done | `pod-dns`: `txt::Answer` keeps the type of each record that it does not read (PodUtils/podssh#349, ask 9) |
| [T-4217](relay.md) | P2 | S | M2 | defect | done | `pod-relay`: a node that gets `503 reverse: unavailable` ends with a final `Exit` (PodUtils/podssh#403, ask 6) |
| [T-4240](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: the move of the root mount of T-3864 leaves the sysfs and proc of the host fully visible and checks only the uid map |
| [T-4250](podvm.md) | P2 | S | M6 | feature | done | `pod-rootfs`: `net::write_hosts` and `net::write_hostname` write `/etc/hosts` and `/etc/hostname` of a root with no completion (PodUtils/podvm#815) |
| [T-4255](relay.md) | P1 | S | M2 | feature | done | `pod-e2e`: `ends::opening()` gives the keys of the session whose target a node opens (PodUtils/podssh#424) |
| [T-4280](upkeep.md) | P1 | S | M5 | chore | done | `upstream.yml` job 148550225130 is red: two pinned files of `pod-relay-serve` moved in podssh after `3d268a64` |
| [T-4281](upkeep.md) | P2 | S | M5 | defect | done | `pod-wormhole`'s test of ntfy fails at random: each test writes the root file that another test reads |
| [T-4320](podvm.md) | P2 | S | M6 | defect | done | `pod-guest`: the test of the VNC check needs a stand-in emulator that lists no `-vnc` (`guest.yml` run 48373934325) |
| [T-4330](fleet.md) | P2 | S | M8 | defect | done | `pod-manual`: a `PAGER` that cannot start (`PAGER=nonexistent`) falls to the built-in pager with no line, while `PAGER=false` gets a line and the text (PodUtils/podssh#425) |
| [T-4340](fleet.md) | P3 | S | M8 | feature | done | `pod-hostprobe`: `hostfacts` gives `audit.rules` as `not read`; read the count of audit rules through the audit netlink |
| [T-4350](upkeep.md) | P2 | M | M5 | defect | done | The dry run of `publish.yml` fails: the package of `pod-iroh` with the feature `server` does not build against the iroh-relay of crates.io |
| [T-4355](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: the exec of the payload tries `ETXTBSY` again for a short time (`tests/hostname.rs:99`, full check of round5) |
| [T-4356](podvm.md) | P3 | S | M6 | chore | done | `pod-extract`: `flatten` keeps one body for each writer and each closure (PodUtils/podvm#817) |
| [T-4357](podvm.md) | P3 | S | M6 | chore | blocked | `crypto_box` and `spake2` keep `curve25519-dalek` 4 in the lock file |
| [T-4358](upkeep.md) | P1 | S | M5 | chore | done | `deny` fails: the lock file holds `ecdsa` 0.17.0, a yanked release |
| [T-4359](upkeep.md) | P1 | M | M5 | release | done | The release `v0.93.0`: the asks of podssh, podvm and podnet that are done on `main` go into a tag |
| [T-4365](podvm.md) | P2 | S | M6 | defect | done | `pod-enter`: the two tests of `tests/hostname.rs` race on `ETXTBSY` |
| [T-4366](transport.md) | P1 | S | M2 | defect | done | `pod-netstack`: the guard of the host passes an IPv4 fragment with IP options, DHCP to the IPv6 gateway and the addresses that the host gets later |
| [T-4367](fleet.md) | P2 | S | M2 | feature | done | `pod-hostprobe`: the pure parser of `/proc/net/tcp` builds on each OS (PodUtils/podssh#427) |
| [T-4368](fleet.md) | P2 | S | M6 | feature | done | `pod-hostprobe`: a reader of the memory that a host leaves: `memory::{meminfo, room, room_up, left}` (PodUtils/podvm#819) |
| [T-4369](fleet.md) | P3 | S | M6 | feature | done | `pod-enter`: the rule `binds_host_proc` is public as `pod_enter::binds_host_proc` (PodUtils/podvm#818) |
| [T-4370](transport.md) | P2 | M | M2 | feature | done | `pod-identity`: `net` serves a caller that writes the document and words its own refusals (PodUtils/podssh#428, COORD-189) |
| [T-4380](upkeep.md) | P1 | S | M5 | defect | done | `ci` of the release candidate fails: the test of a box of another uid takes uid 1001, and the example `hostfacts` does not build on Windows |
| [T-4381](upkeep.md) | P1 | S | M5 | chore | done | `deny` fails: `p521` 0.14.0 is yanked and its ECDSA signer can leak the private key (RUSTSEC-2026-0662) |
| [T-4390](upkeep.md) | P2 | S | M5 | chore | done | Dependabot updates: the minor and patch group, and arti 0.48 to 0.49 |
| [T-4391](relay.md) | P2 | S | M2 | defect | partial | `pod-session`: the far end's `CLOSE` after a failed read or write of its application carries the cause (PodUtils/podssh#435, COORD-190) |
| [T-4392](relay.md) | P2 | S | M2 | feature | done | `pod-relay`: each link of the layer keeps its road, and the dialer names the road of the last link (PodUtils/podssh#436, COORD-191) |
| [T-4393](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: the outcome of the `/proc` step before the banner, and a plan that requires a `/proc` (PodUtils/podvm#823) |
| [T-4395](upkeep.md) | P2 | S | M5 | defect | done | A shared `CARGO_TARGET_DIR` of `scripts/agent/check.sh` grows with each tree, and the test build fails with `No space left on device` |
| [T-4396](relay.md) | P3 | S | M2 | defect | done | `pod-e2e`: the test `a_seal_and_an_open_block_on_nothing` (tests/blocks.rs:45) counted voluntary switches once under load |
| [T-4397](roads.md) | P1 | S | M4 | defect | done | `podrelay conform`: the rows of the version, the close codes and the DERP exchange read the deployments as the contract gives them |
| [T-4398](roads.md) | P1 | S | M4 | defect | open | The iroh Worker `iroh.relay.ajam.dev` answers `500` to `/llms.txt`, `/llms-full.txt`, `/relays.json` and `POST /v1/mint` |
| [T-4399](roads.md) | P1 | S | M4 | defect | open | The middleware `mw-lax-1` runs podssh 1.1.0-beta.3: its documents give the contract 2026-10-03-r2, no close codes of the forward road and of DERP, and the ssh relay's `/relays.json` at the iroh and ts names |
| [T-4480](roads.md) | P2 | S | M2 | defect | open | A client's probe of a middleware takes a stale build as healthy: `judge` does not read the contract version or the service of `/health` |
| [T-4481](relay.md) | P1 | S | M2 | defect | done | `pod-relay`: the QUIC road sends a plain hello under strict ECH; QUIC seals its hello with the kept list or is held back with a note (PodUtils/podssh#438 ask 1, COORD-193) |
| [T-4482](relay.md) | P2 | M | M2 | defect | done | `pod-ws`, `pod-relay`, `pod-relay-serve`: a proxy's 403 page is said as the relay's policy, with its HTML echoed (PodUtils/podssh#438 ask 2, COORD-193) |
| [T-4483](relay.md) | P2 | S | M2 | feature | done | `pod-quic`, `pod-tls`: a sealed hello on QUIC: `connect::tls` takes an ECH configuration, `pod-tls` gives the sealed configuration and the kept list (PodUtils/podssh#438 ask 3, COORD-193) |
| [T-4490](roads.md) | P1 | S | M4 | defect | done | `podrelay`: the tests of `mint` use unix permissions with no gate, and the check of Windows fails |
| [T-4491](relay.md) | P2 | S | M2 | defect | done | `pod-transit`: the test `two_ends_meet_and_carry_one_mib_each_way` got a reset from the transit relay in `ci` |
| [T-4492](podvm.md) | P1 | S | M6 | defect | done | `plants`: three plants of `pod-enter` are missed on the runner of GitHub |
| [T-4500](podvm.md) | P2 | M | M6 | feature | done | `pod-enter`: a join into a run whose user namespace does not map the caller changes to uid 0 or to the ids of its plan (PodUtils/podvm#826) |
| [T-4501](podvm.md) | P1 | S | M6 | defect | done | `pod-enter`: a change of the ids leaves the child not dumpable, also with `fs.suid_dumpable` 1 |
| [T-4502](podvm.md) | P2 | M | M6 | defect | done | `pod-enter`: the child of a run of `Plan::userns_range` stays not dumpable from its change to uid 0 to its `execve` |
| [T-4503](adapters.md) | P1 | M | M2 | defect | done | `pod-warp`: a dropped MASQUE send can cut a capsule, and each name of a dial costs a TCP question for each family |
| [T-4504](relay.md) | P1 | M | M2 | defect | done | `pod-relay`: the order of the hosts follows the relay open only, not the data path of the session |
| [T-4505](relay.md) | P3 | S | M2 | defect | done | `pod-relay`: a withdrawal can report success after a concurrent replacement of the home directory |
| [T-4506](foundation.md) | P2 | S | M0 | feature | done | `pod-core`: a `Dial` says when it carries no UDP |
| [T-4507](foundation.md) | P2 | S | M0 | feature | done | `pod-hold`: builders of ICMP unreachable and echo reply |
| [T-4508](relay.md) | P2 | S | M2 | feature | done | `pod-relay-serve`: a web page can use the forward road of a middleware and read the mint and the pool |
| [T-4509](foundation.md) | P2 | S | M0 | feature | done | `pod-core`: a carrier mark of the process, so that a router on the same host does not send the carrier into its own tunnel |
| [T-4510](relay.md) | P1 | S | M2 | defect | done | `pod-derp`: a WebSocket message of the server is larger than the read limit of the client of Tailscale (GitHub #338) |
| [T-4511](relay.md) | P2 | M | M2 | defect | open | `pod-derp`: the queue drops of the server, the message bound in the contract, and its check in `podrelay conform` (GitHub #338) |
| [T-4512](relay.md) | P2 | L | M2 | feature | open | The shared pieces of a browser console: a LocalAPI client, tickets, terminal control frames and `pod-term` for wasm32 (GitHub #337) |
| [T-4513](relay.md) | P2 | M | M4 | feature | done | `pod-rdcleanpath`: the server side of RDCleanPath for browser RDP (GitHub #336) |
| [T-4514](relay.md) | P2 | L | M4 | feature | open | `pod-rdcleanpath`: a fuzz target, vectors of real clients, the wasm build, plants and the RDPGFX tap (GitHub #336) |
| [T-4515](upkeep.md) | P2 | S | M5 | chore | done | Dependabot updates: `windows-sys` 0.101, and the minor and patch group with `tar` 0.4.47 and OpenSSL 4.1 |
| [T-4516](upkeep.md) | P2 | S | M5 | chore | open | `rustls` 0.23.49 changes the key exchange groups on the wire: choose the groups before the update |
| [T-4517](roads.md) | P2 | L | M4 | feature | open | `pod-ts`: a node on a private tailnet with a long path and loss: its DERP map, WebSocket for each region, the queue and the path choice (GitHub #339) |
| [T-4518](upkeep.md) | P2 | S | M5 | defect | open | `cloud-setup.sh`: hold the pins of zig and cargo-zigbuild, and fail when a requested tool is missing (GitHub #340) |
| [T-4519](upkeep.md) | P3 | S | M5 | defect | done | `pod-todo`: a pull request that GitHub deleted has a line in the list of the numbers |
| [T-4520](relay.md) | P2 | S | M2 | feature | done | `pod-relay-serve`: a client that cannot read after its own Close says the end of its side in a frame |
| [T-4521](adapters.md) | P1 | S | M3 | defect | done | `pod-warp`: a team account has a word in `managed`, and a field of an unknown form costs the device (PodUtils/podnet#1075) |
| [T-4522](relay.md) | P1 | M | M4 | feature | partial | `pod-portal`: a server of WebSockets that copies each one to a fixed local target, and `podportal` |
| [T-4523](relay.md) | P1 | M | M2 | feature | partial | `pod-relay`: one stream past the limits of a relay's session and past the loss of a relay, and the limits as a document |
| [T-4524](adapters.md) | P1 | S | M3 | defect | done | `pod-warp`: a new TUN session sends TCP at once, and the caller filters its packets (PodUtils/podnet#1075) |
| [T-4525](relay.md) | P1 | M | M2 | defect | done | `podrelay`: no cap of the bytes of a session by default, a flag for a cap, and the cap of the reverse road in `/relays.json` |
| [T-4526](relay.md) | P1 | M | M2 | feature | partial | `pod-relay`: one stream over the reverse road carries 10 MB/s and more: the relay publishes its queue, and the window follows it |
| [T-4527](relay.md) | P1 | S | M2 | feature | done | `pod-relay`: a pair says that its node serves the resumable layer (PodUtils/podnet, item N4) |
| [T-4528](transport.md) | P2 | M | M1 | defect | open | `pod-ws`: `watch_liveness` counts a client that nobody reads as silent, and the default `bridge` cuts its raw stream at a Close |
| [T-4529](roads.md) | P1 | L | M4 | feature | done | `podrelay`: nets that the relay does not know before: a signed list for each owner's key, legs by key between its members, and pairs that survive a restart |
| [T-4530](podvm.md) | P2 | S | M6 | defect | done | `pod-guest`: the squashfs reader makes room for the size that an inode states before a block reads |
| [T-4531](adapters.md) | P2 | S | M5 | defect | done | `pod-cloudflare`: cloudflared 2026.12.2: the edge gets TLS 1.3 alone, and the pin moves |
| [T-4532](relay.md) | P1 | M | M2 | defect | partial | `pod-ws`, `pod-relay-serve`: an upload through a relay waits for a slow target, by the count of the bytes that it took |
| [T-4533](transport.md) | P1 | S | M2 | defect | done | `pod-netstack`: the data to the app goes in pieces of 4 KiB, and a read gives one piece |
| [T-4534](relay.md) | P1 | M | M4 | defect | done | `pod-portal`: a stall that comes late, connects refused at a replacement, a head with two readings, and the slot of a stopped client |
| [T-4535](relay.md) | P1 | M | M4 | defect | partial | `pod-portal`: each login refused on a host with many sockets, memory that grows with the logins, and four small faults of the second trial |
| [T-4536](relay.md) | P1 | S | M4 | defect | done | `pod-services`, `pod-relay-core`, `pod-relay-serve`: the contracts of 2026-12-25 of the three relays, and a newer contract is no failure of `podrelay conform` |
| [T-4537](upkeep.md) | P1 | S | M5 | defect | partial | Tests that take a Unix system for granted fail on Windows, and a Windows machine with no tools of Microsoft runs the tests |
| [T-4538](transport.md) | P1 | S | M1 | defect | done | `pod-core`: a UDP server on Windows ends at a client that closes its port before the answer |
| [T-4539](upkeep.md) | P1 | S | M5 | defect | partial | The nightly is red for tests that measure the speed of an emulator or need 127.0.0.2 |
| [T-4540](adapters.md) | P2 | S | M3 | defect | done | `pod-warp`: a session that a relay cuts can lose the cause of its end |
| [T-4541](transport.md) | P2 | S | M1 | defect | done | `pod-link`: the dns carrier over HTTPS opens connection after connection when an open takes more than 2 s |
| [T-4542](relay.md) | P3 | S | M2 | defect | done | `pod-relay`: on Windows a live list misses a pool file that two writes made in one tick of the clock |
| [T-4543](foundation.md) | P2 | S | M0 | defect | done | `pod-core`: on Windows a private file and a replace refuse a path of more than 260 characters |
| [T-4544](relay.md) | P3 | S | M4 | defect | done | `pod-relay-serve`: a client that sends a message over the bound can lose the `1009` of the relay |
| [T-4545](upkeep.md) | P3 | S | M5 | defect | open | Ten tests of `pod-relay-serve` need a umask of 0022 |
| [T-4550](relay.md) | P1 | S | M4 | defect | partial | `pod-relay`: the first bytes of a session at a node can go before its `ready`, and are lost |
| [T-4551](transport.md) | P0 | S | M1 | defect | partial | `pod-netstack`: the events of a stack stay in memory when nobody reads them |
| [T-4552](relay.md) | P1 | S | M4 | defect | done | `podrelay`: a client of the mailbox can fill the memory of the relay with no token |
| [T-4553](relay.md) | P1 | S | M4 | defect | done | `podrelay`: control frames wait for a node that does not read, with no bound |
| [T-4554](relay.md) | P2 | M | M4 | defect | done | `pod-link`, `pod-portal`, `pod-relay-core`, `pod-relay-serve`: the smaller places where memory or a file only grows |
| [T-4555](relay.md) | P2 | S | M4 | defect | done | `pod-broker`: the test of Node.js fails in one of four runs with Node.js 24.24.0 |
| [T-4556](relay.md) | P1 | M | M4 | feature | partial | `pod-portal`: a connection that a client opens ahead of its login, whose target is dialed at the first data |
| [T-4557](relay.md) | P1 | M | M2 | defect | partial | `pod-ws`, `pod-session`, `pod-e2e`, `pod-relay`, `podrelay`: a bulk stream asks for large blocks of memory for each message |
| [T-4558](foundation.md) | P1 | M | M0 | feature | done | `pod-alloc`: one memory allocator for the static Linux binaries, with one pin and one setting |
| [T-4559](transport.md) | P1 | S | M1 | defect | done | `pod-netstack`: a reset and a timeout after the end of the read side are invisible |
| [T-4560](transport.md) | P1 | M | M1 | feature | partial | `pod-netstack`: each packet and each closed connection costs new memory |
| [T-4561](relay.md) | P1 | M | M4 | feature | done | `pod-relay`, `podrelay`: a wish for the place of a pair, the contract 2026-12-25-r4, and the cause in two refusals |
| [T-4562](relay.md) | P1 | M | M4 | defect | partial | `pod-portal`: an owner check of 1 ms, a hand-over that survives the death of the new server, and the small faults of the third trial |
| [T-4563](transport.md) | P0 | S | M1 | defect | done | `pod-netstack`: a segment behind the receive buffer stops the reactor |
| [T-4564](transport.md) | P0 | S | M1 | defect | done | `pod-netstack`: a SYN of the peer before the own SYN left stops the reactor |
| [T-4565](transport.md) | P0 | S | M1 | defect | done | `pod-netstack`: a RST in a window that does not exist stops the reactor |
| [T-4566](transport.md) | P0 | S | M1 | feature | partial | `pod-netstack`: a panic in smoltcp ends one socket, and not the stack |
| [T-4567](transport.md) | P2 | M | M1 | defect | done | `pod-netstack`: the first sequence numbers of smoltcp follow from some of them |
| [T-4568](transport.md) | P1 | S | M1 | defect | done | `pod-netstack`: a full outbound queue stops the timers of the sockets behind the first one |
| [T-4569](relay.md) | P1 | S | M4 | defect | done | `podrelay`: the Split-HTTP transport gets 404 from the daemon |
| [T-4570](transport.md) | P2 | M | M4 | defect | done | `pod-warp`: `route::set_dns` in a network namespace can change the resolver of the host |
| [T-4571](transport.md) | P2 | S | M4 | defect | done | `pod-proxy`: a refused CONNECT with no length waits for its body |
| [T-4572](transport.md) | P1 | S | M1 | defect | done | `pod-netstack`: a full outbound queue loses a fast retransmit, and the connection hangs |
| [T-4573](relay.md) | P1 | M | M4 | feature | partial | `pod-dial`: the client of `podportal` as a library for `podssh mux`, with a connection that waits ahead |
| [T-4574](transport.md) | P1 | S | M1 | defect | done | `pod-netstack`: an abort, a close and the wake of a write can get lost |
| [T-4575](relay.md) | P1 | S | M4 | defect | done | `pod-relay`: a switch for the reads of `/relays.json` that no caller asked for |
| [T-4576](relay.md) | P2 | M | M4 | feature | partial | `pod-relay`, `podrelay`: a relay says its queue and its byte cap in the frames that a client reads |
| [T-4577](transport.md) | P1 | M | M1 | defect | done | `pod-netstack`: a packet, a datagram, a write or a FIN waits for the tick or for ever |
| [T-4578](transport.md) | P2 | S | M1 | defect | done | `pod-netstack`: the RST of a timed-out connection is lost with the address of its listener |
| [T-4579](podvm.md) | P2 | S | M6 | defect | partial | `pod-enter`: `$PLATFORM` of the walk is not that of the loader in a user-mode Linux guest on an Intel CPU |
| [T-4580](upkeep.md) | P2 | S | M5 | defect | partial | Five tests fail in a guest whose network answers each name and each address |
| [T-4581](relay.md) | P1 | S | M4 | defect | done | `pod-relay`: an upload that starts at once is refused before the node is ready |
| [T-4582](transport.md) | P1 | S | M1 | defect | done | `pod-netstack`: a reader that is slower than 10 s after the end of the peer loses the last bytes and reads a clean end |
| [T-4583](transport.md) | P1 | S | M1 | defect | done | `pod-netstack`: a bound on the packets of a pass makes several streams fall to 1 % of their rate |
| [T-4584](transport.md) | P1 | S | M1 | defect | done | `pod-netstack`: a pump that gives no packet back costs more CPU than before the pool |
| [T-4585](transport.md) | P1 | S | M1 | defect | done | `pod-netstack`: a reset after the end of the peer is an error for the reader, and a copy then drops its last bytes |
| [T-4586](relay.md) | P1 | S | M2 | defect | done | `podrelay`: an operator that comes at the moment when the node is online hears that no node is there |
| [T-4587](upkeep.md) | P2 | S | M5 | defect | partial | `pod-services`: the facts of seven outside services moved |
| [T-4588](upkeep.md) | P2 | M | M5 | feature | done | `pod-release`: the manifest `podos-artifact-2` of the podos kernels |
| [T-4589](upkeep.md) | P3 | S | M5 | defect | partial | `pod-services`: a piping server that its owner suspended, and a domain that ends on 2027-01-17 |
| [T-4590](upkeep.md) | P3 | S | M1 | feature | open | `pod-devtunnel`: upstream opens `forwarded-tcpip` for a port that the host announces |
| [T-4591](upkeep.md) | P2 | M | M5 | defect | partial | `nightly.yml`: tests of the reverse road and of `pod-offline` that an emulator makes red, and three jobs at their time limit |
| [T-4592](upkeep.md) | P2 | M | M5 | chore | partial | `upstream.yml`: nine crates whose source has new commits |
| [T-4593](relay.md) | P1 | M | M2 | feature | partial | `pod-e2e`: an open session goes on when the owner removes its key from the net |
| [T-4594](transport.md) | P2 | S | M1 | feature | done | `pod-netstack`: a reset that goes after the last byte is acknowledged |
| [T-4595](relay.md) | P1 | M | M2 | defect | partial | `pod-ws`: two ends whose Pings cross on a full link stop each other |
| [T-4596](relay.md) | P1 | S | M2 | defect | partial | `pod-relay`: the door of a node bounds the life of a grant |
| [T-4597](relay.md) | P1 | M | M2 | defect | partial | `pod-iroh`: the far end asks its admission for each session |
| [T-4600](relay.md) | P1 | M | M2 | feature | done | `podportal`: a session that goes on after a broken WebSocket |
| [T-4601](relay.md) | P1 | S | M2 | feature | done | `podportal`: a new server takes the port from one that hangs |
| [T-4602](relay.md) | P1 | M | M2 | feature | done | `podportal`: a parent that starts the server again |
| [T-4603](relay.md) | P2 | S | M2 | feature | done | `podportal`: the owner of a port by its program |
| [T-4604](relay.md) | P2 | S | M2 | feature | done | `podportal`: a login waits a moment for a place |
| [T-4605](relay.md) | P3 | M | M2 | feature | open | `podportal`: the memory of an open session with no traffic |
| [T-4606](relay.md) | P2 | S | M2 | feature | done | `podportal`: a client whose connection is dead gives its place back |
| [T-4607](relay.md) | P3 | S | M2 | feature | done | `podportal`: a status socket whose path is longer than 107 bytes |
| [T-4608](relay.md) | P2 | S | M2 | defect | done | `podportal`: four servers replaced in 5 s leave nobody, and an empty data frame dials the target |
| [T-4609](relay.md) | P2 | L | M2 | feature | open | `podportal`: several logins on one connection, and one session over several |
| [T-4610](relay.md) | P3 | M | M2 | feature | open | `podportal`: a target that a second token names |
| [T-4611](relay.md) | P3 | M | M2 | feature | open | `podrelay`: a token for one use that its owner lists and revokes |
| [T-4612](relay.md) | P2 | S | M2 | defect | open | The relay contract: a session with no payload for 180 s ends, also with signs of life |
| [T-4613](relay.md) | P2 | S | M2 | defect | open | A plain upload over the reverse road that is faster than the node ends with `1011 relay backpressure` |
| [T-4614](relay.md) | P3 | S | M2 | defect | open | The published limits of a relay say what they count |
| [T-4615](fleet.md) | P3 | S | M8 | defect | partial | `pod-broker`: the test of the Go client takes each program with the name `go` for the Go toolchain |
| [T-4616](relay.md) | P3 | S | M2 | defect | partial | `podrelay`: `/health` leaves out `stun` and `qad` |
| [T-4617](upkeep.md) | P3 | S | M5 | defect | partial | Two tests fail on a guest: a socket name that is not UTF-8, and a wait that ends a part of a tick early |
| [T-4640](relay.md) | P1 | S | M2 | defect | done | `pod-session`: sessions whose targets are dialed at one moment pass the budget together |
| [T-4641](relay.md) | P1 | S | M2 | defect | done | `pod-relay`: an upload on the reverse road stops for ever when a Ping of the operator waits for a full socket |
| [T-4642](relay.md) | P2 | S | M4 | defect | done | `podrelay`: a planned stop can miss its Close `1012` to a slow client of the forward road |
| [T-4643](relay.md) | P1 | S | M4 | defect | done | `pod-relay`: an interrupted upload of a plain reverse session ends with a clean close |
| [T-4644](relay.md) | P3 | S | M4 | defect | done | `podrelay`: a renewal of a pair with no token gives no hint of the place of the token |
| [T-4645](services.md) | P2 | S | M5 | chore | done | `pod-services`: `ajam-relay` at the version 2026-12-29-r1 |
| [T-4646](relay.md) | P1 | S | M4 | defect | done | `podrelay`: a late frame of a closed session closes its node |
| [T-4647](relay.md) | P1 | M | M2 | feature | done | `pod-session`: a session moves to a faster road, and a late retry stays short |
| [T-4648](relay.md) | P1 | M | M2 | feature | done | `pod-ways`: the roads of a session and the doors of a node on one keeper |
| [T-4649](roads.md) | P1 | M | M4 | defect | done | Return a DERP node to its first home and find it after a move |
| [T-4650](relay.md) | P2 | M | M5 | chore | done | CI runs the proofs that a change needs |
| [T-4651](relay.md) | P1 | L | M2 | feature | done | `pod-ways`: the roads of the relay and of DERP, with one session over both |
| [T-4652](relay.md) | P1 | M | M2 | feature | done | `pod-ways`: the file `ways.json`, limits of bytes, and iroh as a road |
| [T-4653](relay.md) | P2 | S | M5 | defect | done | `pod-relay`: the test of the published queue fails in some runs |
| [T-4654](relay.md) | P1 | S | M2 | defect | done | `pod-session`: a dial does not make the stack of a session large |
| [T-4655](upkeep.md) | P2 | S | M5 | defect | done | `pod-release`: a rollback refuses the binary that an update of the umask 0002 kept |
| [T-4658](relay.md) | P1 | M | M2 | defect | done | `pod-ways`: a login over a pair with two ways costs one round trip more |
| [T-4659](upkeep.md) | P2 | S | M5 | defect | done | `plants.yml`: shard 0 of 8 runs over 90 minutes |
| [T-4660](upkeep.md) | P2 | M | M5 | defect | done | The plant `netstack-mark-has-no-fence` is not caught on some processors |
| [T-4661](upkeep.md) | P2 | S | M5 | defect | done | The nightly part for loongarch64 runs out of disk |
| [T-4662](upkeep.md) | P2 | S | M5 | defect | done | `pod-release`: a test of the kept binary fails at times with "Text file busy" |
| [T-4663](relay.md) | P2 | S | M2 | feature | done | `pod-e2e`: a constructor of `ends::Node` with admission and door |
| [T-4664](relay.md) | P2 | S | M2 | defect | done | `pod-derp`: the reason of a failure replaces the host of the server in the whole text |
| [T-4665](transport.md) | P2 | S | M1 | defect | partial | `pod-warp`: the second session says nothing |
| [T-4666](roads.md) | P2 | S | M4 | feature | done | `pod-cloudflare`: a quick tunnel refuses a deeper name |
| [T-4667](relay.md) | P2 | S | M2 | feature | done | `pod-ways`: a cause `Busy` for a 429 |
| [T-4668](relay.md) | P3 | S | M5 | defect | partial | `pod-portal`: the tests `replace` and `owner` each fail at times in CI |
| [T-4669](upkeep.md) | P3 | S | M5 | chore | done | A test helper compiles without the features that it needs |
| [T-4670](upkeep.md) | P2 | M | M5 | docs | done | The documents of the crates of the relay against their code |
| [T-4671](relay.md) | P1 | L | M2 | feature | done | `podrelay`, `podportal`: labels, owner tokens and a fixed end for relay pairs, and the far end in `podportal` |
| [T-4672](relay.md) | P1 | L | M2 | feature | open | `pod-copy`: one engine for copies of files and trees between two PodUtils peers |
| [T-4673](relay.md) | P2 | S | M2 | feature | done | `pod-ways`: a road that the caller saw go away gives no head start: `Ways::doubt` |
| [T-4674](relay.md) | P2 | M | M2 | feature | open | `pod-ways`: a long-lived operator keeps one greeted spare link |
| [T-4675](upkeep.md) | P2 | M | M5 | feature | done | The start of each program: a small command builds only its own arguments |
| [T-4701](upkeep.md) | P2 | S | M5 | defect | done | `pod-services-watch`: a silent STUN server and a resolver with no connection are no answer |
| [T-4702](upkeep.md) | P2 | S | M5 | defect | partial | `live.yml`: one failed step stops the later ones, and the transit test fails on a 429 of the relay |
| [T-4703](upkeep.md) | P3 | S | M5 | defect | partial | `pod-ways`: the offsets of the continuity test do not fit a 32-bit target |
| [T-4704](upkeep.md) | P2 | S | M5 | chore | done | The updates of Dependabot of 2026-12-31: `tokio`, three more crates and TruffleHog |
| [T-4705](relay.md) | P1 | M | M2 | feature | open | `podrelay`: the clients of one deployment spread over its hosts, with a drain and a list of the hosts |
| [T-4706](upkeep.md) | P2 | M | M5 | chore | partial | CI: one script builds and checks the programs of a release, and aarch64 runs on arm64 before the tag |
| [T-4707](relay.md) | P2 | M | M2 | defect | partial | A dial waits as `Retry-After` asks |
| [T-4708](relay.md) | P2 | S | M4 | measurement | open | `podportal`: the resident memory grows over many connections |
| [T-4709](relay.md) | P1 | M | M2 | feature | done | `pod-core`: held standard input: a command consumes no input before the far end accepts |
| [T-4710](relay.md) | P2 | S | M4 | feature | open | `podportal`: the pid and the start time of the supervisor in `status --json` |
| [T-4711](relay.md) | P2 | S | M4 | feature | open | `podportal`: the check of the owner of a target by the program and by the mount |
| [T-4712](relay.md) | P2 | S | M2 | feature | open | `pod-copy`: a list of names that a copy never takes, and says so |
| [T-4713](relay.md) | P2 | M | M2 | feature | open | `pod-copy`: owners, ACLs, extended attributes and capabilities as a choice for root on both sides |
| [T-4714](relay.md) | P2 | M | M2 | feature | open | A copy to one target uses several relay pairs |
| [T-4715](relay.md) | P1 | M | M2 | measurement | open | `podrelay`: the rate of one flow and of one relay pair |
| [T-4716](relay.md) | P1 | M | M2 | defect | done | `pod-relay`: the last frames of a link that breaks reach their reader |
| [T-4717](relay.md) | P1 | M | M2 | defect | partial | `pod-relay`: the operator of a session that the node ended does not wait after a cut |
| [T-4718](upkeep.md) | P2 | S | M5 | defect | open | `nightly.yml`: `the_only_relay_gives_a_new_pair_before_the_stream_ends` meets its limit on an emulator |
| [T-4719](upkeep.md) | P2 | S | M5 | defect | open | `nightly.yml`: `a_dead_client_gives_its_slot_back` takes a reading client for a dead one on macOS |
| [T-4720](upkeep.md) | P2 | S | M5 | defect | open | `nightly.yml`: `a_directory_that_names_nobody_is_taken` fails on a Windows runner |
| [T-4721](podvm.md) | P2 | S | M6 | feature | done | `pod-hold`: the caller has the pid of a held start before its execve ends |
| [T-4722](roads.md) | P2 | S | M4 | feature | done | `pod-warp`: the door of a later connection stays outside the tunnel |
| [T-4723](roads.md) | P2 | S | M4 | defect | done | `pod-egress`: a VLESS write that fails gives the refusal of the server |
| [T-4724](relay.md) | P2 | S | M2 | feature | done | `pod-core`: a program ends the pause of its node early |
| [T-4725](relay.md) | P2 | S | M2 | feature | open | `pod-ways`: the doors of a `Stand` hear the wake of the program |
| [T-4726](relay.md) | P3 | S | M2 | defect | open | The refusal of a node gives its counts, and `podportal` counts the life of a server from its first service |
| [T-4727](relay.md) | P2 | S | M2 | defect | open | `pod-session`, `pod-e2e`: the fixed limits of 30 s follow the road |
| [T-4728](upkeep.md) | P3 | S | M5 | defect | open | `nightly.yml`: `eight_sessions_of_one_process_share_one_connection_to_the_daemon` meets its limit on riscv64 |
| [T-4729](upkeep.md) | P3 | S | M5 | defect | done | `pod-link`: `tests/udp_loss.rs` was red one time |
| [T-4730](relay.md) | P2 | S | M2 | feature | open | `pod-session`: one flow of a pair has a window of 12 MiB where the relay takes it |
| [T-4731](relay.md) | P2 | M | M4 | feature | open | `podportal`: the sessions of `--resume` go to the new server of `--replace` |
| [T-4732](relay.md) | P3 | L | M2 | feature | open | `podrelay`: a restart hands its sockets to the new process |
| [T-4733](relay.md) | P2 | M | M2 | research | open | `podrelay`: UDP to a target, for WireGuard over a relay |
| [T-4734](roads.md) | P2 | S | M4 | defect | done | `pod-wg`: a peer that does not answer, or that lost the session, gets a new handshake at once |
| [T-4735](roads.md) | P2 | S | M4 | defect | done | `pod-warp`: a WireGuard handshake with no answer tries another port |
| [T-4736](relay.md) | P2 | S | M2 | defect | open | `podrelay`: a forward session has no end at 12 hours by default |
| [T-4737](relay.md) | P1 | M | M2 | defect | open | `podrelay`, `pod-relay`: a quiet or half-closed session does not end after seconds |
| [T-4738](roads.md) | P1 | M | M4 | defect | open | `pod-warp`: one flow through WARP is as fast as the edge allows |
| [T-4739](relay.md) | P1 | S | M2 | defect | open | `pod-session`: a target that ends while its input runs keeps its last output |
| [T-4740](relay.md) | P2 | S | M2 | defect | open | `pod-derp`, `pod-relay`: what came before a failed send is read at the places that stay |
| [T-4741](upkeep.md) | P2 | S | M5 | defect | open | tests: a dead port stays dead, and a check finds a port that is dropped and used again |
| [T-4742](transport.md) | P2 | S | M4 | feature | open | `pod-tls`: rustls 0.23.49 with the group of the fast handshake |
