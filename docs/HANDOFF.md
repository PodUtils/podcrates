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

- `v0.90.0` is out (tag at `5b8b2fd`, signed `SHA256SUMS`, the images of
  `ghcr.io/podutils`). Its hand-off is COORD-174 (#310): amend its section
  "Takes" at each take of a consumer; it closes when each consumer names
  the tag (call C780). It replaces COORD-166 (#297), which is closed.
- The runs of GitHub Actions start on a push, and the session dispatches
  each workflow directly (T-2411 done).

## Unfinished work on wip branches

None. The owner deletes the remote `wip/` branches. Take a `wip/` branch
by `origin/wip/NAME`, never by `FETCH_HEAD`: each worktree shares it.

## Draft lines for the hand-off of the next tag

Each change of `main` after `v0.90.0` that a consumer must act on gets
one line here, by consumer.

- podvm (T-2987): `pod-services` `podos-kernels` is `podos-20261205-1ba8863`. `unkernel.wasm`, `distros.json`, the TCG, PVM and UML kernels and their manifests changed; the images, `abi` 5 and the kernel versions stay. The QEMU services stay at `podos-20261204-30d303b`.
- podssh (T-2987): `syncthing-relay` has 56 relays; 53SMKMZ, EB4PHUB, WMYMARB and UNZFMB6 left the set.
- podssh (T-2057, T-2988): the `free-max-*` facts of `hostc` have the new values of `limits.ts` (for example `duration-ms` 43200000, `streams` 128). `free-max-bytes` is gone: `Service::int("free-max-bytes")` gives `None`. `create-rate-limit` and `create-rate-period-seconds` do not change.
- podvm (PodUtils/podvm#744, T-3062): `pod_oci::Manifest::stored_bytes` counts each blob once by its digest.
- podnet (PodUtils/podnet#907, T-3050): `pod_relay::settings::Settings::session_budget_check(flag, text)` takes KiB, MiB and GiB and gives one refusal line that names your flag; `session_budget_from` takes the same units. Remove your own parser.
- podnet, podssh (PodUtils/podnet#909, T-3052): `pod-link`: a quic `KeyRefused` has a plain source with no Debug text of rustls, and the line of each `CarrierError` of each carrier drops " (os error N)" (the source keeps the errno). podnet: remove the stopgaps of `words::Stepped` and `plain` for these lines.
- Each consumer of `pod-link` (T-2989, T-2990; no action): a udp or quic dial works on macOS again; `pod-hold` `spawn::start` refuses a program of another ABI of the family of the build with class `Unsupported`.
- podvm (GitHub #309, T-3007): remove `crates/podvm-probe/src/kvm.rs`, `pvm_host.rs`, `leaf.rs` and `leaf/tests.rs` (keep `the_cgroup_key_has_the_leaf_or_the_why` in your report tests). Use `pod_hostprobe::kvm::{Backend, backend, backend_at, grade, says}`, `pod_hostprobe::cgroup::leaf::{probe, decide, assess, dry_enable, holds_process, refused_write, Place, Refusal, Why, Enable}` and `pod_hostprobe::pvm::{Route, route_of, tree, line, refusal, Names}`: set `NAMES = Names { kernel: KERNEL_VAR, modules: MODULES_VAR }`, then replace `route()` with `route_of(NAMES, var_os(KERNEL_VAR), var_os(MODULES_VAR))`, `REFUSAL` with `refusal(NAMES)` and `line(&r)` with `line(NAMES, &r)`.
- podssh (GitHub #312, COORD-175, T-3100): replace the forward token of `crates/podssh-relay/src/serve/tokens.rs` with `pod_relay_core::token::{Secret, mint, verify}`; read one secret file for each scope (`forward`, `iroh`), the current one, then the one before. Keep `once1` and `c1` until T-3171. `docs/wire.md` is wire version 5; `crates/pod-relay/tests/vectors/tokens.json` is gone.
- The Workers (GitHub #312, T-3100): check each `ephm1` mint and verify against `crates/pod-relay-core/vectors/tokens.json` of the tag (each vector has its own `now_ms`; a secret is UTF-8 text).
- The Workers (T-3101): each release carries `pod-relay-core-tokens.json` (in `SHA256SUMS` and the release index); `pod-relay-core` builds for `wasm32-unknown-unknown` with no import, and CI checks it on each push.
- podssh, the Workers (GitHub #312, T-2992): a relay takes a token while `now < exp <= now + 72 h + 5 min` (`token::SKEW_MS`, `token::AHEAD_MAX_MS`); a minter gives 72 h at most. A Rust Worker ports its `token.rs` to `pod_relay_core::token::plain::{mac_hex, issue, verify, from_request}` (each gives `Option`; `issue` caps the life at 72 h). podssh keeps the typed `token::{Secret, mint, verify}` with its list of secrets.
- podssh (PodUtils/podssh#404 ask 1, T-3105): `Acme::new(Names::new(&[ssh, ts, iroh])?, directory, http, places, events)` orders one certificate with each name; read `acme.names`, not `acme.name`; `certs::csr` and `order::order` take `&Names`; the state file of a set is `NAMES-JOINED-BY-PLUS.pem` (one name keeps `NAME.pem`). `pod_tls::server::Served::set_for(names, pair)` serves a pair for each server name.
- podssh (PodUtils/podssh#404 ask 2, T-3205): no API change: `/relays.json` `pool` entries with `kind`, `state` and `probe_ms` put each `preferred` middleware before the default host at the dial; `RelayList::primary()` stays the default host. `pod_relay::pool::middleware::{entries, preferred, first}` are public.
- podssh (PodUtils/podssh#404 ask 3, T-3206): set `pod_iroh` `Options::tokens: Vec<(RelayUrl, String)>`, one `iroh` token for each relay URL; each goes out as `Authorization: Bearer` at its relay. A literal of `Options` needs `tokens: Vec::new()`.
- podssh (PodUtils/podssh#404 ask 4, T-3207): `get("ajam-iroh-relay").endpoints_of("relay")` gives `https://mw-lax-1.iroh.relay.ajam.dev`, then `https://iroh.relay.ajam.dev`; `ajam-ts-relay` has the endpoint `mw-lax-1` (role `middleware`) before `default`, so `endpoints()[0]` is now the middleware.
- podssh, podnet (T-3230): `ajam-relay` `measured-version` is 2026-12-08-r8; the contract has 25434 bytes; the limits stay.
- podnet (PodUtils/podnet#975, T-3231): `pod_tls::crypto::ring_hybrid()` gives X25519MLKEM768, X25519, P-256, P-384; `ring_classical()` gives X25519, P-256, P-384, in the same order with each rustls version (feature `ring` of `pod-tls`). The lock holds rustls 0.23.46; T-3232 moves to 0.23.48, and T-3240 takes rcgen 0.14.11.
- podos, podvm (PodUtils/podos#26, T-3000): `Index::signed_as` takes a `release-index.json` signed by `release.yml@refs/heads/main`, with `commit` (40 hex, the commit of the tag) and the version `podos-YYYYMMDD-SHORT`. podvm: `Identity::github_branch("PodUtils/podos", "release.yml", "main").at_commit(SHORT)`; with no `at_commit`, a podos index is refused.
- podvm, podinit (GitHub #309, T-3010, T-3012): `pod_core::number::Kind::Grained(1 << 20)` (rule `SIZE_FRACTION`) and `Kind::Span` (rule `SPAN`) replace the size and time parsers of the box; `pod_core::provision::Provision` (`start`, `make`, `commit`) removes each resource of a provision on an error, a drop, a panic and on SIGINT, SIGTERM or SIGHUP.
- podvm (GitHub #308, T-3003): `pod-services` `podos-kernels` (`podos-20261205-1ba8863`) adds `native-x86-64-bzimage`, `native-arm64-image`, `native-*-config` (role `kconfig`), `native-*-artifact-json`, the agent-box images `agent-box-{amd64,arm64}-{oci-tar,erofs,ext4-zst}`, the JSON of each rung and `sha256sums`, each with `NAME-sha256` and `NAME-bytes`; no existing pin changes.
- podvm (PodUtils/podvm#764, T-3069): with no emulator on `PATH` and a directory of `PATH` that refuses the search, the probe gives the skip "no qemu-system-x86_64 on PATH; DIR of PATH refused the search", not a failure with EACCES.
- podvm (PodUtils/podvm#767, T-3070): the service `podos-emulators` has `arm64emu-user-amd64`, `arm64emu-user-arm64` and `r64m-arm64` (`podos-20261204-30d303b`), each with `NAME-sha256`, `NAME-bytes`, `NAME-member`, `NAME-bin-sha256`, `NAME-bin-bytes`.
- podvm (PodUtils/podvm#768, T-3071): each `binfmt::Arch` has `emulators` (`Emulator { name, program, hosts, kind }`, `EmuKind::Binfmt { argv0_name }` or `OwnRoot`); use `runs_on(host)` and `registers()`; give `Prepared::for_emulator` an interpreter file named `r64m-binfmt` for r64m.
- podvm (PodUtils/podvm#789, T-3260, T-3261): the two changes that `v0.90.0` did not list are in "Breaking changes" of the next tag; `pod_supervise::table::reconcile_removed` gives `Reconciled { table, removed }`: drop `reap_gone` and discard `c.of.rootfs` of each record in `removed`.
- podvm, podinit (GitHub #309, T-3008): `pod_hostprobe::ladder::Ladder::of(&Facts { findings, backend: kvm::backend(), pvm: &pvm::route_of(..), pvm_names, incus, runsc, uml }, minimum)` gives each rung (available, grade, reason, fix) and the selected one; print `ladder::wire::write(&ladder)` for `podvm doctor --json` (schema `hostprobe-ladder.v1`); give incus, runsc and uml as `ladder::Found`.
- podnet (PodUtils/podnet#951, T-3057): `pod_relay::pair::read_file` says "it does not parse as a pair" for bad content; a mode fault keeps the line of the mode. Remove your own line.
- podnet, podssh (PodUtils/podnet#951, T-3058): `pod_relay::cache::Cached::minted_at`, `cache::Peek::minted_at` and `token::Token::minted_at` are now `minted_by`; the cache file writes `minted_by` and still reads `minted_at`. Rename your readers.
- podnet (PodUtils/podnet#952, T-3059): `pod_cloudflare::config::parse_token` fails with class `Config` and a `config::TokenError` cause (`NotBase64`, `NotJson`, `MissingField`, `SecretNotBase64`, `TunnelIdNotUuid`); find it with `pod_cloudflare::fail::find::<TokenError>`; its line holds no byte of the token.
- podnet (PodUtils/podnet#953, T-3060, T-3061): `Spool::receive_counted() -> (Option<Entry>, usize)` tells an empty spool (`(None, 0)`) from a spool with no valid entry (`(None, n)`); `Spool::scan` reads each file once. `Error::Log` of `Record::decode` gives the form of a line and holds no byte of it; `Replica::load` adds "line N: ". No new `Error` variant.
- The Workers, podssh (GitHub #312, T-3103): `pod_relay_core::middleware` gives the `MIDDLEWARES` list, the health judgement, the state of each middleware for the colo cache, the order (`preferred`, the own hosts, `slow`) and the shapes (`pool`, `hosts`, `middlewares`, `/derpmap.json` region 900); it builds for `wasm32-unknown-unknown`. Each release carries `pod-relay-core-middlewares.json`: check `shared/middlewares.js` against it (calls C1737, C1738 give the rules that the spec does not give). `pod_relay::pool::middleware` reads the `pool` that `shape::ssh_pool` writes.
- podvm (PodUtils/podvm#746 ask 2, T-3065): build the pin with `Asset::archive(...).member_sized(path, sha, bytes)` and call `tool.cached(store, arch)` before `fetch`; `Installed::verify` keeps the full check.
- podvm (PodUtils/podvm#748 ask 2, T-3066): replace your own `--version` parse with `pod_guest::warm::QemuVersion::parse(&line)`; the arm64 check is `.at_least(7, 1)`.
- podssh (PodUtils/podssh#405, T-3300): `pod-ws` closes a frame past the receive cap with 1009 and "frame larger than N bytes" (`WsError::FrameTooLarge`); remove your interim reader at the take of T-036.
- podssh, podnet (PodUtils/podssh#405, T-3301): `pod_unit::Unit::secret_file` renders `/run/credentials/UNIT.service/NAME` in `Environment=` (no `%d`, which systemd 249 drops); `Unit::credential_path(name)` gives the path.
- Each consumer with a size profile (PodUtils/podssh#405, T-3302): a profile at `opt-level = "z"` or `"s"` sets `opt-level = 3` for `pod-tls` and the crypto crates of `docs/design.md`, section 7 (`[profile.release.package.CRATE]`); `scripts/check-release-profile.py` checks podcrates.
- podnet (PodUtils/podnet#977, T-3320): `pod-testkit` `Headscale::unknown_key` gives a key of the form of headscale 0.29.7 (88 bytes); `tailscale up` parses it and headscale refuses it as "auth-key not found".
- Each consumer of `pod-tls` (PodUtils/podnet#975, T-3232, T-3240): the lock holds rustls 0.23.48 and rcgen 0.14.11. rustls deprecates its ring provider: take `pod_tls::crypto::ring_classical()` or `ring_hybrid()` (feature `ring`). rcgen's `KeyPair::generate()` now makes a P-384 key, which `pod_tls::server` refuses: ask for `rcgen::PKCS_ECDSA_P256_SHA256` by name. podnet: replace your own `ring_provider()` in `podnet-core/src/net.rs`; podvm (6 calls) and podrunner (4 calls) call the deprecated provider.
- podssh, the Workers (GitHub #312, T-3102): the release asset `pod-relay-core-relay-facts.json` replaces podssh's `relay-limits.toml` (`relays.ssh.contract.limits`) and `relay-facts.toml` (`relays.ssh.deployment.pin`, `contract.paths`, `contract.reverse`, `contract.closes`); Rust code reads `pod_relay_core::contract::ssh`. A Worker takes its limits from `relays.RELAY.contract.limits` and its `MIDDLEWARES` from `relays.RELAY.deployment.middlewares`.
- podssh (GitHub #312, T-3108): `pod_turn::stun::answer(request, from)` answers a Binding request (no larger than the request and the address), `stun::{Limit, Rates}` limit each source (an IPv4 address or an IPv6 /64), and `stun::serve(socket, rates)` (feature `stun-serve`) serves a bound UDP socket. Remove `serve/stun.rs` at the take of T-036.
- podssh (PodUtils/podssh#403 ask 1, T-3015): `pod_dns::Settings { hosts: Some("/etc/hosts".into()), .. }` reads the hosts file first (`Source::Hosts`, rank 6); `Settings::step` (1 s by default) bounds the whole DNS-over-HTTPS step; two operators race, but the second starts only after a head start of the first (`Settings::stagger`, 250 ms), or at once when the first fails (T-2999).
- podssh (GitHub #312, T-3107): the feature `server` of `pod-derp` holds the DERP server of `serve/derp.rs`, `serve/derp_hub.rs` and `relay_serve/derp_keys.rs` (PodUtils/podssh@f88aedc9, with the rate limit of refused keys of @1b257772): `DerpServer::new(secret, Admission::{File, Fetched}, events, entropy)` and `.request(stream, &head, pending)`; for `--derp-keys-url`, `FeedTask { feed, file, token, fetch }.spawn(events)` with your own HTTPS GET; `/health` `derp_list` is `Feed::health(copy_age)`. A box that does not open now gets `1008 bad client info`, and a replaced login `1008 duplicate login` (call C1749).
- podssh (GitHub #312, T-3109): the feature `server` of `pod-iroh` holds `serve::{Relay, Gate, qad}` in place of `serve/meet_iroh.rs` and `serve/qad.rs`: `/relay` takes a live `iroh` token (`Authorization: Bearer` or `?token=`; else 401 with `WWW-Authenticate: Bearer`), and QAD has a rate limit for each source. An empty list of secrets admits nobody: an open relay uses `Gate::anyone()` (call C1752).
- podvm (T-3065): `Tool::cached` builds on Windows and gives `None` there (no mode bits), so the caller fetches.
- The operator, podssh (GitHub #312, T-3106): the new crate `pod-relay-serve` and its static binary `podrelay` (`serve`, `print-unit`, `man`) serve the DERP road, the iroh road, `/health` (with `roads`), port 80 (`/generate_204` and a redirect), STUN and QAD on one host for several names; the ssh contract paths answer 501 until T-036. `print-unit` passes each secret file as a credential of systemd.
- podssh, the Workers (GitHub #312, T-3104): `pod_relay_core::docs::files(&site, &live)` writes `/llms.txt` and `/llms-full.txt` of each relay for a Worker host or a middleware host; it replaces `serve/spec_doc.rs` (T-3355).
- podssh (GitHub #312, T-036 phase 1, T-3365, T-3371): `pod_relay_core::ssh` holds the pure modules of the role from PodUtils/podssh@3a7306b9: `routes`, `target` (the `/t/<token>/` path form; `X-Relay-Token` wins over `?token=`), `asked`, `policy` (`bad_target` before any lookup), `ranges`, `brake`, `slots` (the clock from the caller). `pod-relay` re-exports the HTTP-road and layer paths from the core. Each fix of these files after `3a7306b9` comes as a COORD issue.
- Each consumer of `pod-relay` (T-3315): the reverse caps and the close codes come from `pod_relay_core::contract::ssh`; `CloseRow.reason` has the case of the contract (`invalid control JSON`), and `classify` matches with no case.
- podssh, podnet (T-3360, T-3361): the pin of the contract of `ajam-relay` leaves out the line of each middleware probe (the watch `http-sha256` takes `skip`); the versions stay ssh r8, ts r8, iroh r6.

## Draft lines for the hand-off of v0.92.0

Each change of `main` after the commit `f688116c7` that a consumer must act on gets one line here, by consumer. At the tag `v0.91.0`, post the lines of the section above and keep this one.

- podvm (PodUtils/podvm#806, T-3453, T-3481): `pod-enter` binds the host's `/proc` after `EACCES` of a fresh proc mount too (an LSM such as AppArmor gives it), for a rung in a user namespace and for a caller with `CAP_SYS_ADMIN`. A rung with a PID namespace never binds: `NsMount::pid` is a field of the check (`ns_optional::binds_host_proc`). The line of a refused proc names the errno of the fresh proc, then the step of the bind. A literal of `NsMount` needs `pid`.
- podssh, the operator (GitHub #312, T-3368 parts 1 to 3): `podrelay serve` serves the ssh road of podssh's role. It has `/connect/` (the token, the target and its policy before the `426`, `?dial=lazy`, `?precheck`, the `1009` of a large frame), the mint (`ephm1`, `once1`), `--forward-secret`, `--no-mint`, `--allow-private`, `--route`, and `/health` with `roads.forward`. Also served: the resumable layer at `/v1/layer/HOST/PORT` (`--resume-deadline`, `--resume-budget`, `--resume-host`), the egress through the host's proxy (the variables of the proxy and `NO_PROXY`), the cleartext road at the TLS listener (`--no-cleartext`), `/relays.json` (with the offer of the layer and the IPv6 word), `/trace`, `/llms.txt`, `/llms-full.txt` and the probes `/v1/probe/drip` and `/v1/probe/anything`. Left: the HTTP road, HTTP/2, the cover, the quick tunnel, the published names and the mint for keys; keep these in your role.
- podssh (GitHub #312, T-3369 part 1): `podrelay serve` serves the reverse road (`/v1/pair`, `/v1/node/`, `/v1/connect/`, `/v1/status/`, `/v1/stop/`, `/v1/renew/`, `/v1/rotate/`, `/v1/halt/`, `/v1/resume/`) and the mailbox of the pairing by a code. A second node of a held name gets `409` with the age of the socket that holds it. `/health` says `roads.reverse`, `roads.mailbox` and `reverse.enabled`. Left: the leg of a member, the carrier, the published names, the meeting point of iroh, the DERP hub and the sshd; keep these in your role.
- podssh, podnet (T-3368): `pod_session::keep::sweep(&keeper, &started)` is the one task that forgets the sessions of a `Keeper` past their deadline (`SWEEP_EVERY` is 10 s); `started` is an `AtomicBool` that keeps it to one task. Remove your own sweep loop.
- Each consumer of `pod-relay` (T-3368): the node's `Layered` calls `pod_session::keep::sweep`; the behaviour stays.
- Each consumer of `pod-tls` (T-3463; no action): the unit tests build with each feature set; the API stays.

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
