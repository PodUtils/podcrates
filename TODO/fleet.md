This file holds the entries of milestone M8: the shared crates for the asks of GitHub #35 (cfb) and #36
(githome). `docs/research/fleet/asks.md` routes each ask. Each crate follows the procedure of
`docs/design.md`, section 8.

# T-099: `pod-broker`: the egress broker: per-job policy, one resolve, the upstream chain, the audit and the drop (GitHub #35, #36)

**Source:** GitHub #35 (A-X-05, A-V-03, A-N-13, A-S-11) and GitHub #36 (G-04)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

cfb (A-X-05, A-V-03, A-N-13, A-S-11) and githome (G-04) need one egress proxy for a job. cfb wants an
allow-list by default. githome wants open egress by default with fixed denies. `pod-egress` names the roads
of T-035, so the broker is a new crate (call C25).

## Premise

- Read: the vocabulary of PodUtils/podvm#184 (407, 403, 502, 504), the rules of `podnet pod` and `warp proxy`.
- Not read: a TLS end in any of them. T-100 adds it.
- Not measured: the broker.

## Approach

Add the crate. A policy schema with two modes: allow-list, and open with fixed denies that no policy lifts
(metadata, private, link-local, host addresses, `fd00:ec2::254`). Host and path prefix on whole segments.
One resolve with a deny file. The CONNECT target, the Host header and the SNI must agree (421). An ambiguous
target gets 400. A chain to the upstream proxy. One JSON audit line for each connection with job id, host,
port, decision and bytes, and no secret value. `load` and `drop` on a Unix socket with JSON lines. Drop at
the TTL. The crate is a library: each product hosts it in a thin `main` (call C27).

## Prove

```sh
cargo test -p pod-broker --all-features
sh scripts/agent/check.sh
```

## Done

2026-11-09, the commit of this entry. New crate `crates/pod-broker` (library only, C27): the policy of
version 1 in JSON and TOML (`schemas/broker-policy.v1.schema.json`), the fixed denies, the denies of the
host and its deny file, the strict reading of a target (400), 421 on a `Host` that differs, 407, 403, 502
and 504, one resolve with a dial of the checked addresses only (C28), the upstream chain through
`pod_proxy::Dialer`, the jobs with `load`, `drop`, `list` and the TTL on a control socket of mode 0600,
one JSON audit line for each connection with no secret value (C31), and the seam `TunnelEnd` for T-100
(C29). The fuzz target `broker_target` of the request target. The static probe calls the crate.
`cargo test -p pod-broker --all-features`: 55 passed (8 unit, 47 in `tests/`), 30 runs in a loop with no
failure. The planted path in an audit line fails `no_audit_line_holds_a_planted_secret`.
`cargo test --manifest-path fuzz/Cargo.toml --lib`: 2 passed. `sh scripts/agent/check.sh`: fmt 0,
clippy 0, doc 0, record 0, size 0, test 0; the static build waits for CI (no zig here), and the static probe
runs on the host with the line of `pod-broker`.

# T-100: `pod-broker`: TLS end with a CA for each job, placeholder credentials and the scrub of answers (GitHub #35, #36)

**Source:** GitHub #35 (A-X-05, A-V-03, A-N-13), GitHub #36 (G-04) and GitHub #223 (githome's G-35: a placeholder in the `policy` of an offer, swapped at the proxy)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

The swap of a placeholder credential for the real one needs the TLS end of the broker. The job must trust
the CA of the broker and must never see the real value.

## Premise

- Read: the asks in `docs/research/fleet/asks.md`.
- Not measured: the swap.

## Approach

A CA for each job, written as a bundle file; the variables `SSL_CERT_FILE`, `GIT_SSL_CAINFO`,
`NODE_EXTRA_CA_CERTS` and `REQUESTS_CA_BUNDLE` name it. Swap the placeholder in a header, in Basic
authentication, in a query and in a body. Put the placeholder back in answers. A test plants a secret and
proves that no log line holds it. A fuzz target of the request target.

## Prove

```sh
cargo test -p pod-broker --all-features
sh scripts/fuzz.sh 60
```

## Start condition

T-099 is done.

## Done

2026-11-19, this commit. The TLS end of `pod-broker` (calls C810 to C817):

- The policy: the field `credentials` of `broker-policy.v1` (`placeholder`, `secret`, `hosts`, `in`;
  row `next` of `schemas/CHANGES.md`); `pod-job` takes the key in the `policy` of an offer (the example
  `valid-policy-credentials.json`). The values come at the load (`Load::secrets`, `secrets` of the
  control line), never in a policy.
- The CA of a job (`ca::JobCa`: P-256 keys of `pod-acme`, rcgen with no crypto of its own), its leaves
  with the key id of the CA, `ca::bundle`, `ca::write_bundle`, `ca::env` (the six variables of
  `pod_tls::BUNDLE_VARS`, with `SSL_CERT_FILE`, `GIT_SSL_CAINFO`, `NODE_EXTRA_CA_CERTS` and
  `REQUESTS_CA_BUNDLE`); `JobInfo::ca_pem`, `Broker::ca_pem` and `ca_pem` in the load answer.
- `TlsEnd::new(provider, client_config)`: the tunnels to a host of a credential or to a host whose rules
  have paths, when the job speaks TLS first; the checks of the SNI, the `Host`, the target and the path;
  the swap in a header, Basic, a query and a body; the scrub of each answer (header, body by length,
  chunks, to the close, after 101); the bounds of C814; the audit fields of C817.
- Tests: `cargo test -p pod-broker --all-features`: 19 unit and 90 in `tests/` passed, 3 runs with no
  failure (`tests/tls_swap.rs` 11, `tests/tls_scrub.rs` 4, `tests/credentials.rs` 6, among them
  `a_planted_secret_is_in_no_log_line_no_audit_line_no_answer_and_no_error` and
  `a_leaf_verifies_with_openssl_in_its_strict_mode`). `cargo test -p pod-job --all-features`: 25 passed.
- The fuzz target `broker_inner` (`inner::read` and `replace::Replace` cut in two pieces): `cargo test
  --manifest-path fuzz/Cargo.toml --lib` 14 passed; it builds on `nightly-2026-11-18` with the flags of
  cargo-fuzz.
- Plants: `broker-tls-answer-not-scrubbed` (the real value in an answer), `broker-tls-swap-for-any-host`
  (a swap for a host outside the credential) and `broker-tls-sni-not-checked`; each fails its test.
- Found and written as entries: T-972 (`pod-lab` keeps its own P-256 key and PEM writer) and T-973 (the
  bundle of a job with curl, git, Python and Node.js in a lab).

# T-102: `pod-unit`: hardened service units for systemd, launchd and Windows, with no secret in a unit (GitHub #35)

**Source:** GitHub #35 (A-N-11, A-S-02, A-S-18, A-N-12, A-C-02, A-C-07)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podssh and podnet each write their own units (user units, crontab, LaunchAgent, Windows). cfb needs system
units with a named user and hardening, and no token in a unit.

## Premise

- Read: `PodUtils/podssh:crates/podssh-cli/src/node_install/` and `PodUtils/podnet:src/autostart.rs` in the asks.
- Not measured: `systemd-analyze security` of a unit.

## Approach

Import `node_install/` of podssh as the base, and merge `autostart.rs` of podnet. Add system units with
`User=`, `NoNewPrivileges`, `ProtectSystem=strict`, an empty capability set, `EnvironmentFile` or a
credential file, and `RestartPreventExitStatus`. Render to text for `--print-unit`. Uninstall leaves
nothing. The command line stays in each product (call C27).

## Prove

```sh
cargo test -p pod-unit --all-features
sh scripts/agent/check.sh
```

A test plants a token and fails. `ci.yml` runs `systemd-analyze verify`.

## Done

2026-11-20, this commit (calls C859 to C861). The crate `crates/pod-unit` (std alone, no tokio; pod-core), from podssh `node_install/` (base), podnet `autostart.rs` and podrunner's `print_unit` (`crates/pod-unit/SOURCES`):

- The model `Unit` (a name, a launchd label, a description, the mark of the writer, the program by its absolute path, the words, the directory, the variables, the secret files, the file of variables and the state directory of systemd, the log, `Scope::User` or `Scope::System { run_as }`, `Start::Exec` or `Start::Notify { watchdog_s }`, `Restart` with `RestartPreventExitStatus=64 78` by default, `Stop` with the drain of `KillMode=mixed`, the network, `Hardening`).
- The forms: `systemd::render` (a user unit; a unit of the system with `User=` or `DynamicUser=yes`, `LoadCredential=` and `%d` for a secret, `StateDirectory=`, each line of `hardening::LINES`; a user unit takes the lines of seccomp alone), `launchd::render` (a LaunchAgent; a LaunchDaemon with `UserName`), `windows::task_xml` (a task at the logon), `windows::service_commands` and `service_script` (a Windows service of `sc.exe`: `NT SERVICE\NAME`, `sidtype restricted`, `privs SeChangeNotifyPrivilege`, `failure`, `failureflag`, the key `Environment`), `cron::lines` and `cron::table`. A form that cannot hold a part refuses the unit (`Class::Unsupported`).
- No secret in a unit (`secret::check`, called by `Unit::check` and each renderer): the prefixes of known tokens, a private key, a password in a URL, a key or a flag that names a secret, a long random word; the refusal names the place and the rule, never the word. A secret is a file (`Unit::secret_file`), a placeholder of `pod-broker` (`Unit::placeholder`, exempt from the rule of the key alone), or the file of variables.
- `systemd::audit` names each line of the hardening that is neither in a unit nor relaxed in it. `Hardening::relax`, `family`, `add`, `write`, `bind`, `bind_read`.
- The install of the user (`install::install`, `install::remove`, `install::probe`; the caller's `Places` and `Host`; `System` runs each program through the new `pod_core::process::run_bounded`): systemd, launchd, a task, cron. A unit that does not start leaves no file; a removal leaves nothing; a file or a task of another mark is refused and stays.
- `cargo test -p pod-unit --all-features`: 10 unit tests (`secret_tests.rs`, `quote.rs`: `a_token_in_an_argument_is_refused_and_not_named`, `each_known_token_is_refused_by_its_rule`, `a_word_of_a_unit_that_is_no_secret_passes`, `a_placeholder_has_the_form_of_the_broker_and_no_form_of_a_token`, `each_syntax_quotes_what_it_must`), 11 of `tests/systemd.rs` (the golden texts, `a_program_adds_a_line_past_the_table_but_not_one_of_the_table`, `each_line_of_the_hardening_is_in_a_unit_of_the_system`, `the_audit_names_a_line_that_is_gone_but_not_one_that_is_relaxed`, `a_unit_restarts_after_each_end_with_no_limit_of_starts`, `systemd_analyze_verify_accepts_each_unit`, `systemd_analyze_security_scores_a_unit_of_the_system_ok`: the bound is 2.0; with systemd 255 here the unit of the system scores 1.5 "OK", and the user unit of podrunner 6.2 "MEDIUM", as a user unit takes the lines of seccomp alone), 9 of `tests/forms.rs` (the golden plist, task, script and lines of the crontab; each read back by the plist crate and quick-xml; `plutil_lints_each_plist` skips here: no `plutil`), 7 of `tests/install.rs` (`a_user_unit_is_written_enabled_and_started_and_its_removal_leaves_nothing`, `a_unit_that_does_not_start_is_not_left_behind`, `a_file_of_another_program_is_refused_and_stays`). `cargo test -p pod-core`: 4 new tests of `process.rs`. `ci.yml` runs `systemd-analyze verify` and `security` through these tests.
- Plants, each caught: `unit-secret-argument-not-scanned`, `unit-hardening-line-missing`.
- The probe `static-probe-lean` links the crate.
- Left, each in its own entry: the dispatcher of the service control manager for a static program (T-1026), the install of a unit of the system (T-1027), the trial run of `pod-release` on `pod_core::process` (T-1028). The take of each consumer: the adoption map of `crates/pod-unit/README.md`.

# T-103: `pod-control`: one JSON control API on a Unix socket or a named pipe (GitHub #35, #36)

**Source:** GitHub #35 (A-X-15, A-N-03) and GitHub #36 (G-08)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

Each long-running tool needs the same local control API. cfb must not parse human output. G-08 needs
`drain`.

## Premise

- Read: the JSON of podnet `src/status.rs` (schema 1) and podssh `status`.
- Not measured: a client against two tools.
- podrunner is a consumer (PodUtils/podvm#227 section 2.7). It needs `drain` with jobs in flight (no new claim, each running job ends, then exit), and `status` that names each slot, its boundary, its hold and its principal (SPEC section 11.5 of the podrunner design review). One protocol in a process: say whether `pod_broker::control` stays a second protocol. podrunner uses its own module until this entry lands.

## Approach

JSON lines with a schema version in each answer. The methods `version`, `status`, `metrics`, `reload`,
`drain` and `stop`. One error code for an unknown method. A check of the peer user. A Unix socket and a
Windows named pipe. The JSON Schema goes to `schemas/`. A conformance test that a consumer runs.

From the dig study (T-833; reports 03, 11 and 12, `docs/research/dig-study.md`):

- One catalogue of methods, an enum with the wire name, the routing (local or delegated), a summary and the tier of each method. The dispatch routes on it, and an unknown name gets the one error code. Tests in both directions: each method in the catalogue is served, and each served method is in the catalogue; the local and the delegated sets do not overlap. Discovery and the JSON Schema are made from the catalogue.
- A tier for each method (read, operate, the master token). A refusal does not tell that a control method exists to a caller of a lower tier. A method whose effect outlives its token (a new principal, a kept forward target) takes the highest tier.
- A duplex frame: a line transport with one cap of length, a check of UTF-8 and an outcome for a line that is too long; requests of the service on the same connection, demultiplexed by id; a budget of callbacks for each request and a total for each connection, then a fault; a read timeout.
- Plants: a method that is served and not in the catalogue, a lower tier for a master method, a raised budget.

## Prove

```sh
cargo test -p pod-control --all-features
sh scripts/agent/check.sh
```

## Done

2026-11-20, this commit (calls C842 to C844). The crate `crates/pod-control` (std threads, no tokio; pod-core, serde, serde_json, windows-sys on Windows):

- The catalogue (`Method`, `Spec`, `Tier`, `Route`, `Extra`, `Catalogue`): `version`, `methods` and `auth` local; `status`, `metrics`, `reload`, `drain` and `stop` delegated to the trait `Host`; the host's `Extra` rows go to `Host::extra`. The tiers read, operate and master; `reload` and each extra whose effect outlives its token take master (`Catalogue::new` refuses one below it). A method above the tier of the caller gets `unknown-method` with the words of a name that is not there, before its params are read; `methods` lists the methods of the caller's tier.
- The wire (`wire`, protocol 1): a request `{"schema":1,"id":N,"method":M,"params":{...}}`, an answer with `ok` and `result` or `error {code, detail}`, a call back with `for`; 12 codes, each with its `pod_core::Class`. The frame (`frame::Lines`): a cap of 64 KiB, a check of UTF-8, one deadline for each whole line. The calls back (`Context::call`): 16 for each request and 256 for each connection, then `budget`; the client holds the same budgets.
- The server: `unix::serve` and `unix::serve_listener` (the staged bind with mode 0600, a stale socket replaced, a live one `AddrInUse`, the check of the peer uid, `Settings::uids`), `pipe::serve` on Windows (an access list of the user, no remote client, the first instance only, the SID of the peer process; a watch thread cancels a read at its deadline), `Incoming::answer_waiting` and `Incoming::serve` for the thread of the host, `Server::snapshot` for `status` while the host is busy, `Settings::clients`. The client `Client` with `call`, `call_with` (calls back), `raw` and the typed methods. `schemas/control.v1.schema.json` from the catalogue (its row `next` in `schemas/CHANGES.md`). `conformance::check` for a program against its own server. `Metrics::prometheus` (A-N-03).
- `pod_broker::control` moves onto `pod-control` in T-1000 (call C843). Shared code (call C844): `pod_core::files::{bind_staged, peer_ids, euid}` (the bind of `pod-broker`), `pod_core::entropy::same_secret` (the compare of `pod-actions-results`), `pod_core::files::{user_sid, sid_of_process, PrivateAttributes}` on Windows.
- `cargo test -p pod-control --all-features`: 17 unit tests (among them `each_method_of_the_catalogue_is_served`, `each_served_method_is_in_the_catalogue`, `the_local_and_the_delegated_methods_do_not_overlap`, `a_method_that_outlives_its_token_takes_the_master_tier`, `a_method_above_the_tier_is_found_as_a_name_that_is_not_there`, `the_schema_file_is_generated_from_the_catalogue`, `each_line_of_the_wire_is_valid_for_the_schema_and_a_broken_one_is_not`, `a_slow_line_meets_one_deadline_for_the_whole_line`), 13 tests of `tests/server.rs` (each method, the tiers, `auth`, the budgets, the read timeout, the cap, the snapshot, the clients, the bind, `a_reply_before_the_request_is_read` of podrunner), 2 of `tests/conformance.rs` (`the_server_of_the_crate_conforms_at_each_tier`, `a_server_that_breaks_the_protocol_has_findings`), 1 doc test; 40 runs of each test binary in a loop passed. `tests/pipe.rs` (3 tests) builds for Windows (`check-windows.sh`) and runs in the Windows jobs of `nightly.yml`; not run here.
- Plants, each caught by hand: `control-served-not-in-catalogue`, `control-master-method-lower-tier`, `control-budget-raised` (the client's budget catches the server's call past its budget), `control-tier-refusal-names-the-method`. The plants `broker-bind-at-the-path` and `results-sig-length-only` patch the new places in `pod-core` and are still caught.
- The fuzz target `control_line` (`fuzz/`, 6 seeds). The probe `static-probe-lean` links the crate.
- The take of podrunner: the table "The take of podrunner" of `crates/pod-control/README.md`.

# T-104: `pod-release`: the release index, its writer for CI and its verifier (GitHub #35, #36)

**Source:** GitHub #35 (A-X-13, A-X-24, A-X-02), GitHub #36 (G-11) and GitHub #223 (githome's G-34: one signed index in each release of each product, and one verifier)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

cfb pins each file by SHA-256 and by the asks that a release passes. podnet and podssh each verify a
Sigstore bundle of `SHA256SUMS` in their own code. The installer `podutils` and `podnode` need one index.

## Premise

- Read: podnet `src/update.rs` and podssh `update/sigstore.rs` in the asks.
- Not measured: the verifier.

## Approach

One index schema (version, date, targets, file SHA-256, signature, SBOM link, acceptance). The writer is a
shared CI script. The verifier comes from podnet and podssh, with the release identity as a setting (the
ruling "Services: what stays" keeps the identity with each consumer). The JSON Schema goes to `schemas/`.

## Prove

```sh
cargo test -p pod-release --all-features
sh scripts/agent/check.sh
```

A test changes one byte and the verifier fails.

## Done

2026-11-19, commits `aa860780` (the import) and `a9a36981` (the crate), and this commit (the record).
The crate `crates/pod-release` (calls C793, C794):

- The index: `release-index.v1` (`schemas/release-index.v1.schema.json`, generated from
  `pod_release::index::Index` by a test; its row `next` in `schemas/CHANGES.md`): the project, the
  tag, the date, the commit, the signature (`SHA256SUMS`, its bundle, the identity, the issuer),
  each file with its SHA-256, its size and its target, the SBOM and the acceptance.
- The writer: `scripts/release-index.py` (call C793), with its self-test in `ci.yml` and
  `scripts/agent/check.sh`. `release.yml` writes `release-index.json` before `SHA256SUMS`, which
  holds its line, from the next tag.
- The verifier: `sigstore::verify_with` (the bundle, with the caller's `Identity` of the workflow URI
  and the OIDC issuer, Rekor's promise and the entry's body, the chain to Fulcio at the time of the
  entry), `verify_release`, `Verified::check`, `Verified::index`, `verify::verify_dir`.
- Proof: `cargo test -p pod-release --all-features`: 53 passed. The published `SHA256SUMS`,
  `SHA256SUMS.sigstore.json` and `podlab-install.sh` of podcrates v0.76.0 verify
  (`crates/pod-release/tests/fixtures/v0.76.0/`); one changed byte of `podlab-install.sh`, of
  `SHA256SUMS` and of each checked value of the bundle fails, and so does another tag, repository,
  workflow or issuer. The plants `release-no-signature` and `release-any-identity` are caught.
- Remains, each in an entry of its own: the bundle of Rekor v2 (T-964), the verifier as a command
  for a CI that is not Rust and for an installer (T-965), the trials of the consumers and the
  hand-off (T-966), minisign (T-967), the floor of rollback in the index (T-830), the acceptance
  file (T-105).

# T-106: `pod-testkit`: the stand-ins of the edge, the relay and the WARP API as binaries for a consumer's CI (GitHub #35, #36)

**Source:** GitHub #35 (A-X-18) and GitHub #36 (G-10)
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

cfb and podrunner need loopback stand-ins as programs, so that their CI drives real binaries with no
internet route.

## Premise

- Read: podssh `scripts/fake-*.py`, the test host of podnet, T-028 (it moves the WARP stand-ins).
- Not measured: a stand-in as a binary.

## Approach

A feature of `pod-testkit` builds the stand-ins of the edge, the relay and the WARP API as binaries, with
documented ports and fixtures. Each speaks bytes and HTTP only (`docs/design.md`, section 4). The fake
GitHub API and the fake control plane stay in their projects. The HTTP base serves the fake forge job
source of G-10.

## Prove

```sh
cargo test -p pod-testkit --all-features
sh scripts/agent/check.sh
```

## Start condition

T-025, T-028 and T-029 moved their stand-ins to `pod-testkit`.

## Done

2026-11-19, the G-10 part (call C792): `pod-fake-github` (T-921) and `pod-fake-githome` (T-948) are the fake sources of forge jobs that podrunner and githome pin, each a static program of each tag with its image on ghcr.io. The A-X-18 part waits for cfb's interface of each stand-in program, asked on #223 (the reply comment to cfb).

# T-146: `podrunner`: run GitHub CI and other CI on any machine (the plan, GitHub #47)

**Source:** the owner, 2026-11-10 ("the tool that lets me run GitHub or other CI on any machine"); GitHub #47; A-X-01 of #35; G-01 to G-12 of #36.
**Category:** research
**Milestone:** M8
**Priority:** P2
**Effort:** L
**Status:** open

## Problem

The owner asks for one tool that runs GitHub CI, and other CI, on any
machine: a host with no root, no namespaces, no docker daemon and a proxy
for the only way out.

## Premise

- Read: `docs/research/ci/podrunner-plan.md` (the plan, with its sources);
  `docs/research/fleet/asks.md`; podvm's parity table.
- Not measured: the official runner under podvm (phase 0 of the plan).

## Approach

The plan and GitHub #47 give the phases with their checklists:

- Phase 0 (measure) and the podvm items of phase 1 are podvm work: they
  go now, in podvm's record.
- `podrunner` (a static launcher of the official `actions/runner`, one
  fresh podvm unit for each job) is the work of PodUtils/podrunner (index
  PodUtils/podrunner#1; the ruling "podrunner online", C49). podcrates
  gives its crates (T-160 to T-165). The crate `pod-dockerapi` (a Docker
  Engine API subset over podvm, one socket for each job) comes with phase
  3 (Q10: decide at phase 3). The owner answered Q9 to Q14 on 2026-11-11
  (`docs/decisions.md`); Q11 puts a local mode (`podrunner run`) into the
  plan, with the native runner (`pod-actions-*`) as the way to it.
- A native Rust runner is a conditional phase 5.

## Prove

The checklist of GitHub #47: each item gets its own entry and proof. The
plan passes the path check:

```sh
python3 -I scripts/check-design-paths.py
```

# T-160: `pod-broker`: a listener bound to one job, with no token in the unit (PodUtils/podvm#227)

**Source:** PodUtils/podvm#227 section 2.1 (COORD-021 of podvm, 2026-11-10)
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podrunner (a project that runs CI jobs, GitHub #47) holds each unit's egress on one socket: the socket is the identity of the unit, and no job token reaches a unit on the `advisory` hold. `Broker::serve_unix` and `Broker::serve_tcp` serve all jobs and read the job from `Proxy-Authorization` on each connection. `podnet pod -x http://unix:/PATH` sends no token. A held payload cannot name its job unless a token is in its environment. The design review of podrunner allows a token in the environment only for hold `none`. The consumers are podrunner (its egress module) and podvm (`--net broker`, PodUtils/podvm@T-1665).

## Premise

- Read, at `5cedb23`: `crates/pod-broker/src/serve.rs:180` is `lease`. It takes the job from `Proxy-Authorization` (`Bearer`, or Basic with the token as the password) and refuses with 407 when the header is missing. The issue cites lines 155 to 175. The function runs from line 158 to line 182. The call is at `crates/pod-broker/src/serve.rs:119`.
- Read: `crates/pod-broker/src/broker.rs:200` (`serve_tcp`) and `crates/pod-broker/src/broker.rs:216` (`serve_unix`) each serve every job. No call binds one listener to one job. `Broker::drop_job` (`crates/pod-broker/src/broker.rs:177`) ends the connections of a job.
- Read: `crates/pod-broker/README.md` writes the unix upstream as `http+unix:PATH` at line 47. `PodUtils/podnet:crates/podnet-netns/src/upstream/tests.rs` parses `http://unix:/PATH` and `socks5://unix:///PATH`. The README form does not parse in `podnet pod -x`: podnet's `Proxy::parse` in `PodUtils/podnet:crates/podnet-netns/src/upstream.rs` has no `http+unix:` prefix. The documentation defect is fixed in the commit that adds this entry (see the Done line of the COORD issue).
- Read: section 0 item 4 of the issue says that SPEC section 9.5 of the design review writes `socks5://unix:PATH`. `pod-broker` speaks HTTP CONNECT and absolute-form HTTP only, not SOCKS5. podnet parses a SOCKS5 unix proxy, so the text parses but the broker does not answer SOCKS5. This is a note for the spec, not for podcrates. The working form is `http://unix:/PATH`.
- Not measured: the listener. Not read: the design review (the owner holds the zip).

## Approach

Add `Broker::serve_unix_job(job, listener)`, and the same for TCP on loopback if the host needs it. Each connection on that listener belongs to that job. The broker does not read `Proxy-Authorization` on it. `drop_job` closes the listener and its connections. `serve_unix` and `serve_tcp` stay as they are. The audit line follows call C31: it names the job and holds no path, query or header. The README names `http://unix:/PATH`.

## Prove

```sh
cargo test -p pod-broker --all-features
sh scripts/agent/check.sh
```

The tests that the issue names:

1. A connection on the listener of job A that sends no `Proxy-Authorization` gets the policy of job A. A header with the token of job B on that listener is refused with 407 and audited.
2. `drop_job` of A ends the listener of A and each open connection. A new connect is refused.
3. Two job listeners in one broker do not share a policy. A planted wrong policy fails the test.
4. The audit line names the job and holds no path, query or header (call C31).
5. The README names `http://unix:/PATH`.

## Start condition

None. The owner named podrunner on 2026-11-11 (the ruling "podrunner online"; call C49: DR-1 and DR-2 are yes). Take the entry when podrunner's work needs it (`TODO/PROGRESS.md`, Work order).

Depends on T-099 (done). No other crate.

## Done

2026-11-11. `Broker::serve_unix_job(job, listener)`,
`Broker::serve_tcp_job(job, listener)` and `Broker::handle_bound(io, job)`;
`Jobs::lease_of` and `Jobs::watch`. A connection on a bound listener is the
job's with no `Proxy-Authorization`; a header must name the same job, else
407 with the audit line of the listener's job. A reload of the job keeps
the listener (it serves the new policy); a drop or the TTL ends it, with
each connection, and writes `broker.listener.end`. A job that is not
loaded is refused (`NotFound`). The README names the bound listener and
`http://unix:/PATH`.

- Tests (`tests/bound.rs`, 8): the 5 of the issue are
  `a_connection_is_the_job_of_its_listener_with_no_token`,
  `a_drop_ends_the_listener_and_its_connections`,
  `two_listeners_keep_two_policies`,
  `the_audit_line_names_the_job_and_no_path_query_or_header` and
  `the_readme_names_the_unix_form_that_podnet_parses`; also
  `a_reload_keeps_the_listener_with_the_new_policy`,
  `a_listener_of_a_job_that_is_not_loaded_is_refused`,
  `a_tcp_listener_on_loopback_is_bound_the_same_way`.
- Plant `broker-bound-listener-reads-the-token` (a bound listener that
  reads the token, as an unbound one): 5 of the 8 tests fail.
- Next: podrunner's egress module (PodUtils/podrunner#24) and podvm's
  `--net broker` (PodUtils/podvm@T-1665) take it with the next tag.

# T-161: `pod-broker`: send the name to an upstream that takes names only (PodUtils/podvm#227)

**Source:** PodUtils/podvm#227 section 2.2 (COORD-021 of podvm, 2026-11-10)
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A proxy-only host can have an upstream CONNECT proxy that takes names only. Two measured sandbox hosts break the current chain: a proxy that resets CONNECT to an IP literal (`PodUtils/podnet:docs/target-environment.md`), and a host with no working resolver where the proxy allows ports 443, 80 and 8443 (`PodUtils/podssh:docs/target-environment.md`). The broker sends the checked address, so it cannot reach the hosts of the runner there. This is inferred and not run (the design review, unknown U10). The consumer is podrunner on proxy-only hosts.

## Premise

- Read: `crates/pod-broker/src/broker.rs:323` (`upstream` takes one `Option<pod_proxy::Proxy>` and dials the checked address) and `crates/pod-broker/src/serve.rs:312` (`connect` dials `Target::Addr`). The issue cites `serve.rs:273-287` and `broker.rs:183-191`. The code agrees to within a few lines.
- Read: call C28 says that through an upstream proxy the broker sends the checked address and never the name. This entry changes C28 for an upstream that takes names only. The default stays the checked address. Write the change as a new call when the work starts.
- Not read: `APPENDIX-DEFERRED.md` of the design review (the owner holds the zip). Not run: the two sandbox hosts.

## Approach

When the upstream is a CONNECT proxy that takes names only, send the name in the CONNECT. Check the name against the deny list and against one `pod-dns` resolve before the dial. The four rules of the design review:

1. At start, send a canary name that resolves to a non-public address. Only if the upstream refuses it, report the upstream as "refuses non-public". Else name-forwarding runs as hold `advisory` and never serves `untrusted`.
2. Flag an allow-list entry under a suffix that anyone can register.
3. Test a resolver that rebinds a name between the pre-check and the dial.
4. Test against a copy of the names-only proxy fixture (`PodUtils/podssh:scripts/box/proxy.py` or `PodUtils/podnet:scripts/box/proxy.py`, both 0BSD).

Add a fuzz target if a new parser comes in.

## Prove

```sh
cargo test -p pod-broker --all-features
cargo test --manifest-path fuzz/Cargo.toml --lib
sh scripts/agent/check.sh
```

The tests are the four rules above: the canary, the flagged suffix, the rebinding resolver and the copy of the proxy fixture.

## Start condition

None. The owner named podrunner on 2026-11-11 (the ruling "podrunner online"; call C49: DR-1 and DR-2 are yes). Take the entry when podrunner's work needs it (`TODO/PROGRESS.md`, Work order).

Depends on T-099 (done) and `pod-dns`. Not on T-100.

## Done

2026-11-11. `Settings::names_upstream` (default false) and
`Settings::canary` (default `localhost`); `Broker::check_upstream()` gives
`UpstreamCheck` (`RefusesNonPublic`, `TakesNonPublic`, `Unknown`) and writes
`broker.upstream.canary`. In names mode the broker checks the name and each
address of its one resolve as before, then dials `Target::Name` once; the
audit line holds `"sent":"name"` and the checked address. `names::OPEN_SUFFIXES`
and `open_suffix`: the load flags each allow rule under an open suffix
(`JobInfo::flagged`, `Compiled::flagged`, `"flagged"` in the control answer,
the `broker.job.load` line at `warn`). Call C51 changes C28. The README has
the section "An upstream that takes names only". No new parser: no fuzz
target.

- Tests (`tests/names.rs`, 7): the canary
  (`the_canary_tells_an_upstream_that_refuses_a_non_public_name_from_one_that_takes_it`,
  `a_canary_with_no_answer_is_unknown`); the flag
  (`an_allow_rule_under_an_open_suffix_is_flagged_at_load`,
  `an_open_suffix_holds_the_suffix_and_each_name_under_it_only`); the
  rebinding resolver (`the_broker_sends_the_name_once_and_never_a_second_answer`,
  `names_mode_keeps_each_check`); the copy of the policy of the fixture
  of podnet (`PodUtils/podnet:scripts/box/proxy.py`) in Rust
  (`an_upstream_that_takes_names_only_needs_names_mode`).
- Plant `broker-names-mode-sends-the-address`: 2 of the 7 tests fail.
- Not run: the two sandbox hosts. Next: podrunner sets `names_upstream`
  from its probe of the host and holds a job `advisory` when the canary is
  not `refuses-non-public` (PodUtils/podrunner#24).

# T-163: Schemas and types: job offer, unit capability, run report and public report (PodUtils/podvm#227)

**Source:** PodUtils/podvm#227 section 2.4 (COORD-021 of podvm, 2026-11-10)
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

githome (GitHub #36) and cfb (GitHub #35) must pin one schema for the work of a runner (the design review: single point S14, ruling Q-A8). `schemas/` holds `log.v1.schema.json` and `broker-policy.v1.schema.json` only. The design review holds drafts of four schemas with valid and invalid examples and a checker. The consumer is podrunner, which keeps its own copies until this lands.

## Premise

- Read: `schemas/` holds two files, `log.v1.schema.json` and `broker-policy.v1.schema.json`. This agrees with the issue.
- Not read: the drafts of the design review (the owner holds the zip).
- Not measured: the examples.

## Approach

Add four JSON Schemas, each version 1: `job-offer`, `unit-capability`, `run-report` and `run-report-public`. Add serde types for them behind a feature, in a crate that podcrates chooses. Reserve no new crate name before the owner reserves one. Start after podrunner's traits exist, so that the types follow the contracts. Do not do the renumbering of questions that the design review proposes: that edits #47, and #47 stays as it is.

## Prove

```sh
cargo test --workspace --all-features
sh scripts/agent/check.sh
```

The tests that the issue names:

1. Each valid example of the design review passes. Each invalid one fails for the reason that its `EXPECT.json` names.
2. The offer schema refuses a `payload` from a `github-scaleset` source, a credential in the environment, an image by tag, and a tier sent by a source.
3. The public report holds no host name and no boundary detail.
4. The log schema of `pod-core` and these schemas use one `schema` field rule.

## Start condition

None. The owner named podrunner on 2026-11-11 (the ruling "podrunner online"; call C49: DR-1 and DR-2 are yes). Take the entry when podrunner's work needs it (`TODO/PROGRESS.md`, Work order).

Podrunner's WP-01 (the traits) comes first.

## Done

2026-11-11. The crate `pod-job` (call C50) from PodUtils/podrunner:crates/podrunner-schema and `schemas/` at `9ab7fd3`:
the four records (`JobOffer`, `Capability`, `RunReport`, `PublicReport`), their ids, `Tier`, `RefusalCode`, `SCHEMA`
and the `check` of each record. `secret.rs` stays in podrunner (a `skip` line of `crates/pod-job/SOURCES`). The
schemas `job-offer.v1`, `unit-capability.v1`, `run-report.v1` and `run-report-public.v1` are in `schemas/`, written
from the types by a test (`POD_JOB_WRITE_SCHEMAS=1`); schemars is a dev-dependency and the feature `schema`. The
examples (11 valid, 19 invalid, `expect.json`) are in `crates/pod-job/tests/examples/`, as `docs/design.md`,
section 2, gives `schemas/` the `*.schema.json` files only. The commits: `pod-job: import PodUtils/podrunner ...`
(the files with no change) and `pod-job: the records of a CI runner's job ...` (the adaptation, the tests, the record).

- `cargo test -p pod-job --all-features`: 16 passed. The four tests of the Prove:
  1. `each_example_passes_or_fails_for_its_reason`: the 11 valid examples pass and the 19 invalid ones fail for the
     reason of `expect.json`. A validator of JSON Schema 2020-12 (boon) gives each example the same verdict on the
     generated schemas, but `invalid-scaleset-payload.json`: the kind of a source is in the configuration.
  2. `the_offer_refuses_what_a_source_may_not_send`: a payload of a `github-scaleset` source (`check(true)` only); a
     credential in `env`, `environment`, `credential`, `trust_inputs.env` and `unit_need.env`; an image by tag or by
     name; a `tier` at the top and in `trust_inputs`. No property of the offer schema names a tier, an environment, a
     credential, a secret or a token.
  3. `the_public_report_holds_no_host_and_no_boundary_detail`: the public schema has 9 properties and no other; the
     public report of each valid full report holds no host, unit id or payload; the types and the schema refuse a
     public report with `host`, `unit`, `unit_id`, `boundary_proof`, `principal`, `egress_hold`, `payload`,
     `residual_processes` or `exit_code`.
  4. `each_schema_names_its_version_one_way`. The rule of the log schema: the version is in the file name and in the
     `$id` only, with no field, and `additionalProperties` is false, so a line with `schema` is refused. The broker
     policy has `version` with the constant 1. The four records have a required `schema` with the constant 1. The
     rules differ: the test holds the common part (the file name, the `$id`, draft 2020-12, a compile on Rust's regex)
     for each file of `schemas/`, and lists the two others. T-177 gives them one rule.

  Also `the_job_id_pattern_is_the_rule_of_the_type`, `the_rules_of_a_report_are_the_rules_of_its_schema` (36
  reports) and the 10 tests of the source with their names.
- The plant, one time, not kept: a field `tier: Option<Tier>` in `JobOffer`. Three tests fail:
  `the_offer_refuses_what_a_source_may_not_send` (`expect_err("tier")` on `Ok`),
  `each_example_passes_or_fails_for_its_reason` (`job-offer/invalid-tier-field.json` passes) and
  `the_schemas_are_generated_from_the_types`. After the revert, the 16 pass.
- Fixed in place. The draft schemas did not hold the version (`schema: 2` passed), the arch, the names of the limits,
  the form of the payload, the required limits and the rules of a report. The pattern of a job id had a look-around,
  which Rust's regex and Go's RE2 refuse. The public report had no check. `TODO/PROGRESS.md` named the calls C1 to
  C48 (C49 existed). `README.md` named `v0.8.0` as the last release. `docs/HANDOFF.md` listed done entries as work.
- Findings, as entries: T-177 (one rule for the version field), T-178 (the `policy` of an offer is not held to
  `broker-policy.v1`).
- The fuzz target `job_offer` (read, `check`, encode, read again), with the 11 offers as seeds:
  `cargo test --manifest-path fuzz/Cargo.toml`: 3 passed (23 targets).
- `sh scripts/agent/check.sh`: fmt, clippy, lint, doc, record, size and paths 0, static skipped (no zig), test 0
  (`cargo test --workspace --all-features`: 1975 passed, 15 ignored). `python3 -I scripts/check-sources.py --clone
  PodUtils/podrunner=DIR pod-job`: 44 files, 0 changes. cargo-deny 0.20.2 (`check advisories licenses bans sources`;
  `--all-features check licenses sources`): ok. The new licences: schemars and schemars_derive MIT; dyn-clone,
  ref-cast and serde_derive_internals MIT OR Apache-2.0. boon and its tree are dev-dependencies (MIT, Apache-2.0,
  Unicode-3.0, and MIT-0 of `borrow-or-share`); cargo-deny lists none of them.
- Next: the main session reserves `pod-job` on crates.io and releases it. podrunner takes it at the next tag (the
  adoption map of `crates/pod-job/README.md`) and removes its copies.

# T-177: One rule for the version field of each schema of `schemas/`: the log line and the broker policy

**Source:** found by the import of `pod-job` (T-163, its test 4)
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The schemas of `schemas/` name their version in three ways. Each schema carries the version N in its file name
(`NAME.vN.schema.json`) and in its `$id`. The four records of `pod-job` also have a required field `schema` with the
constant N. `schemas/log.v1.schema.json` (one log line) has no version field, and its `additionalProperties` is
false, so a line that has a `schema` field is refused. `schemas/broker-policy.v1.schema.json` names the field
`version` (`pod_broker::policy::VERSION`). githome (GitHub #36) and cfb (GitHub #35) pin these schemas: a reader that
wants to refuse a record of another version needs one rule for each document.

## Premise

- Read: the six files of `schemas/`; `crates/pod-broker/src/policy.rs` (`VERSION`, the field `version`);
  `crates/pod-broker/src/audit.rs` (the lines in the form of the log schema); `crates/pod-core/README.md` (the keys
  of a log line).
- Measured: the test `each_schema_names_its_version_one_way` of `pod-job` (`crates/pod-job/src/schemas/rules.rs`)
  holds the two files in its list `OTHER_RULE`.
- Not measured: the consumers that write or read log lines and policies (podrunner, podvm's `--net broker`).

## Approach

Give each schema the rule of the records: a required field `schema` with the constant N, the first key of the
object. The broker policy renames `version` to `schema` (in `Policy`, the TOML form, the README, the control lines,
the examples and the tests of `pod-broker`, the static probe). The log line gets `"schema": 1`, and the audit of
`pod-broker` writes it. A format of the wire can change in any version (`docs/design.md`, section 1, rule 3); the
release notes name the change, and the hand-off tells podrunner and podvm. Then empty `OTHER_RULE`.

## Prove

```sh
cargo test -p pod-job --all-features each_schema_names_its_version_one_way
cargo test -p pod-broker --all-features
cargo test -p pod-core --all-features
```

The test of `pod-job` has an empty `OTHER_RULE`, and it reads each file of `schemas/`.

## Done

2026-11-11. Each schema of `schemas/` has a field `schema`, the constant N
of its name and its first required key. The broker policy renames
`version` to `schema` (`pod_broker::policy::SCHEMA`; `Policy::schema`; the
TOML form, the README, the control lines, the tests and the static probe).
`schemas/log.v1.schema.json` requires `schema`; `pod_core::LOG_SCHEMA` is 1,
and each audit line of `pod-broker` starts with `{"schema":1,`. The README
of `pod-core` names the key. `OTHER_RULE` is gone.

- Tests: `each_schema_names_its_version_one_way` of `pod-job` reads each of
  the 6 files with one rule; `the_json_schema_agrees_with_the_policy`
  (`pod-broker`); `no_audit_line_holds_a_planted_secret` checks the first
  key; `the_log_schema_names_each_class` (`pod-core`) checks the constant.
- Breaking: a policy with `version` is refused (unknown field). The next
  release notes name it, and the hand-off tells podrunner and podvm.

# T-178: `pod-job`: the `policy` of an offer is a `broker-policy.v1` policy

**Source:** found by the import of `pod-job` (T-163)
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`JobOffer::policy` says that it is the egress policy of the `broker-policy.v1` schema of `pod-broker`, and an empty
object is no policy. But the type and `schemas/job-offer.v1.schema.json` take any JSON object
(`additionalProperties: true`). The valid example `crates/pod-job/tests/examples/job-offer/valid-limits-and-need.json`
of podrunner's draft holds `{"allow": ["github.com:443"]}`, which `broker-policy.v1` refuses: it has no `version` and
no `mode`, and an allow rule is an object with a `host`. A free object can also carry any value from a source, a
credential too, past the check of the offer.

## Premise

- Read: `crates/pod-job/src/offer.rs`, the example, `schemas/broker-policy.v1.schema.json`,
  `crates/pod-broker/src/policy.rs`. At `9ab7fd3`, podrunner's placement
  (PodUtils/podrunner:crates/podrunner-slots/src/placement.rs) reads only whether the policy is empty.
- Not measured: what podrunner gives to the broker from an offer (PodUtils/podrunner#24, T-161).

## Approach

The schema of `policy` is an empty object or the `broker-policy.v1` schema, by its `$id` (`$ref`). The type stays a
JSON object, so `pod-job` does not depend on `pod-broker` and its tokio; the consumer reads the policy with
`pod_broker::Policy::from_value` and refuses a bad one with `egress-policy-unsupported`. The example holds a valid
policy (the podrunner session agrees, as the examples are its draft). The test of the examples gives the validator
`broker-policy.v1.schema.json` as a resource, and a test shows an offer with a policy that `broker-policy.v1` refuses
is refused by the schema of the offer. If T-177 renames `version`, take it first.

## Prove

```sh
cargo test -p pod-job --all-features
```

## Done

2026-11-11. The schema of `policy` is `anyOf` an empty object and a `$ref`
to `broker-policy.v1` by its `$id` (`pod_job::SCHEMAS`); the type stays a
JSON object, so `pod-job` has no pod dependency. `JobOffer::check` reads the
top level of a policy (the keys of `offer::POLICY_KEYS`, `schema` 1, `mode`,
the types of `allow` and `deny`) and refuses another with "the policy is
not a broker-policy.v1 policy". The validator of the tests takes
`broker-policy.v1.schema.json` as a resource. The example
`valid-limits-and-need.json` holds a valid policy; its old policy is the
new example `invalid-policy-free-object.json`. The README names the rule.

- Tests: `the_policy_of_an_offer_is_a_broker_policy` (3 good policies, 6
  refused by the check and the schema, 3 deep faults refused by the
  schema); `each_example_passes_or_fails_for_its_reason` (11 valid, 20
  invalid).
- The examples are podrunner's draft: the hand-off of the next release
  tells podrunner the new example.

# T-179: `pod-incus`: a client of the incus REST API (the owner's name, 2026-11-11)

**Source:** the owner reserved `pod-incus` on 2026-11-11 (GitHub #1); the
ruling "podrunner DR-5" (incus "seems to be best of both microvms &
dockers"); PodUtils/podvm#243; PodUtils/podvm#253 (COORD-034 of podvm, the
ask after PodUtils/podvm@T-1717; PodUtils/podvm@T-1718).
**Category:** feature
**Milestone:** M7
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podvm gets incus as a back end (the owner's ask of DR-5). Its study
(PodUtils/podvm@T-1717, experiment 433) measured an unprivileged user's
`incusd` (root of the user's own namespace) on the cloud host, incus 6.0.0:
the REST API on `INCUS_DIR/unix.socket` imports an image, launches, runs
`exec`, stops, starts and deletes. podvm asks for the client as a crate
(PodUtils/podvm#253); until a tag, podvm writes its own minimal client in
PodUtils/podvm@T-1718 and moves to the crate at the take. podrunner can use
it as a unit kind.

## Premise

- Read: PodUtils/podvm#253. The calls that podvm needs:
  `GET /1.0` (server facts); `POST /1.0/images` with the body as a stream
  (a unified tarball, or split meta and rootfs), then
  `GET /1.0/operations/ID/wait`; `POST /1.0/instances` (`source` of type
  `image` by alias or fingerprint, `config`, `devices`);
  `PUT /1.0/instances/NAME/state` (start, stop);
  `POST /1.0/instances/NAME/exec` with `wait-for-websocket` (stdin, stdout,
  stderr and control websockets) or `record-output`, the exit code in the
  operation's `metadata.return`; `GET /1.0/instances?recursion=1`;
  `DELETE /1.0/instances/NAME`; `GET /1.0/instances/NAME/console`;
  `GET`/`POST /1.0/instances/NAME/files?path=`.
- The floor is incus 6.0 LTS. podvm keeps the choice of the back end, the
  conversion of an OCI image to a unified tarball, the `lxc.init.cmd`
  script and the start of a user's `incusd`.
- Not read: the REST API of incus at its source (lxc/incus `doc/rest-api`
  and `shared/api`); read it first, at a pinned commit.

## Approach

1. HTTP/1.1 over a Unix socket with no TLS (the HTTP helpers of
   `pod-proxy`), and the operation model of incus: a background
   operation, its wait, its error by name.
2. The calls above, typed (serde), each with the incus version it needs.
3. `exec` with `record-output` first (stdout and stderr apart, the exit
   code); then the websockets of `wait-for-websocket` over the Unix socket
   (`pod-ws`), stdin too.
4. A stand-in incus server on a Unix socket for the tests (in the crate's
   tests or `pod-testkit`), with no `incusd`; the refusal by name where no
   incus answers.
5. Static musl, as each crate; no `lxc` or `incus` binary.

The first release holds 1, 2, 4, 5 and `record-output`; the websockets
come in the same release if they fit.

## Prove

```sh
cargo test -p pod-incus --all-features
```

## Start condition

Met: podvm's COORD issue (PodUtils/podvm#253) came after
PodUtils/podvm@T-1717.

## Done

2026-11-11. The crate `pod-incus` (`crates/pod-incus`, 2,235 lines of
`src/`, 1,477 of tests; no file is over 500), new code from the API of
lxc/incus at `63377d9bacba35715edf1bcfb4fd155485a6a6fb` (`main`,
2026-11-10): `doc/rest-api.md`, `doc/rest-api.yaml`,
`doc/api-extensions.md`, `shared/api/*.go`, the handlers of
`cmd/incusd/` and `client/incus_*.go`. The 6.0 floor is checked at the
tag `v6.0.0`: each extension of `NEEDED`, the paths of the logs of exec,
the wait and the frames of `shared/ws` are the same. 6.0.0 has no
`image_import_alias`, so the aliases of an import go by
`POST /1.0/images/aliases`. The commit: `pod-incus: a client of the REST
API of incus on its Unix socket ... (T-179)`.

- The transport: HTTP/1.1 on the Unix socket, one connection for each
  call, the reader of answers of `pod-proxy`; a stream body by its length
  or in chunks; the envelope (`sync`, `async`, `error`; the type decides,
  as the wait sends 200 before its body); the wait
  (`GET /1.0/operations/ID/wait?timeout=N`, the limit a setting; at the
  limit `ErrorKind::Timeout`). `Error` names the call (the path with no
  query, so no secret) and its kind: `NoServer`, `Incus` (status,
  `error_code`, `error`), `Operation` (`status_code`, `err`), `Timeout`,
  `Protocol`, `Unsupported`, `Usage`, `Io`, `WebSocket`; `class()` and
  `pod_core::Failure::from` (stage `host`).
- The calls of podvm's table, typed with serde: `server` (and
  `Server::check` against `NEEDED`), `import_image` (unified, or split as
  multipart `metadata` and `rootfs` or `rootfs.img`; `X-Incus-public`,
  `-filename`, `-properties`, `-fingerprint`), `create_alias`,
  `create_instance`, `set_state`, `start`, `stop` (`force`, `timeout`),
  `instances` (`recursion=1`), `instance`, `delete_instance`,
  `console_log`, `exec_recorded` (`record-output`: the two logs read and
  deleted, the exit code from `metadata.return`), `exec_attached`
  (`wait-for-websocket`: the sockets `control`, `0`, `1`, `2` on the same
  Unix socket with the session of `pod-ws`; the empty text message of
  incus ends a stream; `Control::signal`; `Attached::output` reads both
  outputs at once), `get_file`, `put_file`, `operation`, `wait`,
  `wait_success`, `cancel`. The settings: the socket, the project, the
  user agent, the limits; no variable of the environment.
- `cargo test -p pod-incus --all-features`: 44 passed (13 unit tests, 31
  against a stand-in incus on a Unix socket in `tests/common/`, with no
  `incusd`: the operation model with 202 and the wait, the limit of a
  wait, a failed and a canceled operation, the error words of incus, a
  socket with no server and one with no listener refused by name, each
  call, the websockets with stdin, the barrier and a signal). 60 runs of
  the tests in a loop passed. A planted defect (no check of a final state
  after the wait) fails `a_wait_ends_at_its_limit_with_the_operation_running`.
- `cargo test --workspace --all-features`: 2085 passed, 0 failed, 16
  ignored. The static probe calls `Client::server` on a socket that does
  not exist; `cargo zigbuild --release --target x86_64-unknown-linux-musl
  -p static-probe` and `scripts/check-static.sh` pass, and the probe
  prints the refusal by name.
- After podvm's own client (PodUtils/podvm@T-1718 at podvm `3a9d434`)
  named the calls it uses: `Client::alias` (`GET /1.0/images/aliases/NAME`,
  a 404 is `None`; an escaped name with `/` and `:`), the one call of that
  list that the crate did not have. The doc of `ImageData` names podvm's
  finding of incus 6.0.0: a `metadata.yaml` with `creation_date: 0` is
  refused. A planted defect (a 404 as an error) fails
  `a_unified_tarball_is_imported_from_a_stream_of_unknown_length`.
- The first release holds podvm's table with `record-output` and the
  websockets. Not in it: interactive exec (a PTY) and the console
  websocket; podvm did not ask for them.

# T-180: `pod-mask`: the confidential execution of pmask as a crate (the owner's name, 2026-11-11)

**Source:** the owner reserved `pod-mask` on 2026-11-11 (GitHub #1); the
ruling "podrunner DR-6 and pmask" ("will be used for everything/everywhere
we need a trusted confidential execution but hardware doesn't support it,
we will use this later for many of our crates").
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

The owner's project pmask hides the metadata of a process tree from other
users of a host, delivers secrets on sealed memfds, and keeps an encrypted
store. The crates (`pod-supervise`, `pod-broker`, `pod-tls`,
`pod-identity`) and podrunner's trusted jobs on a host at boundary
`redirect` (DR-4) can use it later. `docs/research/pmask.md` has the study.

## Premise

- Read: `docs/research/pmask.md` (pmask at `5a3c972`, `v0.1.0-beta.3`):
  ptrace is necessary for the redaction; a static build is x86_64 and
  aarch64 only; the library takes the `waitpid(-1)` domain and a global
  lock; `--no-dumpable` stops the memory reads of `pod-hold`.
- Not measured: `pmask probe` on a host of podrunner's H0.

## Approach

When the owner names the time: `pod-mask` holds the parts that a crate
calls (the self-mask of argv and environ, `SecBuf`, the sealed memfd of a
secret, `PR_SET_DUMPABLE`), and runs a payload under the `pmask` binary as
a separate process where a hold needs the tree; each part is a seam that a
consumer can swap. The findings of the study come first: the targets past
x86_64 and aarch64, the fault switches of the environment, the files over
500 lines.

## Prove

```sh
cargo test -p pod-mask --all-features
```

## Start condition

The owner names the time ("later"). pmask is in rapid development; read it
again at its newest tag first.

# T-183: `pod-broker`: a raw byte that is not visible ASCII in a path is read as Latin-1

**Source:** the run 42958692411 of `fuzz.yml` (the target `broker_target`)
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`target::normal_path` pushed each byte of a path that is not `%` as
`char::from(byte)`. A raw UTF-8 character (`ч`, `0xd1 0x87`) became two
Latin-1 characters, so the path that the policy checks and the far end
gets was not the path that the job sent, and a second pass changed it
again. A raw control byte (a tab) passed, though its escape is refused.
The input of the run: `http://api.e/ampm/os/xle.com\xd1\x87s/x?page=1`.

## Premise

- Read: `crates/pod-broker/src/target.rs`; RFC 3986 (a request-target
  holds only visible ASCII; another byte is an escape).

## Approach

Refuse a raw byte outside `0x21..0x7f` in a path, with the escape that it
needs in the words. Keep the input as a test of the crate and as a seed.

## Prove

```sh
cargo test -p pod-broker --test target
cargo test --manifest-path fuzz/Cargo.toml
```

## Done

2026-11-11. `normal_path` refuses a raw byte outside `0x21..0x7f` ("a raw
byte 0xd1 in a path: escape it as %D1"); an escape of the byte stays as
it is. Test: `a_raw_byte_that_is_not_visible_ascii_is_refused_in_a_path`
(`tests/target.rs`); the seed `raw-utf8-in-path` of `broker_target`. The
stable test of `fuzz/` passes with it.

# T-191: `pod-broker`: a listener that takes a plain request in origin form and opens verified TLS to its `Host` (PodUtils/podnet#437)

**Source:** PodUtils/podnet#437 (COORD-019 of podnet), the owner's donor
review: satmux 5. The donor: Th0rgal/satmux at
`2922ebb835d0eb939ddbdfa3b5e7e0f247a0dc0c` (MIT), `handle_gh_unix_tls` in
satmux.py; the transport of cli/go-gh, pkg/api/http_client.go on its
branch `trunk` (no commit pinned).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

A podrunner unit, a podvm guest or the sandbox of a coding agent has a Unix
socket of the broker and no network route. Its agent runs `gh pr list` and
needs `api.github.com`. Some tools ignore `HTTPS_PROXY`, and a sandbox can
have no shared TCP loopback, so CONNECT is not possible. GitHub CLI with
`http_unix_socket` and `curl --unix-socket` send plain HTTP/1.1 in origin
form (a path and a `Host`) to a Unix socket: go-gh sets both its dial and
its TLS dial to the Unix dial, and turns keep-alive off. The broker answers
such a request with 400. A tool with a Unix socket and no support of a
proxy thus has no way out.

The donor reads the head (at most 64 KiB, 10 s for each read) and takes the
target from `Host` (`api.github.com` when there is no `Host`). It connects
through its SOCKS5 door by name, runs a verified TLS handshake (15 s),
removes the `Connection` header of the client, sends `Connection: close`,
and copies both ways until the origin closes: one request on each
connection. Its gaps: it takes each `Host`, and its socket is at a fixed
path of `/tmp`, with mode 0600 set after the bind.

## Premise

- Read (this tree): `crates/pod-broker/src/target.rs:92-94`:
  `parse_absolute` refuses a target in origin form ("a proxy takes a
  request-target in absolute form"). `crates/pod-broker/README.md:330`
  lists that 400. They agree with the review.
- The code moved since `63348de`, the commit of the review (T-161 and
  others). Today `serve_one` is at `crates/pod-broker/src/serve.rs:104`,
  `next` at `:223`, `check` at `:255` and `connect` at `:312`; `exchange`
  is at `crates/pod-broker/src/forward.rs:71`; `Broker::serve_unix_job` is
  at `crates/pod-broker/src/broker.rs:237` and `serve_tcp_job` at `:261`;
  the advice of `bind_unix` (a directory of mode 0700) is at
  `crates/pod-broker/src/control.rs:196-199`. The steps agree with the
  review.
- Read: `crates/pod-broker/Cargo.toml` has no `pod-tls`. But `pod-proxy`
  depends on `pod-tls` (`crates/pod-proxy/Cargo.toml:27`) with its default
  feature `async` (`crates/pod-tls/Cargo.toml:12`): the build of the
  broker holds `pod-tls` already, and a direct dependency adds no crate.
  `Context::connect_over` (`crates/pod-tls/src/context.rs:172`) is a
  verified handshake over an open stream, with no fall back to plain text.
  `pod-tls` has no pod dependency but `pod-core`
  (`crates/pod-tls/Cargo.toml:47`).
- Read: `check` takes the path of a plain request
  (`crates/pod-broker/src/serve.rs:269`). The path rules of a policy thus
  apply in this mode with no TLS end; a CONNECT needs a TLS end for them
  (`PATH_NEEDS_TLS_END`).
- Found, not in the review: a 502 or a 504 names what failed
  (`crates/pod-broker/src/words.rs`, T-609, C469); `refused` writes the
  words of each refusal (`crates/pod-broker/src/serve.rs`). A 502 with
  the words of the verifier in the body thus changes no rule of the
  crate.
- Found, not in the review: `head` writes the `Host` with no port for port
  80 only (`crates/pod-broker/src/forward.rs:54-57`). Toward TLS the
  default port is 443.
- Found, not in the review: `next` refuses two `Host` headers but accepts
  none for a target in absolute form (`crates/pod-broker/src/serve.rs:223-247`).
  This mode needs exactly one.
- Found, not in the review: an upstream proxy gets the name of the origin
  only with `Settings::names_upstream` (T-161,
  `crates/pod-broker/src/serve.rs:317-328`); else the broker dials a
  checked address (`:330-342`). The acceptance "the proxy sees the name"
  holds with that setting only.
- The consumer: the egress module of podrunner serves one listener of the
  broker for each unit (PodUtils/podrunner@T-024). T-100 is the TLS end of
  a CONNECT, with a CA that the job must trust. This mode is the other
  direction: the client sends plain HTTP, the broker is the TLS client, and
  the job needs no CA.
- Not run: the bridge of the donor; `gh` against `api.github.com`. Open
  questions of the review (Unverified): the releases of `gh` use this
  transport (the review read `trunk`); `gh` never sends
  `Expect: 100-continue`.

## Approach

Licence: satmux is MIT. Write new Rust code from this description, with no
donor text.

- A listener option (working name `OriginTls`) on `serve_unix_job` and
  `serve_tcp_job`, off by default: each listener of today keeps the 400 for
  origin form. The host gives a `pod_tls::Context` and a `Trust`; the
  crate reads no variable.
- The steps: read the head within `head_timeout` (408, 431 and 400 as
  today). Refuse a CONNECT, an `Upgrade`, an `Expect: 100-continue` and a
  target that is not in origin form, with 501 and words. Require exactly
  one `Host` (else 400; no default host). Parse it with
  `parse_authority` and the default port 443. Take the lease of the job of
  the listener. Run `check` with the path (403 before a dial). Run
  `connect` (the checked addresses, through the way out). Run
  `connect_over(up, host, trust, 15 s)` (502 on a failure, never plain
  text). Send the head with `Host` (no port for 443), `Connection: close`
  and no hop-by-hop header, then the body in its framing. Copy the answer
  back until the origin closes. One request on each connection.
- The answer of a failed verification: make a call in `docs/decisions.md`.
  The recommendation: the body holds the words of the verifier only, on one
  line, and never the chain of an upstream; each other 5xx keeps the fixed
  words.
- The allow list is the policy of the job: no new list. The broker adds no
  credential. The `Authorization` of the client goes only to the host that
  the policy allowed.
- The audit line has a kind of its own, with the host, and the reason of a
  refusal or of a failed verification.
- HTTP/1.1 only: no HTTP/2, no WebSocket, no keep-alive, no change of an
  answer. A credential swap and a CA for each job stay in T-100.
- The README: the mode, its answers, and the socket in a directory of mode
  0700.

## Prove

```sh
cargo test -p pod-broker --all-features
```

The tests, against a local TLS server with a test CA in the `Trust`:

- An origin-form request on the socket gets the body, and the server saw
  the SNI `HOST`. The request comes from
  `curl --unix-socket S http://HOST/path`, or the same bytes from the test.
- A certificate of another name: 502, and no byte of the origin reaches
  the client (the negative case).
- A `Host` that the allow list does not hold: 403, and the dial count of a
  fake way out is 0 (the negative case).
- No `Host`, two `Host` headers, a target in absolute form, a CONNECT, an
  `Upgrade`: each gets its 400 or 501, with no dial.
- A listener with no `OriginTls`: the 400 of today for origin form (the
  negative case).
- A `POST` body of 1 MiB arrives whole. A head over 16 KiB gets 431. A
  client that sends nothing gets 408 at `head_timeout`.
- With `names_upstream` and an upstream proxy as the way out, the proxy
  gets a CONNECT to the name of the origin.
- A live check in `.github/workflows/live.yml`, with a policy that allows
  `api.github.com` only: `gh config set http_unix_socket S`, then
  `gh api /rate_limit`.

# T-194: `pod-broker`: a hash of the policy in the load answer, the list answer and each audit line (PodUtils/podnet#437)

**Source:** PodUtils/podnet#437 (COORD-019 of podnet), the owner's donor
review: tunnet 2. The donor: tunnetio/Tunnet at
`fceb3f201fa88425ff3930ed059f394a60aca6b5`: hash.rs of the crate
tunnet-policy-engine, `policy_content_hash` in policy.rs of tunnet-common,
cmds_policy.rs of tunnet-cli (all three Apache-2.0).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

An audit line of `pod-broker` names the rule that decided a connection as
`allow[2]`: an index into a policy that a later `load` of the same job
replaces. A CI host runs podrunner with the broker. A job loads policy A;
then the source loads policy B for the same job id (one more host). The
next day an operator reads "decision allow, rule allow[2]" in
`audit.jsonl`, and index 2 of A and index 2 of B are different hosts. With
a hash of the policy on each line, the operator finds the
`broker.job.load` line with the same hash, and the policy file that the
source keeps for that hash. The source can also compare the hash of `list`
with the hash of what it sent (a drift check).

The donor names a policy document by a hash of its canonical JSON: it
serializes the document to a value, sorts the keys of each object
(recursive), keeps the order of each array, serializes again and hashes
the bytes (BLAKE3). Two files that differ only in the order of their keys
or in spaces get one hash; each change of meaning gets another.

## Premise

- Read (this tree; the code moved since `63348de`, the commit of the
  review): `crates/pod-broker/src/broker.rs:132-173`. `load` writes
  `broker.job.load` with `job`, `mode`, `rules`, `ttl_s` (and `flagged`,
  T-161), and no identity of the policy.
- Read: `crates/pod-broker/src/jobs.rs:68-75` (`Load` holds a `Policy`)
  and `:88-103` (`JobInfo`: `job`, `mode`, `rules`, `flagged`,
  `expires_in`, `open`).
- Read: `crates/pod-broker/src/control.rs:127-141`: `info`, the JSON of a
  job. The `load` answer is `info` with more keys (`:128-137`), and `list`
  maps `info` (`:146-149`). One new field of `JobInfo` thus reaches both
  answers. The control socket checks the user of its peer (`:238-245`).
- Read: `crates/pod-broker/src/serve.rs:62-73`: `Note::line` starts both
  connection lines. The deny line sets `decision` and `rule` at `:350`,
  the allow line at `:367`. A refusal before the lease (408 or 407,
  `:107-122`) has no job, thus no hash.
- Read: `crates/pod-broker/src/policy.rs:71-83`: `Policy` derives
  `Serialize` with `deny_unknown_fields`. An empty `allow`, `deny` or
  `ports` and a missing `path` are not written (`skip_serializing_if`), so
  an empty list and a missing list give one hash. The rule `allow[{n}]`
  comes from `:259-260`.
- Read: `crates/pod-broker/Cargo.toml:25` (`sha2` is a dependency);
  `crates/pod-broker/tests/audit.rs:16` (`no_audit_line_holds_a_planted_secret`
  reads the audit lines only); `schemas/log.v1.schema.json` (`fields` is an
  object, so a new key is compatible). They agree with the review.
- Found, not in the review: `Entry` has a field `hash` already, the
  SHA-256 of the token (`crates/pod-broker/src/jobs.rs:117`). Name the new
  value `policy_hash`, and never put the hash of the token in an answer or
  a line.
- Found, not in the review: the order of each array stays, as the review
  asks, so a new order of `deny` or of `ports` with the same meaning gives
  another hash. That is a false difference, never a false sameness.
- Not run here: the model of the canonical form in Python of the review
  (the order of the keys does not change the hash; the order of an array
  does).
- The consumer: the egress module of podrunner loads the policy of each
  job (PodUtils/podrunner@T-024) and can compare the hash.

## Approach

Licence: Tunnet is Apache-2.0 for its policy engine, its CLI and
tunnet-common (the parts that the review cites), MPL-2.0 for its agent,
core, posture, update and service, and AGPL-3.0-only for its control,
audit, relay, edge and operator. Write the implementation from this
description, not from the donor source: no MPL or AGPL part is used, and
no Apache-2.0 text goes into the crate, so the crate needs no notice.

- `policy_hash(&Policy) -> String`: `serde_json::to_value`, then the
  canonical form, then `sha256:` and the first 16 hex digits of the
  SHA-256 (64 bits: an identity among the policies of one job, not a
  secret, no proof of origin). The canonical form sorts the keys of each
  object explicitly, because the order of a `serde_json::Map` depends on
  the feature `preserve_order`, which each crate of a build can turn on.
  It keeps the order of each array: `allow[2]` is an index, so a new order
  is a change.
- SHA-256 in place of BLAKE3: `sha2` is a dependency already.
- Compute the hash at `load` and keep it in `Compiled`. Add `policy_hash`
  to `JobInfo` (thus to the `load` answer and to each job of `list`), to
  the `broker.job.load` line, and to `Note` (thus to each
  `broker.connection` line, deny and allow).
- A policy that does not compile has no hash; the failure line of today
  stays.
- The hash covers the policy only, never the token. No compare-and-set
  (`if_hash`): a source reads `list` first.
- The README: the control answers and the keys of the audit lines.

## Prove

```sh
cargo test -p pod-broker --all-features
```

The tests:

- Two `load` requests of one policy with another order of keys: one
  `policy_hash`.
- Two policies with the same rules in another order: two hashes.
- `load` A, then `load` B of one job id: a connection line has the hash of
  B, and the two `broker.job.load` lines have different hashes.
- `list` gives the hash of the loaded policy and holds no token;
  `no_audit_line_holds_a_planted_secret` still passes.
- The plant: a hash of `Mode` only fails the tests "the same rules in
  another order" and "one more rule".

# T-196: `pod-broker`: `bind_unix` leaves a window with the mode of the umask (PodUtils/podnet#444)

**Source:** PodUtils/podnet#444 (COORD-026 of podnet; the donor review, satmux 6, PodUtils/podnet#429; podnet's fix `3c6173f`, PodUtils/podnet@T-238)
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`control::bind_unix` binds the socket at its path and then sets its
mode. Until the `chmod`, the socket has the mode of the umask (0755, 0775
or 0777 for 022, 002 and 000). In a shared directory another user can
connect in that window. The control refuses a peer of another user, but a
listener of one job (T-160) takes no token: a connection in the window is
a connection of the job.

## Premise

- Read: `crates/pod-broker/src/control.rs` (`bind_unix`; its doc asked
  for a directory of mode 0700); podnet's report and fix.
- Read: the other binds of a Unix listener in podcrates:
  `pod-supervise` binds in the directory of its container (mode 0700,
  T-175); `pod-guest` binds in a test only.

## Approach

Bind in a new directory of mode 0700 beside the path (a name that another
user cannot guess, `mkdir(2)` refuses a name that is there), set the mode
there, move the socket to the path with `link(2)` (it refuses a path that
is there: `AddrInUse`), and remove the stage. A path whose stage does not
fit in `sun_path` binds at the path. The socket keeps the name of its
bind. Test each umask in a new process.

## Prove

```sh
cargo test -p pod-broker --test control
```

## Done

2026-11-11. `control::bind_unix` binds through `control/bind.rs`: the
socket is bound in a new directory of mode 0700 beside the path (the name
`.pod-broker-` and 16 hex digits of the random keys of the standard
hasher; `mkdir(2)` refuses a name that is there, 8 tries), gets its mode
there, moves to the path by `link(2)` (a path that is there gives
`AddrInUse`), and the stage goes. A stage that does not fit in `sun_path`
(103 bytes) binds at the path. The test
`a_socket_has_its_mode_under_each_umask` runs a worker under the umasks
000, 002 and 022: a thread reads the mode of the path during 200 binds,
and no mode other than 0600 shows; no stage stays. The plant
`broker-bind-at-the-path` (a bind at the path, then a chmod) fails it: the
thread saw 0777 in each of 3 runs. `cargo test -p pod-broker
--all-features` passes.

# T-226: `pod-job`: the time to the first step, the job images and the exit reason `limit` in a report (podrunner's T-075)

**Source:** a direct message of the podrunner session, 2026-11-11 (its T-075; its SPEC sections 10.4 and 11.4)
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podrunner reports the time from the claim to the hook of the first step
of a job, and the digests of the images of the job, and `run-report.v1`
has no field for them. A unit that ends a job over a bound of its limits
(disk now) reports `failure` with an audit line `limit`: the reason is
lost in the report.

## Premise

- Read: podrunner's ask (a direct message): `RunReport` gets
  `claim_to_first_step_s: Option<u64>` and `job_images: Vec<String>`
  (a serde default, skipped when empty), `ExitReason::Limit`, and
  `PublicReport` the same reason; the two fields stay private.
- `crates/pod-job/src/report.rs`, the generated schemas of `schemas/`,
  the examples of `crates/pod-job/tests/examples/`.

## Approach

The two fields in `RunReport`, not in `PublicReport`; `check` refuses a
job image that is not a digest (`offer::is_digest`); the schema of
`job_images` holds the pattern of a digest. `ExitReason::Limit`
(`limit`) in both reports, with the rules of each other reason of a unit.
The schemas again (`POD_JOB_WRITE_SCHEMAS=1`), a valid example with the
new fields, an invalid example with an image by tag.

## Prove

```sh
cargo test -p pod-job --all-features
```

## Done

2026-11-11. `ExitReason::Limit`; `RunReport::claim_to_first_step_s` and
`RunReport::job_images` (private: `public()` leaves them out, and the
public schema and types refuse them); `check` refuses an image by tag;
`json_schema::digests`. Examples `run-report/valid-limit-with-images.json`
and `run-report/invalid-job-image-tag.json`. The test of the rules covers
8 reasons of a unit (40 reports: 18 pass, 22 are refused); the test of
the public report refuses the two private fields. `cargo test -p pod-job
--all-features`: 17 passed; clippy 0. The schemas of `schemas/` hold the
new fields and the reason.

# T-242: Docs: the names of the renames of 2026-11-12 (`pods`, `podstat`, `podforge`) and the stale text of `pod-git` and of the podrunner plan (GitHub #78)

**Source:** GitHub #78
**Category:** chore
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

GitHub #78 lists the places that use the old names after the owner's
renames of 2026-11-12 (`PodUtils/pod` is `pods`, `podwatch` is
`podstat`, `podutils` is deleted, `podforge` is new in place of
`pod-git`), the call C65 that still states the old call after its
"Superseded", the entries of `pod-git` that do not name `podforge`, and
the section 9 of the podrunner plan that says that `podrunner` has no
session.

## Premise

- Read: GitHub #78 and the body of GitHub #1 (the names reserved on
  crates.io; `pods` and `podstat` wait for their registration).
- `scripts/check-crates-io-names.py` reads section 4 of `docs/design.md`
  and takes only the repository of podcrates; no workflow runs it.

## Approach

The ruling "Renames" in `docs/decisions.md`; C65 cut to a pointer; the
products of the fleet and the names held in `docs/design.md` (each
project name of GitHub #1); A-X-09 of `docs/research/fleet/asks.md`; the
blockers of T-217 to T-220 name `PodUtils/podforge`; the check of the
names takes the repository of each project name; section 9 of
`docs/research/ci/podrunner-plan.md` marked superseded.

## Prove

```sh
cargo todo check
python3 -I scripts/check-design-paths.py
```

## Done

2026-11-12. Each place of GitHub #78 changed. The milestone of T-217 to
T-220 stays M4 (the owner decides the wave of `podforge`). Section 4 of
`docs/design.md` has a paragraph "Project names"; the check reads it, and
each project name must name the repository of its name under PodUtils
(`podvm-*`: PodUtils/podvm). `python3 -I scripts/check-crates-io-names.py`:
84 names, 2 faults: `pods` and `podstat` are missing until the owner's
job registers them (GitHub #1).

# T-251: `pod-actions-expr` and `pod-actions-workflow`: the expressions and the workflow files of GitHub Actions, for podrunner's local mode (GitHub #84)

**Source:** GitHub #84 (item P5-3 of GitHub #47); PodUtils/podrunner@T-046 (blocked on these crates); the owner's answer to Q11 (2026-11-11: "yes plan it")
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** L
**Status:** done

## Problem

podrunner's local mode (`podrunner run workflow.yml`, PodUtils/podrunner#48)
compiles a workflow file into job offers with no forge. It needs the
expression language of GitHub Actions (`${{ }}`: the literals, the
operators, the functions `contains`, `startsWith`, `endsWith`, `format`,
`join`, `toJSON`, `fromJSON`, `hashFiles`, `success`, `failure`,
`always`, `cancelled`, and the contexts) and the model of a workflow file
(`on`, `jobs`, `needs`, `strategy.matrix`, `if`, `env`, `defaults`,
`steps`). The names are reserved on crates.io (GitHub #1); no crate exists.

## Premise

- Read: GitHub #84 and #47; `docs/research/ci/podrunner-plan.md`
  (phase 5, the optional `pod-actions-workflow`);
  `docs/research/ci/ghactions-local.md` (the study of the owner's archive);
  PodUtils/podrunner@T-046 (P3, later).
- Not measured: the conformance of an expression evaluator against the
  official runner.
- podrunner's ask (a direct message of its session, 2026-11-12, for
  PodUtils/podrunner@T-046): (1) `pod-actions-workflow`: a workflow file
  into a typed model, no forge, no network: `on` (data), `env`,
  `defaults.run`, `permissions`, `concurrency`; each job (`id`, `name`,
  `runs-on`, `needs`, `if`, `strategy` with `matrix` include and exclude,
  `fail-fast`, `max-parallel`, `env`, `defaults`, `timeout-minutes`,
  `continue-on-error`, `container`, `services`, `outputs`); each step
  (`id`, `name`, `if`, `run` or `uses` with `with`, `env`, `shell`,
  `working-directory`, `continue-on-error`, `timeout-minutes`); an
  unknown key kept as raw data and named; a reusable workflow (`uses:` of
  a job) named, not expanded. (2) `pod-actions-expr` at job level only
  (the runner evaluates the steps): the job `if`, `strategy.matrix` with
  `fromJSON`, `runs-on`, `needs.<id>.outputs` and `.result`; the contexts
  github (a local stand-in), env, vars, inputs, matrix, needs, strategy;
  the functions contains, startsWith, endsWith, format, join, toJSON,
  fromJSON, success, failure, always, cancelled; a missing context or
  function is an error by name; no I/O (no `hashFiles`). (3) An expansion
  helper: the ordered concrete jobs (one for each matrix cell), the edges
  of `needs`, and each skipped job with its reason. Static, no C; tests
  from the examples of the Actions documents.

## Approach

The start condition holds: podrunner asked (above).
`pod-actions-expr` (a parser and an evaluator with the loose equality and
the case rules of GitHub, a fuzz target, a conformance list with test
vectors), then `pod-actions-workflow` (the model, the matrix expansion,
the order of `needs`), each pure Rust and static.

## Prove

```sh
cargo test -p pod-actions-expr -p pod-actions-workflow
```

## Start condition

podrunner asks for its local mode (PodUtils/podrunner@T-046): it asked on
2026-11-12.

## Done

2026-11-12, commit `e555d0b` (the two crates, the fuzz targets, the
static probe, calls C105 to C109, T-280) and the commit of this section.

- `crates/pod-actions-expr`, no dependency: `Expr` (`parse`, `evaluate`,
  `contexts`, `functions`, `has_status_function`), `Template` (a text with
  `${{ }}` parts: one expression keeps its kind, text around gives a
  string), `Condition` (an `if:` with its implicit `success() &&`, and the
  `${{ }}` pitfall), `Value` and `Object` (the coercion, the loose
  equality and order, `toJSON` and `fromJSON`), `Contexts` with `Status`
  and `Limits`, `Error` by name. The README has the conformance list: each
  rule of GitHub with its tests.
- `crates/pod-actions-workflow` on saphyr-parser 0.3.4 (C105): `parse`
  (the model of the ask; an unknown key in `extra` with a `Warning`; a
  reusable workflow named, not expanded; each template and `if:` must
  parse), `Graph` (order, edges, needs, ancestors; a missing need and a
  cycle by name), `Run` (`ready`, `expand`, `finish`, `cancel`) and `plan`
  (a dry run): the concrete jobs of each matrix with `include` and
  `exclude` (also from `fromJSON` of an output), `runs-on`, the name,
  `timeout-minutes`, `continue-on-error`, the `strategy` context, and each
  skip with its condition and the results before it (C107, C108).
- `cargo test -p pod-actions-expr -p pod-actions-workflow --all-features`:
  86 passed (45 and 41; each test file of the operator, coercion,
  function, filter and matrix examples of the documents). clippy of the
  two crates with `-D warnings`: 0. `cargo todo check`: 0.
  `scripts/check-size.py`, `scripts/check-design-paths.py`,
  `scripts/check-probe.py --no-tree`: 0 faults.
- The fuzz targets `actions_expr` and `actions_workflow` (`fuzz/`): their
  bodies ran on their seeds and on 300,000 mutations each, with no panic,
  in a scratch crate; the probe function of `examples/static-probe` ran
  there too. The build of the fuzz workspace and of the static probe
  waits for CI: the disk of the session had less than 10 GB free.
- Not covered: the expansion of a reusable workflow and its
  `workflow_call` inputs, the evaluation of `env`, `container`,
  `services`, `concurrency` and `environment` of a job (kept as nodes for
  the runner), the step level (the runner's), a run against GitHub
  (T-280).

# T-280: `pod-actions-expr` and `pod-actions-workflow` against GitHub: a live run of the conformance vectors

**Source:** T-251 (its Premise: the conformance against the official runner is not measured); calls C107 and C108
**Category:** measurement
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

The two crates follow the documents of GitHub and the code of
`actions/runner`, but no run on GitHub compared their answers. The README
of `pod-actions-expr` lists the known differences (strict JSON in
`fromJSON`, the fold of a character with a two-character upper case, the
sum of the memory limit, the escapes of `toJSON`). Calls C107 and C108
are not measured: the status functions of a job over its ancestors, the
match of a matrix value with case, the default `max-parallel`, the name of
a matrix job whose `name` does not read `matrix`.

## Premise

- Read: the conformance table of `crates/pod-actions-expr/README.md`, the
  rules of `crates/pod-actions-workflow/README.md`, calls C107 to C109.
- Not measured: each line of the tables against GitHub.

## Approach

A workflow of `live.yml` (or its own, by hand) that runs the expression
vectors of the tests of `pod-actions-expr` in a job (`echo` of
`toJSON(...)` of each one) and a set of matrix and needs examples; a step
then runs a test binary of podcrates on the same vectors and compares. A
difference becomes a defect entry or a line of the known differences.

## Prove

```sh
cargo test -p pod-actions-expr -p pod-actions-workflow
```

# T-309: `pod-actions-workflow`: a `Run` that owns its workflow (podrunner's ask)

**Source:** a direct message of the podrunner session, 2026-11-12, for PodUtils/podrunner@T-087 (its `LocalSource` at `5dd3251`).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Run<'w>` borrowed its `Workflow`. A job source of podrunner owns its run
and must be `Send + 'static`, so it cannot keep the workflow and the run
together; podrunner leaks one `Workflow` for each source
(`Box::leak`). The ask: a `Run` that owns its workflow, with the same
`ready`, `expand`, `finish`, `result` and `is_finished`. podrunner found
no defect of the crate: its `LocalSource` passes its conformance suite.

## Premise

- Read: `crates/pod-actions-workflow/src/expand.rs` (`Run`, `plan`) and its
  uses in the crate, its tests and `fuzz/src/targets/actions.rs`.

## Approach

`Run<W: Borrow<Workflow>>`: `&Workflow` as before, `Workflow` or
`Arc<Workflow>` to own it. `ready` gives owned ids, so that a caller
expands each one while it holds the list.

## Prove

```sh
cargo test -p pod-actions-workflow --all-features
```

## Done

2026-11-12. The commit that names T-309.

- `Run<W: Borrow<Workflow>>` with `Run::new(workflow: W, base)` and
  `Run::workflow()`; `ready()` gives `Vec<String>`. Breaking: a type
  `Run<'w>` is `Run<&'w Workflow>`; a caller passes `&id` to `expand` and
  `finish`. `Run::new(&workflow, ...)` and `plan` are as before.
- Test `a_run_can_own_its_workflow`: a run over `&Workflow`, over
  `Workflow` and over `Arc<Workflow>` (each of the last two
  `Send + 'static`) gives the same jobs. `cargo test -p
  pod-actions-workflow --all-features`: 42 passed; clippy is clean.

# T-322: `pod-actions-expr`: a public view of the parts of a `Template` (podrunner's ask)

**Source:** a direct message of the podrunner session, 2026-11-12, for PodUtils/podrunner@T-089 (`podrunner run FILE`).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podrunner writes the runner's `format()` token of a template (the literal
text with `{0}`, `{1}` and the expressions in order). `Template` keeps its
parts private, so podrunner would need its own copy of the scan of
`${{ }}`.

## Premise

- Read: `crates/pod-actions-expr/src/template.rs` (`Part`, `Template`).

## Approach

A public `TemplatePart` (`Text(&str)`, `Expr(&Expr, index)`) and
`Template::parts()`, in the order of the text.

## Prove

```sh
cargo test -p pod-actions-expr --all-features
```

## Done

2026-11-12. The commit that names T-322.

- `TemplatePart::{Text, Expr}` and `Template::parts()`; two literal texts
  are never next to each other; the index of an expression points at its
  text (`Expr::text`) in the template.
- Test `a_template_gives_its_parts_in_order` (an expression with `}}` in a
  string literal among them). `cargo test -p pod-actions-expr
  --all-features`: 46 passed; clippy is clean.

# T-425: podswarm: record each ask of #107 and each file of the spec of #108 as entries, when the index of #107 is complete

**Source:** GitHub #107 and #108 (podswarm, a new consumer).
**Category:** chore
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podswarm files 33 asks to PodUtils in #107 (20 to podcrates, P-nn; 8 to
podvm; 5 to podnet) and the text of its spec in the comments of #108. It
names 16 rulings that the owner gives before podswarm has code. The
issues and comments are still being filed: the body of #107 says that its
index is not complete. The record has no entry for an ask of podswarm.

## Premise

- Read: the bodies of #107 and #108 (2026-11-13 00:23 and 00:25 UTC).
- Not measured: the asks themselves (not yet indexed).

## Approach

When a comment on #107 says that the index is complete: read each ask
P-nn and the files of the spec that it names; write one entry for each
ask (a new crate, a feature, a fix) with its Problem and Approach, and map
each issue in `TODO/issues.md` and `TODO/github.txt`. The asks to podvm
and podnet are for those sessions. Place the entries by the owner's
answer to Q15; until then they wait, as M8 does.

## Prove

```sh
cargo todo check
```

## Correction

2026-11-13: the owner's ruling "podswarm" (`docs/decisions.md`) settles
Q15 and the 16 rulings; their list is now in the text of that ruling.
Call C245 places each entry: T-439, T-444, T-447 and T-448 help a sibling
and leave M8; the others stay in M8 and wait until the podswarm session
starts. T-438 is done: the owner reserved the seven names.

## Done

2026-11-13: 21 entries for the 20 asks of podswarm to podcrates (P-1 has
two). Commits `5e11651` and `dacc68f`, then the commit of the map, of Q15
and of this section.

- Read: GitHub #107 and its comment (the index is complete), #109 to
  #125, the comments of podswarm on #1, #82 and #88, and the archive of
  the spec (files 21, 22 and 26) in place of the comments of #108.
- New crates: T-430 and T-431 (`pod-proc`), T-432 (`pod-tty`), T-433
  (`pod-fuse`), T-434 (`pod-cas`), T-435 (`pod-view`), T-436
  (`pod-attest`), T-437 (`pod-ssh`), T-438 (the seven names; crates.io
  answered 404 for each on 2026-11-13).
- Changes of crates: T-439 (`pod-ws`), T-440 (`pod-tls`), T-441
  (`pod-proxy`), T-442 (`pod-link`), T-443 and T-444 (`pod-hostprobe`),
  T-445 and T-446 (`pod-hold`), T-447 (`pod-guest`), T-448 (`pod-enter`),
  T-449 (`pod-job`), T-450 (`pod-core`).
- Overlap: the report with its schema (P-5) is T-107; its Premise names
  podswarm, and T-443 holds the gap. P-3 is narrowed to the enrolment
  mode (T-304 has the rest); P-10 to the argv form, the stderr pipe and
  the wait.
- Priority P2 for an ask that podswarm's M0 or M1 uses (spec, file 22,
  sections 3 and 4: M1, the first remote release, builds on M0): 10
  entries. P3 for the others: 11 entries. Each is M8 and waits for Q15.
- The asks to podvm (#124) and to podnet (#125) are for those sessions.
  The 16 rulings are under Q15 in `TODO/PROGRESS.md`.
- `cargo todo check`: the record agrees.

# T-430: `pod-proc`: a spawner with keepers, the containment rungs, a fence and the tree kill on each target (GitHub #113)

**Source:** GitHub #113 (podswarm P-1).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** L
**Status:** open

## Problem

podswarm starts many short attempts on a worker. It needs one spawner,
started before any thread, that runs each attempt in a keeper, kills the
whole tree at its end or at a fence time (also when the caller is
stopped), and reports the exit, the CPU time, the peak memory and the
residual count. The parts are in three crates, Linux only, and serve one
detached payload for each launcher process. podvm and podrunner take the
tree kill of `pod-supervise` and can take the same crate.

## Premise

- Read (2026-11-13): GitHub #113; podswarm spec, file 21, sections 6.1
  and 7 (ask P-1, milestone M0); file 22, section 3; file 12.
- In podcrates now: `crates/pod-supervise/src/launcher/tree.rs` has the
  walk of the descendants and `TREE_KILL_MS` (5 s);
  `crates/pod-supervise/src/end.rs` has `Residual`, a copy of `Residual`
  of `crates/pod-job/src/report.rs` with the same JSON (a number or
  `"unknown"`); `crates/pod-enter/src/limits.rs` has `Resource` and
  `Limit`; `crates/pod-hostprobe/src/sys.rs` gives
  `set_child_subreaper`, `reap_any` and `set_rlimit`. `pod-supervise` and
  `pod-enter` build on Linux only (`#![cfg(target_os = "linux")]`).
- The base is T-162 (done): the tree kill, the wall timeout, rusage and
  the residual count of `pod-supervise`.
- The name: crates.io answered 404 for `pod-proc` on 2026-11-13 (the
  reservation is T-438).
- Not measured: the rungs `Cgroup`, `Pidns`, `Reaper`, `Job` and
  `Session` on their systems; ConPTY.
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone. podvm and podrunner have the tree
  kill of `pod-supervise` (T-162) and asked for no rung. It stays in M8
  and waits until the podswarm session starts.

## Approach

A new crate `pod-proc` by the procedure of `docs/design.md`, section 8,
with the interface of file 21, section 6.1: `start(Options)` before any
thread, `Spawner::{rung, spawn, signal, fence, event_fd, next_event}`,
`Plan` (argv, environment, cwd, `Stdio` with `Pty`, limits, umask,
`setns` and a compiled `pod-confine` set on Linux) and `Exit` with
`pod_job::Residual`. No tokio. The rungs by target: `Cgroup` (a delegated
cgroup2 leaf, `cgroup.kill`), `Pidns` (the keeper is PID 1), `Subreaper`,
`Reaper` (FreeBSD `PROC_REAP_KILL`), `Job` (a Windows Job Object),
`Session` (macOS and the BSDs); a rung that a target cannot give is
absent there. The terminal of an attempt: `openpty` on Unix, ConPTY on
Windows. The spawner and each keeper install a panic hook that calls
`abort`. Move `tree` out of `pod-supervise` (it depends on `pod-proc` and
keeps its API), remove `pod_supervise::end::Residual` for
`pod_job::Residual`, and move `Resource` and `Limit` out of `pod-enter`
(it re-exports them). The crate goes into `examples/static-probe` and
into `docs/design.md`, section 4. The exec takeover is T-431.

## Prove

```sh
cargo test -p pod-proc --all-features
cargo test -p pod-supervise --all-features
cargo test -p pod-enter --all-features
python3 -I scripts/check-crates-io-names.py
```

The tests: two attempts at once, one leaks a `setsid env -i sleep`
grandchild (both exits and residual counts are right, only its tree is
killed); a `SIGKILL` of the caller, of the spawner and of a keeper leaves
no attempt process after the kill grace plus 2 s; with no `/proc` the
residual count is `unknown`; a fence time that passes while the caller is
stopped kills each tree; `Stdio::Pty` gives a terminal and a window
change reaches it. The static probe builds on the 14 targets; the
adoption trials of podvm and podrunner pass.

## Start condition

The podswarm session starts, or a sibling asks for it (the owner's ruling
"podswarm", 2026-11-13).

# T-431: `pod-proc`: the exec takeover of a new process (`PTRACE_SEIZE`, the stop at the exec, the stub) (GitHub #113)

**Source:** GitHub #113 (podswarm P-1).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

The spreading of podswarm moves a new process of a build to another
machine. A supervisor seizes the process at its `execve`, decides, and
lets it run here or replaces it with a stub that runs the program far
away. The process keeps its pid and the exit status of a local run.

## Premise

- Read (2026-11-13): GitHub #113 (the module `takeover`); podswarm spec,
  file 21, sections 6.1 and 6.5; file 07, section 3.2; file 22, section 6
  (M3, spreading).
- In podcrates now: no code seizes a process. `pod-hold` gives the
  listener, the memory reads and the replies under it
  (`crates/pod-hold/src/listen.rs`, `crates/pod-hold/src/mem.rs`,
  `crates/pod-hold/src/reply.rs`); the marker and the argv reads are
  T-445.
- Not measured: `PTRACE_SEIZE` under Docker, AppArmor and
  `ptrace_scope` (the spec's risk K-03).
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone (its spreading). It stays in M8 and
  waits until the podswarm session starts.

## Approach

The module `pod_proc::takeover` on Linux x86_64 and aarch64 (after T-430
and T-445): `PTRACE_SEIZE`, the stop at the exec, the trampoline, the
exec of the caller's stub, the detach. It uses the items of `pod-hold`
for the filter, the notices and the reads of the stopped task.

## Prove

```sh
cargo test -p pod-proc --all-features
```

The tests, with a stub of the test: a `fork` plus `execve` that moves; a
`posix_spawnp` (`CLONE_VM | CLONE_VFORK`) that moves; a local exec that
stays and runs untouched; a failed exec whose caller sees `ENOENT`; then
a caller with threads and a `#!` script. A moved process keeps its pid
and the exit status of a local run.

## Start condition

T-430 and T-445 are done. The podswarm session starts, or a sibling asks
for it (the owner's ruling "podswarm", 2026-11-13).

# T-432: `pod-tty`: the guard of the caller's terminal (raw mode, size, restore, escape line) on Unix and Windows (GitHub #111)

**Source:** GitHub #111 (podswarm P-11).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

`podswarm run HOST -- CMD` attaches a far command to the caller's
terminal: raw mode, the window size and its changes, the escape line
(`~.`), and a restore at exit, on a panic and on `SIGTERM` or `SIGHUP`.
podssh has this code in its client (`podssh-ssh`, `terminal/` and
`escape.rs`); a second copy in podswarm drifts.

## Premise

- Read (2026-11-13): GitHub #111; podswarm spec, file 21, section 6.7;
  file 18, section 4.1; file 22, section 4 (M1).
- In podcrates now: `pod-term` serves the far side of a session with no
  pty (`crates/pod-term/src/echo.rs`, `crates/pod-term/src/escape.rs`,
  `crates/pod-term/src/window.rs`); it reads and writes bytes only. No
  crate touches the local terminal.
- Not read: the modules of `PodUtils/podssh:crates/podssh-ssh` that the
  cut takes.
- The name: crates.io answered 404 for `pod-tty` on 2026-11-13 (T-438).
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone: podssh keeps its own terminal
  code, and the crate has no other consumer. It stays in M8 and waits
  until the podswarm session starts.

## Approach

A new crate `pod-tty` cut from podssh's `terminal/` and `escape.rs` by
the procedure of `docs/design.md`, section 8, with the interface of file
21, section 6.7: `Size` (with `cells()` to `pod_term::window::Size`),
`is_terminal`, `size`, `RawMode::enter` (termios `cfmakeraw` on Unix; the
console input and output modes with VT on Windows), `raw_active`, `Watch`
(tokio: `SIGWINCH`, `SIGTERM`, `SIGHUP`; a 500 ms poll on Windows) and
`escape`. Its two globals (the saved state and the raw flag, for the
panic hook and the console handler) are named in its documentation. The
parts of podssh that need `russh` stay in podssh. The crate goes into
`examples/static-probe` and `docs/design.md`, section 4; podssh's take is
its adoption trial.

## Prove

```sh
cargo test -p pod-tty --all-features
python3 -I scripts/check-crates-io-names.py
```

The tests: a process on a test pty enters raw mode and ends by drop, a
panic, `SIGTERM`, `SIGHUP` and the end of a session whose command died by
`SIGKILL`; the termios bytes after each equal the bytes before. Windows:
the console modes after a drop and after a panic equal the modes before.
One `Resize` for one window change. `~.` after a newline gives
`Disconnect`; `~.` inside a line passes; `~~` gives one `~`.

## Start condition

The podswarm session starts, or a sibling asks for it (the owner's ruling
"podswarm", 2026-11-13).

# T-433: `pod-fuse`: a FUSE server with no libfuse, with the write opcodes, `READDIRPLUS` and invalidation (GitHub #110)

**Source:** GitHub #110 (podswarm P-16).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** L
**Status:** open

## Problem

The live view of podswarm shows the caller's directory on the far machine
at the same path: it reads on demand and writes back. It needs a writable
FUSE server behind a trait of the caller, with invalidation notices and
more than one reader. The FUSE server of podcrates is read only and
inside `pod-enter`.

## Premise

- Read (2026-11-13): GitHub #110; podswarm spec, file 21, section 6.3;
  file 06, section 8.2; file 22, section 4 (M1).
- In podcrates now: `crates/pod-enter/src/fuse.rs`,
  `crates/pod-enter/src/fuse/wire.rs` and `crates/pod-enter/src/fuse/fs.rs`
  serve a fixed tree from a forked single-thread child with no libfuse.
  Each opcode of `OP_MUTATING` answers `EROFS`; no `READDIRPLUS`, no
  notices, no cloned descriptors, no trait for the tree.
- The name: crates.io answered 404 for `pod-fuse` on 2026-11-13 (T-438).
- Not measured: a real mount here (the session has no `/dev/fuse`).
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone: the read-only rung of `pod-enter`
  (podvm) gains nothing from a writable server. It stays in M8 and waits
  until the podswarm session starts.

## Approach

A new crate `pod-fuse` with the wire and the mount of `pod-enter`, by the
procedure of `docs/design.md`, section 8, and the interface of file 21,
section 6.3: `mount` (`mount(2)` with `fd=`, `nosuid`, `nodev`; no
`fusermount3`), the trait `Fs`, `serve`, and `Session::notifier`
(`inval_entry`, `inval_inode`). Add the write opcodes (`CREATE`, `MKDIR`,
`UNLINK`, `RMDIR`, `RENAME`, `SETATTR`, `SYMLINK`, `LINK`, `WRITE`,
`FSYNC`, `RELEASE`), `READDIRPLUS`, the `INIT` flags of the issue and
cloned session descriptors. Keep the forked single-thread server. The
read-only rung of `pod-enter` moves onto the crate with its tests
unchanged. A fuzz target of the request parser. The text fix of
`fuse.rs` is T-448.

## Prove

```sh
cargo test -p pod-fuse --all-features
cargo test -p pod-enter --all-features
python3 -I scripts/check-crates-io-names.py
```

The tests: one socket-pair test for each write opcode (the reply bytes
and the call on a test `Fs`); `READDIRPLUS` gives each entry with its
attributes in one reply; the notices write the bytes of the kernel ABI; a
real mount of an in-memory `Fs` as root and in a new user namespace where
`/dev/fuse` opens (else `skipping, REASON`); two readers on cloned
descriptors. The static probe builds on the 14 targets; podvm's trial
through `pod-enter` passes.

## Start condition

The podswarm session starts, or a sibling asks for it (the owner's ruling
"podswarm", 2026-11-13).

# T-434: `pod-cas`: a BLAKE3 content store with resume, placement, sweep and tree manifests (GitHub #109)

**Source:** GitHub #109 (podswarm P-12).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** L
**Status:** open

## Problem

podswarm keeps the files of the live view, the staged inputs and outputs
of queued tasks and the checkpoints in one store keyed by the BLAKE3 of
their bytes, with a transfer that resumes at an offset and a placement by
reflink. podssh `run HOST:DIR` and podrunner are candidates, not proven
consumers. podswarm says that podcrates can wait for a stable API from
its code.

## Premise

- Read (2026-11-13): GitHub #109; podswarm spec, file 21, section 6.2;
  file 15, sections 1 and 2; file 22, section 9 (M6); file 26, risk K-34.
- In podcrates now: no general content store. `pod-oci` writes an OCI
  image layout with blobs by their SHA-256 digest
  (`crates/pod-oci/src/layout.rs`); it is not a store keyed by BLAKE3
  with a resume by offset, a placement by reflink and a sweep.
- The name: crates.io answered 404 for `pod-cas` on 2026-11-13 (T-438).
- Not measured: the `blake3` crate with its C and assembly paths on the 14
  targets.
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone: podssh and podrunner are
  candidates only. It stays in M8 and waits until the podswarm session
  starts.

## Approach

A new crate `pod-cas` with the interface and the formats of file 21,
section 6.2: `Id` (`b3:` and keyed `b3k:`), the layout
`<root>/blobs/<2 hex>/<62 hex>` with partial files in
`<root>/blobs/.partial/`, a writer that hashes while it writes and
resumes at the size held, `read_range`, `place` (`FICLONE`, else a copy;
never a hard link), `sweep` with an age guard, `Manifest` and `missing`,
and `transfer` (the header and the answers `have`, `done`, `err`). The
`blake3` crate, with the feature `pure` on a target where its C does not
build. Fuzz targets of the manifest parser and the transfer header.

## Prove

```sh
cargo test -p pod-cas --all-features
python3 -I scripts/check-crates-io-names.py
```

The tests: a cut write resumes at its offset and gives the id of an uncut
write; bytes that do not match their id are refused and the partial file
goes; a chunk at a wrong offset is refused with no sparse file; the sweep
keeps a young blob; a write to a placed file does not change the object;
a manifest round trip. The static probe builds on the 14 targets.

## Start condition

The podswarm session starts, or a sibling asks for it (the owner's ruling
"podswarm", 2026-11-13). podswarm shows the API in its code (its milestone
M6).

# T-435: `pod-view`: a live view of a directory (records, a frame codec, an ordered write-back log) (GitHub #114)

**Source:** GitHub #114 (podswarm P-17).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** L
**Status:** open

## Problem

The far machine of podswarm sees the caller's directory live: records
with a version, a lazy validation, the frames of the view, a cache, an
upper layer and a write-back log that the home applies in order, with
conflict copies and held items. podssh `run HOST:DIR` and podrunner's job
workspaces are candidates. podswarm files the final ask after its M2,
when its four view rungs share one API; the issue states the shape now.

## Premise

- Read (2026-11-13): GitHub #114; podswarm spec, file 21, sections 6.4
  and 9; file 06, sections 5, 6, 9 and 10; file 22, section 5 (M2); file
  26, risk K-34 and ruling R-16.
- In podcrates now: no crate of a live view. `pod-enter` has a read-only
  FUSE server; `pod-link` carries streams with credit windows.
- It takes T-433 (`pod-fuse`) and T-434 (`pod-cas`).
- The name: crates.io answered 404 for `pod-view` on 2026-11-13 (T-438).
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone: podssh and podrunner are
  candidates only. It stays in M8 and waits until the podswarm session
  starts.

## Approach

A new crate `pod-view` with the interface of file 21, section 6.4:
`Index` (`open`, `record`, `apply`), the modules `frame` (a `u32` length,
a `u8` op with a zstd flag, varint fields; 1 MiB, 4 MiB after inflation)
and `writeback` (`Log`, `Op`, `Held`, `Conflict`), the trait `ViewRung`
and its public `conformance` suite, the clock offset of mtimes. No
transport. Fuzz targets of the frame codec and of the record decoder.

## Prove

```sh
cargo test -p pod-view --all-features
python3 -I scripts/check-crates-io-names.py
```

The tests (loopback, temporary directories, frames on an in-memory
pipe): a cut pipe during write-back applies each op once in `seq` order;
a home file changed after `base_ver` gives a conflict copy; a watcher
overflow makes the next `record` validate again; a far clock at plus and
minus 30 s; a held mass unlink; a refused `nid`, symlink write and write
of `.git/hooks/x`; the `conformance` suite passes a test rung and fails a
planted bad rung.

## Start condition

T-433 and T-434 are done. podswarm files the final ask after its M2. The
podswarm session starts, or a sibling asks for it (the owner's ruling
"podswarm", 2026-11-13).

# T-436: `pod-attest`: the check of an SEV-SNP report and the expected measurement of a guest set (GitHub #115)

**Source:** GitHub #115 (podswarm P-19).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** L
**Status:** open

## Problem

The shield `sealed` of podswarm sends no file or key to a guest before
the caller checked its SEV-SNP report against a measurement that the
caller computed. podvm can use the same check for confidential guests.

## Premise

- Read (2026-11-13): GitHub #115; podswarm spec, file 21, section 6.6;
  file 13, section 8; file 22, section 11 (M8).
- In podcrates now: `pod-guest` has the plan of a QEMU guest
  (`crates/pod-guest/src/plan.rs`); no crate checks an attestation or
  computes a launch measurement. T-180 (`pod-mask`) is confidential
  execution with no hardware support, not this.
- The name: crates.io answered 404 for `pod-attest` on 2026-11-13
  (T-438).
- Not measured: the `sev` crate with `crypto_nossl` on x86_64 musl (the
  spec lists it as a gap).
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone: podvm has no confidential guest
  and asked for no check. It stays in M8 and waits until the podswarm
  session starts.

## Approach

A new crate `pod-attest` with the interface of file 21, section 6.6:
`verify(Platform, report, certs, data, Policy)` and
`expected_measurement(GuestSet, vcpus)`, on the `sev` crate
(`default-features = false`, `snp`, `crypto_nossl`) or equal pure Rust
code, no OpenSSL. The ARK and ASK of each product are embedded; the
caller gives the VCEK and the CRL; the crate fetches nothing. The checks
in order, each refusal named by its field: `chain`, `signature`,
`measurement`, `report_data`, `policy`, `vmpl`, `tcb` (with the
component), `chip`. TDX later. The licence of the dependency tree goes
through `deny.toml`; the test vector is public with its source and
licence beside it. Fuzz targets of the report and certificate parsers.

## Prove

```sh
cargo test -p pod-attest --all-features
cargo deny --locked --all-features check licenses sources
python3 -I scripts/check-crates-io-names.py
```

The tests: a public vector passes; one flipped bit in each checked field
fails by that field; another `data` fails on `report_data`; a floor above
the reported TCB fails on `tcb` with the component; the golden
measurements for 1, 2, 4 and 16 vCPUs. The crate links static on x86_64
musl.

## Start condition

The podswarm session starts, or a sibling asks for it (the owner's ruling
"podswarm", 2026-11-13).

# T-437: `pod-ssh`: an SSH client library on `russh` (host key policy, auth chain, exec channel) (GitHub #112)

**Source:** GitHub #112 (podswarm P-13).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** L
**Status:** open

## Problem

The `ssh` road of podswarm runs the system `ssh`. A caller with no
OpenSSH client (Windows) needs an SSH client library: a host key policy
on the caller's `known_hosts`, an auth chain (agent, key files, a prompt)
and an exec channel with stdin, stdout, stderr and the exit status or
signal, over any byte stream. podssh has this code in `podssh-ssh`.

## Premise

- Read (2026-11-13): GitHub #112; podswarm spec, file 21, section 6.8;
  file 04; file 22, section 13 (M10).
- In podcrates now: the workspace has `russh` 0.65 (`ring`, `rsa`) in
  `Cargo.toml`; `crates/pod-devtunnel/src/ssh.rs` runs a client over a
  stream with the keys of a tunnel, the auth `none` and `direct-tcpip`.
  No `known_hosts`, no agent, no exec channel.
- T-041 (open) brings podssh's SSH test server into `pod-testkit`; the
  tests of this entry can use it.
- The name: crates.io answered 404 for `pod-ssh` on 2026-11-13 (T-438).
- Not read: `PodUtils/podssh:crates/podssh-ssh`.
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone: podssh keeps its own client, and
  the crate has no other consumer. It stays in M8 and waits until the
  podswarm session starts.

## Approach

A new crate `pod-ssh` cut from `podssh-ssh` on the workspace `russh`,
with the interface of file 21, section 6.8: `HostPolicy` (the files,
fixed fingerprints, a callback for an unknown key; a changed or revoked
key always fails), `Auth` (agent, key file, keyboard-interactive,
password, after `none`), `Prompt`, `connect` over a `pod_core::BoxedIo`,
`Client::exec`, `Exec::split`, `Ended::wait`. The crate reads no
`ssh_config` and no variable. `pod-devtunnel` can move onto it later.

## Prove

```sh
cargo test -p pod-ssh --all-features
python3 -I scripts/check-crates-io-names.py
```

The tests against an OpenSSH `sshd` on the loopback with keys made at
test time: a 1 GiB stream keeps its BLAKE3 hash; a half close reaches the
command; exit status 0, 7 and 255 and an exit signal pass; stderr has its
own stream; a changed host key fails by name; `No` for an unknown key
ends the connection; the auth order. The static probe builds on the 14
targets with Windows.

## Start condition

The podswarm session starts, or a sibling asks for it (the owner's ruling
"podswarm", 2026-11-13).

# T-438: The names `pod-proc`, `pod-tty`, `pod-fuse`, `pod-cas`, `pod-view`, `pod-attest` and `pod-ssh` on crates.io (GitHub #1)

**Source:** GitHub #1 (podswarm P-21).
**Category:** release
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podswarm asks the owner to reserve the names of its seven new crates at
0.0.0 with the trusted publisher of podcrates, so that its fallback code
uses the final names from the start. A name that is not free gets
another name from the owner.

## Premise

- Read (2026-11-13): the comment of podswarm on GitHub #1; podswarm spec,
  file 21, section 7 (ask P-21, milestone M0); file 26, ruling R-03.
- Measured: `https://crates.io/api/v1/crates/NAME` answered 404 ("does
  not exist") for each of the seven names on 2026-11-13.
- `docs/design.md`, section 10: the owner reserves a new name before its
  first publish; `pod-*` names are of podcrates only. T-387 is the same
  step for `pod-devtunnel`.

## Approach

When the owner rules R-03: the owner reserves each name; the session adds
the names to the list of GitHub #1 and to `docs/design.md`, section 4
(with the crate of each when it exists, else under "Names held"), so that
`scripts/check-crates-io-names.py` reads them.

## Prove

```sh
python3 -I scripts/check-crates-io-names.py
```

## Start condition

The owner answers R-03 and reserves the names.

## Correction

2026-11-13: crates.io answers each of the seven names at `0.0.0` with the
repository `https://github.com/PodUtils/podcrates` (created between 01:14
and 02:17 UTC). The owner's ruling "podswarm" settles R-03 (call C244).

## Done

2026-11-13. Commit `228ea87`: the seven names are in "Names held, with no
crate" of `docs/design.md`, section 4 (call C244). GitHub #1 lists them in
its section "Registered on 2026-11-13".
`python3 -I scripts/check-crates-io-names.py`: 94 names, 1 fault
(`pod-devtunnel`: missing; T-387); each of the seven gives `0.0.0` and
the repository of podcrates.

# T-449: `pod-job`: `LimitMode::Polled`, a limit that a keeper measures and enforces by a kill (GitHub #118)

**Source:** GitHub #118 (podswarm P-8).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

A keeper that sums the use of a tree once a second and kills the tree
above the limit is stronger than `reported` and weaker than `enforced`.
On a host with no delegated cgroup2 it is the only hold on memory. A
consumer must report it as one of the two wrong values today.

## Premise

- Read (2026-11-13): GitHub #118; podswarm spec, file 21, section 7 (ask
  P-8, milestone M0); file 12.
- In podcrates now: `LimitMode` in `crates/pod-job/src/capability.rs` has
  `Enforced`, `Reported` and `None` (kebab case); no crate of the
  workspace matches on it; podrunner reads it.
- The owner's ruling "podswarm" (2026-11-13, `docs/decisions.md`; call
  C245): this ask helps podswarm alone: podrunner reads `LimitMode` and
  has no keeper that polls. It stays in M8 and waits until the podswarm
  session starts.

## Approach

Add `LimitMode::Polled` (`polled`) between `Enforced` and `Reported`, with
its text ("measured by the supervisor at a fixed period; the tree is
killed above the limit; the use can pass the limit for up to one
period"). Generate the schema `unit-capability.v1` again with the
feature `schema`. Name the new value in the release notes.

## Prove

```sh
cargo test -p pod-job --all-features
```

The tests: `"polled"` decodes to `LimitMode::Polled` and encodes back;
the generated schema holds `polled` and the schema check passes.

## Start condition

The podswarm session starts, or a sibling asks for it (the owner's ruling
"podswarm", 2026-11-13).

# T-505: `pod-job`: the actor classes `agent` and `bot` in `job-offer.v1` (PodUtils/podrunner#80)

**Source:** PodUtils/podrunner#80 (COORD-020 of podrunner, for PodUtils/podrunner@T-106).
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

githome states the class of the actor of each job in
`trust_inputs.actor_class` of `job-offer.v1`: `agent` for a change that
an agent made, `bot` for the forge itself. `ActorClass` of `pod-job` has
`member`, `outside` and `unknown` only, so such an offer does not parse
and podrunner refuses it.

## Premise

- Read: PodUtils/podrunner#80 (2026-11-13); `crates/pod-job/src/offer.rs`,
  `src/schemas.rs`, `schemas/job-offer.v1.schema.json`.

## Approach

`ActorClass::{Agent, Bot}` (`agent`, `bot`), `outside` kept; the schema
written again; an example of each, and one with githome's word
`external`, which stays refused.

## Prove

```sh
cargo test -p pod-job --all-features
```

## Done

2026-11-13, commit `0ed9763`. `ActorClass` has `member`, `outside`,
`agent`, `bot` and `unknown`; the type's doc names each. The schema
`schemas/job-offer.v1.schema.json` lists the two words in the same
`enum` (a doc comment on a variant would make it a `oneOf`, so the
variants carry plain comments). New examples: `valid-agent-change.json`,
`valid-bot-push.json`, and `invalid-actor-external.json` (refused:
`unknown variant `external``). The test of the examples counts 14 valid
and 22 invalid; the README said 11 and 19, which was out of date, and
now says 14 and 22. `cargo test -p pod-job --all-features`: each passes.

# T-527: `pod-job`: the CPU time and the peak of resident memory of a job in `run-report.v1` (githome's G-06, #83)

**Source:** #83 (githome's comment of 2026-11-13 12:52, G-06); PodUtils/podrunner#86 (COORD-026 of podrunner, for its T-108).
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

githome reads `cpu_s` and `peak_rss_mib` of `run-report.v1` for the
record of a job and its cost view (`unknown` stays null, never 0). The
report of `pod-job` has `wall_s` only, and `deny_unknown_fields`, so a
report with the two fields does not parse, and podrunner cannot send
them.

## Premise

- Read: #83 (2026-11-13); `crates/pod-job/src/report.rs`,
  `schemas/run-report.v1.schema.json`, `src/schemas/rules.rs`.

## Approach

Two fields in `RunReport` and `PublicReport`, in the form of `Residual`
(a count or the word `unknown`, as PodUtils/podrunner#86 asks): `cpu_s`
(the CPU time of the processes of the unit, user and system, from its
start to its destroy, in seconds) and `peak_rss_mib` (their highest
resident memory, in MiB); absent when no unit ran. The schemas written again; an example of each
report with them.

## Prove

```sh
cargo test -p pod-job --all-features
```

## Done

2026-11-13, commit `4409dc1`. `RunReport::{cpu_s, peak_rss_mib}` and
`PublicReport::{cpu_s, peak_rss_mib}` (`Option<Residual>`: a count or
`unknown`; absent when no unit ran); `RunReport::public` copies them. The two schemas name them. The
fields of the public report are one list (`PUBLIC`) in the test that holds
the public report to no host detail: CPU time and memory are facts of the
job, not of the host. New examples `run-report/valid-usage.json` and
`run-report-public/valid-usage.json` (16 valid and 22 invalid in all).
`cargo test -p pod-job --all-features`: each passes. A struct literal of
`RunReport` or `PublicReport` in a consumer needs the two fields.

# T-553: `pod-job`: the container route `engine` and the need `container_engine`, for a container engine inside the unit (PodUtils/podrunner#91)

**Source:** PodUtils/podrunner#91 (COORD-031 of podrunner; PodUtils/podrunner@T-103, githome's G-09).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`services:`, `docker build`, Dockerfile actions and Docker-in-Docker need a container engine. podrunner runs one inside the unit (a guest of the `microvm` kind), with its socket inside the unit only. `ContainerRoute` has `none`, `hooks` and `unknown`: the capability record cannot say that the unit has its own engine, and an offer cannot ask for one.

## Premise

- Read: PodUtils/podrunner#91; `crates/pod-job/src/capability.rs` (`ContainerRoute`), `src/offer.rs` (`UnitNeed`), `src/schemas.rs` (the schemas generated from the types, and the examples).

## Approach

`ContainerRoute::Engine` (serde `engine`). `UnitNeed::container_engine: bool`, default false, so that placement sends such a job only to a kind with `engine`. The schemas `unit-capability.v1` and `job-offer.v1` are written again from the types. A valid example of each.

## Prove

```sh
cargo test -p pod-job --all-features
```

## Done

2026-11-14. `ContainerRoute::Engine` and `UnitNeed::container_engine`; `schemas/unit-capability.v1.schema.json` and `schemas/job-offer.v1.schema.json` written again; the examples `unit-capability/valid-engine.json` and `job-offer/valid-engine-need.json` (18 valid, 22 invalid). The plant `job-container-engine-dropped` (no variant `engine`) fails `each_example_passes_or_fails_for_its_reason` on `valid-engine.json`.

# T-564: `pod-actions-store`: the actions by tag, a sorted lock of commits and digests, a store of tarballs and a git forge (PodUtils/podrunner#94)

**Source:** PodUtils/podrunner#94 (COORD-034 of podrunner; PodUtils/podrunner@T-118, commit `241acb8`).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podrunner asks for a crate `pod-actions-store` from its code of the actions by tag. The lock file: each line is `OWNER/REPO@REF COMMIT sha256:HEX`, and the lines are sorted. `workflow_uses` collects each remote `uses:` of a `pod_actions_workflow::Workflow`. `resolve` follows each composite action until no new reference is left. The `Forge` trait has `resolve(repo, ref)` and `tar(repo, commit)`; the `Git` forge uses `ls-remote` with the peeled tag, a shallow fetch and `git archive`. `Mode` is `Online`, `Frozen` or `Offline`. The store keeps `OWNER_REPO/SHA.tar.gz`, and the digest covers the uncompressed tar, so the version of git or gzip does not change it. githome and the reusable workflows of podrunner's local mode (PodUtils/podrunner@T-131) need the same resolve and lock; PodUtils/podrunner@T-130 will add image tags to the same lock. podrunner keeps its copy until a tag of podcrates has the crate.

## Premise

- Read: PodUtils/podrunner#94; podrunner at `241acb8`: PodUtils/podrunner:crates/podrunner-local/src/lock.rs, src/store.rs, src/store/tests.rs, tests/store.rs, Cargo.toml, and `archive_name` of PodUtils/podrunner:crates/podrunner-broker-fake/src/actions.rs.
- The workspace has `flate2` (the Rust backend), `tar` (no default feature) and `sha2`; podrunner uses `ring` for the digest.
- `pod-actions-store` is not on crates.io (the crates.io API, 2026-11-14).

## Approach

Import the four files, then adapt them to the rules of `docs/design.md`, section 1: a typed `Error`, the scratch directory of `Git` and the `except` of `workflow_uses` as parameters, `sha2` for the digest (calls C320 to C324). Keep podrunner's names and its tests. Add a test of `Git` against a bare repository made in the test, the live test in `live.yml`, the crate in the static probe, and plants for the sort of the lock, the frozen mode that must not reach the forge, and the digest of the uncompressed tar.

## Prove

```sh
cargo test -p pod-actions-store --all-features
cargo test -p pod-actions-store --test store -- --ignored --nocapture
sh scripts/plant-each.sh actions-store-lock-unsorted actions-store-frozen-reaches-the-forge actions-store-digest-of-the-gzip actions-store-forge-commit-unchecked actions-store-git-tag-not-peeled
```

## Done

2026-11-14. The commits that name T-564: the import of the four files at `241acb8`, then the crate.

- `crates/pod-actions-store`: `lock::{Lock, Pin, HEADER, is_commit}` (`render_with`, `write_with` for the consumer's comment), `store::{Forge, Git, Mode, Resolved, Store, resolve, workflow_uses, digest, archive_name}`, `Error` and `LineFault` (calls C320 to C324). The digest is `sha2`; `flate2` and `tar` are the workspace's; `Cargo.lock` takes no new crate. The static probe calls `workflow_uses`, `digest` and a lock read back.
- `cargo test -p pod-actions-store --all-features`: 13 unit tests (podrunner's nine, each with its name, and `a_lock_file_is_written_whole_and_its_errors_name_the_file`, `frozen_asks_the_forge_nothing_for_a_reference_not_in_the_lock`, `the_digest_is_of_the_uncompressed_tar`, `a_forge_that_gives_no_commit_id_is_refused`), 3 tests of `Git` against a bare repository made in the test (`tests/git.rs`), 1 doc test; passed. The live test `tests/store.rs` passed here (`actions/upload-pages-artifact@v3` and `actions/upload-artifact@v4`), and runs in the job `live` of `live.yml`.
- Plants, each caught by hand: `actions-store-lock-unsorted` (`sorted: `), `actions-store-frozen-reaches-the-forge` (`frozen reached the forge`), `actions-store-digest-of-the-gzip` and `actions-store-forge-commit-unchecked` (their tests fail), `actions-store-git-tag-not-peeled` (`an annotated tag gives its commit`).
- clippy and rustfmt are clean; `check-windows.sh` and `check-macos.sh`: 0 faults; `check-probe.py`, `check-publish-order.py`, `check-design-paths.py`, `check-workflows.py`, `check-sources.py pod-actions-store` (4 files, 0 changes) agree.
- Next: the owner reserves `pod-actions-store` on crates.io (`check-crates-io-names.py`: 95 names, 1 fault: `pod-actions-store` missing); a release by a git tag does not need it. podrunner takes the crate at the next tag.

# T-565: `pod-actions-results`: the ArtifactService of the results API and its blob routes, one store for each run (PodUtils/podrunner#95)

**Source:** PodUtils/podrunner#95 (COORD-035 of podrunner; PodUtils/podrunner@T-119).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podrunner asks for a crate `pod-actions-results` from crates/podrunner-broker-fake/src/artifacts.rs of PodUtils/podrunner@T-119 (commit `0ff670d`; 0BSD). githome and a forge mode need the same service; the cache service of PodUtils/podrunner@T-120 is the next part of the same API. The ask:

- Serve the twirp JSON routes of `github.actions.results.api.v1.ArtifactService`: `CreateArtifact`, `FinalizeArtifact`, `ListArtifacts`, `GetSignedArtifactURL` and `DeleteArtifact`.
- Serve the block blob calls of the signed URLs: a whole PUT, `comp=block` and `comp=blocklist`.
- One store serves each run. Each URL carries a random signature. A name is unique in a run. The finalize checks the size and the SHA-256. A run has a limit of bytes.

The measured facts of the ask: `actions/download-artifact@v4` refuses a `google.protobuf.StringValue` that is not a plain string in the JSON; the client reads its run and job ids from the `Actions.Results:RUN:JOB` scope of `ACTIONS_RUNTIME_TOKEN`; runner v2.338.2 sets `ACTIONS_RESULTS_URL` from `ResultsServiceUrl` in the data of the `SystemVssConnection` endpoint. podrunner keeps its code until a tag of podcrates has the crate; nothing is blocked.

## Premise

- Read (2026-11-14): PodUtils/podrunner#95; podrunner at `0ff670d`: crates/podrunner-broker-fake/src/artifacts.rs, src/artifacts/tests.rs (5 tests), src/lib.rs (the broker's `serve`, which gives each request to `ArtifactStore::route` before its own routes), src/message.rs (the job token with `Actions.Results:1:2`, and `ResultsServiceUrl`), its Cargo.toml, and PodUtils/podrunner@T-119.
- The source checks a name at `CreateArtifact` only: `FinalizeArtifact`, `GetSignedArtifactURL` and `DeleteArtifact` join any name to the directory of the store. It reads `/dev/urandom` and keeps a signature of zeros when the read fails. It compares a signature with `!=`. It reads a whole blob into memory at the block list, at the finalize and at the download.
- Measured: `https://crates.io/api/v1/crates/pod-actions-results` answered 404 on 2026-11-14: the name is not reserved.
- Not measured here: a run of the v4 actions against the crate (podrunner's parity row `07-artifacts.yml` does it on the adoption).

## Approach

A new crate with no HTTP server: `ArtifactStore::answer(method, path, body, base)` gives a typed `Answer` (the zip of a download as an open file), and `route` keeps podrunner's form (call C325). The layout `DIR/NAME/` stays; the upload moves into the directory of its name, and each call checks its name (C326). The signature comes from `pod_core::entropy` and is compared in constant time (C327). The defects of the wire are fixed, each with a test (C328). `token::backend_ids` and `results_scope` hold the scope of the runtime token (C329). The README holds the facts of the wire. The name on crates.io is an action of the owner (`docs/design.md`, section 10).

## Prove

```sh
cargo test -p pod-actions-results --all-features
cargo clippy -p pod-actions-results --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh results-sha256-unchecked results-no-limit results-sig-length-only results-digest-wrapped results-name-escapes
python3 -I scripts/check-probe.py --no-tree
python3 -I scripts/check-publish-order.py
python3 -I scripts/check-design-paths.py
```

## Done

2026-11-14. The import commit (podrunner at `0ff670d`, the blobs of `SOURCES`) and the commit `pod-actions-results: the ArtifactService of the results API and its blob routes, one store for each run`. `ArtifactStore` (`new`, `with_entropy`, `answer`, `route`, `list`, `dir`, `used`), `Answer` and `Payload`, `SERVICE`, `BLOBS`, `LIMIT`, `token::{backend_ids, results_scope}` (calls C325 to C329). `cargo test -p pod-actions-results --all-features`: 5 tests of podrunner with their names, 14 tests of the public API. Each plant fails its test: `results-sha256-unchecked` (`a_wrong_digest_or_size_fails_the_finalize`), `results-no-limit` (`an_upload_needs_its_signature_and_the_run_has_a_limit`), `results-sig-length-only` (`the_signature_is_compared_in_full`), `results-digest-wrapped` ("a wrapper is a plain string"), `results-name-escapes` (`a_name_outside_the_store_is_refused`); `sh scripts/plant-each.sh --apply`: 0 stale. clippy of the crate and `cargo fmt --all --check`: clean. `scripts/check-probe.py --no-tree`: 39 crates, 0 faults; `scripts/check-publish-order.py`: 41 crates, no cycle; `scripts/check-design-paths.py`: ok; `scripts/check-size.py`: 0 faults; `scripts/check-sources.py pod-actions-results`: 0 changes at `8088f68` (the file differs from `0ff670d` only in the visibility of its helpers); `scripts/agent/check-windows.sh` and `scripts/agent/check-macos.sh`: 0 faults each. `scripts/check-crates-io-names.py`: 95 names, 1 fault, `pod-actions-results` missing: the owner reserves it (TODO/PROGRESS.md, "Owner actions").

# T-566: `pod-actions-results`: a fuzz target of the input of a stranger

**Source:** T-565 (a finding of its work).
**Category:** chore
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod-actions-results` reads input of the client of a run: the query of a signed URL, the XML of a block list, the JSON bodies of the twirp calls and the claims of `ACTIONS_RUNTIME_TOKEN`. No fuzz target reads them; the other actions crates have one (`fuzz/src/targets/actions.rs`).

## Premise

- Read: the report of T-565; `crates/pod-actions-results/src/wire.rs`, `src/token.rs`, `src/blob.rs`.

## Approach

A feature `fuzzing` that gives `query`, `block_list` and `backend_ids`, and a target that feeds them bytes and runs one `ArtifactStore::answer` over a scratch store. List it in `fuzz/README.md` and in the seeds test; the feature goes in ALLOWED of `scripts/check-probe.py`.

## Prove

```sh
cargo test --manifest-path fuzz/Cargo.toml --lib
```

## Done

2026-11-14. The commit that names T-566. The feature `fuzzing` of `pod-actions-results` gives `fuzzing::{query, block_list, range}` (call C432), and it is in ALLOWED of `scripts/check-probe.py`. The target `actions_results` (`fuzz/src/targets/results.rs`, `fuzz/fuzz_targets/actions_results.rs`) reads the four parsers, then a script of up to 24 requests to an `ArtifactStore` and a `CacheStore` with a fixed random source in a scratch directory (call C433). Its 4 seeds (`fuzz/seeds/actions_results/`): an artifact in blocks with each call, a cache entry with three ranges, names that are paths with other refusals, and a runtime token with a block list. `fuzz/README.md` lists it; the seeds test (`each_target_has_a_binary_and_seeds`) and `each_target_survives_mutations` take it from `TARGETS`. `cargo test --manifest-path fuzz/Cargo.toml --lib`: 13 passed, 4 ignored; clippy of the fuzz library with `-D warnings`: clean. Plants, each caught by hand on the mutations of the seeds: `fuzz-results-range-past-end` and `fuzz-results-download-past-end` (`12 bytes at 0 of 11`: the seeds reach the download past the signature and the finalize).

# T-587: `pod-actions-store`: podrunner's additions since the import (image lines of the lock, checkouts, `HEAD`, images by tag) (PodUtils/podrunner#99)

**Source:** PodUtils/podrunner#99 (COORD-039 of podrunner; PodUtils/podrunner@T-130, PodUtils/podrunner@T-133).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`pod-actions-store` is the copy of podrunner's code at `241acb8` (T-564). podrunner added code since then, so it cannot take the crate yet: image lines in the lock (`docker://NAME:TAG sha256:HEX`, `Lock::images`), a checkout of another repository pinned and kept as an action with no action file (`checkout_target`, `workflow_trees`, `add_trees`), the resolve of `REF` = `HEAD` in `Git` (`git ls-remote URL HEAD`), and the images of a workflow by tag with their resolve against the lock (`images.rs`, `ImageSource`, `by_tag`).

## Premise

- Read: PodUtils/podrunner#99; on podrunner's main: PodUtils/podrunner:crates/podrunner-local/src/lock.rs, src/store.rs, src/images.rs and their tests; T-564 and calls C320 to C324.

## Approach

Import the changes of the three files at podrunner's commit (`scripts/check-sources.py`), with the rules of the crate (a typed `Error`, no network in a unit test). `images` is its own module. Keep podrunner's names and tests. Tests and a plant for each addition.

## Prove

```sh
cargo test -p pod-actions-store --all-features
```

## Done

2026-11-14. The commit that names T-587: podrunner's additions at `872b43f` (`SOURCES`: 6 files, 0 changes).

- `crates/pod-actions-store`: `Lock::images` and the lines `docker://NAME:TAG sha256:HEX`; `store::{checkout_target, workflow_trees, add_trees}`; `HEAD` in `Git::resolve`; the module `images` (`ImageSource`, `by_tag`, `workflow_images`, `resolve`); `Error::{Checkout, Tree, ImageExpression, Registry, ImageMoved, ImageNotLocked}`, `CheckoutFault`, `LineFault::ImageForm` (calls C376 to C378). `images::PodvmPull` stays in podrunner. A lock line of an image must be in the form of `by_tag`, and a digest of a source must be `sha256:HEX` (C378). The static probe calls `workflow_images` and reads back a lock with an image line.
- `cargo test -p pod-actions-store --all-features`: 18 unit tests (podrunner's 3 new tests with their names: `a_checkout_of_another_repository_is_a_tree_to_pin`, `the_images_of_a_workflow_that_a_tag_names`, `a_tag_is_pinned_by_the_lock_and_a_moved_tag_fails_by_name`; and `each_fault_of_a_checkout_is_typed_and_a_tree_keeps_the_rules_of_the_lock`, `an_image_is_named_by_tag_and_the_lock_reads_its_pins_back`), 4 tests of `Git` (`git_resolves_head_to_the_default_branch` is new), 1 doc test; passed.
- Plants, each caught by hand: `actions-store-lock-images-dropped` (`an image line: `), `actions-store-checkout-expression-taken` (`Expression`), `actions-store-git-head-unresolved` (`HEAD is the default branch`), `actions-store-image-moved-taken` (`a moved tag fails`), `actions-store-image-digest-unchecked` (`no digest is refused`). The patch of `actions-store-lock-unsorted` is made again for the new `render_with`; it is caught (`sorted: `). `sh scripts/plant-each.sh --apply`: 0 stale.
- clippy of the crate and of `static-probe`, rustfmt and `cargo doc` with `-D warnings`: clean; `check-size.py`: 0 faults; `check-probe.py`: 40 crates, 0 faults; `check-design-paths.py`: ok; `check-sources.py pod-actions-store`: 6 files, 0 changes at `872b43f`.

# T-588: `pod-actions-results`: the CacheService and the replacement of an artifact on a rerun (PodUtils/podrunner#99)

**Source:** PodUtils/podrunner#99 (COORD-039 of podrunner; PodUtils/podrunner@T-120, PodUtils/podrunner@T-125, PodUtils/podrunner@T-135).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`pod-actions-results` is the copy of podrunner's code at `0ff670d` (T-565). podrunner added since then: the CacheService (v2) of its fake broker, with the scopes of a ref (`with_scopes`), a random entry id, `Range` downloads and eviction at the limit (`cache.rs`); and `ArtifactStore::replacing`, so that a rerun replaces an artifact of the same name. A measured fact: `actions/download-artifact@v4` takes the digest as a plain string.

## Premise

- Read: PodUtils/podrunner#99; on podrunner's main: PodUtils/podrunner:crates/podrunner-broker-fake/src/cache.rs, src/artifacts.rs and their tests; T-565 and calls C325 to C329.

## Approach

Import `cache.rs` as a module of the crate and `replacing` into `ArtifactStore`, with the rules of the crate. Keep the digest a plain string in `wire::Answer` (the plant `results-digest-wrapped` holds it). Tests and a plant for each addition.

## Prove

```sh
cargo test -p pod-actions-results --all-features
```

## Done

2026-11-14. The commit that names T-588: podrunner's additions at `872b43f` (`SOURCES`: 4 files, 0 changes).

- `crates/pod-actions-results`: `ArtifactStore::replacing`; the module `cache` with `CacheStore` (`new`, `with_entropy`, `with_scopes`, `answer`, `route`, `entries`, `dir`), `cache::{SERVICE, BLOBS, LIMIT, Routed}`; the field `Answer::headers`, and `Payload::File` at the first byte to send (calls C379 to C382). The digest of `ListArtifacts` stays a plain string (`results-digest-wrapped` is caught). The fixes against the source: a signature of the `Entropy` compared in constant time, the limits of a block id, the reads in parts, the limit over the uploads that are not finalized, a decimal random entry id, an order of the entries with no tie, the digest of `[scope, key, version]` as JSON, a record only in its own directory (C380 to C382). The static probe calls `CreateCacheEntry`.
- `cargo test -p pod-actions-results --all-features`: 11 unit tests (the 5 tests of the artifacts and the 6 tests of the cache of podrunner, each with its name; the two sleeps of 1.1 s are gone), 15 tests of `tests/store.rs` (`a_rerun_replaces_an_artifact_of_the_same_name` is new), 6 tests of `tests/cache.rs` (new); passed.
- Plants, each caught by hand: `results-replace-ignored` (`already_exists`), `results-cache-scope-ignored`, `results-cache-range-whole` and `results-cache-no-eviction` (their tests of podrunner fail), `results-cache-entry-id-fixed` (`two runs over one store give two ids`), `results-cache-no-limit` (`the blocks of an upload hold the limit`), `results-cache-names-joined` (`the key and the version are not joined`), `results-cache-record-anywhere` (`the copy names another directory`); `results-digest-wrapped` and `results-sig-length-only` are still caught. `sh scripts/plant-each.sh --apply`: 0 stale.
- clippy of the crate and of `static-probe`, rustfmt and `cargo doc` with `-D warnings`: clean; `check-size.py`: 0 faults; `check-sources.py pod-actions-results`: 4 files, 0 changes at `872b43f`. T-566 (the fuzz target of the crate) is open: no fuzz target to change.

# T-600: `pod-actions-results`: an upload directory of a crashed run stays under `.pending` of the cache

**Source:** T-588 (a finding of its work).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The cache store of `pod-actions-results` stays across runs. Each upload that is not finalized has a directory `DIR/.pending/RANDOM/` with its blocks and its blob. A run that crashes, or a client that never finalizes, leaves that directory, and no later store removes it: the disk use grows with no bound. A store cannot remove each directory of `.pending` when it opens, because two stores (two runs) can share one directory, and the other store can have an upload in progress.

## Premise

- Read: `crates/pod-actions-results/src/cache.rs`, `src/cache/service.rs`, `src/cache/blob.rs` after T-588.
- Not measured: how long a real upload of `actions/cache@v4` takes; a large cache of 10 GB in blocks of 8 MiB takes minutes, not hours.

## Approach

`CacheStore::sweep(now)` removes each directory of `.pending` that the store does not hold and whose newest time of change (the directory, its `blocks` and its `blob`) is older than `PENDING_AGE` (one day) before `now`. `CacheStore::new` and `with_entropy` call it with the time of the system. A test gives `sweep` a time in the future, and, on Unix, sets the time of a directory back to prove the sweep of `new`. A plant takes the age away.

## Prove

```sh
cargo test -p pod-actions-results --all-features --test cache
sh scripts/plant-each.sh results-cache-pending-kept
```

## Done

2026-11-14. The commit that names T-600. `cache::PENDING_AGE` (one day) and `CacheStore::sweep(now)`: it removes each upload of `DIR/.pending/` that the store does not hold and whose directory, `blocks` and `blob` did not change for `PENDING_AGE`; `new` and `with_entropy` call it with the time of the system (call C431). `cargo test -p pod-actions-results --all-features`: 11 unit tests, 15 tests of `tests/store.rs`, 8 tests of `tests/cache.rs` (`an_upload_that_no_run_finalizes_goes_after_a_day` and, on Unix, `a_new_store_removes_the_stale_uploads_of_a_crashed_run` are new); passed. The plant `results-cache-pending-kept` is caught by hand (`a stale upload is removed`); `sh scripts/plant-each.sh --apply`: 0 stale. clippy of the crate, rustfmt and `cargo doc` with `-D warnings`: clean.

# T-572: `pod-actions-workflow`: the filters of `on:` (types, branches, tags, paths and their -ignore forms) (PodUtils/podrunner#97)

**Source:** PodUtils/podrunner#97 (COORD-037 of podrunner).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podrunner runs each workflow of a directory whose `on:` takes an event, as GitHub does (PodUtils/podrunner@T-125). `pod-actions-workflow` keeps `on:` as a `Node`, and `Workflow::events()` gives only the names of the events. podrunner asks for a function that tells whether a workflow takes an event, with the rules of GitHub's "Workflow syntax": `types`, `branches`, `branches-ignore`, `tags`, `tags-ignore`, `paths`, `paths-ignore`; the patterns `*`, `**`, `?`, `+`, `[]` and `!`, in order; a filter with its `-ignore` form refused; a push with only tags filters does not run for a branch, and the reverse; `paths` after `branches`. githome needs the same decision for its own events.

## Premise

- Read: PodUtils/podrunner#97; `crates/pod-actions-workflow/src/lib.rs`, `src/model.rs`, `src/read.rs`, `src/error.rs`, `src/data.rs`; `docs/design.md`, section 1 and the row of the crate.
- The rules come from GitHub's documents "Workflow syntax for GitHub Actions" (`on.<event>.types`, `on.<push|pull_request>.<branches|tags|paths>`, "Filter pattern cheat sheet") and "Events that trigger workflows" (the default types of `pull_request`). No run against GitHub here.

## Approach

A module `on` with `Trigger` (podrunner's fields), `On`, `Event` and `Filter`, and a module `pattern` with `Pattern` (a compiler of the patterns and a matcher of patterns times length). `Workflow::takes` and `Workflow::triggers`. Three typed errors: `FilterWithIgnore`, `OnlyNegated`, `BadPattern`. Record the calls C340 to C344. Tests with the examples of the documents for each filter; plants for the order of `!`, a `*` that crosses `/`, the tags-only rule and a filter with its `-ignore` form. The static probe and the fuzz target `actions_workflow` call the filters.

## Prove

```sh
cargo test -p pod-actions-workflow --all-features
sh scripts/plant-each.sh actions-workflow-bang-order-ignored actions-workflow-star-crosses-slash actions-workflow-tags-only-takes-branches actions-workflow-filter-with-ignore-taken
cargo test --manifest-path fuzz/Cargo.toml --lib
```

## Done

2026-11-14. The commit `ace4fbd` (`pod-actions-workflow: the filters of on: and Workflow::takes (T-572)`).

- `crates/pod-actions-workflow`: `Trigger` (`event`, `action`, `git_ref`, `paths`; `Trigger::new`), `Workflow::takes(&Trigger) -> Result<bool, Error>`, `Workflow::triggers() -> Result<On, Error>`, `On` (`read`, `takes`), `Event` (`takes`), `Filter` (`matches`, `takes`), `Pattern` (`parse`, `matches`), `DEFAULT_PR_TYPES`; `ErrorKind::{FilterWithIgnore, OnlyNegated, BadPattern}` (calls C340 to C344). The static probe decides one push; the fuzz target `actions_workflow` reads the filters of each file that parses.
- `cargo test -p pod-actions-workflow --all-features`: 54 passed (9 new in `tests/on.rs` with the examples of the documents, 3 new unit tests of the patterns). `cargo test --manifest-path fuzz/Cargo.toml --lib`: 13 passed.
- Plants, each caught by hand: `actions-workflow-bang-order-ignored` (`a_later_bang_removes_a_match_and_a_later_pattern_adds_it_again`), `actions-workflow-star-crosses-slash` (`must not match a/b`), `actions-workflow-tags-only-takes-branches` (`a_filter_of_one_kind_of_ref_stops_the_other_kind`), `actions-workflow-filter-with-ignore-taken` (`a_filter_with_its_ignore_form_is_refused`); `sh scripts/plant-each.sh --apply`: 0 stale.
- `cargo fmt --all --check`, clippy of the crate, of `static-probe` and of the fuzz library, and `cargo doc` of the crate with `-D warnings`: clean. `scripts/check-size.py`: 0 faults; `scripts/check-probe.py --no-tree`: 40 crates, 0 faults; `scripts/check-design-paths.py`: ok; `scripts/agent/check-windows.sh`: 0 faults.
- Next: podrunner takes `Workflow::takes` at the next tag (PodUtils/podrunner@T-125).

# T-577: `pod-actions-workflow`: the `workflows` filter of `workflow_run`

**Source:** T-572 (a finding of its work).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`Workflow::takes` (T-572) does not read `on.workflow_run.workflows`: `Trigger` has no field for the name of the workflow that ran. A `workflow_run` workflow thus runs after each workflow, not only after the ones that it names.

## Premise

- Read: `crates/pod-actions-workflow/src/on.rs`; GitHub's "Events that trigger workflows" (`workflow_run`: `workflows`, `types`, `branches`, `branches-ignore`).

## Approach

Add `Trigger::workflow: Option<&str>` and `Event::workflows`. A name matches whole, with case; `None` passes. `branches` applies to the head branch of the run that ended, as `git_ref` gives it. A test and the plant `actions-workflow-workflows-ignored`; call C350.

## Prove

```sh
cargo test -p pod-actions-workflow --test on
sh scripts/plant-each.sh actions-workflow-workflows-ignored
```

## Done

2026-11-14. The commit `1018c9a` (`pod-actions-workflow: the workflows filter of workflow_run (T-577)`). `Trigger::workflow` and `Event::workflows` (call C350). `cargo test -p pod-actions-workflow --all-features`: 55 passed (the new test `workflow_run_takes_the_workflows_that_it_names`). The plant `actions-workflow-workflows-ignored` fails that test, by hand. clippy of the crate and of the fuzz library, `cargo doc` of the crate with `-D warnings` and `cargo fmt --all --check`: clean.

# T-576: `pod-actions-workflow`: the calls of reusable workflows in `Run` (inputs, secrets, outputs, limits) (PodUtils/podrunner#98)

**Source:** PodUtils/podrunner#98 (COORD-038 of podrunner).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** L
**Status:** done

## Problem

podrunner runs a job that calls a workflow (`jobs.<id>.uses: ./.github/workflows/x.yml` or `OWNER/REPO/.github/workflows/x.yml@REF`, PodUtils/podrunner@T-131, blocked on this entry). `pod-actions-workflow` names the call (`Job::uses`, `Job::with`, `Job::secrets`) but does not expand it. podrunner asks for the expansion in `Run`, as GitHub does it ("Reusing workflows"): the caller gives the text of each called workflow; each called job becomes a job of the run (`CALLER/CALLEE`, named `CALLER / CALLEE`); `with:` is checked against `on.workflow_call.inputs`; `secrets:` or `secrets: inherit` give the names of the secrets; `on.workflow_call.outputs` become `needs.<caller>.outputs`; the caller ends with the result of GitHub; GitHub's limits on nesting and on the count of called workflows are refused by name. githome runs the same calls.

## Premise

- Read: PodUtils/podrunner#98; `crates/pod-actions-workflow/src/expand.rs`, `src/run.rs`, `src/graph.rs`, `src/model.rs`, `tests/expand.rs`.
- The rules come from GitHub's "Reusing workflows" (the examples of inputs and secrets, of a matrix, of outputs, of nested calls; the limits) and "Contexts" (`inputs`, `secrets`, `jobs` of `on.workflow_call.outputs`). No run against GitHub here.

## Approach

`src/call.rs`: the trait `Called`, `CallLimits`, `Secrets`, `Call`, and the interface of `on.workflow_call` with its checks. `Run` keeps one scope for each workflow of the run (the top one and each call) and one node for each job; `expand` of a caller with a source reads, checks and adds the called jobs; the end of the last called job ends the caller. Move the concrete jobs to `src/instance.rs` to keep each file under 500 lines. Calls C351 to C356. Tests with the examples of the documents; plants for the inputs not checked, `secrets: inherit` given with no `secrets:`, the levels not bounded and the outputs dropped. The static probe and the fuzz target run a call.

## Prove

```sh
cargo test -p pod-actions-workflow --all-features
sh scripts/plant-each.sh actions-workflow-call-inputs-unchecked actions-workflow-call-inherits-unasked actions-workflow-call-levels-unbounded actions-workflow-call-outputs-dropped
cargo test --manifest-path fuzz/Cargo.toml --lib
```

## Done

2026-11-14. The commit `406750a` (`pod-actions-workflow: the calls of reusable workflows in Run (T-576)`).

- `crates/pod-actions-workflow`: the trait `Called` (`text(uses, from)`), `Run::with_called`, `Outcome::Called(Vec<Call>)`, `Call` (`job`, `name`, `uses`, `matrix`, `inputs`, `secrets`, `jobs`), `Secrets` (`Run`, `Passed { from, items }`, `names`), `CallLimits` in `Base::calls`, `plan_with`, `Instance::{inputs, secrets}`; `ErrorKind::{CallText, InCalled, CallLimit, Input, Secret}` (calls C351 to C356). New files `src/call.rs` (316 lines) and `src/instance.rs` (164 lines); `src/expand.rs` has 449 lines.
- `cargo test -p pod-actions-workflow --all-features`: 65 passed (10 new in `tests/call.rs`). `cargo test --manifest-path fuzz/Cargo.toml --lib`: 13 passed; the fuzz target `actions_workflow` runs `plan_with` with a source that gives the input again. The static probe runs one call.
- Plants, each caught by hand: `actions-workflow-call-inputs-unchecked` (`with_is_checked_against_the_inputs_of_the_called_workflow`), `actions-workflow-call-inherits-unasked` (`secrets_are_passed_by_name_inherited_only_when_asked_and_checked`), `actions-workflow-call-levels-unbounded` (`the limit of levels stops the loop`), `actions-workflow-call-outputs-dropped` (`the_outputs_of_the_called_workflow_are_needs_of_the_jobs_after_the_call`); `sh scripts/plant-each.sh --apply`: 0 stale.
- `cargo fmt --all --check`, clippy of the crate, of `static-probe` and of the fuzz library, `cargo doc` of the crate with `-D warnings`: clean. `scripts/check-size.py`: 0 faults; `scripts/check-probe.py --no-tree`: 40 crates, 0 faults; `scripts/check-design-paths.py`: ok; `scripts/agent/check-windows.sh`: 0 faults.
- Next: podrunner takes the expansion at the next tag (PodUtils/podrunner@T-131).

# T-578: `pod-actions-workflow`: a check of the keys and the filters of `on:`, as GitHub refuses a file

**Source:** T-572 (a finding of its work; call C340).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`Workflow::parse` does not read the filters of `on:` (call C340). A file that GitHub refuses still parses: `branches` with `branches-ignore`, `tags` on `pull_request`, or a key that its event does not take. Only `Workflow::takes` and `Workflow::triggers` find the first two faults, and nothing refuses a key that is not valid for its event.

## Premise

- Read: the report of T-572; calls C340 to C344; the file src/on.rs of the crate (T-572).

## Approach

Keep `parse` as it is, so that podrunner's local runs do not change. Add `Workflow::check() -> Vec<Problem>` (or a result with each fault): the keys that each event takes (the GitHub docs, "Events that trigger workflows"), and `triggers()` read once. podrunner and githome call it where they want GitHub's refusal. Tests with the examples of the docs, and a plant.

## Prove

```sh
cargo test -p pod-actions-workflow --all-features
```

## Done

2026-11-14, commit a8e299b. `Workflow::check() -> Vec<Error>` gives each
fault of `on:` that GitHub refuses, all of them in the order of the file:
an event that GitHub does not know (`ErrorKind::UnknownEvent`), a key
that its event does not take (`ErrorKind::KeyNotTaken`, as `tags` on
`pull_request`), a filter beside its `-ignore` form, a filter of `!`
patterns only, a bad pattern, a value of another kind, and a `schedule`
that is not a list of `cron` entries. `event_keys(event)` gives the keys
of each event, from "Events that trigger workflows" and "Workflow syntax"
of github/docs (call C360). `parse`, `triggers` and `takes` do not change.
`tests/check.rs`, 6 tests: each of the 64 examples of `on:` of the two
documents passes; a key that its event does not take on 8 events; a filter
with its `-ignore` form on 5 events; an unknown event in the three forms
of `on:`; `schedule`; six faults of one file in their order, with their
paths. `cargo test -p pod-actions-workflow --all-features`: 71 passed.
The plant `actions-workflow-check-pr-takes-tags` (`pull_request` takes
`tags`) fails 3 tests of `tests/check.rs`, with the one of its `EXPECT`
(checked by hand). `cargo clippy -p pod-actions-workflow --all-targets
--all-features -- -D warnings` and its `cargo doc` with `-D warnings`:
clean.

# T-613: `pod-actions-store` and `pod-actions-results`: podrunner's changes after `872b43f` (T-139, T-149, T-154 of podrunner)

**Source:** T-608 (a finding of its work).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`scripts/check-sources.py` reports 3 changes of `pod-actions-store` and 1 of `pod-actions-results` against podrunner at `872b43f`: podrunner's `de6850e` (PodUtils/podrunner@T-139, `--local-repository`), `afa619d` (PodUtils/podrunner@T-154, the fetch through one egress grant) and `9dbefd1` (PodUtils/podrunner@T-149, `--web`) changed the files of the two crates after the pin. podrunner keeps its copy until it takes the crates, so each change that it needs must be in the crates first.

## Premise

- Read: the three commits of podrunner (a local clone); PodUtils/podrunner:crates/podrunner-local/src/store.rs, src/store/tests.rs, tests/store.rs, src/localrepo.rs, src/fetch.rs and PodUtils/podrunner:crates/podrunner-broker-fake/src/artifacts.rs at `9dbefd1`.

## Approach

Port each change that a consumer of the crate needs, with its test and a plant; for each other change, write the reason. Move the pins and the blob ids, and run `check-sources.py` on both crates until each reports 0.

## Prove

```sh
cargo test -p pod-actions-store -p pod-actions-results --all-features
python3 -I scripts/check-sources.py pod-actions-store pod-actions-results
```

## Correction

2026-11-15: `nightly.yml` run 43699451813 at `98017c3`: the test `the_git_command_takes_the_proxy_of_the_grant_and_https_only` fails on both Windows jobs. Windows keeps the case of the first removed spelling (`https_proxy`), and the test reads `HTTPS_PROXY`. The code is correct. T-679 has the fix of the test.

## Done

2026-11-14, commits 0457efc (`pod-actions-store`) and 87daa5a
(`pod-actions-results`); calls C462 and C463. Each change of podrunner is
one that it needs, and is ported:

- `de6850e` (PodUtils/podrunner@T-139): `Forge::is_local(key)`, default
  `false`; a local reference goes to the store and never to the lock, in
  each mode, and a remote action that it names keeps the rules of the
  lock. Test `a_local_reference_goes_to_the_store_and_not_to_the_lock`.
- `afa619d` (PodUtils/podrunner@T-154): `Git::proxy` and `Git::command`:
  the protocol of the base only (`file` for a base with no scheme), no
  submodule, and with a proxy only that proxy. Test
  `the_git_command_takes_the_proxy_of_the_grant_and_https_only`
  (podrunner's, with a `file://` case). Not ported: its `fetch.rs` (the
  relay of an egress grant) and the live test through it, which are
  podrunner's egress module.
- `9dbefd1` (PodUtils/podrunner@T-149): `ArtifactStore::zip_of(name)`,
  with the check of a name of the store; an artifact with no record gives
  none. Test `the_zip_of_a_finalized_artifact_and_of_nothing_else`.

`cargo test -p pod-actions-store --all-features`: 20 unit tests, 4 tests
of git, 1 doc test. `cargo test -p pod-actions-results --all-features`:
12 unit tests, 8 tests of the cache, 15 of the store. Plants, each caught
by hand: `actions-store-local-reference-locked`,
`actions-store-git-any-protocol`, `actions-results-zip-of-a-half-artifact`;
`plant-each.sh --apply`: 0 stale. clippy, rustfmt and `cargo doc` with
`-D warnings` are clean; `check-windows.sh` and `check-macos.sh`: 0
faults. The pins move to podrunner `9dbefd1`; `check-sources.py`:
`pod-actions-store` 6 files, `pod-actions-results` 4 files, 0 changes
each, through the mirror and with a clone.

# T-692: `pod-lab`: the hostile host classes as shared profiles, `podlab check` and `podlab run` (PodUtils/podrunner#180)

**Source:** PodUtils/podrunner#180 (COORD-061 of podrunner); PodUtils/podvm#424 (COORD-140 of podvm, its answer; PodUtils/podvm@T-1916).
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** L
**Status:** partial

## Problem

The first user runs of podrunner `v0.1.0-beta.6` found about 30 defects that CI did not find (podrunner #153, #155 to #178): most come from a host class that the runners of GitHub do not have, as they allow each operation. podrunner asks for a crate `pod-lab` and a static CLI `podlab`: the profiles as data, `podlab check PROFILE` (the profile holds, proved with the rows of `pod-hostprobe`, so a lab that allows what it should refuse fails its own check), `podlab run PROFILE -- CMD` (the exit code and the output of CMD in the lab), and a step of GitHub Actions that brings up a profile on a runner. The profiles of the ask: `userns-off`, `bind-denied` (`bind` and `connect` of AF_INET and AF_INET6 give EACCES, AF_UNIX holds), `getsockname-denied` (EOPNOTSUPP), `proxy-only`, `small-tmp` (`TMPDIR` on a tmpfs of 1 GiB), `root-unreadable` (`readdir("/")` gives EACCES), `nonroot-nocaps` (no capability, `NoNewPrivs`, a seccomp filter), `no-kvm`, `arm64-tcg`, `inherited-fds` (descriptors 3 to N open). podvm adds `chroot-denied`, `userns-mount-denied` (AppArmor's `apparmor_restrict_unprivileged_userns`), `cgroup-v1`, `landlock-old` (ABI below 4), `proc-masked` (no `/proc`, or `hidepid`), `noexec-tmp`, and `wsl2` (the kernels of WSL2, PodUtils/podvm#396 to #402; a profile of the machine tier only); podvm holds the machine-tier form of each (a guest with the knobs of a profile) and the parts that a rung with no root can hold (a seccomp filter, a tmpfs, inherited descriptors). podnet holds the network profiles (`proxy-only`, `bind-denied`).

## Premise

- Read: PodUtils/podrunner#180, PodUtils/podvm#424; `pod-hostprobe` (the probe rows), `pod-confine` (seccomp and Landlock), `pod-enter` (the rungs), `pod-netlab`.
- Not measured: a profile on a runner.

## Approach

Part 1 (the next tag after `v0.53.0`): the crate `pod-lab` with the profiles as data (a name, the parts, the rows of `pod-hostprobe` that each part makes refuse or allow), `check` of a profile against a `pod_hostprobe` report, and `run` of the parts that a host with no root holds (a seccomp filter of chosen calls with their errno through `pod-confine`, a tmpfs or a `TMPDIR`, inherited descriptors, a user namespace with a mount where the host has it); `podlab` as a static binary. Part 2: the Actions step (`lab/action.yml`) and the profiles of podvm's machine tier (a guest form that podvm drives) and of podnet. The name `pod-lab` on crates.io is an owner action. A call names the form and the order.

## Prove

```sh
cargo test -p pod-lab --all-features
```

## Done

Part 1, 2026-11-15, commits ccbd75a and the next one; calls C673 to
C680.

- `crates/pod-lab`: the table of 16 profiles (the 10 of
  PodUtils/podrunner#180 and the 6 of PodUtils/podvm#424). Each part
  names its rows of `pod-hostprobe` with the errno, the identity facts, or
  a fact that a lab measures from inside, and its mechanism (`Hold`).
- `check`, `check_with`, `check_report` (feature `report`): each part
  holds, fails or is unseen, with each row and its errno. A skipped row
  never holds.
- `run`: a lab process (a new start of the binary, one thread) sets the
  parts, measures the profile from inside, each row in a probe child,
  then replaces itself with the command. A part that does not hold
  stops the command (exit 125), unless `partial`. Held with no root: a
  seccomp filter of `pod-confine` (`userns-off`, `getsockname-denied`,
  `chroot-denied`, `userns-mount-denied`, `landlock-old`, the default
  list of `nonroot-nocaps`), Landlock (`bind-denied`, `root-unreadable`,
  `no-kvm`, `proc-masked`), a tmpfs in a user namespace (`small-tmp`,
  `noexec-tmp`), descriptors 3 to 9 (`inherited-fds`). Not held here:
  `proxy-only`, `cgroup-v1`, the arch part of `arm64-tcg` (part 2).
  `nonroot-nocaps` holds only for a caller that is not root.
- `podlab` (feature `cli`, clap derive): `list`, `check PROFILE
  [--report FILE]`, `run [--partial] PROFILE -- CMD...`. The exit codes
  and the environment are one typed table (`codes.rs`).
- `pod-hostprobe`: `SYS_GETSOCKNAME`, `getsockname`, `Statfs::f_blocks`,
  the names of `EAFNOSUPPORT` and `EBADFD`.
- Each profile that a lab here holds ran with `podlab run` as uid 65534
  on this host, with a payload that shows the part (the refused call,
  the hidden path, the noexec mount, the status fields).
- Tests: 24 unit tests and 1 test of the help; `tests/lab.rs`, 5 cases
  (`inherited-fds`, `bind-denied` with AF_UNIX socket, bind and connect
  (PodUtils/podnet#585), `small-tmp`, a refused run, a failed check from
  inside), as root and as uid 65534. `scripts/ci/userns-tests.sh` runs
  it where a skip fails. Plants (group `lab`): 8 caught by
  `plant-each.sh --group lab`.
- Static: `static-probe` links `pod-lab` with `cli`; the static job
  builds `podlab` on each Linux target and runs `check-static.sh`.
  `podlab` for `x86_64-unknown-linux-musl` (cargo zigbuild) is static.
- The facts that no row measures: T-693, T-694, T-695. UDP in
  `bind-denied`: T-696.

Part 2 stays: the Actions step (`lab/action.yml`), the machine-tier form
of each profile for podvm, and the network profiles of podnet.

# T-693: `pod-hostprobe`: the rows of the socket class (AF_INET6, connect, AF_UNIX, getsockname)

**Source:** T-692 (the profiles `bind-denied` and `getsockname-denied` of `pod-lab`).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** partial

## Problem

`pod-lab` checks `bind-denied` and `getsockname-denied` against a report of
`pod-hostprobe`. The report has one socket row,
`bind(127.0.0.1:0)+listen`. A check of a report cannot observe the bind of
`[::1]:0`, a TCP connect, the socket, bind and connect of AF_UNIX, or
`getsockname`: these parts are `unseen`. A lab measures them from inside
(`LabFact`), so `run` holds them, but a host that a user reports cannot
show them.

## Premise

- Read: `crates/pod-hostprobe/src/probes.rs` (the census rows),
  `crates/pod-lab/src/inside.rs` (the measurements of a lab).
- Not measured: the rows on a host with no IPv6 and on a host whose policy
  refuses `connect`.

## Approach

Add census rows to `pod-hostprobe`, each in its own child, with the
errno: `bind([::1]:0)+listen`, `connect(127.0.0.1:1)`,
`socket+bind+connect(AF_UNIX abstract)`, `getsockname(TCP socket)`. A
host with no IPv6 gives `EAFNOSUPPORT` on the socket: a denial, not a
skip. Then move the `LabFact`s of these parts to `Observe::Row` in
`crates/pod-lab/src/table.rs`, and keep the measurement of a lab through
the rows. The JSON Schema of the report takes the new names.
`connect(127.0.0.1:1)` is a row since T-714 (C732), and
`tcp-connect-refused` reads it; the rows of `[::1]`, of AF_UNIX and of
`getsockname` wait.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
cargo test -p pod-lab --all-features
```

# T-694: `pod-hostprobe`: the rows of `TMPDIR` and of the inherited descriptors

**Source:** T-692 (the profiles `small-tmp`, `noexec-tmp` and `inherited-fds` of `pod-lab`).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`small-tmp` and `inherited-fds` of `pod-lab` have no row in
`pod-hostprobe`: the size of the file system of `TMPDIR`, and the
descriptors from 3 up that a process has at its start. A check of a
report gives `unseen` for both. `exec(/tmp/execprobe)` names `/tmp`, not
`TMPDIR`.

## Premise

- Read: `crates/pod-hostprobe/src/probes/census.rs`, `src/writable.rs`
  (the space of a directory), `crates/pod-lab/src/inside.rs`.
- Not measured: a host whose `TMPDIR` is not `/tmp`.

## Approach

Add rows that read the facts of the probe process: `statfs(TMPDIR)` (the
size and `ST_NOEXEC`; the path is a setting of the caller, as the
candidates of `writable`), and `fcntl(F_GETFD) of 3..N` (each descriptor
open at the start, and its close-on-exec flag). A row of a fact gives
`ok` with the value in its reason. Then `pod-lab` observes
`tmpdir-small` and `fds-open` with these rows.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
cargo test -p pod-lab --all-features
```

# T-695: `pod-hostprobe`: the rows of the machine, the cgroup version and the `/proc` mount

**Source:** T-692 (the profiles `arm64-tcg`, `cgroup-v1` and `proc-masked` of `pod-lab`).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

Three parts of `pod-lab` have no measurement at all: the machine of the
host (`arm64-tcg`), the cgroup version of `/sys/fs/cgroup` (`cgroup-v1`),
and the form of `proc-masked` with `hidepid`, where `/proc/self/mem`
opens and the processes of other users are hidden. A check gives
`unseen` for each.

## Premise

- Read: `crates/pod-hostprobe/src/cgroup.rs`, `src/binfmt.rs`
  (`SELF_MACHINE`), `src/mounts.rs`.
- Not measured: a host with cgroup v1, a host with `hidepid`.

## Approach

Add rows: `uname(2) machine` (ok with the machine in the reason),
`statfs(/sys/fs/cgroup)` (the magic of cgroup2 or of a tmpfs of v1), and
the options of the `/proc` mount from `/proc/self/mountinfo`
(`hidepid=`). Then replace each `Observe::Nothing` of these parts in
`crates/pod-lab/src/table.rs` with an expectation of a row, and add an
`Expect` that reads a value of a reason where a row gives one.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
cargo test -p pod-lab --all-features
```

# T-696: `pod-lab`: `bind-denied` refuses UDP bind and connect of AF_INET and AF_INET6

**Source:** T-692; PodUtils/podnet#585 (the filter refuses AF_INET and AF_INET6 for `bind` and `connect`).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The lab of `bind-denied` holds its parts with a Landlock ruleset of ABI 4
that handles the TCP bind and the TCP connect. A UDP bind and a UDP
connect of AF_INET and AF_INET6 still succeed in the lab. podnet names
both families for `bind` and `connect`, with no word on the protocol.

## Premise

- Read: `crates/pod-lab/src/hold.rs` (`landlock_tcp`),
  `crates/pod-confine/src/spec.rs` (`UDP_RIGHTS`, ABI 10).
- Not measured: a kernel with Landlock ABI 10 in this session.

## Approach

Where the ABI is 10 or more, handle `LANDLOCK_ACCESS_NET_BIND_UDP` and
`LANDLOCK_ACCESS_NET_CONNECT_SEND_UDP` too, with no port rule. Add a part
`udp-refused` with a `LabFact` (a UDP bind of `127.0.0.1:0` gives
`EACCES`) that does not hold under ABI 10, so that `run` refuses it with
the reason and `--partial` runs without it. Ask podnet whether its class
refuses UDP (a COORD issue) before the part is in the default profile.

## Prove

```sh
cargo test -p pod-lab --all-features
```

# T-700: `pod-manual`: one crate for the help and the manual of each command line of PodUtils (PodUtils/podnet#584)

**Source:** PodUtils/podnet#584 (COORD-090 of podnet; PodUtils/podnet@T-359); the owner's rulings "Discipline" and "The text of a command line" (2026-11-15).
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** L
**Status:** partial

## Problem

Each command line of PodUtils writes its help and its manual by hand. The agents hardcode the text in many places and forget to change it, and users read the code to find a flag, a variable or an exit code. The owner's ruling "Discipline" (2026-11-15): each command line takes one shared crate for its help and its manual; each has `CLI man` (with `--no-pager`); the help comes from the model of the command tree, and a mechanical check finds each drift. podnet's `src/manual/` (about 1,970 lines at `78a3911`, tested by `tests/cli/manual.rs`) has the parts: `model.rs` (the command tree read from `clap`), `roff.rs` (the man page), `text.rs` and `pager.rs` (`podnet man`, a pager on a terminal, `--no-pager`, `--json`), `facts.rs` (a typed table of the environment variables and the exit codes), `inventory.rs` (the component inventory) and `PodUtils/podnet:scripts/gen-llms.py` (`llms.txt` and `llms-full.txt` from `podnet man --json`). podnet freezes these files for fixes until the take.

## Premise

- Read: PodUtils/podnet#584, PodUtils/podssh#267, PodUtils/podvm#425, PodUtils/podrunner#181.
- Not read: podnet's `src/manual/` at `78a3911` (the read of its contents through the mirror gave 403 from this session); the help of podssh, podvm, podrunner and `podlab`.

## Approach

Take podnet's `src/manual/` and `PodUtils/podnet:scripts/gen-llms.py` at `78a3911`, with the generic part of podssh's `PodUtils/podssh:crates/podssh-cli/src/man/` at `cfc3ae3` (the model filled from a program's tables), as the crate `pod-manual` (call C681), by the procedure of `docs/design.md`, section 3, with `SOURCES`. The crate holds the model, the roff, text and JSON writers, the pager, and the typed table of variables and exit codes that each program fills; the program keeps only its facts. The crate gives a test helper that each program calls in its own tests: the help, the man page, the JSON manual and the `llms` files are generated, and a test fails when a checked-in file differs from the generated one or when a variable or an exit code that the code reads has no fact. `podlab` (T-692) is the first command line of podcrates that takes it. The needs of the consumers (PodUtils/podssh#267, PodUtils/podvm#425, PodUtils/podrunner#181) are parts of this entry:

1. The model is a type that the program fills (podssh parses OpenSSH's grammar, podvm docker's and podman's, podrunner its own options, each by hand); a reader of `clap` is one way to fill it. The same table can drive the parser (podrunner), and a test checks each row against the parser (podssh).
2. Other names: of a command (podssh `irc` for `chat`, `scp` and `sftp` for `cp`) and of the program by argv0 (podvm as `docker` and `podman`); the help shows the name of argv0.
3. `CLI man SECTION` (or `VERB`): one command or one topic; topics of notes and examples (podssh, about 60).
4. The help of each subcommand (`CLI COMMAND --help`, `CLI help COMMAND`) from the model (podrunner).
5. The rules between options: excludes, needs, one of (podrunner); its contract tests can come from them.
6. The kind of a flag: wired, accepted and ignored, refused with what to use instead (podssh); a status against another tool (implemented, degraded, stub, refused, with its text; podvm's parity with docker and podman).
7. Typed tables that a program adds (podssh: the `-o` keywords, files, retired names), each rendered by each writer; the variables in groups (podvm, about 60 `PODVM_*`); the keys of a configuration file whose keys are options (podrunner's `run.toml`).
8. The exit codes: the classes of `pod_core::failure` (64 to 80, podrunner), docker's 125 to 127, and a row "the code of the payload" (podvm).
9. The writers: plain text that needs nothing of the host; man(7) that groff and mandoc render with no warning; one JSON object; `llms.txt` and `llms-full.txt` from the JSON.
10. The pager: only on a terminal; `PAGER` when the user names it; else `less` only where a probe finds it; never a helper otherwise; `--no-pager` (podssh's rule). No dynamic library.
11. A test of the exit codes against the facts: a code that a program gives with no fact fails (podnet, PodUtils/podnet#585; podnet has the test of the variables both ways).
13. The rules of the text (the owner's ruling "The text of a command line", 2026-11-15), checked by a test of the crate over each string of the model, the facts and the tables, and by a check of the strings of a release binary:
    - no emoji and no pictograph;
    - valid UTF-8 only, with no control character but the newline and the tab; no escape sequence of a terminal in the text (a writer adds a colour only on a terminal);
    - no id of a work entry (`T-NNN`, `C123`, `Q12`, an issue number of a record) and no text quoted from a work record;
    - ASD-STE100: short sentences (a limit of words for each sentence, 20 in a procedure and 25 in a description), active voice, one instruction for each sentence.
    A program that breaks a rule fails its own tests. The rule applies also to each error and each log line that a program writes from a fact.
14. A helper for the text of an error: "OPTION: what is wrong; fix: what to do" (podrunner).

Not needed by a consumer: a page for each subcommand, translations. The handoff of the tag names the step of each consumer: its help and its manual come from `pod-manual`, `CLI man --no-pager` works, and the drift test runs in its CI.

## Prove

```sh
cargo test -p pod-manual --all-features
```

## Done

Part 1, 2026-11-15, commits b003f1fc and c3835991 (local branch
`manual`); calls C682 to C687.

- `crates/pod-manual` (about 4,000 lines): the model (`Manual`,
  `Command` with other names, `Flag` with `FlagKind` and `Parity`, `Arg`,
  `Rule`, `Topic` of blocks), the facts (`VarGroup`, `Var`, `Exit` with
  `Code::{Value, Range, Signal, Payload}`, `FileFact`, `ConfigFile`,
  `Table`; `failure_classes` of `pod_core::failure`, feature `core`), the
  reader of clap and the rows of its parser (feature `clap`), the writers
  (text, man(7), JSON and its reader, `llms.txt` and `llms-full.txt` from
  the JSON), the help of each command (`help::request`, with `--json`),
  `CLI man [SECTION...]` (`select`), the pager (C682), the text rules
  (`rules`, C683), the checks of a program (`check::{texts, model,
  generated, variables, exit_codes, flags}`), the reader of the source
  (`scan`), the form of an error (`error::fault`), `Manual::named` for
  `argv[0]`.
- From podnet `78a3911`: PodUtils/podnet:src/manual/ and
  PodUtils/podnet:scripts/gen-llms.py (in Rust, C686). From podssh
  `cfc3ae3`: PodUtils/podssh:crates/podssh-cli/src/man/ (model, text,
  roff, json; the reader of the variables of its `facts/tests.rs`),
  PodUtils/podssh:crates/podssh-cli/src/pager.rs, the form of
  PodUtils/podssh:crates/podssh-cli/src/flags.rs and
  PodUtils/podssh:scripts/interop-man.sh (now `scripts/check-man.sh`).
  `crates/pod-manual/SOURCES`.
- `scripts/check-strings.py`: the text rules over `.rodata` of a release
  binary (C684); `scripts/check-man.sh`: groff and mandoc render
  `BINARY man --roff` with no warning and show each flag. The static job
  runs both on `podlab`.
- `podlab`: `podlab man [--no-pager] [--roff | --json] [SECTION...]`;
  the help of each command from the model (C687); the exit codes and the
  variables are `codes::facts()`, one table; `man/podlab.1` and
  `man/llms.txt` are generated; its tests call each check
  (`crates/pod-lab/src/bin/podlab/tests.rs`).
- Tests: `pod-manual` 54 unit tests and 7 of `tests/clap.rs`; `pod-lab`
  24 unit tests, 6 of the binary (1 ignored: the writer of the
  generated files), 4 of `tests/cli.rs`; each passes as uid 65534 too.
  Plants: 8 of group `manual` and 3 of group `lab`, each caught by
  `plant-each.sh`. Their first run missed two: the row of the code of the
  payload hid a code of the program with no fact, and the walk test did
  not see a skipped string; c3835991 fixed both checks.
- `podlab` for `x86_64-unknown-linux-musl` (cargo zigbuild) is static,
  `check-strings.py` finds no fault in it, `check-man.sh` passes on it,
  and `podlab man --no-pager` prints the manual (257 lines).
  `check-strings.py` reads 32-bit ELF files too (x86 and ARM, zig cc).
- The parts of the Approach: 2, 3, 4, 6, 7, 8, 9, 10, 11, 13 and 14 are
  in. Of 1, the model and the check of each row against the parser are
  in; a parser driven by the model is not. Of 5, the rules are in the
  model, the writers and the reader of clap; contract tests from them are
  not.
- Findings: T-704 (the usage errors of clap in `podlab`), T-705 (the
  strings of Mach-O and PE binaries).

Takes of the consumers:

- podnet took the crate at `9217b0b` and podssh at `c4a2a64` and
  `1e5de58` (the `taken` lines of `crates/pod-manual/SOURCES`).
- podrunner takes `pod-manual` of `v0.82.1` (feature `core`) in `fc1e52f`
  (PodUtils/podrunner#181, comment 7134301257, 2026-11-24;
  PodUtils/podrunner@T-248 and PodUtils/podrunner@T-627). The help of each
  command, `help COMMAND`, the top-level help, `podrunner man [SECTION...]
  [--no-pager|--json|--roff]` and the checked-in man page come from one
  model of the commands. Tests fail when the model and the parser of a
  command differ, when its CLI document or its man page differ from the model,
  and when the code reads a variable or gives an exit code that has no
  fact. podrunner takes no `error::fault` (it keeps its form of an error)
  and no `check::examples` (its model has no examples). The gate of
  podrunner runs the checks (run 45401118463 at `9c59243`). Open in
  podrunner: PodUtils/podrunner@T-645 (the man page through the groff and
  mandoc check of podcrates in the gate, and the man page as a release
  asset). podrunner imports no file, so `SOURCES` has no block for it.

What stays: a parser driven by the model and contract tests from the
rules, the take of podvm (its help and its manual from `pod-manual`,
`CLI man --no-pager`, the checks in its CI), and the hand-off of the tag on PodUtils/podcrates#181.

2027-01-01 (partial), commits `4520fc1d9` to `89871b331`, `ca37dc2fd`, `45c6341e8`, `2aea279c9` and `9fa25777c`. A parser comes from the model (`pod_manual::clap::from_model`), the rules give contract tests, each program with a manual has a Bash completion script, and a program builds its manual only on request. What is open: the take of podvm and the hand-off of the tag.

# T-701: `pod-lab`: the host classes of podssh and podnet as profiles, with the lane of each project (PodUtils/podssh#268, PodUtils/podnet#585)

**Source:** PodUtils/podssh#268 (COORD-081 of podssh), PodUtils/podnet#585 (COORD-091 of podnet), the answers to PodUtils/podcrates#180; the owner's ruling "Discipline" (2026-11-15).
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The first table of `pod-lab` (T-692) holds the classes of podrunner and podvm. podssh and podnet name more host classes that their users met. podssh: `proxy-only` (CONNECT only to ports 443, 80 and 8443; a direct `connect` gives EACCES or is dropped; UDP gives EPERM; no resolver), `proxy-tls-reterminate` (the proxy's own CA for some names, `CONNECT host:22` answers 200 and then gives no byte), `proxy-per-name` (200 for one name and 504 for another), `sni-allowlist` (TLS reset after a ClientHello with a name not on the list, or with no SNI), `no-proxy-no-dns` (IP literals only), `ws-upgrade-refused`, `listen-denied` (`bind` passes, `listen` is refused), `no-ptmx` (no `/dev/ptmx`, no `/dev/pts`, no controlling terminal), `no-passwd-entry`, `noexec-home`, `no-proc`, `seccomp-nonewprivs` (`unshare`, `mount`, `chroot`, `ptrace` refused), `ro-etc-ssl` and `no-tun`. podnet: `udp-denied`, `no-net-admin`, `no-loopback` (a fresh network namespace with no `lo` address), `ipv6-only`, `raw-denied` (raw and packet sockets give EPERM); its `bind-denied` lets AF_UNIX through. Each project names its lane: podssh (`doctor`, `ssh` and `proxy` through a relay and a node, `cp` of 200 MiB each way, `serve` with `vi`, `less` and Ctrl-C, `pipe`, a session that outlives a killed relay link) and podnet (its commands for each class, in #585).

## Premise

- Read: PodUtils/podssh#268, PodUtils/podnet#585.
- Not measured: each class on a runner. Some classes need a proxy or a network namespace (part 2, podnet's network profiles).

## Approach

After part 1 of T-692: a profile for each class, in the form of part 1. The classes that a seccomp filter, a mount or an environment can hold with no root (`listen-denied`, `udp-denied`, `raw-denied`, `no-ptmx`, `no-passwd-entry`, `noexec-home`, `no-proc`, `seccomp-nonewprivs`, `no-tun`, `ro-etc-ssl`) go into `run`. The network classes (`proxy-*`, `sni-allowlist`, `no-proxy-no-dns`, `ws-upgrade-refused`, `no-loopback`, `ipv6-only`) come from podnet as data in the form of part 1 (podnet's hand-off), with a probe row for each where `pod-hostprobe` has none (a finding entry for each missing row). The documents of `pod-lab` name the lane of each project.

## Prove

```sh
cargo test -p pod-lab --all-features
```

## Done

2026-11-15, commits e038b30 and the next ones; calls C699 to C705.

- 18 profiles in the table (34 in all). A lab with no root holds 12:
  `listen-denied` (seccomp of `listen`, EACCES), `udp-denied` and
  `raw-denied` (seccomp of `socket(2)` by family and type, EPERM, and
  `io_uring_setup`), `no-ptmx` (a tmpfs on `/dev` with no `ptmx` and no
  `pts`, a FIFO at `/dev/tty`, a new session), `no-passwd-entry`
  (binds of `/etc/passwd` and `/etc/group` with no line of the ids),
  `noexec-home` (a `noexec` bind of `HOME`), `no-proc` (an empty tmpfs on
  `/proc`), `ro-etc-ssl` (a read-only bind), `seccomp-nonewprivs` and
  `no-net-admin` (a drop of each capability, also for root), `no-tun`
  (Landlock) and `no-loopback` (a network namespace). The mounts are in
  one user and mount namespace (`src/mounts.rs`).
- The six network classes that need a proxy, a resolver or a route out
  (`proxy-tls-reterminate`, `proxy-per-name`, `sni-allowlist`,
  `no-proxy-no-dns`, `ws-upgrade-refused`, `ipv6-only`) are in the table
  with their parts held elsewhere: `podlab list` names them, `podlab run`
  refuses them (exit 125). Their rows and labs: T-716.
- Each part names its rows of `pod-hostprobe`, or a lab fact with its
  entry: the socket facts T-714, the file facts T-715.
- `Call` takes conditions (`When::Bits`, `When::Equal`); `IdFact::NoNetAdmin`;
  `Hold::hide` stops at a directory that does not exist.
- `crates/pod-lab/LANES.md`: the commands of podssh, podnet, podrunner and
  podvm for each profile; `llms.txt` lists it. The manual names `HOME` and
  `TMPDIR`; `man/podlab.1` and `man/llms.txt` regenerated.
- Tests: `tests/lab/hosts.rs`, one run of each held class with a payload
  that shows each part, and a refused network class; the test profile
  `caps-dropped`. `no-ptmx` runs in a child with a pseudo terminal as its
  controlling terminal. As root each case runs as root, then as uid 65534;
  both pass, also under `scripts/ci/userns-tests.sh`.
- Plants (group `lab`): 11 new, each caught by `plant-each.sh`. The rules
  of `raw-denied` have no plant: only a run as root proves them (C704).

# T-702: one POSIX installer for each project, hermetic, idempotent and fast, run in the labs (the ruling "Installer")

**Source:** the owner's ruling "Installer" (2026-11-15); podrunner's lessons (asked in the COORD issue of the ruling).
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** partial

## Problem

A user spends about 20 minutes to set up a project of PodUtils. The owner's ruling "Installer" (2026-11-15): each project publishes one installer in POSIX `sh` that runs on any host (each profile of `pod-lab`), installs and sets up the project as fast as possible, is hermetic (it reads nothing of the host that it does not need, writes only under its own prefix, and needs no root, no package manager and no compiler) and is idempotent (a second run changes nothing and says so; an interrupted run leaves no half install). podrunner learnt this on its own first user runs (PodUtils/podrunner#153, #155 to #178).

## Premise

- Read: PodUtils/podrunner#183 (`PodUtils/podrunner:scripts/install.sh`, about 320 lines, with `PodUtils/podrunner:scripts/install-pins.py`, `PodUtils/podrunner:scripts/make-bundle.sh` and `PodUtils/podrunner:scripts/test-install.sh`), PodUtils/podnet#586 (`PodUtils/podnet:scripts/install.sh`, 501 lines, `PodUtils/podnet:docs/install.md`), PodUtils/podssh#269 (no installer: three commands in its README).
- Read: PodUtils/podvm#427: podvm has no installer (five lines of its README); its release gives `podvm-ARCH` with a `.sha256` beside each (it can also publish one `SHA256SUMS`); after the binary, links `docker` and `podman` to it (optional; ask before it shadows a `docker` on `PATH`); the end check is `podvm version --verbose` and `podvm probe` (no network, under a second); under QEMU user mode `uname -m` gives the emulated machine, which is the right binary.
- Not read: the code of each installer.
- The 20 minutes of podrunner: five sources (one a workflow artifact that needs `gh` and a token, and expires), a SHA-256 and an attestation for each by hand, an image that the pinned podvm could not load, a first command of about eight flags, then the host (a small `/tmp`, no loopback bind, a proxy with a credential).

## Approach

1. Collect podrunner's installer and its lessons, and the installer of each other project, by the COORD issue of the ruling.
2. podcrates gives the shared part: a POSIX `sh` core (the detection of the OS and the architecture, the download of the static binary of the release with the first fetch tool that a probe finds, the check of its SHA-256 against the `SHA256SUMS` of the release, an atomic move into the prefix, the PATH line, a second run that changes nothing, `--prefix`, `--version`, `--dry-run`, an offline install from a file, and the proxy of the environment), with the text rules of T-700. Each project keeps its name, its files and its setup steps in a small part of its own.
3. A test runs the installer of each project in each profile of `pod-lab` (T-692, T-701) with `shellcheck --shell=sh` and `dash`, `busybox sh` and `bash --posix`: a first run, a second run that changes nothing, and a run cut in the middle. The time of a run is measured and has a limit.
4. podcrates publishes its own installer for `podlab`.

The needs of the projects, for the core:
- From podrunner: the pins (each version and SHA-256) are written into the published installer by the release from the pin files, and a check fails on a difference; a copy of the tree with no pins refuses a network install. Each file goes to a temporary name in the prefix, is checked, then moved; a second run checks each file against its pin and downloads only what is missing or wrong. An offline bundle as `.tar.gz` (busybox has `tar` and `gzip`, not always `unzip`). The free space of each target directory is checked before a download, and the error names the knob that fixes it. The proxy comes from `https_proxy`, `HTTPS_PROXY` and `no_proxy`, and a credential never reaches a file or argv. A configuration file at the end, so the first command is short. The last step is a self-check that runs the program (`doctor`) and names the host fact on failure. Each file is an asset of a release, never a workflow artifact. Test the file that the release publishes, not a copy.
- From podnet: the first downloader that a probe finds (`curl`, `wget`, `aria2c`, `python3`, `perl`, `busybox wget` with a warning); the SHA-256 tool that a probe finds; the cosign signature of `SHA256SUMS` where `cosign` is there; the new binary runs once in the install directory before it replaces the old one; INT, TERM and HUP remove the temporary files; `$XDG_BIN_HOME`, else `~/.local/bin`; a host that loses its disk at each start (an install directory that stays).
- From podssh: the target triple of each host (musl on Linux, both Macs, the `.exe` of Windows), the quarantine of macOS, and a prefix that can run programs (some hosts mount `$HOME` with `noexec` while `/tmp` runs them).

## Prove

```sh
sh scripts/install/test.sh
python3 -I scripts/install/pins.py check scripts/install/podlab.sh
sh scripts/plant-each.sh --group install
```

## Done

2026-11-15, partial: the core, the installer of `podlab`, the pins, the
release assets of `podlab` and the test are in (commits `12cede3e` and
`e14a2744`; calls C706 to C712). Each project's take and the hand-off are
left.

- The core (`scripts/install/core.sh`, POSIX `sh`, 494 lines): the target
  triple (musl on Linux, both Macs, also under Rosetta, the `.exe` of
  Windows under a POSIX shell; `uname -m` under QEMU user mode); the first
  downloader that a probe finds (`curl -q`, `wget --no-config`, `python3`,
  `busybox wget` with a warning); the proxy of the environment
  (`HTTPS_PROXY` to `https_proxy`, `NO_PROXY` to `no_proxy`; the output
  shows no credential); the first SHA-256 tool that a probe finds; the
  prefix (`--prefix`, `$XDG_BIN_HOME`, `~/.local/bin`), its write and exec
  check with the reason (`noexec` from `/proc/self/mounts`); the free
  space against the sizes of the pins, with the knob `--prefix`; a
  temporary name in the prefix, the pin, a run of `--version`, then `mv`;
  a second run that downloads nothing and says so; INT, TERM and HUP stop
  the child and remove the temporary files; the next run removes the
  files of a run cut by KILL; `--version`, `--dry-run`, `--offline FILE`
  (`.tar.gz` or a directory), `--add-path FILE`; the hooks `inst_files`,
  `inst_version_ok`, `inst_setup`, `inst_selfcheck`.
- `scripts/install/podlab.sh`: the installer of `podlab`; its self-check
  is `podlab list`. `scripts/install/pins.py`: `sums`, `stamp` (the core
  inline and the pins: version, targets, SHA-256 and size of each file),
  `check` (the tree copy holds no pins), `bundle` (a tar.gz with the
  same bytes for the same input).
- `release.yml`: each run (the dry run too) builds `podlab` static for
  x86_64 and aarch64 musl with `SOURCE_DATE_EPOCH` (the versions of zig
  from `ci.yml`), checks it (`check-static.sh`, `check-strings.py`),
  stamps `podlab-install.sh`, makes `podlab-VERSION.tar.gz` and
  `SHA256SUMS`, installs from the bundle twice; a release attaches each
  file. `ci.yml`: the job `install` (`test.sh --strict`, with `dash`,
  `busybox-static` and `shellcheck`, and the sysctl of the user
  namespaces), in the needs of `all`.
- `sh scripts/install/test.sh`: 30 checks passed here, in about 5 s (the
  real `podlab` as the asset; `busybox` 1.35 on `PATH`): the pins; a first
  run; a second run with no download; a dry run; a replaced file; a file
  that does not run; a corrupt file; a run cut by KILL, TERM, INT and HUP;
  the offline bundle; no free space; `curl`, `wget`, `python3` and
  `busybox`, each also through a proxy with a credential (not in argv, a
  file or the output); `--add-path`; `dash`, `bash --posix`,
  `busybox sh` and `sh`; `podlab run` of `small-tmp`, `noexec-tmp`,
  `noexec-home` (the default prefix refused: noexec), `inherited-fds`,
  `no-proc`, `no-passwd-entry` and `ro-etc-ssl`, as root. Not here:
  `shellcheck` (the job `install` runs it); the labs as a user with no
  root (the job `install`).
- Plants (group `install`): `install-second-run-downloads-again`,
  `install-corrupt-file-installs`, `install-cut-run-leaves-a-half-file`,
  each caught.
- Found and fixed in the work: `scripts/check-size.py` read `.rs` files
  only; it now reads `.sh` and `.py` files too (`AGENTS.md`: each source
  file), with a case of its self-test.
- Docs: `docs/install.md`, `docs/session-protocol.md` (item 6),
  `docs/design.md` (the paths and the workflows).

Left: the first run of the job `install` and of the dry run of
`release.yml` on GitHub; then a COORD issue `(to all)` that names the tag
of the core; then the take of podrunner, podnet, podssh and podvm (each
its own installer on the core, its setup, its self-check and its
lanes); T-717 (the signature of the assets) and T-718 (the test on macOS
and Windows).

2026-11-16: `ci.yml` run 43779481815 at `f84fb23` failed in the job `install`: `shellcheck` (0.9.0, `--strict`) found SC2034 on the pins (read by name through `eval`), SC2317 on the default hooks (called by name), SC1003 on a backslash in a `case` pattern and SC2209 on a plain word in an assignment. Each is fixed with a directive that gives the reason, or with the other form; the test passed with `--strict` here (31 checks) after `shellcheck` was installed. The same run failed in the job `lint`: two plants of `pod-lab` were stale after T-737 (a session ran only its new plant); both are made again and caught.

# T-717: the installer core: a signature of the release assets, checked where `cosign` is there

**Source:** T-702 (the needs of podnet: the cosign signature of `SHA256SUMS`).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The installer core (T-702) checks each file against the pins that the
release writes into the installer. The installer itself comes over the
network with no check: a user who takes `podlab-install.sh` from a mirror
trusts that mirror. podnet's installer checks the cosign signature of
`SHA256SUMS` where `cosign` is there, with the identity of `release.yml`
at the tag.

## Premise

- Read: PodUtils/podnet:scripts/install.sh (`verify_signature`),
  `.github/workflows/release.yml`, `scripts/install/core.sh`.
- Not measured: a keyless signature of `sigstore` in a run of
  `release.yml` (it needs `id-token: write`).

## Approach

`release.yml` signs `SHA256SUMS` (which lists the installer, the bundle
and each binary) keyless with cosign, and attaches the bundle of the
signature. The core gets a step: where `cosign` is there and the run is
not offline, it downloads `SHA256SUMS` and its signature, checks the
identity `https://github.com/REPO/.github/workflows/release.yml@refs/tags/vVERSION`,
and checks each pin against `SHA256SUMS`. `docs/install.md` gives the
command for a check of the installer by hand. A plant: a changed
`SHA256SUMS` that the check must refuse.

## Prove

```sh
sh scripts/install/test.sh
```

## Done

2026-11-16, the commit of this entry (with T-718).

- `scripts/install/core-net.sh` (new): the network part of the core (the
  proxy, the downloader, the download) and the step of the signature,
  `inst_signature`. Where `cosign` is on `PATH` (or `PODLAB_COSIGN=CMD`)
  and the run is not offline, before a download: it gets `SHA256SUMS` and
  `SHA256SUMS.sigstore.json` of the release, runs `cosign verify-blob`
  with the identity
  `https://github.com/REPO/.github/workflows/release.yml@refs/tags/vVERSION`
  and the issuer `https://token.actions.githubusercontent.com`, then
  checks each pin of the target against `SHA256SUMS`, and the installer
  itself when it runs from a file. A failure is a refusal with the output
  of `cosign`; no file changes. No `cosign`, `PODLAB_COSIGN=none` or
  `--offline` gives one line, and the pins check each file. `TUF_ROOT`
  is a temporary directory of the prefix (call C741). The dry run names
  the check. `scripts/install/core.sh` keeps the rest; `pins.py` puts
  both files inline and checks that the tree copy includes both.
- `release.yml`: a run with a version makes the tag and starts itself on
  the tag; the run on the tag (`id-token: write`) signs `SHA256SUMS`
  keyless (`sigstore/cosign-installer` v4.1.3 by its commit, cosign
  v3.1.4, the same pins as podnet), verifies it, refuses a changed copy
  and the identity of a branch, runs the published installer with
  `cosign` against `dist`, and attaches `SHA256SUMS.sigstore.json` to the
  release. `docs/install.md` gives the check by hand;
  `docs/maintenance.md` and `docs/session-protocol.md` give the release
  steps and the file `core-net.sh` that a project takes.
- `sh scripts/install/test.sh --strict`, `PODLAB` the release build of
  `podlab`: 36 checks passed, 0 skipped, 0 n/a (`shellcheck` 0.9.0,
  `busybox` 1.36.1, `dash`). The case `sig`, with a stand-in of `cosign`
  that checks its arguments and the SHA-256 of the blob: a pass with the
  identity of the tag, SHA256SUMS and its bundle downloaded once, no file
  in `HOME`; the dry run and the offline run; a changed `SHA256SUMS`, a
  pin that it does not hold, no bundle and a changed installer are each
  refused with no file in place; no `cosign` and `PODLAB_COSIGN=none`
  give one note and install; a missing `PODLAB_COSIGN` is refused.
- The real `cosign` v3.1.4 (SHA-256 of `cosign_checksums.txt`) with
  `inst_signature` of the core against `SHA256SUMS` and its bundle of
  PodUtils/podnet v0.4.0-beta.13: verified; a changed copy refused
  ("invalid signature when validating ASN.1 encoded signature"); the
  identity of v0.4.0-beta.12 refused; no file in `HOME`.
- Plant `install-changed-sums-installs` (the core ignores the result of
  `cosign`): caught. The plant `install-cut-run-leaves-a-half-file` was
  stale after the split of the core; its patch is made again, caught.
- `shellcheck scripts/install/*.sh`: 0 findings.
  `scripts/check-workflows.py`, `check-size.py`, `check-design-paths.py`:
  0 faults.

2026-11-16, the first run on a tag: `release.yml` run 43828067548 on
`v0.61.0` (`cbbd016`). `cosign sign-blob` wrote `SHA256SUMS.sigstore.json`
with the identity of `release.yml` at the tag `v0.61.0`;
`cosign verify-blob` gave "Verified OK", and refused a changed copy
("invalid signature") and the identity of `refs/heads/main` ("no matching
CertificateIdentity"). The published installer printed "the signature of
SHA256SUMS: ok (cosign, ...release.yml@refs/tags/v0.61.0)". The release
holds `SHA256SUMS` and `SHA256SUMS.sigstore.json`.

# T-718: the installer core: the test on macOS and Windows

**Source:** T-702 (the needs of podssh: the target triple of each host, the quarantine of macOS).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The installer core (T-702) has the paths of macOS (`aarch64-apple-darwin`
also under Rosetta, the quarantine attribute) and of Windows under a POSIX
shell (`.exe`, `MINGW*`, `MSYS*`, `CYGWIN*`), but its test runs on Linux
only. `df -Pk`, the `noexec` reason, `kill -0` and the signals behave in
another way on these hosts, and podssh and podnet release binaries for
them.

## Premise

- Read: `scripts/install/core.sh`, `scripts/install/test.sh`,
  `.github/workflows/nightly.yml`.
- Not measured: the test under `/bin/sh` of macOS (bash 3.2 in POSIX
  mode) and under Git Bash of a Windows runner.

## Approach

A job of `nightly.yml` runs `sh scripts/install/test.sh` on `macos-15` and
on `windows-2025` (Git Bash), with fake assets for the triple of the host
(the cases that need `podlab run` and `setsid` skip there, by name). The
test learns the triple of the host from the core, so the fixture names
`podlab-aarch64-apple-darwin` or `podlab-x86_64-pc-windows-msvc.exe`.

## Prove

```sh
sh scripts/install/test.sh
```

## Done

2026-11-16, the commit of this entry (with T-717).

- `nightly.yml`: the job `install-os` runs `sh scripts/install/test.sh
  --strict` on `macos-15` and `windows-2025` (`shell: bash`, Git Bash),
  with `wget` from Homebrew on macOS, a `python3` that runs `python`
  where Windows has only the stub of the Microsoft Store, and a time
  limit of 90 s for each run under Git Bash. Not in `ci.yml`, as the wip
  had it: call C740.
- `scripts/install/test.sh`: the core gives the target and the `.exe` of
  the host, and the fake assets have those names
  (`podlab-aarch64-apple-darwin`, `podlab-x86_64-pc-windows-msvc.exe`);
  a part that the OS does not have is `n/a` and does not fail with
  `--strict` (macOS: `busybox`, the labs, `shellcheck`; Windows also
  `dash`, `wget`, the cut run); `shasum` where there is no `sha256sum`;
  the cut run makes a new session with `python3` (no `setsid` on macOS);
  `SYSTEMROOT` for a native program of Git Bash. The cases `downloaders`,
  `proxy`, `exe` and `sig` are in `scripts/install/test-cases.sh` (the
  limit of 500 lines). The case `exe`: the target of Windows installs
  `podlab.exe`, a prefix `C:\...` goes through `cygpath`, and the CR of
  `curl` of Windows is not shown. `mirror.py` stops when its port file
  goes (a signal of Git Bash does not reach a native Python), and
  `pins.py` writes LF on each host.
- Linux: `sh scripts/install/test.sh --strict` gives 36 passed, 0
  skipped, 0 n/a.
- A host of Windows and of macOS on Linux, by a `uname` (and `sysctl`)
  that gives `MINGW64_NT-10.0-26100 x86_64` or `Darwin arm64`, and a
  `PATH` with no `dash`, `busybox`, `wget` and `shellcheck` (Windows) or
  no `busybox` and `shellcheck` (macOS): `--strict` gives 21 passed, 0
  skipped, 9 n/a (windows), and 25 passed, 0 skipped, 5 n/a (macos). This
  proves the logic of the test, not the hosts.

2026-11-16, the first run on GitHub: nightly 43817142905 at `1739b5f`,
the jobs `install-os (macos-15, 30)` (133131677417) and
`install-os (windows-2025, 90)` (133131677339) passed `sh
scripts/install/test.sh --strict` under the `/bin/sh` of macOS and the Git
Bash of Windows.

# T-703: a mechanical check of the open issues and their comments against the record, for each project (the ruling "Issues")

**Source:** the owner's ruling "Issues" (2026-11-15).
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** partial

## Problem

The open issues of the projects of PodUtils and their comments go stale and drift from the work: an issue stays open after its work is done, a closed issue holds work that is open, and an old comment states a plan that changed. They mislead external users and testers, and they mislead the agents of the project itself. The owner's ruling "Issues" (2026-11-15) asks for a mechanical solution. podcrates has only `scripts/check-github-numbers.py`, which compares `TODO/github.txt` with the state of each number on GitHub; nothing ties the state of an issue to the state of its entries.

## Premise

- Read: `scripts/check-github-numbers.py`, `crates/pod-todo/src/github.rs`.
- Read: PodUtils/podssh#269, PodUtils/podnet#586, PodUtils/podrunner#184. Each maps an issue in `TODO/issues.md` (a row `| #N | Subject | State | Entries |`, or a bold head `**#N, ...**` for an issue of many asks) and lists each number in `TODO/github.txt`; each entry's `**Source:**` names the issue. The State column is written by hand: it is the part that drifts. `record-issues.yml` (`check-github-numbers.py`) compares `github.txt` with GitHub each day.
- Read: PodUtils/podvm#428: the same map (`podvm-gate` checks each number against `github.txt`, by hand); it asks for a kind field (`report`, `coord`, `request`; a request has no entry), the tool's block in place of the `state:` lines of a COORD issue, and a dry run that prints each change before the workflow closes or reopens an issue.

## Approach

1. `pod-todo` (the shared checker of the records, T-001) gets a check of the issues: each issue of `TODO/issues.md` is open exactly when one of its entries is not `done`; an issue whose entries are all `done` must close; an issue with an open entry must stay open; an issue with no entry fails.
2. The status of an issue is one block in its body that a tool writes from the record (the entries, their status, the tag that carries the work, the date), between two markers. A comment never holds the current state. A session never edits the block by hand.
3. A workflow of each project (a reusable workflow of podcrates, at a tag) runs on each push to the default branch and each day: it writes the block of each issue, closes an issue whose entries are done (with a comment that names the tag), reopens a closed issue with an open entry, and fails when an open issue has no entry or no block. It uses `GITHUB_TOKEN` with `issues: write`.
4. Each project takes the workflow; podcrates first.

The kinds of issue, each with its rule (from the answers): an external report (a user or a tester; its author reads only that issue, so its block matters most); a COORD message (`COORD-NNN:` in the title) closes on the answer of the other project and its subject, not on the entries of the sender, and its `state:` lines move into the block; a run request (`[gh action] requested`) has no entry of its own and closes when the runs are recorded; a deferred issue (`[DEFERRED]`) stays open with blocked entries; a tracker (its body lists the asks of another project) closes when each ask is done. The State column of `TODO/issues.md` becomes generated, or leaves. A session account that cannot start a workflow relies on the daily schedule, and on each push where the account can start one.

## Prove

```sh
cargo test -p pod-todo
python3 -I scripts/issue-sync.py --self-test
```

## Done

2026-11-15, partial: the check, the block, the sync and the workflow of
podcrates are in (calls C692 to C698); the take of each project is left.

- The kinds (`crates/pod-todo/src/issues.rs`, C692): report, coord,
  request, deferred and tracker from the title, or from the column `Kind`
  of the map; pull from the line of pull requests. `TODO/issues.md` has the
  column `Kind` for each row. `read_map` reads the columns by the header,
  and the paragraph of a bold head as its entries.
- The rules (`cargo todo check`, C693): a report, a deferred issue or a
  tracker names one entry or more, and is open in `TODO/github.txt`
  exactly when one entry is not done. The rows that they found (C698):
  #1 is closed in the record; #124, #125 and #131 are coord.
- The block (`cargo todo issues --block N`, `--json`;
  `crates/pod-todo/src/block.rs`, C694, C695): the kind, the state, each
  entry with its status, its title and its tag, and the date of the
  record, between `<!-- pod-todo:state -->` and
  `<!-- /pod-todo:state -->`. Each done entry of the map gets a tag.
- The sync (`scripts/issue-sync.py`, C696, C697): the block written or
  replaced (the rest of the body kept), a close with one comment, an open
  again, `--dry-run`, the guard of the ruling "Strangers", and a failure
  on drift that it cannot fix. `.github/workflows/issue-sync.yml`: each
  push to `main`, each day, by hand (`dry_run`), and `workflow_call` with
  the input `podcrates_ref`; the dry run, then the sync.
- Tests: `cargo test -p pod-todo --lib`, 46 unit tests passed (15 new in
  `issues` and `block`); `python3 -I scripts/issue-sync.py --self-test`,
  16 checks passed. Plants: `issues-closed-with-an-open-entry`,
  `issues-open-with-each-entry-done`, `issues-report-with-no-entry`,
  `issues-block-with-no-end-marker` (group `record`),
  `issue-sync-edits-a-stranger`, `issue-sync-dry-run-writes`,
  `issue-sync-drops-the-body` (group `agent`), each caught.

Left: the first run of `issue-sync.yml` on `main` (a dispatch with
`dry_run` first, then the sync, which closes #1 on GitHub); then a COORD
issue `(to all)` that names the tag, and the take of podssh, podnet,
podrunner and podvm (`docs/session-protocol.md`, item 5): each adds the
column `Kind` where a title does not give the kind, fixes the rows that the
rules find, and calls the workflow. The State column of the map can then
become the state alone.

The same day, the dry run of `issue-sync.yml` on GitHub (run 43762153730, PodUtils/podcrates#190): 171 issues would get the block, #1 would close with a comment, 14 closed issues of a tester outside the team stay as they are, and the run failed on #190 alone, which the record did not map yet. A session opens each request and message before its record can map it, and a request freezes `main`, so an unmapped issue younger than `GRACE_DAYS` (3) is now a note, not a fault. The run would also have opened #189 again: a session closed it by hand before the record did. A session closes an issue through the record; the sync closes it on GitHub.

The same day, `adoption.yml` run 43762137913 at `bf13591` failed for podssh and podnet: each takes `pod-todo` of `main` in its trial, and the new rules of the issues found drift in both records (podssh: 17 problems, such as closed reports with open entries; podnet: 8). A new rule of a shared checker must not fail each consumer at once. The rules are now on only where `TODO/todo.toml` says `issue_rules = "on"` (podcrates says so); a consumer turns them on when it takes the sync, after it repairs its map. The drift that the rules found is in the hand-off of the next tag.

# T-704: `podlab`: the usage errors of clap in the form of `pod_manual::error::fault`

**Source:** T-700 (a finding of part 1).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The help and the manual of `podlab` come from the model of `pod-manual`,
but its usage errors come from the text of clap:
`podlab man --roff --json` writes "error: the argument '--roff' cannot be
used with '--json'" and a usage line, then exits 2. The text is not in the
form "OPTION: what is wrong; fix: what to do" (the ruling "The text of a
command line" and part 14 of T-700), and no check of `pod-manual` reads
it.

## Premise

- Read: `crates/pod-lab/src/bin/podlab.rs`, `crates/pod-manual/src/error.rs`.
- Measured: the output of `podlab man --roff --json` (a `podlab` of the
  local branch `manual`).

## Approach

Map each kind of `clap::Error` that `podlab` can give (an unknown
argument, a missing argument, a conflict, a bad value, an unknown
command) to `pod_manual::error::fault`, with the option from the context
of the error and a fix from the model. A test gives each kind and checks
the text with `pod_manual::error::check`. The map can move to
`pod_manual::clap` for each clap program.

## Prove

```sh
cargo test -p pod-lab --all-features
```

# T-705: `check-strings.py`: the strings of Mach-O and PE binaries

**Source:** T-700 (a finding of part 1).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`scripts/check-strings.py` reads the section `.rodata` of an ELF file
only. The consumers release binaries for macOS and Windows too (podssh,
podnet), and the ruling "The text of a command line" asks for a check of
the strings of each release binary.

## Premise

- Read: `scripts/check-strings.py`, the targets of `docs/design.md`,
  section 7.
- Not measured: the sections of a Mach-O and a PE binary of the static
  probe.

## Approach

Read the sections of the string literals of Mach-O (`__TEXT,__cstring`,
`__TEXT,__const`) and of PE (`.rdata`), with the same rules and the same
plant. The static job runs the check on the static probe of each target.

## Prove

```sh
python3 -I scripts/check-strings.py --plant /bin/ls
```

# T-714: `pod-hostprobe`: the rows of the socket classes of podssh and podnet (bind alone, listen, UDP, raw and packet sockets, the loopback)

**Source:** T-701 (the profiles `listen-denied`, `udp-denied`, `raw-denied` and `no-loopback` of `pod-lab`).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod-lab` observes five facts of the socket classes of podssh and podnet
only from inside a lab (`LabFact`): a TCP bind of `127.0.0.1:0` alone,
`listen(2)` after that bind (`EACCES` or `EPERM`), a UDP socket and its
connect of `AF_INET` and `AF_INET6`, a raw socket of `AF_INET` and a
packet socket (`EPERM`), and a TCP connect of `127.0.0.1` with no
loopback (`ENETUNREACH`). The one socket row of `pod-hostprobe`,
`bind(127.0.0.1:0)+listen`, cannot tell a refused bind from a refused
listen, and a fresh network namespace still takes the bind. A check of a
report gives `unseen` for each part, so a host that a user reports cannot
show the classes.

## Premise

- Read: `facts.rs` of `pod-lab` (the measurements; T-714 removes it),
  `crates/pod-hostprobe/src/probes/access.rs` (`p_tcp_listen`).
- Measured: in a fresh network namespace of Linux 6.18, `bind(127.0.0.1:0)`
  and `listen` pass, and `connect(127.0.0.1:1)` gives `ENETUNREACH`.
- Not measured: the rows on a host whose policy refuses `listen` alone.

## Approach

Add census rows, each in its own child, with the errno: `bind(127.0.0.1:0)`,
`listen after bind(127.0.0.1:0)` (a skip where the bind fails),
`socket(AF_INET, SOCK_DGRAM)+connect`, `socket(AF_INET6, SOCK_DGRAM)+connect`
(`EAFNOSUPPORT` is a denial), `socket(AF_INET, SOCK_RAW)`,
`socket(AF_PACKET, SOCK_RAW)` and `connect(127.0.0.1:1)` (its errno in the
reason). Then move the `LabFact`s of these parts to `Observe::Row` in
`crates/pod-lab/src/table/parts.rs`. The JSON Schema of the report takes
the new names. Do it with T-693, which adds the rows of `bind-denied`.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
cargo test -p pod-lab --all-features
```

## Done

2026-11-16, commits 30aa8977, 7defab02, 3d63ff89 and the next one (local branch `rows`); calls C732 to C735.

- Seven census rows of `pod-hostprobe`, each in its own probe child
  (`src/probes/sockets.rs`): `bind(127.0.0.1:0)`, `listen after
  bind(127.0.0.1:0)` (a skip where the bind fails),
  `socket(AF_INET, SOCK_DGRAM)+connect` and
  `socket(AF_INET6, SOCK_DGRAM)+connect` (the errno of the step;
  `EAFNOSUPPORT` with no IPv6), `socket(AF_INET, SOCK_RAW)` (ICMP),
  `socket(AF_PACKET, SOCK_RAW)` and `connect(127.0.0.1:1)` (no wait over
  2 s; `ECONNREFUSED` is `ok` with the errno in the reason). New errno
  names and constants: `ENXIO`, `ENETUNREACH`, `ECONNREFUSED`,
  `EINPROGRESS`, `EISCONN`, `EAFNOSUPPORT`.
- `pod-lab`: `bind-allowed`, `listen-refused`, `udp-refused` (also of
  `proxy-only`), `raw-refused`, `loopback-absent` and `tcp-connect-refused`
  of `bind-denied` read the rows; the lab facts `BindAllowed`,
  `ListenRefused`, `UdpRefused`, `RawRefused`, `NoLoopback` and
  `InetConnectRefused` and `src/facts.rs` are gone. T-693 is `partial`:
  its connect row is in.
- Tests and plants: see T-745.

# T-715: `pod-hostprobe`: the rows of the file classes of podssh (absent paths, the terminal, the lines of the ids, `HOME`, read-only mounts)

**Source:** T-701 (the profiles `no-ptmx`, `no-passwd-entry`, `noexec-home`, `no-proc` and `ro-etc-ssl` of `pod-lab`).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod-lab` observes these facts only from inside a lab (`LabFact`): a path
that does not exist (`/dev/pts`, `/proc/self/exe`), no controlling
terminal (`tty_nr` of `/proc/self/stat`), `/dev/tty` that opens and has
no data, no line of the uid in `/etc/passwd` and of the gid in
`/etc/group`, `HOME` writable on a `noexec` mount, and `/etc/ssl` on a
read-only mount. A check of a report gives `unseen` for each part.

## Premise

- Read: `facts.rs` of `pod-lab` (T-714 removes it), `crates/pod-hostprobe/src/identity.rs`,
  `crates/pod-hostprobe/src/writable.rs`.
- Not measured: a host with no `/proc` (the probe children of
  `pod-hostprobe` start through `/proc/self/exe`, so a row there needs a
  measurement in the probe process itself).

## Approach

Add rows that read the facts of the probe process: `stat(/dev/pts)`,
`readlink(/proc/self/exe)` (in the probe process, not a child),
`tty_nr` and `open(/dev/tty, O_NONBLOCK)+read`, the lines of the ids
(ok with the uid and the gid in the reason), `statfs(HOME)` (`ST_NOEXEC`,
and a new file) and `statfs(/etc/ssl)` (`ST_RDONLY`). Then move the
`LabFact`s to `Observe::Row` in `crates/pod-lab/src/table/parts.rs`.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
cargo test -p pod-lab --all-features
```

## Done

2026-11-16, commits 30aa8977, 7defab02, 3d63ff89 and the next one (local branch `rows`); calls C732 to C735.

- Eight census rows (`src/probes/files.rs`): `stat(/dev/pts)`,
  `readlink(/proc/self/exe)` (in the probe process: `Kind::Here`,
  `Probe::measure`), `tty_nr of /proc/self/stat`,
  `open(/dev/tty, O_NONBLOCK)+poll` (no read), `line of getuid() in
  /etc/passwd`, `line of getgid() in /etc/group`,
  `creat($HOME/.pod-hostprobe)` (with `noexec`) and `statfs(/etc/ssl)`.
  A row of a fact gives `ok` with `KEY VALUE` items (`verdict::items`,
  `Outcome::value`).
- `pod-lab`: `ptmx-absent`, `no-ctty`, `tty-opens`, `no-id-lines`,
  `home-noexec`, `proc-absent` and `etc-ssl-read-only` read the rows with
  `Expect::Value`; the lab facts `Absent`, `NoControllingTerminal`,
  `TtyOpens`, `NoPasswdEntry`, `HomeNoexec` and `ReadOnlyMount` are gone.
  `/dev/net/tun` keeps its row of the machine tier.
- Tests and plants: see T-745.

# T-716: `pod-lab`: the labs of the network classes of podssh and podnet (podnet's hand-off)

**Source:** T-701; PodUtils/podssh#268, PodUtils/podnet#585.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The table of `pod-lab` names six network classes whose parts no lab of
the crate holds: `proxy-tls-reterminate` (the proxy shows its own CA for
some names; `CONNECT host:22` gets 200 and then no byte),
`proxy-per-name` (200 for one name and 504 for another),
`sni-allowlist` (a reset after a ClientHello with a name not on the list,
or with no name), `no-proxy-no-dns` (no resolver; only IP literals
connect), `ws-upgrade-refused` (the proxy refuses the WebSocket upgrade)
and `ipv6-only` (no IPv4 route). With `proxy-only` of T-692, each part is
`Observe::Nothing`: no row of `pod-hostprobe` observes it, and
`podlab run` refuses each one (exit 125). podnet offered to send the
network profiles as data in the form of the table (PodUtils/podnet#585).

## Premise

- Read: `crates/pod-lab/src/table/parts.rs`, PodUtils/podnet#585 (the
  CI jobs `restricted-host` and `no-loopback` of podnet), `pod-netlab`.
- Not measured: a proxy or a route out in a network namespace of a user
  namespace on a runner.

## Approach

Take podnet's hand-off (the parts of each class as data). For each part,
a probe row where a probe can observe it from the host (a CONNECT through
`HTTPS_PROXY` with its status, the CA of a TLS handshake through the
proxy, a lookup of a name, a TCP connect to an IPv4 and an IPv6 literal,
a ClientHello with and with no SNI), each skipped where the host has no
proxy or no network. The lab: a network namespace with a proxy of the lab
on its loopback (`pod-netlab`), for the parts that need no outside
network; the others stay in the live jobs of podnet. Ask podnet by a COORD
issue for the hand-off.


Podnet's data (PodUtils/podnet#592): `PodUtils/podnet:docs/lab-profiles/` at `dbd432c`, one file for each of the six classes, in the form of `crates/pod-lab/src/table/`, each part with the way a lab can hold it (no root, a user namespace, root only, a stand-in proxy) and the podnet code it cites. The parts that podnet did not measure are marked "assumed". Take them into the table; say what changes.

## Prove

```sh
cargo test -p pod-lab --all-features
sh scripts/ci/userns-tests.sh
sh scripts/plant-each.sh --group lab
```

## Done

2026-11-16, commits fbc0eead, 03fae0c6, 8af451f3 and the next one (local
branch `net716`); calls C725 to C729.

- `crates/pod-lab/src/net.rs` and `src/net/`: the network lab
  (`Hold::LabNet(&Net)`, `LabFact::Net(NetFact)`). A network namespace with
  no route out, in the user namespace of the mounts, its loopback up; a
  stand-in process (two forks, a pidfd of the lab, one thread for each
  connection) with a `CONNECT` proxy on `127.0.0.1:3128` and a TLS server
  on port 443; two CAs made for each run (the pure provider of `pod-tls`,
  rcgen); `SSL_CERT_FILE` and the variables of a proxy for the command;
  the check of each fact from inside before the command.
- How each profile is held, each with no root (a user namespace; as root a
  network namespace alone):
  - `proxy-only`: no direct route (`ENETUNREACH`); the stand-in proxy with
    the made-up credential `podlab` (407 with none), the ports 443, 80 and
    8443 (403 for port 22); UDP refused by the seccomp rules of
    `udp-denied`. The credential is in `.github/secrets-allow.txt`.
  - `proxy-tls-reterminate`: the proxy terminates TLS of `listed.test`
    with its CA (in `SSL_CERT_FILE`), passes `other.test` to the CA of the
    server, answers 200 and then no byte on port 22.
  - `proxy-per-name`: 200 for `listed.test`, 504 for `other.test`, a reset
    for `192.0.2.1`.
  - `sni-allowlist`: no proxy; the server at `192.0.2.0/24:443` resets a
    ClientHello for another name or with no name. Not held: the filter on
    each address (T-747).
  - `no-proxy-no-dns`: no proxy; `/etc/resolv.conf` with no server,
    `/etc/hosts` with `localhost`, `hosts: files dns`; TLS to
    `192.0.2.1:443` checks the address.
  - `ws-upgrade-refused`: the proxy terminates TLS of `listed.test`, gives
    200 to a plain `GET` and 403 to an upgrade.
  - `ipv6-only`: `fd00:6c61:62::1` on the loopback, no IPv4 address but
    the loopback. Held on a kernel with IPv6 (a runner of GitHub). This
    host has no IPv6 (`socket(AF_INET6)` gives `EAFNOSUPPORT`): the run
    refuses it with that reason, and the test checks the refusal. The held
    path is not measured here. Not held: an IPv6 device with a default
    route (T-747).
  - Not held here: a route out of a lab to the real network (T-746 for
    the proxy classes, T-747 for the direct classes).
- The answer to podnet: what changed from
  `PodUtils/podnet:docs/lab-profiles/` at `dbd432c` (C729). The needs became lab facts; their rows are T-745.
  The names `good.lab` and `bad.lab` are `listed.test` and `other.test`;
  `192.0.2.1` and `fd00:6c61:62::1` stay. `source` is `podssh, podnet` for
  the five classes of podssh. `tls-reterminated` keeps podnet's two
  observations and adds that the other CA does not take the chain.
  `ssh-port-silent` waits 1 s, not 5 s. `answer-per-name` takes podnet's
  reset of an IP literal; `sni-reset` podnet's listed name that passes;
  `upgrade-refused` podnet's plain request that passes (403 for the
  upgrade); `no-ipv4-route` podnet's `ENETUNREACH` and the loopback that
  stays. `no-resolver` checks that `/etc/resolv.conf` names no server and
  that `127.0.0.1:53` refuses a TCP connect, not a query of the server of
  the file. `literal-reaches` is TLS to `192.0.2.1:443`, not `1.1.1.1`.
  `ipv6-reaches` reaches the address on the loopback, with no dummy
  device. Each part that podnet marked assumed ends its text with
  "Assumed: WHAT" (C727): `tls-reterminated`, `ssh-port-silent`,
  `answer-per-name` (the 504), `sni-reset`, `literal-reaches`,
  `upgrade-refused`, `ipv6-reaches`. `ipv6-only` gets the about "no IPv4
  route; IPv6 reaches out".
- Tests: 30 unit tests (the table: one network lab for each class, the
  assumed parts; the head of HTTP, the server name of a ClientHello of
  rustls, `nsswitch.conf`); 6 of the binary (1 ignored), 4 of
  `tests/cli.rs`; `tests/lab.rs` 26 cases, each as root and as uid 65534
  (52 lines "ok"), with `tests/lab/net.rs`: each network class with a
  payload that reads `HTTPS_PROXY` and `SSL_CERT_FILE`, then the removal of
  the certificate file. `scripts/ci/userns-tests.sh`: passes, no skip.
- Plants (group `lab`): 10 new (`lab-proxy-credential-ignored`,
  `lab-proxy-own-ca-dropped`, `lab-silent-port-answers`,
  `lab-sni-filter-open`, `lab-upgrade-passes`, `lab-literal-reset-dropped`,
  `lab-resolver-file-kept`, `lab-outside-address-everywhere`,
  `lab-proxy-variable-unset`, `lab-cert-file-left`), three patches written
  again, one EXPECT changed; `plant-each.sh --group lab`: 33 caught;
  `--apply`: 0 stale.
- Static: `podlab` for `x86_64-unknown-linux-musl` (cargo zigbuild,
  `SOURCE_DATE_EPOCH`): `check-static.sh`, `check-strings.py` and
  `check-man.sh` pass; the static binary holds each network lab here but
  `ipv6-only`.
- `man/podlab.1` regenerated; `LANES.md`: the network classes are held
  (stand-ins) in the lanes of podssh and podnet; the README has "A network
  lab". T-702 (the installer) can now run in the network labs (C711).
- Findings: T-745 (the probe rows), T-746 (a way out through the stand-in
  proxy), T-747 (the direct classes on each address).

# T-745: `pod-hostprobe`: the probe rows of the network classes (a CONNECT through the proxy, the CA of a handshake, a lookup, a direct connect, a ClientHello)

**Source:** T-716 (the part of its Approach that a probe of the host observes).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The network labs of `pod-lab` measure each fact of a network class from
inside, through the stand-ins (`LabFact::Net`). A check of a report of a
host (`podlab check PROFILE`) gives `unseen` for each part of
`proxy-only`, `proxy-tls-reterminate`, `proxy-per-name`, `sni-allowlist`,
`no-proxy-no-dns`, `ws-upgrade-refused` and `ipv6-only`: no row of
`pod-hostprobe` observes a proxy, a resolver or a route. A user cannot
show that a host is of a class.

## Premise

- Read: `crates/pod-lab/src/net/measure.rs` (the facts), the Approach of
  T-716.
- Not measured: a row on a host with a real proxy, with no resolver, or
  with no IPv4 route.

## Approach

Rows of `pod-hostprobe` that observe the host, each skipped where the host
has no proxy (`HTTPS_PROXY`) or no network, each with a time limit: a
`CONNECT` through `HTTPS_PROXY` to a name and port of the settings, with
its status; the issuer of the leaf of a TLS handshake through the proxy;
a lookup of a name; a TCP connect to an IPv4 and an IPv6 literal, with the
errno; a ClientHello with a name and with none, and a reset. The names and
the addresses are settings of the probe, as a real host needs real ones.
Then the facts of the parts whose row a host gives move to `Observe::Row`,
and the lab keeps its stand-ins for its own check. The JSON Schema of the
report takes the new names.

## Decision

C735: no row reaches the network. This entry adds the rows that read what a host shows of its way out with no packet out; the rows that send a packet through a proxy or to a server are T-751, behind a setting of the caller that is off by default.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
cargo test -p pod-lab --all-features
```

## Done

2026-11-16, commits 30aa8977, 7defab02, 3d63ff89 and the next one (local branch `rows`); calls C732 to C735.

- Five census rows that read the host with no packet past the loopback
  (`src/probes/network.rs`): `getenv(HTTPS_PROXY)` (the first of
  `https_proxy`, `HTTPS_PROXY`, `all_proxy`, `ALL_PROXY`: set, variable,
  scheme, credential 0 or 1, port; no host and no credential in the
  reason), `getenv(SSL_CERT_FILE)+read` (the certificates of the file),
  `read(/etc/resolv.conf)` (the `nameserver` lines; with none, a TCP
  connect to `127.0.0.1:53`), `read(/proc/net/route)` and
  `read(/proc/net/ipv6_route)` (a default route that is up and no reject
  route; `ipv6 absent` where the kernel has none). 88 rows in all; the
  JSON Schema of the report names each one (schema 1); the example
  `valid-host-classes.json`.
- `pod-lab`: the parts `proxy-variable` (`proxy-only`,
  `proxy-tls-reterminate`, `proxy-per-name`, `ws-upgrade-refused`),
  `no-proxy` (`sni-allowlist`, `no-proxy-no-dns`) and `cert-file`
  (`proxy-tls-reterminate`); `direct-refused`, `no-resolver` and
  `no-ipv4-route` read the rows. `Expect::Value`, `Expect::Shows` and
  `Observe::LabCheck` (C733): the connect out of the lab and its lookup
  stay as checks of the lab beside the rows. `NetFact::LoopbackReaches` is
  gone. The network lab sets its variables in the environment of the lab
  process before it measures (C734). `podlab list` and `man/podlab.1`
  follow.
- Tests: 160 unit tests of `pod-hostprobe` (the items of a reason, the
  field `tty_nr`, the lines of an id, the items of a proxy URL, the
  certificates, the `nameserver` lines, the default routes, the kinds of
  the rows); `tests/host_rows.rs` (no libtest): each row against what the
  test reads itself, as root and again as uid 65534 (a raw and a packet
  socket `EPERM`, a file in a `HOME` of root `EACCES`), also in
  `scripts/ci/userns-tests.sh`; `tests/children.rs`: 88 rows, the report
  reads back. `pod-lab`: 45 unit tests, 13 of them in `src/check/rows.rs`
  (a made-up report of each changed part through the JSON);
  `tests/lab.rs` each case as root and as uid 65534, each lab holds.
- Plants: `hostprobe-listen-row-measures-the-bind`,
  `hostprobe-connect-reset-denied`, `hostprobe-tty-nr-field-shifted`,
  `hostprobe-proxy-host-in-reason`, `hostprobe-route-reject-default`,
  `hostprobe-proc-row-in-a-child`, `lab-check-shows-fails`,
  `lab-check-labcheck-in-report`, `lab-check-value-missing-holds`; the
  patch and the EXPECT of `lab-proxy-variable-unset` written again.
  `plant-each.sh --group hostprobe`: 22 caught; `--group lab`: 36
  caught; `--apply`: 0 stale. `scripts/ci/userns-tests.sh` passes as root
  (each case again as uid 65534), with no skip.
- Not here: the rows that send a packet out (T-751); the row of a default
  route of IPv6 for `ipv6-reaches` (T-747).

# T-746: `pod-lab`: a way out through the stand-in proxy of a proxy class, for the live lanes of the consumers

**Source:** T-716 (the network labs have no route out; PodUtils/podssh#268 and PodUtils/podnet#585 name the live commands of each class).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

A network lab of `pod-lab` has no route out: a command reaches only the
stand-ins. The lanes of podssh (`podssh ssh` to GitHub through its relay)
and of podnet (`podnet tunnel --quick`, `warp proxy`) need the real
network through the proxy of the class, as the hosts of their users give
it: a real proxy-only host passes a `CONNECT` to a name that it allows.
In the lab such a name gets the answer of a name that is not on the list.

## Premise

- Read: `crates/pod-lab/src/net/standin.rs`, `crates/pod-lab/src/net/proxy.rs`;
  podnet's form in `PodUtils/podnet:docs/lab-profiles/proxy-tls-reterminate.md`
  at `dbd432c` (the proxy outside the namespace on a unix socket, a
  forwarder inside).
- Not measured: a forwarder from a network namespace of a user namespace
  to a unix socket of the host on a runner.

## Approach

An option of `podlab run` (`--way-out`) for the proxy classes: the lab
starts a second stand-in before it enters the network namespace; it
listens on a unix socket of a new directory of the temporary directory and
dials the real network for each `CONNECT` that the rules of the class pass
(a name of the settings, a port of the class). The stand-in proxy in the
namespace splices each such `CONNECT` through the unix socket. The rules of
the class (the credential, the ports, 403, 504, a reset, the silent port,
the CA of the proxy for a listed name) stay in the stand-in proxy. A test
runs a listener of the test outside the lab and reaches it from inside
through the proxy alone; a direct connect still gives `ENETUNREACH`.

## Prove

```sh
cargo test -p pod-lab --all-features --test lab
```

## Done

2026-11-16. `podlab run --way-out` (`Options::way_out`), for a profile with a stand-in proxy alone. The lab starts the process of the way out before its network namespace (`crates/pod-lab/src/net/out.rs`): it dials directly, or through the proxy of the host (the variables in the order of curl) with its credential. The stand-in proxy applies the rules of its class, then asks the way out for each `CONNECT` to a name that is not of the lab (`is_lab_name`) on a socket pair, and gets the descriptor of the connected stream (`net/pass.rs`, `SCM_RIGHTS`); where the class terminates TLS, it checks the real server with the roots of the host and shows a leaf of the CA of the lab (`net/relay.rs`; `pod-tls` takes the feature `rsa` for a real chain). The command and the arguments of the lab never hold the proxy of the host; `podlab run --way-out` and each serving process of the lab are not dumpable. Found and fixed: a direct way out dialed a name that the resolver of the host gives the loopback, so a command of the lab reached the services of the host; it now refuses a loopback or unspecified address after the lookup (test `a_direct_way_out_does_not_dial_the_loopback_of_the_host`, plant `lab-way-out-dials-the-host`). Found and fixed: the help of `--way-out` had a sentence of 30 words, which the text rules of `pod-manual` refused; the manual is generated again. Tests: `tests/lab/way_out.rs` runs a stand-in proxy of "the host" with a made-up credential and two servers on the loopback of the test; through each of `proxy-only`, `proxy-per-name`, `proxy-tls-reterminate` and `ws-upgrade-refused` the command reaches them by the proxy alone. Here (root, kernel 6.18): `cargo test -p pod-lab --all-features` (50 unit tests, the binary 7, `cli` 4, `lab` as root and again as uid 65534: each case ok, the four way-out cases ok).

# T-747: `pod-lab`: the direct network classes on each address: an SNI filter by `nf_tables`, an IPv6 device with a default route

**Source:** T-716 (C729: the parts that the lab holds at its own addresses only).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`sni-allowlist` filters the ClientHello at `192.0.2.0/24:443` alone: a
command that connects to another address gets `ENETUNREACH`, not a reset.
`ipv6-only` has its address on the loopback with no IPv6 default route, so
a program that reads the routes (podnet's `pod_dns::route::has_default_route`)
sees no IPv6 route out. podnet's data names the full forms: `nf_tables` in
the namespace that redirects each TCP connect to port 443 to the filter
(`PodUtils/podnet:docs/lab-profiles/sni-allowlist.md`), and a dummy or TUN
device with `fd00:6c61:62::2/64` and an IPv6 default route
(`PodUtils/podnet:docs/lab-profiles/ipv6-only.md`), at `dbd432c`.

## Premise

- Read: podnet's two files; `crates/pod-lab/src/net/setup.rs`.
- Not measured: `nf_tables` and a dummy device in a network namespace of
  a user namespace on a runner; this host has no IPv6 in its kernel.

## Approach

In the network namespace, before the lab leaves the user namespace that
owns it: a netlink socket makes a dummy device with the IPv6 address and a
default route through it (`RTM_NEWLINK`, `RTM_NEWADDR`, `RTM_NEWROUTE`),
and `nf_tables` rules redirect each TCP connect to port 443 to the
stand-in filter (`NFT_MSG_NEWTABLE`, a `nat` chain of the hook `output`).
Where the kernel refuses `nf_tables` in a user namespace, the part says so
and the lab keeps the filter at its own addresses. A test connects to an
address that is not of the lab and gets the reset of the filter. With
the default route in the lab, `ipv6-reaches` also reads the row
`read(/proc/net/ipv6_route)` with `Expect::Value { key: "default", value:
"1" }` beside its lab fact (C735): the lab cannot hold that row now.

## Prove

```sh
cargo test -p pod-lab --all-features --test lab
```

## Done

2026-11-16, `7a6ddbe` (with the plants `30902f9`, `683ca7c`). The Approach
changed for the filter (call C764): a local route of `0.0.0.0/0` on the
loopback of the lab (`RTM_NEWROUTE`, table `local`), not `nf_tables`;
`Net::each_v4`. A ClientHello to port 443 of each IPv4 address reaches the
stand-in filter; another port gets `ECONNREFUSED`. `ipv6-only` makes the
dummy device `lab0` (`RTM_NEWLINK`) with `fd00:6c61:62::2/64`
(`RTM_NEWADDR`, no duplicate address detection) and the IPv6 default route
through it (`RTM_NEWROUTE`); the part `ipv6-reaches` reads the row
`read(/proc/net/ipv6_route)` with `default` 1. The netlink requests are in
`crates/pod-lab/src/net/link.rs`, with three unit tests. The lab checks
`NetFact::HelloElsewhere` at `198.51.100.7:443` (the listed name passes,
no name is reset); the payloads of `tests/lab/net.rs` check the other
address and the IPv6 default route on a device that is not the loopback.
Here: `cargo test -p pod-lab --all-features` passes as root and as uid
65534 (`ipv6-only` refuses here: no IPv6 in this kernel). CI at `bd2eef6`
(job `test`, `scripts/ci/userns-tests.sh`): "ipv6-only: ok" and
"sni-allowlist: ok" on the runner. Plant `lab-sni-filter-lab-addresses-only`
(the route left out) is caught by the check of `sni-reset`.

# T-751: `pod-hostprobe`: the rows of the network classes that send a packet out, behind a setting of the caller that is off by default

**Source:** T-745 (C735: no row reaches the network by default).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

A check of a report gives `unseen` for each part of a network class whose
fact needs a packet out: `proxy-reaches`, `proxy-credential` and
`port-refused` of `proxy-only`, `tls-reterminated` and `ssh-port-silent`,
`answer-per-name`, `sni-reset`, `literal-reaches`, `upgrade-refused` and
`ipv6-reaches`. The rows of T-745 read what a host shows with no packet
out (the variable of a proxy, the certificate file, the resolver, the
default routes). The lab measures the other facts through its stand-ins
(`LabFact::Net`). A host of a user cannot show them in a report.

## Premise

- Read: `crates/pod-lab/src/net/measure.rs` (the facts through the
  stand-ins), `crates/pod-hostprobe/src/probes/network.rs` (the rows with
  no packet out), C735.
- Not measured: a row through a real proxy, a real resolver or a real SNI
  filter.

## Approach

A setting of the caller (`Settings::network`, off by default) with the
names, the ports and the addresses of the rows, as a real host needs real
ones. With it, rows of the census, each in its child with a time limit:
a `CONNECT` through `HTTPS_PROXY` to a name and a port, with its status;
the same with no credential; the issuer of the leaf of a TLS handshake
through the proxy (the name of the CA, not the chain); a lookup of a name;
a TCP connect to an IPv4 and an IPv6 literal, with the errno; a
ClientHello with a name and with none. With no setting, each row is a skip
that names the setting. `podlab check` takes the setting as an option, and
the parts of the network classes read the rows; the lab keeps its
stand-ins as `Observe::LabCheck`.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
cargo test -p pod-lab --all-features
```

## Done

2026-11-16. Part 1: `pod-hostprobe`: `Settings::network` (`Network`: a name and its port, another name, a closed port, an IP literal, a time limit), off by default; nine census rows of `Kind::Network` (`probes::NETWORK_ROWS`, `crates/pod-hostprobe/src/probes/send.rs`): four `CONNECT` rows through the proxy of the host (with and with no credential, another name, a literal), the closed port with an SSH banner, three TLS rows (a ClientHello of TLS 1.2 with no TLS library, `probes/send/hello.rs`; the certificate of `SSL_CERT_FILE` that issued the chain), and a lookup. With no setting each row is a skip that names it, and no child runs; the spawner gives the targets in `POD_HOSTPROBE_NETWORK` and drops that variable of the caller. The schema names the rows. Tests: `probes::send::tests` (the setting through the variable, the URL of a proxy and a reason with no host or credential, a `CONNECT` on the loopback with and with no credential, the end of a `CONNECT` with no status, the chain across records, the issuer in a PEM file, base64) and `the_rows_that_send_a_packet_are_off_by_default` (plant `hostprobe-network-rows-on-by-default`). Here: `cargo test -p pod-hostprobe --all-features` (174 unit tests). Part 2: `pod-lab`: the parts of the network classes that need a packet out read these rows (`crates/pod-lab/src/table/network.rs`): `proxy-reaches` (`status 200`, `hello 1`), `proxy-credential` (407), `port-refused` (403), `tls-reterminated` (`issuer file` for the name, `hello 1` for the other), `ssh-port-silent` (200, `bytes 0`), `answer-per-name` (200, 504, `end reset` for the literal), `sni-reset` (`hello 1`, then `end reset` for the other name and for no name), `literal-reaches` and `ipv6-reaches` (`hello 1` to the literal); the facts of the stand-ins stay beside them as `LabCheck`. `upgrade-refused` has no row; `no-resolver` keeps its rows with no packet out (a part holds only when each row holds, and the lookup is no fact of the class). A lab measures the rows against its stand-ins (`net::lab_targets`: `listed.test:443`, `other.test`, port 22, the address outside of IPv4 or IPv6). `podlab check PROFILE --network NAME:PORT` (`--network-other`, `--network-literal`, `--network-closed`) runs them on this host; with no option they are skips that name the setting. Tests: `check::rows::the_rows_that_send_a_packet_out_decide_the_network_parts` (holds, fails, unseen with no row and with a skip, through a report), `tests/cli.rs` `the_targets_of_the_rows_that_send_a_packet_out`, and the lab: each network class holds with the rows measured inside (TLS 1.2 hellos to the stand-ins included). Here (root, kernel 6.18): `cargo test -p pod-hostprobe --all-features` (174 unit tests), `cargo test -p pod-lab --all-features` (51 unit tests, the binary 7, `cli` 5, `lab` as root and as uid 65534: each case ok). The pod-manual model of `podlab` gives the three `requires` of the targets; the manual is generated again.

# T-723: `pod-todo`: a kind `reference` for an issue that holds no work (PodUtils/podvm#435)

**Source:** PodUtils/podvm#435 (COORD-145 of podvm).
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm took `v0.55.0` and turned the rules of the issues on: 47 of its issues fail as "(report) names no entry". Each is a reference: an issue with the label `reference` that records a captured tree of another repository. It holds no work, stays open while podvm uses the capture, and closes by hand. None of the kinds fits: `report` and `tracker` need an entry, and `coord` or `request` would be a false record.

## Premise

- Read: PodUtils/podvm#435 (its author is a collaborator of the team).
- The label is not in the record, so `pod-todo` cannot read it offline: the title or the column gives the kind.

## Approach

A kind `reference`: the column `Kind` names it, or a title that starts with `[Reference]`. It does not follow its entries, which are notes. The sync writes its block and never closes or opens it.

## Prove

```sh
cargo test -p pod-todo --all-features
python3 -I scripts/issue-sync.py --self-test
sh scripts/plant-each.sh issue-sync-closes-a-reference
```

## Done

2026-11-16. `Kind::Reference` in `crates/pod-todo/src/issues.rs` (`[Reference]` titles and the column), the block says "a reference that holds no work", and `scripts/issue-sync.py` writes only the block of a reference (`BY_HAND`). Tests: `a_reference_needs_no_entry_and_its_entries_are_notes`, and a check of the sync self-test; the plant `issue-sync-closes-a-reference` is caught.

# T-724: `issue-sync.yml` builds `pod-todo` under the caller's `.cargo/config.toml` (PodUtils/podvm#437)

**Source:** PodUtils/podvm#437 (COORD-146 of podvm); podvm's dry run 43770947835.
**Category:** defect
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The reusable workflow `issue-sync.yml` checks out podcrates at `.podcrates`, under the workspace of the caller, and builds `pod-todo` there. Cargo reads each `.cargo/config.toml` from the current directory up, so it took podvm's (`[build] target = "x86_64-unknown-linux-musl"`), and the runner has no musl target: `can't find crate for std`. A caller with a build target, a linker or rustflags in its configuration meets the same.

## Premise

- Measured here: a copy of podcrates under a directory whose `.cargo/config.toml` names a bogus target fails to build `pod-todo` in place, and builds from a directory outside it. Run from outside, rustup does not find `rust-toolchain.toml` either, so the build must name the toolchain.

## Approach

The step builds from `$RUNNER_TEMP` with `--manifest-path`, `--target-dir "$RUNNER_TEMP/pod-todo"`, `RUSTUP_TOOLCHAIN` from `rust-toolchain.toml` of podcrates, and no `CARGO_BUILD_TARGET`, `RUSTFLAGS` or `CARGO_ENCODED_RUSTFLAGS`; the sync reads the binary there.

## Prove

```sh
python3 scripts/check-workflows.py
```

## Done

2026-11-16. The script of the step, run here under a workspace with a bogus target in `.cargo/config.toml` and in `CARGO_BUILD_TARGET`, built `pod-todo` at `$RUNNER_TEMP/pod-todo/release/pod-todo`.

# T-725: `pod-manual`: four gaps that podnet's take found, and false positives of `check-man.sh` and `check-strings.py` (PodUtils/podnet#589)

**Source:** PodUtils/podnet#589 (COORD-094 of podnet: its take of `pod-manual`, podnet T-359).
**Category:** defect
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podnet moved its help and its manual onto `pod-manual` and keeps a workaround in its glue for each gap:

1. `pod_manual::clap::read` leaves the variable of each flag empty (clap's `env = ...`).
2. `clap::read` makes rules that name a positional argument, and `check::model` refuses them (7 rules in podnet).
3. The help of the crate has no command groups and no "start here" block, so podnet's plain `--help` stays clap's.
4. The variable scanner takes any quoted word in the form of a variable (a C constant, a crate name, a hash name): podnet's test needs an exempt list of 7 words.
5. The plant of `scripts/check-man.sh` is vacuous where the planted flag (`--add-door`) is also named in the help of other flags.
6. `scripts/check-strings.py` on podnet's release build fails on 84 runs of the data of `pod-services`, 12 strings "PKCS #9" and "PKCS #12" of libraries, and one run of binary bytes.

The text split of podnet's frozen `src/warp/export/command.rs` needs no port: `pod-warp` did not import that file (`crates/pod-warp/SOURCES`).

## Premise

- Read: PodUtils/podnet#589. Not read: podnet's glue at `9217b0b`, `13b1514`, `36f9621`.

## Approach

Fix each in the crate, with a test that fails before the fix and a plant: the reader takes `env`; a rule that names a positional argument is either kept with the argument in the model or left out with a reason; command groups and a lead block in the model and the help writer; the scanner reads only the calls that read the environment (`env::var`, `var_os`, `getenv`, clap's `env`), not each quoted word; the plant of `check-man.sh` uses a flag name that no text names; `check-strings.py` reads prose only (a work id needs a word around it, `#` after `PKCS` is no issue number) and skips the data that `pod-services` embeds, by a rule that a test proves. podnet drops its workarounds after the tag.

## Prove

```sh
cargo test -p pod-manual -p pod-lab --all-features
python3 -I scripts/check-strings.py --self-test
sh scripts/plant-each.sh --group manual
```

## Done

2026-11-15, commits ab5653eb, 22fcebcc, 50a53e9d and the next one
(local branch `manual2`); calls C713 to C716.

- `clap::read` fills `Flag::env` and the new `Arg::env` from clap's
  `env` (C713). A rule names a positional argument by its value name,
  and `check::model` takes a flag or an argument; a rule with a hidden
  argument is left out. Tests: `tests/clap.rs`
  `the_reader_gives_the_variable_of_each_flag`,
  `a_rule_with_a_positional_argument_passes_the_check_of_the_model`;
  `check::tests::a_rule_may_name_an_argument`.
- `Command::groups` (`Group`) and `Command::lead` (C715): the help, the
  text and the man page show "Start here" and a table for each group
  before the arguments and the options; `check::model` requires each
  command under it in one group. `podlab --help` takes three groups and
  three lead lines; `man/podlab.1` is written again. Tests:
  `check::tests::the_groups_name_each_command_once`,
  `the_help_shows_the_lead_and_each_group`, and the help test of
  `podlab`.
- `scan::variables_read` reads only the calls of `scan::CALLS`, clap's
  `env = "X"` and the constants of `scan::LISTS` (C714); `check::variables`
  counts the variable of each flag and argument of the model as a read of
  the parser. podnet's seven exempt words of a form of a variable are no
  read (`scan::tests::a_word_of_the_form_of_a_variable_is_no_read`).
- `scripts/check-man.sh`: the plant is a flag of a generated name; a
  spelling counts as a word of its own. On podnet's release binary at
  `aa8bae2`: the old script failed its plant (`--add-door`); the new one
  passes, 248 flag spellings. A copy with a vacuous check fails its plant.
- `scripts/check-strings.py` (C716): podnet's release binary at `aa8bae2`
  (`cargo build --release`, 6 min): 97 faults before, 0 after; 64 with no
  data of `pod-services`. `--self-test`: 14 cases (CI, lint job).
- `podlab` for `x86_64-unknown-linux-musl` (cargo zigbuild,
  `SOURCE_DATE_EPOCH`): `check-static.sh`, `check-strings.py` (and
  `--plant`: exit 1) and `check-man.sh` pass; `podlab man --no-pager`: 353
  lines.
- Tests: `pod-manual` 59 unit tests and 9 of `tests/clap.rs`; `pod-lab`
  25, 6 of the binary (1 ignored), 4 of `tests/cli.rs`. Plants: 11 new
  (group `manual`; `plants.yml` installs groff and mandoc); `plant-each.sh
  --group manual`: 19 caught; the three plants of the manual in group
  `lab`: 3 caught.
- Breaking changes of the API: `check::model` takes a rule that names an
  argument; `scan::variables_read` finds no quoted word outside a call;
  `check::variables` reads the variables of the model; new fields
  `Command::groups`, `Command::lead`, `Arg::env` (a struct literal with no
  `..Default::default()` fails to build); the feature `clap` turns on
  `clap/env`. The JSON schema stays 1.
- What podnet can drop after the tag: `fill_env` and the filter of the
  rules in `src/manual/mod.rs`; the words `pod_proxy`, `F_GETFL`,
  `F_SETFL`, `SO_ORIGINAL_DST`, `AF_INET`, `AF_INET6` and `SHA2_256` of
  `EXEMPT` (`TARGET` and `RUST_LOG` stay); and, when it answers `--help`
  from the model,
  `HELP_GROUPS`, `START_HERE`, the help template and the test E1 of
  `src/cli/help.rs`. `check-strings.py` needs no list of podnet: give
  `--data` the `services/` of the tag of the binary.
- Finding: T-726 (clap gives no getter of `requires`: the reader gives
  no `Rule::Needs`).

2026-11-23, podnet's take: podnet took `Command::groups` and `Command::lead` in `c5615d7` (PodUtils/podnet#686, PodUtils/podnet@T-473), and `pod_manual::check::help` runs in its tests.

# T-726: `pod-manual`: the reader of clap gives no `Rule::Needs` (clap's `requires`)

**Source:** T-725 (the read of podnet's glue for PodUtils/podnet#589).
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod_manual::clap::read` gives the rules `OneOf` (a group) and `Excludes`
(a conflict) of a clap tree, but no `Needs`: clap 4.6 has no public getter
of `Arg::requires`. podnet has about 20 flags with `requires` (for
example `--auth-user` needs `--auth-password-file`); its manual and help
do not name these rules.

## Premise

- Read: `clap_builder` 4.6.7 `src/builder/arg.rs` (no `get_requires`),
  podnet `src/cli/opts.rs`, `src/cli/cmd/warp/args.rs` at `aa8bae2`.
- Not measured: the count of the rules of `requires` in podnet.

## Approach

Find each rule by the parser itself: for each flag of a command, parse
the path of the command with the flag alone (and a value, and the
required arguments), and read the arguments that a `MissingRequiredArgument`
error names that the flag added; each gives `Rule::Needs`. A test plants a
`requires` in the sample tree and finds its rule; `check::model` and the
writers already take `Needs`.

## Prove

```sh
cargo test -p pod-manual --all-features --test clap
```

## Done

2026-11-16, commits bf4adf45, 490c93f8, f810430f (local branch
`fix750`); call C737.

- clap 4.6.7 (`Cargo.lock`, the newest in the registry here) has no
  public getter of the requirements of an argument: `Arg` has no
  `get_requires`, `Command` has `get_arg_conflicts_with` alone, and
  `ArgGroup` has no getter of `requires`. A newer clap was not read (no
  network).
- `clap::read` finds each rule by the parser (`src/clap/needs.rs`): a copy
  of the tree with no `env`, no required argument or group, no
  `arg_required_else_help` and no `subcommand_required`; each shown
  argument is given alone after the path of its command (a positional
  after a value of each positional before it, `last` after `--`), with
  each shown possible value, else the first two of `needs::SAMPLES` that
  its parser takes; the arguments that clap's `MissingRequiredArgument`
  names and the base parse does not are its needs. A need of each value
  is `Rule::Needs`; a need of one possible value is `Rule::Needs` with
  `value` (`requires_if`). A need that another need gives is left out; a
  need of a group (no single argument) or of a hidden argument is left
  out. The feature `clap` turns on `clap/error-context` and `clap/usage`.
- `Rule::Needs` has the new field `value` (`Option<String>`; the JSON
  leaves it out when it is empty, schema 1); the sentence is
  `--mode tls needs --cert.`.
- Tests: `tests/clap.rs` `the_reader_gives_each_rule_of_requires` (a
  chain of two needs, `requires_if` on a possible value, a parser of
  addresses, a required positional and one after it, a group and a hidden
  flag left out, a needed flag whose `env` is `PATH`, a command with
  `arg_required_else_help`; the text and the JSON),
  `a_tree_with_no_requires_gives_no_needs`; podlab
  `the_rules_of_the_manual_are_the_rules_of_the_parser` (podlab's parser
  gives its one conflict and no need; a `requires` on `--allow-connect`
  and on the positional `SECTION` gives its rule). `man/podlab.1` does not
  change. Plants (group `manual`): `manual-clap-needs-dropped`,
  `-env-kept`, `-required-kept`, `-help-kept`, `-followed-through`,
  `-value-ignored`; `plant-each.sh --group manual`: 25 caught.
- For the release notes: `pod_manual::clap::read` gives clap's `requires`
  and `requires_if` (on a possible value) as `Rule::Needs`; the help, the
  text and the man page name them ("--user needs --password-file.").
  Breaking: `Rule::Needs` has the new field `value` (a pattern or a
  struct literal names it, or `..`). podnet can read its about 20 rules of
  `requires` in its manual with no glue.
- Finding: T-756 (a `requires` of a group has no form in the model).

# T-737: `podlab run --allow-connect PORT`: the way out to a proxy in `bind-denied` (PodUtils/podssh#278)

**Source:** PodUtils/podssh#278 (COORD-086 of podssh: its lane of PodUtils/podssh@T-791 on `pod-lab` of `v0.56.0`).
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`bind-denied` holds `tcp-connect-refused` with a Landlock ruleset that has no port rule, so each TCP connect fails, the connect to the proxy too. podssh's lane runs commands 2, 5 and 6 there, and each needs a way out. podssh's target host refuses each bind and lets a connect reach its proxy alone: `podssh doctor` gave 19 FAIL ("could not connect to the proxy: Permission denied"), and `podssh ssh` did not reach GitHub.

## Premise

- Read: PodUtils/podssh#278; podssh's runs in nine other profiles passed.

## Approach

`Options::allow_connect` and `podlab run --allow-connect PORT` (once for each port): the ruleset of `bind-denied` gets a rule that lets a TCP connect reach each port. Each bind and each connect to another port still give `EACCES`. The lane of podssh names it.

## Prove

```sh
cargo test -p pod-lab --all-features --test lab
sh scripts/plant-each.sh lab-allow-connect-dropped
```

## Done

2026-11-16. `hold::landlock_tcp(connect)` adds a `LANDLOCK_RULE_NET_PORT` rule with `LANDLOCK_ACCESS_NET_CONNECT_TCP` for each port; the lab process takes the ports as an argument. `tests/lab.rs` (`bind_denied`): a listener outside the lab, a run with its port: the connect to it works, a connect to port 1 and a bind give `EACCES`, as root and as uid 65534. The plant `lab-allow-connect-dropped` is caught. `crates/pod-lab/LANES.md` names the option for podssh.

# T-756: `pod-manual`: the model has no rule "needs one of" for clap's `requires` of a group

**Source:** T-726 (a finding of its work).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

clap's `requires` can name a group (`Arg::requires("out")` with the group
`out` of `--json` and `--text`): the flag then needs one argument of the
group. `pod_manual::clap::read` finds the rule (T-726), but the model has
no form for it (`Rule::Needs` needs each of its names), so the reader
leaves it out and the help, the text and the man page do not name it.

## Premise

- Read: `crates/pod-manual/src/clap/needs.rs` (a missing argument that
  matches no single argument is left out), `crates/pod-manual/src/model.rs`
  (`Rule`).
- Not measured: the count of such rules in podnet, podssh and podvm.

## Approach

A rule of the model for a need of one of several names (a field of
`Rule::Needs`, or a new form), its sentence ("--audit needs one of --json,
--text."), its check in `check::model`, and its JSON field with a default
(schema 1). The probe maps clap's text of a group (`<--json|--text>`) to
the arguments of the group. A test with a `requires` of a group, and a
plant.

## Prove

```sh
cargo test -p pod-manual --all-features --test clap
sh scripts/plant-each.sh manual-clap-needs-group-dropped
```

## Done

2026-11-16, `d038158`, `d441f7b`, `b1da77a`.

- `Rule::Needs` has the new field `one` (`bool`; the JSON leaves it out
  when it is false, schema 1; a JSON with no `one` reads as a need of each
  name). The sentence is `--audit needs one of --json, --text.`, with a
  value `--mode signed needs one of --key, --agent.`. The help, the text,
  the man page, the JSON and `llms-full.txt` show it through
  `Rule::sentence` and the model. `check::model` refuses a need of one of
  less than two names. Call C762.
- The probe (`crates/pod-manual/src/clap/needs.rs`) matches clap's text of
  each group of the command (`<--json|--text>`: a flag as its usage, a
  positional as its value names) to the arguments of the group. A group
  of one argument is a need of that argument; a group with a hidden
  argument is left out; a need that another need gives is left out.
- Tests: `tests/clap.rs` `the_reader_gives_a_need_of_one_of_a_group` (a
  group of two flags, of an option and a positional, of three flags, of
  one flag, with a hidden flag, a `requires_if` of a group, a need
  through another need; each writer, the reader of the JSON,
  `check::model` and `check::flags`),
  `a_need_with_no_field_one_is_a_need_of_each`, `--audit` in
  `the_reader_gives_each_rule_of_requires`; `check::tests`
  `a_need_of_one_of_names_two_or_more`. `cargo test -p pod-manual
  --all-features`: 60 and 13 passed. podlab (`--bin podlab --test cli`):
  7 and 6 passed; its parser has no group need, `man/podlab.1` does not
  change.
- Plant `manual-clap-needs-group-dropped` (the key of a group with no
  angle brackets) is caught; `manual-clap-needs-followed-through` has a
  new patch; `plant-each.sh --group manual`: 25 caught, and
  `manual-man-plant-vacuous` needs groff, which the host of the run did
  not have.
- For the release notes: `pod_manual::clap::read` gives a `requires` of a
  group as a need of one of its arguments ("--audit needs one of --json,
  --text."). Breaking: `Rule::Needs` has the new field `one` (a struct
  literal or a pattern names it, or `..`).

# T-759: `pod-lab`: the stand-in proxy of a network lab reaches a server of the command on the loopback of the lab, with the rules of its class (PodUtils/podssh#282)

**Source:** PodUtils/podssh#282 (COORD-090 of podssh; PodUtils/podssh@T-791).
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podssh ran `podlab run PROFILE -- podssh doctor --quick` in each network
lab of `v0.60.0`: "the stand-in proxy sends each CONNECT to the lab's own
stand-in TLS server, whatever the host and port. A CONNECT to
`127.0.0.1:8443`, where the command itself listened, got 200, and the
listener got no byte. The stand-in is not a relay, so podssh never reaches
the steps that tell these classes apart: the WebSocket upgrade
(`ws-upgrade-refused`); a re-terminated certificate on the relay's name
(`proxy-tls-reterminate`); the filter of SNI (`sni-allowlist`)." Commands
2 to 6 of podssh's lane (`release-short.sh --net`, ssh, cp, serve, pipe, a
session after a kill of its link) cannot run in the network labs. The ask:
"make the lab's proxy reach a server that the command runs inside the lab
[...] The class then acts on the bytes, with each lab's rule applied: the
upgrade refused; TLS re-terminated with the proxy's CA; SNI filtered; no
DNS." podssh then runs its relay role (`podssh relay serve --listen
127.0.0.1:PORT --cert ... --allow-private`) and a throwaway sshd on the
loopback, and its whole lane in each lab with no network.

## Premise

- Read: PodUtils/podssh#282; `crates/pod-lab/src/net/proxy.rs` (a
  `CONNECT` to a name of the lab, the loopback included, gets the stand-in
  server); `crates/pod-lab/src/net/relay.rs` (the splice and the
  re-termination of T-746, with the roots of the host).
- Not measured: a relay of podssh behind the stand-in proxy.

## Approach

An option of `podlab run` (`--serve PORT`, more than one) and of
`Options`: a `CONNECT` to `127.0.0.1:PORT`, `localhost:PORT` or a name of
the lab at such a port goes to the listener of the command on the loopback
of the lab, after the rules of the class (the credential, the ports, 403,
504, a reset, the silent port). On the bytes: in `ws-upgrade-refused` the
proxy re-terminates and refuses a request with `Upgrade: websocket` (403);
in `proxy-tls-reterminate` the proxy re-terminates a listed name with its
CA and checks the server of the command with a CA that the caller gives
(`--serve-ca FILE`), else with no check of the chain; in `sni-allowlist`
the stand-in server on `192.0.2.1:443` passes a ClientHello with a listed
name to the port of the command (one `--serve` port) and resets the others.
A test runs a TLS echo server of the test in each class and reaches it
only by the path of the class.

## Prove

```sh
cargo test -p pod-lab --all-features --test lab
```

## Done

2026-11-16. `podlab run --serve PORT` (`Options::serve`, once for each
port) and `--serve-ca FILE` (`Options::serve_ca`). The lab process gets
them as two arguments after `way-out` or `closed` (a strict parse of each
argument), loads the roots before the mounts, and passes one
`net::Local { ports, roots }` through `net::start` and the stand-in
process to `proxy::proxy` and `proxy::server` (`proxy::Ends`, beside the
way out). After each rule of the class (the credential, the ports, 504, the
reset of a literal, the silent port), the stand-in proxy sends a `CONNECT`
to a name of the lab at a served port to `127.0.0.1:PORT`:
`relay::connect` with `Upstream::Local` or `Upstream::Out` (the way out),
which splices, or, for a name that the class terminates, shows a leaf of
the CA of the proxy, checks the server of the command with the roots of
`--serve-ca` (502 with the reason where there are none, C749) and refuses
an upgrade where the class does. In `sni-allowlist` the stand-in server
splices a ClientHello with a listed name to the first served port (the
peeked record stays in the stream), and answers itself where nothing
listens (C748). `podlab` refuses the ports 0, 443 and 3128, `--serve`
with no network lab, `--serve-ca` with no `--serve` and a file of roots
that does not read (exit 2); `run` makes the same checks. A fix in place:
a splice clears the read time limit of the handshake, which ended a
stream of the way out after 30 s with no byte. The calls C747 to C749. The
help, the manual (an example), `README.md` ("The servers of the command")
and `LANES.md` name the options.

Tests: `net::proxy::tests` (a served port reached by each name of the lab,
407, the silent port, the stand-in for another name and port; 502 with no
roots, the leaf of the proxy, the request to the command and 403 for an
upgrade with roots; a listed ClientHello to the served port, a reset for
the others, the stand-in where nothing listens), `net::local::tests` (the
ports and the roots), `net::relay::tests` (an idle splice), the binary and
`tests/cli.rs` (the rules of the parser, the usage errors), and
`tests/lab/serve.rs`: `proxy-only` with `--serve 8443`, `proxy-tls-reterminate`
with no roots, `sni-allowlist` and `ws-upgrade-refused` with a CA of the
test, each with a payload server on the loopback of the lab. Here (root):
`cargo test -p pod-lab --all-features` (60 unit tests, the binary 7, `cli`
6, `lab` each case ok as root and as uid 65534 from a copy of the binary
in a directory of mode 755). Plants: `lab-serve-port-ignored`,
`lab-serve-tls-unchecked`, `lab-serve-sni-any-name`,
`lab-serve-port-of-a-stand-in`, `lab-splice-idle-cut` (unit tests) and
`lab-serve-ports-dropped`, `lab-serve-ca-dropped` (the lab, through
`scripts/ci/userns-tests.sh`).

# T-760: `pod-lab`: a network lab keeps the other proxy variables of the host (PodUtils/podssh#282)

**Source:** PodUtils/podssh#282 (a note of COORD-090 of podssh).
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh: "Inside a lab, the host's other proxy variables stay set:
`GLOBAL_AGENT_HTTPS_PROXY`, `DOCKER_HTTPS_PROXY`, `npm_config_https_proxy`,
`YARN_HTTPS_PROXY`, `CLOUDSDK_PROXY_*`, `JAVA_TOOL_OPTIONS`'s proxy.
podssh reads none of them, but a tool that does reaches past the lab's
proxy (or fails on the host's port). The manual says that the lab removes
`ALL_PROXY` and `NO_PROXY`; it says nothing of these."

## Premise

- Read: `crates/pod-lab/src/net.rs` (`PROXY_VARIABLES`: the eight
  variables of curl), `crates/pod-lab/src/lab.rs` (`environment`).
- Not measured: the tools that read each variable.

## Approach

The lab removes each variable of a proxy of a known tool, by a list with
the tool of each (the `GLOBAL_AGENT_*`, `DOCKER_*`, `npm_config_*`,
`YARN_*`, `CLOUDSDK_PROXY_*` forms), and sets the HTTPS and HTTP forms to
its stand-in proxy where the class has one, as for curl's. A
`JAVA_TOOL_OPTIONS` or `JDK_JAVA_OPTIONS` with `-Dhttps.proxyHost` or
`-Dhttp.proxyHost` loses those options alone. The manual and the README
list the variables. A test sets each of them for the lab process alone
(a new start of the test binary) and reads the environment of the command.

## Prove

```sh
cargo test -p pod-lab --all-features --test lab
```

## Done

2026-11-16. `pod_lab::net::vars`: `changes` gives the changes of the
environment of the lab process: each variable of `URL_VARIABLES`
(global-agent, npm, Yarn, a build of Docker), `SKIP_VARIABLES` and
`CLOUDSDK_VARIABLES` removed; where the class has a proxy, the URL forms set
to the stand-in proxy and the Google Cloud CLI set to its type, address,
port and credential; `JAVA_TOOL_OPTIONS`, `JDK_JAVA_OPTIONS` and
`_JAVA_OPTIONS` lose each option of a proxy and keep the others. The lab
applies them in `environment`, beside the variables of curl. The manual of
`podlab` names each variable (the drift check of `pod-manual` refused the
code until it did). Tests: `net::vars::tests` (a class with no proxy, a
class with a proxy and a credential, the options of Java) and the lab case
`tool-vars` in `proxy-only` (the command sees each URL form and the address
of the Google Cloud CLI as the stand-in proxy). Plant
`lab-tool-proxy-variables-kept`. Here (root): `cargo test -p pod-lab
--all-features` (54 unit tests, the binary 7, `cli` 5, `lab` as root and as
uid 65534: each case ok).

# T-773: the installer core: a tree copy with no pins stops on a host with cosign (PodUtils/podnet#597)

**Source:** PodUtils/podnet#597 (COORD-096 of podnet, its take of `v0.61.0`).
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet: "a project installer whose tree copy has no pins and runs from a
file (`sh scripts/install.sh`) stops on a host with cosign, because
`inst_signature` compares `$0` with `NAME-install.sh` of the signed
`SHA256SUMS`. podnet's tree copy does its own signature check first, then
replaces `inst_signature` with a no-op. If other projects run a tree copy
from a file, the core could skip the self-compare when the block of pins
is empty." The loop of `inst_signature` over the plan has the same form: a
copy with no pins has no pin to compare with the signed line.

## Premise

- Read: PodUtils/podnet#597; `scripts/install/core-net.sh`
  (`inst_signature`), `scripts/install/core.sh` (`inst_pin`).
- Not measured: a tree copy of the core on a host with cosign.

## Approach

Where the installer holds no pins (a tree copy that `pins.py stamp` did not
write), `inst_signature` takes the line of each file of the plan from the
signed `SHA256SUMS` as its pin, and does not compare the installer itself
(a tree copy is no asset of the release). A stamped installer keeps both
checks. With no cosign, a copy with no pins refuses as now. A case of
`scripts/install/test.sh` runs a tree copy from a file with a fake cosign:
it installs with the pins of the signed file, and a changed asset is
refused.

## Prove

```sh
sh scripts/install/test.sh --case sig
```

## Done

2026-11-16. podnet's tree copy (read through `forge.web.pkgforge.dev`,
PodUtils/podnet:scripts/install.sh at its `main`) keeps its block of pins
empty, checks the signature itself, and sets `INST_VERSION` and the pin of
its asset at run time (`podnet_pins`) before `inst_main`; only the compare
of the installer itself then stops it. The core keeps the pins of the plan
as they are and records at load, before any code of the project runs,
whether the file holds its own pins (`inst_stamped` in
`scripts/install/core.sh`, from `INST_VERSION` of the block of pins, which
comes before the core). `inst_signature` (`scripts/install/core-net.sh`)
does not compare a copy with no pins of its own with `NAME-install.sh` of
`SHA256SUMS`, and says so in one line; a stamped installer keeps the
compare. A copy with no pins and no project code that sets them still
stops at the check of `INST_VERSION`. Test: the case `sig` of
`scripts/install/test.sh` runs such a copy (the block of pins empty, the
stamped values set before `inst_main`) with the stand-in of cosign: the
signature is ok, the line says that the installer is not compared, and the
install passes; with the core of `HEAD~1` it fails with "is not
podlab-install.sh of the signed SHA256SUMS" (as podnet saw). Plant
`install-tree-copy-compared`. Here: `sh scripts/install/test.sh --case sig`
(5 passed), `shellcheck scripts/install/*.sh` (0 findings).

# T-792: `pod-lab`: with a way out, the certificate file of the lab holds the roots that the host trusts for its way out (PodUtils/podssh#285)

**Source:** PodUtils/podssh#285 (COORD-093 of podssh, its take of `v0.62.0`).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh: "The way out passes this cloud host's own proxy, which re-signs
TLS. The lab's `SSL_CERT_FILE` holds only the lab's CA, so podssh needed
the host's CA added inside the lab. A lab that adds the CA of the host's
way out where it re-signs would remove that step for each project." With
`podlab run --way-out`, a `CONNECT` that the class splices reaches a real
server (or the host's proxy that re-signs); the command checks it with
`SSL_CERT_FILE` of the lab, which holds the CAs of the lab alone
(`crates/pod-lab/src/net/standin.rs`, `write_cert_file`).

## Premise

- Read: PodUtils/podssh#285; `write_cert_file`; `host_roots` in
  `crates/pod-lab/src/net/out.rs` (the roots of the host for the classes
  that re-terminate: the file of `SSL_CERT_FILE`, else the system bundle).
- Not measured: a host proxy that re-signs, here.

## Approach

With a way out, the lab process reads the certificates that the host
trusts for its way out before it enters its namespaces (the file of
`SSL_CERT_FILE` of the host where it is set, else the system bundle, as
`host_roots`), and `write_cert_file` adds them after the CAs of the lab.
With no way out the file holds the CAs of the lab alone, as now. The
manual and the README of `podlab run --way-out` say so. A test of the way
out: a server of the test with a leaf of a CA of the test, the host's
`SSL_CERT_FILE` names that CA, and the command in `proxy-only` checks the
server through the way out with the lab's `SSL_CERT_FILE` alone.

## Prove

```sh
cargo test -p pod-lab --all-features --test lab
```

## Done

2026-11-16. `WayOut::pem` (`crates/pod-lab/src/net/out.rs`): the lab
process reads, before its namespaces, the certificate blocks of the file
of the host's `SSL_CERT_FILE`, else of its first system bundle (at most
8 MiB; `certificate_blocks` keeps each whole `CERTIFICATE` block and
drops other text). `write_cert_file` (`net/standin.rs`) adds them after
the CAs of the lab where the run has a way out; with no way out the file
holds the CAs of the lab alone. Tests: `net::out::tests::the_certificate_blocks_of_a_pem_text`,
and the way out of `proxy-only` (`tests/lab/way_out*.rs`): the payload
reaches the TLS server of the test past the lab, whose CA is the host's
`SSL_CERT_FILE`, and checks it with the lab's `SSL_CERT_FILE` alone. Plant
`lab-way-out-host-roots-left-out`. Here (root): `cargo test -p pod-lab
--all-features` (61 unit tests, the binary 7, `cli` 6, `lab` as root and as
uid 65534: each case ok).

# T-796: `pod-lab`: the stand-in and the way out ignore SIGPIPE, so that a client that resets does not end them (PodUtils/podvm#455)

**Source:** PodUtils/podvm#455 (COORD-162 of podvm, item 2).
**Category:** defect
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm: "podvm sets SIGPIPE to `SIG_DFL` at the start of each process
(PodUtils/podvm@T-1769), and the lab process and its stand-in inherit it. A probe
that closes its socket before the stand-in writes its answer kills the
whole stand-in (`strace`: `killed by SIGPIPE`, `si_code=SI_USER`). Each
later `CONNECT` then gets "Connection refused", and `proxy-only` did not
hold on this host." The stand-in and the way out are forks of the lab
process (`crates/pod-lab/src/net/standin.rs`, `out.rs`), and they keep its
dispositions. rustls writes with `writev`, which raises SIGPIPE on a
socket whose peer reset it; the plain writes of `TcpStream` use
`MSG_NOSIGNAL`. No code of `pod-lab` set SIGPIPE.

## Premise

- Read: PodUtils/podvm#455; `shed` in `net/standin.rs` (the start of the
  stand-in and of the way out); `run` in `src/lab.rs` (the exec of the lab
  process: the consumer's binary through `pod_lab::dispatch`).
- Measured: `tests/lab.rs` with SIGPIPE at `SIG_DFL` in the lab process:
  the check of `proxy-only` before the command fails, "TLS to listed.test
  through the proxy shows the CA of the server: a read of the head:
  Connection reset by peer", then "the proxy: Connection refused".

## Approach

`shed` sets SIGPIPE to `SIG_IGN` (`rt_sigaction` with the
`kernel_sigaction` of `linux-raw-sys`, the layout of each target). Both
the stand-in and the way out call `shed` before their threads start. No
process that calls it runs an exec, so the command of the lab keeps its
own disposition. A test: the lab test sets SIGPIPE to `SIG_DFL` in the lab
process (the variable `POD_LAB_TEST_SIGPIPE_DEFAULT`), and a payload
resets its connection after the handshake, then gets its answer from the
stand-in again.

## Prove

```sh
cargo test -p pod-lab --all-features --test lab
sh scripts/plant-each.sh lab-sigpipe-default
```

## Done

2026-11-16, the commit of the fix. `ignore_sigpipe` in
`crates/pod-lab/src/net/standin.rs`, called by `shed`. Test: the case
`proxy-only` with the payload `sigpipe` (`tests/lab/net.rs`,
`tests/lab/net_payload.rs`): the lab process sets SIGPIPE to `SIG_DFL`
before `pod_lab::dispatch` (`tests/lab.rs`), the payload resets a TLS
connection through the proxy (`SO_LINGER` of 0 s), then a `CONNECT` and a
`GET` get 200. Before the fix the case fails as podvm saw it (the
check of the lab before the command: a reset, then "Connection refused");
after it each case passes as root and as uid 65534. Plant
`lab-sigpipe-default`. Two findings of the triage, fixed in place: the doc
comment of `host_roots` stood on `PEM_MOST` (`net/out.rs`), and `host_pem`
took the first system bundle that reads, also with no certificate; it now
takes the first with a certificate, as `pod_tls::roots::load` does. The
doc of `write_cert_file` names the roots of the host. Item 1 of the issue
(the roots of the host in the certificate file) is T-792, on `main` since
`c58f870` and in `v0.64.0`. podvm can drop its handler of SIGPIPE before
`pod_lab::dispatch` when it takes the tag after `v0.64.0`. Release notes:
`pod-lab`: the stand-in and the way out ignore SIGPIPE: a consumer that
starts the lab with SIGPIPE at its default needs no handler.

# T-797: `pod-lab`: the certificate file of a way out on a host with no bundle, and an `SSL_CERT_FILE` that cannot be read (PodUtils/podvm#455)

**Source:** PodUtils/podvm#455 (COORD-162 of podvm, item 1; the triage of T-796).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

T-792 adds the roots of the host to the certificate file of a lab with a
way out (`host_pem` in `crates/pod-lab/src/net/out.rs`). Two gaps stay.
(1) A host with no `SSL_CERT_FILE` and no system bundle (a scratch or a
distroless image) gives an empty text, so a class that splices the real
chain (`proxy-only`) still fails with `UnknownIssuer`, while a class that
re-terminates works: `host_roots` takes `pod_tls::roots::load`, which adds
the built-in roots of `webpki-roots`. (2) A file of `SSL_CERT_FILE` that
cannot be read gives an empty text with no message; `host_roots` gives an
error for the same file.

## Premise

- Read: `host_pem`, `host_roots` and `start` in `net/out.rs`;
  `crates/pod-tls/src/roots.rs` (`load` and its built-in roots).
- Read: `webpki-roots` holds trust anchors, not certificates: it cannot
  become PEM. The crate `webpki-root-certs` holds the same roots as DER.
- Not measured: a host with no bundle.

## Approach

(1) Where `host_pem` finds no certificate, write the roots of
`webpki-root-certs` as PEM (base64 of each DER), or refuse `--way-out`
with the reason; take the first when its licence and its size in the
binary pass `deny.toml` and the size of `podlab`. (2) `host_pem` gives an
error for a file of `SSL_CERT_FILE` that does not read, and `start` gives
it as the error of the way out. A test of each: the lab process with an
`SSL_CERT_FILE` that names no file, and a `host_pem` with no bundle (a
list of paths as an argument).

## Prove

```sh
cargo test -p pod-lab --all-features
```

## Done

2026-11-16. `host_pem` (`net/out.rs`) is `host_pem_from(file, bundles)`:
the file of `SSL_CERT_FILE`, else the first system bundle that holds a
certificate, else the built-in roots of `webpki-root-certs` as PEM (the
DER of each root, the crate that `deny.toml` takes under
CDLA-Permissive-2.0; some 150 roots in `podlab`). An `SSL_CERT_FILE` that
does not read, or that holds no certificate, is an error that names it,
and `start` gives it as the error of the way out. Tests: the unit test of
the four sources (`net/out/tests.rs`), and the lab case of a run with a
way out whose `SSL_CERT_FILE` names no file (`tests/lab/way_out.rs`:
refused, with the name), as root and as uid 65534. Plants
`lab-host-pem-unread-file-empty`, `lab-host-pem-no-built-in-roots`.

# T-807: `pod-manual`: four forms that podssh's manual needs before its text, help and JSON move to the crate (PodUtils/podssh#288)

**Source:** PodUtils/podssh#288 (COORD-096 of podssh, PodUtils/podssh@T-790).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh builds `pod_manual::Manual` from its own tables, and its tests run
each check of the crate with no exception (podssh `ee6b6bd`); `podssh man
--roff` is the writer of the crate. Its text form, `--help` and `--json`
stay podssh's, as the model has no place for four forms of its output:
(1) an empty reason of a kind of flag: `FlagKind::Ignored { why: "" }`
writes "Accepted and ignored:" and `Refused { instead: "" }` writes
"Refused. Use" with no flag (`crates/pod-manual/src/sections.rs`); (2) a
kind "not in this release": a flag that the parser takes and refuses with
its own exit code, not a flag of another tool; (3) the availability of a
command in a build: a verb that a build with no feature (Tailscale, iroh,
Tor) keeps in its help with one sentence why, and exits 70, named in the
JSON for each command; (4) a topic inside the section of a command: the
`-o` keywords of `podssh ssh`, each with its status and default.

## Premise

- Read: PodUtils/podssh#288; `crates/pod-manual/src/model.rs` (`FlagKind`,
  `Command`, the topics), `sections.rs`, `text/`, `json`.
- Not measured: podssh's text and JSON against the crate's writers with
  the four forms.

## Approach

(1) An empty `why` or `instead` writes "Accepted and ignored." or
"Refused." alone. (2) `FlagKind::NotInRelease { code, why }`: the parser
takes the flag and the program exits with `code`; the help, the man page,
the text and the JSON say so. (3) `Command::availability`: `Always`, or
`Feature { name, why, code }` (the help keeps the verb with its sentence;
the JSON names it for each command; a check holds the exit code to the
table of exit codes). (4) `Topic::within: Option<command>`: a topic that
the writers show inside the section of its command (the text, the man
page, the JSON), with each item's status and default. Tests of each
writer for each form, and the checks (`check::model`, `check::texts`)
extended. Name the tag on the hand-off.

## Prove

```sh
cargo test -p pod-manual --all-features
```

## Done

2026-11-16. The four forms of PodUtils/podssh#288 in the model and each
writer: (1) an empty `why` or `instead` writes "Accepted and ignored." or
"Refused." alone; (2) `FlagKind::NotInRelease { code, why }`: "Not in this
release: WHY. It exits CODE."; (3) `Command::availability`
(`Availability::Always`, or `Feature { name, why, code }`): a sentence in
the blocks of the command (the help, the text, the man page) and a field
of the command in the JSON, left out for `Always`; (4) `Command::topics`:
the keys of the topics that the section of the command shows after its
rules, with no section of their own; `man KEY` selects the command, and
the JSON section of the command carries them. `check::model` holds each
exit code of the two forms to EXIT STATUS, each key of `Command::topics`
to a topic, and a topic to one command; the text rules read the new
reasons. No struct literal of a consumer breaks: the new fields have a
default, and each consumer builds `Command` with `..Command::default()`.
Tests: `src/sections/tests.rs` (each form in the blocks, the text, the man
page and the JSON, which reads back; each finding of the check). Plants
`manual-empty-reason-dangles`, `manual-topic-inside-twice`,
`manual-feature-unsaid`, `manual-exit-code-unchecked`.

# T-830: Updates: a gate of health with a rollback, a check of loadability, a store of logs, scheduled updates, a floor of rollback in the feed (report 15 of the dig study, with T-104)

**Source:** the dig study of 2026-11-16 (an archive of the owner), report 15.
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

T-104 plans the release index and its verifier; the dig study adds a floor of rollback in a signed feed, an unprivileged fetcher with a privileged installer, a gate of health with a rollback, a check that a binary loads with no run, and a store of logs of the machine.

## Premise

- Read: report 15 of the dig study (checked by its authors); T-104.

## Approach

Take the floor of rollback and the delegation into T-104; then the gate of health with the rollback, and the check of loadability, as entries of their own when a consumer asks.

## Prove

```sh
cargo todo check
```

# T-832: The intake of the dig study for podswarm: NAT traversal, a DHT, gossip, sealed messages, content addressing, storage, sealed secrets

**Source:** the dig study of 2026-11-16 (an archive of the owner), reports 02, 05, 09, 10, 13, 17, 18.
**Category:** research
**Milestone:** M8
**Priority:** P3
**Effort:** L
**Status:** blocked

## Problem

Seven reports of the dig study design parts of a peer-to-peer system (a ladder of traversal, provider records, gossip with priority lanes, sealed messages, content addressing, storage, sealed secrets). They help podswarm alone.

## Premise

- Read: the seven reports (written from code reading; not compiled, not run); `INGEST.md` of the archive, which says not to ingest report 19 or ideas 3, 7 and 8 of report 17.

## Approach

When the session of podswarm starts: one entry for each report that it asks for, with its numbers; T-829 and T-825 keep their parts.

## Prove

```sh
cargo todo check
```

## Blocker

The ruling "podswarm" (`docs/decisions.md`): an ask that helps podswarm alone waits until its session starts.

# T-833: `pod-control`: a test that the catalogue is the dispatch, tiers of surfaces, a budget of callbacks (reports 03, 11, 12 of the dig study, with T-103)

**Source:** the dig study of 2026-11-16 (an archive of the owner), reports 03, 11, 12.
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

T-103 plans one JSON control API; the dig study adds a test in both directions that the catalogue of methods is the dispatch, tiers of the surfaces of a method, and a budget of the callbacks of a duplex call.

## Premise

- Read: reports 03, 11 and 12 of the dig study; T-103.

## Approach

Take the three into the scope of T-103 when it starts.

## Prove

```sh
cargo todo check
```

## Done

2026-11-17. The Approach of T-103 now names the three: one catalogue of methods with tests in both directions that it is the dispatch, a tier for each method with a refusal that does not tell of a control method, and a duplex frame with a budget of callbacks for each request and for each connection and a read timeout; and the plants that prove them. The code comes with T-103 (P1, M8).

# T-859: `pod-actions-workflow`: the error of an unknown need gives the place of the job, not of the need (PodUtils/podrunner#214)

**Source:** PodUtils/podrunner#214 (COORD-077 of podrunner, PodUtils/podrunner@T-331).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Graph::new` refused a need that is not a job of the file with the line and the column of the job's key: for `needs: nope` at line 7, the error said line 6, column 3 (`b:`). `podrunner run --validate` gives the error as it is, so a user reads the wrong line.

## Premise

- Read: PodUtils/podrunner#214; `crates/pod-actions-workflow/src/graph.rs`, `src/read.rs` (`needs`), `src/model.rs` (`Job`); `tests/expand.rs`.

## Approach

`Job` keeps the place of each id of `needs`; the error of an unknown need takes the place of that id (of the item, in a list). A test of one id and of a list; a plant.

## Prove

```sh
cargo test -p pod-actions-workflow --all-features --test expand
```

## Done

2026-11-17, 2059803e2: `Job::needs_marks` holds the place of each id of `needs`, in its order; `Graph::new` gives the place of the id that names no job. `a_missing_need_and_a_cycle_are_errors_by_name` holds `jobs.a.needs (line 5, column 12)` for `needs: ghost` and `(line 9, column 9)` for the item `nope` of a list. The tests of `pod-actions-workflow` pass. Plant `actions-unknown-need-marks-the-job`, caught.

# T-863: `pod-manual`: the changes of podssh to the imported files before its take (port review)

**Source:** the run 44096639741 of `upstream.yml` (the job `sources`, 2026-11-17).
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`crates/pod-manual/SOURCES` has the podssh block at `5340fbb` with no `taken` line. podssh moved its manual onto `pod-manual` (PodUtils/podssh@T-790: `4d8c551`, `ee6b6bd`, `c4a2a64`, which removed its `man/text.rs` and `man/json.rs`). The check now reports each later change of its `man/` files and `flags.rs` (`5ad75b7`, `843e3c5`, `f1c50b0`, `4bf19f9`, `dc0df9f`, `e99ada7`, `0b12368`, `944be00`, `a808c26`, `1f2d8d3`), and `PodUtils/podssh:scripts/interop-man.sh`, so the job is red each day.

## Premise

- Read: the output of the run; `crates/pod-manual/SOURCES`; the diff of each commit before the take on the files of the block (`git log 5340fbb..c4a2a64 -- crates/podssh-cli/src/man crates/podssh-cli/src/flags.rs scripts/interop-man.sh` in a clone of podssh).

## Approach

1. Read each change before the take; a fix of the engine (the writers, the checks, the selection) is ported, a change of podssh's own content (its commands and flags) is not.
2. Add `taken` lines: the commit of the take for the block, and a path line for each file whose change before the take needs no port.
3. `scripts/check-sources.py pod-manual` gives 0 changes.

## Prove

```sh
python3 -I scripts/check-sources.py pod-manual
```

## Done

2026-11-23. The `taken` lines of `crates/pod-manual/SOURCES` (commit
`ca005b55`, T-969): `taken c4a2a64` for the man files, `flags.rs` and
`PodUtils/podssh:scripts/interop-man.sh`, and `taken 1e5de58` for `pager.rs`.
`check-sources.py --clone PodUtils/podssh=PODSSH --clone
PodUtils/podnet=PODNET pod-manual` with podssh at its head `af95c50` and
podnet at `ef189d2`: "PodUtils/podnet at 78a3911, taken at 9217b0b: 9
files, 0 changes", "PodUtils/podssh at d8e54f0, taken at c4a2a64 (8
paths), taken at 1e5de58 (1 paths): 9 files, 0 changes", "PodUtils/podssh
at 1e5de58: 1 files, 0 changes"; exit 0.

# T-866: `pod-lab`: a profile of the three limits together: no `AF_INET` bind, no network namespace, no write of another process's memory (PodUtils/podnet#649)

**Source:** PodUtils/podnet#649 (COORD-102 of podnet, its QA round; PodUtils/podnet@T-453), ask 1.
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet's defect PodUtils/podnet#610 hid on a host where three limits hold at once: no `AF_INET` bind, no network namespace, and `process_vm_writev` refused. No profile of `pod-lab` has the three together, so no lane runs a consumer there.

## Premise

- Read: PodUtils/podnet#649; `crates/pod-lab/src/profile.rs` and the labs that hold each limit alone.

## Approach

A profile that joins the three limits, with its row of `podlab run --list`, its check that each limit holds inside, and a test in the userns tests.

## Prove

```sh
sh scripts/ci/userns-tests.sh
```

## Done

2026-11-17, 78a6d8486, bb012c5eb. `pod-lab` has the profile `bind-netns-vm-denied` (source podnet), four parts: `tcp-bind-refused` (`bind(127.0.0.1:0)` EACCES, `connect(127.0.0.1:1)` allowed, inside the lab the bind of `[::1]:0` EACCES; held by `Hold::LandlockBind`, a Landlock ruleset of the TCP bind alone, ABI 4), `netns-refused` (`clone(CLONE_NEWUSER|NEWNET)` EPERM or ENOSPC; seccomp of `unshare` and `clone` with `CLONE_NEWNET`, `clone3` ENOSYS), `vm-write-refused` (`process_vm_writev(own pid)` EPERM; seccomp) and `unix-allowed`. `pod-hostprobe` has the two rows `clone(CLONE_NEWUSER|NEWNET)` and `process_vm_writev(own pid)` (90 rows; the schema of the report names them), so a check of a report sees the class on a host. Tests: `the_table`'s tests name the profile; `check::rows::bind_netns_vm_denied_reads_each_row` (a report of the class holds; an allowed write, a refused connect and an allowed namespace each fail their part); `tests/lab/hosts.rs` `bind_netns_vm_denied` runs a payload in the lab, as root and as uid 65534: a TCP bind EACCES, a connect ECONNREFUSED, `unshare(CLONE_NEWUSER|CLONE_NEWNET)` EPERM, `process_vm_writev` EPERM, AF_UNIX allowed. The manual of `podlab` lists the profile. Plant `lab-bind-hold-refuses-connect` (the hold refuses the connect too), caught.

# T-867: `pod-manual`: a check of each example of the model against the consumer's parser (PodUtils/podnet#649)

**Source:** PodUtils/podnet#649 (COORD-102 of podnet, PodUtils/podnet@T-451), ask 2.
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podnet's testers found flags that the help names and the command refuses (PodUtils/podnet#612, #647). `pod_manual::check::flags(manual, parser)` already holds each command and flag of the model against the parser; nothing holds each example (`Manual::examples`, `Example::command`) against it, and the long help can name a flag that is only in its text.

## Premise

- Read: `crates/pod-manual/src/check.rs` (`flags`, `ParserCommand`), `src/model.rs` (`Example`).

## Approach

`check::examples(manual, parse)`: each example's command line, split as a shell splits it, goes to the consumer's `parse` (its own parser, with no run), and a refusal is a finding with the example. A test with a stand-in parser; a plant.

## Prove

```sh
cargo test -p pod-manual --all-features
```

## Done

2026-11-17, f9ddb6e37: `pod_manual::check::examples(manual, parse)`: each example whose program is the manual's (after the variables that the shell sets) goes to the consumer's `parse` as the words after the program, as a POSIX shell splits them (quotes and a backslash hold; `|`, `;`, `&`, `<` and `>` end the command); a refusal is a finding with the example and the parser's words, and a quote that does not end is a finding too; an example of another program is not read. With `check::flags` (each command and flag of the model against the parser), a consumer tests each promise of its help. Tests: `a_line_splits_as_a_shell_splits_it`, `an_example_that_the_parser_refuses_is_a_finding`. The tests of `pod-manual` pass. Plant `manual-examples-not-parsed`, caught.

# T-883: the installer core: one proxy line for one proxy, and a default prefix on a noexec mount (PodUtils/podnet#650)

**Source:** PodUtils/podnet#650 (COORD-103 of podnet; PodUtils/podnet#645, confirmed by podnet; PodUtils/podnet@T-469).
**Category:** defect
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`inst_proxy` of `scripts/install/core-net.sh` prints one line for `https_proxy` and one for `http_proxy`: where both name one proxy (the usual case), `--dry-run` prints the same line twice. The default prefix (`$XDG_BIN_HOME`, else `~/.local/bin`) can be on a noexec mount; the install then stops, where another default could run programs.

## Premise

- Read: PodUtils/podnet#650; `scripts/install/core.sh` (`inst_resolve_prefix`, `inst_check_prefix`), `scripts/install/core-net.sh` (`inst_proxy`), `scripts/install/test.sh`.

## Approach

One line for each distinct proxy. A default prefix that cannot run programs gives way to the next default (`~/.local/bin`, `~/bin`), with one line that names the first and why; a prefix of `--prefix` never does, and where no default runs programs the refusal names `--prefix DIR`. A directory that the check made and cannot use goes again. Tests in `scripts/install/test.sh`: the dry run with both variables on one proxy has one line; in the lab `noexec-tmp`, `XDG_BIN_HOME` on `/tmp` gives way to `~/.local/bin`.

## Prove

```sh
sh scripts/install/test.sh --case dryrun --case labs
```

## Done

2026-11-17, a5609a8f6: `inst_proxy` prints one line for each distinct proxy. `inst_check_prefix` tries the prefix by `inst_try_prefix` (made, writable, runs a program); a default prefix (no `--prefix`) whose test program does not run gives way to `~/.local/bin`, then `~/bin`, with the line `FIRST cannot run programs (WHY): the install goes to DIR`; a directory that the try made and cannot use goes again; where none runs programs, and for each prefix of `--prefix`, the refusal stays as before and names `--prefix DIR`. Tests in `scripts/install/test.sh`: the dry run with `http_proxy` and `https_proxy` on one proxy has its line once; in the lab `noexec-tmp`, `XDG_BIN_HOME=/tmp/podlab-bin` gives way to `~/.local/bin`, which holds the program. Each of the two fails on the installer before the change (run by hand). `sh scripts/install/test.sh --case dryrun --case labs --case proxy --case first --case pins` passed (shellcheck: not on this host, CI runs it). podnet takes the new copy of `core.sh` and `core-net.sh` at the tag.

# T-899: `pod-hostprobe`: rows of a network namespace with a veth, a write of another process's memory, and the binds of AF_UNIX, abstract, VSOCK and NETLINK sockets (PodUtils/podnet#652)

**Source:** PodUtils/podnet#652 (COORD-105 of podnet; ask 3 of #221).
**Category:** feature
**Milestone:** M3
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

podnet's doctors (PodUtils/podnet:crates/podnet-netns/src/doctor.rs, PodUtils/podnet:crates/podnet-vnet/src/doctor.rs) probe these themselves. T-866 added `clone(CLONE_NEWUSER|NEWNET)` and `process_vm_writev(own pid)`.

## Premise

- Read: PodUtils/podnet#652.

## Approach

Rows: `unshare(CLONE_NEWNET)+veth` (in a user namespace), `write(/proc/CHILD/mem)` and `process_vm_writev(child pid)` of a child, and the binds of AF_UNIX (path), abstract, VSOCK and NETLINK sockets. The schema of the report names them. podnet reads the rows.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
```

# T-900: The installer core: more downloaders, or a ruling, and the newest tag with an optional token (PodUtils/podnet#652)

**Source:** PodUtils/podnet#652 (COORD-105 of podnet; ask 3 of #221).
**Category:** feature
**Milestone:** M3
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

podnet's PodUtils/podnet:scripts/install.sh has its own downloaders (aria2c, httpie, python, perl) and finds the newest tag through the GitHub API or `releases.atom`; the core of podcrates has curl, wget, python3 and busybox, and takes a version.

## Premise

- Read: PodUtils/podnet#652.

## Approach

Decide the downloaders (a call: curl, wget, python3 and busybox cover the hosts of the labs; or add the others), and add a lookup of the newest tag (`releases.atom`, then the API with an optional token from the environment, never in argv), tested in the labs.

## Prove

```sh
sh scripts/install/test.sh
```

# T-902: `pod-actions-store`: `Lock::parse` keeps a digest in uppercase, and each fetch then fails (PodUtils/podrunner#288)

**Source:** PodUtils/podrunner#288 (COORD-082 of podrunner; PodUtils/podrunner#284).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Lock::parse` accepts a digest in uppercase hex and keeps the text as written; the store compares it with the lowercase SHA-256 of the tarball, so each action of such a lock fails with "the tarball's SHA-256 differs". The same holds for the digest of a `docker://` line.

## Premise

- Read: PodUtils/podrunner#288; `crates/pod-actions-store/src/lock.rs`.

## Approach

Lowercase each digest in `parse`, as the commit is. A test: a line in uppercase gives the same pin as in lowercase.

## Prove

```sh
cargo test -p pod-actions-store --all-features --lib lock
```

## Done

2026-11-17, 02d77fd97, 4a1dd17b8: `Lock::parse` keeps each digest of a pin and of a `docker://` line in lowercase. Test `a_digest_in_uppercase_is_the_same_pin`; the tests of `lock` pass. Plant `actions-store-digest-case-kept`, caught.

# T-905: `pod-lab`: a row of a failure in a lane: `podlab run --expect-exit CODE --expect-stderr TEXT` (PodUtils/podnet#649)

**Source:** PodUtils/podnet#649 (COORD-102 of podnet, PodUtils/podnet@T-452), ask 3.
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The lanes of `pod-lab` (`crates/pod-lab/LANES.md`) are commands that must end with 0: success paths only. A row of an error path (a dead relay, a refused proxy, no DNS) must end with its own code and its own line, and `podlab run` cannot say so: a script around it must split the error output and the code, and a row that wants a failure passes on any failure. podnet's QA round found defects on such paths that no lane ran.

## Premise

- Read: PodUtils/podnet#649, ask 3; `crates/pod-lab/LANES.md`; `crates/pod-lab/src/bin/podlab.rs`, the command `run`.
- podnet writes its own rows of failures first and gives them to podcrates when they hold.

## Approach

`podlab run --expect-exit CODE --expect-stderr TEXT`: exit 0 where the command ends with CODE and its error output holds TEXT; exit 4 (`EXIT_UNEXPECTED`) with one line for each difference. The error output goes through a pipe and on to the caller, and the check reads its tail (`pod_lab::expected`). `LANES.md` gives the form. Each consumer's rows of failures go into `LANES.md` when the consumer gives them.

## Prove

```sh
cargo test -p pod-lab --all-features --test cli --lib --bins
sh scripts/plant-each.sh lab-expect-exit-ignored
```

## Done

2026-11-18, 39ff7cbd0. `podlab run --expect-exit CODE --expect-stderr TEXT`: exit 0 where the command ends with CODE and its error output holds TEXT; else exit 4 (`EXIT_UNEXPECTED`, a fact of the manual) with one line for each difference. Each flag alone checks its part alone; a refused lab (125) and a command that does not start (126, 127) keep their codes. The error output goes through a pipe and on to the caller, and the check reads its last 4 MiB (`pod_lab::expected::{Wanted, tee, KEEP}`; `Options::stderr`). `LANES.md` gives the form of a row of a failure. The man page is generated again. Tests: `expected::tests` (each difference named, the tee copies each byte and keeps the tail, a closed error output does not stop the read), `tests/cli.rs` `a_row_of_a_failure_wants_its_code_and_its_line` (through the binary, in the lab `inherited-fds`). Plant `lab-expect-exit-ignored`, caught. The rows of failures of each consumer go into `LANES.md` when the consumer gives them.

# T-906: `pod-actions-store`: the ref of a checkout of another repository: empty, a full ref, a commit SHA (PodUtils/podrunner#290)

**Source:** PodUtils/podrunner#290 (COORD-084 of podrunner, PodUtils/podrunner@T-439; the report PodUtils/podrunner#251).
**Category:** defect
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`store::checkout_target` passes `with: ref` as it is written: an empty ref gives `owner/repo@`, which `add_trees` refuses. `git::Git::resolve` puts `refs/tags/` and `refs/heads/` before each ref: `refs/heads/main` becomes `refs/heads/refs/heads/main`, and a commit SHA is looked up as a tag or a branch. `actions/checkout` takes each of these forms, so a normal workflow fails before its first job.

## Premise

- Read: PodUtils/podrunner#290; `crates/pod-actions-store/src/store.rs` (`checkout_target`, `add_trees`) and `src/git.rs` (`resolve`, the fetch of a tree).

## Approach

`checkout_target`: an empty or blank ref is `HEAD`. `Git::resolve`: a full ref (`refs/heads/X`, `refs/tags/X`) is looked up as it is; 40 hex digits are the commit, given back in lowercase with no `ls-remote`, and the fetch takes that commit. A test for each form, against the stand-in git server of the tests.

## Prove

```sh
cargo test -p pod-actions-store --all-features
```

## Done

2026-11-18, 14b8a805a. `checkout_target`: `ref:` with no value, an empty or a blank ref gives `HEAD`. `Git::resolve`: 40 hex digits are the commit, given back in lowercase with no `ls-remote` (the fetch of the tree takes it); a ref that starts with `refs/` is looked up as it is, with its peeled line; a short ref is a tag, then a branch, as before. `store::fetch` already took a commit id with no forge. Tests: `a_checkout_of_another_repository_is_a_tree_to_pin` (the empty forms, a full ref kept), `tests/git.rs` `git_resolves_a_full_ref_and_a_commit_id` (a full branch, a full tag, a full annotated tag, a tag asked as a branch refused by name, an uppercase commit id, a commit id with no reachable forge, the tree of a commit id). Plant `actions-store-full-ref-prefixed`, caught.

# T-907: A reader of the zone files (TZif) and the cron of `on.schedule` in its `timezone` (PodUtils/podrunner#291)

**Source:** PodUtils/podrunner#291 (COORD-085 of podrunner, PodUtils/podrunner@T-423); the ruling "Shared code".
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

GitHub runs a cron of `on.schedule` at the local time of its `timezone` (an IANA name). podcrates has no code that reads a time zone, and podrunner must not write generic code that belongs here. The check of `pod-actions-workflow` (`check.rs`, `schedule`) also refuses each key of a schedule item but `cron`, so a workflow with `timezone` fails the check.

## Premise

- Read: PodUtils/podrunner#291; `crates/pod-actions-workflow/src/check.rs` (`schedule`); podrunner's cron (its `next`), which the ruling "Shared code" moves here when podcrates takes the cron.
- TZif: RFC 8536 (versions 1 to 3, the 64-bit data of version 2 and later, the POSIX TZ string of the footer).

## Approach

A module of zone files with no C library and no network: the zone of an IANA name from `$TZDIR`, else `/usr/share/zoneinfo`; a name with `..`, a leading `/` or a NUL is refused; the UTC offset at a UTC instant, with the footer after the last transition; a host with no zone files is a clear error. The cron `next(now)` in a zone: a local time in a gap runs once at the first valid time after the gap; a local time that repeats runs once, at its first instance (the rule of cronie and Vixie cron; GitHub does not document its rule). The check takes `timezone` (a string). Tests with small TZif files in the tests: a gap, a repeat, a zone with no DST, an instant after the last transition. Record the crate and the rule of a gap as a call.

## Prove

```sh
cargo test -p pod-time
cargo test -p pod-actions-workflow --all-features
```

## Done

2026-11-18: the crate `pod-time` (std alone). The import of `PodUtils/podrunner:crates/podrunner-local/src/cron.rs` at `d72b161` (`SOURCES`), then: `civil` (both ways, the weekday), the TZif reader (`tzif.rs`: versions 1 to 4, the 64-bit block, each count checked against the length before a read, a file of at most 1 MiB, a zone with leap seconds refused), the POSIX TZ string of the footer (`posix.rs`: `Jn`, `n`, `Mm.w.d`, rule times from -167 to 167 hours, quoted names; daylight time across the new year and all year), `Zone` (`load` from `$TZDIR`, else `/usr/share/zoneinfo`; `UTC` with no file; a name with `..`, a leading `/`, an empty part or a NUL refused; a host with no zone directory is `NoZoneFiles`; `offset_at`, `local`, `next_change`, `instants` as `One`, `Two` or `Gap`), and `Cron::next_in(zone, after)`: a local time in a gap runs once at the end of the gap, a repeated local time once at its first instance (call C779). `Cron::parse` gives `pod_time::Error` (kind `Cron`). The check of `pod-actions-workflow` takes `timezone` (a string; another type is "a zone name"). The fuzz target `tzif_zone` with the seeds of three zones of tzdata. `cargo test -p pod-time`: 4 and 10 passed (`tests/zone.rs`: no daylight time, the table then the footer, a gap, a repeat, a zone of the south, a table with no footer, the names, a directory, each prefix and each changed byte of a file, `Europe/Berlin` of the host).

# T-921: A fake GitHub as a binary for a consumer's CI: the App, the JIT configuration, the `workflow_job` webhooks and the runner broker (GitHub #223)

**Source:** GitHub #223 (githome's G-30, with A-X-18 and G-10 of GitHub #35 and #36)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** L
**Status:** done

## Problem

githome tests its GitHub App path to podrunner with no account (the
ruling "Test accounts"). It needs a fake GitHub as a program that its CI
pins by release. podrunner has the parts as libraries
(`podrunner-fake`, `podrunner-broker-fake`); no binary serves them, and
podcrates has none. T-106 kept the fake GitHub API in its project; the
owner's ruling "Shared code" (2026-11-17) moves a capability that two
projects need into podcrates.

## Premise

- Read: GitHub #223 (G-30), PodUtils/podrunner#292, T-106.
- Not read: `PodUtils/podrunner:crates/podrunner-fake` and
  `PodUtils/podrunner:crates/podrunner-broker-fake` at the head of its
  `main`.
- Not measured: a binary.

## Approach

Take podrunner's fakes into podcrates (a feature of `pod-testkit` with a
binary, or a crate of its own; the entry decides by the size of the
code). The binary serves on loopback: the App JWT to an installation
token; `POST /repos/OWNER/REPO/actions/runners/generate-jitconfig`; the
`workflow_job` webhooks `queued`, `in_progress` (with `runner_name`) and
`completed`, signed with a webhook secret; the runner broker for each
minted configuration; and a control API: queue a job, choose which
queued job a runner gets, read the conclusions. Each test credential is
a made-up value in `.github/secrets-allow.txt`. The binary goes out with
each tag, with its `SHA256SUMS` signed. podrunner takes it in place of
its copies.

## Prove

```sh
cargo test -p pod-testkit --features github --test github -- the_second_job_runs_on_the_runner_minted_for_the_first --exact
cargo test -p pod-testkit --all-features
sh scripts/plant-each.sh testkit-github-assignment-ignored testkit-github-jwt-life-unbounded
```

A test queues two jobs of one repository with the same labels, gives the
second job to the runner minted for the first, and reads both
conclusions (the acceptance of G-30). It runs the binary
`pod-fake-github`. The `static` job of `ci.yml` checks the binary static
on each Linux target.

## Done

2026-11-18, this branch. The feature `github` of `pod-testkit` (call
C785) and its static binary `pod-fake-github`: the App (RS256 JWT of the
made-up key `src/github/made-up-key.pem` to an installation token), the
runners of a repository (`generate-jitconfig` with the three runner files
in `encoded_jit_config`, the list, the delete, a job by id), the broker of
each runner after podrunner's `podrunner-broker-fake` at `d001608`
(`SOURCES`; the OAuth token of a client assertion, the session, the long
poll, `acquirejob`, `renewjob`, `completejob`, the results service of the
logs), the `workflow_job` webhooks `queued`, `in_progress` and
`completed` with `X-Hub-Signature-256`, and the control API under
`/_fake/` (queue, assign, the jobs, the runners, the deliveries).
`stand::http_on` (a stand-in on the caller's listener) and `stand::call`
(one HTTP/1.1 request) are new in the kit. `cargo test -p pod-testkit
--all-features`: 12 unit tests with 7 new, and 3 new tests in
`tests/github.rs` (the acceptance through the binary, the refusals of the
App JWT and of the installation token, a runner that gets no job of
another repository or label). The two plants fail their tests. CI builds
the binary static on each Linux target, and `release.yml` attaches it for
x86_64 and aarch64 musl in `SHA256SUMS`. The help and the manual of the
binary from `pod-manual` are T-946. The take of podrunner in place of its
fake broker is podrunner's, on the hand-off of the next tag.

# T-922: The schemas of `schemas/` with one source each, a check of each against its types, and a line of each change (GitHub #223)

**Source:** GitHub #223 (githome's G-31)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

githome pins the schemas of a tag by SHA-256 and checks its offers
against them. It asks for each schema as a file from the types of its
parser, a CI check that fails when the parser and the file differ, and a
line for each added field. The schemas of `pod-job` and of
`pod-hostprobe` are written from their types, and a test fails on a
difference (`crates/pod-job/src/schemas.rs`). Not known: the same for
`log.v1` and `broker-policy.v1`. No file lists the changes of a schema.
The schemas of podrunner's status and of its source wire are not in
podcrates.

## Premise

- Read: `schemas/`, `crates/pod-job/src/schemas.rs`, the ruling "Schema
  ids" (2026-11-18).
- Not read: the writers of `log.v1` and `broker-policy.v1`.
- Read: podrunner's answer, COORD-087 (PodUtils/podrunner#294), at
  podrunner `3a0cbbb`. `status.v1`: `PodUtils/podrunner:schemas/status.v1.json`
  from `PodUtils/podrunner:crates/podrunner-slots/src/status.rs` (`Status`,
  `SourceStatus`, `KindStatus`, `PinStatus`; `KindStatus.probe` is the
  `Capability` of `unit-capability.v1`), written by schemars with a test of
  drift. The source wire, version 1:
  `PodUtils/podrunner:docs/contracts/source-driver.md`,
  `PodUtils/podrunner:crates/podrunner-source/src/wire.rs` (`Request`, tag
  `op`: `hello`, `next`, `ack`, `claim`, `mint`, `report`, `audit`,
  `withdraw`, `release`; `Reply`, tag `reply`: `hello`, `events`,
  `credential`, `done`, `error`) and
  `PodUtils/podrunner:crates/podrunner-source/src/event.rs` (`Offer`,
  `Event`); each object has `"schema": 1`, and an unknown field is
  `bad-request`. Each field at `3a0cbbb` is the `v1` form; podrunner adds
  only optional fields until the move.
- podrunner changes the wire first (its T-486: the `audit` lines of
  githome's G-04; T-493: `assigned` with `keep` or `end`, G-15; T-495: the
  `host` of `hello`, G-17), with a line in its `CHANGES.md` (its T-510,
  githome's G-39).

- podrunner, PodUtils/podrunner#295 (16:30 UTC): its T-486 is done (`6ab9b0f`: each egress line of a unit goes to `audit` of its source, at most 1000, then `{ job_id, dropped }`); T-495 is partial (`ca8c308`: `hello` carries an optional `host`; open: the version of podnet); T-493 is partial (PodUtils/podrunner@T-530, and `assigned` of T-923, now in `v0.71.0`). The wire forms of the three are on podrunner `main` and in `PodUtils/podrunner:docs/contracts/source-driver.md`: the move can take them now.

## Approach

1. Each file of `schemas/` comes from its types, with a test that fails
   on a difference. Add the writer and the test where one is missing.
2. `schemas/CHANGES.md`: one line for each change of a schema (the tag,
   the schema, the field, added or changed). A check fails when a schema
   file changes with no line, and when a change that the ruling "Schema
   ids" gives a new id keeps the old id.
3. Move the types of podrunner's `status.v1` and of its source wire
   (the files above) into `pod-job`, with their schemas and examples (the
   ruling "Shared code": githome and podrunner read them; githome asked
   for it on GitHub #223). The coordinator sets the order with podrunner:
   the move takes the wire after podrunner's T-486, T-493 and T-495, so
   that each change lands once. podrunner then takes them from `pod-job`,
   and its `CHANGES.md` lines move to `schemas/CHANGES.md`.

## Prove

```sh
cargo test -p pod-job -p pod-hostprobe -p pod-broker --all-features
sh scripts/agent/check.sh
```

A field added to a parser with no change of its schema fails the check.

## Done

2026-11-18, 2bdb075, 9e24a2b and the commit of the move (the three parts):

1. Each file of `schemas/` comes from its types, with a test that fails on a
   difference: `broker-policy.v1` from `pod_broker::Policy` and `log.v1`
   from `pod_broker::Line` (`crates/pod-broker/src/schemas.rs`, with boon: 3
   new tests; `pod_core::LOG_LEVELS` is new). Plants:
   `broker-schema-not-written`, `broker-schema-open-with-rules`.
2. `schemas/CHANGES.md`: 50 rows from v0.8.0 to `next` (each tag, schema,
   field, kind and the SHA-256 of the file at the tag), with the fields of
   T-923 in v0.71.0. `scripts/check-schemas.py` (ci.yml, lint job;
   `scripts/agent/check.sh`) fails on a file with no row, on an added field
   with no row `added`, and on a removed, newly required or retyped field
   that keeps the id of the base tag. The release sets `next` to its tag
   (`docs/maintenance.md`). Plants: `schemas-change-with-no-row`,
   `schemas-removed-field-keeps-the-id`, `schemas-added-field-with-no-row`.
3. The types of podrunner's `status.v1` and source wire (at `ca8c308`) are
   in `pod-job`: `Status`, `SourceStatus`, `KindStatus`, `PinStatus`
   (`src/status.rs`), `pod_job::source::{Request, Reply, Event, Offer,
   RealJob, HostFacts, KindFacts, SourceCode, SourceError, Minted,
   MintedFile, Hidden}` with the parse and write of a line
   (`src/source/`). Schemas: `status.v1`, `source-request.v1`,
   `source-reply.v1`; 40 valid and 47 invalid examples get the same verdict
   from the types and from the schemas. The credential of the wire is
   `Minted` of `pod-job` (`Hidden`: `Debug` masked, zeroized); podrunner's
   `Credential` stays in podrunner. Fix: `Reply::Done` refused no unknown
   field (a unit variant of a tagged enum); it is `Done {}`
   (`an_unknown_field_is_refused` failed before the fix). Plants:
   `source-done-takes-any-field`, `status-schema-not-written`. `pod-job`
   lib: 23 tests. The adoption map for podrunner is in the README;
   `SOURCES` has the block of `ca8c308`. A fuzz target of the wire is T-940.

# T-923: `pod-job`: the fields of the job that githome and podrunner need (`trust_inputs.forge`, `limits.disk`, `cache`, the facts of a run report) (GitHub #223)

**Source:** GitHub #223 (githome's G-32: the crate half of podrunner's G-16, G-18, G-19 and G-20 of PodUtils/podrunner#292; G-36, the sandbox payload); the names: PodUtils/podrunner#294
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

githome sends and reads these fields, and `pod-job` has none of them:
`trust_inputs.forge` (the host of the forge of the job, for example
`github.com`); `limits.disk` in bytes; `cache` with `key` and `mode`
(`rw`, `ro` or `none`); and in the run report: the host, the unit kind,
the boundary, the image digest, the runner version, the timings, the
peak of the disk, the bytes of the network, the bytes of the cache and
`log_tail`.

## Premise

- Read: GitHub #223 (G-32), `crates/pod-job/README.md`, the ruling
  "Schema ids".
- Read: podrunner's names and units, COORD-087 (PodUtils/podrunner#294),
  its calls for githome's questions Q-1 to Q-8 on PodUtils/podrunner#292.
  Each field is optional:
  - `job-offer.v1`: `trust_inputs.forge` (string, the host name of the
    forge; G-16, podrunner T-494); `cache` (`{ key: string, mode: "rw" |
    "ro" | "none" }`; G-20, T-480); `payload` (`{ kind: "sandbox", image:
    "NAME@sha256:HEX", command: [string] }`), `idle_s` and `max_s`
    (integer seconds; G-36, T-506).
  - `limits.disk` exists (integer bytes; G-18, T-496): a kind that can
    enforce it gives the job `ENOSPC` at the size, another kind keeps the
    measured bound. podcrates reads that as the same meaning (the disk
    limit of the job), with the enforcement in `unit-capability.v1`
    (`LimitMode`), so the id stays under the rule "Schema ids"; podrunner
    agrees (PodUtils/podrunner#294).
  - `run-report.v1` (G-19, T-497; G-20): `host`, `unit_kind`,
    `boundary`, `image_digest` (`sha256:HEX`), `runner_version` (strings);
    `prepare_s`, `start_s`, `run_s`, `destroy_s` (integer seconds, rounded
    up, as `cpu_s`); `disk_peak_bytes`, `net_rx_bytes`, `net_tx_bytes`
    (integer bytes, through the egress module of the unit);
    `cache_read_bytes`, `cache_written_bytes` (integer bytes); `log_tail`
    (UTF-8, at most 65536 bytes, each credential scrubbed, only for a unit
    that failed before the runner connected). A field that a kind cannot
    measure is `unknown` with a reason, never 0.

## Approach

Take the names and units of the Premise (podrunner's calls). Each new
field is optional, so `v1` keeps its id (the ruling "Schema ids"); a
field that must be required gives `v2`. Add the fields, their
`check` rules and examples, write the schemas again, and name each field
in the hand-off COORD issue of the tag. All in one tag.

## Prove

```sh
cargo test -p pod-job --all-features
```

The parser takes and gives each field, and the schema holds it.

## Done

2026-11-18: the optional fields of the Premise (`crates/pod-job/src/parts.rs`, `offer.rs`, `report.rs`), with the names and units of podrunner but two (call C783): the sandbox of G-36 is the object `sandbox` (`image`, `command`, `idle_s`, `max_s`), as `payload` is the digest of a payload already; the reason of an `unknown` fact is in `unknown_reasons`. `host`, `unit.unit_kind` and `unit.boundary` were in `run-report.v1`, and `limits.disk` in `job-offer.v1`. `check`: a forge that is not a lower-case host name, a sandbox image that is not `NAME@sha256:HEX`, an empty command, an image digest that is not `sha256:HEX`, a `log_tail` over 65536 bytes, a key of `unknown_reasons` that names no `unknown` measured field. The schemas hold each rule but the bytes of `log_tail` (a schema counts characters): `schemas/job-offer.v1.schema.json` and `schemas/run-report.v1.schema.json` written again; the ids stay `v1` (each field is optional). Examples: `job-offer/valid-forge-cache-sandbox.json`, `invalid-sandbox-image-tag.json`, `invalid-cache-mode.json`, `invalid-forge-url.json`; `run-report/valid-phases-and-bytes.json`, `invalid-reason-of-a-count.json`, `invalid-image-digest-tag.json`, `invalid-arch.json`, `invalid-assigned-verdict.json`. podrunner added two fields from its census (PodUtils/podrunner#294, 09:15 and 11:30 UTC): `run-report.v1` `arch` (`x86_64` or `aarch64`; G-05, G-06) and `assigned` (`run_id`, `repository`, `job_name`, `verdict` `keep` or `end`, `code`; G-15); both are here. `cargo test -p pod-job --all-features`: 17 passed (20 valid and 29 invalid examples, each with the verdict of the types and of the schema). Plant `job-unknown-reason-of-a-count`, caught.

# T-925: `pod-incus`: the state of an instance, a profile with its devices, and the OOM count (PodUtils/podvm#582)

**Source:** PodUtils/podvm#582 (COORD-186 of podvm), for asks 1, 2 and 6 of PodUtils/podrunner#296 (COORD-089 of podrunner; githome's G-12 and G-18).
**Category:** feature
**Milestone:** M7
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podvm's incus tier uses `pod-incus` of `v0.70.0`. Two reads that podrunner needs are not in its `Client`, and `get` and `run_json` are `pub(crate)`; by the ruling "Shared code", podvm writes no client of the incus API beside the crate.

1. The state of an instance: `GET /1.0/instances/NAME/state`, with `cpu.usage` (nanoseconds of CPU time), `memory.usage` and `memory.usage_peak` (bytes), the usage of each disk device where the pool reports it, `processes` and `status`. podvm gives the CPU time and the peak memory of an instance in `inspect` and in the run report (PodUtils/podrunner@T-483).
2. The pool of the root disk: the device `root` of `NewInstance::devices` must name the `pool` of the profile to set the `size` of the root disk (PodUtils/podrunner@T-482). podvm asks for `Client::profile(name)` (`GET /1.0/profiles/NAME`, with its `devices`), so that it copies the `root` device of the default profile and adds `size`. A refusal of the pool (a driver with no quota, for example `dir`) reaches podvm as an error with the words of incusd.
3. The OOM count of an instance (cgroup v2 `memory.events` `oom_kill`), where the state carries it; else say that incusd does not report it.

## Premise

- Read: PodUtils/podvm#582; `crates/pod-incus/src/client.rs`, `src/instances.rs`.
- Not read: the API document of incus for `InstanceState` and `Profile` at the version that podvm runs.

## Approach

`Client::instance_state(name) -> InstanceState` with the fields of ask 1 (each optional where incusd can omit it), `Client::profile(name) -> Profile` with its `devices` as a map of string maps, and an error of incusd kept with its words. Read the API document for an OOM field of the state; where there is none, say so in the doc and in the answer to podvm. Tests against the stand-in of incusd of the crate, with the JSON of the API document.

## Prove

```sh
cargo test -p pod-incus --all-features
```

## Done

2026-11-18: `pod_incus::state` (`crates/pod-incus/src/state.rs`): `Client::instance_state(name)` gives `InstanceState` (`status`, `status_code`, `disk` of each device with `usage` and `total`, `memory` with `usage`, `usage_peak`, `total` and the swap, `cpu.usage` in nanoseconds and `allocated_time`, `processes`, `pid`), the fields of `shared/api/instance_state.go` of incus; `Client::profile(name)` gives `Profile` with its `devices` (the `pool` of the `root` disk); a refusal of incusd keeps its words and its class (`Profile not found` is `NotFound`). Ask 3: the state of incus has no OOM count; the metrics have it (`incus_memory_OOM_kills_total` of `internal/server/metrics/types.go`, from `metrics.Memory.OOMKills`): `Client::oom_kills(name)` reads `GET /1.0/metrics` and gives the sample of the instance, `None` where no sample names it. Tests: `state::tests` (the parse of the metrics: a name matched whole, a time stamp after a value, another metric with the same start; the JSON of the state with `null` disks) and `tests/instances.rs` `the_state_the_profile_and_the_oom_kills_of_an_instance` against the stand-in of incusd. `cargo test -p pod-incus --all-features`: each target passes. Plant `incus-oom-metric-name-by-prefix`, caught.

# T-927: `pod-enter`: a new session with the pty as the controlling terminal of the payload (PodUtils/podvm#584)

**Source:** PodUtils/podvm#584 (COORD-188 of podvm; PodUtils/podvm@T-1970, OQ-02 of its outside pass).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podvm run -t` opens a pty, and passes its slave to the payload as descriptors 0, 1 and 2 (`Fds::pass`). `pod-enter` makes no new session, so the slave is no controlling terminal of the payload: `os.tcgetpgrp(0)` gives `ENOTTY` while `isatty(0)` is true; the line discipline sends no SIGINT for `^C`, so Ctrl-C in `run -it` does nothing; the job control of an interactive shell does not work.

## Premise

- Read: PodUtils/podvm#584.
- Not read: the child path of `Fds` in `pod-enter` and of `spawn_joined`.

## Approach

An option of the plan, `Fds::ctty: Option<i32>` (the descriptor number in the child): in the child, after the `dup2` of the passed descriptors and before the exec, `setsid()` and `ioctl(fd, TIOCSCTTY, 0)`. A refusal of either is one line on the standard error of the payload, and the run goes on. The same for the entry of `exec` (`spawn_joined`). A test with a pty of the test: the child reads `tcgetpgrp(0)` as its own process group.

## Prove

```sh
cargo test -p pod-enter --all-features
```

## Done

2026-12-02. Commit `d06cb0e` (the code and the tests), and the commit of
the plants and this record.

- `Fds::ctty: Option<i64>` (the number in the child; `i64` as
  `Fds::pass`, the type of the last state of PodUtils/podvm#584).
  `src/ctty.rs`: the payload calls `setsid()` and `ioctl(fd, TIOCSCTTY,
  0)` after the passed descriptors, the confinement and the split of a PID
  namespace, before the sigmask reset and the exec: the payload, not the
  init or the relay, leads the session. Each entry goes through
  `spawn_with`, so `spawn`, `spawn_namespace`, `spawn_joined` and
  `spawn_userland` get it. A refusal is one line on descriptor 2 of the
  payload ("PRODUCT: the payload has no controlling terminal: setsid()
  failed with errno N", or "ioctl(FD, TIOCSCTTY) failed with errno N"),
  made before the fork, and the payload runs on.
- Tests: `ctty::tests` (the userland entry with a pty of the test: the
  payload is its process group, its session and the foreground group of
  the slave; with no `ctty` it stays in the session of the caller; a
  `ctty` on a pipe is the one line with errno `ENOTTY`, and exit 0).
  `tests/userns/ctty.rs` (run by `scripts/ci/userns-tests.sh`): in a PID
  namespace, as root and as uid 65534, the payload (pid 2) and the payload
  of a join of the run lead the session of the terminal.
- Plants: `enter-t927-no-session` (caught by the unit test) and
  `enter-t927-session-of-the-init` (the session before the split: caught
  by the userns test, "the payload leads no session of its own").
- Breaking: `Fds { pass }` literals add `ctty` (four in podvm; the release
  notes name them).

# T-929: `static-probe`: the report of `pod-job` lacks the new fields of `RunReport`, so the workspace does not build

**Source:** the clippy run of T-882 (2026-11-18).
**Category:** defect
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`cargo clippy --workspace --all-targets --all-features -- -D warnings` fails at `examples/static-probe/src/main.rs`: `error[E0063]: missing fields cache_read_bytes, cache_written_bytes, destroy_s and 10 other fields in initializer of pod_job::RunReport`. T-923 (commit 62171e1) added optional fields to `RunReport`, and the probe still builds its report with the old fields only.

## Premise

- Measured: the clippy run above on the base 329a535 of T-882 (2026-11-18); the error is in `examples/static-probe` only.
- Read: `git log main -- examples/static-probe/src/main.rs` names no later change of the file.

## Approach

The report of `job()` in `examples/static-probe/src/main.rs` gives each new optional field as `None`, or builds from a constructor of `pod-job` that a later field does not break.

## Prove

```sh
cargo clippy -p static-probe --all-targets --all-features -- -D warnings
```

## Done

2026-11-18, 6dff7fc: the report of `job()` in `examples/static-probe/src/main.rs` comes from JSON through serde, so an optional field that `pod-job` adds needs no change of the probe. The run of the probe prints the refused report and its public form. `cargo clippy --workspace --all-targets --all-features -- -D warnings`: 0 faults. The scheduled nightly at `4161d8d` (run 44283168064) failed in each job that builds the workspace with this E0063; `6dff7fc` is the tag `v0.71.0`, with `ci` 44283332297 green. The test: the clippy step of `.github/workflows/ci.yml` (`--workspace --all-targets`) builds `examples/static-probe`, and failed on the code before the fix.

# T-940: `pod-job`: a fuzz target for one line of the source wire

**Source:** T-922 (the source wire of podrunner moved to `pod_job::source`)
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`pod_job::source::parse_request` and `parse_reply` read lines from another process (a source, the scale-set sidecar, a remote mint). No fuzz target reads them; `job_offer` reads an offer alone.

## Premise

- Read: `crates/pod-job/src/source/mod.rs`, `fuzz/src/targets/job.rs`.

## Approach

Add the target `source_line` to `fuzz/`: each line goes through `parse_request` and `parse_reply`; a line that parses is written again with `request_line` or `reply_line` and reads back equal; the detail of each error holds no byte of the line longer than three bytes. Add it to the table of `fuzz/README.md` and to the stable test of the fuzz targets.

## Prove

```sh
cargo +nightly fuzz run source_line -- -max_total_time=300
```

# T-946: `pod-fake-github` and `pod-fake-githome`: the help and the manual from `pod-manual`, with the checks of each drift

**Source:** T-921 and T-948 (findings of their work); the owner's ruling "Discipline" (2026-11-15)
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The ruling "Discipline" says that each command line takes its help and
its manual from `pod-manual`: `CLI man --no-pager`, a generated help, and
a test of each drift. The binary `pod-fake-github` of `pod-testkit`
(feature `github`) prints a help that it writes by hand. It has no `man`
command, and no test compares its help with its parser. Its routes, its
control API and its made-up credentials are only in
`crates/pod-testkit/README.md`. The binary `pod-fake-githome` (feature
`githome`, T-948) has the same fault: a help that it writes by hand, no
`man` command, and no test of its commands `serve` and `source`.

## Premise

- Read: `crates/pod-testkit/src/bin/pod-fake-github.rs`,
  `crates/pod-testkit/src/bin/pod-fake-githome.rs`,
  `crates/pod-manual/README.md`, the tests of `podlab`
  (`crates/pod-lab/src/bin/podlab/tests.rs`).
- Not measured: the size of the binary with `pod-manual` and `clap`.

## Approach

Give the binary a model of `pod-manual` (the options `--listen` and
`--hook`, the exit codes 0, 1 and 2, a topic for each part: the App, the
runners, the broker, the webhooks, the control API). The help and
`pod-fake-github man [--no-pager | --roff | --json]` come from it. Its
tests call `check::texts`, `check::model`, `check::exit_codes` and
`check::flags`. The `static` job of `ci.yml` runs
`pod-fake-github man --no-pager` and `scripts/check-man.sh` on it.
`pod-fake-githome` gets the same: a model with the commands `serve`
(`--listen`) and `source` (`--server`, the variable `POD_FAKE_GITHOME`),
and a topic for the wire, the control API and the records.
`pod-testkit` then depends on `pod-manual` under the features `github`
and `githome`; `scripts/check-publish-order.py` must accept the order.

## Prove

```sh
cargo test -p pod-testkit --all-features
python3 -I scripts/check-publish-order.py
```

# T-947: `pod-job`: `status.v1` has no `draining` of a source, no `max_units` and no `units` of a host, so podrunner keeps its own `Status` (PodUtils/podrunner#305)

**Source:** PodUtils/podrunner#305 (COORD-095; PodUtils/podrunner@T-501, PodUtils/podrunner@T-505 and PodUtils/podrunner@T-508)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`pod_job::Status` and `pod_job::SourceStatus` refuse an unknown field.
podrunner's `status` has three fields more: `SourceStatus::draining` (an
operator drained the source: it takes no new offer), `Status::max_units`
(the most units of the host across its kinds; none is no cap) and
`Status::units` (the units that run now). podrunner cannot take
`pod_job::Status`, so its `schemas/status.v1.json` stays, and PodUtils/podrunner@T-508
waits.

## Premise

- Read: PodUtils/podrunner#305, `crates/pod-job/src/status.rs`,
  `schemas/CHANGES.md`, the ruling "Schema ids" (an optional field keeps
  the id).
- Not read: podrunner's `Status` at `e5a3d10`.

## Approach

Add `draining: bool`, `max_units: Option<u32>` and `units: u32` with
`#[serde(default)]` and a doc comment each. The schema `status.v1`
comes from the types again; `schemas/CHANGES.md` takes one row `added`
for each field with the tag `next`. A test: a status of before the
change (no field of the three) reads with the defaults; a status with
the three fields reads and writes back the same.

## Prove

```sh
cargo test -p pod-job --all-features status
python3 -I scripts/check-schemas.py
```

## Done

2026-11-18, commit "pod-job: status.v1 takes draining, max_units and units (T-947)". `SourceStatus::draining`, `Status::max_units` and `Status::units` have `#[serde(default)]`; `schemas/status.v1.schema.json` comes from the types again, with three rows `added` in `schemas/CHANGES.md`. The example `status/valid-capacity.json` has the three fields; `valid-running.json` has none and reads with the defaults (two tests in `status.rs`). The plant `status-units-required` fails the test of the defaults.

# T-948: `pod-testkit`: a fake of githome's source, as a program that podrunner's CI can pin (PodUtils/podrunner#306, githome's G-38 and G-40)

**Source:** PodUtils/podrunner#306 (COORD-096; githome's G-38 and G-40 on PodUtils/podrunner#292; PodUtils/podrunner@T-509)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

githome's G-38 asks for a test of githome's source in podrunner's CI that
blocks a release of podrunner. podrunner cannot get githome's source:
`PodUtils/githome` is not reachable from its sessions and CI, githome has
no released bundle, and githome's session is offline until podrunner is
complete. G-38 names a second path: a fake of githome's wire that
`pod-testkit` keeps. podcrates has the types of the wire
(`pod_job::source`, T-922) and a fake GitHub as a binary (T-921), but no
fake of a source of jobs.

## Premise

- Read: PodUtils/podrunner#306, the rows G-38 and G-40 of
  PodUtils/podrunner#292 (githome's wire: `/_runner/source/OP`, JSON),
  `crates/pod-job/src/source/`, `crates/pod-testkit/src/github/` (T-921).
- Not read: `PodUtils/podrunner:docs/contracts/source-driver.md` and
  podrunner's `source-conformance` at the head of its `main`; githome's
  own source.

## Approach

A feature `githome` of `pod-testkit` with the binary `pod-fake-githome`.
`pod-fake-githome source` is a source program of kind `program`: it
speaks `pod_job::source` on stdin and stdout, and answers as githome's
source does by its wire of G-38: `hello` with its facts, `next` with
the queued offers, `claim`, `mint`, `report`, `withdraw`, `release` and
`assigned`, and the refusals of githome (each `SourceCode`). `pod-fake-githome serve`
holds the state and a control API on loopback (queue a job, read the
reports and the refusals), as the fake GitHub of T-921 does; the program
reaches it by an address in its environment. Each release attaches the
binary for x86_64 and aarch64 musl, in `SHA256SUMS`. A test runs the
binary with the conformance steps of `source-conformance` that the entry
reads from podrunner, and one job from offer to report.

## Prove

```sh
cargo test -p pod-testkit --features githome --test githome
```

## Done

2026-11-18, this branch. The feature `githome` of `pod-testkit` (call
C786) and its static binary `pod-fake-githome`. `pod-fake-githome serve
[--listen ADDR]` prints its base URL and holds the state: the routes
`/_runner/source/session` and `/_runner/source/OP` answer each operation
of the source wire for one session, by `pod_job::source`; the control API
under `/_fake/` queues a job (the fields of `job-offer.v1` with
`repository` and `tier`), sends `cancel`, `started` and `completed`,
plants a mint error, sets `unavailable` and `revoked`, and reads the jobs
and the records `reports`, `refusals`, `withdrawals`, `releases`,
`audits`, `mints`, `assignments` and `hosts`. `pod-fake-githome source
[--server URL]` is the program of a `[[source]]` of the kind `program`;
it finds `serve` by `POD_FAKE_GITHOME`. The rules come from podrunner's
fake source and `assigned` and the contract at `b1a1a28` (`SOURCES`);
the sessions, the host facts and the control API are new. The shared
`json_answer` and `body` of the fakes moved to `src/fake.rs`. `cargo test
-p pod-testkit --features githome --test githome`: 4 tests through the
binary (the 14 steps of podrunner's `source-conformance`, one job from
its offer to its report with the control API, the refusals and the
settings with two hosts, the program with no server), 50 runs with no
failure; 2 unit tests of the offers. The plants
`testkit-githome-claimed-twice` and `testkit-githome-host-facts-ignored`
fail their tests. CI builds the binary static on each Linux target, and
`release.yml` attaches it for x86_64 and aarch64 musl in `SHA256SUMS`.
`pod_job::source` and podrunner's contract agree. The help and the
manual of the binary from `pod-manual` are T-946. The job of podrunner's
CI (PodUtils/podrunner@T-509) is podrunner's, on the hand-off of the next tag.

# T-951: `pod-testkit`: `pod-fake-githome` passes the 14 tests of podrunner's `source-conformance`, not its test 15 of a cancelled job (PodUtils/podrunner#310)

**Source:** PodUtils/podrunner#310 (COORD-100; podrunner's `b0f8a36`, PodUtils/podrunner@T-502, githome's G-27)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podrunner's `source-conformance` has 15 tests since `b0f8a36`. Test 15, `a-cancelled-job-is-reported-and-released`: after `mint`, a `report` with `exit_reason: cancelled` and a `release` are taken, and a `claim` after them gets `unknown-job`. The test of T-948 runs the 14 tests of `b1a1a28`; no test shows that `pod-fake-githome` answers test 15, and one run of the 15 tests takes one more queued job. PodUtils/podrunner@T-509 runs the 15 tests with the release asset.

## Premise

- Read: PodUtils/podrunner#310; `crates/pod-testkit/tests/githome.rs`; `crates/pod-testkit/src/githome/` (the rules of `release`: a report with no refusal code ends the job).
- Not read: `PodUtils/podrunner:crates/podrunner-source/src/conformance.rs` and `PodUtils/podrunner:docs/contracts/source-driver.md` (Tests) at `b0f8a36` or later.

## Approach

Read test 15 at podrunner's head. Add it to `the_conformance_steps_of_podrunner_pass` with its own queued job; change the fake where its answer differs. Update the SOURCES line of `conformance.rs` and `source-driver.md` to the new commit, and the README line on the jobs that one run takes.

## Prove

```sh
cargo test -p pod-testkit --features githome --test githome
```

## Done

2026-11-18, commit "pod-testkit: pod-fake-githome passes test 15 of podrunner's source-conformance (T-951)". Test 15 at podrunner `0fd2218` (`a-cancelled-job-is-reported-and-released`): `the_conformance_steps_of_podrunner_pass` claims a job, mints, reports `exit_reason: cancelled`, releases, and gets `unknown-job` for a claim after it. The fake passes it with no change: a release after a report with no refusal code ends the job. The test queues three jobs; a run ends two (tests 7 and 15). `crates/pod-testkit/SOURCES` names `conformance.rs` and `source-driver.md` at `0fd2218`; the README says to queue three jobs.

# T-952: `pod-testkit`: `pod-fake-githome` mints made-up files, so no runner of a job through podrunner's `serve` reaches the broker of `pod-fake-github` (PodUtils/podrunner#311)

**Source:** PodUtils/podrunner#311 (COORD-101; PodUtils/podrunner@T-527 and PodUtils/podrunner@T-509)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

`pod-fake-githome source` speaks the source wire, and its `mint` gives made-up files. `pod-fake-github` has `generate-jitconfig` and the broker of a JIT runner, and no source wire. podrunner's `serve` can run an offer of the fake on a real unit, but no job of the official runner: the minted files reach no broker. podrunner's lane `serve-incus-kvm` (githome's host class) and its live job of each kind against githome's source need one job from the offer of the source to the conclusion of the broker.

## Premise

- Read: PodUtils/podrunner#311; `crates/pod-testkit/src/githome/` and `crates/pod-testkit/src/github/` (T-948, T-921; calls C785 and C786).
- Not read: the form of `encoded_jit_config` that the official runner reads at its version of podrunner's runner image.

## Approach

`pod-fake-githome serve --github URL` takes the base URL of a `pod-fake-github`. With it: `POST /_fake/jobs` queues the job in the fake GitHub too (its repository, labels and `steps`, else one `run:` step), through the control API of the fake GitHub; `mint` of a claimed job calls `generate-jitconfig` of the fake GitHub with the runner name of the claim and the labels of the offer, and answers the files of the decoded `encoded_jit_config`, so the runner takes that job from the broker; `GET /_fake/jobs/ID` of githome names the id of the job in the fake GitHub, whose conclusion `GET /_fake/jobs/ID` of the fake GitHub gives. With no `--github`, `mint` stays as it is (the 15 tests of `source-conformance` pass). A test: both fakes, one job, a claim and a mint; the minted `.runner` and `.credentials` take the job from the broker of the fake GitHub, and its conclusion and the report of the source are both read. The base URL is any loopback port, so podrunner names it in `[egress]`.

## Prove

```sh
cargo test -p pod-testkit --features githome,github --test githome
```

## Done

2026-11-19, this commit. `pod-fake-githome serve --github URL` links the
fake githome to a `pod-fake-github` (call C788). `POST /_fake/jobs` also
queues the job in the fake GitHub (the repository and the labels of the
offer, `self-hosted` when it has none, and the scripts of `steps`), and
`GET /_fake/jobs/ID` names it as `github_job_id`. `mint` of a claimed job
acts as the App: the key of `GET /_fake/app`, an installation token,
`generate-jitconfig` with the runner name of the claim and the labels of
the job, `POST /_fake/jobs/ID/assign` of that job to that runner, and the
three files of the decoded `encoded_jit_config`; a step that fails is
`credential-unavailable`. With no `--github`, `mint` gives the made-up
files, and the 15 steps of `source-conformance` pass unchanged. The App
side is the module `pod_testkit::github::client`, and the feature
`githome` takes the feature `github`. The test
`a_minted_runner_takes_its_job_from_the_linked_fake_github` runs both
binaries: the official runner of the minted files takes the job of the
claim, not an older queued job of its labels, and completes it; the report
of githome and the conclusion `success` of the fake GitHub are both read.
`cargo test -p pod-testkit --features githome,github --test githome`: 5
passed. The plant `testkit-githome-runner-gets-another-job` (no
assignment) fails the test.

# T-964: `pod-release`: the bundle of Rekor v2: the inclusion proof with its signed checkpoint, and the RFC 3161 timestamp

**Source:** the work of T-104 (2026-11-19): a finding in the verifier. P1 from 2026-11-19: podrunner's
T-562 (PodUtils/podrunner#320) and the self-update of podssh (which took `pod-release` at `c9772a3`)
use the verifier.
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

`pod_release::sigstore` trusts the time of an entry and its presence in the log by Rekor's signed entry
timestamp (`inclusionPromise`), as podssh's verifier did. A bundle of Rekor v2 has no promise: it has
the inclusion proof with a signed checkpoint, and the time comes from an RFC 3161 timestamp
(`timestampVerificationData`). When the signing configuration of Sigstore's public instance sends the
cosign of a release workflow to Rekor v2, the verifier refuses each new release. The bundle of
podcrates v0.76.0 (cosign v3.1.4) still has the promise, and also the proof and a timestamp.

## Premise

- Read: `crates/pod-release/src/sigstore.rs`, `crates/pod-release/src/sigstore/rekor.rs`, the bundle
  `crates/pod-release/tests/fixtures/v0.76.0/SHA256SUMS.sigstore.json`.
- Not measured: a bundle of Rekor v2; the date at which the public signing configuration moves.

## Approach

Check the inclusion proof (RFC 6962: the leaf hash of the canonicalized body, the audit path, the root)
and the signed note of the checkpoint with the key of the log. Check the RFC 3161 timestamp with the
keys of Sigstore's timestamp authority, compiled in beside the Fulcio chain, and take the time from it
when the entry has no promise. Keep the promise where it is there. A test takes each part of the bundle
of v0.76.0, and a fixture of a bundle of Rekor v2.

The rule of the ruling "Sigstore roots" (2026-11-25): the roots are off by
default and opt-in. `pod-release` keeps its compiled roots and does no
network in its default path. A flag or a config value opts in to fetch newer
roots from TUF at run time. That fetch is T-1373.

## Prove

```sh
cargo test -p pod-release --all-features
sh scripts/plant-each.sh release-inclusion-unchecked release-timestamp-unsigned
```

## Done

2026-11-20, this commit (the code in `c70b870d3`, the plants in `786c64b23`; calls C820 and C821).
`pod_release::sigstore` verifies the inclusion proof of RFC 6962 (`sigstore/proof.rs`) with the
checkpoint as a signed note of the log (ECDSA P-256 for Rekor v1, Ed25519 for Rekor v2; a witness
line is not read), and the RFC 3161 timestamp (`sigstore/stamp.rs`: the CMS SignedData read with the
`asn1-rs` of x509-parser, no new dependency) by the compiled chain of `timestamp.sigstore.dev`. The
body is a `hashedrekord` 0.0.1 or 0.0.2. `Roots` is `{ fulcio, logs, tsa }`, with the shard
`log2025-1` of Rekor v2 and the authority from Sigstore's public trusted root (root-signing `c9bda74`),
which `SOURCES` names and a test compares. Fixtures: the bundles of v0.76.0 and v0.77.0 with each part
removed and changed (`sigstore::tests::parts`); two bundles of Rekor v2 of sigstore-conformance
(`e275ffb`, Apache-2.0, `tests/fixtures/sigstore/`) with their staging trusted root
(`sigstore::tests::rekor2`). `cargo test -p pod-release --all-features`: 65 + 8 + 13 passed (1
ignored). `plant-each.sh`: the 2 new plants and the 2 plants of T-104 (new patches) caught.
`sh scripts/agent/check.sh`: each step 0 (the test step run alone, `cargo test --workspace --all-features`, after a removal of `target/debug` for the disk).

# T-965: `pod-release`: the verifier as a static command for the CI of a product and for an installer

**Source:** the work of T-104 (2026-11-19): GitHub #223 (githome's G-34: "one verifier"), GitHub #35
(A-X-13, A-X-24); PodUtils/podrunner#320 (COORD-110 of podrunner: PodUtils/podrunner@T-562 checks the index of
its release with the verifier of `pod-release` in its dry run).
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

The verifier of T-104 is a library: a Rust consumer calls `pod_release::verify::verify_dir`. The CI of
githome and cfb, and the umbrella installer of A-X-24, need a command that checks a release directory:
the bundle of `SHA256SUMS` by an identity, each file, and the index. Today they run `cosign verify-blob`
and `sha256sum -c`, which do not check the index.

## Premise

- Read: `crates/pod-release/src/verify.rs`; `crates/pod-lab/src/bin/podlab.rs` (a static binary of a
  crate with its help from `pod-manual`); `.github/workflows/release.yml`.
- Not measured: the interface that githome and cfb want.

## Approach

A binary `pod-release` (feature `cli`): `verify --identity URI [--issuer URL] DIR` and `index` (the
reader of an index), its help and its manual from `pod-manual`, its exit codes from the classes of
`Error`. `release.yml` builds it static for x86_64 and aarch64, checks it with `scripts/check-static.sh`,
runs it over its own signed files on the tag, and publishes it beside `podlab`. Ask githome and cfb on
GitHub #223 for the interface first.

## Prove

```sh
cargo test -p pod-release --all-features
sh scripts/agent/check.sh
```

## Done

2026-11-19, this commit. The binary `pod-release` of the crate (feature `cli`, calls C804 to C807):

- `pod-release verify --repo OWNER/REPO --tag TAG [--workflow FILE] DIR [FILE...]`, or
  `--identity URI [--issuer URL]`: the bundle `SHA256SUMS.sigstore.json` of `SHA256SUMS` by the signer
  (Sigstore's public roots, compiled in), then each file of `SHA256SUMS` that `DIR` holds (with
  `--all`: each file; with `FILE...`: these files), then `release-index.json` against `SHA256SUMS`, its
  schema and the signer (`Index::signed_as`). `pod-release sums [--all] DIR [FILE...]`: the same with
  no bundle, the check of a dry run. `pod-release index [--target TRIPLE] FILE`. `pod-release man`.
  It reads files only. Exit 0, 64 (usage), 66 (a needed file is not there), 69 (a file cannot be
  read), 77 (the signature, the signer, a SHA-256 or the index), the codes of the classes of
  `pod_core`, with one line `pod-release: CLASS: WHY` on the error output.
- Its help, its manual (`man/pod-release.1`, `man/llms.txt`) and its exit codes come from `pod-manual`;
  its tests run the checks of `pod-manual` (the text rules, the parser, the generated files, the
  variables, the exit codes, the rules of the flags, the examples, and the new shared `check::help`,
  which the tests of `podlab` take too).
- The library: `verify::verify_files` and `verify::check_files` with `Which` (`Present`, `All`,
  `Named`), `verify::read_file`, `Index::signed_as`; an index that `SHA256SUMS` does not name is
  refused; a missing file is `Error::NotFound`. `pod_testkit::tamper::flip` holds the one changed
  bit of the tests.
- Release: `release.yml` builds `pod-release-x86_64-unknown-linux-musl` and
  `pod-release-aarch64-unknown-linux-musl` static (checked by `scripts/check-static.sh` and
  `scripts/check-strings.py`), puts them in `SHA256SUMS` and the index, runs `pod-release sums --all
  dist` in each run (a changed index gives 77), runs `pod-release verify --all` on the tag after the
  signature (a changed file and another tag give 77), and pushes the image
  `ghcr.io/podutils/pod-release:TAG` (call C789). `ci.yml` builds and checks it on each Linux target
  with its strings and its man page; `scripts/agent/check.sh` checks it static on x86_64 (1,767,840
  bytes).
- Proof: `cargo test -p pod-release --all-features`: 55 + 8 + 13 passed. `tests/cli.rs` runs the
  binary over the files of v0.76.0 and v0.77.0 (`tests/fixtures/v0.77.0/`: `SHA256SUMS`, its bundle,
  the index, `podlab-install.sh`): each release verifies; one changed byte of `podlab-install.sh`,
  of `SHA256SUMS`, of the bundle and of the index, and another tag, repository, workflow or issuer,
  each give 77 and one line; a missing file with `--all` or by name gives 66; an index with a field
  that the schema does not know gives 77. The plants `release-index-unread` and
  `release-named-file-missing` are caught.
- What PodUtils/podrunner@T-562 runs in its release dry run, with the asset of a tag of podcrates
  from v0.78.0 pinned by its SHA-256:
  `pod-release-x86_64-unknown-linux-musl sums --all dist`, and on its tag after `cosign sign-blob`:
  `pod-release-x86_64-unknown-linux-musl verify --repo PodUtils/podrunner --tag "$GITHUB_REF_NAME"
  --all dist`.

2026-11-19, the ci run 44569634090 at `a5901c2`: `scripts/check-strings.py` read "Standard (PKCS) #1" (an OID name that x509-parser carries) in the powerpc64le binary as the id of a work entry. A `#NNN` after a name in capitals in parentheses is now the number of a standard, as one with no parentheses was; the self-test has the case, the old rule fails on it, and `#584` after a lower-case word in prose is still a fault.

# T-966: `pod-release`: the adoption trials of podnet and podssh, and the hand-off of the crate

**Source:** the work of T-880 (2026-11-19): `docs/design.md`, section 8, step 7.
**Category:** chore
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podnet (PodUtils/podnet:src/update.rs, PodUtils/podnet:src/update/) and podssh
(PodUtils/podssh:crates/podssh-cli/src/update/) still hold their
own copies of the verifier and of the update. The ruling "Shared code" ends with one copy in
podcrates. No trial patch shows that each consumer builds and passes its tests of `update` on the
crate.

## Premise

- Read: the adoption map of `crates/pod-release/README.md`; the Done section of T-880.
- Not measured: the trial of either consumer.

## Approach

Write adoption/podnet/pod-release.patch and adoption/podssh/pod-release.patch (the glue of the
adoption map: the settings, `Source`, `Identity`, the lines of each step, the exit codes), and run
them in `adoption.yml`. Then hand the crate to each session by a COORD issue, with the tag that holds
it. Each project writes its own `release-index.json` with `scripts/release-index.py` in its release
workflow.

## Prove

```sh
cargo test -p pod-release --all-features
cargo todo check
```

## Done

2026-11-19, podssh's half: podssh took `pod-release` in `c9772a3` (PodUtils/podssh#329, PodUtils/podssh@T-850), with `v0.77.0` at `b3005e5`. Its `update/` keeps its flags, lines, exit codes, `trust()` and the lines of the way back; `sigstore.rs`, `release.rs`, `fetch.rs`, `replace.rs`, `keep.rs`, `trial.rs` and `trust/` are gone; the steps are `update::newest`, `signed`, `binary` and `install`, with `keep::rollback` and `replace::running()`; its update tests pass (4, 18 and the offline ones). `crates/pod-release/SOURCES` has `taken c9772a3` in the podssh block: `check-sources.py` gives 0 changes. podssh does not use `update::plan` (T-971). podnet's half waits for PodUtils/podnet@T-494, behind the asks of podrunner. podssh's `release.yml` writes `release-index.json` with `scripts/release-index.py` (taken at `v0.77.0` by its SHA-256) before `SHA256SUMS` from `679b940`; its run by hand 44571898795 passed (PodUtils/podssh#329: podssh's T-850 is done). podnet writes its index with its take.

2026-11-23, podnet's half: podnet took `pod-release` in `af42f0d` (PodUtils/podnet#686, PodUtils/podnet@T-494), with `v0.82.0` and the feature `fetch`; the Done of T-880 names what it uses and what it removed. `crates/pod-release/SOURCES` has `taken af42f0d` in the podnet block: `check-sources.py` with a clone of podnet gives 0 changes. podnet writes no `release-index.json` yet: the update does not need it; T-1118 holds it. Both halves are taken, and no trial file of `pod-release` stays in `adoption/`. `cargo test -p pod-release --all-features`: lib 66, 8 and 13 passed in the test binaries (0 failed).

# T-967: `pod-release`: a minisign signature beside the Sigstore bundle

**Source:** the row of `pod-release` in `docs/design.md`, section 4 (the plan of the crate).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

The plan of the crate names minisign as a second form of a signature. No consumer and no ask names a
minisign key today: each release of PodUtils signs `SHA256SUMS` with keyless cosign alone.

## Premise

- Read: `docs/design.md`, section 4; the release workflows of podcrates, podnet and podssh (keyless
  cosign only).
- Not measured: a release with a minisign signature.

## Approach

When a consumer asks, check an Ed25519 minisign signature of `SHA256SUMS` (`SHA256SUMS.minisig`) by a
public key that the caller gives, with the Ed25519 of the workspace.

## Prove

```sh
cargo test -p pod-release --all-features
```

## Start condition

A consumer or an ask names a minisign key for its releases.

# T-971: `pod-release`: `update::plan` answers `UpToDate` both for the version of this build and for an older release

**Source:** PodUtils/podssh#329 (COORD-128 of podssh: its take of `pod-release`, "no ask")
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh took `pod-release` and does not use `update::plan`. With no pinned tag, `plan` answers `UpToDate` both when the newest release is the version of this build and when this build is newer than the newest release. podssh says the two apart ("the newest release: nothing to do"; "this build is newer than TAG: nothing to do"), so it keeps its own comparison: a second copy of the rule.

## Premise

- Read: PodUtils/podssh#329; `crates/pod-release/src/update.rs` (`plan`), `crates/pod-release/src/version.rs`.
- Read: podssh's comparison at `c9772a3` (PodUtils/podssh:crates/podssh-cli/src/update/mod.rs).

## Approach

A variant `Plan::Newer` for an older release with no pinned tag, apart from `Plan::UpToDate` for the same version, with a test of both; podssh then calls `plan` and drops its comparison.

## Prove

```sh
cargo test -p pod-release --all-features plan
```

## Done

2026-11-19, this commit. `Plan::Newer`: with no pinned tag, a release older than this build is `Newer`, and a release of the version of this build is `UpToDate`. Read: podssh's comparison at `c9772a3` (PodUtils/podssh:crates/podssh-cli/src/update/mod.rs: `Ordering::Equal`, `Less`, `Greater`). Test `plan_tells_an_equal_release_from_an_older_one`; the two lines of `the_same_tag_is_not_installed_again` with an older release now give `Newer`. `cargo test -p pod-release --all-features`: 56, 8 and 13 passed. podssh can call `plan` in the next tag and drop its comparison.

# T-972: `pod-lab`: the CAs of a lab take the P-256 key and the PEM writer of `pod-acme`

**Source:** T-100 (a finding: the ruling "Shared code")
**Category:** chore
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`crates/pod-lab/src/net/tls.rs` has its own P-256 key for rcgen (`Key`, from `getrandom` of
`pod-hostprobe`) and its own `pem`. `pod-acme` has the same (`key::Key`, `certs::pem`), and the CA of a
job of `pod-broker` (T-100) takes the copy of `pod-acme`. Two copies of one capability.

## Premise

- Read: `crates/pod-lab/src/net/tls.rs`, `crates/pod-acme/src/key.rs`, `crates/pod-acme/src/certs.rs`,
  `crates/pod-broker/src/ca.rs`.
- Not measured: the size of the dependency of `pod-lab` on `pod-acme`.

## Approach

`pod-lab` takes `pod_acme::key::Key` and `pod_acme::certs::pem`, or the two move to `pod-tls` (a feature
with rcgen) and `pod-acme`, `pod-broker` and `pod-lab` take them there. Keep the tests of the lab green.

## Prove

```sh
cargo test -p pod-lab --all-features
python3 -I scripts/codegraph.py new
```

# T-973: `pod-broker`: the CA bundle of a job with curl, git, Python and Node.js in a lab

**Source:** T-100 (a finding: the tests read the TLS end with rustls clients and `openssl verify` only)
**Category:** chore
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The tests of the TLS end prove the swap and the scrub with rustls clients, and the leaf with
`openssl verify -x509_strict`. No test runs the clients of a job (curl, git over HTTPS, Python's
requests, Node.js) with the bundle of `ca::write_bundle` and the variables of `ca::env`, through the
broker, to a far end that checks the value.

## Premise

- Read: `crates/pod-broker/README.md`, "Placeholder credentials"; docs/decisions.md, C811 to C816.
- Not measured: each client with the bundle.

## Approach

A lab of `pod-lab` (T-692): the broker with its TLS end, a stand-in far end that ends TLS with a leaf of
the lab CA and answers with the `Authorization` that it got, and each client with the bundle and the
placeholder. Prove that the far end gets the value and the client prints the placeholder.

## Decision

The proof is the test target `tls_clients` of `pod-broker`, not a lab of `pod-lab` (call C822).

## Prove

```sh
cargo test -p pod-broker --all-features --test tls_clients -- --nocapture
sh scripts/ci/broker-clients-tests.sh
```

## Done

2026-11-20, this commit ("pod-broker: the clients of a job with the bundle of the job (T-973)"). The test
target `crates/pod-broker/tests/tls_clients.rs` (with `tests/clients/`) runs each client with a clean
environment, the bundle of `ca::write_bundle` and the variables of `ca::env`, through the broker on
127.0.0.1, to a far end with a leaf of its own CA that names the `Authorization` it got:

- curl, Python `urllib`, Python `requests`, Node.js (a CONNECT of its own) and Node.js `fetch` with
  `--use-env-proxy`: with no bundle each refuses the leaf; with the bundle the far end gets the value and
  the client reads the placeholder in the header and in the body; a host with no credential passes by
  the roots of the bundle, with no swap.
- git: `git clone` from `git http-backend` with the header of actions/checkout (`AUTHORIZATION: basic`)
  and with a token in the URL after a 401; a pack over `max_body` comes in chunks, scrubbed.
- curl: a body over `max_body` with `Expect: 100-continue`. cargo: `generate-lockfile` from a sparse
  registry with `auth-required`; the token is the whole value of `Authorization`.

The variables that each client reads are in `crates/pod-broker/README.md`, "Placeholder credentials".
No client refused the bundle, and no variable was missing: the broker did not change. `cargo test -p
pod-broker --all-features --test tls_clients`: 7 passed; `sh scripts/ci/broker-clients-tests.sh` (Node.js
26.13.1, `requests` 2.34.2): 7 passed, each line said. CI: the step "pod-broker with the clients of a job"
of `ci.yml`. Plants `broker-env-no-node-extra-ca-certs` and `broker-bundle-drops-the-roots`, caught. Found
and written as an entry: T-980 (the clients that read none of the variables).

# T-980: `pod-broker`: the bundle of a job for Go, Java, Deno, pip, npm and Hex

**Source:** T-973 (a finding: `tls_clients` runs curl, git, Python, Node.js and cargo only)
**Category:** chore
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`ca::env` sets the six variables of `pod_tls::BUNDLE_VARS`. Some clients of a CI job read none of them:
the JVM reads a trust store (`javax.net.ssl.trustStore`), Deno reads `DENO_CERT`, Hex of Elixir reads
`HEX_CACERTS_PATH`, the Google Cloud CLI reads `CLOUDSDK_CORE_CUSTOM_CA_CERTS_FILE`. Such a client refuses
the leaf of the job. No test runs Go, pip or npm with the bundle.

## Premise

- Read: the documents of each client for its CA file; `crates/pod-broker/README.md`, "Placeholder
  credentials"; call C811.
- Not measured: each client of the list through the TLS end.

## Approach

Add a leg to `crates/pod-broker/tests/tls_clients.rs` for each client that the host has (Go with
`SSL_CERT_FILE`, pip with a stand-in index, npm with a stand-in registry, Java, Deno, Hex), with a skip
and its reason where it is missing. For a client that reads none of the six variables, give the job the
variable that it reads in `ca::env` (a variable of the job only: `BUNDLE_VARS` is also the order in
which `pod-tls` reads a bundle), or a file in its format (a PKCS#12 trust store for the JVM), and a test
that fails without it.

## Prove

```sh
cargo test -p pod-broker --all-features --test tls_clients -- --nocapture
```

## Done

2026-11-20, this commit ("pod-broker: the bundle of a job for Go, Java, Deno, pip, npm, gcloud and Hex
(T-980)"). Measured through the broker on 127.0.0.1, each client with a clean environment:

- Go 1.24 (`crypto/x509`): `SSL_CERT_FILE`, and no other variable of the list. pip 24.0:
  `REQUESTS_CA_BUNDLE` or `CURL_CA_BUNDLE`, with a token in the URL of a simple index. npm 10.9:
  `NODE_EXTRA_CA_CERTS` alone, with the `_authToken` of an `.npmrc` from the environment. Deno 2.9.8:
  `DENO_CERT` or `NODE_EXTRA_CA_CERTS`. The Google Cloud CLI 570 with a proxy of its properties:
  `CLOUDSDK_CORE_CUSTOM_CA_CERTS_FILE` alone (with no proxy property and no CA property, its requests
  also reads `REQUESTS_CA_BUNDLE`). Hex 2.7.0 (OTP 29.0.5, Elixir 1.20.3): `HEX_CACERTS_PATH` alone.
  Java 21: no variable of a PEM file; the PKCS #12 trust store of `javax.net.ssl.trustStore` loads only
  with the trusted key usage of the JDK in each bag.
- `ca::env` adds `ca::CLIENT_VARS` after the six variables: `DENO_CERT`, `HEX_CACERTS_PATH`,
  `CLOUDSDK_CORE_CUSTOM_CA_CERTS_FILE`. New: `ca::trust_store`, `ca::write_trust_store` (PKCS #12 with no
  password) and `ca::java_options` (the value of `JAVA_TOOL_OPTIONS`, before the value of the job). Calls
  C846, C847 and C848.
- Tests of `crates/pod-broker/tests/tls_clients.rs`: `go_takes_the_bundle_by_ssl_cert_file`,
  `java_takes_the_trust_store_of_java_tool_options`, `deno_takes_the_bundle_by_deno_cert`,
  `pip_reads_an_index_that_needs_a_token`, `npm_reads_a_registry_that_needs_a_token`,
  `gcloud_takes_the_bundle_by_its_custom_ca_file`, `hex_takes_the_bundle_by_hex_cacerts_path`; each with
  no bundle refused, with the bundle the far end got the value and the job read the placeholder, a host
  with no credential by the roots; a client that reads one variable alone (Python `urllib`, Node.js, Go,
  Java, Deno, npm, gcloud, Hex) also refused with each other variable. Unit tests of `ca::trust_store`:
  `the_trust_store_holds_each_certificate_with_the_trust_of_the_jdk`,
  `the_options_name_the_store_before_the_value_of_the_job`.

`cargo test -p pod-broker --all-features --test tls_clients -- --nocapture`: 14 passed (with Deno 2.9.8
and Hex of the scratch directory). CI: the step "pod-broker with the clients of a job" of `ci.yml`, after
Erlang/OTP and a new step Go 1.26.11 (`actions/setup-go`); Deno 2.9.8 from its release with its SHA-256
(`scripts/ci/fetch-tool.sh` takes a `.zip` now). Plants `broker-env-no-cloudsdk-ca-file` and
`broker-trust-store-no-jdk-trust`, caught. Found and written as an entry: T-1005 (the versions of the
clients that no test runs).

# T-1005: `pod-broker`: the clients of a job in the versions that no test runs

**Source:** T-980 (a finding: the legs run one version of each client)
**Category:** chore
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`tests/tls_clients.rs` runs one version of each client: in CI the Java 17 of the runner, pip 24.0 of the
virtualenv, npm 10.9 and Go 1.26. A job can run another one. JDK 8 has no launcher of a source file, and
no test reads the PKCS #12 trust store with no password on it. pip 24.2 and later take the store of the
system by `truststore`, and can read another variable than `REQUESTS_CA_BUNDLE`. Java 8, 11 and 25 and
npm 11 are not run.

## Premise

- Read: `crates/pod-broker/README.md`, the table of the clients; T-980, Done.
- Not measured: the versions above through the TLS end.

## Approach

In `scripts/ci/broker-clients-tests.sh`, run `java_takes_the_trust_store_of_java_tool_options` again
with `POD_BROKER_TEST_JAVA` of each `JAVA_HOME_N_X64` of the runner (compile the client with `javac`
where the launcher of a source file is missing), and the leg of pip with a pip of the current release
(`scripts/ci/broker-clients.txt` with its SHA-256). Write each version in the table of the README.

## Prove

```sh
sh scripts/ci/broker-clients-tests.sh
```

# T-1016: `pod-release`: a line of the chain names a certificate by its subject, and a leaf of Fulcio has none

**Source:** PodUtils/podssh#334 (COORD-130 of podssh: its take of `v0.79.0`, "One ask")
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`chain::signed_by` (`crates/pod-release/src/sigstore/chain.rs`) names a certificate by its subject in
each line: "{} was not issued by {}", "{}'s signature by {}" and "{} did not hold at the time of the
signature". A leaf of Fulcio has an empty subject: its identity is in the SAN. For a leaf out of its
time, podssh's user reads `the signature of SHA256SUMS:  did not hold at the time of the signature;
nothing was replaced. ...`: two spaces, no certificate named, and no window and no time. podssh asks:
name a certificate by its subject where it has one, else by its place ("the leaf certificate", "the
intermediate certificate"), and give the window and the time. podssh's test
(PodUtils/podssh:crates/podssh-cli/tests/update.rs, `a_leaf_of_another_tag_issuer_time_or_use_is_refused`)
matches "did not hold at the time of the signature": that phrase stays.

## Premise

- Read: PodUtils/podssh#334; `crates/pod-release/src/sigstore/chain.rs`,
  `crates/pod-release/src/sigstore.rs` (`verify_with`), `crates/pod-release/src/sigstore/stamp.rs`
  (the chain of the timestamp authority), each `format!` of `crates/pod-release/src`.
- Read: the leaf of podcrates v0.76.0's bundle
  (`crates/pod-release/tests/fixtures/v0.76.0/SHA256SUMS.sigstore.json`) has an empty subject.
- Not measured: a chain of Fulcio with an intermediate that has no subject.

## Approach

One name for a certificate in each line of `chain::signed_by`: its subject, or, when its subject is
empty, its place: "the leaf certificate" (not a CA), "the root certificate" (a CA that issued itself)
or "the intermediate certificate". The line of the time gives the window of the certificate and the
time, in the RFC 3339 form of `pod_core::clock::rfc3339` that `verify` writes. The line of the issuer
gives the issuer that the certificate names. The errors of the chain of the timestamp authority start
with its name, so that "the leaf certificate" of that chain is not the leaf of Fulcio. A test with the
leaf of v0.76.0 out of its window, and with the root of Fulcio as its issuer, fails on the code before
the fix.

## Prove

```sh
cargo test -p pod-release --all-features --lib sigstore
```

## Done

2026-11-20, this commit. `chain::signed_by` names a certificate by its subject, else by its place: "the
leaf certificate" (not a CA), "the root certificate" (a CA that issued itself), "the intermediate
certificate". The new lines:

- `{name} (valid {from} to {to}) did not hold at the time of the signature ({time})`, with the RFC 3339
  times of `crate::utc` (`pod_core::clock::rfc3339`; `verify`'s line `verified:` takes the same helper).
- `{name} was not issued by {issuer}: it names {the issuer of the certificate}`, or `: it names no
  issuer`.
- `{name}'s signature by {issuer}: {why}`.
- The chain of the timestamp authority: each line starts with `the chain of the timestamp authority: `.

The same class in `crates/pod-release/src/index.rs`: a name of `SHA256SUMS`, the signature files and the
signer of an index, and the repository and the tag of the signer's URI, can be empty; they are now quoted
(`{:?}`). A log of `Roots` keeps its name unquoted: it is the caller's constant, and an empty name matches
no checkpoint. Test `sigstore::tests::a_leaf_with_no_subject_is_named_by_its_place_with_its_window`: the
leaf of v0.76.0 (no subject) one second before and one second after its window, by the intermediate of
Fulcio, and by the root of Fulcio; on the code before the fix it failed with
`left: " did not hold at the time of the signature"`. `cargo test -p pod-release --all-features`: 66, 8
and 13 passed. `cargo clippy -p pod-release --all-targets --all-features -- -D warnings` and `cargo doc`
of the crate with `-D warnings`: clean.

# T-1000: `pod-broker`: the control of a broker on the wire and the tiers of `pod-control`

**Source:** T-103 (call C843)
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod_broker::control` has a wire of its own: `{"op":"load",...}` and `{"v":1,"ok":true,"op":"load",...}`, with no id, no tier and no catalogue. podrunner hosts the broker beside its control socket of `pod-control` (T-103): two wire forms in one host are two parsers and two sets of tests, and `load` (a job token and its secrets: a new principal) has no tier above the other requests.

## Premise

- Read: `crates/pod-broker/src/control.rs` (`Broker::control_line`, `serve_control` on tokio), `crates/pod-broker/tests/control.rs`, `crates/pod-control` (T-103).
- Not measured: podrunner's egress code against the new wire.

## Approach

The broker's catalogue of `pod-control`: `load` an `Extra` of the master tier with `outlives`, `drop` operate, `list` read. `Broker` implements `pod_control::Host` (`status` gives the jobs, `metrics` the counts of the audit); the fields of each answer become its `result`. The control serves on the server of `pod-control` (std threads) beside the proxy listener of tokio, or the server of `pod-control` gets a mode for a tokio host. The tests of `tests/control.rs` keep their names, and `pod_control::conformance::check` runs against the broker. A COORD issue tells podrunner of the new wire.

## Prove

```sh
cargo test -p pod-broker --all-features --test control
```

## Done

2026-11-20, commits `f17ab298` (the control) and `3b82a329` (the plant), and this commit (the record). Calls C856 and C857.

- The wire: `pod-control` protocol 1. `control::extras()`: `load` (master, `outlives`), `drop` (operate), `list` (read); `control::catalogue()`, `control::settings(program, version)` (a line of 1 MiB, `control::MAX_LINE`). The result of each method has the fields of its old answer. A failure of the class usage is `bad-params`.
- `Broker::control(method, params)` answers the three rows, for a host that serves them on its own control socket. `control::Control` is the `pod_control::Host` of a broker: `status` (`jobs`, `ending`), `metrics` (`Broker::counts`, the count of each kind of audit line, and the gauges `jobs` and `open`), `drain` (no new `load`: `busy`), `stop` (each job dropped), `reload` (`unsupported`). `control::serve_control(broker, path, settings)` gives a `ControlServer` with `ending` (a `watch` of tokio).
- Gone: `Broker::control_line`, `control::answer_failure`, `control::VERSION`. `control::bind_unix` is now `pod_broker::bind_unix`. `libc` is a dev-dependency only.
- `pod_control::conformance::Options::extras`: each extra of the host above the tier of the caller must answer as a name that is not there.
- Proof: `cargo test -p pod-broker --all-features`: each test binary passed (the lib 21, `control` 11, `tls_clients` 14, the others as before); `tests/control.rs` keeps the names of its tests and adds `load_takes_the_master_tier_and_drop_the_operate_tier`, `the_control_of_the_broker_conforms_at_each_tier` (the conformance check at each tier, with the extras) and `drain_takes_no_new_load_and_stop_drops_each_job`; the lib test `each_line_is_counted_by_its_event_and_decision`. 30 runs of the `control` binary in a loop passed. `cargo test -p pod-control --all-features` passed (17, 13, 2, 1). The plant `broker-load-lower-tier` is caught, and `broker-bind-at-the-path` and `control-tier-refusal-names-the-method` are still caught.
- The consumers: podrunner (`podrunner-egress`) and podvm (`--net broker`) call `Broker::load` and `Broker::drop_job` in their own process and read no wire of the control; they change nothing at their take. podssh does not take `pod-broker`.
- Remains: T-1023 (the frame of `pod-control` does not wipe a line that holds a credential).

# T-1019: `pod-broker`: the cargo leg of `tls_clients` runs the proxy of rustup in a temporary directory, where it finds no toolchain

**Source:** nightly run 44696810225 at `68fbc96`, the seven jobs `cross` (for example aarch64, job 136155413782).
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`cargo_resolves_from_a_registry_that_needs_a_token` fails at
`crates/pod-broker/tests/tls_clients.rs` in each cross job: "error: rustup
could not choose a version of cargo to run, because one wasn't specified
explicitly, and no default is configured." The cross jobs run each test
binary directly, so `CARGO` is not set and the test runs `cargo` of
`PATH`, the proxy of rustup. The lab runs it with a clean environment, a
`HOME` of its own and a temporary directory as the working directory: the
proxy finds no `rust-toolchain.toml` and no settings of rustup.

## Premise

- Read: the logs of the seven jobs; the step "Run the tests" of the job
  `cross` of `.github/workflows/nightly.yml`; `crates/pod-broker/tests/clients/mod.rs`.
- Measured: the test binary with `CARGO=cargo` on this host fails with
  the same line.

## Approach

`clients::registry::cargo` gives `CARGO` when it is set, else the cargo
that `rustup which cargo` names in the directory of the test (the
toolchain of `rust-toolchain.toml`), else `cargo`.

## Prove

```sh
cargo test -p pod-broker --all-features --test tls_clients -- cargo --nocapture
```

## Done

2026-11-20, this commit. `crates/pod-broker/tests/clients/registry.rs`
has `cargo()`, and `cargo_resolves_from_a_registry_that_needs_a_token`
takes its program from it. Before the fix, the test binary with
`CARGO=cargo` (the program of the cross jobs) failed with the line of
rustup. After it, the test binary with no `CARGO` (`env -u CARGO`, as the
cross jobs run it) passes 7 of 7, with "clients: cargo took the bundle,
the far end got the value".

# T-1020: `pod-broker`: cargo on macOS does not read `SSL_CERT_FILE`, so the cargo of a job refuses the leaf of the job

**Source:** nightly run 44696810225 at `68fbc96`, the jobs `test (macos-15-intel)` (136155413747) and `test (macos-15)` (136155413754).
**Category:** defect
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`cargo_resolves_from_a_registry_that_needs_a_token` fails at
`crates/pod-broker/tests/tls_clients.rs` on both macOS jobs: "download of
config.json failed ... [60] SSL peer certificate or SSH remote key was not
OK (SSL certificate problem: unable to get local issuer certificate)". The
job has each variable of `ca::env` (the six of `pod_tls::BUNDLE_VARS`).
On Linux, cargo reads `SSL_CERT_FILE`; on macOS it reads none of the six.
curl, git, Python and Node.js take the bundle on the same jobs. A job of
podrunner on macOS has the same fault.

## Premise

- Read: the logs of the two jobs; the documents of cargo (`http.cainfo`,
  `CARGO_HTTP_CAINFO`).
- Measured on Linux: cargo with `CARGO_HTTP_CAINFO` alone takes the
  bundle.
- Not measured: a run on macOS.

## Approach

`ca::env` gives `CARGO_HTTP_CAINFO` at the end of `ca::CLIENT_VARS`
(call C855). The cargo leg of `tls_clients` runs cargo once more
with `CARGO_HTTP_CAINFO` alone, so each system proves that cargo reads it.

## Prove

```sh
cargo test -p pod-broker --all-features --test tls_clients --test credentials
```

## Done

2026-11-20, partial (commit e5274f79, call C855; the proof below). Cargo on macOS
reads no variable of `BUNDLE_VARS`. `ca::CLIENT_VARS` ends with
`CARGO_HTTP_CAINFO`, so `pod_broker::ca::env` gives it; `crates/pod-broker/README.md`, "Placeholder
credentials", names it for cargo. `cargo_resolves_from_a_registry_that_needs_a_token`
runs cargo with `CARGO_HTTP_CAINFO` alone after the run with each
variable; `the_bundle_holds_the_ca_of_the_job_and_the_roots_and_each_variable_names_it`
checks the variable (`tests/credentials.rs`). On Linux: `cargo test -p
pod-broker --all-features --test tls_clients --test credentials` passes 14
(Deno and Hex skip: not on this host) and 6, with "clients: cargo took the bundle by CARGO_HTTP_CAINFO alone".
The plant `broker-env-no-cargo-cainfo` (`ca::env` with no
`CARGO_HTTP_CAINFO`) fails
`the_bundle_holds_the_ca_of_the_job_and_the_roots_and_each_variable_names_it`.
The proof: the nightly 44739339618 at `8a2cdd9`, which holds this change,
passed `cargo_resolves_from_a_registry_that_needs_a_token` on both macOS
jobs (`test (macos-15)` 136298712070, `test (macos-15-intel)`
136298712134), with no skip line of cargo.

# T-1022: `pod-broker`: Go on macOS reads no variable of a CA file, so `go_takes_the_bundle_by_ssl_cert_file` can fail on the macOS jobs

**Source:** T-1020 (a finding: the clients of a job on macOS).
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`crypto/x509` of Go reads `SSL_CERT_FILE` and `SSL_CERT_DIR` only on a
Unix other than macOS (the document of `SystemCertPool`). On macOS it
verifies with the platform verifier and the keychains. The leg
`go_takes_the_bundle_by_ssl_cert_file` of
`crates/pod-broker/tests/tls_clients.rs` expects that Go takes the bundle
by `SSL_CERT_FILE`; it is `cfg(unix)` and runs where the host has `go`.
The macOS runners have Go, so the macOS jobs of `nightly.yml` can fail it.
A job of Go on a macOS host of podrunner refuses the leaf of the job with
each variable of `ca::env`. The table of `crates/pod-broker/README.md`
says "Go (`crypto/x509` on Linux)" and names no limit for macOS.

## Premise

- Read: the document of `crypto/x509` (`SystemCertPool`); the leg and its
  `own` list (`SSL_CERT_FILE`).
- Not measured: the leg on a macOS runner (no nightly ran it yet).

## Approach

Read the leg in the next run of the macOS jobs. If Go refuses the leaf
there: on macOS the leg checks the refusal with each variable and prints
the limit; the README names the limit of macOS for Go, and for each other
client that the macOS jobs show. A way for a Go job on macOS (a trust
setting of a keychain of the job's user, or `GODEBUG` with no system
roots) gets its own measurement before the broker gives it.

## Prove

```sh
cargo test -p pod-broker --all-features --test tls_clients -- go_ --nocapture
```

## Done

2026-11-20, commit 148a1361. Read: `src/crypto/x509` of golang/go at
`go1.26.11`, the Go of CI. `root_unix.go`, the one file that reads
`SSL_CERT_FILE` and `SSL_CERT_DIR`, has `//go:build aix || dragonfly ||
freebsd || (js && wasm) || linux || netbsd || openbsd || solaris ||
wasip1`. On darwin `root_darwin.go` gives `loadSystemRoots` a pool with
`systemPool: true`, and `Verify` with no `Roots` calls `systemVerify`
(`SecTrustEvaluateWithError`, the keychains; `verify.go`). So Go on macOS
reads no variable of a CA file; no run on macOS is necessary to prove it.
The test `go_takes_the_bundle_by_ssl_cert_file` writes a skip line with
the reason on macOS (also with `POD_BROKER_TEST_CLIENTS=required`), and
the README row of Go names the limit. The nightly run 44696810225 ran no
Go leg on macOS (its `tls_clients` had 7 tests). On Linux the leg passes
(`cargo test -p pod-broker --all-features --test tls_clients -- go_`: 2
passed); `sh scripts/agent/check-macos.sh`: "0 faults". A way for a Go
job on macOS: T-1031.

The proof on the runners: the nightly run 44792996234 at `62b8039`, the jobs `test (macos-15)`
(136485246727) and `test (macos-15-intel)` (136485246485): "skipping, Go
on macOS verifies with the keychains and reads no SSL_CERT_FILE or
SSL_CERT_DIR", then `go_takes_the_bundle_by_ssl_cert_file ... ok`, on
each.

# T-1023: `pod-control`: the bytes of a line that holds a token or a secret are not wiped

**Source:** T-1000 (the control of `pod-broker` on `pod-control`)
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A request of the control can hold a credential: the master token of `auth`, and the job token and the values of the secrets of the broker's `load`. The server of `pod-control` keeps the bytes of each line in memory that it frees with no wipe: the buffer of `frame::Lines` (`drain` leaves the bytes of a line in its capacity, and a growth of the buffer leaves a copy), the `String` of the line, the `serde_json::Value` of `wire::parse` (it clones `params`), and the `params` of `Call`. The old control of the broker read each line into a `Zeroizing<Vec<u8>>`; `pod_broker::Token` and `Secrets` wipe their own copies, but the copies of the frame stay.

## Premise

- Read: `crates/pod-control/src/frame.rs` (`Lines::next_line`), `src/server.rs` (`serve_connection`, `request`, `Call`), `src/wire.rs` (`parse`), `crates/pod-broker/src/control.rs` (`LoadParams`).
- Not measured: the bytes of a token in the freed memory of a server.

## Approach

`Lines` keeps its buffer in `Zeroizing` and wipes the bytes of each line that it gives (the drained part and the old buffer at each growth). `serve_connection` wipes the text of each line after `wire::parse`. `wire::parse` moves `params` out of the map in place of a clone. `Call` wipes each string of its `params` (a walk over the `Value` with `zeroize`) after the answer of the host, and `Token` of `pod-control` keeps its text in `Zeroizing`. The client wipes the line that it writes for `auth`.

## Prove

```sh
cargo test -p pod-control --all-features
```

A unit test reads the buffer of `Lines` and its spare capacity after a line with a token, and finds no byte of the token; a test of `Call` finds no byte of a param string after the answer.

## Done

2026-11-20, this commit. `Lines` of `pod-control` reads into a buffer in
`Zeroizing`, gives each line as `Zeroizing<String>`, wipes the bytes that
a line leaves in the buffer, and grows into a new buffer and wipes the old
one. `wire::parse` wipes the object that it read on each path and moves
`params` and `result` out of it; `Request` and `Call` wipe their params at
their drop (`wire::wipe`, a walk over the strings and the keys of a
`Value`). `request_line` and `answer_line` write a line of its exact
length as `Zeroizing<String>`. `auth` reads the token in place; the client
wipes the params of each call after the write; `Token` keeps its text in
`Zeroizing`. `pod_broker::Secrets` wraps each value at its read, so a map
that fails to read after its first value drops no plain copy.
`pod_testkit::freed::Scanning`, the allocator of a test binary, searches
each freed block for a marker. `no_freed_block_holds_a_token_of_a_line`
(`crates/pod-control/tests/wipe.rs`) found 51 freed blocks with the token
before the fix and 0 after (20 of 20 runs);
`no_freed_block_of_the_control_holds_a_token_or_a_secret`
(`crates/pod-broker/tests/control_wipe.rs`) found 27 before the fix, 1
with the fix of `pod-control` alone (the `Secrets` read), and 0 after (20
of 20 runs). `a_line_that_was_given_leaves_no_byte_in_the_buffer` reads
the live buffer of `Lines`. The plant `control-call-params-not-wiped` is
caught; each other wipe, removed in turn, also fails the test. Not wiped:
the scratch buffer of `serde_json` for a string with an escape (T-1048),
the copies in the socket buffers of the kernel, and a copy that a host
makes itself.

# T-1026: `pod-unit`: a dispatcher of the service control manager, so that a static program runs as a Windows service

**Source:** T-102 (a finding: the form of a Windows service, call C859).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`pod_unit::windows::service_commands` makes a Windows service with
`sc.exe`. The service control manager starts the program and waits for its
call of `StartServiceCtrlDispatcherW`; a program that does not call it is
ended with error 1053 after 30 s. No program of PodUtils calls it, and no
crate of podcrates gives it. A stop of the manager must reach the drain of
the program, as `KillMode=mixed` does on systemd.

## Premise

- Read: the form of `crates/pod-unit/src/windows.rs`; the documents of
  `StartServiceCtrlDispatcherW`, `RegisterServiceCtrlHandlerExW` and
  `SetServiceStatus`.
- Not measured: a service of a static program on a Windows runner.

## Approach

Add `pod_unit::windows::serve(name, run)` behind `cfg(windows)`: the
dispatcher on the main thread, `run` on its own thread with a stop signal
(a channel), `SERVICE_RUNNING` after `run` says ready, `SERVICE_STOP_PENDING`
with a wait hint while it drains, the exit code of `run` as the service
exit code (78 stays 78). windows-sys alone, no other crate. A program calls
it when its argument says that the manager started it.

## Prove

```sh
cargo test -p pod-unit --all-features
sh scripts/agent/check-windows.sh
```

A test of the Windows jobs of `nightly.yml` makes a service of a test
binary with the commands of `service_commands`, starts it, stops it, and
reads its exit code; it skips with its reason where the runner gives no
administrator.

## Done

2026-11-21, this commit. `pod_unit::windows::serve(NAME, WORK)` (on
Windows; windows-sys alone, with the feature `Win32_Foundation` added): the
dispatcher of the manager on the thread of the caller, `WORK` on the thread
of the service (`crates/pod-unit/src/service_scm.rs`). `WORK` takes a
`Service`: `ready` (`SERVICE_RUNNING`, a stop and a shutdown accepted),
`starting(HINT)`, `stopping(HINT)` (`SERVICE_STOP_PENDING` with the next
checkpoint), and `stop()`, the channel of `Signal::Stop` and
`Signal::Shutdown`. The handler reports a pending stop with `WAIT_HINT`
(30 s) at once, then sends the signal. The end of `WORK` reports
`SERVICE_STOPPED` with `exit_codes(CODE)`: 0, or
`ERROR_SERVICE_SPECIFIC_ERROR` and the code (78 stays 78); a panic is
`PANIC_CODE` (101). `serve` returns the code; a program that the manager did
not start gets `Class::Usage`. The states and the codes are free of calls of
Windows (`crates/pod-unit/src/service.rs`, `Report`), so their tests run on
each host: `service::tests::an_exit_code_of_the_work_stays_the_code_of_the_service`,
`service::tests::a_service_reports_running_after_ready_and_a_pending_stop_while_it_drains`,
`service::tests::a_work_that_ends_in_its_start_stops_with_its_code`. The
plants `unit-service-code-lost` and `unit-service-ready-after-stop` are
caught.

The live proof is `crates/pod-unit/tests/service_live.rs` (no libtest), on
the Windows runners of the job test of `nightly.yml` (windows-2025 and
windows-11-arm), by `scripts/ci/windows-service-tests.sh`, where a skip
fails: the program that the manager did not start gets `Class::Usage`; then
`install::install_system` makes a service of a copy of the test binary
(the commands of `windows::service_commands`, the account `NT SERVICE\NAME`)
and starts it; the test reads running with the stop accepted, stops it by
`ControlService`, reads the pending stop with the hint of the drain of the
work (checkpoint 2), ends the drain, reads the exit codes of the stopped
service (78, then 0), and `install::remove_system` leaves no service. It
skips with its reason on a host with no administrator, and on each other OS.
Not run on this host (Linux): `sh scripts/agent/check-windows.sh` gives 0
faults, and clippy of pod-unit for `x86_64-pc-windows-gnu` with `-D
warnings` passes. podrunner's take: the adoption map of
`crates/pod-unit/README.md`.

# T-1027: `pod-unit`: the install and the removal of a unit of the system

**Source:** T-102 (the install of the user is done; the system is left).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`pod_unit::install` installs and removes a unit of the user alone. A unit
of the system (`/etc/systemd/system/NAME.service`, a LaunchDaemon, a Windows
service) is rendered as text, and a person or the program's own code puts
it in place. podssh has the steps of a system install of systemd
(`PodUtils/podssh:crates/podssh-cli/src/node_install/system.rs` and
`system_install.rs`: the probes of root, of systemd as the manager, of the
passwd entry of the user and of its cache; the writes with no link
followed); cfb asks for a system unit of a named user (A-S-02, A-N-11).

## Premise

- Read: podssh's `system.rs` and `system_install.rs` at
  `db0db54f14dbc335dd906ae112074cd9339c16d7`.
- Not measured: an install of the system on a host.

## Approach

Add `install::install_system` and `install::remove_system` with the probes
as values that the caller gives (as podssh does, so that a test needs no
root): systemd (the unit at 0644, the credential files checked as root's
and private, `daemon-reload`, `enable`, `restart`), launchd
(`/Library/LaunchDaemons`, `launchctl bootstrap system`), Windows (each
command of `service_commands`, then `sc.exe start`). A removal leaves
nothing and refuses a file of another mark. Move podssh's tests of the
probes with their names.

## Prove

```sh
cargo test -p pod-unit --all-features
```

A test of `ci.yml` as root (the root scripts of CI) installs a unit of the
system of a test binary with `DynamicUser=yes`, reads its state with
`systemctl show`, and removes it; the directory of the units is then as
before.

## Done

2026-11-21, this commit (call C885). `pod_unit::install` (`src/install.rs`, `src/install_system.rs`, `src/install_ways.rs`):

- `install_system(UNIT, FORM, SYSTEM_PLACES, HOST)`, `remove_system`, `probe_system`, `SystemPlaces` (default `/etc/systemd/system`, `/Library/LaunchDaemons`), `Form::Service`, `FileMeta`. The probes are methods of `Host` with a default that reads this host: `admin` (the effective uid 0; on Windows `OpenSCManagerW` with `SC_MANAGER_CREATE_SERVICE`), `systemd_booted` (`/run/systemd/system`), `file_meta` (the owner and the mode, no link followed). The account is `id -u NAME` through `Host::run`.
- Before any write: the form holds the unit; the privilege, else `Class::Refused`; systemd as the manager; the account on the host and not root; each file of a secret and the file of variables of root (systemd) or of the account (launchd) with no access for others. systemd: the unit at 0644, `daemon-reload`, `enable`, `restart`; launchd: the plist, `bootstrap system PATH`; Windows: `sc.exe qdescription` for the mark, each command of `windows::service_commands`, `sc.exe start` (a service of an earlier install: `stop`, its `Environment` deleted, `config` in place of `create`). A unit that does not start is removed; a file or a service of another mark is refused and stays; a removal leaves nothing of the unit, and leaves the files of the secrets and the state directory.
- A finding, fixed in place: `systemd::render` put any account in `User=`; a name is now 1 to 32 of `A-Z a-z 0-9 _ . -`, not first a `-`.
- `TMPDIR=/tmp cargo test -p pod-unit --all-features`: 46 tests pass. `tests/install_system.rs`, 8 tests with the fake host of `tests/common/fake.rs`: `a_unit_of_the_system_is_written_enabled_and_started_and_its_removal_leaves_nothing`, `a_caller_with_no_privilege_is_refused_before_any_write`, `each_missing_part_of_a_system_install_is_refused_with_its_words` (podssh's test with its name), `a_unit_of_the_system_that_does_not_start_is_not_left_behind`, `a_file_or_a_service_of_another_program_is_refused_and_stays`, `a_launch_daemon_runs_as_its_user_in_the_domain_of_the_system`, `a_windows_service_is_made_by_its_commands_started_and_deleted`, `a_form_of_the_user_alone_is_refused_for_the_system_and_a_probe_finds_the_manager`. `tests/system_live.rs`, `a_unit_of_the_system_runs_on_the_systemd_of_this_host_and_its_removal_leaves_nothing` (`DynamicUser=yes`, a credential, `systemctl show`, the directory of the units as before): it skips here (no systemd as PID 1); `scripts/ci/root-unit-tests.sh` runs it as root in `ci.yml`, where a skip fails.
- The plant `unit-system-install-no-root-check` (the check of the privilege gone from the form systemd) is caught: "no privilege".
- `sh scripts/agent/check-windows.sh` and `sh scripts/agent/check-macos.sh`: 0 faults.

# T-1028: `pod-release`: the trial run of a new binary on `pod_core::process::run_bounded`

**Source:** T-102 (a finding: the ruling "Shared code").
**Category:** chore
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`pod_core::process::run_bounded` runs a program within a limit and reads
its output while it runs (T-102). `crates/pod-release/src/trial.rs` has its
own loop of the same steps (a spawn, a read of the pipes in threads, a
wait with a deadline, a kill), as podnet's `run_limited` has. Two copies of
one capability drift.

## Premise

- Read: `crates/pod-release/src/trial.rs` and
  `crates/pod-core/src/process.rs`.
- Not measured: none.

## Approach

`trial::check` calls `run_bounded` with no input, and keeps its own check
of the first line and of the version. The tests of `trial.rs` keep their
names.

## Prove

```sh
cargo test -p pod-release --all-features
```

# T-1030: `pod-actions-store`: the git tests on the Windows jobs, with the forge URL of a Windows path

**Source:** T-1021 (the lookup of `host::tool` now finds git on Windows).
**Category:** measurement
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The five tests of `crates/pod-actions-store/tests/git.rs` skipped on the
Windows jobs of `nightly.yml` with "this host has no git that can
execute". After T-1021 `need_tool!("git")` finds `git.exe`, and the tests
run there. `Repos::forge` makes the base of the forge with
`format!("file://{}/", root.display())`: on Windows that is
`file://C:\...\`, a form that git for Windows can refuse. Each other test
that asks for a tool and is not `cfg(unix)` runs there too.

## Premise

- Read: `crates/pod-actions-store/tests/git.rs`; `crates/pod-actions-store/src/git.rs`
  (`Git::scheme`, `protocol.file.allow`); the list of the tests that ask
  for a tool with no `cfg(unix)`.
- Not measured: the tests on a Windows runner; the answer of git for
  Windows to `file://C:\...`.

## Approach

Read the jobs `test (windows-2025)` and `test (windows-11-arm)` of the
next nightly run. For a refusal of the URL, make the base a URL of the
path with `/` (`file:///C:/...`) in the test. Fix each other failure, or
write it as an entry.

## Prove

```sh
sh scripts/agent/check-windows.sh
cargo test -p pod-actions-store --all-features --test git
```

## Start condition

A nightly run at a commit with T-1021.

## Done

2026-11-21, the measurement. The nightly run 44792996234 at `62b8039`, the jobs
`test (windows-2025)` (136485246423) and `test (windows-11-arm)`
(136485246656): `tests\git.rs` of `pod-actions-store` ran its five tests
with no skip line, and each passed ("5 passed; 0 failed", 2.97 s and
4.64 s): `git_resolves_a_tag_an_annotated_tag_and_a_branch`,
`git_resolves_a_full_ref_and_a_commit_id`,
`git_resolves_head_to_the_default_branch`,
`git_gives_the_tar_of_a_commit_with_one_top_directory`,
`git_feeds_a_resolve_through_a_composite_action_and_back_offline`. So git
for Windows takes the base `file://C:\...\` of `Repos::forge`; no change
of the test is necessary. The other skip lines of the two jobs are the
tests of the skip itself (`no-such-tool-of-pod-testkit`,
`/no/such/dir/no-such-tool`) and two of Linux only (user and mount
namespaces, `pod-hostprobe`); each job has 534 "test result: ok" lines
and no failed one.

# T-1031: `pod-broker`: a Go job on macOS refuses the leaf of the job, and no variable gives Go the CA

**Source:** T-1022 (a finding: the read of `crypto/x509` of Go 1.26.11).
**Category:** measurement
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

On macOS `crypto/x509` of Go verifies with the Security framework and
the keychains: `root_unix.go`, the one file that reads `SSL_CERT_FILE`
and `SSL_CERT_DIR`, does not build for darwin (T-1022). A Go job on a
macOS host of podrunner refuses the leaf of the job with each variable of
`ca::env`, and the broker gives it no other way. `GODEBUG` with
`x509usefallbackroots=1` acts only on a program that calls
`x509.SetFallbackRoots`.

## Premise

- Read: `src/crypto/x509/root_darwin.go`, `root_unix.go`, `verify.go` and
  `cert_pool.go` of golang/go at `go1.26.11`.
- Read: the macOS jobs of the nightly 44739339618 have no `go` in `PATH`
  ("skipping, this host has no go that can execute" in
  `tls_clients`), so the measurement needs a step that installs Go in
  the job.
- Not measured: a trust setting of the CA in a keychain of the user of the
  job (`security add-trusted-cert -r trustRoot -k KEYCHAIN`), with no
  prompt and with no change of the keychains of the host.

## Approach

Measure on a macOS runner: a keychain of the job (`security
create-keychain`, the CA with `add-trusted-cert`, the keychain in the
search list of the user of the job), a Go client of `tls_clients` against
the leaf, and the cleanup at the end of the job. If it holds without a
prompt and without root, give it as a step of `ca` for podrunner;
otherwise the README names the limit for a Go job on macOS.

## Prove

```sh
cargo test -p pod-broker --all-features --test tls_clients -- go_ --nocapture
```

# T-1040: `pod-control`: the doc test of `conformance` calls `Client::connect_unix`, which Windows does not have

**Source:** nightly run 44739339618 at `8a2cdd9`, the jobs `test (windows-2025)` (136298711690) and `test (windows-11-arm)` (136298712317).
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The doc test of `crates/pod-control/src/conformance.rs` fails to compile
on Windows: "error[E0599]: no associated function or constant named
`connect_unix` found for struct `Client` in the current scope". The
example calls `Client::connect_unix`, which is `cfg(unix)`. It is the one
failure of the two Windows jobs; the 11 tests of `tests/pipe.rs` pass
there.

## Premise

- Read: the logs of the two jobs.
- Measured: `cargo test --doc -p pod-control --all-features --target
  x86_64-pc-windows-gnu` with zig as the linker and `true` as the runner
  (T-1044) gives the same E0599 at `783a657c`.

## Approach

The function of the example is `cfg(unix)`; the text names
`Client::connect_pipe` for Windows.

## Prove

```sh
cargo test -p pod-control --all-features --doc
```

## Done

2026-11-20, this commit. The function of the doc example has
`#[cfg(unix)]`; the text above it names `Client::connect_pipe` for
Windows. The compile of the doc tests for `x86_64-pc-windows-gnu` (the
recipe of T-1044): the test
`crates/pod-control/src/conformance.rs - conformance (line 10)` compiles
(1 passed); with the old text it fails with E0599, as on the runners. The
form of the example for Windows runs in
`tests/pipe.rs::a_pipe_answers_each_method_and_conforms`, which passed on
both Windows jobs. On Linux: `cargo test -p pod-control --all-features`
passes 19, 2, 13 and the doc test.

The proof on the runners: the nightly run 44792996234 at `62b8039`, the jobs
`test (windows-2025)` (136485246423) and `test (windows-11-arm)`
(136485246656): `crates\pod-control\src\conformance.rs - conformance
(line 10) - compile ... ok` on each.

# T-1041: `pod-control`: on macOS the timeout of a Unix socket whose peer closed fails with EINVAL, so a read of the end is an error

**Source:** nightly run 44739339618 at `8a2cdd9`, the jobs `test (macos-15)` (136298712070) and `test (macos-15-intel)` (136298712134).
**Category:** defect
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

Two tests of `pod-control` fail on both macOS jobs:

- `frame::tests::two_lines_in_one_read_are_two_lines`: "called
  `Result::unwrap()` on an `Err` value: Os { code: 22, kind: InvalidInput,
  message: \"Invalid argument\" }" at the read after the drop of the peer.
- `a_reply_before_the_request_is_read` (`tests/server.rs`, the case of
  podrunner): "not an error of the server: Err(Io(Os { code: 22, ... }))".

`frame::Lines::next_line` sets the read timeout before each read. Darwin
refuses each socket option with `EINVAL` when both directions of the
socket are shut, as after the close of the peer. So a client of
`pod-control` on macOS gets an I/O error in place of the `busy` or
`refused` line that the server wrote before its close, and a server gets
an error in place of the end of a client.

## Premise

- Read: the logs of the two jobs; `next_line` and the `Stream` impl of
  `UnixStream` (`crates/pod-control/src/frame.rs`).
- Not measured: the fix on a macOS host (the next run of the macOS jobs of
  `nightly.yml` proves it).

## Approach

The `Stream` impl of `UnixStream` takes an `EINVAL` of the system from a
set of a timeout on Darwin as no error: a read of a shut socket gives its
bytes, then the end, and a write fails at once, so no call waits.

## Prove

```sh
cargo test -p pod-control --all-features --lib frame
cargo test -p pod-control --all-features --test server
```

## Done

2026-11-20, partial (the proof is the next run of the macOS jobs of
`nightly.yml`). `frame::shut_needs_no_timeout` takes the raw `EINVAL` of
a set of a timeout as `Ok` on `target_vendor = "apple"`; the impl of
`Stream` for `UnixStream` calls it for the read and the write timeout.
New tests: `frame::tests::only_the_einval_of_darwin_needs_no_timeout`
(a raw `EINVAL` is no error only on Darwin; an `InvalidInput` of the
standard library and another code stay errors) and
`frame::tests::a_closed_peer_with_bytes_left_gives_the_bytes_then_the_end`.
On Linux: `cargo test -p pod-control --all-features` passes 19 unit
tests, 2, 13 and the doc test.

The proof: the nightly run 44792996234 at `62b8039`, the jobs `test (macos-15)` (136485246727) and
`test (macos-15-intel)` (136485246485). On each job these tests ran and
passed: `frame::tests::two_lines_in_one_read_are_two_lines`,
`frame::tests::only_the_einval_of_darwin_needs_no_timeout`,
`frame::tests::a_closed_peer_with_bytes_left_gives_the_bytes_then_the_end`
(the unit tests of `pod-control`) and `a_reply_before_the_request_is_read`
(`tests/server.rs`).

# T-1042: `pod-broker`: the Node.js of Homebrew reads `SSL_CERT_FILE`, so the node and npm legs of `tls_clients` fail on macOS

**Source:** nightly run 44739339618 at `8a2cdd9`, the jobs `test (macos-15)` (136298712070) and `test (macos-15-intel)` (136298712134).
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`node_takes_the_bundle` and `npm_reads_a_registry_that_needs_a_token`
fail on both macOS jobs: "assertion `left != right` failed: node with no
NODE_EXTRA_CA_CERTS: exit Some(0)" (and the same for npm) at
`crates/pod-broker/tests/tls_clients.rs:153`. With each variable of the
bundle but `NODE_EXTRA_CA_CERTS`, the client took the leaf of the job.
The macOS runners install Node.js with Homebrew
(the script `install-node.sh` of the macOS images of actions/runner-images:
`brew_smart_install "node@VERSION"`), and the formula of Homebrew builds
it with `--openssl-use-def-ca-store` (`Formula/n/node.rb`). That build
takes the default store of OpenSSL, which reads `SSL_CERT_FILE`. The
README of `pod-broker` said that Node.js reads `NODE_EXTRA_CA_CERTS`
alone.

## Premise

- Read: the logs of the two jobs; the install script of the runner
  images; the formula of Node.js of Homebrew; `configure.py` of Node.js
  v24.11.0 (`--openssl-use-def-ca-store` adds the define
  `NODE_OPENSSL_CERT_STORE`, which `process.config.target_defaults.defines`
  shows).
- Measured: the Node.js 22 of this host gives `false` for the probe; the
  node and npm legs pass here.
- Not measured: the probe and the legs on a macOS runner (the next run of
  the macOS jobs of `nightly.yml`).

## Approach

The node and npm legs ask the `node` for its store: with the define
`NODE_OPENSSL_CERT_STORE`, the variables that it alone reads are
`NODE_EXTRA_CA_CERTS` and `SSL_CERT_FILE`, so the leg without them
proves the refusal. The README names the build of Homebrew.

## Prove

```sh
cargo test -p pod-broker --all-features --test tls_clients -- node npm --nocapture
```

## Done

2026-11-20, partial (the proof is the next run of the macOS jobs of
`nightly.yml`). `clients::node_own` (`crates/pod-broker/tests/clients/mod.rs`)
probes `process.config.target_defaults.defines` for
`NODE_OPENSSL_CERT_STORE` and prints a line when the build has it;
`node_takes_the_bundle` and `npm_reads_a_registry_that_needs_a_token`
take their `own` variables from it (npm from the `node` of `PATH`). The
rows of Node.js and npm in `crates/pod-broker/README.md` name the build
of Homebrew. On Linux: `cargo test -p pod-broker --all-features` passes,
the `tls_clients` legs of node and npm among them.

The proof: the nightly run 44792996234 at `62b8039`, the jobs `test (macos-15)` (136485246727) and
`test (macos-15-intel)` (136485246485). On each job
`node_takes_the_bundle` and `npm_reads_a_registry_that_needs_a_token`
(`tests/tls_clients.rs`) ran and passed. Before the change both failed on
these hosts with exit 0 of the leg with no `NODE_EXTRA_CA_CERTS`, so the
probe gave the define of the store of OpenSSL there. The line "takes the
default store of OpenSSL" is not in the logs: it was a `println!`, which
the harness holds for a test that passes. `node_own` now writes it to the
standard error of the process (this commit), so the
next macOS run shows it.

# T-1048: `pod-control`: the scratch buffer of `serde_json` keeps a string of a line with an escape, with no wipe

**Source:** T-1023 (a finding of `tests/wipe.rs`).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

`wire::parse` reads a line with `serde_json::from_str`. A JSON string with
an escape (`\n`, `\"`, `\\`, `\uXXXX`) is decoded into the `scratch` buffer
of the `Deserializer` of `serde_json`, and the deserializer frees that
buffer at its drop with no wipe. A token that holds `"` or `\` (a job token
of `pod-broker` is printable ASCII, so it can) then stays in freed memory.
The `scratch` buffer is private: the crate cannot wipe it.

## Premise

- Read: `crates/pod-control/src/wire.rs` (`take_object`); the `StrRead`
  of `serde_json` 1.0.154 (`parse_str` decodes an escape into `scratch`).
- Measured: `no_freed_block_holds_a_token_of_a_line` with one more line,
  `{"schema":1,"id":7,"method":"version","params":{"t":"MARKER\n"}}`,
  finds 2 freed blocks with the marker (the largest 48 bytes). Each line
  of the test with no escape finds 0.
- Not measured: the tokens of podrunner (a token of hex or base64 has no
  escape in JSON).

## Approach

Read a line of the control with a JSON reader of the crate that gives a
`serde_json::Value` and decodes each escape into a buffer in `Zeroizing`;
the lines are small and their grammar is plain JSON. Hold it to
`serde_json` with the fuzz target `control_line` (the same value for each
line that both read). Other way: a fork of `serde_json` in `vendor/` whose
`Deserializer` wipes `scratch` at its drop. Then add the line with an
escape to `tests/wipe.rs`.

## Prove

```sh
cargo test -p pod-control --all-features --test wipe
```

## Done

2026-11-21, this commit. `wire::parse` reads a line with `json::read`, a
JSON reader of the crate (call C883), not with `serde_json::from_str`. It
decodes a string with an escape into the buffer of the string, of the
length of its text, so no buffer grows and no scratch copy stays. It wipes
a part of a value that fails to read and a value that a later key of the
same name replaces; `serde_json` drops both with no wipe (measured: a line
that is not JSON after a token gives 1 freed block with the token, and a
key that comes twice 1, each with no escape). The client wipes the answer
of each call back after the write (a finding of the new test: 1 freed
block). `no_freed_block_holds_a_token_of_a_line` (`tests/wipe.rs`, with 6
lines whose token has `\n`, `\"`, `\\`, `\u0041`, `\t`, an escape in a key,
2 lines that are not JSON, a key twice, and a request and a call back
whose token has `"`, `\`, a line end and `\u0001`) found 21 freed blocks
with the token before the fix and 0 after, 20 of 20 runs.
`no_freed_block_of_the_control_holds_a_token_or_a_secret`
(`crates/pod-broker/tests/control_wipe.rs`, a `load` with `\"` and `\\` in
the token and the secret, one with `\u0041` in a line of `raw`, and a
token with a line end) found 6 before the fix and 0 after, 20 of 20 runs.
`each_text_reads_as_serde_json_reads_it`,
`the_depth_of_arrays_and_objects_is_the_one_of_serde_json` and
`a_string_with_an_escape_does_not_grow_its_buffer` hold the reader to
`serde_json`; the fuzz target `control_line` compares the two on each
input (`cargo test --lib` of `fuzz/`: the seeds, 2 new, and 2000
mutations). A plant that decodes `\n` as `\r` fails both. The plants
`control-line-read-by-serde-json` and `control-call-back-answer-not-wiped`
are caught. `request_line` and `answer_line` with an escaped token leave
no copy: the writer of `serde_json` writes each escape from a constant or
from the stack to the formatter. Not wiped: the copies in the socket buffers of the kernel,
and a value that the host copies itself; the side paths of the server
that drop an answer are T-1060.

# T-1060: `pod-control`: an answer that the server drops on a side path, after a timeout or a spent budget, is not wiped

**Source:** T-1048 (a finding of the read of `server.rs`).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The server of `pod-control` wipes the params of each request and of each
call back, but drops an answer with no wipe on four side paths:

- `server.rs`, the loop of a delegated request: the answer of the host
  after the calls back are spent (`spent`) is replaced by `budget`.
- `server.rs`: `reply.send(result)` of the answer of a call back fails
  when `Context::call` stopped its wait (`recv_timeout`).
- `Call::answer`: `reply.send(ToConn::Answer(outcome))` fails when the
  thread of the connection stopped its wait (`busy`), and an answer that
  is sent but not read is dropped with the channel.
- `Context::call`: an answer that comes after the wait is dropped with the
  channel.

An answer of a call back comes from the client, and an answer of the host
can hold a value that the host made; either can hold a credential.

## Premise

- Read: `crates/pod-control/src/server.rs` (`Call::answer`, the loop of a
  delegated request, `call_back`), `crates/pod-control/src/host.rs`
  (`Context::call`).
- Not measured: each path with the scanning allocator.

## Approach

Wipe the outcome on each path: `wire::wipe_outcome` of the answer that
`spent` replaces; the value of a failed `send` (`SendError(Ok(v))`); a
`Drop` of the receiver side that drains the channel and wipes each queued
answer. Add to `tests/wipe.rs` a host that answers after the answer wait
with a token, and a call back past its budget whose answer holds a token.

## Prove

```sh
cargo test -p pod-control --all-features --test wipe
```

## Done

2026-11-21, this commit. The answer of the host and the answer of a call
back move between the threads as `Result<Wiped, _>`, and the params of a
call back as `Wiped` (`crates/pod-control/src/host.rs`, `ToConn`): each
drop wipes them, so a send that fails and a channel that ends with the
message unread wipe them too. This holds the four paths: the answer of the
host past the budget of calls back; the answer of a call back that the
server sends after `Context::call` stopped its wait; the answer of
`Call::answer` after `busy`, sent or unread; and the late answer to
`Context::call`. Findings, fixed in place: `serve_connection` dropped the
answer of each request after its write with no wipe (`wire::wipe_outcome`
now), and `Context::call` dropped the params of a call back with no wipe
when the send failed (after `busy`) or the context was detached.
`no_freed_block_holds_a_token_of_a_line` (`crates/pod-control/tests/wipe.rs`)
runs each path on a server of the host `Sly`, in a scope of its own,
with a token in the answer: `answer`, `spent`, `late`, `late_back` and
`slow_back` (a client that holds the call back with blank lines past the
wait of the host, then answers with a token). Before the fix each path
found 1 freed block with the token; after it 0, 20 of 20 runs. The plant
`control-spent-answer-not-wiped` (the answer past the budget taken out of
its wipe) is caught. The queued form of a late answer (a send in the
moment between the end of the wait and the drop of the receiver) is a race
with no test: the type of the message wipes it as it wipes the failed
send. A finding: the wait of `Context::call` can end before the server
reads the answer of the client (T-1073).

# T-1070: `pod-control`: podrunner's test of a ninth client fails 6 of 30 runs, as the place of the call before it is not back yet

**Source:** the release of v0.81.0 (a finding of the run of podrunner's tests against the tag).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`silent_clients_delay_no_answer_and_a_ninth_is_busy`
(`PodUtils/podrunner:crates/podrunner/src/control_tests.rs`) holds seven
silent clients, calls `capacity`, opens an eighth silent client, then asks
`status` until the answer is `busy`. It fails with "no busy in 10 s:
{...}" in 6 of 30 runs of its test binary at `v0.80.0`, and also at
`v0.81.0`.

The server of `pod-control` gives the place of a connection back when its
thread ends the connection, after the client reads the answer. When the
eighth connection comes before the place of the `capacity` call is back,
the server refuses it with `busy` ("too many clients") and closes it. Seven
silent clients then hold seven places, and each `status` gets an answer.

## Premise

- Read: `crates/pod-control/src/unix.rs` (the accept, `take_slot`,
  `server::refuse`), `crates/pod-control/src/server.rs` (`Slot`), and the
  test of podrunner at its `main`.
- Measured: the test binary of podrunner at `v0.80.0`, run 30 times with
  `--test-threads=1`: 6 failures. The same test against `v0.81.0` failed 1
  of 3 runs. Not measured: the time between the answer and the return of
  the place.
- The `README.md` of `pod-control` and the doc of `Server::active` now say
  when a place comes back, and that a client that counts the places waits
  for `Server::active`.

## Approach

podrunner's test waits until `server.active()` is 7 (the seven silent
clients) before it opens the eighth connection, so that each place is
held when it asks. The hand-off of v0.81.0 gives podrunner the change.
`pod-control` keeps the order of the server: a place is given back after
the answer, so that no ninth client is served while the eighth one reads.
Add to `crates/pod-control/tests/server.rs` a test that holds the count of
`Server::active` against the places: a client that ends its call, then a
wait for the count, then the connections up to `Settings::clients`, and one
more gets `busy`.

## Prove

```sh
cargo test -p pod-control --all-features --test server
```

## Done

2026-11-23, 1712364d (on `main` by a merge; the record of done in 99d69f9a). The half of `pod-control`:
`the_count_of_active_holds_the_places`
(`crates/pod-control/tests/server.rs`) ends a call, waits until
`Server::active` is 0, opens `Settings::clients` (3) connections that are
each served, refuses 200 more with `busy` while a thread watches the
count, then gives one place back and has it served again. A finding, fixed
in place: `take_slot` added 1 to the count before it compared it with the
limit, so each refused connection held a place for a moment and the count
went above `Settings::clients`. `take_slot` now adds 1 only below the
limit (`AtomicUsize::try_update`). The plant
`control-refused-counts-as-place` (the old `take_slot`) is caught: 20 of 20
runs of the test alone, 18 of 20 in the parallel run of the binary. With
the fix the test passes 20 of 20 runs (`--test-threads=1`) and 20 of 20 in
the parallel binary. The half of podrunner (its test waits until
`server.active()` is 7 before the eighth connection) is in the hand-off of
v0.81.0 to podrunner.

# T-1073: `pod-control`: the wait of `Context::call` can end before the server reads the answer of the client

**Source:** T-1060 (a finding of the test of a late answer).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`Context::call` waits for the answer of a call back for
`read_timeout + write_timeout + 1 s` (`crates/pod-control/src/server.rs`,
`request`). The server can take longer than that for one call back:

- `call_back` reads the answer with `Lines::next_line`, and each blank
  line starts a new wait of `read_timeout`. A client that sends a blank
  line in each `read_timeout` holds the call back with no limit.
- `Lines::write_line` writes with `write_all`, and the timeout of the
  stream applies to each write of the system, not to the line. A client
  that reads a few bytes in each `write_timeout` holds the write of a long
  line with no limit.

The host then gets `CallFault::Gone` for a call back that the client
answers later, and the server drops that answer (wiped since T-1060).
The client does not know that the host did not get its answer.
`Settings::read_timeout` says "The longest wait for one whole line: a
request, or the answer to a call back".

## Premise

- Read: `crates/pod-control/src/server.rs` (`call_back`, `request`),
  `crates/pod-control/src/frame.rs` (`next_line`, `write_line`),
  `crates/pod-control/src/host.rs` (`Context::call`).
- Measured: `no_freed_block_holds_a_token_of_a_line`
  (`crates/pod-control/tests/wipe.rs`, `slow_back`): a client that sends a
  blank line each 50 ms for 1.8 s, with a read and a write timeout of
  200 ms, gets the call back to the host as `Gone` (the wait of the host is
  1.4 s), and the server reads its answer after that.
- Not measured: the write of a long line to a client that reads slowly.

## Approach

Give the call back one deadline in the server: the write of the request
line and the read of its answer, blank lines too, end at
`write_timeout + read_timeout` from the start (`write_line` sets the
timeout of each write to the time that is left). Keep the wait of
`Context::call` longer than that deadline, so that it ends first only
when a thread stops. The test `slow_back` of `tests/wipe.rs` then gets a
`Gone` from the server: move its late answer to a hook of the test (a
`Context` with a short wait) so that the wipe of a late answer stays
proven.

## Prove

```sh
cargo test -p pod-control --all-features
```

## Done

2026-11-23, 1712364d (on `main` by a merge; the record of done in 99d69f9a). A call back has one deadline in the server,
`write_timeout + read_timeout` from its start (`call_back`,
`crates/pod-control/src/server.rs`): the write of its line
(`Lines::write_line_by`) and the read of the answer, blank lines too
(`Lines::next_line_by`). Past it the call is `CallFault::Gone`, and the
connection closes after the answer of the request. `Context::call` waits
1 s more, so it ends first only when a thread stops. Each line that the
frame writes has one deadline: each write of the system takes at most
8 KiB and waits for the time that is left, as Linux gives each buffer of
one large write a new timeout. `Settings::write_timeout` is now the wait
for one whole line. A finding, fixed in place: after a write that failed
with a part of a line out, the server wrote the answer of the request
after the part; the frame now refuses each write after a failed one
(`BrokenPipe`), and the connection closes. New API:
`Context::call_within(method, params, wait)`, a call back with a shorter
wait. `slow_back` of `tests/wipe.rs` takes it (a wait of 50 ms, then the
answer of the client with a token), so the wipe of a late answer stays
proven. Tests: `a_call_back_meets_one_deadline_for_blank_lines` and
`a_call_back_meets_one_deadline_for_its_write`
(`crates/pod-control/tests/server.rs`),
`frame::tests::a_slow_reader_meets_one_deadline_for_the_whole_line`.
The plants are caught: `control-call-back-blank-lines-renew` (no answer
of the request while blank lines come), `control-line-write-timeout-each-write`
(the frame test writes the whole 8 MiB line in 20 s, 3 of 3 runs) and
`control-write-after-part-of-line`. The test of the server with a slow
reader also passes on the old frame in most runs on Linux 6.18 (a write of
the system there can end with no byte at its timeout): the frame test is
the guard of the write. 20 of 20 runs of each new test with
`--test-threads=1`, 20 of 20 runs of the test binary `server` in
parallel, 20 of 20 of `wipe`, 20 of 20 of the frame test.

# T-1089: `pod-unit`: a second call of `windows::serve` in a program that the manager did not start gets `Class::Unavailable` (error 1056), not `Class::Usage` (nightly 44871383085)

**Source:** nightly 44871383085 (jobs 136746463820 and 136746463841, at `ab73e75`), 44891581672 and 45009375271 (jobs 137168060527 and 137168060222, at `50aa5e0`): `test (windows-2025)` and `test (windows-11-arm)`
**Category:** defect
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The test `a_program_that_the_manager_did_not_start_gets_a_usage_failure`
of `crates/pod-unit/tests/service_live.rs` calls `windows::serve` two times
in one process. The first call gets `Class::Usage`. The second call fails:
"assertion `left == right` failed: StartServiceCtrlDispatcherW: An instance
of the service is already running. (os error 1056)", as `Class::Unavailable`.
Windows lets a process call `StartServiceCtrlDispatcherW` one time, also
after a failed connect (error 1063, `ERROR_FAILED_SERVICE_CONTROLLER_CONNECT`);
each later call gets error 1056 (`ERROR_SERVICE_ALREADY_RUNNING`). `serve` in
`crates/pod-unit/src/service_scm.rs` calls the dispatcher at each call and
maps only 1063 to `Class::Usage`. The steps of the live service after this
test do not run.

## Premise

- Read: the logs of the jobs of the Source; `serve` and `service_main` of
  `crates/pod-unit/src/service_scm.rs`; the documents of
  `StartServiceCtrlDispatcherW` (one call for each process).
- Read: each call of `StartServiceCtrlDispatcherW` in `crates/`: `serve` is
  the only one.
- Not measured: a run on Windows from this host (Linux).

## Approach

Keep the state of the dispatcher of the process in a static (`Dispatch` of
`crates/pod-unit/src/service.rs`, with no call of Windows, so its test runs
on each host): free, busy, not started (1063), spent (a run, or 1056).
`serve` takes the dispatcher before the call; a later call after 1063 gets
the same `Class::Usage` failure with no second call of Windows; a call after
a run or after 1056 gets a `Class::Usage` failure that tells that the
dispatcher runs one time in a process. The test makes three calls and
compares their texts. The doc comment of `serve` and the README of
`pod-unit` tell the rule.

## Prove

```sh
cargo test -p pod-unit --all-features
cargo clippy -p pod-unit --all-targets --all-features -- -D warnings
sh scripts/agent/check-windows.sh
```

The live proof is the job test of `nightly.yml` on windows-2025 and
windows-11-arm (`crates/pod-unit/tests/service_live.rs`).

## Done

2026-11-23, this commit. `crates/pod-unit/src/service.rs` has `Dispatch`
(`take`, `after`, `refusal`) and the two errors `NOT_STARTED_ERROR` (1063)
and `CALLED_ERROR` (1056); `crates/pod-unit/src/service_scm.rs` asserts at
compile time that they are the constants of windows-sys. `serve` keeps the
state in the static `DISPATCH`: a call after a failed connect gets the
failure of the first call with no call of Windows; a call after a run of the
dispatcher, after error 1056, or while another thread is in `serve` gets
`Class::Usage` and does not run its work. The busy state also closes a race
of the old check of the slot of the work, which `service_main` empties while
the dispatcher runs. The test
`service::tests::a_failed_connect_of_the_dispatcher_gives_each_later_call_the_same_usage_failure`
passes on this host; `crates/pod-unit/tests/service_live.rs` makes three
calls and compares their texts. `cargo test -p pod-unit`: 50 passed;
`cargo clippy -p pod-unit --all-targets --all-features -- -D warnings`
passes for this host and for `x86_64-pc-windows-gnu`;
`sh scripts/agent/check-windows.sh`: 0 faults. The proof on the runner is the next
run of `nightly.yml` (jobs `test (windows-2025)` and `test (windows-11-arm)`).

# T-1098: `pod-job`: `run-report.v1` refuses a reason of a time that the report does not know (`start_s`) (PodUtils/podrunner#342)

**Source:** PodUtils/podrunner#342 (COORD-120 of podrunner, for PodUtils/podrunner@T-595; githome's G-19)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podrunner asks (PodUtils/podrunner#342): "`run-report.v1` of `pod-job`
allows a key of `unknown_reasons` only for a field of `MEASURED`
(`cpu_s`, `peak_rss_mib`, `disk_peak_bytes`, `net_rx_bytes`,
`net_tx_bytes`, `cache_read_bytes`, `cache_written_bytes`; the
`propertyNames` of `unknown_reasons`). Please allow a reason also for each
time of the report that can be absent: `prepare_s`, `start_s`, `run_s`,
`destroy_s` and `claim_to_first_step_s`. Either add them to `MEASURED`,
or keep the times optional and add a second list whose keys
`unknown_reasons` takes for an absent time. podrunner takes either form."

Why: githome meters each job from the run report. When a unit ends before
the runner sends its first step, podrunner knows no `start_s`. Its reason
("no first-step event came for the job") in `unknown_reasons` makes
`RunReport::check()` fail, and a strict source refuses the report.

## Premise

- Read: PodUtils/podrunner#342; `crates/pod-job/src/report.rs`
  (`RunReport::check`, `MEASURED`), `crates/pod-job/src/json_schema.rs`
  (`run_report_rules`), call C783.
- Read: podrunner's `PodUtils/podrunner:crates/podrunner-slots/src/report.rs`
  (`base` builds `RunReport` with each field; `report` writes the reason
  of `start_s` when a unit ran with no first step, and `start_s` is then
  absent).
- The times are `Option<u64>`: a time has no `unknown`. A time in
  `MEASURED` changes its type, and needs `run-report.v2` (the ruling
  "Schema ids").

## Approach

Keep the times optional counts. Add the list `TIMES` beside `MEASURED`
(no new field of `RunReport`, so podrunner's struct literal builds). A key
of `unknown_reasons` names a measured field that is `unknown`, or a time
of `TIMES` that is absent; a reason of a present time is refused, as a
reason of a counted field. The schema: the names of `TIMES` in the
`propertyNames` of `unknown_reasons`, and for each time a rule that its
reason needs the time absent or `null`. Examples and a test of each time
against the types and the schema; a row `added` in `schemas/CHANGES.md`.

## Prove

```sh
cargo test -p pod-job --all-features
```

## Done

2026-11-23, this commit (call C903). `pod_job::report::TIMES`
(`claim_to_first_step_s`, `prepare_s`, `start_s`, `run_s`, `destroy_s`)
beside `MEASURED`; the times stay optional counts, and `RunReport` has no
new field. `RunReport::check` takes a key of `unknown_reasons` that names
a measured field that is `unknown` or a time of `TIMES` that is absent; a
reason of a present time is refused ("which is not an unknown measured
field or an absent time"). `schemas/run-report.v1.schema.json` written
again: the names of `TIMES` in the `propertyNames` of `unknown_reasons`,
and for each time a rule that its reason needs the time absent or `null`;
the id stays `v1` (a row `added` in `schemas/CHANGES.md`). Examples:
`run-report/valid-no-first-step.json` (no `start_s` and no
`claim_to_first_step_s`, each with the reason of podrunner),
`run-report/invalid-reason-of-a-present-time.json`. Test:
`schemas::rules::a_reason_of_a_time_needs_the_time_absent` (each time
absent, `null` and present with a reason: the types and the schema give
the same verdict; 10 pass, 5 refused). Before the change `check` and
the schema refuse the valid example ("which is not an unknown measured
field"; `start_s` is not in the `propertyNames`).
`cargo test -p pod-job --all-features`: lib 26 passed. Plant
`job-t1098-reason-of-a-present-time` added; plant
`job-unknown-reason-of-a-count` follows the new code.

# T-1104: `pod-unit`: a path after a `.` reads as a long random word, so a config under a directory of `mktemp -d` is refused (PodUtils/podrunner#343)

**Source:** PodUtils/podrunner#343 (COORD-121 of podrunner; PodUtils/podrunner@T-602 waits for it).
**Category:** defect
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podrunner: "`pod_unit::secret::looks_secret` ... splits a word at each byte
outside `[A-Za-z0-9_+/-]`, and splits a run at `/` only when the run starts
with `/`. A `.` inside a path therefore starts a run that keeps its `/`: in
`/tmp/tmp.Ab3dEf9kQ2/serve-config/podrunner.toml` the run after the dot is
`Ab3dEf9kQ2/serve-config/podrunner` (33 bytes, upper and lower case and
digits ...), and `random` gives "a long random word"." So
`podrunner print-unit --config /tmp/tmp.Ab3dEf9kQ2/serve-config/podrunner.toml`
exits 64, as do `install-unit --system` and each unit that `pod-unit`
renders with a path under a directory of `mktemp -d`.

## Premise

- Read: `crates/pod-unit/src/secret.rs` (`runs`, `random`) and
  `crates/pod-unit/src/secret_tests.rs`; the issue.
- Measured: the new test `a_path_under_a_directory_of_mktemp_is_no_secret`
  fails on the code before the fix.
- Not measured: podrunner's `print-unit` on the fixed crate.

## Approach

Split a word first into fields of the bytes of a token and `.`. A field
that starts with `/` or holds a `.` is a path or a name (no token of
base64 holds a `.`): split it at each `/` and `.`, so that no run crosses
a component. Any other field is one run, so a token of base64 keeps its
`/`. A component of 10 random characters is below `RANDOM_LEN` (32) and
passes; a component or a value after `=` of the length of a secret is
still refused.

## Prove

```sh
cargo test -p pod-unit --all-features --lib secret
```

## Done

2026-11-23, this commit (call C906). `crates/pod-unit/src/secret.rs`: `runs` splits a word into fields of `A-Z a-z 0-9 _ - + / .`; a field that starts with `/` or holds a `.` splits at each `/` and `.`, any other field is one run (a token of base64 keeps its `/`).

- Before the fix, `TMPDIR=/tmp cargo test -p pod-unit --lib secret` failed `a_path_under_a_directory_of_mktemp_is_no_secret` on `/tmp/tmp.Ab3dEf9kQ2/serve-config/podrunner.toml`, and `a_secret_in_a_component_or_a_token_with_a_slash_is_still_refused` (a GitHub token as a component after a `.` read as a random word).
- `a_path_under_a_directory_of_mktemp_is_no_secret`: the path of the issue, the same as `--config=PATH` and as a separate argument of a unit, `/tmp/tmp.Ab3dEf9kQ2`, a relative path and a path under a dot directory pass. A component of `mktemp -d` has 10 random characters, below `RANDOM_LEN` (32).
- `a_secret_in_a_component_or_a_token_with_a_slash_is_still_refused`: a token of base64 with `/` and `+`, alone and after `--x=`; a component of 40 random characters (`/etc/creds/T`, `/tmp/tmp.X/T.toml`); a value after `=` in a path; a GitHub token as a component: each is refused by its rule. Each case of the earlier tests stays refused.
- `crates/pod-unit/README.md` ("No secret in a unit") and the doc comment of `secret.rs` give the rule.
- `TMPDIR=/tmp cargo test -p pod-unit --all-features`: each test passes (the lib: 18). `cargo clippy -p pod-unit --all-targets --all-features -- -D warnings`: clean.

# T-1105: `pod-unit`: the check of a secret refuses a public key of OpenSSH and a fingerprint as a long random word (PodUtils/podssh#342 ask (a))

**Source:** PodUtils/podssh#342 ask (a) (COORD-135 of podssh; podssh's T-715 and `serve --print-unit --authorized-key`).
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podssh: "`Unit::check` refuses "a long random word". That rule catches an
`ssh-ed25519 AAAA...` key and a `SHA256:` fingerprint: a model of the rule
refused 200 of 200 keys and 198 of 200 fingerprints. So `podssh node
--install --net-owner KEY` ... and `podssh serve --print-unit
--authorized-key 'ssh-ed25519 ...'` would be refused. Ask: pass public keys
and fingerprints, or take a caller's list of words that are public."

## Premise

- Read: `crates/pod-unit/src/secret.rs`, `crates/pod-unit/src/model.rs`
  (`Unit`, `#[non_exhaustive]`); RFC 4253 (the blob of `ssh-rsa` and
  `ssh-dss`), RFC 5656 (ecdsa), RFC 8709 (ed25519), OpenSSH PROTOCOL.u2f
  (the `sk-` types).
- Measured: the new tests `a_public_key_and_a_fingerprint_of_openssh_pass`
  and `a_word_that_the_caller_names_public_passes` fail on the code before
  the fix.
- Not measured: podssh's commands on the fixed crate.

## Approach

Both forms of the ask. A field of base64 that starts with `AAAA` and
decodes to exactly the parts of a known type of public key (the name, then
the count of parts of that type; a key of ed25519 of 32 bytes) gives no
run; a byte more or a part less is no key. A field of 43 of base64 after
`SHA256:` gives no run; an `MD5:` fingerprint is runs of 2. A new builder
`Unit::public(WORD)` (a new field `Unit::public`; `Unit` is
`#[non_exhaustive]`, so no signature changes) names a public word: the
scan cuts each place of it out of each word, and the bytes beside it
are still read.

## Prove

```sh
cargo test -p pod-unit --all-features --lib secret
```

## Done

2026-11-23, this commit (call C906). `crates/pod-unit/src/secret.rs`: `public_form` and `ssh_public_key` (a field of base64 that starts with `AAAA` and decodes to exactly the parts of a type of `SSH_TYPES`, a key of ed25519 of 32 bytes; 43 of base64 after `SHA256:`); `crates/pod-unit/src/model.rs`: the field `Unit::public` and the builder `Unit::public(WORD)`, which `secret::check` cuts out of each word. New dependency of `pod-unit`: `base64` (of the workspace).

- Before the fix, `a_public_key_and_a_fingerprint_of_openssh_pass` failed on `ssh-ed25519 AAAAC3...`.
- `a_public_key_and_a_fingerprint_of_openssh_pass`: 50 made-up keys of each of `ssh-ed25519`, `ssh-rsa` (2048 bits), `ecdsa-sha2-nistp256`, `sk-ssh-ed25519@openssh.com`, with and without a comment, and 50 `SHA256:` and `MD5:` fingerprints, alone and after `--owner=`, pass; a unit with `--authorized-key KEY` passes `Unit::check`.
- `a_form_near_a_public_key_is_still_refused`: a blob of ed25519 with one part more, a blob cut and a token after it, a blob of `openssh-key-v1`, and 60 of random after `SHA256:` are refused. The private key and the random token of `each_known_token_is_refused_by_its_rule` stay refused.
- `a_word_that_the_caller_names_public_passes`: a word named by `Unit::public` passes; the same word with no name, or with another name, is refused; a GitHub token beside a public word is refused.
- `TMPDIR=/tmp cargo test -p pod-unit --all-features`: each test passes. `cargo clippy -p pod-unit --all-targets --all-features -- -D warnings`: clean.

# T-1118: `pod-release`: podnet writes `release-index.json` in its release workflow (PodUtils/podnet#686)

**Source:** PodUtils/podnet#686 (COORD-114 of podnet, PodUtils/podnet@T-494): "podnet does not write `release-index.json` yet; the update does not need it."
**Category:** chore
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

T-966 says that each project writes its own `release-index.json` with `scripts/release-index.py` in its release workflow, before `SHA256SUMS`. podssh does it since `v0.77.0`. podnet took `pod-release` (`af42f0d`) and writes no index: `pod-release verify --all` and the readers of the index cannot check a release of podnet by its index.

## Premise

- Read: PodUtils/podnet#686; the Done of T-966; `scripts/release-index.py` and `crates/pod-release/README.md`.
- Not measured: the release workflow of podnet.

## Approach

Name the step in the next COORD issue `(to podnet)`: the release workflow of podnet runs `scripts/release-index.py` (taken at a tag, by its SHA-256) before `SHA256SUMS`, and puts the line of the index in `SHA256SUMS`, as the README of `pod-release` says. podnet may read the index in its update after that.

## Prove

```sh
python3 -I scripts/release-index.py --self-test
cargo test -p pod-release --all-features
```

## Start condition

The coordinator names the step in a COORD issue `(to podnet)` and podnet answers.

## Done

2026-11-25: podnet's `release.yml` writes `release-index.json` before `SHA256SUMS` (PodUtils/podnet@T-540, `c6b5bdf`; in the take `a6a6ccb`, PodUtils/podnet#710, COORD-118). The step checks `scripts/release-index.py` of `5fd6fb7` (tag `v0.83.0`) against its SHA-256, which is the SHA-256 of the file of this tree. It runs the script over each asset, writes `SHA256SUMS` with the line of the index, and checks that each file of the index has its line in `SHA256SUMS`. Read here: the workflow at `a6a6ccb` and the SHA-256. podnet reports a dry run (45389095107) with an index of 13 files; not read here. The first release of podnet with the index is `v0.4.0-beta.19`.

# T-1106: `pod-unit`: a removal and an install refuse what an older version of the program wrote, as its mark differs (PodUtils/podssh#342)

**Source:** PodUtils/podssh#342 (COORD-135 of podssh), ask (b).
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podssh, ask (b): "A mark may not hold `--`, and a removal refuses a file
of another mark (78). An upgrade of podssh would fail on the units, tasks
and crontab lines that an older podssh wrote. Ask: let a removal find a
caller's older marks, or let a mark hold `--` where the form is not XML."
`Unit::check` refuses a mark with `--`, and `install_ways::ours`, the check
of a task, the check of a Windows service and `cron::table` take only the
text of `Unit::mark`. podssh's units start with `# Written by podssh `
and the words of its flags (`node NAME --install`); its plists hold
`<!-- Written by podssh`; its crontab lines are under
`# podssh node NAME --install wrote the lines below; ...` or the older
`... wrote the line below; ...`.

## Premise

- Read: PodUtils/podssh#342; `PodUtils/podssh:crates/podssh-cli/src/node_install/text.rs`
  (`UNIT_MARK`, `PLIST_MARK`, `cron_mark`, `old_cron_mark`, `cron_table`),
  `unix.rs`, `launchd.rs`, `system_install.rs` in a shallow clone;
  `crates/pod-unit/src/model.rs`, `crates/pod-unit/src/install_ways.rs`,
  `crates/pod-unit/src/install_system.rs`, `crates/pod-unit/src/cron.rs`.
- `Unit` is `#[non_exhaustive]`: no consumer builds it with all its
  fields, so a new field breaks no consumer (podrunner, podssh, podvm and
  podnet read in shallow clones).
- Not measured: an upgrade of podssh on a host with a unit of an older
  podssh.

## Approach

A list of the caller's older marks, for an install and a removal alone
(call C907): `Unit::older_marks` and the builder `Unit::older_mark(TEXT)`.
No render writes an older mark, so it may hold `--`; `Unit::mark` keeps its
rule, as each form writes it and a comment of XML may hold no `--`. Each
older mark is the text as the older version wrote it: the first line of a
unit of systemd that starts with it; a plist, the XML of a task or the
description of a Windows service that holds it; a line of the crontab that
is it. `Unit::check` refuses an older mark of fewer than 8 characters
(blanks at the ends not counted) or with a control character.

## Prove

```sh
cargo test -p pod-unit --all-features --test install --test install_system
```

## Done

2026-11-23, this commit (call C907). `Unit::older_marks` and
`Unit::older_mark(TEXT)` in `crates/pod-unit/src/model.rs`; the matches in
`crates/pod-unit/src/install_ways.rs` (the first line of a unit of
systemd, a plist, a task), `crates/pod-unit/src/install_system.rs` (the
description of a Windows service) and `crates/pod-unit/src/cron.rs` (a
line of the crontab). `Unit::check` refuses an older mark of fewer than 8
characters or with a control character. No public signature changed.
podssh calls `Unit::new(NAME, EXE, MARK).older_mark(UNIT_MARK)
.older_mark(PLIST_MARK).older_mark(&cron_mark(kind, name))
.older_mark(&old_cron_mark(kind, name))`. Tests (failed before the fix
with `Class::Config` and an accepted short mark):
`an_older_mark_of_the_program_lets_an_upgrade_replace_and_remove_what_it_wrote`,
`an_older_mark_that_is_short_or_holds_a_line_break_is_refused`
(`crates/pod-unit/tests/install.rs`: 9 passed),
`an_older_mark_of_the_program_takes_its_unit_of_the_system`
(`crates/pod-unit/tests/install_system.rs`: 9 passed).

# T-1107: `pod-unit`: a unit of the system that runs as a named account removes the IPC of that account at its stop (`RemoveIPC=yes`) (PodUtils/podssh#342)

**Source:** PodUtils/podssh#342 (COORD-135 of podssh), ask (c).
**Category:** defect
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podssh, ask (c): "pod-unit sets it on a unit that runs as a person's
account, where it would remove that person's IPC at the unit's stop. Ask:
leave it off when the unit runs as a named account." `hardening::LINES`
has `RemoveIPC=yes` for each unit of the system. systemd removes each
System V and POSIX IPC object of the user and the group of the unit when
the unit stops (`systemd.exec(5)`). podssh's `--install --system --run-as
USER` runs a node as a person's account: a stop of the node would remove
the shared memory and the semaphores of that person's other programs.
podssh's own table of its system unit has no `RemoveIPC=`.

## Premise

- Read: `crates/pod-unit/src/hardening.rs`, `crates/pod-unit/src/systemd.rs`,
  the golden files of `crates/pod-unit/tests/golden`;
  `PodUtils/podssh:crates/podssh-cli/src/node_install/system_text.rs`
  (`HARDENING`); podrunner's `print-unit --system`
  (`PodUtils/podrunner:crates/podrunner/src/cli/unit.rs`), whose test
  asserts `RemoveIPC=yes` in a unit of the account `podrunner`, an account
  of the service alone.
- With `DynamicUser=yes`, systemd sets `RemoveIPC=yes` itself: the line
  changes nothing there.
- Not measured: a stop of a unit with a named account on a host.

## Approach

A unit with a named account (`Scope::System { run_as: Some(_) }`) relaxes
`RemoveIPC=yes` with its reason (a comment that `systemd::audit` reads), as
the account can be a person's (call C908). A unit with `DynamicUser=yes`
keeps the line. A program whose named account is its own
(podrunner) says so with the new `Hardening::service_account()`, and keeps
the line. A reason that the program gives with `Hardening::relax` stays.
`hardening::LINES` does not change.

## Prove

```sh
cargo test -p pod-unit --all-features --test systemd
```

## Done

2026-11-23, this commit (call C908). `Hardening::lines` takes the
named account; a unit with `User=NAME` writes `# Relaxed, as the account
NAME can be a person's, whose IPC a stop would remove: RemoveIPC=yes`,
which `systemd::audit` takes. `Hardening::service_account()` keeps the
line for the program's own account; a reason of `Hardening::relax` stays.
`DynamicUser=yes` keeps the line, and the golden files do not change for
it. podssh needs no call: its `--run-as USER` unit has no `RemoveIPC=yes`.
podrunner calls `service_account()` (T-1110). Test (failed before the fix
at the assert of no `RemoveIPC=yes` line):
`a_named_account_keeps_its_ipc_and_an_account_of_the_service_loses_it`
(`crates/pod-unit/tests/systemd.rs`: 13 passed).

# T-1108: `pod-unit`: a unit of systemd has no limit of starts for systemd older than 230 (`StartLimitInterval=0`) (PodUtils/podssh#342)

**Source:** PodUtils/podssh#342 (COORD-135 of podssh), ask (d).
**Category:** defect
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podssh, ask (d): "`StartLimitInterval=0` beside `StartLimitIntervalSec=0`,
for systemd older than 230, which podssh's unit supports today."
`systemd::render` writes `StartLimitIntervalSec=0` in `[Unit]` alone.
systemd before 230 reads the limit of starts as `StartLimitInterval=` in
`[Service]`, and drops the line of `[Unit]` as unknown: a unit that ends
five times in ten seconds then stays down.

## Premise

- Read: `crates/pod-unit/src/systemd.rs` (`render`, `restart_lines`);
  `PodUtils/podssh:crates/podssh-cli/src/node_install/text.rs` (`unit`)
  and `system_text.rs` (`unit`), which write both names: the new one in
  `[Unit]`, the old one in `[Service]` after `RestartPreventExitStatus=`.
- systemd 230 and later still reads `StartLimitInterval=` in `[Service]`
  (`load-fragment-gperf.gperf.in`: `Service.StartLimitInterval`, the same
  field as `Unit.StartLimitIntervalSec`).
- Not measured: a start on a systemd older than 230.

## Approach

`restart_lines` writes `StartLimitInterval=0` in `[Service]` after the
restart lines, with a comment, when the unit restarts after each end (the
same condition as `StartLimitIntervalSec=0`). Update the golden files;
`systemd_analyze_verify_accepts_each_unit` holds that the systemd of the
host gives no warning.

## Prove

```sh
cargo test -p pod-unit --all-features --test systemd
```

## Done

2026-11-23, this commit. `restart_lines` of
`crates/pod-unit/src/systemd.rs` writes `StartLimitInterval=0` in
`[Service]`, with a comment, when the unit restarts after each end; the
golden files `crates/pod-unit/tests/golden/podrunner.service` and
`crates/pod-unit/tests/golden/podnet-relay-node.service` have the two
lines. `systemd_analyze_verify_accepts_each_unit` passes with systemd 255
here: no warning for the old name in `[Service]`. Tests (the first failed
before the fix): `a_unit_restarts_after_each_end_with_no_limit_of_starts`,
`a_unit_that_restarts_after_a_failure_alone_keeps_the_limit_of_starts`
(`crates/pod-unit/tests/systemd.rs`: 13 passed).

# T-1110: `pod-unit`: podrunner's unit of the system loses `RemoveIPC=yes` at its take of the tag of T-1107, and its test of the unit fails

**Source:** T-1107 (a finding: the read of podrunner's use of `pod-unit`).
**Category:** chore
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

T-1107 relaxes `RemoveIPC=yes` in each unit of the system with a named
account, unless the program calls `Hardening::service_account()`.
podrunner's `print-unit --system` renders a unit of its own account
`podrunner` (`PodUtils/podrunner:crates/podrunner/src/cli/unit.rs`), and
its test `print_unit_system_passes_the_audit_of_a_unit_of_the_system`
(`PodUtils/podrunner:crates/podrunner/src/cli/unit/tests.rs`) holds the
line `RemoveIPC=yes`. At its take of the tag with T-1107 that test fails,
and with no change the unit keeps the IPC of the account at a stop. No
adoption trial of podcrates covers `pod-unit`, so CI here does not see it.

## Premise

- Read: podrunner's `cli/unit.rs` and `cli/unit/tests.rs` in a shallow
  clone; `adoption/` (no trial of `pod-unit`).
- Not measured: a build of podrunner at the tag.

## Approach

Name the change in the answer to podrunner at the release of the tag
with T-1107 (a COORD issue of podcrates, `docs/maintenance.md`, "Talk
between sessions"): podrunner adds `unit.hardening.service_account();`
in `print_unit_system` after `.system(Some(user))`; its test then passes
as it is. The adoption map of `crates/pod-unit/README.md` names the call.

## Prove

```sh
cargo test -p pod-unit --all-features --test systemd
```

## Done

2026-11-24, this commit. podrunner took `v0.82.1` (PodUtils/podrunner#348,
COORD-126, closed; its `T-619`) in `a100a40`, `632de1a` and `5dd215b`:
`print-unit --system` calls `unit.hardening.service_account()`, so its unit
of the account `podrunner` keeps `RemoveIPC=yes`, and its audit test now
matches whole lines (the old test read the text of the relaxed comment and
passed on the defect). COORD-152 (#257) named the change. CI of podrunner
on the push: `level2.yml` 45329824805, green. `cargo test -p pod-unit
--all-features --test systemd`: 13 passed.

# T-1128: `pod-unit`: podnet's `autostart remove` of an unknown name exits 69, and the import of `autostart.rs` is behind (PodUtils/podnet#707)

**Source:** PodUtils/podnet#707, ask 11 (COORD-115 of podnet; PodUtils/podnet@T-532).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podnet: "11. `PodUtils/podnet:crates/podnet-core/src/autostart.rs` (imported into
`pod-unit`, not taken): `remove` of an unknown name now exits 69
(`Fault::Unavailable`, \"no autostart entry NAME (podnet autostart
list)\"), not 1 (`7f38f91`). Carry it into `pod-unit` if it takes
`remove`." `check-sources.py` shows the change against the import at
`f4ad31d`.

## Premise

- Read: the diff of `7f38f91` (one hunk of `remove`), `crates/pod-unit/SOURCES`,
  `crates/pod-unit/src/install.rs` (`remove` gives `Removed::Nothing` for
  a unit that is not there; the caller chooses the exit).
- Measured: `git ls-tree 7f38f91 -- crates/podnet-core/src/autostart.rs`
  gives the blob `2d260abe7bf0f72a0d64c9811d72bbc1d6680844`.

## Approach

`Removed::of_named(name, list)` gives the lines of a removal, or for
`Nothing` a failure of class Unavailable (exit 69) that names the unit and
the command that lists the units. The podnet block of `SOURCES` moves to
`7f38f91`.

## Prove

```sh
cargo test -p pod-unit --all-features --test install
python3 -I scripts/check-sources.py pod-unit
```

## Done

2026-11-23, this commit. `Removed::of_named` in `crates/pod-unit/src/install.rs`:
"no unit NAME is installed (LIST)", class Unavailable (exit 69); the
words are generic, as podrunner and podssh take the crate too, and podnet
gives `podnet autostart list` as LIST. Test: `tests/install.rs`,
`a_user_unit_is_written_enabled_and_started_and_its_removal_leaves_nothing`
(a second removal is `Nothing`, and `of_named` gives class Unavailable,
exit 69 and the words). On the code before the fix the test does not
build (no `of_named`). The block of podnet in `crates/pod-unit/SOURCES`
is at `7f38f91` with the blob `2d260abe`; `check-sources.py --clone
PodUtils/podnet=CLONE --clone PodUtils/podssh=CLONE pod-unit` gives 0
changes for both. The adoption map of `crates/pod-unit/README.md` names
the call. Release notes: `pod-unit`: `Removed::of_named` turns the removal
of an unknown unit into exit 69.

# T-1159: `issue-sync`: a close of an issue by a person is reverted at the next push, before a session can change the record

**Source:** the owner, 2026-11-24 ("issue-sync keeps opening deprecated/stale issues"); T-703, T-1095 (call C904); the ruling "A close by hand" (2026-11-25, Q21).
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The sync opens again each issue that the record holds open
(`TODO/RULES.md`, section 4). A person closes an issue by hand when its
subject is complete or stale, and a push to `main` starts the sync within
minutes, so it opens the issue again before a session reads the close and
changes the record. The events of the issues of this repository from
2026-11-13 to 2026-11-24 show three opens again by the sync: #217, #229
and #230. Each came 1 to 15 minutes after a close by the owner, and a
second close (the owner's, or the sync's after the record changed) ended
it.

## Premise

- Read: the issue events of this repository (the mirror, 500 events), the
  runs of `issue-sync.yml` and the log of the run of `f9abd7bb` (one change:
  the close of #212 by the record), `scripts/issue-sync.py` (`plan`), call
  C904, the ruling "Issues" (2026-11-15: the state comes from the record
  by a tool).
- Measured: a replay of `plan` on the record and the issue list of the
  mirror at `f9abd7bb` gives no change that opens an issue again.
- Not measured: the case where a person opens again an issue that the
  record closes (the list of issues does not say who opened it; the events
  do).
- Done before the ruling (2026-11-24, call C924): `plan` of
  `scripts/issue-sync.py` keeps closed an issue that the record holds open
  when a person closed it less than `HAND_HOURS` (24) ago, adds a note with
  the closer and the hours, and still writes the block; a close by a bot, a
  close with no closer and a close older than 24 h open it again.
  `scripts/issue_sync_test.py` has 5 checks of it. The ruling of 2026-11-25
  replaces the wait of 24 hours.

## Approach

The ruling "A close by hand" (2026-11-25): a close by the owner wins. The
list of issues has `closed_by` and `closed_at`. An issue that the record
holds open and that the owner closed by hand stays closed: the sync does not
open it again, at any time. It fails (exit 1) with the line "closed by hand:
close it in the record or answer", with the number of the issue and the
closer, and it still writes the block. A session then changes the record at
once: the row and `TODO/github.txt` go to `closed` when the subject is
complete or each entry is done; an entry that the owner calls stale is
removed only by a ruling of the owner (`TODO/RULES.md`, section 2). The owner is
the closer that is the owner of the repository. A close by a bot, by another
person and with no closer opens the issue again as before. This
replaces the wait of 24 hours (`HAND_HOURS`, call C924): remove it. Change
`scripts/issue-sync.py` and `scripts/issue_sync_test.py`, and the text of
`TODO/RULES.md`, section 4, and `docs/maintenance.md`, "The issues", that
names the 24 hours. A defect that this entry fixes names its test in `Done`
(`scripts/issue_sync_test.py`); the test fails on the code of call C924.

## Prove

```sh
python3 -I scripts/issue-sync.py --self-test
```

## Done

2026-12-02, commit `c85d348`. `plan` of `scripts/issue-sync.py` takes
OWNER, a function of a login (`Api.owner`: `GET
collaborators/LOGIN/permission`, `admin` is the owner, None when it cannot
be read; call C1047). An issue that the record holds open and that the
owner closed by hand stays closed at any age: the run fails (exit 1) with
`#N: closed by hand: close it in the record or answer (closed by LOGIN)`,
and the block is still written. A closer whose right cannot be read counts
as the owner, with a note in the line. A close by a bot, by another person
and with no closer opens the issue again. `HAND_HOURS` and
`closed_by_hand` are removed. `TODO/RULES.md`, section 4, and
`docs/maintenance.md`, "The issues", name the owner and no longer the 24
hours. `scripts/issue_sync_test.py` has 7 checks of the close by hand; 5
fail on the code of call C924 (the close by the owner at 2 h and at 30 h,
the close by another person, the right that cannot be read, the dry run).
The plant `issue-sync-opens-an-owner-close` is caught. Not verified: the
read of the right with the `GITHUB_TOKEN` of `issue-sync.yml` on GitHub.
Finding: T-1850 (no check runs the self-test of the sync).

```sh
python3 -I scripts/issue-sync.py --self-test
sh scripts/plant-each.sh issue-sync-opens-an-owner-close
```

# T-1162: Answer PodUtils/podvm#570 (COORD-183): name the commit of the sections "Shared code first" and "Quality first" of `docs/session-protocol.md`

**Source:** PodUtils/podvm#570 (COORD-183 of podvm, an open message `(to podcrates)` that no entry maps).
**Category:** chore
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podvm answered COORD-131 (PodUtils/podcrates#221) in PodUtils/podvm#570: it
wrote the two rulings from the owner's words, because `docs/session-protocol.md`
had no section of either at its read, and it asks podcrates to name the
commit of the text, so that podvm takes it word for word. The text is in
`docs/session-protocol.md` (sections "Shared code first" and "Quality first")
since `0fefea74`. No answer names it, and the message stays open. The same
message states podvm's plan to remove the four copies that COORD-131 names
(PodUtils/podvm@T-1955, partial).

## Premise

- Read: PodUtils/podvm#570; `git log -S` of the two headings in
  `docs/session-protocol.md` (`0fefea74`).
- Not measured: podvm's text against ours.

## Approach

Name `0fefea74` (and the tag that holds it) in the next COORD issue
`(to podvm)`, with the hand-off of the next release, and say that podvm takes
the two sections word for word. Ask podvm for the commit of its take of the
four copies (PodUtils/podvm@T-1955) on the hand-off. Podvm closes #570 when it
reads the answer.

## Prove

```sh
git log --no-merges --format=%h -S'## Quality first (the owner' -- docs/session-protocol.md
```

## Done

2026-11-24. The answer is on the hand-off issue COORD-154 (#259), in the
section of podvm: the text is at `0fefea74` and in each tag since (`v0.70.0`
first); podvm takes the two sections word for word from the file at
`v0.83.0` (the section "Shared code first" has one more sentence since
`0fefea74`, the use of `codegraph.py`; "Quality first" is unchanged); podvm
names the commit of its take of the four copies (PodUtils/podvm@T-1955) on
#259. No code changed: the answer is the issue.

# T-1181: `pod-unit`: the words of the forms at podssh `ea4c290` (port review of `text.rs`)

**Source:** `upstream.yml` run 45362406553 at `41886ae`, job `sources`.
**Category:** chore
**Milestone:** M0
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

After T-1122, podssh changed one imported file of `pod-unit`:

```text
pod-unit: changed PodUtils/podssh:crates/podssh-cli/src/node_install/text.rs -> crates/pod-unit/src/quote.rs, crates/pod-unit/src/systemd.rs, crates/pod-unit/src/launchd.rs, crates/pod-unit/src/windows.rs, crates/pod-unit/src/cron.rs
check-sources: pod-unit: PodUtils/podssh at 1fa8f87: 9 files, 1 changes
```

The commit is `ea4c290` ("Take podcrates v0.82.1", T-820 of podssh).
`old_cron_mark` of `text.rs` becomes `pub(super)`, so that the new test
`node_install::pod_unit_tests` of podssh gives podssh's older marks to
`pod_unit::Unit::older_mark`.

## Premise

- Read: `git show ea4c290` of podssh (`text.rs`, `pod_unit_tests.rs`,
  its entry T-820) and its message; `crates/pod-unit/SOURCES`.
- The comment of the podssh block: podssh takes `quote`, `cron::WATCHDOG`,
  `windows::utf16` and the values of `hardening::LINES`; the renderers and
  the install steps are not taken, so the check follows each file.

## Approach

1. Compare the change with what the unit writers of `pod-unit` must do. A
   change of visibility for a test of podssh changes no text: no port.
2. podssh takes `v0.82.1` with the same items; the renderers stay
   podssh's (T-820 of podssh). So no `taken` line is due, and the block
   keeps its check of each file.
3. Move the podssh block to `ea4c290`, with the blobs of `git ls-tree`, and
   say why in its comment.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podssh=PODSSH pod-unit
```

## Done

2026-11-24. No port: `ea4c290` changes only the visibility of
`old_cron_mark` (`fn` to `pub(super) fn`) for podssh's test of pod-unit's
check; the text of the mark, the quoting and each renderer did not change.
podssh's take of `v0.82.1` keeps the renderers, the install steps and
`install_system` in podssh, so the block keeps no `taken` line.
`crates/pod-unit/SOURCES`: the podssh block is at `ea4c290` (blob `f237d04`
of `text.rs`; the other 8 blobs did not change), with the reason in its
comment. `check-sources.py` with clones of podssh (`64e88d0`) and podnet:
"PodUtils/podssh at ea4c290: 9 files, 0 changes", "PodUtils/podnet at
7f38f91: 1 files, 0 changes".

# T-1182: `pod-unit`: the name of a unit has at most 64 characters, so podssh's longer node names are refused at `--install`

**Source:** PodUtils/podssh#347 (COORD-138 of podssh, its T-820).
**Category:** feature
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`name_ok` of `crates/pod-unit/src/model.rs` accepts 1 to 64 bytes for four
values: `Unit::name`, `Unit::label`, the name of a `Secret` and the state
directory. podssh takes the renderers and `install_system` of `pod-unit`
(its T-820), and its node names can be longer than 64 bytes. After the
take, `Unit::check` would refuse the unit of an existing long node at
`--install`. podssh asked for a longer bound, or a bound that the caller
sets, with the same check of the characters.

podssh asked also, as not blocking, for a user unit whose address families
have `AF_NETLINK` (its `--exit`, `--routes` and `--iroh`). No change is
due: `unit.hardening.family("AF_NETLINK", WHY)` adds the family to a unit
of the user and of the system, with the reason in a comment of the unit.
The answer to podssh names that call.

## Premise

- Read: `crates/pod-unit/src/model.rs` (`Unit::check`, `name_ok`, the
  documents of `name` and `label`), `systemd::file_name`
  (`NAME.service`), `launchd` (`NAME.plist`, the label), the task and the
  service of Windows (`schtasks /TN`, `sc.exe`).
- Not measured: the longest name that each manager accepts. A file name
  has at most 255 bytes on Linux and macOS, so a name has at most 247
  bytes with `.service`. A service name of Windows has at most 256
  characters. A task name has a path limit of 238.
- The record has no entry for this bound (`grep` of `TODO/fleet.md` for
  the bound finds none).

## Approach

1. Raise the bound of `Unit::name` and `Unit::label` to a value under the
   lowest limit of the three managers (200 bytes), as a public constant
   `Unit::NAME_MAX`. Keep the bound of 64 for the name of a secret and for
   the state directory: podssh did not ask for them.
2. Keep the check of the characters and of a first `.` or `-` as it is.
3. Change the documents of the field and the text of the failure to say
   the bound from the constant.
4. Tell podssh by a COORD message at the tag, so that it removes its own
   length check.

## Prove

A test in `crates/pod-unit/tests/forms.rs`: a name of `NAME_MAX` bytes
passes `Unit::check` and renders for systemd, launchd and Windows; a name
of `NAME_MAX + 1` bytes gives `Class::Usage`; a name of 64 bytes passes as
before; a secret name of 65 bytes is still refused.

```sh
cargo test -p pod-unit --all-features
```

## Done

2026-11-24. `crates/pod-unit/src/model.rs`: the public constant
`Unit::NAME_MAX` (200) is the bound of `Unit::name` and `Unit::label`. The
name of a secret and the state directory keep the bound of 64 (the private
`NAME_SHORT`). `name_ok` takes the bound; the check of the characters and of
a first `.` or `-` did not change. The documents of `name` and `label` and
the text of the failure say the bound.

The test `a_long_name_renders_for_each_manager_up_to_its_bound`
(`crates/pod-unit/tests/forms.rs`): a name of 64 and of 200 bytes passes
`Unit::check` and renders for systemd, launchd, a task and a service of
Windows; 201 bytes and a label of 201 bytes give `Class::Usage`; a secret
name and a state directory of 65 bytes are still refused. With the
constant and the old bound of 64 in `name_ok`, it fails: "200 bytes: the
name ...: give 1 to 64 of A-Z a-z 0-9 _.-@". After the change,
`cargo test -p pod-unit --all-features`: 61 passed, 0 failed. Clippy and
`cargo doc` with `-D warnings`: clean.

The answer to podssh: `unit.hardening.family("AF_NETLINK", WHY)` adds the
family to a unit of the user. For the hand-off: no break; `Unit::NAME_MAX`
is additive. podssh can remove its own length check at the tag.

# T-1217: `pod-tpm`: the crate, the TPM 2.0 command frame, the response codes and the commands of podssh's module, and the trait `Transport` (PodUtils/podssh#351)

**Source:** PodUtils/podssh#351 (COORD-141 of podssh; PodUtils/podssh@T-839), the ask: "Would podcrates take this module as a crate (`pod-tpm`), with Windows' TBS beside it?" Part 1 of 6 (T-1217 to T-1222); PodUtils/podssh#353 (the answer on the key). Calls C927 and C931.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh wrote, for its T-839 (a key sealed to the machine), a TPM 2.0 codec in pure Rust in the module `PodUtils/podssh:crates/podssh-ssh/src/tpm`, on its `main` (merged 2026-11-24). The issue lists its parts: the frame of a command and of a response and each response code as one line (its files wire.rs and rc.rs); the commands CreatePrimary, Create, Load, StartAuthSession, PolicyPCR, PolicyGetDigest, Sign, FlushContext, PCR_Read, PCR_Extend and GetCapability (cmd.rs), checked against byte vectors of part 3 written by hand; the policy (policy.rs); the key file (keyfile.rs); the sequences over a `Transport` (flow.rs); the way through `/dev/tpmrm0` or an swtpm socket (unix.rs); a TPM in software for the unit tests (soft.rs). It takes no podssh type but russh's `PublicKey`, so a move is a copy. No crate of podcrates speaks to a TPM. `tss-esapi` links the C tpm2-tss, which the static binaries avoid. A key sealed to the machine is of use to the node keys of podnet and podvm too. Until podcrates answers, the module stays in podssh, and podssh changes it only as T-839 needs.

This entry makes the crate and takes the frame, the codes and the commands. T-1218 to T-1222 take the other parts.

## Premise

- Read: PodUtils/podssh#351 in full (author Azathothas, `author_association` COLLABORATOR, so the message is acted on). `docs/design.md`, sections 1 to 4 and 8; the call C927; the crates `pod-qga` (a blocking client with a sans-IO core, the model of this crate) and `pod-identity` (the Ed25519 seed, pins and allowlist: no device).
- Not read: the module itself. The GitHub access of the triage session reaches podcrates alone, and the mirror's list of the directory crates/podssh-ssh/src of podssh shows no directory tpm on 2026-11-24, so its copy is older than the merge. Each fact about the module here is the issue's own word. The first step of the Approach reads it.
- Read: the TCG TPM 2.0 Library specification, version 185 (March 2026), parts 0 to 3 at https://trustedcomputinggroup.org/resource/tpm-library-specification/ (also ISO/IEC 11889:2015, parts 1 to 4). The PDFs are not read in this triage; the entry names the parts: part 2 (structures: the tags, the response codes, the sized buffers `TPM2B_*`), part 3 (the commands). The Approach reads each part for each command before the code moves.
- Read: crates.io on 2026-11-24. `tpm2-protocol` 1.2.4 (a marshaler and an unmarshaler, `no_std`, no dependency, MIT OR Apache-2.0, Rust 1.95, repository `jarkkojs/tpm2-library`, which also has `tpm2-device`, `tpm2-tpmkey`, `tpm2-policy-language` and `tpm2-crypto`); `azure-tpm` 0.1.1 (MIT; Linux device and the TBS of Windows; `sha1`, `sha2`, `windows-sys`); `tss-keyfile` 0.1.5 (MIT; a reader of the key file on `rasn`); `tss-esapi` 8.0.0-alpha.4 over `tss-esapi-sys` 0.7.0-alpha.2 (Apache-2.0; needs `pkg-config`, or the feature `bundled` that builds tpm2-tss with autotools). All of them allow the licences of `deny.toml`. The C stack decides against `tss-esapi` (call C927).
- Read: the answer of podssh, PodUtils/podssh#353 (COORD-143 of podssh; author Azathothas, `author_association` COLLABORATOR, so the message is acted on). The key that podssh's T-839 uses is an ECDSA P-256 signing key, made by `TPM2_Create` under the storage primary of the owner, or under the persistent storage key `0x81000001` where the password of the owner is not known (as on Windows). Its `authPolicy` is `TPM2_PolicyPCR`, or `TPM2_PolicyAuthorize` where a policy key signs each boot state. It signs with `TPM2_Sign`. podssh never unseals and never writes the type `Sealed`. The file is the loadable key of the format `TSS2 PRIVATE KEY` (`id-loadablekey`, 2.23.133.10.1.3), as `openssl_tpm2_engine` and `go-tpm-keyfiles` write it, with the signed policies in its `authPolicy` field. Ed25519 is refused, as no TPM checks it. podssh's code is `PodUtils/podssh:crates/podssh-ssh/src/tpm/` on its `main`. So the crate has no `Unseal`, and it has ECDSA P-256 only. The eleven commands of PodUtils/podssh#351 do not list `PolicyAuthorize`, `VerifySignature` or `LoadExternal`, which a key under a policy key needs (the policy key's signature goes through `VerifySignature` on a key that `LoadExternal` loads, and `PolicyAuthorize` takes the ticket). Whether podssh's module holds them is not read: step 1 reads it. The crate holds them in either case (call C931).
- Not read: in part 3, the hierarchy that `LoadExternal` must give for the ticket of `VerifySignature` to be good for `PolicyAuthorize` (a ticket of the null hierarchy may be refused); step 5 reads it.
- Not measured: the number of lines of podssh's module; the coverage of the commands by `tpm2-protocol`; the size of a response on a TPM with many PCR banks.

## Approach

1. Read the module at its `main` commit (a clone of PodUtils/podssh; do not push to it). Write the commit in `SOURCES`. Compare the types of `wire.rs` and `cmd.rs` with `tpm2-protocol` 1.2.4 on the fourteen commands of step 5, in a note of the entry's Done. Take podssh's code, as the call C927 says; take `tpm2-protocol` only if the note shows that it holds the fourteen commands with a bound on each sized buffer and that podssh's byte vectors pass.
2. The crate `pod-tpm` (the directory crates/pod-tpm, edition 2024, 0BSD): features `device` (T-1221), `tbs` (T-1221), `soft` and `fuzzing`. The default build is the codec alone: std, no tokio, no C. Its only pod dependency is `pod-core` (the failure, the entropy). Add it to the workspace, to `examples/static-probe` and to `examples/static-probe-lean` (no tokio), and the checks of `scripts/check-probe.py`.
3. The frame (`wire`): the header of a command (tag, size, command code) and of a response (tag, size, response code); a reader that checks the response size field against the bytes that arrived (equal, at least 10, at most `MAX_RESPONSE`, 4096 bytes, the size of the buffer of the Linux driver; read its value in the kernel source before the code) and that refuses a sized buffer or an array count that passes the bytes that remain or the maximum of part 2. No `unwrap`, no index that can panic, no allocation from a number of the response before the check.
4. The response codes (`rc`): each code of part 2 that the commands can return as one value of an enum with its words; the format-0 codes (a code of the TPM) and the format-1 codes (a code with the number of the parameter, the handle or the session) read apart; a code that the table does not know is `Unknown(u32)` and keeps the number.
5. The commands (`cmd`): one builder of the command and one reader of the response for each of the eleven commands of the issue and for `PolicyAuthorize`, `VerifySignature` and `LoadExternal` (fourteen; call C931). `LoadExternal` takes the hierarchy as an argument (the owner, as step 5 reads in part 3, not the null hierarchy). `Sign` takes a digest and the scheme ECDSA with SHA-256, and its reader gives `r` and `s`. Two templates: `storage_primary` (the TCG template H-2, ECC P-256) and `signing_key` (ECC P-256, ECDSA with SHA-256, the `sign` attribute, the `authPolicy` of the caller). There is no `Unseal`, no template of a data object and no template of Ed25519 (a key of that type is not buildable). The reader of a public key refuses a type other than ECC P-256 by its name. A command that needs a nonce (StartAuthSession) takes it as an argument that the caller fills from `pod_core::entropy::Entropy`; the crate reads no random source. The byte vectors of the module move with the code and keep their names (design rule 11).
6. `Transport`: `trait Transport { fn submit(&mut self, command: &[u8]) -> Result<Vec<u8>, Failure>; }` with `pod_core::Failure` at `Stage::Host`: the class `Unavailable` for no TPM or no device, `Protocol` for a response that fails a bound, `Policy` for a code of the TPM that means a refusal (the policy, the lockout, the authorization). A `FnMut` is a `Transport`, so a test needs no type. The doc says that a `Transport` runs one command at a time and may block.
7. The README of the crate: purpose, API, features, the adoption map (the paths of podssh's module to the paths of the crate; podssh keeps its conversion to russh's `PublicKey`). The patch adoption/podssh/pod-tpm.patch is the hand-off to podssh (design, section 8, step 7).
8. The row for `docs/design.md`, section 4, M8 (written with this entry's commit, not before):

   | `pod-tpm` | PodUtils/podssh#351 (T-1217 to T-1222): podssh crates/podssh-ssh/src/tpm at COMMIT (`SOURCES`): the TPM 2.0 command frame and the response codes (the Library specification, version 185, parts 2 and 3), the commands CreatePrimary, Create, Load, StartAuthSession, PolicyPCR, PolicyAuthorize, PolicyGetDigest, VerifySignature, LoadExternal, Sign, FlushContext, PCR_Read, PCR_Extend and GetCapability, the `Transport` trait, the policy digest of PolicyPCR and PolicyAuthorize, the key file `TSS2 PRIVATE KEY` in DER and PEM, the sequences that flush each handle on each path, the transports of Linux (`/dev/tpmrm0`, an swtpm socket) and Windows (TBS) behind the features `device` and `tbs`, and a TPM in software (feature `soft`). No C library in the default build; the simulators are programs of the tests (call C927) | (T-1217) | pod-core |

9. `TODO/PROGRESS.md`, "Owner actions": reserve the name `pod-tpm` on crates.io, as for each name of `docs/design.md`, section 4 (this entry's commit adds the line).

## Decision

Call C927: a new crate `pod-tpm`, not a module of `pod-identity` or `pod-tls`.

Call C931: the crate signs with ECDSA P-256 keys under a policy of PCR or a policy key, and it has no `Unseal`.

## Prove

```sh
cargo test -p pod-tpm --all-features
cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings
cargo todo check
python3 -I scripts/check-probe.py
```

## Done

2026-11-24, this commit (calls C927 and C931). The crate `crates/pod-tpm` (edition 2024, 0BSD; std and pod-core alone: no tokio, no C), from podssh's module `PodUtils/podssh:crates/podssh-ssh/src/tpm` at `de67da8`, its `main` on 2026-11-24 (`crates/pod-tpm/SOURCES`: `wire.rs`, `rc.rs`, `cmd.rs`, `authorize.rs`, `public.rs` and `codec_tests.rs` taken, each with its blob; the files of T-1218 to T-1222 and podssh's glue as `skip` lines).

- Step 1, the read of the module: it holds the fourteen commands, not eleven: `authorize.rs` holds `PolicyAuthorize`, `VerifySignature` and `LoadExternal` (podssh's T-839 signs with a policy key), so call C931 holds with no new code of podcrates. The comparison with `tpm2-protocol` 1.2.4 (its crate read from crates.io): it holds the fourteen commands (`src/frame/mod.rs`) with a capacity on each `TPM2B` (`MAX_DIGEST_SIZE` 64, `TPM_MAX_COMMAND_SIZE` 4096), but it reads by zero-copy casts with `unsafe` (79 uses in 7 files) and needs Rust 1.95; podssh's byte vectors were not run against it (not measured). The crate takes podssh's code, as call C927 says.
- `wire`: `Out`, `In` (`sized_max` with the bound of part 2, `count` that checks a count against the bytes that remain before an allocation, `finish` that refuses a byte after a structure), `command` (a command over `MAX_COMMAND` is refused before it is sent), `response` (the size field equals the bytes that came, from 10 to `MAX_RESPONSE`; the tag of a TPM 1.2 by its name), `Auth` (`EMPTY_PASSWORD`, `policy`). `MAX_COMMAND` and `MAX_RESPONSE` are 4096: `TPM_BUFSIZE` at `torvalds/linux:include/linux/tpm_command.h` (blob `fc446a12`); podssh took 8192.
- `rc`: `ResponseCode` (`code`, `subject`, `layer`, `is_tpm12`, `is_warning`, `class`, one line of `Display`), `Code` (each code of part 2, Table 16, with its name and words; `Unknown(u32)`), `Subject`. The class: `Policy` for the policy, the PCRs, the authorization, the lockout and `TPM_RC_INTEGRITY`; `TempFail` for a warning; `Unsupported`; `Unavailable` (a TPM that does not run, a layer in front of it); `Usage` (a handle that is not loaded); else `Protocol`.
- `cmd`: a builder and a reader of each of the fourteen commands (`Primary`, `Created`, `Loaded`, `Started`, `Ticket`, `PcrValues`, `Capability`, `policy_digest`, `EcdsaSignature::read`); `transact` reads the count of handles from the code of the command. `LoadExternal` takes the hierarchy: part 3, 12.3.1 gives a NULL ticket for the NULL hierarchy, so the caller gives the owner. `Sign` takes an `Auth` (a policy session, or the empty password of podssh's planted signer). `public`: `storage_primary` (H-2), `signing_key` (no `userWithAuth`), `external_p256`, `EccPublic::read` (another type or curve refused by its name), `EcdsaSignature` (`r` and `s` of 32 bytes; `to_tpmt`). No `Unseal`, no data object, no Ed25519.
- `Transport` (`submit`, a closure is one), `Reply`, `Error` (`class`, `code`; `Failure::from` at `Stage::Host`).
- The specification read: the TCG TPM 2.0 Library, revision 1.83 (2024-01-25; the PDF of version 185 was not fetched): part 1, clause 16 (names), "Selecting Multiple PCR" of clause 17, clause 18 (the command and the response structure, `parameterSize`); part 2, clause 6.6 (6.6.1, 6.6.2: the formats, Tables 13 to 15; 6.6.3: Table 16), 10.6 (`TPMS_PCR_SELECT`), 10.9.5 (`TPML_DIGEST`, at most 8), 10.10 (`TPMS_CAPABILITY_DATA`); part 3, 11.1 (StartAuthSession), 12.1, 12.2, 12.3 (Create, Load, LoadExternal), 20.1, 20.2 (VerifySignature, Sign), 22.2, 22.4 (PCR_Extend, PCR_Read), 23.7, 23.16, 23.19 (PolicyPCR, PolicyAuthorize, PolicyGetDigest), 24.1 (CreatePrimary), 28.4 (FlushContext), 30.2 (GetCapability).
- Tests (written first): `tests/commands.rs` (6: `the_commands_are_the_bytes_of_part_3` and `the_parts_of_a_signed_policy_are_the_bytes_of_part_3` with podssh's vectors, and new vectors by hand for Create, Load, PCR_Extend, StartAuthSession, PolicyPCR and Sign; `a_signature_of_the_tpm_gives_r_and_s`, podssh's `a_signature_of_the_tpm_is_sshs` without the form of SSH, which stays in podssh; the readers; a public area of another type or curve; the bad values of a caller) and `tests/frame.rs` (9: `a_response_is_read_or_refused_with_its_reason` and `each_code_says_its_name_and_its_place` of podssh; the bound of the frame; each cut and a byte more; a sized buffer and a count past their bound, a count of 4294967295 refused before an allocation; each changed byte of three responses, no panic; each code of the table read back with each modifier; the class of each code; a closure as a transport). Before the code was complete, with four planted defects (no bound and no size check on the frame, a format-one code read as format zero, a wrong code of `TPM2_Sign` and the tag of no session, a reader that takes bytes after its structure), 10 of the 15 tests failed (`the_commands_are_the_bytes_of_part_3`, `the_parts_of_a_signed_policy_are_the_bytes_of_part_3`, `the_responses_are_read_as_part_3_gives_them`, `a_closure_is_a_transport`, `a_response_is_read_or_refused_with_its_reason`, `a_short_or_a_long_response_is_an_error`, `each_code_has_the_class_of_its_meaning`, `a_response_over_the_bound_of_the_frame_is_refused`, `each_code_of_the_table_reads_back`, `each_code_says_its_name_and_its_place`). Then `cargo test -p pod-tpm --all-features`: 6 and 9 passed.
- The plant `scripts/plants/tpm-response-over-the-frame-bound.plant` takes the bound of the frame away: the test `a_response_over_the_bound_of_the_frame_is_refused` fails with it ("called `Option::unwrap()` on a `None` value") and passes without it.
- Checks: `cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings`, `cargo doc -p pod-tpm --no-deps --all-features` with `-D warnings`, `cargo fmt --all --check`, `python3 -I scripts/check-probe.py` (65 crates, 0 faults; `pod-tpm` in both probes, no tokio in the lean one), `python3 -I scripts/check-design-paths.py`, `python3 -I scripts/check-publish-order.py` (67 crates), `sh scripts/plant-each.sh --apply` (0 stale), `codegraph.py new --base main` (0 clones or twins), `codegraph.py dups` (no new finding); `cargo check -p pod-tpm --all-features --tests --target x86_64-pc-windows-gnu` passes.
- The features `device`, `tbs` (T-1221), `soft` and `fuzzing` (T-1222) come with their code: a feature with no code is not in this commit.
- For the hand-off: the new crate `pod-tpm` with `wire`, `rc`, `cmd`, `public`, `alg`, `Transport`, `transact`, `Reply`, `Error`; its row in `docs/design.md`, section 4; the README with the adoption map of podssh. The patch adoption/podssh/pod-tpm.patch waits for the last entry of the crate. A soft TPM of T-1222 gives the whole response of each command: the readers here refuse a response that is short of a field (podssh's `soft.rs` gives no parameter for `TPM2_CreatePrimary`).

# T-1218: `pod-tpm`: the PCR selection and the policy digest of `TPM2_PolicyPCR` (PodUtils/podssh#351)

**Source:** PodUtils/podssh#351 (COORD-141 of podssh), part 2 of 6, from policy.rs of podssh's module; PodUtils/podssh#353 (the answer on the key). Call C931.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A key sealed to PCR 7 (the state of Secure Boot) loads only when the PCRs hold the expected values. The key's `authPolicy` is a digest that the caller computes before it creates the key, and that the TPM computes again when it runs StartAuthSession and PolicyPCR. podssh's policy.rs holds the PCR selection and this digest. A second copy in podnet or podvm is repeated work.

## Premise

- Read: the issue's list (the PCR selection and the policy digest of `TPM2_PolicyPCR`).
- Read: the key file draft (`draft-bottomley-tpm-keys-00`, section 4): a policy in a key file is a list of statements, each a command code and the marshalled body of the command (PolicyPCR is a statement of it); "the ultimate policy hash can be constructed" from the list.
- Read: the answer of podssh, PodUtils/podssh#353 (COORD-143 of podssh; author Azathothas, `author_association` COLLABORATOR, so the message is acted on). The key that podssh's T-839 uses is an ECDSA P-256 signing key, made by `TPM2_Create` under the storage primary of the owner, or under the persistent storage key `0x81000001` where the password of the owner is not known (as on Windows). Its `authPolicy` is `TPM2_PolicyPCR`, or `TPM2_PolicyAuthorize` where a policy key signs each boot state. It signs with `TPM2_Sign`. podssh never unseals and never writes the type `Sealed`. The file is the loadable key of the format `TSS2 PRIVATE KEY` (`id-loadablekey`, 2.23.133.10.1.3), as `openssl_tpm2_engine` and `go-tpm-keyfiles` write it, with the signed policies in its `authPolicy` field. Ed25519 is refused, as no TPM checks it. podssh's code is `PodUtils/podssh:crates/podssh-ssh/src/tpm/` on its `main`. So the policy of a key is a PolicyPCR, or a PolicyAuthorize with the signed policies of the boot states.
- Not read: the rule of the digest in part 1 of the specification (the policy session digest: the hash of the old digest, the command code and the arguments) and part 3, `TPM2_PolicyPCR`; the entry reads both before the code. Not read: the module's code and its vectors.
- Not measured: the digest against a TPM. T-1222 measures it with `PolicyGetDigest` on swtpm.

## Approach

A module `policy` of `pod-tpm`, with no I/O.

1. `PcrSelection`: banks (a hash algorithm and a bit set of PCR indices, with the number of bytes of the bit set that part 2 allows; refuse a larger one), `Display` for a log line, and the marshal and unmarshal of `TPML_PCR_SELECTION` with the bounds of T-1217 (a count of banks at most 16, no empty bank in a policy).
2. `policy_pcr_digest(alg, previous, selection, pcr_values) -> Digest`: the digest after PolicyPCR from the old digest (the zero digest for a new session), the selection and the hash of the concatenated values of the selected PCRs, in the order of part 3. The algorithm of the session is an argument (SHA-256 by default; the digest of `sha2`, in the workspace; no new dependency). The function refuses a value list that does not match the selection.
   `policy_authorize_digest(alg, policy_key_name, policy_ref) -> Digest`: the digest after PolicyAuthorize, as part 3 gives it (the digest is set to zero, then extended with the command code, the name of the policy key and the policy reference; the entry reads the exact rule before the code). `approved_policy_hash(alg, approved_policy, policy_ref) -> Digest`: the digest that the policy key signs. `key_name(public) -> Name`: the name of a public key (the name algorithm and the hash of the marshalled public area).
3. `Policy`: a list of statements (a command code and a body, as the key file stores them) with `digest()`. A statement is PolicyPCR or PolicyAuthorize. PolicyAuthorize comes last and sets the digest to the digest of step 2; another command code is refused by name (`Unsupported`) until an entry adds it.
4. Tests: the vectors of the module (a selection of PCR 7 on SHA-256 and a value of 32 zero bytes, and others), each with the source (a hand computation from part 3 and the digest that swtpm gives in T-1222); a selection with each bit; a bad count; the same for `policy_authorize_digest` and `approved_policy_hash`, with the vector of a hand computation and the digest that swtpm gives in T-1222; a property test that the digest changes with each bit of each input.

## Prove

```sh
cargo test -p pod-tpm --all-features policy
cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings
```

## Done

2026-11-24, this commit (call C931). The modules `selection` and `policy` of `crates/pod-tpm`, from `PodUtils/podssh:crates/podssh-ssh/src/tpm/policy.rs` and the digest parts of its `authorize.rs` at `de67da8` (`crates/pod-tpm/SOURCES`); `sha2` of the workspace is the one new dependency (no new crate in the lock).

- `PcrSelection`: banks (an algorithm id, the octets of the bit set as they came, the PCRs as bits), `parse` (the text of tpm2-tools, `sha256:0,7+sha1:1`; a bare list is of SHA-256; PCRs 0 to 23, as podssh's `Pcrs`), `of`, `add`, `pcrs`, `only` (another bank with bits set refused: podssh's reader of the SHA-256 bank), `count`, `check_policy` (one bank at least, no empty bank, a known hash in each), `marshal` (3 octets, `PCR_SELECT_MIN` of a PC Client platform; a bank that was read keeps its octets, so the bytes are the bytes that came), `read` (at most 16 banks, a bit set of at most 4 octets, `PCR_SELECT_MAX` as tpm2-tss takes it, no PCR from 24 up), `from_bytes`, `Display`. `cmd::pcr_read`, `cmd::policy_pcr` and `PcrValues` take it, and `PcrValues::read` refuses a count of values or a size of a value that does not match the selection.
- `policy`: `hash` (SHA-256, SHA-384, SHA-512; SHA-1 refused, as no `sha1` crate is in the workspace), `pcr_values_digest`, `policy_pcr_digest(alg, previous, selection, pcr_values)` (each value of the size of its bank, in the order of the selection), `policy_pcr_update` (with the digest of the values, as a key file keeps it), `policy_authorize_digest(alg, key_name, policy_ref)`, `approved_policy_hash(alg, approved_policy, policy_ref)`, `key_name(public)` (SHA-256, SHA-384, SHA-512); `Authorize` (podssh's body of PolicyAuthorize, with the check of its signature: NULL, ECDSA or RSASSA), `Statement` (`pcr`, `authorize`, `read_pcr`: the layout of a key file, then the order of the command), `Policy` (`digest`, `approved`). PolicyAuthorize comes last. The digest functions return the bytes of the digest (`Vec<u8>`), and a name is its bytes; no type of its own.
- A difference from the Approach, step 3: `Policy::digest` also takes PolicyAuthValue and PolicyPassword with an empty body (one code each, part 3, 23.17 and 23.18), as podssh's module does: the key file of go-tpm-keyfiles that podssh keeps as a vector (T-1219) holds a PolicyPCR and a PolicyAuthValue. Each other command is refused by its name (`Unsupported`).
- The specification read: part 1, clause 16 (names), "Selecting Multiple PCR" of clause 17, 19.7 (policy sessions); part 2, 10.6.1 and 10.6.2 (`TPMS_PCR_SELECT`, `PCR_SELECT_MIN`, `PCR_SELECT_MAX`), 10.9.7 (`TPML_PCR_SELECTION`); part 3, 12.3.1 (the hierarchy of `LoadExternal` and the NULL ticket), 23.2.3 (`PolicyUpdate`: two hashes, the sizes not hashed), 23.7 (PolicyPCR: equations 19 and 20), 23.16 (PolicyAuthorize: equations 34 to 36), 23.17, 23.18.
- Tests (written first): `tests/policy.rs` (9: `the_pcrs_are_named_and_selected` and `the_digest_of_a_policy_of_pcrs_is_part_1s` of podssh; each PCR alone, its bit and a digest of its own; the bounds of a selection; the digests of PolicyPCR by hand with Python's hashlib for a session of SHA-384 (`189cea1a...`), two banks (`245d32bf...`) and a second PolicyPCR (`dbe9b639...`); PolicyAuthorize with and without a policy reference (`c35d02a6...` of podssh, `842028e3...`), the approved policy hash (`912bdbec...`) and the name (`000b5b68...` of podssh); the values that do not match; the order of a policy and its approved digest; each bit of each input changes the digest), and `the_parts_of_a_signed_policy_are_the_bytes_of_part_3` of `tests/commands.rs` with podssh's name and digest parts. Against five planted defects (PolicyPCR with no command code, PolicyAuthorize with no step of the policy reference, the bit set in the wrong byte order, no bound on the bit set and on the PCRs, a name of the `TPM2B` with its size), 10 tests failed: `the_commands_are_the_bytes_of_part_3`, `the_parts_of_a_signed_policy_are_the_bytes_of_part_3` and 8 of `tests/policy.rs` (the bound plant panicked in the shift of a fifth octet, which the real bound stops). One vector of the first draft of the test was wrong (`709554ba...` hashed the first digest twice); the crate's digest equals a new computation, `842028e3...`, and the test holds that. Then `cargo test -p pod-tpm --all-features`: 6, 9 and 9 passed.
- Checks: `cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings`, `cargo doc` with `-D warnings`, `cargo fmt --all --check`, `python3 -I scripts/check-probe.py --no-tree` (0 faults), `python3 -I scripts/check-design-paths.py`, `sh scripts/plant-each.sh --apply` (0 stale), `sh scripts/agent/check-windows.sh` (the workspace and its tests for `x86_64-pc-windows-gnu`: 0 faults). The soft TPM of T-1222 must give each field of a response: its Approach, step 1, says so.
- Not measured: the digest against a TPM; T-1222 compares it with the `PolicyGetDigest` of swtpm.
- For the hand-off: `pod_tpm::{PcrSelection, Policy, Statement, Authorize}` and `pod_tpm::policy::{hash, pcr_values_digest, policy_pcr_digest, policy_pcr_update, policy_authorize_digest, approved_policy_hash, key_name}`; the README rows and the adoption map of `policy.rs` and of the digest parts of `authorize.rs`.

# T-1219: `pod-tpm`: the key file `TSS2 PRIVATE KEY`, read and write in DER and PEM, with bounds on an untrusted file (PodUtils/podssh#351)

**Source:** PodUtils/podssh#351 (COORD-141 of podssh), part 3 of 6, from keyfile.rs of podssh's module; PodUtils/podssh#353 (the answer on the key). Call C931.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

podssh writes and reads the sealed key as the file `TSS2 PRIVATE KEY`, "in DER and PEM, as openssl_tpm2_engine and go-tpm-keyfiles write it". The format is the one that other tools read, so a key file of one tool loads in another. podnet and podvm need the same file for their node keys. The file is on a disk that other users or a stranger may change, so its reader is a parser of untrusted input.

## Premise

- Read in full: `draft-bottomley-tpm-keys-00` ("ASN.1 Specification for TPM 2.0 Key Files", J. Bottomley, 2024-07-23, expired 2025-01-24, informational) at https://www.hansenpartnership.com/draft-bottomley-tpm2-keys.txt. The structure: `TPMKey ::= SEQUENCE { type OBJECT IDENTIFIER, emptyAuth [0] EXPLICIT BOOLEAN OPTIONAL, policy [1] EXPLICIT SEQUENCE OF TPMPolicy OPTIONAL, secret [2] EXPLICIT OCTET STRING OPTIONAL, authPolicy [3] EXPLICIT SEQUENCE OF TPMAuthPolicy OPTIONAL, description [4] EXPLICIT UTF8String OPTIONAL, rsaParent [5] EXPLICIT BOOLEAN OPTIONAL, parent INTEGER, pubkey OCTET STRING, privkey OCTET STRING }`. The types are `id-tpmkey` 2.23.133.10.1 with 3 (loadable key, for TPM2_Load), 4 (importable key, for TPM2_Import, with `secret`) and 5 (sealed data, for TPM2_Unseal). The PEM guards are `TSS2 PRIVATE KEY`. `pubkey` is a marshalled `TPM2B_PUBLIC` and `privkey` a marshalled `TPM2B_PRIVATE`. `parent` is a handle: a persistent (0x81) or permanent (0x40) handle; for a permanent one the reader runs CreatePrimary with the TCG template H-2 (P-256), or H-1 (RSA 2048) when `rsaParent` is true. `emptyAuth` has three states (true, false, absent). `TPMPolicy ::= SEQUENCE { commandCode [0] EXPLICIT INTEGER, commandPolicy [1] EXPLICIT OCTET STRING }`.
- Read: `tpm2-software/tpm2-tss-engine:src/tpm2-tss-engine-common.c`: its template holds `type`, `emptyAuth [0]`, `parent`, `pubkey` and `privkey` only, the PEM string is `TSS2 PRIVATE KEY`, and the reader tests the OID of the loadable key. So a file with a `policy` may not load in that engine (not measured). The documents of `tpm2-software/tpm2-openssl:docs/keys.md` say that its provider reads and writes the same PEM. `go-tpm-keyfiles` (`foxboron/go-tpm-keyfiles`, MIT) is the Go reader that podssh names.
- Read: the answer of podssh, PodUtils/podssh#353 (COORD-143 of podssh; author Azathothas, `author_association` COLLABORATOR, so the message is acted on). The key that podssh's T-839 uses is an ECDSA P-256 signing key, made by `TPM2_Create` under the storage primary of the owner, or under the persistent storage key `0x81000001` where the password of the owner is not known (as on Windows). Its `authPolicy` is `TPM2_PolicyPCR`, or `TPM2_PolicyAuthorize` where a policy key signs each boot state. It signs with `TPM2_Sign`. podssh never unseals and never writes the type `Sealed`. The file is the loadable key of the format `TSS2 PRIVATE KEY` (`id-loadablekey`, 2.23.133.10.1.3), as `openssl_tpm2_engine` and `go-tpm-keyfiles` write it, with the signed policies in its `authPolicy` field. Ed25519 is refused, as no TPM checks it. podssh's code is `PodUtils/podssh:crates/podssh-ssh/src/tpm/` on its `main`. So the file that the crate writes is of the type `Loadable` with an `authPolicy` that holds signed policies, and the crate reads and writes that field as a structure, not as bytes.
- Not read: the code of openssl_tpm2_engine (the writer that podssh names) and the module's keyfile.rs. The draft is an Internet-Draft, not a TCG standard: the TCG reserved the OID arc only.
- Not measured: a file of podssh against `tpm2-openssl` and `go-tpm-keyfiles`. T-1222 does the first.

## Approach

A module `keyfile` of `pod-tpm` (its tests in a file of their own; each file under 500 lines).

1. A DER reader and writer for this one structure, by hand (no `rasn`, no `der` crate: the structure has 10 fields; the workspace has the PEM helpers of `crates/pod-warp/src/der.rs` and `crates/pod-acme/src/certs.rs`; the entry runs `python3 -I scripts/codegraph.py similar pem der` first and takes the PEM and Base64 helper that exists in place of a new one). The writer is DER (definite lengths, minimal integers, no `emptyAuth` when false).
2. The reader is strict on an untrusted file: a file of at most 16 KiB (a PEM block of at most 24 KiB); DER depth fixed by the structure; definite lengths only; no trailing byte after the sequence; `pubkey` and `privkey` at most 4096 bytes each; at most 8 policy statements and 8 `authPolicy` entries, each body at most 1 KiB; `description` valid UTF-8 and at most 256 bytes; a duplicate or out-of-order optional tag is refused; `parent` is a 32-bit handle with MSO 0x40 or 0x81, and 0x80 (a volatile handle) is refused with its reason, as the draft says. No panic on any input (a fuzz target, `fuzzing`).
3. The types: `Kind` (`Loadable`; `Sealed` and `Importable` are read and refused with their names: podssh never writes `Sealed` and the crate has no `Unseal`, and `TPM2_Import` has no entry; call C931), `KeyFile { kind, empty_auth, policy, auth_policy, description, rsa_parent, parent, public, private }` with `auth_policy: Vec<AuthPolicy>` and `AuthPolicy { name: Option<String>, policy: Vec<Statement> }` (the layout of `TPMAuthPolicy` in the draft; the entry reads that section and podssh's writer `PodUtils/podssh:crates/podssh-ssh/src/tpm/keyfile.rs` before the code); `to_der`, `to_pem`, `from_der`, `from_pem` (the PEM guards and the Base64 lines at 64 characters). `secret` is read and kept as bytes, and written back unchanged, so that a file of another tool round-trips; the crate does not use it. A statement of `authPolicy` keeps its command code and its body, and a round trip of a file with signed policies gives the same bytes.
4. Tests: a round trip of each form, with a file of signed policies (the vector comes from podssh's writer, and from `go-tpm-keyfiles` where it can make one); the files of `openssl_tpm2_engine` and `go-tpm-keyfiles` that the entry makes with those tools and keeps as vectors with their source (a made-up key, listed in `.github/secrets-allow.txt`, as the rule for a test credential says); each refusal above; each bit flip of a good file is accepted with the same fields or refused, never a panic.
5. The README row.

## Prove

```sh
cargo test -p pod-tpm --all-features keyfile
cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings
python3 -I scripts/codegraph.py new
```

## Done

2026-11-24, this commit (call C931). The module `keyfile` of `crates/pod-tpm` (`keyfile.rs`, `keyfile/der.rs`, `keyfile/refusal.rs`), from `PodUtils/podssh:crates/podssh-ssh/src/tpm/keyfile.rs` at `de67da8`; `base64` of the workspace is the one new dependency of the crate (no new crate in the lock).

- The draft read in full: `draft-bottomley-tpm-keys-00` (2024-07-23) at https://www.hansenpartnership.com/draft-bottomley-tpm2-keys.txt, sections 3 to 6 and the ASN.1 module; no later version was found (the archive of the IETF has no `-01`). The rules taken from it: the PEM guards (3); the three types and their OIDs (3.1.1); `emptyAuth` in three states, left out when false (3.1.2); no `secret` in a loadable key (3.1.4); no `authPolicy` with no policy (3.1.5); `rsaParent` with a permanent parent alone (3.1.7); a parent of MSO 0x40 or 0x81, never 0x80 (3.1.8); `TPM2_PolicyAuthorize` first in the policy of a key (4.3); a signed policy ends with `TPM2_PolicyAuthorize`, with none between its first and its last statement (5.1.2); each octet other than zero is a BOOLEAN true (6).
- `KeyFile` (`kind`, `empty_auth`, `policy: Policy`, `auth_policy: Vec<AuthPolicy>`, `description`, `rsa_parent`, `parent`, `public`, `private`; `loadable`, `to_der`, `to_pem`, `from_der`, `from_pem`, `read`), `AuthPolicy { name, policy: Policy }` (the typed `authPolicy`: the statements of the crate's `Policy`, each its command code and its body, so a file of another program writes back to the same bytes), `Kind::Loadable`, `is_pem`, `Refusal` (`Error::KeyFile`). The old OID of a loadable key of openssl_tpm2_engine (2.23.133.10.2) is read, as podssh reads it, and written as 2.23.133.10.1.3.
- The bounds of the reader, as the Approach, step 2: DER of 16 KiB, PEM of 24 KiB, `pubkey` and `privkey` of 4096 bytes and each one whole `TPM2B`, 8 statements in a policy and 8 signed policies (each count checked before the next item is read), a body of 1 KiB, `description` and a name of a signed policy of 256 bytes and UTF-8; tags of one octet, definite lengths and integers in their fewest octets, each length checked against the bytes that remain; each optional field once and in order; no byte after a structure. The writer runs the same check, so each file that it writes reads back.
- Differences from the Approach. Step 3: `secret` is not kept: a loadable key with a `secret` breaks the draft (3.1.4), and the crate reads no importable or sealed key, so the field is refused (`Malformed`). An optional field that the draft does not define (`[6]` and up) is refused (`Refusal::UnknownField`, class `Unsupported`); podssh passes over it, but the draft says that such a field can be necessary to load the key. A sealed and an importable key are refused when the type is read, before the other fields. A malformed file is of the class `Config`; a sealed, an importable or an unknown type, and an unknown field, are `Unsupported`.
- A defect of T-1218, fixed in place: `Policy::digest` refused a `TPM2_PolicyAuthorize` that is not the last statement, but the policy of a key with signed policies starts with it (the draft, 4.3), and the TPM sets the digest to zeros there (part 3, 23.16). Now each `TPM2_PolicyAuthorize` sets the digest again, where it comes. The assertion of `a_policy_keeps_its_order_and_its_approved_digest` that held the old rule now holds the new one; on the old code it fails (`called Result::unwrap() on an Err value`, `tests/policy.rs:193`).
- From podssh: `keyfile.rs` (the layout, the writer, the reader, `is_pem`) and its tests of `codec_tests.rs` (`a_key_file_of_go_tpm_keyfiles_is_read_and_written_back` with the vector `testdata/p256-authvalue.b64`, `signed_policies_are_written_as_the_draft_says` with its DER by hand, and the cut and bit-flip parts of `a_bad_key_file_is_refused`). `crates/pod-tpm/SOURCES`: `keyfile.rs` and `testdata/p256-authvalue.b64` move from `skip` lines to `file` lines with their blobs (`a6652e72`, `3b76faa6`), and a new block `Foxboron/go-tpm-keyfiles` at `8c9c2d10` holds `testdata/skey.tpm` (blob `6fe13657`, MIT), a key file with a signed policy, kept as the body of its PEM text alone (`tests/testdata/skey.b64`), as podssh keeps its vector, so the scan for private keys sees no guard lines and no line of `.github/secrets-allow.txt` is necessary. `python3 -I scripts/check-sources.py --clone ...`: 9 files of podssh and 1 of go-tpm-keyfiles, 0 changes.
- Tests (written first): `tests/keyfile.rs` (6: the two files of go-tpm-keyfiles read and written back to the same bytes, the policy digest of the first equal to its `authPolicy` with SHA-384; the draft's layout by hand; a key under a policy of PCRs under the owner's primary, under `0x81000001`, with `rsaParent`, and with no `emptyAuth`; a key under two signed policies; the old OID) and `tests/keyfile_bounds.rs` (7: `Sealed`, `Importable` and an unknown type by name; `VolatileParent` and `BadParent` from the reader and the writer, and `rsaParent` with a persistent parent; each oversize field and count; `Trailing` after the TPMKey, after privkey, in a statement and in an explicit field, and a `pubkey` that is not one `TPM2B`; the rules of DER and of the draft; a bad PEM text; each cut, and each bit flip refused or read to a file whose DER is the changed bytes). Against a stub of the module (each function an error), 13 of 13 tests failed. Then `cargo test -p pod-tpm --all-features`: 6, 9, 6, 7 and 9 passed.
- The plant `scripts/plants/tpm-keyfile-trailing-bytes.plant` takes away the check of the bytes after a structure: `trailing_bytes_are_refused` fails with it ("not a refusal of a key file: Ok(...)") and passes without it.
- Checks: `cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings`, `cargo doc -p pod-tpm --no-deps --all-features` with `-D warnings`, `cargo fmt --all --check`, `sh scripts/plant-each.sh --apply` (0 stale), `python3 -I scripts/check-probe.py --no-tree` (65 crates, 0 faults), `python3 -I scripts/check-size.py` (0 faults), `python3 -I scripts/codegraph.py new --base main` (0 clones or twins); `sh scripts/agent/check-windows.sh` ran on the tree of T-1220, which holds this module (0 faults). The PEM text of the key file does the work of the PEM helpers of `pod-lab`, `pod-warp` and `pod-acme` with code of its own (a bound on the text, the guard lines of one label); T-917 lists it beside them.
- Not measured: a file of the crate in `tpm2-openssl` and in `go-tpm-keyfiles`; T-1222 does it. The fuzz target of the reader is T-1222's.
- For the hand-off: `pod_tpm::{KeyFile, AuthPolicy, Kind, Refusal}`, `pod_tpm::keyfile::{is_pem, MAX_DER, MAX_PEM, BEGIN, END}`, `Error::KeyFile`; the README rows and the adoption map of `keyfile.rs`. podssh's `KeyFile::policy` of pairs becomes a `Policy` of `Statement`s, and `auth_policies` becomes `auth_policy`; its `MAX_FILE` of 64 KiB becomes `MAX_PEM` of 24 KiB.

# T-1220: `pod-tpm`: the sequences over a `Transport` (create a primary, create a key under a PCR policy, load, sign) that flush each handle on each path (PodUtils/podssh#351)

**Source:** PodUtils/podssh#351 (COORD-141 of podssh), part 4 of 6, from flow.rs of podssh's module; PodUtils/podssh#353 (the answer on the key). Call C931.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The commands are not enough for a caller: a sealed key needs a parent, a policy session, a load and a flush of each handle. A transient handle or a session that stays in the TPM fills a small table (a TPM holds few transient objects and loaded sessions), and then the next command fails with a resource error. podssh's flow.rs holds the sequences "which flush each handle on each path". Each consumer that copies them has to copy the flush on each error path too.

## Premise

- Read: the issue's list. Not read: flow.rs.
- Read: the answer of podssh, PodUtils/podssh#353 (COORD-143 of podssh; author Azathothas, `author_association` COLLABORATOR, so the message is acted on). The key that podssh's T-839 uses is an ECDSA P-256 signing key, made by `TPM2_Create` under the storage primary of the owner, or under the persistent storage key `0x81000001` where the password of the owner is not known (as on Windows). Its `authPolicy` is `TPM2_PolicyPCR`, or `TPM2_PolicyAuthorize` where a policy key signs each boot state. It signs with `TPM2_Sign`. podssh never unseals and never writes the type `Sealed`. The file is the loadable key of the format `TSS2 PRIVATE KEY` (`id-loadablekey`, 2.23.133.10.1.3), as `openssl_tpm2_engine` and `go-tpm-keyfiles` write it, with the signed policies in its `authPolicy` field. Ed25519 is refused, as no TPM checks it. podssh's code is `PodUtils/podssh:crates/podssh-ssh/src/tpm/` on its `main`. So a node key that is sealed to the machine is an ECDSA P-256 key, not an Ed25519 seed (`pod-identity` holds Ed25519 seeds). The TPM never gives the key to the process, so no seed lives in the memory of the process. Whether podnet and podvm accept an ECDSA node key is their decision.
- Not read: the rules for the number of loaded transient objects of a TPM (part 1, and `TPM_PT_HR_TRANSIENT_AVAIL` of `GetCapability`).

## Approach

A module `flow` of `pod-tpm`, over `&mut dyn Transport` and `&mut dyn Entropy`.

1. A guard type for a handle (`Loaded`, `Session`, `External` for a key of `LoadExternal`) that flushes it with FlushContext when it drops, and `finish()` that flushes and returns the error of the flush. A failed flush on drop goes to `tracing` (rule 8). A test plays each command that can fail in each step and counts the FlushContext that the fake `Transport` sees: each handle that the TPM gave is flushed once, on success and on each error.
2. The sequences, for a signing key of ECC P-256 only:
   - `primary(template)`: the storage primary of the owner (the TCG template H-2, as the draft says).
   - `create_signing(parent, policy)`: `Create` under the parent with the `signing_key` template and the `authPolicy` from the `Policy` of T-1218, and the `KeyFile` of T-1219 (`Loadable`). The parent is the primary of the owner, or the persistent storage key `0x81000001` (the handle is an argument: a TPM with no such handle gives `Unavailable` with the handle in its words).
   - `load(keyfile)`: a persistent parent loads directly; a permanent one runs `primary` first. A file with `rsa_parent` true, or with another kind than `Loadable`, is refused as `Unsupported` with its reason.
   - `sign(loaded, keyfile, digest)`: a session, PolicyPCR with the selection of the key, then, when the key has `auth_policy` entries: the entry of the signed policies whose approved policy equals `PolicyGetDigest` after PolicyPCR (no entry: `Failure` of class `Policy` with the words "no signed policy for this boot state"); `LoadExternal` of the policy key's public key under the owner hierarchy; `VerifySignature` of the entry's signature over `approved_policy_hash`; PolicyAuthorize with the ticket. Then `PolicyGetDigest` is checked against the key's `authPolicy` before `Sign` (ECDSA with SHA-256 over the digest), and each handle (the session, the key, the external key) is flushed. A refusal of the TPM because the PCRs changed is `Failure` of class `Policy`, with the PCR index if the response gives it. The policy key signs off the TPM, in the caller; the crate only verifies and uses the signatures.
3. `pcr_read` and `pcr_extend` as functions; `capabilities` (the algorithms and `TPM_PT_HR_TRANSIENT_AVAIL`) for a doctor line. The nonces come from the caller's `Entropy`.
4. The public key of a loaded key as bytes of the point of P-256 (uncompressed, 65 bytes) so that a caller makes its own wire form. A key of RSA or another curve is refused as `Unsupported` (podssh signs with P-256 only). No `russh` type here (call C927).
5. The signature of a TPM comes as `TPMT_SIGNATURE`; the function gives `r` and `s` of ECDSA P-256, each 32 bytes.
6. The crate has no `Unseal` and no flow for the type `Sealed` (the answer of podssh). If podnet or podvm needs an unsealed seed, it opens a COORD issue `(to podcrates)`, and an entry adds the command and its flow then.
7. Tests with the fake `Transport` of T-1217 for the paths of errors (each step of the PolicyAuthorize path fails in turn, and the count of FlushContext is right); the real sequences run against a TPM in T-1222.

## Prove

```sh
cargo test -p pod-tpm --all-features flow
cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings
```

## Done

2026-11-24, this commit (call C931). The module `flow` of `crates/pod-tpm` (`flow.rs`, `flow/sign.rs`, `flow/pcr.rs`), from `PodUtils/podssh:crates/podssh-ssh/src/tpm/flow.rs` and `flow_signed.rs` at `de67da8`; `tracing` of the workspace is the one new dependency of the crate (no new crate in the lock).

- `Handle` (`new`, `handle`, `held`, `transport`, `finish`, `release`) and `Held` (`Primary`, `Loaded`, `Session`, `External`): the guard of each handle that the TPM gives. It is made before the response is read further, so a response that cannot be read still flushes the handle; it flushes on drop, and a failed flush on drop goes to `tracing`; `finish` flushes and returns the error; `release` keeps a session that `TPM2_Sign` ended (`continueSession` clear). A nested guard borrows the transport of the guard above it, so a command cannot reach the TPM past a live guard.
- `primary(transport, hierarchy)` (the template H-2; a password on the hierarchy is named); `session`; `nonce` (32 bytes of the caller's `Entropy`); `trial_digest(policy)`; `create_signing(transport, entropy, parent, policy)`: the TPM's digest of the policy in a trial session must be the crate's, then `TPM2_Create` under the primary of `0x40000001` or under a persistent key such as `0x81000001`, and the public area must carry the digest and the attributes `SIGNING`; it gives the `KeyFile` (`Loadable`, `emptyAuth`) and the `EccPublic`. `load(transport, file)`: a persistent parent as it is, a permanent one through its primary, which is flushed after the load; `rsaParent` is `Unsupported`; `TPM_RC_INTEGRITY` is "this TPM cannot load the key"; a persistent parent that the TPM does not have is `Unavailable` with its handle. `public_point(file)`: the point of 65 bytes.
- `sign::sign(key, entropy, file, digest)`: a fresh policy session; the PolicyPCR of the key, or each signed policy in turn, the first first (its PolicyPCR, `TPM2_LoadExternal` of the policy key in the owner hierarchy and a check of its name, `TPM2_VerifySignature` over `approved_policy_hash` with the name algorithm of the policy key, `TPM2_PolicyAuthorize` with the ticket, then the rest of the key's policy); `TPM2_PolicyGetDigest` must give the `authPolicy` of the key before `TPM2_Sign`; it gives the `EcdsaSignature` (`r`, `s`). A PolicyPCR that the TPM refuses with `TPM_RC_VALUE` is of the class `Policy` and names the selection ("the PCRs sha256:0,7 hold other values than the policy names"); when no signed policy is met, the class `Policy` and `NO_SIGNED_POLICY` ("no signed policy for this boot state") with the reason of each. A refusal of the class `Policy` lets the next signed policy run; another failure ends the signature with its own class. `sign::add_signed_policy(file, signed)`: the new signed policy goes first and replaces one of the same statements; the policy key and the policyRef must be those of the file; the oldest goes past 8.
- `pcr::pcr_read` (each bank, the values in the order of the selection, 8 PCRs a read, again when the counter of updates moved, three times at most), `pcr::policy_pcr_now` (the PolicyPCR statement of the PCRs as they are now), `pcr::pcr_extend`, `pcr::capabilities` (`Capabilities`: the manufacturer, the algorithms, `TPM_PT_HR_TRANSIENT_AVAIL`). `Error::Step { class, why, cause }`, whose `code()` gives the response code under it.
- Differences from the Approach. Step 1: one guard type with `Held`, not three types. Step 2: the signed policies run each in a fresh session, as the draft of the key files says (5.2) and as podssh runs them: each signed policy names its own PCRs, and a failed statement leaves the session of no use (the command set has no `TPM2_PolicyRestart`); `primary` takes the hierarchy, and the template is H-2 always; `create_signing` runs a trial session first, as podssh does; the refusal names the selection of the statement, as the response gives the number of a parameter and not of a PCR. Step 3: `capabilities` also gives the manufacturer. From podssh's `flow_signed.rs`: `add_signed_policy` (its `add_policy`) and `policy_pcr_now` (its `signed_now`); the signature by the policy key stays in podssh (its `PolicyKey`).
- `crates/pod-tpm/SOURCES`: `flow.rs`, `flow_signed.rs`, `flow_tests.rs` and `signed_tests.rs` move from `skip` lines to `file` lines with their blobs (`900dbc57`, `0081b9d2`, `c5596bd9`, `7b333047`). `python3 -I scripts/check-sources.py --clone ...`: 13 files of podssh and 1 of go-tpm-keyfiles, 0 changes.
- Tests: `tests/flow.rs` (14), against the fake TPM `tests/common/fake.rs` (it answers the fourteen commands with whole responses, keeps its handles and each command, fails at one command of the test's choice: refused by the TPM, lost by the transport, or answered with its handles alone; it computes the policy digest of a session with the crate's own functions and is no model of a TPM). podssh's tests that keep their names: `a_sealed_key_signs_while_the_boot_state_is_the_recorded_one`, `after_the_boot_state_changed_the_key_is_refused_in_one_line`, `a_copy_of_the_key_file_does_not_load_in_another_tpm`, `a_policy_that_the_tpm_reads_otherwise_makes_no_key`, `many_pcrs_are_read_in_two_reads`, `the_signature_is_asked_in_the_policy_session`, `after_a_signed_policy_for_the_new_state_the_key_signs_again`, `a_policy_of_another_key_or_a_changed_signature_is_refused`; new: `a_persistent_parent_is_used_as_it_is`, `a_key_that_the_crate_does_not_sign_with_is_refused`, `the_capabilities_name_the_tpm`, `a_key_must_take_signed_policies`, and `each_failed_step_flushes_each_live_handle` and `each_failed_step_of_a_signed_policy_flushes_each_live_handle` (each command that is no flush, of the making, of the load and of the signature under a PCR policy and under a signed policy, fails in turn in each of the three ways; no handle stays and none is flushed twice; a clean signature flushes each handle once but the session that signed). podssh's tests that need its `soft.rs` or its keygen wait for T-1222 (`a_signer_that_ignores_the_policy_is_refused`, `a_ticket_of_nothing_is_refused_outside_a_trial`), its probe of a device for T-1221 (`a_host_with_no_tpm_says_so`); the Ed25519 part of `a_policy_key_must_be_p256_and_the_key_must_take_signed_policies` is of podssh's `PolicyKey` and stays in podssh.
- The failing output: the first run of the tests failed `a_persistent_parent_is_used_as_it_is` (`left: Protocol, right: Unavailable`): the code of the TPM under an `Error::Step` was not read, so a missing persistent parent was no `Unavailable`; `code_of` now reads through a step. Against two planted defects (a guard that does not flush on drop; a session that signed flushed again), 11 of the 14 tests failed. Then `cargo test -p pod-tpm --all-features`: 6, 14, 9, 6, 7 and 9 passed.
- The plant `scripts/plants/tpm-flow-external-key-not-flushed.plant` takes the guard of the policy key away (its handle flushed only after a good check of the signature): `each_failed_step_of_a_signed_policy_flushes_each_live_handle` fails with it ("a handle stays after the failure at 6") and passes without it.
- Checks: `cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings`, `cargo doc -p pod-tpm --no-deps --all-features` with `-D warnings`, `cargo fmt --all --check`, `sh scripts/plant-each.sh --apply` (0 stale), `python3 -I scripts/check-probe.py --no-tree` (65 crates, 0 faults), `python3 -I scripts/check-size.py` (0 faults), `python3 -I scripts/codegraph.py new --base main` (0 clones or twins), `sh scripts/agent/check-windows.sh` (the workspace and its tests for `x86_64-pc-windows-gnu`, with the key file of T-1219: 0 faults).
- Not measured: the sequences against a TPM; T-1222 runs them against swtpm (no transient handle after each flow, by `GetCapability` of the handles).
- For the hand-off: `pod_tpm::flow::{Handle, Held, primary, session, nonce, trial_digest, create_signing, load, flush, public_point, NONCE}`, `pod_tpm::flow::sign::{sign, add_signed_policy, NO_SIGNED_POLICY}`, `pod_tpm::flow::pcr::{pcr_read, policy_pcr_now, pcr_extend, capabilities, Capabilities}`, `Error::Step`; the README rows and the adoption map of `flow.rs`, `flow_signed.rs` and their tests. podssh's `flow::make` becomes `pcr::policy_pcr_now` and `create_signing`; its `flow_signed::make` becomes `create_signing` of one `TPM2_PolicyAuthorize` and `add_signed_policy` of the first signed policy; podssh keeps the SSH form of the signature (`r` and `s` as mpints) and its `PolicyKey`.

# T-1221: `pod-tpm`: the transports of Linux (`/dev/tpmrm0`, an swtpm socket) and of Windows (TBS), each command bounded in size and time (PodUtils/podssh#351)

**Source:** PodUtils/podssh#351 (COORD-141 of podssh), part 5 of 6, from unix.rs of podssh's module, and the ask for "Windows' TBS (`Tbsi_Context_Create`, `Tbsip_Submit_Command`) beside it".
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The codec needs a way to the TPM. podssh has `/dev/tpmrm0` and an swtpm socket, each command bounded. podssh also asks for the TBS of Windows. A TPM is a device that a person or a VM controls: a response can be late, short, long or wrong, so each read has a bound in bytes and in time.

## Premise

- Read: the kernel source `torvalds/linux:drivers/char/tpm/tpm-dev-common.c`: a write of more than `TPM_BUFSIZE` bytes gives `E2BIG`, and the process reads the response of a command before it writes the next. The value of `TPM_BUFSIZE` is not read here (a grep of `torvalds/linux:include/linux/tpm.h` gave no line). `/dev/tpmrm0` is the node of the in-kernel resource manager (it virtualizes the transient objects and sessions of each open file), `/dev/tpm0` has none (read in the kernel documents; not measured here).
- Read: the Microsoft documents of `Tbsip_Submit_Command` (`tbs.h`, `Tbs.dll`, Windows Vista and later, desktop apps). The crate `windows-sys` 0.61.2 (the version of the workspace, five crates) holds `Win32::System::TpmBaseServices::Tbsi_Context_Create` and `Tbsip_Submit_Command` (docs.rs, 2026-11-24). `tbs.dll` is a DLL of the system; the static check refuses the DLLs of the C runtime only (`scripts/check-static.sh`, `WINDOWS_CRT`).
- Read: the swtpm manual: `swtpm socket --tpm2 --server type=unixio,path=PATH` gives one socket for the commands of the TPM and `--ctrl` a second one for the control (init, shutdown). The data channel carries the raw frames (the issue says that podssh's unix.rs talks to it; the control commands and the exact framing are not read here).
- Not read: the cancel of a running command on TBS (`Tbsip_Cancel_Commands`) and the TBS context parameters for TPM 2.0 (`TBS_CONTEXT_PARAMS2`). Not measured: the time of CreatePrimary on a TPM of hardware; any TPM on a GitHub runner of Windows.

## Approach

Modules `device` (feature `device`, unix) and `tbs` (feature `tbs`, windows) of `pod-tpm`. The caller gives the path or the socket (design rule 6: no variable, no directory chosen here).

1. `Device::open(path)`: the path of the caller (the doc names `/dev/tpmrm0`, and says that `/dev/tpm0` has no resource manager, so the caller must opt in to it). Each command is one `write` of the whole command (refused over `MAX_COMMAND` before it is sent) and reads of the response up to `MAX_RESPONSE`, with a deadline for each command from `Limits { command: Duration }` (default fixed in this entry after a measurement of CreatePrimary on swtpm; the hardware value is not measured). On a deadline the fd is closed and the transport is `Broken`: each next call fails at once with the class `Unavailable`. A short read is `Protocol`. Use `poll(2)` through the syscall crate that the workspace uses.
2. `Socket::connect(path)` (unix): the data channel of swtpm, with the same bounds. The control channel (power on, reset, shutdown) is the harness's (T-1222), not the transport's.
3. `Tbs::open()` (windows): `Tbsi_Context_Create` for a TPM 2.0 context, `Tbsip_Submit_Command` with the normal priority and locality 0, the response buffer of `MAX_RESPONSE`, `Tbsip_Context_Close` on drop. The functions come from `windows-sys` (feature `Win32_System_TpmBaseServices`) as `raw-dylib` imports, so the Windows build needs no import library and no C. A TBS error is a `Failure` with the code's words; "no TPM" is `Unavailable`. On a time limit, call the cancel function if the documents give one for this call, else document that the call blocks.
4. On a target with neither (macOS, the BSDs): the module `device` is absent and `Transport` is still the trait; the doc says that a caller handles `Unavailable`. The build is checked on each target of section 7 of `docs/design.md`.
5. Tests: unit tests with a Unix socket pair that plays a slow, short, long, closed and bad-header TPM (`need_loopback!` where a bind is needed); the real device and TBS tests are `#[ignore]` and run in `live.yml` (no TPM on a runner is a named skip, as the rule for a live test says). The nightly of Windows builds the `tbs` feature. A plant: the bound of the response (a response of `MAX_RESPONSE + 1` bytes) must fail.
6. The README rows, and the line in `docs/design.md` of the row of T-1217 (the transports).

## Prove

```sh
cargo test -p pod-tpm --features device
cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings
python3 -I scripts/check-probe.py
```

## Done

2026-11-24, this commit. The module `transport` of `crates/pod-tpm` gets three transports behind the features of T-1217: `device` (`Device` on Unix, `Socket` on each system, `Limits`) and `tbs` (`tbs::Tbs` on Windows; the map of the codes of TBS on each system). From `PodUtils/podssh:crates/podssh-ssh/src/tpm/unix.rs` and `other.rs` at `de67da8`: `crates/pod-tpm/SOURCES` moves both from `skip` lines to `file` lines (`unix.rs` blob `8a933b2c` to `transport/device.rs`, `transport/socket.rs` and `transport/bound.rs`; `other.rs` blob `6d8361a8` to `transport/tbs.rs`); `check-sources.py --clone` with podssh's `main`: 15 files, 0 changes.

- `Device::open(path, limits)`: the path of the caller; a path that does not exist is `Unavailable`, a refusal of the system `Permission`, a socket, a regular file or a directory is refused before the open (`Unavailable`; a socket names `Socket`), a FIFO is the stand-in of a test. `O_NONBLOCK`, one write of the whole command, poll(2) of `libc` to the deadline, one read into a buffer of `MAX_RESPONSE + 1` bytes: more than 4096 bytes, less than the header, or a size field that is not the count of the read is `Protocol`. `Device::from_fd(fd, name, limits)` takes a descriptor that a helper opened (it sets `O_NONBLOCK`). From podssh's `Device`: the write loop and `wait`; podssh read 8192 bytes and did not compare the size field.
- `Socket` (`connect_tcp`, `connect_unix`, `from_tcp`, `from_unix`, `with_framing`): one write of the command (swtpm reads a command in one read), then the header or the prefix, whose size is checked (10 to 4096) before a byte more is read or allocated; the end of the connection before the first byte is `Unavailable`, after it `Protocol`. One deadline for each command (`Limits::command`): podssh set a time limit of 30 s on each read, so a response that came a byte at a time had no bound in time. `Framing::Raw` (swtpm's own) and `Framing::Mssim` (the prefix `TPM_SEND_COMMAND`, locality 0 and the size; the size of the response, the response and an acknowledgement that must be 0).
- The swtpm protocol read: stefanberger/swtpm at v0.10.2: `src/swtpm/swtpm_io.c` (`SWTPM_IO_Read`: one read of at least the 10 bytes of a header), `src/swtpm/mainloop.c` (`mainLoop`: the command buffer of `TPM_BUFFER_MAX` and the prefix; with the prefix, the response goes out with its size before it and an acknowledgement of 0 after it), `src/swtpm/tpmlib.c` (`tpmlib_handle_tcg_tpm2_cmd_header`: a command whose tag is `TPM_ST_NO_SESSIONS` or `TPM_ST_SESSIONS` is raw, else a first `u32` of 8 is the prefix), `src/swtpm/tpmlib.h` (`struct tpm2_send_command_prefix`: `cmd`, `locality`, `size`, packed; `TPM2_SEND_COMMAND` 8), `man/man8/swtpm.pod` (`--server type=tcp,port=...` with a persistent connection unless `disconnect`, `--server type=unixio,path=...`, `--ctrl`, `--flags not-need-init,startup-clear`). The control channel and `TPM2_Startup` are the harness's (T-1222).
- `Limits::default()` is 30 s, podssh's `COMMAND_LIMIT`: the time of `TPM2_CreatePrimary` on swtpm is not measured here (no swtpm on this host); T-1222, step 2, measures it and changes the default when it does not fit.
- `tbs`: `TBS_E_*` (the 22 codes of `tbs.h`), `name(code)`, `failure(call, code)`: the words, the name and the number of each code, with its class (`Unavailable` for `TBS_E_TPM_NOT_FOUND`, a service that does not run or is disabled, an error of I/O and a code that the table does not know; `Permission` for `TBS_E_ACCESS_DENIED`; `TempFail` for a service that starts, too many contexts or resources and a cancelled command; `Protocol` for `TBS_E_INSUFFICIENT_BUFFER`). On Windows, `Tbs::open()` (`Tbsi_Context_Create` with `TBS_CONTEXT_PARAMS2`, version two, `includeTpm20`), `Tbsip_Submit_Command` at locality 0 and the normal priority into a buffer of 4096 bytes, `Tbsip_Context_Close` on drop; a `const` assertion checks each code against `windows-sys` (`Win32_Foundation`). The call blocks: the transport does not call `Tbsip_Cancel_Commands` (Approach, step 3). `tbs.dll` is a DLL of the system, imported as `raw-dylib`.
- Differences from the Approach: the module `device` is on each Unix (macOS and the BSDs build it; an open there finds no device: `Unavailable`), and `Socket` is on each system (TCP; a Unix socket on Unix). The test of the device of this host and the test of the TBS of this host are not `#[ignore]`: each skips with its reason when the host has no TPM (no TPM is here: "skipping, this host has no /dev/tpmrm0"). The row of `docs/live-calls.md` stays with T-1222, step 5. After any failure on the way the transport closes its file or connection (not only after a deadline): the bytes that remain are of no command.
- Tests (written first): `tests/socket.rs` (10), `tests/device.rs` (11), `tests/tbs.rs` (4 on each host, and `the_tbs_of_this_host_answers` on Windows), with the stand-in `tests/standin/mod.rs` (it reads each command in one read as swtpm does, checks the prefix of `mssim`, and answers a whole response, raw bytes, nothing or an end); the unit tests of `transport/bound.rs` (2). Against a stub of the API (each call failed with `Internal`), 23 of the 25 tests failed (`a_device_takes_one_write_and_gives_one_read`, `a_closed_device_is_unavailable`, `a_file_that_is_no_device_is_refused`, `a_fifo_gives_back_the_command`, `a_late_device_is_a_timeout_and_is_closed`, `a_missing_device_is_unavailable`, `a_response_of_the_bound_is_read_whole_from_a_device`, `a_response_over_the_bound_of_a_device_is_refused`, `a_short_response_of_a_device_is_a_protocol_failure`, the 10 of `tests/socket.rs` and the 4 of `tests/tbs.rs`); the two that passed skip here (`a_refused_device_is_a_permission_failure`: "skipping, this user opens a file of mode 0 (root)"; `the_tpm_of_this_host_answers`). Then `cargo test -p pod-tpm --all-features`: each test passed; `tests/socket.rs` and `tests/device.rs` passed 30 times in a loop.
- The plant `scripts/plants/tpm-socket-response-over-the-bound.plant` takes the bound of the read of the socket away (the size of the header is taken as it is): `a_response_over_the_bound_is_refused_before_it_is_read` fails with it ("a response over the bound: 4097") and passes without it.
- The static probe `examples/static-probe` turns on `device` and `tbs`: on Unix it opens a device and a socket at a path that does not exist, on another system it connects to a closed port of the loopback, on Windows it opens a TBS context, and elsewhere it says the failure of `TBS_E_TPM_NOT_FOUND`.
- Checks: `cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings` (and with no feature), `cargo test -p pod-tpm --all-features`, `cargo doc -p pod-tpm --no-deps --all-features` with `-D warnings`, `cargo fmt --all --check`, `python3 -I scripts/check-probe.py --no-tree` (65 crates, 0 faults), `cargo clippy -p static-probe -- -D warnings`, `sh scripts/plant-each.sh --apply` (0 stale), `python3 -I scripts/check-size.py` (0 faults), `python3 -I scripts/check-loopback.py`, `python3 -I scripts/check-sources.py --clone` (pod-tpm: 15 files, 0 changes), `python3 -I scripts/codegraph.py new --base main` (0 clones or twins), `codegraph.py dups` (no new finding, after the helper `scratch` of `tests/device.rs` took `pod_testkit::host::socket_dir`), `sh scripts/agent/check-windows.sh` (0 faults: the tests of `tests/socket.rs` on a socket pair are in a module of Unix alone, as the first run gave 6 faults of unused items) and `sh scripts/agent/check-macos.sh` (0 faults).
- For the hand-off: `pod_tpm::transport::{Device, Socket, Framing, Limits}` and `pod_tpm::transport::tbs::{Tbs, failure, name, TBS_E_*}`; the README rows, the features and the adoption map of `unix.rs` and `other.rs`. podssh's `unix::open` becomes `Device::open` or `Socket::connect_unix` (podssh chooses by the kind of its path, as its `find` does now); its `COMMAND_LIMIT` is `Limits::default().command`; its `other.rs` becomes `tbs::Tbs::open()` on Windows. podssh keeps `Place`, `find`, `find_in`, `PODSSH_TPM_DEVICE` and the test `a_host_with_no_tpm_says_so` (the probe names its variable); the crate's `a_missing_device_is_unavailable` and `a_file_that_is_no_device_is_refused` cover the open. The patch adoption/podssh/pod-tpm.patch waits for T-1222.

# T-1222: `pod-tpm`: a TPM in software (feature `soft`) and a CI lane against swtpm and the reference simulator, with the key of PCR 7 as the proof (PodUtils/podssh#351)

**Source:** PodUtils/podssh#351 (COORD-141 of podssh), part 6 of 6, from soft.rs of podssh's module and its tests "against swtpm (libtpms)"; PodUtils/podssh#353 (the answer on the key). Call C931.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The issue says: against swtpm a key sealed to PCR 7 verifies with OpenSSH's `ssh-keygen -Y check-novalidate`; a copy of the key on a second TPM does not load; after a `PCR_Extend` the key is refused. These three results are the proof of the crate. The unit tests of podssh run against `soft.rs`, "a TPM in software", which is not a real TPM: it needs a second oracle.

## Premise

- Read: swtpm (stefanberger/swtpm) at v0.10.2 (2026-08-19) and libtpms v0.10.2 (2026-01-02) publish a source tarball with a signature and no binary. So a pinned static binary with its SHA-256, as T-623 pinned SeaweedFS (`scripts/ci/fetch-tool.sh`), does not exist. The precedent for a C server of a test is an image pinned to a digest (`images/mosquitto/Dockerfile`, `scripts/ci/mosquitto-tests.sh`).
- Read: the reference implementation, `microsoft/ms-tpm-20-ref` (its code is under the BSD licence of TCG, informative; GitHub reports no SPDX id; last push 2025-03-11). Its simulator speaks over TCP: the header TpmTcpProtocol.h defines `TPM_SIGNAL_POWER_ON` (1), `TPM_SIGNAL_NV_ON` (11), `TPM_SEND_COMMAND` (8), `TPM_SESSION_END` (20) and `TPM_STOP` (21); each call is acknowledged with a `uint32` 0. The ports are not read here.
- Not read: soft.rs. Not measured: a build of swtpm in a CI image (time, size), and whether a runner has `swtpm` in its packages.
- Static rule: swtpm and libtpms are C programs that run in the test. They are not linked into a crate, so no binary of a consumer holds them (call C927). `pod-tpm` stays free of C.

## Approach

1. Feature `soft`: a TPM in software, from podssh's `soft.rs`, as a `Transport` for the unit tests of a consumer (as `pod-wg`'s `standin`). It implements the fourteen commands of T-1217 and the policies of PCR and of PolicyAuthorize, with a seed for its keys, and it refuses what it does not know with the TPM's own response code. The doc says that it is a model and not a TPM. Each response holds each field that part 3 gives the command: the readers of T-1217 refuse a short response, (podssh's `soft.rs` gives no parameter for `TPM2_CreatePrimary`).
2. A file images/swtpm/Dockerfile: build swtpm and libtpms from the two source tarballs, each pinned by tag and SHA-256 and the tag's signature checked, `FROM` an image pinned to a digest; or take the package of that base image if it pins a version and a digest of the package. Choose after a measurement and write the choice in the Done. A script scripts/ci/tpm-tests.sh starts swtpm on a Unix socket in a state directory under a temporary directory (the control channel: init and power on), runs the tests with `POD_TPM_TEST_SWTPM=required`, and fails when a test skipped. The second simulator, `ms-tpm-20-ref`, runs in the same script for the commands of T-1217 to catch an error that is common to libtpms and to the code of this crate (a build from a pinned commit; add it only if the measurement shows a build under 10 minutes, else keep it in `live.yml`). The tests reach swtpm through `transport::Socket` of T-1221 (`Framing::Raw`), and the simulator through `Framing::Mssim`. Measure the time of `TPM2_CreatePrimary` on swtpm and write it in the Done; when it shows that the default of `transport::Limits` (30 s, podssh's value, not measured by T-1221) does not fit, change it.
3. The tests, against swtpm: the key sealed to PCR 7 signs, and the signature verifies with the `p256` crate of the workspace (the OpenSSH check is podssh's test, as it needs its `sshsig`); a copy of the key file on a second swtpm state does not load (a class `Policy` or `Protocol` failure that names the code of the TPM); after `PCR_Extend` of PCR 7 the key is refused and a fresh session shows another `PolicyGetDigest`; a key under a policy key (PolicyAuthorize) loads and signs after `PCR_Extend` when the policy key signed the new state, and is refused when only the old state is signed (class `Policy`, "no signed policy for this boot state"); the signature of the policy key is made in the test with the `p256` crate; no command creates a key of Ed25519 (the template has none); each flow of T-1220 leaves no transient handle (`GetCapability` of the handles before and after); the digest of T-1218 equals the `PolicyGetDigest` of the TPM; a key file that the crate wrote loads in `tpm2-openssl` or in `go-tpm-keyfiles` where the CI image can have one (a named skip else).
4. Fuzz targets (feature `fuzzing`): the response reader and the key file reader. A plant for each bound of T-1217 and T-1219.
5. The file `docs/live-calls.md` gets the row for the tests of a real TPM and of TBS (T-1221).

## Prove

```sh
cargo test -p pod-tpm --all-features
sh scripts/ci/tpm-tests.sh
cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings
```

## Done

2026-11-24, this commit (calls C927, C931 and C151). The module `soft` of `crates/pod-tpm` (feature `soft`: `soft.rs`, `soft/object.rs`, `soft/session.rs`), the proof of the crate against three TPMs (`tests/common/proof.rs`, `tests/soft.rs`, `tests/swtpm.rs`, `tests/mssim.rs`, the harness `tests/sim/mod.rs`), the lane `scripts/ci/swtpm.sh` and `scripts/ci/tpm-tests.sh` (a step of the job `test` of `ci.yml`), and the trial adoption/podssh/pod-tpm.patch, `.run` and `.commit`. `p256` of the workspace is the one new dependency of the crate (optional, feature `soft`; a dev-dependency too); no new crate in the lock.

- `soft::SoftTpm` (`new(seed)`, `extend`, `persist`, `pcr`, `loaded`, `commands`): a model, not a TPM, as a `Transport`. It reads the frame (`TPM_RC_COMMAND_SIZE`, `TPM_RC_COMMAND_CODE`, `TPM_RC_AUTH_MISSING`, `TPM_RC_AUTH_CONTEXT`, `TPM_RC_SIZE` for a byte after the parameters, `TPM_RC_REFERENCE_H0` and `TPM_RC_HANDLE` for a handle that is not there), the authorization area (the empty password; a key with no `userWithAuth` gives `TPM_RC_AUTH_UNAVAILABLE`; a policy session whose digest is not the key's `authPolicy` gives `TPM_RC_POLICY_FAIL` of session 1), and answers the fourteen commands with each field of part 3: `TPM2_CreatePrimary` gives the public area with its point, the creation data, its hash, the creation ticket and the name; `TPM2_Create` the private part, the public area and the three fields of the creation; each response of a command with sessions gives one answer of each session. Its keys of ECDSA P-256 come from the seed (the same seed is the same TPM, so a consumer can keep a key file as a vector); a private part carries a check keyed by the secret of its parent (`TPM_RC_INTEGRITY` in another TPM); the digests of PolicyPCR and of PolicyAuthorize are computed from the bytes of the command, by part 3 (23.7, 23.16), not by `policy`, so the model checks the crate; `TPM2_VerifySignature` checks ECDSA by `p256` and gives a ticket keyed by the seed (a NULL ticket for the NULL hierarchy); `TPM2_PolicyAuthorize` outside a trial refuses another digest (`TPM_RC_VALUE` of parameter 1) and a ticket that it did not make (`TPM_RC_VALUE` of parameter 4); one bank (SHA-256), three transient objects and three sessions (`TPM_RC_OBJECT_MEMORY`, `TPM_RC_SESSION_MEMORY`). No NV, no HMAC session, no salt, no lockout.
- From podssh: `soft.rs` at `de67da8`. `crates/pod-tpm/SOURCES` moves it from a `skip` line to a `file` line (blob `bd7bb566`, to `src/soft.rs`, `src/soft/object.rs` and `src/soft/session.rs`); `python3 -I scripts/check-sources.py --clone ...`: 16 files of podssh and 1 of go-tpm-keyfiles, 0 changes. Differences from podssh's: the response of each command is whole (podssh's gave no parameter for `TPM2_CreatePrimary` and no creation data or ticket for `TPM2_Create`); `p256` signs the digest itself, so no list of the messages of a test and no aws-lc-rs (C); a seed of the caller in place of a random one; the refusals and the limits of a TPM; the digests from the bytes of the command, not from the crate's functions. podssh's tests that waited for it keep their names: `a_signer_that_ignores_the_policy_is_refused` and `a_ticket_of_nothing_is_refused_outside_a_trial`.
- The proof (`tests/common/proof.rs`), the same checks against each TPM, each check a line that starts with the name of the TPM: a key sealed to PCR 7 signs and `p256` verifies the signature (and refuses it for other data); the trial digest of the TPM equals `Policy::digest` for PolicyPCR and for PolicyAuthorize (the vectors of T-1218 against a TPM); after `TPM2_PCR_Extend` of PCR 7 the key is refused with the class `Policy` ("the PCRs sha256:7 hold other values"), and a new trial reaches another digest; a key under a policy key signs in the signed boot state, is refused after `TPM2_PCR_Extend` ("no signed policy for this boot state"), and signs again after a signed policy of the new state, which the test signs off the TPM with `p256`; a copy of the key file does not load in a second TPM ("this TPM cannot load the key", class `Policy`); the password session on the key is `TPM_RC_AUTH_UNAVAILABLE`; the ticket of nothing outside a trial is `TPM_RC_VALUE` of parameter 4; a policy of other PCRs is refused before `TPM2_Sign`; no transient object and no session stays (`TPM2_GetCapability` of the handles of `0x80`, `0x02` and `0x03`); the capabilities name the TPM. The template of the key has no Ed25519 (`EccPublic::read` of each key that a TPM made: ECC P-256).
- The lane. swtpm and libtpms publish no binary and no image (T-1222, Premise; no image on GHCR for `ms-tpm-20-ref` either: forge.web.pkgforge.dev, `ghcr/microsoft/ms-tpm-20-ref`: "GHCR holds no repository"). The choice: the packages of the runner's own system, Ubuntu 24.04, pinned by version and SHA-256 (`scripts/ci/swtpm.sh`: `swtpm` 0.7.3-0ubuntu5, SHA-256 `00f017ff...`, and `libtpms0` 0.9.3-0ubuntu4, SHA-256 `8095fd5f...`, the versions of the release of noble, which stay in its index where a version of noble-updates can go; `apt-get download`, `sha256sum -c`, `apt-get install` of the two files), not a Dockerfile that builds swtpm: no precedent builds an image, and the packages need no daemon of docker. A consumer can call `scripts/ci/swtpm.sh` (podssh, for its check with OpenSSH). The simulator of the reference: `microsoft/ms-tpm-20-ref` at `ee21db0a` (the commit of its tag v1.83r1), fetched by its commit and checked, its `TcpServer.c` changed to bind 127.0.0.1 (its source binds each address; the script fails when the change does not apply, and `pod_testkit::listener::start` takes a listener of 127.0.0.1 alone), built with autotools: 17 s here (the Approach takes it under 10 minutes), 11 s in the second run. `scripts/ci/tpm-tests.sh` runs `tests/swtpm.rs`, `tests/mssim.rs` and `tests/soft.rs` with `POD_TPM_TEST_SWTPM=required` and `POD_TPM_TEST_MSSIM=required` (a skip fails), and fails when the run does not say each line of the proof for each TPM. Each test starts its own TPM, with a state of its own: swtpm on a Unix socket of the test (`--flags not-need-init,startup-clear`, so no control channel), the simulator on a free port of 127.0.0.1 (`TPM_SIGNAL_POWER_ON`, `TPM_SIGNAL_NV_ON` and `TPM2_Startup` by the harness); `transport::Socket` with `Framing::Raw` and `Framing::Mssim`. A host with neither skips each test with its reason ("skipping, this host has no swtpm ..."). The whole script ran here, on Ubuntu 24.04 (the packages installed from the pins): each line for each TPM; 7, 7 and 10 tests passed.
- The measure: `TPM2_CreatePrimary` of the storage primary H-2 (P-256) took 2.584 ms and 0.288 ms on swtpm 0.7.3 and 43.969 ms and 43.984 ms on the simulator of the reference, in the limit of 30 s of `Limits::default`: it fits, and the default stays (the test `the_storage_primary_fits_the_time_limit` asks for a tenth of the limit, and the run prints the time). The value of a TPM of hardware is not measured (no runner has one).
- `docs/live-calls.md`: the row L59, infrastructure (the two packages and the fetch of the source of the simulator). The tests of the swtpm and of the simulator reach no other host: each TPM runs on a Unix socket of the test or on 127.0.0.1 (call C151). The device test and the TBS test of T-1221 reach no host either: each skips with its reason where the host has no TPM, so they need no row.
- The trial of the adoption, adoption/podssh/pod-tpm.patch at podssh's main `3001570a` (`pod-tpm.commit`): the module `tpm` of podssh's `podssh-ssh` becomes `mod.rs` (the same functions over `pod_tpm::flow`: `probe`, `make`, `make_with`, `add_policy`, `signed_pcrs`, `takes_signed_policies`, `sign_blob`, `sign_on`, `sign_with`, `check`, `public_key`, `is_key_file`, `read_key_file`, `testing`; `Pcrs` is `PcrSelection`, `KeyFile` and `AuthPolicy` are the crate's), `unix.rs` (`Place`, `find`, `find_in` and `PODSSH_TPM_DEVICE` stay; the open is `Device::open` or `Socket::connect_unix` with `Limits::default`), `other.rs` (the TBS of Windows), `ssh.rs` (the SSH forms of the public key and of the signature), `policy_key.rs` (the Ed25519 refusal and the `p256` signature of `PolicyKey`), `signer.rs` (unchanged) and `tests.rs` (`a_host_with_no_tpm_says_so`, the Ed25519 part of `a_policy_key_must_be_p256_and_the_key_must_take_signed_policies`, and the glue against the TPM in software); twelve files and their tests leave podssh; each podcrates tag moves to v0.84.0; `keygen_tpm.rs` follows (`to_string`, `auth_policy`, a `to_pem` that can fail); the tests of podssh against swtpm follow the words of the crate ("the PCRs sha256:7 hold other values", "no signed policy for this boot state"). The trial built here against this tree (each podcrates manifest pointed to it, as `scripts/adoption.sh` does): `cargo test -p podssh-ssh --lib tpm` (4 passed), `cargo test -p podssh-ssh --test tpm_key -- --ignored` against swtpm (2 passed), `cargo test -p podssh-cli --test keygen_tpm` (5 passed) and its ignored test against swtpm (1 passed), `cargo test -p podssh-cli --lib keygen_tpm` (1 passed), clippy of podssh-ssh and podssh-cli with `-D warnings`, `cargo fmt --check`, `podssh-todo check` ("the record agrees", after the citations of its T-839 name `pod-tpm`), podssh's `check-repo.py`, `cargo build`, `check-consumer-toolchains.py` (0 below 1.99) and `check-consumer-tests.py` (17 targets): each passed. Not run here: cargo-deny (not on this host), the build for musl with zig and podssh's static check of it, and the login to OpenSSH's sshd (`a_sealed_key_logs_in_to_openssh_and_again_after_a_signed_policy`, which needs sshd): the job `adoption` must show the first two.
- Tests (written first): `tests/soft.rs` (10), `tests/swtpm.rs` (7) and `tests/mssim.rs` (7). Against a stub of `SoftTpm` that answers each command with its handles and no parameter, as podssh's `soft.rs` answers `TPM2_CreatePrimary`, the 10 tests of `tests/soft.rs` failed, each at a strict reader of the crate or at a check of the model: `called Result::unwrap() on an Err value: Malformed("1 bytes were due and 0 are left")` (the PCRs and the capabilities), `Malformed("4 bytes were due and 0 are left")` (`TPM2_CreatePrimary` and `TPM2_Create`), `Malformed("2 bytes were due and 0 are left")` (a trial digest), `left: 32769` (the tag of a response with sessions) and `not a refusal of the TPM: Ok(Reply { handles: [], params: [] })`. Then `cargo test -p pod-tpm --all-features`: each test passed (with swtpm on this host, `tests/swtpm.rs` ran; `tests/mssim.rs` skipped with its reason).
- The plant `scripts/plants/tpm-soft-primary-without-its-name.plant` takes the name, the last field, out of the response of `TPM2_CreatePrimary` of the model: `a_sealed_key_signs_while_the_boot_state_is_the_recorded_one` fails with it (`called Result::unwrap() on an Err value: Malformed("2 bytes were due and 0 are left")`, at the read of the name in `Primary::read`) and passes without it.
- Checks: `cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings` (and with no feature), `cargo test -p pod-tpm --all-features` (each test passed; `tests/soft.rs` 10, `tests/swtpm.rs` 7 against swtpm, `tests/mssim.rs` 7 skipped with their reason), `cargo doc -p pod-tpm --no-deps --all-features` with `RUSTDOCFLAGS="-D warnings"`, `cargo fmt --all --check`, `cargo clippy -p static-probe -- -D warnings`, `python3 -I scripts/check-probe.py --no-tree` (66 crates, 0 faults; `soft` in ALLOWED, as `s3-standin` is), `python3 scripts/check-workflows.py` (20 files, 0 faults), `sh scripts/plant-each.sh --apply` (0 stale), `python3 -I scripts/check-size.py`, `check-loopback.py`, `check-history.py`, `check-design-paths.py`, `python3 -I scripts/codegraph.py new --base main` (0 clones or twins), `codegraph.py dups` (no new finding), `sh scripts/agent/check-windows.sh` (0 faults; `tests/swtpm.rs`, `tests/mssim.rs` and `tests/sim/mod.rs` are of Unix alone), `sh scripts/ci/tpm-tests.sh` (as above).
- New entries: T-1339 (the fuzz targets of the readers and a plant for each bound: the Approach, step 4) and T-1340 (a key file of the crate in tpm2-openssl and in go-tpm-keyfiles against swtpm: the Approach, step 3, the last item).
- For the hand-off: `pod_tpm::soft::SoftTpm` (feature `soft`, for `[dev-dependencies]`), `scripts/ci/swtpm.sh` for a consumer's test against swtpm, and the adoption map of `soft.rs` and of the tests in the README. podssh takes `pod-tpm` at the next tag by the adoption map and adoption/podssh/pod-tpm.patch: its module keeps `Place`, `find`, `find_in`, `PODSSH_TPM_DEVICE`, the SSH form of the signature, the Ed25519 refusal of `PolicyKey` and the signer; its `soft.rs` and its codec leave.

# T-1339: `pod-tpm`: the fuzz targets of the response reader and of the key file reader, and a plant for each bound of T-1217 and T-1219

**Source:** T-1222, Approach, step 4 (PodUtils/podssh#351, COORD-141 of podssh); the Done sections of T-1217 and T-1219 name these fuzz targets as the work of T-1222.
**Category:** chore
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The response of a TPM and a key file `TSS2 PRIVATE KEY` are untrusted input: a TPM is a device that a person or a VM controls, and a key file is on a disk that other users can change. The tests of T-1217 and T-1219 change each byte of some good inputs, but no fuzz target runs the readers, and each bound has no plant of its own: the plants of the crate are the bound of the frame (T-1217), the trailing bytes of a key file (T-1219), the guard of the policy key (T-1220) and the bound of the socket (T-1221). T-1222 made the TPM in software and the lane against swtpm; it did not make the fuzz targets.

## Premise

- Read: `fuzz/fuzz_targets/` (one file for each target, the feature `fuzzing` of each crate that has one, `fuzz/seeds/`), and the ALLOWED rows of `scripts/check-probe.py` for a feature `fuzzing`.
- Read: the bounds of the readers: `wire::response` (10 to `MAX_RESPONSE`, the size field), `In::sized_max`, `In::count`, `PcrSelection::read` (16 banks, 4 octets), `PcrValues::read` (8 values), `Capability::read`, `EccPublic::read`, `KeyFile::from_der` and `from_pem` (`MAX_DER`, `MAX_PEM`, `MAX_PART`, `MAX_STATEMENTS`, `MAX_AUTH_POLICIES`, `MAX_BODY`, `MAX_TEXT`).
- Not measured: the time of a run of each target in `fuzz.yml`.

## Approach

1. A feature `fuzzing` of `pod-tpm` (no code of its own when the readers are public; else the entry points of the targets), and its ALLOWED row of `scripts/check-probe.py`.
2. Two targets: `tpm_response` (the frame, then the reader of each of the fourteen commands on the parameters) and `tpm_keyfile` (`KeyFile::read` of the bytes, and `from_pem` of the text). A file that reads must write back to the same bytes (DER) and read again to the same value. Seeds: the responses of the TPM in software of T-1222 and the vectors of `tests/testdata/`.
3. A plant for each bound above that no plant holds now, each caught by a test of `tests/frame.rs`, `tests/policy.rs`, `tests/commands.rs` or `tests/keyfile_bounds.rs` (`scripts/plants/`).

## Prove

```sh
cargo test -p pod-tpm --all-features
sh scripts/plant-each.sh --apply
python3 -I scripts/check-probe.py --no-tree
```

## Done

2026-11-25, this commit. Two fuzz targets and 16 plants.

- The targets, in `fuzz/src/targets/tpm.rs`, each with its binary in
  `fuzz/Cargo.toml` and `fuzz/fuzz_targets/`, a row in `fuzz/README.md`
  and an item of `TARGETS`. `scripts/fuzz.sh` and `fuzz.yml` take each
  target from `cargo fuzz list`: no list to change. `tpm_response`: the
  first byte picks one of the fourteen commands, `Reply::read` reads the
  frame, then each reader of `cmd` and `EccPublic::read` run on the
  parameters. A frame that reads has 10 to `MAX_RESPONSE` bytes and the
  handles of its command, a refusal of the TPM is one line, each value is
  in its bound of part 2, and a selection and a signature write back to
  the same value. `tpm_keyfile`: `KeyFile::read` of the bytes and
  `from_pem` of the text. Each size and each count of a file that reads is
  in its bound, its DER and its PEM text read back to the same file and
  write the same DER again, and the input DER is the DER of the writer,
  except for the old OID of openssl_tpm2_engine and an explicit BOOLEAN
  that is not 0xFF, which the reader takes (the draft, section 6).
- No feature `fuzzing` of `pod-tpm`: each reader is public, so the feature
  has no code, and no row of `scripts/check-probe.py` is necessary.
- The seeds (`fuzz/src/tpm_seeds.rs`, the form of `src/arq_seeds.rs`): 17
  responses of `soft::SoftTpm` to the sequences of `flow` (one of each of
  the fourteen commands, a refusal, the lists of algorithms and of
  handles), and 4 key files (PCR 7 in DER, a signed policy in PEM, the
  vectors of go-tpm-keyfiles and of openssl_tpm2_engine of
  `crates/pod-tpm/tests/testdata/`). The test
  `tpm_seeds::the_seeds_of_the_tpm_targets_are_the_responses_of_the_tpm_in_software`
  holds the seeds to the writer; a dev-dependency of `pod-tpm` with
  `soft` and of `p256` writes them, and `fuzz/Cargo.lock` changes.
- The plants (`scripts/plants/tpm-*.plant`, group `tpm`), each one bound
  away: `tpm-response-size-field-not-checked`,
  `tpm-sized-buffer-over-its-bound`, `tpm-count-over-its-bound`,
  `tpm-count-past-the-bytes`, `tpm-selection-over-16-banks`,
  `tpm-selection-over-4-octets`, `tpm-pcr-values-over-8`,
  `tpm-capability-list-past-the-bytes`,
  `tpm-public-coordinate-over-32-bytes`, `tpm-keyfile-der-over-its-bound`,
  `tpm-keyfile-pem-over-its-bound`, `tpm-keyfile-part-over-its-bound`,
  `tpm-keyfile-statements-over-8`, `tpm-keyfile-signed-policies-over-8`,
  `tpm-keyfile-body-over-its-bound` and `tpm-keyfile-text-over-its-bound`.
  New test `a_list_or_a_coordinate_past_its_bound_is_refused` in
  `crates/pod-tpm/tests/commands.rs` (nine PCR values, each list of
  `TPM2_GetCapability` with one item less than its count, a coordinate of
  33 bytes); `an_oversize_field_is_refused` of
  `crates/pod-tpm/tests/keyfile_bounds.rs` also reads a body of 1025 bytes
  and nine signed policies. The bound of 10 bytes of a frame has no plant:
  the reads of the header fail on a shorter frame, with no check of its
  own. The bound of each list of `Capability::read` (`MAX_RESPONSE / 6`)
  is under the bound of the frame, so its plant takes the size of an item.

Results: `cargo test -p pod-tpm --all-features`: 103 passed (7 in
`tests/commands.rs`, 7 in `tests/keyfile_bounds.rs`; the tests of swtpm
and of the simulator skip on this host). `cargo test --manifest-path
fuzz/Cargo.toml --lib`: 16 passed, 6 ignored, in 5.0 s. `cargo clippy
--manifest-path fuzz/Cargo.toml --all-targets -- -D warnings` and `cargo
check --manifest-path fuzz/Cargo.toml --bins`: clean. `sh scripts/fuzz.sh
60 tpm_response tpm_keyfile` (nightly-2026-11-18, cargo-fuzz of the
script, AddressSanitizer): `tpm_response` 6163412 runs and
`tpm_keyfile` 2029583 runs in 61 s each, no crash. `sh
scripts/plant-each.sh` of the 16 new plants: 16 caught, 0 missed or stale,
in 155 s. `sh scripts/plant-each.sh --apply`: 0 stale. Not measured: the
time of the two targets in `fuzz.yml`.

# T-1340: `pod-tpm`: a key file that the crate writes loads and signs in tpm2-openssl and in go-tpm-keyfiles against swtpm

**Source:** T-1222, Approach, step 3, the last item (PodUtils/podssh#351, COORD-141 of podssh: the key file "as openssl_tpm2_engine and go-tpm-keyfiles write it"); the Done sections of T-1219 and T-1222.
**Category:** measurement
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The key file `TSS2 PRIVATE KEY` is the format that other tools read, so a key file of one tool loads in another. T-1219 reads the files of go-tpm-keyfiles back to the same bytes, but no tool of another party loaded a file that this crate wrote. T-1222 made the lane against swtpm (`scripts/ci/swtpm.sh`, `scripts/ci/tpm-tests.sh`), where such a check can run, and did not run one.

## Premise

- Read: T-1219, Premise: tpm2-tss-engine's template has no `policy` field, so a file with a policy may not load in that engine (not measured); `tpm2-software/tpm2-openssl:docs/keys.md` says that its provider reads and writes the same PEM.
- Not read: whether tpm2-openssl runs the `policy` of a key file (PolicyPCR, PolicyAuthorize with `authPolicy`), and the package of tpm2-openssl and of the TCTI of swtpm (`libtss2-tcti-swtpm0`) of Ubuntu 24.04, with their versions. Not read: whether go-tpm-keyfiles (`foxboron/go-tpm-keyfiles`, MIT) signs with a key under a policy, and with which Go.
- Not measured: either tool against swtpm.

## Approach

1. Read the two tools for the policies that they run; write which of the keys of the crate (PolicyPCR, signed policies) each one can load.
2. In `scripts/ci/tpm-tests.sh` (or a script beside it): a key file that a test of `pod-tpm` writes for swtpm loads and signs in tpm2-openssl (`openssl pkeyutl -provider tpm2` with the TCTI of swtpm on the socket of the test) and in a small Go program of go-tpm-keyfiles at a pinned commit; `p256` verifies each signature. A tool that cannot run a policy of the crate is a named skip with its reason, and the record says it.
3. Each package and each source pinned by version and SHA-256 or by commit, as `scripts/ci/swtpm.sh` pins swtpm; a row of `docs/live-calls.md` for each download.

## Prove

```sh
sh scripts/ci/tpm-tests.sh
python3 scripts/check-workflows.py
```

## Done

2026-12-02, commit 50061cc (call C1070). Step 1, read: tpm2-openssl 1.2.0 (and its `master` at `b3da8eb`) has no field of a policy in its `TSSPRIVKEY` and signs with a password session alone, so it loads no key of the crate from a file with a policy and signs with none; go-tpm-keyfiles at `8c9c2d10` reads `policy` and `authPolicy` and loads each key, and its signer runs no policy (a password or an HMAC session). openssl_tpm2_engine writes the body of `TPM2_PolicyPCR` as the selection, then the digest, and runs it with the digest first; the crate writes the same layout.
Step 2: `crates/pod-tpm/tests/keyfile_tools.rs` against swtpm (the harness opens the control channel `SOCKET.ctrl` that the swtpm TCTI asks for). `a_key_file_of_the_crate_signs_in_go_tpm_keyfiles`: the Go program `tests/gokeyfile` (`keyfile.Decode`, `keyfile.LoadKey`, the statements of the file in a policy session of go-tpm, `TPM2_Sign`) signs with a key sealed to PCR 7 and `p256` verifies it; after `TPM2_PCR_Extend` the statement is refused (`TPM_RC_VALUE` of parameter 1); a key under signed policies reads, and the program does not run `TPM2_PolicyAuthorize` (exit 3, a named line). `key_files_of_the_crate_and_of_tpm2_openssl_cross`: tpm2-openssl does not read a file of the crate with a policy ("Could not read key"); with the policy left out of the file it loads the key and gives the crate's point, and the TPM refuses its password (`TPM_RC_AUTH_UNAVAILABLE`); the crate reads and loads a key file of `openssl genpkey -provider tpm2` (`flow::load`, the same primary H-2), and `p256` verifies the signature of tpm2-openssl with `flow::public_point`. `scripts/ci/tpm-tests.sh` runs the target with `POD_TPM_TEST_OPENSSL=required` and `POD_TPM_TEST_KEYFILES=required` and asks for each of its six lines.
Step 3: `tpm2-openssl` 1.2.0-1build2 (SHA-256 `df95517b...`) and `libtss2-tcti-swtpm0t64` 4.0.1-7.1ubuntu5 (SHA-256 `81c02096...`), the versions of the noble release, installed by `tpm-tests.sh` as `swtpm.sh` installs swtpm; the Go program with Go 1.25.0 (`GOTOOLCHAIN`) and the modules of its `go.sum` (`GOFLAGS=-mod=readonly`); the row L59 of `docs/live-calls.md` names them.
Prove: `sh scripts/ci/tpm-tests.sh` on Ubuntu 24.04 x86_64: exit 0, each line (a first run had one failure of `tests/mssim.rs` on a loaded host, T-1920). `python3 scripts/check-workflows.py`: 20 files, 0 faults. `cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings`: clean; `cargo test -p pod-tpm --all-features`: 0 failed. `shellcheck scripts/ci/tpm-tests.sh`, `go vet`, `gofmt -l`: clean. Not run: the step of `ci.yml` on a runner of GitHub (Go on its path, or in `GOROOT_1_NN_X64`, is not measured here). No plant: the lane needs swtpm and the Go program, and a missing line fails it.

# T-1362: `pod-job`: `RealJob` takes the optional fields `ref` and `repo_id` (PodUtils/podrunner#352)

**Source:** PodUtils/podrunner#352 (COORD-130 of podrunner, for PodUtils/podrunner@T-480 and PodUtils/podrunner@T-653)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podrunner asks (PodUtils/podrunner#352) for two optional fields of
`RealJob` (`pod-job`):

* "`ref`: a string, the full ref of the job (`GITHUB_REF` of the runner),
  at most 256 bytes, no control character."
* "`repo_id`: an integer, `GITHUB_REPOSITORY_ID`."

"Each field is optional, so a hook that does not send them stays valid.
`RealJob` has `deny_unknown_fields` in `v0.83.0`, so the hook cannot send
them now." The job-started hook of podrunner sends them for a job of
another run. `serve` compares them with the facts of `keep` before a job
of another run keeps a `rw` cache. Until then, a job of another run never
keeps a `rw` cache and ends with `cache-mismatch`. "The schema of
`RealJob` and its example change. No other field changes. Please tag a
release with them."

## Premise

- Read: PodUtils/podrunner#352; `crates/pod-job/src/source/event.rs`
  (`RealJob` has `#[serde(deny_unknown_fields)]`, and its optional fields
  have `default` and `skip_serializing_if`); `crates/pod-job/src/schemas.rs`
  (the schema `source-request.v1` comes from `Request`, and each example
  gets the verdict of the types and of the schema);
  `crates/pod-job/tests/examples/source-request/valid-assigned.json`.
- The constructors of `RealJob` in this repository: the tests of
  `pod-job` and `pod-testkit` (`crates/pod-testkit/src/githome/offer.rs`,
  `crates/pod-testkit/tests/githome.rs`).
- Not measured: the hook and `serve` of podrunner.

## Approach

Two optional fields of `RealJob`: `git_ref: Option<String>` (the wire name
is `ref`, a keyword of Rust) and `repo_id: Option<u64>`, absent on the wire
when `None`. A `ref` over `REF_MAX` (256) bytes or with a control character
(Unicode class Cc) is refused when read, with a text that holds no byte of
the ref (`ref_fault`). The schema: `maxLength` 256 and a pattern with no
control character; a row `added` for each field in `schemas/CHANGES.md`.
The valid example `assigned` takes both fields; two invalid examples.

## Prove

```sh
cargo test -p pod-job --all-features
cargo test -p pod-testkit --all-features
python3 -I scripts/check-schemas.py
```

## Done

2026-11-25, this commit. `pod_job::source::RealJob` has the fields
`git_ref: Option<String>` (the wire name `ref`) and `repo_id: Option<u64>`;
each is absent on the wire when `None`, so a hook that sends no one of them
stays valid. `pod_job::source::{REF_MAX, ref_fault}`: a `ref` over 256 bytes
or with a control character (Unicode class Cc) is `bad-request`, with a
text that holds no byte of the ref. `schemas/source-request.v1.schema.json`
written again (`ref`: `maxLength` 256 and a pattern with no control
character; `repo_id`: an integer of 0 or more); the id stays `v1`, with two
rows `added` in `schemas/CHANGES.md`. The example
`crates/pod-job/tests/examples/source-request/valid-assigned.json` takes both fields (`refs/pull/12/merge`,
1296269); new examples
`crates/pod-job/tests/examples/source-request/invalid-assigned-ref-control.json`
and `crates/pod-job/tests/examples/source-request/invalid-assigned-ref-long.json`
(the types and the schema refuse each). The schema counts characters, not
bytes: it takes a `ref` of at most 256 characters and more than
256 bytes, which the type refuses. Tests: `source::tests::ref_and_repo_id_are_optional`
(absent, `null`, present, round trip),
`source::tests::a_bad_ref_is_a_bad_request` (256 bytes pass; 267 bytes, a
line feed and U+009B are refused), and the round trip of `assigned` with
`refs/heads/main` and 1296269. `cargo test -p pod-job --all-features`: lib
28 passed (the examples: 43 valid and 50 invalid, each with the verdict of
the types and of the schema);
`cargo test -p pod-testkit --all-features`: 38 passed, 2 ignored;
`python3 -I scripts/check-schemas.py`: 13 schemas agree. podrunner adds
`git_ref: None, repo_id: None` to each struct literal of `RealJob`.
Plant `job-t1362-ref-unchecked` added (the reader takes each `ref`).

# T-1370: `pod-job`: warm and cold units in `run-report.v1` and `status.v1` (PodUtils/podrunner#353)

**Source:** PodUtils/podrunner#353 (COORD-131 of podrunner, for PodUtils/podrunner@T-487 and PodUtils/podrunner@T-657; G-25 and G-11 of githome)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

podrunner keeps warm units: "a unit that boots before a job and waits,
fresh, for one claim. githome reads the start of a warm and of a cold unit
in the run report (G-25)." podrunner asks (PodUtils/podrunner#353) for
these optional fields of `pod-job`, each with
`skip_serializing_if = "Option::is_none"`:

* "`UnitFields.start: Option<UnitStart>`, with `UnitStart = cold | warm`
  (kebab-case)."
* "`UnitFields.warm_s: Option<u64>`: the whole seconds, rounded up, that
  the unit waited warm before its claim."
* "`UnitFields.boot_s: Option<u64>`: the seconds from the start of the
  unit to the ready mark of its script."
* "Let `unknown_reasons` name `boot_s` and `warm_s`."
* "`KindStatus.warm: Option<WarmStatus>`, with `target: u32`,
  `booting: u32`, `ready: u32` and `paused_reason: Option<String>`."
* "`Status.warm_units: u32`, default 0."

"No other field changes. Please tag a release with them. podrunner takes
the next tag."

## Premise

- Read: PodUtils/podrunner#353; `crates/pod-job/src/report.rs`
  (`UnitFields` and `RunReport` have `deny_unknown_fields`;
  `RunReport::check` takes a key of `unknown_reasons` only for a measured
  field that is `unknown` or an absent time of `TIMES`);
  `crates/pod-job/src/status.rs`; `crates/pod-job/src/json_schema.rs`
  (`run_report_rules` writes the same rule into the schema).
- The constructors of `UnitFields`, `KindStatus` and `Status` in this
  repository: the tests of `pod-job` only (no other crate builds them).
- Not measured: the engine of podrunner and the reader of githome.

## Approach

`UnitFields` takes `start: Option<UnitStart>` (`cold`, `warm`),
`warm_s: Option<u64>` and `boot_s: Option<u64>`, each absent on the wire
when `None`. A new list `UNIT_TIMES` (`boot_s`, `warm_s`): a key of
`unknown_reasons` that names one passes when the time of the unit is
absent or `null`, or when the report has no unit; the schema has the same
rule. `KindStatus` takes `warm: Option<WarmStatus>`; `WarmStatus` has
`target`, `booting`, `ready` and `paused_reason` (absent when `None`).
`Status` takes `warm_units: u32` (default 0). The schemas keep their ids,
with rows `added` in `schemas/CHANGES.md`. The ask states no rule between
`start` and `warm_s` and no bound of `WarmStatus`, so the types add none.

## Prove

```sh
cargo test -p pod-job --all-features
python3 -I scripts/check-schemas.py
```

## Done

2026-11-25, this commit. `pod_job::UnitFields` has `start:
Option<UnitStart>` (`pod_job::UnitStart`: `cold`, `warm`), `warm_s:
Option<u64>` and `boot_s: Option<u64>`. `pod_job::report::UNIT_TIMES`
(`boot_s`, `warm_s`): `RunReport::check` takes a key of `unknown_reasons`
that names one when the time of the unit is absent or `null`, or when the
report has no unit; `run_report_rules` writes the same rule into the
schema. `pod_job::KindStatus` has `warm: Option<WarmStatus>`
(`pod_job::WarmStatus`: `target`, `booting`, `ready` as `u32`,
`paused_reason: Option<String>`), and `pod_job::Status` has `warm_units:
u32` (default 0). Each `Option` that is `None` is not on the wire. The
public report does not change. `schemas/run-report.v1.schema.json` and
`schemas/status.v1.schema.json` written again; the ids stay `v1`, with six
rows `added` in `schemas/CHANGES.md`. New examples:
`crates/pod-job/tests/examples/run-report/valid-warm-unit.json` (`warm`,
41, 7), `crates/pod-job/tests/examples/run-report/valid-cold-unit.json`
(`cold`, `boot_s` 9, a reason of `warm_s`),
`crates/pod-job/tests/examples/status/valid-warm.json`, and the invalid
`crates/pod-job/tests/examples/run-report/invalid-unit-start.json`,
`crates/pod-job/tests/examples/run-report/invalid-reason-of-a-present-unit-time.json`
and `crates/pod-job/tests/examples/status/invalid-warm-no-ready.json` (the
types and the schema refuse each). Tests:
`report::tests::the_start_of_a_warm_and_a_cold_unit_reads_and_writes_back_the_same`,
`report::tests::a_unit_with_no_start_writes_no_start_warm_s_or_boot_s`,
`schemas::rules::a_reason_of_a_unit_time_needs_the_time_absent` (6 pass,
2 refused, the types and the schema agree),
`status::tests::the_warm_units_of_a_kind_read_and_write_back_the_same`, and
the defaults in
`status::tests::a_status_with_no_draining_max_units_or_units_reads_with_the_defaults`.
`cargo test -p pod-job --all-features`: lib 32 passed (the examples: 46
valid and 53 invalid); `cargo test -p pod-testkit --all-features`: 38
passed, 2 ignored; clippy of `pod-job` and `pod-testkit` (all targets, all
features, `-D warnings`) clean; `python3 -I scripts/check-schemas.py`: 13
schemas agree. Plant `job-t1370-unit-time-reason` added (the check takes a
reason of a `warm_s` that the unit has); the patches of four plants of
`report.rs`, `json_schema.rs` and `status.rs` made again (`sh
scripts/plant-each.sh --apply`: 0 stale). podrunner adds `start: None,
warm_s: None, boot_s: None` to each struct literal of `UnitFields`,
`warm: None` to each of `KindStatus` and `warm_units: 0` to each of
`Status`.

# T-1372: crates.io: the names `pod-natprobe`, `pod-tpm`, `pod-gzip` and `pod-h2` (GitHub #261)

**Source:** GitHub #261 (the coordinator, 2026-11-25; an ask for the owner's local agent), after T-043 and T-438.
**Category:** release
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

Four crates of podcrates have no name on crates.io: `pod-natprobe` (T-802),
`pod-tpm` (T-1217), `pod-gzip` (T-1196) and `pod-h2` (T-1095, call C934).
Each answered `HTTP 404` on `https://crates.io/api/v1/crates/NAME` on
2026-11-25. Each needs a `0.0.0` placeholder that the owner owns, with the
repository of podcrates and the trusted publisher of `publish.yml`, as the
names of GitHub #1. The ruling "Releases" stays: podcrates publishes nothing
else to crates.io now. `scripts/check-crates-io-names.py` did not read
`pod-h2`: it reads the crate rows of `docs/design.md`, section 4, and the
fork had no row.

## Premise

- Read: GitHub #261; `scripts/check-crates-io-names.py`; `docs/design.md`,
  section 4.
- Measured: `HTTP 404` for each of the four names on 2026-11-25 (#261).

## Approach

The row of `pod-h2` is in `docs/design.md`, section 4, so the script reads
it. The owner's local agent publishes the four placeholders and sets their
trusted publisher (the steps of #261). A session then runs the script and
closes #261 in the record.

## Prove

```sh
python3 -I scripts/check-crates-io-names.py
```

## Start condition

The owner's local agent publishes the four placeholders (GitHub #261 is
closed).

## Done

2026-12-01, this commit. `pod-natprobe`, `pod-tpm`, `pod-gzip`, `pod-h2`,
`pod-converge`, `pod-sysinfo`, `pod-inference`, `pod-gotmpl`, `podos`,
`podswarm`, `podcat`, `podfs`, `podinfo`, `podmask`, `podmesh`, `podshell`,
`podfleet` and `podrun` are reserved on crates.io at `0.0.0` with Trusted
Publishing enabled and listed in `docs/design.md`, section 4.
`python3 -I scripts/check-crates-io-names.py`: 126 names, 0 faults. GitHub
#261 is closed in `TODO/issues.md` and `TODO/github.txt`.

# T-1373: `pod-release`: an opt-in fetch of newer Sigstore roots from TUF at run time

**Source:** the ruling "Sigstore roots" (2026-11-25, Q20); H-07 of `docs/research/hard-problems.md`; T-964.
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

`pod_release::sigstore` trusts only the roots that are compiled in
(`Roots::sigstore()`, source `crates/pod-release/SOURCES`). A new
shard of Rekor v2 needs a release of podcrates before the signing
configuration of Sigstore sends signatures to it, and a consumer that does not
take the new tag refuses the bundle. The owner ruled that a consumer can opt in
to newer roots from TUF at run time: off by default.

## Premise

- Read: the ruling "Sigstore roots"; H-07 of `docs/research/hard-problems.md`,
  "What is not known", item 4; the Done section of T-964.
- Not measured: the size and the form of a TUF fetch of the trusted root of
  Sigstore through `pod_proxy::Client`.

## Approach

The default path of `pod-release` keeps the compiled roots and does no
network. A flag of the caller (a setting of `Roots`, a flag of the command
line of each consumer) or a config value opts in: `pod-release` fetches the
trusted root of Sigstore by TUF through the caller's `pod_proxy::Client`,
checks its signatures against the TUF root that it holds, and uses the
result for that run. A fetch that fails gives one true line and no change of
the roots. Tests: the default path does no network (a stand-in server that
counts requests sees none); the opt-in reads a stand-in TUF repository; a
bad signature is refused.

## Prove

```sh
cargo test -p pod-release --all-features tuf
```

## Start condition

A consumer asks for it, or a new shard of Rekor v2 is announced before a
release of podcrates carries it.

# T-1380: `pod-tpm`: the transport `Tbs` loads `tbs.dll` when the process starts and bounds no command, so podssh keeps its own copy (PodUtils/podssh#357, ask 1)

**Source:** PodUtils/podssh#357 (COORD-147 of podssh, the take of `v0.84.0` at `806e0a4`), ask 1, by a member of the team; T-1221.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The text of the ask: "`pod-tpm`'s `Tbs` (feature `tbs`) imports tbs.dll at the start of the process and bounds no command. podssh's T-839 decided against both, so podssh keeps its own `windows.rs`/`tbs.rs` over `pod-tpm`'s `Transport`: tbs.dll loaded at run time from System32 (`LoadLibraryExW`), each command on a thread of its own for 30 s, then `Tbsip_Cancel_Commands` and 5 s more, a context that takes no more after a timeout, and the probe `Tbsi_GetDeviceInfo` for a TPM 2.0. Asked: those in `pod-tpm`'s transport, so that podssh drops its copy."

A host with a TPM that does not answer, or a TBS service that hangs, holds the caller of `Tbs::submit` for ever. The transports `Device` and `Socket` have a time limit (`Limits::command`, 30 s), and `Tbs` has none.

## Premise

- Read: `crates/pod-tpm/src/transport/tbs.rs` (the doc of `Tbs` says "TBS has no time limit that the caller sets, and this transport does not call `Tbsip_Cancel_Commands`"; `Tbs::open` calls `Tbsi_Context_Create` with a context of version two and the bit `includeTpm20`; a context that TBS refuses for a TPM 2.0 gives `TBS_E_INVALID_CONTEXT_PARAM`, class `Unsupported`); `crates/pod-tpm/src/transport/bound.rs` (`Limits`, `broken`, `late`: the bounds of `Device` and `Socket`); `crates/pod-tpm/Cargo.toml` (the feature `tbs` imports the functions of `windows-sys` by `raw-dylib`).
- Read in podssh at `806e0a4`: `PodUtils/podssh:crates/podssh-ssh/src/tpm/windows.rs` (`LoadLibraryExW` with `LOAD_LIBRARY_SEARCH_SYSTEM32`, then `GetProcAddress` of `Tbsip_Cancel_Commands` and `Tbsi_GetDeviceInfo`) and `PodUtils/podssh:crates/podssh-ssh/src/tpm/tbs.rs` (`bounded`: a thread for each command, a limit, `GRACE` of 5 s, and the context `broken` after a timeout). The ask matches this code.
- Not read: that an import by `raw-dylib` makes `tbs.dll` load at the start of the process (the ask says so; the platform does this for an import table, but no build measured it). Not measured: any Windows host. This host runs Linux, so the code of `Tbs` does not build here, and the tests of `crates/pod-tpm/tests/tbs.rs` run the map of the codes alone.

## Approach

1. Keep the map of the codes (`tbs::failure`) as it is. Load `tbs.dll` at run time with `LoadLibraryExW(LOAD_LIBRARY_SEARCH_SYSTEM32)`, and resolve `Tbsi_Context_Create`, `Tbsip_Submit_Command`, `Tbsip_Cancel_Commands`, `Tbsip_Context_Close` and `Tbsi_GetDeviceInfo` with `GetProcAddress`. A missing DLL or function is the class `Unavailable`. Then the feature `tbs` needs no `raw-dylib` import.
2. Give `Tbs::open` a `Limits` (the type of `Device`). Run each command on a thread of its own for `Limits::command`; past it, call `Tbsip_Cancel_Commands`, wait a grace of 5 s, and mark the transport broken, as `broken` of `bound.rs` does. A command that never ends leaves its thread behind, and the transport says `late`.
3. Add the probe `Tbs::probe()` with `Tbsi_GetDeviceInfo`: no TPM, a TPM 1.2 alone and a TPM 2.0 are three answers.
4. Take the tests of podssh's `tbs.rs` for the bound (a command in time, a late command that the cancel ends, a command that never ends, a thread that fails). The Windows jobs of `nightly.yml` run the tests; read whether they turn on the feature `tbs`, and if they do not, make them do it.

5. `crates/pod-tpm/SOURCES` (T-1382): drop the lines `skip` of `tbs.rs`
   and `windows.rs` when this entry is done, and run
   `scripts/check-sources.py` with a clone of podssh: 0 changes.

## Prove

```sh
cargo test -p pod-tpm --features tbs
cargo clippy -p pod-tpm --all-targets --features tbs -- -D warnings
sh scripts/agent/check-windows.sh
```

The job `test (windows-2025)` of `nightly.yml` runs the new tests of the bound with the feature `tbs`.

## Done

2026-12-02. Commits: see `git log` for T-1380.

- `tbs.dll` loads at the first `Tbs::open` or `Tbs::probe`
  (`LoadLibraryExW` with `LOAD_LIBRARY_SEARCH_SYSTEM32`, then
  `GetProcAddress` of `Tbsi_Context_Create`, `Tbsip_Submit_Command`,
  `Tbsip_Cancel_Commands`, `Tbsip_Context_Close` and
  `Tbsi_GetDeviceInfo`). The crate calls no function of `tbs.dll` of
  `windows-sys`, so `windows-link` puts none of them in the import table.
  No `tbs.dll`, or a missing function, is `Unavailable`.
- `Tbs::open(limits)` (a change of API): each command goes through
  `tbs::Bounded` over a `tbs::Context`: a thread for each command,
  `Limits::command`, then `Tbsip_Cancel_Commands`, `tbs::GRACE` (5 s)
  more, then `Timeout`; the thread of a command that does not end is left
  behind. After a late command or a failed thread, the transport lets go
  of its context and refuses each next command with `Unavailable`; the
  context closes when its last user lets go of it.
- `Tbs::probe()` gives `Probe::NoTpm(words)`, `Probe::Tpm12` or
  `Probe::Tpm20`; `tbs::probe_of(code, version)` reads it on each system.
  `transport::Limits` is in the feature `tbs` too.
- Tests (`tests/tbs.rs`, each system): the three answers of the probe;
  `Bounded` over a context of the test: a command in time, a late command
  that the cancel ends, a command that never ends, a thread that panics.
  The test of the host on Windows probes first, then opens with
  `Limits::default()`.
- Windows: `cargo clippy -p pod-tpm --all-targets --all-features --target
  x86_64-pc-windows-msvc -- -D warnings` and the same for
  `x86_64-pc-windows-gnu`: clean. Not run: a Windows host, and
  `scripts/agent/check-windows.sh` (no zig on this host). The job `test
  (windows-2025)` of `nightly.yml` runs the workspace with
  `--all-features`, so it runs the new tests with the feature `tbs`: no
  change of the workflow.
- `crates/pod-tpm/SOURCES`: the `skip` lines of `tbs.rs` and `windows.rs`
  are `file` lines at `806e0a4^`. `python3 -I scripts/check-sources.py
  --clone PodUtils/podssh=CLONE pod-tpm`: 18 files, 0 changes.
- Plant `tpm-t1380-late-tbs-takes-more`: run by hand, caught.
- `cargo test -p pod-tpm --all-features`: 0 failed.

# T-1381: `pod-tpm`: `SoftTpm` has no owner's hierarchy with a password, and `flow` has no fallback to the kept storage key, so podssh wraps the model and keeps the fallback itself (PodUtils/podssh#357, ask 2)

**Source:** PodUtils/podssh#357 (COORD-147 of podssh, the take of `v0.84.0` at `806e0a4`), ask 2, by a member of the team; T-1220, T-1222.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The text of the ask: "`pod-tpm`'s `SoftTpm`: a knob for an owner's hierarchy with a password (`TPM_RC_BAD_AUTH` at CreatePrimary). podssh's glue falls back to the persistent storage key `0x81000001` there (Windows keeps one and no owner password); its test wraps `SoftTpm` in a transport that answers BAD_AUTH. The fallback itself may belong in `pod-tpm`'s `flow`, as podnet and podvm meet Windows too."

Two parts. First, a test of a consumer cannot make the TPM of a Windows host in `SoftTpm`: each hierarchy of the model has the empty password, so a consumer writes a wrapper that answers `TPM_RC_BAD_AUTH` to `TPM2_CreatePrimary`. Second, `flow::create_signing` with the parent `0x40000001` fails with "the hierarchy 0x40000001 has a password, and the crate gives the empty one" when the TPM refuses the primary; the caller must catch `Code::BadAuth` or `Code::AuthFail` and call `create_signing` again with the parent `0x81000001`. Each consumer that meets Windows writes this retry.

## Premise

- Read: `crates/pod-tpm/src/soft.rs` (`authorize`: "Each object, hierarchy and PCR of the model has the empty password"; `persist(handle)` makes the storage key at a persistent handle, as `tpm2_evictcontrol` does); `crates/pod-tpm/src/flow.rs` (`primary` maps `BadAuth` and `AuthFail` to the step above; `create_signing` takes `parent` and `with_parent` takes a permanent or a persistent handle, so the retry needs no new command).
- Read in podssh at `806e0a4`: `PodUtils/podssh:crates/podssh-ssh/src/tpm/mod.rs` (`create_signing` retries under `PERSISTENT_SRK` after `Code::BadAuth | Code::AuthFail`, and says both reasons when no storage key is kept) and `PodUtils/podssh:crates/podssh-ssh/src/tpm/tests.rs` (`owner_password` answers `TPM_RC_BAD_AUTH` (0x09A2) to `CC_CREATE_PRIMARY`; the test `an_owner_with_a_password_makes_the_key_under_the_kept_storage_key`). The ask matches this code.
- Not read: the TPM of a Windows host. That Windows keeps a persistent storage key at `0x81000001` and an owner password that nobody knows is the word of podssh (its T-839); no entry of this record measured it. podnet and podvm: that they meet Windows is the word of the ask; their code was not read.
- Not measured: the fallback against swtpm with an owner password (`tpm2_changeauth -c owner`) and a key at `0x81000001` (`scripts/ci/tpm-tests.sh` does not set a password).

## Approach

1. In `SoftTpm`, a method `set_owner_password(&mut self, password: &[u8])` (or a field of `new`): a password session on `RH_OWNER` with another password gives `TPM_RC_BAD_AUTH` of the first session, as a TPM gives it; the empty password on a hierarchy with a password gives the same code. Keep the default (empty) so no consumer changes. A test in `crates/pod-tpm/tests/soft.rs`.
2. In `flow`, a function `create_signing_kept(transport, entropy, policy)` (or a parameter) that tries `RH_OWNER` and, on `BadAuth` or `AuthFail`, the persistent storage key `0x81000001`, and writes one line that names both reasons when no storage key is kept (as podssh does). The file names the parent that made the key. Keep `create_signing` as it is, so a caller that names a parent keeps its form.
3. A test against swtpm in `crates/pod-tpm/tests/swtpm.rs`: set the owner password, persist a storage key at `0x81000001`, and make a key that signs. A plant for the retry.
4. The README of `pod-tpm` names the new items.

5. `crates/pod-tpm/SOURCES` (T-1382): drop the line `taken 0c6e9c4...` of
   the five files of T-839 when this entry is done, and run
   `scripts/check-sources.py` with a clone of podssh: 0 changes.

## Prove

```sh
cargo test -p pod-tpm --features soft,device --test soft --test flow
sh scripts/ci/tpm-tests.sh
```

A key of a TPM with an owner password and a kept storage key loads and signs in `SoftTpm` and in swtpm; with no kept storage key, one line says both reasons.

## Done

2026-12-02. Commits: see `git log` for T-1381.

- `SoftTpm::set_owner_password(password)`: a password session on
  `0x40000001` with another password, the empty one too, gives
  `TPM_RC_BAD_AUTH` of its session (`0x9A2` for session 1); zeros at the
  end of a password do not count. A password on the owner with no
  password set gives `TPM_RC_BAD_AUTH` too (it was `TPM_RC_AUTH_FAIL`): a
  hierarchy is not under the lockout. Each other entity is as before.
- `flow::create_signing_kept(transport, entropy, policy)` and
  `flow::KEPT_STORAGE_KEY` (`0x81000001`): the owner's primary, then the
  kept storage key on `BadAuth` or `AuthFail`; the key file names the
  parent. With no kept key, one line: "the hierarchy 0x40000001 has a
  password, and the crate gives the empty one; and no storage key kept at
  0x81000001 takes the key: ...". `create_signing` is as it was.
- Tests: `an_owner_with_a_password_makes_the_key_under_the_kept_storage_key`
  in `tests/soft.rs`, `tests/swtpm.rs` and `tests/mssim.rs`, with the
  helpers of `tests/common/proof.rs` (`TPM2_HierarchyChangeAuth`,
  `TPM2_EvictControl`).
- swtpm 0.7.3 (`scripts/ci/swtpm.sh` on this host):
  `POD_TPM_TEST_SWTPM=required cargo test -p pod-tpm --features
  device,soft --test swtpm -- --nocapture`: 8 passed, and both lines of the
  owner's password said. Not run: the simulator of the reference (not
  built on this host); T-1841 holds the check of its lines.
- `crates/pod-tpm/SOURCES`: the line `taken 0c6e9c4` is gone, and the
  blobs of `flow.rs`, `flow_signed.rs`, `flow_tests.rs`, `other.rs` and
  `soft.rs` are those of `806e0a4^`; `scripts/check-sources.py`: 0
  changes. The README names the new items.
- Plant `tpm-t1381-bad-auth-not-kept`: run by hand, caught.

# T-1420: `pod-job`: the rule of a plain name of a file of a credential, shared by the source and podrunner

**Source:** T-1375 (the port of podrunner `fcff5bc` into `pod-testkit`).
**Category:** chore
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

The contract of the source and the driver (podrunner's `source-driver.md`
at `fcff5bc`) says:

> Each file of a `credential` has a plain name: 1 to 64 bytes, not `.` or
> `..`, with no `/`, no `\`, no space, no control byte and no DEL. The
> mint refuses a credential with no files or with another name
> (`credential-unavailable`).

The rule has two copies: `name_is_plain` of podrunner (its crate
`podrunner-schema`, the file `secret.rs`) and `plain` of
`crates/pod-testkit/src/githome/link.rs` (T-1375). `MintedFile` of
`pod-job` is the form of the wire, but its doc says only "podrunner refuses
a name with `/` or `..`", which is not the rule of the contract.

## Premise

- Read: `crates/pod-job/src/source/minted.rs` (the doc of
  `MintedFile::name` and of the module: "the checks of their names stay in
  podrunner"), `name_is_plain` of podrunner at `fcff5bc`, `plain` of
  `pod-testkit`.
- Not read: whether podrunner wants the check in `pod-job`. A source of
  githome also mints credentials and can use the same check.

## Approach

1. Fix the doc of `MintedFile::name` in `pod-job`: give the rule of the
   contract.
2. Add `MintedFile::name_is_plain` (or `Minted::check`: one file or more,
   each name plain) to `pod-job`, with the test of each refused name of
   T-1375.
3. Use it in `crates/pod-testkit/src/githome/link.rs` and remove `plain`.
   Tell podrunner by the hand-off of the release (it can remove its own
   copy).

## Prove

```sh
cargo test -p pod-job --all-features
cargo test -p pod-testkit --all-features
```

# T-1398: `pod-unit`: podnet's `autostart.rs` after `34f0d30` (port review)

**Source:** `upstream.yml` 45639205681 (job `sources`), `scripts/check-sources.py`.
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

After T-1128, podnet changed one imported file of `pod-unit`:

```text
pod-unit: changed PodUtils/podnet:crates/podnet-core/src/autostart.rs -> crates/pod-unit/src/cron.rs, crates/pod-unit/src/install.rs
```

The commit is `34f0d30` (the fixes of the QA pass of podnet
0.4.0-beta.19). Its part PodUtils/podnet@T-562 (PodUtils/podnet#734)
changes the check of the place of podnet's own binary in `add`. Before, `add` refused a binary
under the temporary directory, `/tmp` or `/var/tmp` (exit 64). Now it
refuses a binary only under a directory that the host clears at a reboot
or a logout: the temporary directory, `/tmp`, `/dev/shm` and
`XDG_RUNTIME_DIR`, not `/var/tmp` and not `/`. The exit is 78
(`Fault::Config`), and the text names the directory.

## Premise

- Read: `git diff 7f38f91 83d4fdd` of podnet for
  `PodUtils/podnet:crates/podnet-core/src/autostart.rs` (the one commit
  `34f0d30`: `cleared_dirs`, `cleared_dir`, the
  check in `add`); `crates/pod-unit/SOURCES` (the podnet block: the
  command line and the files of an entry stay in podnet);
  `crates/pod-unit/src/install.rs`, `crates/pod-unit/src/model.rs`
  (`Unit::check`).
- `pod-unit` has no check of the place of the program: `Unit::check`
  asks only for an absolute path, and the renderers render a unit for
  another host.
- podssh (`node_install/`) and podrunner have no such check.
- Not measured: podnet's take of `pod-unit` (podnet does not take the
  install steps yet).

## Approach

1. Compare the change with the code of `pod-unit`. The check reads the
   path of podnet's own binary (`this_binary`) in the command flow of
   `add`, which stays in podnet: no port.
2. Write the shared check (a unit whose program is in a directory that the
   host clears) as its own entry, as podssh and podrunner have no such
   check.
3. Move the podnet block of `SOURCES` to the head of podnet, with the blob
   of `git ls-tree`, and say why in its comment.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podnet=PODNET --clone PodUtils/podssh=PODSSH pod-unit
cargo test -p pod-unit --all-features
```

## Done

2026-11-25. No port. Commit: see `git log` for T-1398.

- The check of the place of the binary is of podnet's command line (`add`
  reads the path of its own binary). `pod-unit` takes the program from its
  caller and has no such check, so no code changes. The shared check for
  each consumer is T-1460.
- `crates/pod-unit/SOURCES`: the podnet block is at `83d4fdd` (blob
  `43f94c4` of `autostart.rs`), with the reason in its comment.
  `check-sources.py --clone PodUtils/podnet=CLONE --clone
  PodUtils/podssh=CLONE pod-unit`: "PodUtils/podssh at ea4c290: 9 files,
  0 changes", "PodUtils/podnet at 83d4fdd: 1 files, 0 changes", exit 0.
- No code change, so no new test. `cargo test -p pod-unit --all-features`,
  `cargo clippy -p pod-unit --all-targets --all-features -- -D warnings`
  and `cargo fmt --all --check` passed.

# T-1460: `pod-unit`: an install accepts a program in a directory that the host clears at a reboot or a logout, so the unit fails after the next reboot

**Source:** T-1398 (podnet `34f0d30`, PodUtils/podnet#734).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`install::install` and `install::install_system` install a unit whose
program is under `/tmp`, `/dev/shm`, the temporary directory or
`XDG_RUNTIME_DIR`. The host clears these directories at a reboot or a
logout, so the unit starts no program after the next reboot, and the
manager starts it again in a loop. podnet refuses such a binary in its own
`autostart add` (`34f0d30`, exit 78, the text names the directory).
podssh (`--install`) and podrunner have no such check. A program that a
person runs from a download directory under `/tmp` gets a unit that fails
later, with no cause at the install.

## Premise

- Read: podnet `34f0d30` (`cleared_dirs`, `cleared_dir` of
  `PodUtils/podnet:crates/podnet-core/src/autostart.rs`): the temporary directory, `/tmp`,
  `/dev/shm` and `XDG_RUNTIME_DIR`, each made canonical, not `/var/tmp`
  (FHS 5.15 keeps it across a reboot) and not `/`.
- Read: `crates/pod-unit/src/install.rs` (`Host`, `install`),
  `crates/pod-unit/src/model.rs` (`Unit::check` asks only for an absolute
  path, as a render can be for another host).
- Not measured: whether a test of podssh or podrunner installs a unit with
  a program under the temporary directory through a fake host (such a test
  fails at the take of this check).

## Approach

1. Add a probe to `Host` with a default that reads this host: the
   directory that the host clears and that holds a path (the list of
   podnet, each made canonical; the path made canonical).
2. `install` and `install_system` refuse a unit whose program is in such a
   directory, before any write, with `Class::Config` (78) and a text that
   names the program, the directory, and a lasting place
   (`~/.local/bin`, `/usr/local/bin`). The renderers do not check it.
3. Tests with a fake host: a program under `/tmp` and under `/dev/shm` is
   refused with no write; a program under `/var/tmp` installs.
4. Tell podssh, podnet and podrunner at the release (podnet can then drop
   its own check).

## Prove

```sh
cargo test -p pod-unit --all-features --test install
```

# T-1453: `pod-control`: take `pod_core::sockopt::shut_needs_no_limit` in place of `frame::shut_needs_no_timeout`, a twin of it

**Source:** T-1445 (the same refusal of macOS in `pod-tpm`), 2026-11-25.
**Category:** chore
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

`pod-control` (`crates/pod-control/src/frame.rs`, `shut_needs_no_timeout`, T-1041) takes the `EINVAL` of a set of a socket option on Darwin as no error: macOS refuses each socket option when the peer shut the socket. T-1445 needed the same rule for the socket transport of `pod-tpm` and put it in `pod-core` as `pod_core::sockopt::shut_needs_no_limit`, with the same result for each input. The function of `pod-control` is now a twin of the shared one (the owner's ruling "Shared code").

## Premise

- Read: `frame.rs` of `pod-control` (`shut_needs_no_timeout` and its test `only_the_einval_of_darwin_needs_no_timeout`) and `crates/pod-core/src/sockopt.rs`.
- Not done: the change of `pod-control`; the worker of T-1445 had no leave to change that crate.

## Approach

1. In `frame.rs`, call `pod_core::sockopt::shut_needs_no_limit` in the `Stream` impl of `UnixStream`; remove `shut_needs_no_timeout`.
2. Remove the test `only_the_einval_of_darwin_needs_no_timeout`: `sockopt::tests` of `pod-core` holds the same cases. Keep `a_closed_peer_with_bytes_left_gives_the_bytes_then_the_end`.
3. `python3 -I scripts/codegraph.py similar shut socket EINVAL` gives no other twin.

## Prove

```sh
cargo test -p pod-control --all-features --lib frame
cargo test -p pod-core --all-features --lib sockopt
```

# T-1412: `pod-manual`: a pager program that fails at once (`PAGER=false`) leaves the text unshown, with exit 0

**Source:** PodUtils/podssh#363 (COORD-153 of podssh), ask 2; PodUtils/podssh@T-975; author MEMBER. PodUtils/podssh@T-975 waits for it.
**Category:** defect
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

The text of the ask: "`PAGER=false podssh man man` on a terminal prints nothing and exits 0. Ask: `run_program` returns the pager's exit status, and `show_with` prints the text with no pager, after one line that says the pager failed (its name and status), when the pager ends non-zero before it read all of it. podssh's T-975 waits for this."

## Premise

- Read: `crates/pod-manual/src/pager.rs` (`run_program` gave `Ok(())` once the program started, whatever its exit; `show_with` fell back to the built-in pager only when the program did not start).
- Read: podssh's glue `PodUtils/podssh:crates/podssh-cli/src/pager.rs` calls `show_with`; no consumer calls `run_program` (podssh, podnet, podvm and podrunner at their heads of 2026-11-26).
- A pipe does not tell the writer how much the reader took. A program that ends early can leave the bytes in the pipe, and a write of a short text can pass before the program ends.
- Not measured: a real terminal; the tests use the seam `show_with` with buffers.

## Approach

1. `run_program` gives `Paged { status, read_all }`. The text goes on a pipe of `std::io::pipe`; a writer thread feeds it; the parent keeps a second read end, and after the end of the program counts the bytes that stay (`FIONREAD`). The text was read all when the write completed and no byte stays. Off Unix only a success counts as all read.
2. `show_with`: when `Paged::failed` (a status that is not success, and the text not read all), one line on `err`, "The pager NAME failed (exit N). The text follows with no pager.", then the text on `out`.
3. Tests: `false` (and `cmd /C exit 1` on Windows) with a short text and with more than a pipe holds; a program that reads all and exits 3 is no failure; `show_with` with `PAGER=false`; a pager that reads all and ends with success gets no line. A plant drops the fallback.

## Prove

```sh
cargo test -p pod-manual --all-features --lib pager
cargo clippy -p pod-manual --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh manual-t1412-failed-pager-hides-text
```

## Done

2026-11-26. Commit: see `git log` for T-1412.

- `pager::run_program` gives `Paged { status, read_all }`: the text goes on a pipe of `std::io::pipe`, a writer thread feeds it, and a second read end that the parent keeps counts the bytes that stay after the end of the program (`FIONREAD`). Off Unix only a success counts as all read. `Paged::failed()`: a status that is not success, and the text not read all. `Paged::words(program)` and `pager::status_words(status)` ("exit 1", "signal 9").
- `pager::show_with`: for a failed pager, one line on stderr, "The pager false failed (exit 1). The text follows with no pager.", then the text on stdout. A program that does not start still falls back to the built-in pager.
- Tests (`crates/pod-manual/src/pager/tests.rs`): `pager_false_writes_the_text_with_no_pager_after_one_line` (the seam `show_with` with `PAGER=false`), `a_pager_that_fails_at_once_is_a_failed_pager` (3 lines and 100,000 lines), `a_pager_that_read_all_of_the_text_did_not_fail` (exit 3 after it read all), `a_pager_that_reads_all_of_the_text_gets_no_line`, `a_status_is_told_as_its_exit_code_or_its_signal`.
- The plant `scripts/plants/manual-t1412-failed-pager-hides-text.plant` keeps the fallback for a pager that read all only: `pager_false_writes_the_text_with_no_pager_after_one_line` fails (stdout empty); run by hand with its RUN: caught.
- `cargo test -p pod-session -p pod-release -p pod-manual --all-features`: 365 passed, 0 failed (pod-manual 89). `cargo clippy -p pod-session -p pod-release -p pod-manual --all-targets --all-features -- -D warnings` and `cargo fmt --all --check`: clean.
- Not verified: a real pseudo terminal, and Windows (the stand-in there is `cmd /C exit 1`).
- No consumer calls `run_program` (podssh re-exports it in `PodUtils/podssh:crates/podssh-cli/src/pager.rs`): no consumer must change. PodUtils/podssh@T-975 can drop its own line, as the crate writes it.

# T-1411: `pod-release`: former signers of a moved repository, and the hint of Sigstore's roots only for a chain that failed

**Source:** PodUtils/podssh#363 (COORD-153 of podssh), ask 1; PodUtils/podssh@T-967; author MEMBER.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The text of the ask: "`podssh update --version TAG` cannot install a release made before the repository moved: those releases are signed with the release workflow identity under the repository's former name, and `Source` checks only the current one. Ask: `Source` takes a list of former signers (a repository and the last tag that it signed). For a tag at or before that tag, the identity of that repository is accepted, and the files are still fetched from the current repository. Also: the hint about Sigstore's roots should come only when the certificate chain fails, not when the identity differs (an identity that differs is its own line). Whether podssh may accept the former signer at all is a question for podssh's owner (T-967); podssh asks for the mechanism, and names the list itself."

## Premise

- Read: `crates/pod-release/src/update.rs` (`Source::identity` gave one identity, of `repo`; `signed` added the hint "If Sigstore changed its roots" to each refusal of the bundle); `crates/pod-release/src/sigstore.rs` (`verify_with` gave each refusal as a `String`; the identity check of the leaf is exact: the URI of the workflow at the tag and the issuer); `crates/pod-release/src/version.rs` (`Version` ignores `+BUILD` in its order).
- Read: podssh builds its `Source` with `Source::github` or `..Source::github(..)` (`PodUtils/podssh:crates/podssh-cli/src/update/mod.rs`, `PodUtils/podssh:crates/podssh-cli/tests/update.rs`); podnet, podvm and podrunner build no `Source` (their heads of 2026-11-26).
- The fixtures are podcrates v0.76.0 and v0.77.0, signed by `PodUtils/podcrates`; a stand-in serves them as the releases of another repository. Not measured: a real moved repository.

## Approach

1. `update::Former { repo, last }` and `Source::former` (empty for `Source::github`). `Former::signed(tag)`: the tag and `last` parse as `vVERSION` and are written as `Version::tag` writes them (no `+BUILD`), and the tag is at or before `last` in the order of semver. Else never.
2. `Source::identities(tag)`: the current identity, then the release workflow (the workflow of the `Source`) of each former repository that signed the tag. The files come from `Source::repo` alone.
3. `sigstore::verify_any(bundle, artifact, &[Identity], roots)`: one check of the bundle, and the first identity that the leaf names, each compared whole. A refusal is `Unverified::Chain`, `Unverified::Identity` or `Unverified::Bundle`. `verify_with` is `verify_any` with one identity.
4. `update::refused`: only `Chain` gives the hint of the roots; another signer has its own words.
5. Tests: the order and the refusals of `Former::signed`; a release before the move verifies by its former signer from the current repository; the security bound: v0.77.0, signed by the former identity, is refused with a last tag of v0.76.0; the hint only for a chain that failed. Plants: a former signer past its last tag, and the hint for another signer.

## Decision

- The workflow of a former signer is the workflow of the `Source`: the ask names a repository and a tag only. A former signer with another workflow file needs a new field of `Former`, when a consumer asks for it.
- The files come only from the current repository, which only its owner writes. A reclaimed former name can sign a tag at or before `last`, but it cannot put the bundle into a release of the current repository; with that access, the current identity signs anyway.

## Prove

```sh
cargo test -p pod-release --all-features --lib update
cargo test -p pod-release --all-features --lib sigstore
cargo clippy -p pod-release --all-targets --all-features -- -D warnings
sh scripts/plant-each.sh release-t1411-former-past-last release-t1411-roots-hint-for-signer
```

## Done

2026-11-26. Commit: see `git log` for T-1411.

- `update::Former { repo, last }`, `Former::new`, `Former::signed(tag)`; `Source::former` (empty for `Source::github`); `Source::identities(tag)`. The files come from `Source::repo` alone.
- `sigstore::verify_any(bundle, artifact, &[Identity], roots) -> (Logged, place)` and `sigstore::Unverified` (`Chain`, `Identity`, `Bundle`); `verify_with` is `verify_any` with one identity, with the same words. `update::refused(&e, &source, tag)`: only `Chain` gives "If Sigstore changed its roots, download the release by hand: URL"; another signer is "SHA256SUMS of TAG is signed by a signer that this program does not accept: WHY; nothing was replaced".
- Tests: `update::tests::former` (6: `a_former_signer_holds_up_to_its_last_tag_in_the_order_of_semver`, `the_identities_of_a_tag_add_a_former_signer_only_up_to_its_last_tag`, `a_release_before_the_move_verifies_by_its_former_signer`, `a_later_tag_signed_by_the_former_identity_is_refused`, `only_a_chain_that_fails_gives_the_hint_of_the_roots`, `each_kind_of_refusal_has_its_own_words`) and `sigstore::tests::verify_any_gives_the_place_of_the_signer_and_the_part_that_refused`.
- The plants `scripts/plants/release-t1411-former-past-last.plant` (no bound of the last tag) and `scripts/plants/release-t1411-roots-hint-for-signer.plant` (the hint for another signer): each test fails; run by hand with their RUN: 2 caught. The plant `scripts/plants/release-any-identity.plant` (T-104) now plants its defect in `verify_any`: caught.
- `cargo test -p pod-session -p pod-release -p pod-manual --all-features`: 365 passed, 0 failed (pod-release 94). `cargo clippy` of the three crates with `--all-targets --all-features -- -D warnings` and `cargo fmt --all --check`: clean.
- Consumers: `Source` has a new public field. podssh builds it with `Source::github` and `..Source::github(..)`, so it compiles as it is; podnet, podvm and podrunner build no `Source`. podssh's `moved` (`PodUtils/podssh:crates/podssh-cli/src/update/mod.rs`) still finds "; nothing was replaced" and the current URI in the new words. Whether podssh names a former signer stays PodUtils/podssh@T-967, a question for its owner.

# T-1521: `pod-unit`: podssh's words of an I/O error with no "(os error N)" in podssh's node install after `9f788985` (port)

**Source:** `upstream.yml` 45838753274 (job `sources`), `scripts/check-sources.py`.
**Category:** chore
**Milestone:** M0
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

After T-1398, podssh changed five imported files of `pod-unit`:

```text
pod-unit: changed PodUtils/podssh:crates/podssh-cli/src/node_install/launchd.rs -> crates/pod-unit/src/install_ways.rs
pod-unit: changed PodUtils/podssh:crates/podssh-cli/src/node_install/system_install.rs -> crates/pod-unit/src/install_system.rs, crates/pod-unit/src/install_ways.rs
pod-unit: changed PodUtils/podssh:crates/podssh-cli/src/node_install/system_tests.rs -> crates/pod-unit/tests/systemd.rs, crates/pod-unit/tests/install_system.rs
pod-unit: changed PodUtils/podssh:crates/podssh-cli/src/node_install/text.rs -> crates/pod-unit/src/quote.rs, crates/pod-unit/src/systemd.rs, crates/pod-unit/src/launchd.rs, crates/pod-unit/src/windows.rs, crates/pod-unit/src/cron.rs
pod-unit: changed PodUtils/podssh:crates/podssh-cli/src/node_install/unix.rs -> crates/pod-unit/src/install_ways.rs, crates/pod-unit/src/install.rs
```

`9f788985` (PodUtils/podssh@T-952) says each `io::Error` of a line of the
install with `podssh_ws::text::said`, with no " (os error N)": the log
file and the plist of launchd, the directory and the file of variables of
a system install, the unit file, a failed write of a user unit, the
absolute path of a file flag. `0fc86408` (PodUtils/podssh@T-1024) refuses
a printed unit of a pair that is not there; its test gives a pair file.

## Premise

- Read: `git diff ea4c290 595568e` of podssh for the five files;
  `crates/pod-unit/src/install.rs`, `crates/pod-unit/src/install_ways.rs`,
  `crates/pod-unit/src/install_system.rs`,
  `crates/pod-unit/src/service_scm.rs`; `crates/pod-core/src/failure.rs`
  (`chain_of`).
- The writes of `pod-unit` give a `Failure` with the `io::Error` as its
  source (`Failure::io`): the caller says the chain, and podssh puts
  `plain` over a typed failure (`9f788985`). The lines that `pod-unit`
  makes itself are the reasons of `probe` and `probe_system`, the line of
  a stop at a removal (`how`), a missing secret or file of variables
  (`secrets`) and the two lines of the dispatcher of Windows.
- The flags, the printed unit and the pair are of podssh's command line;
  `pod-unit` has no `service_args` and no `--print-unit`.
- Not measured: the code for Windows on Windows (`service_scm.rs`);
  `cargo clippy --target x86_64-pc-windows-gnu` checks it here.

## Approach

1. The lines that `pod-unit` makes take `pod_core::text::plain` of a
   chain, or `pod_core::text::io_words` of an `io::Error`. A `Failure`
   keeps its source (the rule of T-1421).
2. No port of the printed unit, of the pair and of the file flags: they
   are of podssh's command line.
3. Tests: the fake host of the tests gets programs that are not there (the
   error of the system with its code); a probe, a probe of the system and
   a removal with a missing `systemctl` say no "os error"; the refusal of
   a missing file of variables says no "os error". A plant: the reasons of
   a probe keep the code.
4. Move the podssh block of `SOURCES` to the head of podssh, with the
   blobs of `git ls-tree`.

## Prove

```sh
python3 -I scripts/check-sources.py --clone PodUtils/podssh=PODSSH --clone PodUtils/podnet=PODNET pod-unit
cargo test -p pod-unit --all-features
sh scripts/plant-each.sh unit-t1521-probe-keeps-code
```

## Done

2026-11-26. Commit: see `git log` for T-1521. The port point is podssh
`595568e`.

- Changed text for consumers: the lines that `pod-unit` makes have no
  " (os error N)" now: the reasons of `install::probe` and
  `install::probe_system` (a program that is not there), the line "not
  now: ..." of a stop at a removal, the refusal of a missing secret or
  file of variables of a system install, and the two lines of the
  dispatcher of a Windows service. A returned `Failure` keeps its
  `io::Error` as the source: a consumer says its chain with
  `pod_core::text::plain`.
- No port: the refusal of a printed unit of a pair that is not there, the
  pair file of its test, and the absolute path of a file flag are of
  podssh's command line.
- Tests: `a_missing_program_is_said_in_the_words_of_the_system_alone`
  (`crates/pod-unit/tests/install.rs`); a new assert in the test of the
  refusals of a system install (`crates/pod-unit/tests/install_system.rs`).
  The fake host of the tests gets `missing` programs, and a missing file
  gives the error of the system with its code.
- The plants ran by hand in this worktree (apply the patch, run RUN, find EXPECT, revert): `unit-t1521-probe-keeps-code`: caught (exit 101).
- `crates/pod-unit/SOURCES`: the podssh block is at `595568e` (blobs
  `launchd.rs` `c960cc9`, `system_install.rs` `9516175`,
  `system_tests.rs` `88c7051`, `text.rs` `fde0d66`, `unix.rs` `b60a297`).
  `check-sources.py --clone PodUtils/podssh=CLONE --clone
  PodUtils/podnet=CLONE pod-unit`: "PodUtils/podssh at 595568e: 9 files,
  0 changes", "PodUtils/podnet at 83d4fdd: 1 files, 0 changes", exit 0.
- `cargo test -p pod-unit --all-features`: 42 passed, 0 failed. `cargo
  clippy -p pod-unit --all-targets --all-features -- -D warnings` and
  `cargo clippy -p pod-unit --target x86_64-pc-windows-gnu --all-features
  -- -D warnings` passed.

# T-1529: `pod-job`: the limits that a unit got, as `unit.limits` in `run-report.v1` (PodUtils/podrunner#367)

**Source:** PodUtils/podrunner#367 (COORD-140 of podrunner, for PodUtils/podrunner@T-691; G-06 and G-12 of githome; author COLLABORATOR)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A unit of podrunner gets the lesser of the limits of its kind and of its
offer (podrunner T-198), and a guest of the microvm kind gets more memory
than its offer (its unpacked image, at least the boot floor of the image).
`run-report.v1` names none of these values, so an operator cannot see the
memory, the CPUs, the processes and the disk that a job got. The ask: an
optional object `unit.limits` with `memory_bytes`, `cpus`, `pids` and
`disk_bytes`, each an integer, or absent when the unit had no such limit;
the values that the driver applied, not the values of the offer; the
schema id stays.

## Premise

- Read: PodUtils/podrunner#367; `crates/pod-job/src/report.rs`
  (`UnitFields` has `deny_unknown_fields`); `schemas/CHANGES.md` (an
  added optional field keeps the id, with a row `added`).
- The example of the ask writes `"disk_bytes": null`: serde reads `null`
  of an `Option` as absent, and the writer leaves it out.
- Not measured: the driver of podrunner that fills it.

## Approach

`UnitFields` takes `limits: Option<UnitLimits>`; `UnitLimits` has
`memory_bytes`, `cpus`, `pids` and `disk_bytes`, each `Option<u64>` and
absent on the wire when `None`, with `deny_unknown_fields`. The doc names
T-198 of podrunner and that a kind can give more than the offer. The
public report does not change. The schema file is written again, with a
row `added` (tag `next`) in `schemas/CHANGES.md`. Examples: one valid,
one invalid with a negative value, one invalid with an unknown field.

## Prove

```sh
cargo test -p pod-job --all-features
python3 -I scripts/check-schemas.py
```

## Done

2026-11-26, this commit. `pod_job::UnitFields` has `limits:
Option<UnitLimits>`; `pod_job::UnitLimits` has `memory_bytes`, `cpus`,
`pids` and `disk_bytes`, each `Option<u64>`, absent on the wire when
`None` (a `null` reads as absent), with `deny_unknown_fields`. The doc
names podrunner T-198 and that a kind can give more than the offer. The
public report does not change. `schemas/run-report.v1.schema.json`
written again; the id stays `v1`, with one row `added` (`next`) in
`schemas/CHANGES.md`. New examples:
`crates/pod-job/tests/examples/run-report/valid-unit-limits.json`, and
the invalid `invalid-unit-limits-negative.json` and
`invalid-unit-limits-extra.json`. New test
`report::tests::the_limits_of_a_unit_read_null_as_absent_and_write_back_without_it`.
`cargo test -p pod-job --all-features`: 33 passed; clippy clean;
`python3 -I scripts/check-schemas.py --no-fetch`: 13 schemas agree.

# T-1530: `pod-testkit`: `container:` and `services:` jobs and the step logs of a job in the fake of GitHub (PodUtils/podrunner#373)

**Source:** PodUtils/podrunner#373 (COORD-145 of podrunner, for PodUtils/podrunner@T-509; G-09 and G-38 of githome)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

githome runs `container:` and `services:` jobs (G-09, G-38). podrunner
proves its source path with `pod-fake-githome serve --github` and the
pinned `pod-fake-github` (`user-gate.yml`, lane `serve-incus-kvm`). In
`v0.86.0`:

* "`POST /_fake/jobs` takes only `repository`, `name`, `labels` and
  `steps` (scripts of `run:` steps)."
* "The job message has `"jobContainer": null` and no
  `serviceContainers`."
* "The step log goes to the results service of the fake; the control API
  does not give it, so a failed job gives the lane only `failure`."

The asks:

1. "`POST /_fake/jobs` takes optional `container` (image, options, env,
   ports, volumes) and `services` (a map of name to the same shape), as a
   workflow gives them. The job message carries them as `jobContainer`
   and `serviceContainers`, in the shape of the real service, so
   `actions/runner` starts them."
2. "`pod-fake-githome serve --github` passes them through."
3. "`GET /_fake/jobs/ID/logs` gives the text of the log of each step of a
   job that ended."

"Name the podcrates version that has them. podrunner then turns the check
`serve:job:engine:microvm` into a real `services:` job and a `container:`
job."

## Premise

- Read: the source of `actions/runner` at `4812b901a6bf` (the head of
  `main` on 2026-11-26):
  - `src/Sdk/DTPipelines/Pipelines/AgentJobRequestMessage.cs`: the members
    `JobContainer` and `JobServiceContainers` are `TemplateToken`, with a
    `DataMember` of no name. Newtonsoft reads a name with no case, so the
    fields are `jobContainer` and `jobServiceContainers`. The runner reads
    no field `serviceContainers`: the name of the ask does not start a
    service.
  - `src/Runner.Worker/JobExtension.cs`: `EvaluateJobContainer` and
    `EvaluateJobServiceContainers` read the two tokens; a service with an
    empty image does not start.
  - `src/Sdk/DTPipelines/workflow-v1.0.json`: `container` is a string or a
    `container-mapping`; `services` is a mapping of a name to a string or
    a `service-container-mapping`. The keys: `image`, `options`, `env` (a
    mapping of strings), `ports` and `volumes` (sequences of strings that
    are not empty), `credentials` (`username`, `password`).
  - `PipelineTemplateConverter.ConvertToJobContainer`: another key is an
    error; `entrypoint` and `command` of a service need the setting
    `AllowServiceContainerCommand` of the runner.
  - `TemplateTokenJsonConverter.cs` and `TokenType.cs`: a string token is a
    JSON string; a sequence is `{"type": 1, "seq": [...]}`; a mapping is
    `{"type": 2, "map": [{"Key": K, "Value": V}...]}`.
  - `src/Sdk/WebApi/WebApi/ResultsHttpClient.cs` and `Contracts.cs`: the
    Worker asks `GetStepLogsSignedBlobURL` (`step_backend_id`, the GUID of
    the step) and `GetJobLogsSignedBlobURL`; with the blob type
    `BLOB_STORAGE_TYPE_UNSPECIFIED` it does one `PUT` of the whole log, or
    a `PUT` with no body and then a `PUT` of `URL&comp=appendblock` (with
    `&seal=true` at the end) for each block.
  - `src/Runner.Worker/JobRunner.cs`: the queue of uploads ends before
    `completejob`. `CompleteJobRequest.stepResults` gives `external_id`,
    `number` and `name` of each step
    (`src/Sdk/RSWebApi/Contracts/StepResult.cs`).
- Read: `crates/pod-testkit/src/github/broker.rs`: the fake gives one blob
  URL (`_blobs/StepLogsSignedBlobURL`) to each step and drops each `PUT`.
  `crates/pod-testkit/src/githome/link.rs` sends only `steps`.
- Not measured: a run of `actions/runner` with a container or a service
  against the fake. podrunner's lane does that run.

## Approach

- A new module `github/container.rs` makes the template tokens of
  `container` and `services` from the control API. A container is an
  image, or an object of `image`, `options`, `env`, `ports`, `volumes`
  and `credentials`; a number or a boolean of a workflow becomes text.
  Each key or shape that the runner refuses gives 422. The job message
  gives `jobContainer` and `jobServiceContainers` (`null` when absent).
- A new module `github/logs.rs` takes the results service from
  `broker.rs`. The signed URL names the job and the step
  (`_blobs/JOB/steps/GUID`, `_blobs/JOB/job`) and has a query, so the
  `&comp=appendblock` of the runner is a query too. A `PUT` writes the
  log, and an append block adds to it. `completejob` keeps
  `stepResults`.
- `GET /_fake/jobs/ID/logs`: 404 for no such job, 409 for a job that did
  not end (its logs are not whole); else `conclusion`, `job_log` and
  `steps` (`id`, `number`, `name`, `conclusion`, the text of `log`, in
  the order of the numbers).
- `pod-fake-githome serve --github` gives `steps`, `container` and
  `services` of its `POST /_fake/jobs` to the fake GitHub as they are.

## Prove

```sh
cargo test -p pod-testkit --all-features
sh scripts/plant-each.sh testkit-t1530-no-service-containers
```

## Done

2026-11-26, this commit (the work: `46d4df9cc`). podcrates names the
version that has it at its next release.

- `pod-fake-github`: `POST /_fake/jobs` takes `container` and `services`
  (module `crates/pod-testkit/src/github/container.rs`): an image, or
  `image`, `options`, `env`, `ports`, `volumes` and `credentials`; a
  number or a boolean of a workflow becomes text; 422 for a key or a shape
  that the runner refuses (`entrypoint` and `command` too). The job
  message gives them as `jobContainer` and `jobServiceContainers`, the
  template tokens of `AgentJobRequestMessage`. The ask names
  `serviceContainers`: the runner reads no field of that name, so
  podrunner reads `jobServiceContainers`.
- The logs (module `crates/pod-testkit/src/github/logs.rs`): the signed
  URL of a log names the job and the step; a `PUT` writes the log and a
  `comp=appendblock` block adds to it; `completejob` keeps
  `stepResults`. `GET /_fake/jobs/ID/logs`: 404 for no such job, 409 for
  a job that did not end; else `conclusion`, `job_log` and `steps` (`id`,
  `number`, `name`, `conclusion`, the text of `log`, `null` with no
  upload), in the order of the numbers. The answer of a signed URL now has
  `diag_logs_url` too.
- `pod-fake-githome serve --github` gives `steps`, `container` and
  `services` to the fake GitHub as they are (`githome/link.rs`,
  `link::FIELDS`).
- Tests: `github::container::tests::a_container_of_a_workflow_is_a_mapping_token`,
  `github::container::tests::services_are_a_mapping_of_each_name_to_a_container`,
  `github::container::tests::a_container_that_the_runner_refuses_is_refused`,
  `github::message::tests::a_job_with_a_container_and_services_gives_the_fields_of_the_runner`,
  `github::logs::tests::a_step_id_is_a_guid_of_the_runner`,
  `a_container_job_gives_its_containers_and_the_log_of_each_step`
  (`crates/pod-testkit/tests/github.rs`), and new asserts in
  `a_minted_runner_takes_its_job_from_the_linked_fake_github`
  (`crates/pod-testkit/tests/githome.rs`). The runner of the tests
  (`crates/pod-testkit/tests/fakes/mod.rs`) uploads the log of each step
  as the Worker does.
- `cargo test -p pod-testkit --all-features`: lib 29 passed; `github` 4,
  `githome` 5, `guards` 7, `listener` 3 passed; 2 ignored.
- Plant `testkit-t1530-no-service-containers` (the message has no
  `jobServiceContainers`): `sh scripts/plant-each.sh
  testkit-t1530-no-service-containers`: caught (exit 101); `sh
  scripts/plant-each.sh --apply`: 0 stale.
- `sh scripts/agent/check.sh`: fmt, clippy, lint, doc, record, size,
  paths, static and test passed.
- Not measured: a run of `actions/runner` with a container against the
  fake; podrunner's lane `serve-incus-kvm` does it.

# T-1550: `pod-job`: the causes of `no_tier_served`, as `no_tier_served_causes` in `status.v1` (PodUtils/podrunner#375)

**Source:** PodUtils/podrunner#375 (COORD-146 of podrunner, for PodUtils/podrunner@T-712; author COLLABORATOR)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`serve` and `doctor` of podrunner name, for `no-tier-served`, each
source, each kind with its boundary or hold below the floor and its
proof, each claim that the start lowered, and the missing keys of
`[unit.podvm]`. `status.v1` carries only the flag `no_tier_served`, so
`podrunner status` and githome (`status --json`) can print only "no unit
kind meets the floor of a source". The ask: an optional list
`no_tier_served_causes` of objects `source`, `kind`, `cause` and `fix`
(a string or null); absent or empty when the flag is false; the schema id
stays.

## Premise

- Read: PodUtils/podrunner#375; `crates/pod-job/src/status.rs`
  (`Status::check` holds the rules that serde does not check; each struct
  has `deny_unknown_fields`); `schemas/CHANGES.md`; T-1529 (the same form
  for `run-report.v1`).
- The `fix` of the example is `null` when podrunner knows none: serde reads
  `null` of an `Option` as absent, and the writer leaves it out (the form
  of `unit.limits` and of `kinds.warm.paused_reason`).
- Not measured: the code of podrunner that fills the list.

## Approach

`Status` takes `no_tier_served_causes: Vec<NoTierCause>`, with
`#[serde(default, skip_serializing_if = "Vec::is_empty")]`. `NoTierCause`
has `source`, `kind`, `cause` (strings) and `fix: Option<String>`, with
`deny_unknown_fields`. Call C985: `Status::check` refuses a list that has
entries when `no_tier_served` is false, because the crate already checks
rules across fields there (the probe of each kind) and the ask says
"absent or empty when false"; a list with no entries when the flag is true
is valid (a writer from before the field). The schema cannot hold that
rule: the example that breaks it is in `CHECK_ONLY`. The schema file is
written again, with a row `added` (tag `next`) in `schemas/CHANGES.md`.
Examples: one valid, one invalid with no `source`, one invalid with an
unknown field, one invalid with causes and a false flag. A plant proves the
rule of the flag.

## Prove

```sh
cargo test -p pod-job --all-features
python3 -I scripts/check-schemas.py --no-fetch
```

## Done

2026-11-27, commit a0653859. `pod_job::Status` has `no_tier_served_causes:
Vec<NoTierCause>`, absent on the wire when empty, and `pod_job::NoTierCause`
has `source`, `kind`, `cause` and `fix: Option<String>` (absent on the wire
when `None`), with `deny_unknown_fields`. `Status::check` refuses entries
when `no_tier_served` is false (call C985). `schemas/status.v1.schema.json`
written again; the id stays `v1`, with one row `added` (`next`) in
`schemas/CHANGES.md`. New examples in `crates/pod-job/tests/examples/status/`:
`valid-no-tier-causes.json`, and the invalid `invalid-no-tier-cause-no-source.json`,
`invalid-no-tier-cause-extra.json` and
`invalid-no-tier-causes-without-flag.json`. New tests
`status::tests::the_causes_of_no_tier_served_read_and_write_back_the_same`
and `status::tests::a_status_with_no_causes_writes_no_list_and_causes_need_the_flag`;
plant `job-t1550-no-tier-causes-need-the-flag`. Consumer: a reader of an
old status reads it (the field has a default). The one `Status { .. }`
literal of podrunner is `PodUtils/podrunner:crates/podrunner-slots/src/status.rs`
(`Slots::status`): it needs `no_tier_served_causes` (`Vec::new()` until
podrunner fills it), as `Status` has no `Default`. The other uses of the
flag in podrunner read JSON and do not break.

# T-1540: `pod-actions-store`: `resolve` takes an `except` list at each depth of a composite action (PodUtils/podrunner#379)

**Source:** PodUtils/podrunner#379 (COORD-148 of podrunner, for PodUtils/podrunner@T-697, PodUtils/podrunner@T-708, PodUtils/podrunner@T-713, PodUtils/podrunner@T-718; author COLLABORATOR)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`resolve` of `v0.86.0` follows each `uses:` of a composite action of the
store, also `actions/checkout@v4`. podrunner gives `actions/checkout` a
stand-in in its local mode, so a run fetched the real checkout and pinned
it, and an offline run with no pin refused. podrunner works around it with
a placeholder tar in its forge. The ask: an `except` list on `resolve`, as
`workflow_uses` has: names `OWNER/REPO` with no ref that `resolve` does not
fetch, follow or lock, in each composite action at each depth.

## Premise

- Read: PodUtils/podrunner#379; `crates/pod-actions-store/src/store.rs`;
  `PodUtils/podrunner:crates/podrunner/src/run_local/actions.rs` (the one caller
  of `resolve` in a run) and `PodUtils/podrunner:crates/podrunner-local/src/localrepo.rs`
  (`Local::is_local` takes the checkout as local, the placeholder).
- No caller must break when the cost is nothing (C981).

## Approach

`resolve_with(uses, &Options { except }, lock, store, forge, mode,
lock_name)`; `resolve` is `resolve_with` with `Options::default()`. The
loop skips each reference whose `OWNER/REPO` is in `except` (no case,
T-1541), at depth 0 and at each depth. Tests: a table of `except` lists
(the checkout at depth 1 and 2, in other cases, with a path, a name that
only starts the same); an offline run with the lock needs no pin of the
checkout. Plant `actions-store-except-at-depth-followed`.

## Prove

```sh
cargo test -p pod-actions-store --all-features
sh scripts/plant-each.sh actions-store-except-at-depth-followed
```

## Done

2026-11-27, commit `1723dd25` (docs `eb113c9b`, plant `b4fdc905`).
`pod_actions_store::{Options, resolve_with}`: `Options { except }` names
the `OWNER/REPO` that the resolve does not fetch, follow or lock, at each
depth, with no case. `resolve` keeps its parameters. New test
`store::tests::asks::a_name_of_except_is_not_fetched_followed_or_locked_at_each_depth`.
The plant `actions-store-except-at-depth-followed` (except at depth 0
only) is caught. `cargo test -p pod-actions-store --all-features`: 30 unit tests, 5 git tests, 1 doc test passed, 1 live test ignored; clippy clean. No breaking change. For podrunner:
`PodUtils/podrunner:crates/podrunner/src/run_local/actions.rs` calls
`resolve_with(&uses, &Options { except: &["actions/checkout"] }, ...)`;
the placeholder tar of `actions/checkout` of
`PodUtils/podrunner:crates/podrunner-local/src/localrepo.rs` (`is_local` of
`is_checkout`) and the `retain` of `is_checkout` keys can go, as the
checkout is not in `commits`.

# T-1541: `pod-actions-store`: the owner and the name of an action match with no case (PodUtils/podrunner#380)

**Source:** PodUtils/podrunner#380 (COORD-149 of podrunner, for PodUtils/podrunner@T-726; author COLLABORATOR)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

GitHub matches the owner and the repository of `uses:` with no case,
and the ref and the path with case (`actions/runner` `v2.338.2` sends
`NameWithOwner` as written). Three matches of `v0.86.0` used case: the
`except` of `workflow_uses`, `workflow_trees` (`actions/checkout@`), and
`resolve` (its dedupe, the lookup of the lock, and the new `except` of
T-1540). The ask: these fold the case of the owner and the name, keep the
case of the ref and of the path, and the lock keeps the name as the
workflow wrote it. Two spellings of one action in one tree must not give
two fetches with a conflict.

## Premise

- Read: PodUtils/podrunner#380; podrunner
  `PodUtils/podrunner:crates/podrunner-broker-fake/src/actions.rs` (its `archive_name` keeps
  the case; the pins are keyed by the name that the runner sends) and
  `PodUtils/podrunner:crates/podrunner-local/src/exec/docker.rs` (the store by
  `pod_actions_store::archive_name`).
- Not measured: the run of github.com that the ask cites.

## Approach

`store::uses::fold` (owner and name in lowercase, path and ref as
written) keys the dedupe of a run and the lookup of the lock
(`Lock::pin`). One resolve, one tar and one pin for each action; the lock
keeps the first spelling; `commits` has each spelling; the store keeps
the tar under each spelling (C980). `Lock::parse` refuses two spellings
of one reference. `add_trees` takes the commit of another spelling with
no fetch. Tests: tables of the fold, of `except`, of `Lock::pin`, of
`workflow_uses` and `workflow_trees`; a run with three spellings asks the
forge once; offline and frozen runs of another spelling take the pin and
the tar of the first; `@V2` is another ref. Plant
`actions-store-name-case-fetched-twice`.

## Prove

```sh
cargo test -p pod-actions-store --all-features
sh scripts/plant-each.sh actions-store-name-case-fetched-twice
```

## Done

2026-11-27, commit `1723dd25` (docs `eb113c9b`, plant `b4fdc905`).
`store::uses::fold`, `excepted`; `Lock::pin(key)`; `Lock::parse` fails on
two spellings (`LineFault::Again`); `workflow_uses`, `workflow_trees`,
`resolve`, `resolve_with` and `add_trees` match with no case; the call is
C980. New tests
`lock::tests::a_pin_is_found_by_any_case_of_the_owner_and_the_name`,
`store::uses::tests::the_case_of_the_owner_and_the_name_folds_and_the_ref_and_the_path_stay`,
`store::tests::asks::two_spellings_of_one_action_give_one_fetch_and_one_pin`,
`store::tests::asks::the_except_of_the_workflow_and_its_checkouts_match_with_no_case`.
The plant `actions-store-name-case-fetched-twice` is caught. `cargo test -p pod-actions-store --all-features`: 30 unit tests, 5 git tests, 1 doc test passed, 1 live test ignored; clippy clean.
Changes of behaviour for podrunner (no change of a signature):
`workflow_uses` drops `Actions/Checkout@v4` and `actions/checkout/sub@v4`
too, so the `retain(!is_checkout)` of
`PodUtils/podrunner:crates/podrunner-local/src/store.rs` (`workflow_uses`) is no longer
needed; a lock of podrunner with two spellings of one reference now fails
to read.

# T-1542: `pod-actions-store`: `uses: $/PATH` in a composite action is the repository and the ref of that action (PodUtils/podrunner#381)

**Source:** PodUtils/podrunner#381 (COORD-150 of podrunner, for PodUtils/podrunner@T-729; author COLLABORATOR)
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

GitHub takes `uses: $/PATH`: in a workflow, the repository of the run
at its commit; in a composite action, the repository and the ref of that
action (`actions/runner` `v2.338.2`, `TryParseSelfRepository`).
`$/PATH@REF` is refused. `resolve` of `v0.86.0` read `$/PATH` of a
composite action as `OWNER/REPO@REF` and failed with `Error::Uses`, so
podrunner stops such a run. The ask: `composite_uses` and `resolve` map
`$/PATH` to the repository and the ref of the parent action, follow it,
and refuse `$/PATH@REF` by name.

## Premise

- Read: PodUtils/podrunner#381; podrunner
  `PodUtils/podrunner:crates/podrunner-local/src/store.rs` (`self_path`, `self_uses`,
  `self_of`, PodUtils/podrunner@T-729) and `PodUtils/podrunner:crates/podrunner/src/run_local/actions.rs` (it
  takes each `$/PATH` of the workflow out of the list of `resolve`, and
  maps `Error::Uses` of `$/PATH` to a fix).
- The crate before: `workflow_uses` gave a `$/PATH` of the workflow as
  written, and `resolve` refused it (`Error::Uses`).

## Approach

`store::uses::self_uses(uses, repo, ref)` (public) maps `$/PATH` to
`REPO/PATH@REF` (`$/` alone to `REPO@REF`) and refuses `$/PATH@REF`
(`Error::SelfUses { fault: SelfFault::Ref }`). `composite_uses(text,
parent)` maps each `$/PATH` with the `OWNER/REPO` and the ref of
`parent` as written. In the list of `resolve` a `$/PATH` fails with
`SelfFault::NoParent` (C982); `workflow_uses` keeps it as written. Tests:
`$/PATH` at depth 1 and 2, by tag, by commit and in another case, across
two repositories; `$/PATH@REF` in a composite action and in the list;
a `$/PATH` with no action. Plant `actions-store-self-path-not-mapped`.

## Prove

```sh
cargo test -p pod-actions-store --all-features
sh scripts/plant-each.sh actions-store-self-path-not-mapped
```

## Done

2026-11-27, commit `1723dd25` (docs `eb113c9b`, plant `b4fdc905`).
`pod_actions_store::{self_uses, SELF_PREFIX, SelfFault}` and
`Error::SelfUses { uses, fault }`; `resolve` follows a `$/PATH` of a
composite action at each depth; the call is C982. New tests
`store::uses::tests::a_uses_of_the_repository_of_its_action`,
`store::tests::asks::a_uses_of_the_repository_of_its_action_takes_its_ref`.
The plant `actions-store-self-path-not-mapped` is caught. `cargo test -p pod-actions-store --all-features`: 30 unit tests, 5 git tests, 1 doc test passed, 1 live test ignored; clippy clean.
Breaking for podrunner: `Error` has the new variant `SelfUses` (a match
with no `_` arm breaks); the arm `(Error::Uses { uses }, _) if
is_self(uses)` of `with_fix` in
`PodUtils/podrunner:crates/podrunner/src/run_local/actions.rs` no longer matches, as a
`$/PATH` gives `Error::SelfUses`; `self_path` and `self_uses` of
`PodUtils/podrunner:crates/podrunner-local/src/store.rs` can take
`pod_actions_store::self_uses`.

# T-1655: `pod-manual`: `pager::tests::pager_false_writes_the_text_with_no_pager_after_one_line` writes no text in the i686 nightly job

**Source:** `nightly.yml` 46411305575 at `04c5d29d` (2026-11-30, the jobs `cross`), job `cross (i686-unknown-linux-musl)`.
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The test of T-1412 fails in the i686 job `cross` of the nightly. The
other jobs pass it. The lines:

```text
panicked at crates/pod-manual/src/pager/tests.rs:177:5:
assertion `left == right` failed
  left: ""
 right: "line 0\nline 1\nline 2\n...
```

The fallback for a pager that fails at once (`PAGER=false`) wrote nothing
in that job.

## Premise

- Read: the log of the i686 job.
- Not measured: whether the failure comes again in the next nightly;
  the time or the order of the spawn of `false` under the emulator.

## Approach

1. Read the next nightly runs. Record whether the i686 job fails on the
   test each time.
2. Find the step of `show_with` that loses the text when the pager ends
   before it reads (a race of the pipe, or a time limit that the emulator
   reaches). Fix the code, or give the test a bound that the emulator
   meets (`pod-testkit` `host::emulated()`).

## Prove

```sh
cargo test -p pod-manual --all-features --lib pager::tests
```

## Done

2026-12-02, commit 832acff. The nightly runs: 46411305575 (2026-11-30)
failed the test in the i686 job only; 46725371411 (2026-12-01) passed it in
each job of `cross`, i686 too. The i686 job runs the test at native speed
(0.08 s), so the cause is not the emulator, and the ruling "Emulated
nightly jobs" does not apply. The cause is a race of `run_program`: after
the end of the pager it counted the bytes in the pipe one time
(`FIONREAD`), then closed its second read end. A write of the feed thread
between the count and the close found a reader, so the count was 0, the
write passed, and the failed pager was taken as one that read all of the
text: no text. Now the probe reads the pipe to the end of its input after
the end of the program, so each byte that the program did not read is
counted, on each system (Windows too). Tests:
`a_text_that_comes_after_the_end_of_the_pager_is_not_read` (the feed after
the end of the pager, and its control) and
`pager_false_writes_the_text_each_time` (20 runs).
`cargo test -p pod-manual --all-features`: 79 unit tests and 13 tests of
`tests/clap.rs` passed; clippy clean. The plant
`manual-t1412-failed-pager-hides-text` is caught. Not measured: the next
nightly with the fix; the race window cannot be made on demand.

# T-1662: `pod-converge`: a manifest, plan and diff engine of four classes for podinit and its siblings (GitHub #275)

**Source:** GitHub #275 (the owner, 2026-11-28).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** L
**Status:** open

## Problem

podinit, podinfo and podnode need one convergence that is idempotent:
`diff == plan`. The ask: a new crate `pod-converge` with four classes:

- A, ManagedFiles: exact `(path, mode, owner, sha256)` and `(path,
  target)` symlinks; `diff(manifest_before, manifest_after)` equals the
  dry-run plan.
- B, GeneratedOnce: `(path, mode, owner, exists)` at the first apply,
  then the same SHA-256 at each apply (keys, `warp.json`, swap files).
- C, ResourceEffects: typed `probe()`, `plan()` and `apply()` (packages,
  accounts, disks, OCI pins, units, kernel parameters), with `live` and
  `pending_reboot`, so that a second apply before a reboot plans nothing.
- D, ProtectedOperatorFiles: hash checks that operator files
  (`~/.ssh/authorized_keys`, `~/.bashrc`) do not change across
  `[apply, apply, remove, purge, apply]`.

Also: `is_ours` matchers on `pod-beneath` (`openat2`) with a table of
negative tests, a teardown in order that continues on an error
(`remove`, `purge`), and `receipt.json` only when the plan was not empty.
Acceptance: the cycle above with `diff == plan`, an empty second plan, no
change of class D, and `is_ours` refuses symlinks and neighbour paths; a
static musl build for x86_64 and aarch64.

## Premise

- Read: the body of GitHub #275; `crates/pod-beneath` exists.
- Not read: PodUtils/podinit#1, #2, PodUtils/podnode#2,
  PodUtils/podrunner#363.

## Approach

1. Read the asks of podinit and podnode; write the design of the crate in
   `docs/design.md`, section 4, with the classes and their tests.
2. Build the crate in steps: class A and the plan, then B, D and C.

## Prove

```sh
cargo todo check
```

# T-1663: `pod-sysinfo`: the census of the OS, the hardware, the disks, cgroup `memory.low` and the listeners, in Rust alone (GitHub #275)

**Source:** GitHub #275 (the owner, 2026-11-28).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** L
**Status:** open

## Problem

The ask: a new crate `pod-sysinfo` with:

- Detectors of the distribution and the package manager (`apt`, `dnf`,
  `apk`, `pacman`, `xbps`), the init system (`systemd`, `openrc`,
  `runit`, none), the boot loader (`grub2`, `grubby`, `systemd-boot`) and
  the initramfs (`initramfs-tools`, `dracut`, `mkinitcpio`, `mkinitfs`).
- A census of CPU, RAM, GPU or NPU, `/dev/kvm` and `mountinfo` (`tmpfs`,
  `zram`, `btrfs`, `xfs`, `/mnt/wslg`, `FICLONE`), and a guard of a blank
  disk: an `O_EXCL` open, empty `/sys/block/DEV/holders`, no superblock or
  signature, the first 16 MiB all zero, and no flag to go around it.
- A walk of the cgroup v2 ancestors that reads `memory.low` along the
  chain and gives the protection that the kernel applies.
- An audit of the listeners from `/proc/net/{tcp,tcp6,udp,udp6,raw,raw6,sctp,unix}`
  and `NETLINK_SOCK_DIAG`, with a loopback allowlist (`127.0.0.0/8`,
  `::1`), the abstract Unix sockets, the owner of each socket (inode, PID,
  executable), and `Verdict::Skip` with no `/proc`.

Acceptance: the guard refuses a mounted disk, a disk with holders, magic
bytes and a non-zero byte in the first 16 MiB, and takes an all-zero
unmounted loop device; the audit catches a bind that is not loopback; a
static musl build for x86_64 and aarch64 with no external program.

## Premise

- Read: the body of GitHub #275.
- Read: PodUtils/podstat#4 (COORD-001 of podstat): podstat has `PodUtils/podstat:crates/podstat-sysinfo` (Netlink `RTM_GETLINK`, `RTM_GETADDR`, `RTM_GETROUTE`; `/proc/stat`, `/proc/schedstat` v15 to v17, PSI, `/proc/diskstats`, `statvfs`, the unmounted block devices, zswap, a `/dev/kmsg` watchdog). It is a candidate source of this crate: read it before the design. Not read: its code.
- Not read: what `pod-hostprobe` already reads of the host (a part of the
  census can go there, the ruling "Shared code").

## Approach

1. Read `pod-hostprobe` and give each part of the ask to the crate that
   holds its kind of fact; write the rest in `docs/design.md`, section 4.
2. Build the guard of a blank disk first (it stops a loss of data), then
   the listeners, the cgroup walk and the detectors.

### The state of the work

- Done (reading only, no code): `pod-hostprobe` reads the cgroup
  mounts of `mountinfo` (`usage::mounts`, with a private `unescape`),
  the resolver, the routes and the DMI cloud (`net`); it has no census of
  the OS, the CPU, the RAM, the GPU, the disks or the listeners.
  `pod-testkit::listener` reads `/proc/net/tcp` for one test only.
  `PodUtils/podstat:crates/podstat-sysinfo/src/hostinfo.rs` has pure
  parsers of `/etc/os-release` and `/proc/cpuinfo` (x86_64 and aarch64,
  with the table of the ARM implementers) and a detector of the
  virtualization (0BSD; a candidate source).
- The plan of the crate: a new crate `pod-sysinfo` (the name is held in
  `docs/design.md`, section 4), Linux only for the host readers, with
  pure parsers on each target; deps `pod-core` (typed failures) and
  `linux-raw-sys` (`O_EXCL` of each architecture); no unsafe code (std
  `custom_flags`, `FileTypeExt::is_block_device`, `/sys/block/DEV/size`
  for the size). The guard of a blank disk returns the open `File` with
  the `O_EXCL` claim, so that the caller writes through the same claim.
  It refuses: not a block device, an `O_EXCL` open that fails, a
  `MAJ:MIN` of the disk or of a partition in `mountinfo` or in
  `/proc/swaps`, an entry in a `holders` directory of the disk or of a
  partition, a named signature (MBR, GPT, ext, XFS, btrfs, LUKS, swap,
  LVM, ISO 9660), a non-zero byte in the first 16 MiB or in the last
  1 MiB. The loop test runs as root with `losetup`, else prints `skip:`.
- Left: all the code; the call in `docs/decisions.md` (the next free call: a new
  crate, not a module of `pod-hostprobe`); the row of `docs/design.md`,
  M8; `Cargo.toml`, `README.md`, `LICENSE`, the static probes and
  `scripts/check-probe.py`; one copy of the `mountinfo` unescape
  (`pod-hostprobe::usage::mounts` and the new crate); the merge of the
  parsers of `podstat-sysinfo` (a COORD issue to podstat).
- Next step: write the guard of a blank disk with its pure judge and its
  fixtures, then the OS, the hardware and `mountinfo`.

## Prove

```sh
cargo todo check
```

# T-1664: `pod-broker`: the swap of a secret held to its host, port, path and header; no redirect; one name across CONNECT, SNI and Host; a pinned resolve; a streamed scrub (GitHub #276)

**Source:** GitHub #276 (the owner, 2026-11-28), part 1.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The ask, for `pod-broker`:

- Hold each swap of a placeholder for a secret to `(host, port,
  path_prefix, exact_header_name)`.
- Follow no redirect (301, 302, 303, 307, 308) of a host with a swapped
  secret.
- Refuse with 403 when the target of `CONNECT`, the TLS SNI and the HTTP
  `Host` or `:authority` are not the same bytes.
- Resolve once and pin; refuse RFC 1918, loopback, link-local and the
  metadata address `169.254.169.254`, CGNAT, ULA, IPv4-mapped IPv6
  (`::ffff:0:0/96`) and NAT64 (`64:ff9b::/96`) before the connect.
- Remove `Accept-Encoding` on a flow that the broker reads, and scrub the
  response with a window of `max_secret_len - 1` bytes across chunks.
- Open TLS (with an in-memory CA of each box) only for the hosts of a
  swap or a path filter; pass the other allowed TLS hosts as they are.

Acceptance: a mismatch gives 403; a 302 of a secret host never forwards
the secret; a secret split across two chunks of 4 bytes is scrubbed;
`::ffff:127.0.0.1` and `64:ff9b::a9fe:a9fe` are refused.

## Premise

- Read: the body of GitHub #276; the files of `crates/pod-broker/src`.
- Not read: which of these rules the broker already applies (`deny.rs`,
  `replace.rs`, `target.rs`, `tls_end.rs`).

## Approach

1. Read each rule against the code, and write a test for each rule of the
   acceptance.
2. Fix each rule that a test shows missing, one commit for each.

## Prove

```sh
cargo test -p pod-broker --all-features
```

## Done

2026-12-04, commits `ae22df27` to `1e149d96` (calls C1640 to C1642). Each rule of GitHub #276, part 1,
read against `crates/pod-broker/src`, with a test for each rule of the acceptance:

- One name across the CONNECT, the SNI and the `Host` (fixed): a mismatch gets 403, not 421, on the
  CONNECT, on a plain request and inside a tunnel of the TLS end; a CONNECT of a name with no SNI gets
  403 (C1640). Tests: `answers.rs::a_host_that_differs_from_the_target_gets_403`,
  `tls_swap.rs::a_host_or_an_sni_that_is_not_the_connect_target_gets_403`,
  `tls_end::tests::the_sni_must_name_the_connect_target`.
- The bounds of a swap (new): the optional keys `ports`, `paths` and `headers` of a credential of
  `broker-policy.v1` (rows `next` of `schemas/CHANGES.md`); a key that is not given keeps the meaning of
  v1; `host`, the framing headers and `proxy-authorization` take no swap (C1641). The narrow defaults
  wait for `broker-policy.v2` (T-2980). Tests: `tls_scope.rs::a_swap_holds_to_the_port_of_its_credential`,
  `a_swap_holds_to_the_path_prefix_of_its_credential`,
  `a_swap_in_a_header_holds_to_the_names_of_its_credential`,
  `credentials::tests::a_credential_with_no_headers_takes_each_header_but_the_ones_of_the_broker`.
- No redirect, the pinned resolve, the denies of an IPv4 address inside an IPv6 address, the removal of
  `Accept-Encoding` and the streamed scrub were there (C1642). Tests:
  `tls_scope.rs::a_redirect_of_a_host_of_a_credential_never_carries_the_value_on`,
  `resolve_once.rs::an_ipv4_address_inside_an_ipv6_answer_is_checked_before_the_dial`
  (`::ffff:127.0.0.1`, `64:ff9b::a9fe:a9fe`),
  `tls_scope.rs::a_value_split_over_answer_chunks_of_4_bytes_is_scrubbed`,
  `replace::tests::a_text_over_pieces_of_4_bytes_is_found_and_the_carry_stays_under_its_length`.
- The selective TLS end was there: it reads a tunnel only to a host and a port of a credential, or of a
  rule with a path.
- Plants: `broker-tls-no-sni-served`, `broker-swap-any-port`, `broker-swap-any-path`,
  `broker-swap-any-header`; `broker-tls-sni-not-checked`, `broker-tls-swap-for-any-host` and
  `broker-tls-answer-not-scrubbed` follow the code. `pod_core::http1::is_tchar` is public, and `pod-ws`
  takes it in place of its copy.

`cargo test -p pod-broker --all-features`: 131 passed. `cargo clippy -p pod-broker -p pod-core -p pod-ws
--all-targets --all-features -- -D warnings`: clean.

The hand-off line for podrunner (draft): "pod-broker: a mismatch of the CONNECT target, the SNI and the
`Host` gets 403 (was 421), and a CONNECT of a name needs an SNI; a credential takes the optional keys
`ports`, `paths` and `headers` to hold its swap (give `"ports": [443]` and `"headers": ["authorization"]`
for a bearer token); with no `headers`, the swap skips `host` and the framing headers (C1640, C1641)."

# T-2980: `broker-policy.v2`: the narrow defaults of a credential (port 443, the header `authorization`)

**Source:** T-1664 (GitHub #276, the owner, 2026-11-28), call C1641.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

T-1664 gave a credential the bounds `ports`, `paths` and `headers`. A
credential with no `ports` takes each port, and with no `headers` each
header: the meaning of `broker-policy.v1`. The owner's proposal holds each
swap to `(host, port, path_prefix, exact_header_name)`, so a policy that
names no bound gets a wide swap. The narrow defaults (443, `authorization`)
change the meaning of a credential of v1: the ruling "Schema ids" needs a
new id and a COORD issue `(to all)`.

## Premise

- Read: `crates/pod-broker/src/credentials.rs`, `schemas/CHANGES.md`, the
  ruling "Schema ids".
- Not read: the policies of podrunner (githome G-35) and their bounds.

## Approach

1. Ask podrunner by a COORD issue which ports and headers its credentials
   use.
2. Write `broker-policy.v2` (`schema` 2) with the defaults 443 and
   `authorization`, a row `new` of `schemas/CHANGES.md`, and the COORD issue
   `(to all)`; `pod-job` takes the new id in an offer.

## Prove

```sh
cargo test -p pod-broker --all-features
python3 -I scripts/check-schemas.py
```

# T-1665: `pod-broker`: a run under `DynamicUser=yes`, a control socket that checks `SO_PEERCRED`, and a socket of each box (GitHub #276)

**Source:** GitHub #276 (the owner, 2026-11-28), part 2.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** partial

## Problem

The ask: `pod-broker` runs under systemd `DynamicUser=yes` (`pod-gateway`)
with `Group=pod-egress`, `RuntimeDirectory=pod-gateway` and
`RuntimeDirectoryMode=0750`. It holds the upstream API keys by
`LoadCredential=` or by a `memfd` of `podkey` (PodUtils/podkey#1), never
readable by the host users `pod` or `podbox`. A control socket (`0660
pod-gateway:pod-egress`) checks the UID and GID of the caller with
`SO_PEERCRED`, and adds or removes the endpoints of a box at
`/run/pod-gateway/boxes/ID/{egress,gateway}.sock` (`0660`, a path of 100
bytes or less), each with its own CA and bearer token. Acceptance: a UID
that is not allowed is refused at the control socket; two boxes get
different CAs, tokens and sockets, and no read of the credentials of
`pod-gateway`.

## Premise

- Read: the body of GitHub #276.
- Read: `crates/pod-broker/src/control.rs` serves the control on
  `pod_control::unix`, which checks the uid of each peer by `SO_PEERCRED`
  (`pod_core::files::peer_ids`) and has no row of a gid.
- Read: `crates/pod-broker/src/credentials.rs` takes the secrets from the
  caller of `load`; `crates/pod-unit/src/systemd.rs` writes
  `DynamicUser=yes` and `LoadCredential=`, but no `Group=` and no
  `RuntimeDirectory=`.

## Approach

1. Read the control face and the credentials of the broker.
2. Add the check of `SO_PEERCRED` and the sockets of each box, with tests
   that run as two users where the host allows it.

State at the stop of the session (branch `w-sock`):

- Done: the code, the README, calls C1690, C1692 and C2185, the entries T-3080 and
  T-3081, four plants and a new patch of `broker-load-lower-tier`.
  `tests/boxes.rs` (5), `tests/box_peer.rs` (1, as root) and the library
  tests of `pod-control` (24) pass; clippy of both crates is clean.
- Checked on the test machine, as root: `cargo test -p pod-broker
  --all-features` and `cargo test -p pod-control --all-features` pass
  (`tests/box_peer.rs` ran), clippy of both crates and `cargo fmt --all
  --check` are clean, `pod-todo check` agrees, and the five plants
  (`control-gid-row-any`, `broker-box-remove-any-uid`,
  `broker-box-all-host-secrets`, `broker-box-path-unchecked`,
  `broker-load-lower-tier`) are caught.
- Left: the gateway socket of each box (T-3080) and the `pod-unit` keys with
  a lab run of the broker under `DynamicUser=yes` (T-3081). The entry stays
  `partial` until both are `done`.

## Prove

```sh
cargo test -p pod-broker --all-features
```

## Done

2026-12-05, the commits of the branch `w-sock` (T-1665). `pod-control`:
`Settings::gids` admits a peer by its primary gid of `SO_PEERCRED` when no
row of its uid names it (`Peer::gid`; call C1690). `pod-broker`:
`pod_broker::boxes` (Unix) with `BoxSettings` (root, sockets 0660,
directories 0750, the secrets of the host), `Broker::with_boxes`,
`Broker::add_box`, `Broker::remove_box`; the control rows `box-add` (master,
outlives) and `box-remove` (operate); `Broker::control` takes the uid of
the caller. A box is the job `box:ID` with a minted token (32 random bytes)
and its own CA when its policy has a credential; `ROOT/ID/egress.sock` is a
listener bound to the job; a path is at most 100 bytes; the uid of the
caller owns the box (call C2185). `Secrets::read_dir` reads the
credential files of the host (`LoadCredential=`); a box gets only the
secrets that its policy names, and `box-add` takes no secret value (call
C1692). README: "The sockets of the boxes (Unix)". No change of
`broker-policy.v1`.

- Tests: `tests/boxes.rs` (5): `two_boxes_get_their_own_token_ca_and_socket`
  (two tokens, two CAs, two sockets of 0660, the secret of the host at the
  far end and in no answer, the CA of one box refused for the other),
  `a_remove_a_drop_and_the_ttl_end_the_socket_and_its_directory`,
  `a_box_of_another_uid_is_refused_at_its_remove`,
  `a_bad_id_a_long_path_and_a_secret_in_the_params_are_refused`,
  `the_secrets_of_a_directory_are_read_without_their_line_end`;
  `tests/box_peer.rs`: `a_peer_is_checked_by_its_uid_and_its_primary_gid`
  (as root, a thread with another uid: no row is refused, a row of the gid
  adds a box, another uid of the group cannot remove it; else `skip:`);
  `pod-control` `a_peer_of_another_user_is_refused_unless_granted` takes the
  rows of the gid; `tests/control.rs` lists the two new rows by tier.
- Plants: `control-gid-row-any`, `broker-box-remove-any-uid`,
  `broker-box-all-host-secrets`, `broker-box-path-unchecked`.
- Not done here: `gateway.sock` waits for the translator (T-3080, after
  T-1666); `Group=` and `RuntimeDirectory=` in `pod-unit` and a lab run under
  a real `DynamicUser=yes` unit (T-3081).
- Hand-off (podrunner, draft): "pod-broker vX.Y.Z: a host that runs the
  broker as its own service adds `Broker::with_boxes(BoxSettings)` and rows
  of `pod_control::Settings::{uids,gids}` of the master tier for the users
  that start boxes; `box-add {box, ttl_s, policy}` gives the job `box:ID`,
  a token, `ROOT/ID/egress.sock` and the CA; `box-remove {box}` ends it.
  `Broker::control` takes the uid of the caller as a third argument. The
  secrets come from `Secrets::read_dir($CREDENTIALS_DIRECTORY)`, never from
  the caller."

# T-1666: An inference translator in Rust for `/v1/messages`, `/v1/responses`, `/v1/chat/completions` and `/v1/models` (GitHub #276)

**Source:** GitHub #276 (the owner, 2026-11-28), part 3.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** L
**Status:** open

## Problem

The ask: a static HTTP and SSE translator in Rust (less than 15 MiB RSS),
`pod-inference` or `pod-broker::inference`, between `/v1/messages`
(Anthropic), `/v1/responses` (OpenAI Responses, Codex CLI 0.166 and
later), `/v1/chat/completions` and `/v1/models`, in place of a Python
LiteLLM stack. It removes the fields `api_base`, `base_url`, `api_key`
and `extra_headers` of the client, checks a bearer token of each box,
holds `BODY_MAX` (16 MiB by default) and quotas of tokens, requests per
minute and cost, and passes SSE as a stream. Acceptance: valid streamed
answers for fixtures of the three wires, under 15 MiB RSS, with the
injected fields removed.

## Premise

- Read: the body of GitHub #276.
- Not read: the wires of the three APIs; whether a crate of podcrates
  speaks one of them.

## Approach

1. Write the design (one crate or a module of `pod-broker`) in
   `docs/design.md`, section 4, with the fixtures of each wire.
2. Build the translator after T-1664 and T-1665, on their checks.

## Prove

```sh
cargo todo check
```

# T-1667: `pod-unit`: OpenRC, runit and s6 services; systemd `.mount`, `.swap` and drop-ins; an nftables unit with no cycle; an fstab block; a `restorecon` hook (GitHub #277)

**Source:** GitHub #277 (the owner, 2026-11-28), part 1.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

The ask, for `pod-unit`:

- Services of OpenRC (`/etc/init.d/*`), runit and s6 beside systemd.
- systemd `.mount`, `.swap` and drop-in (`.d/*.conf`) units, and a unit
  `podinit-nftables.service` with no cycle (`DefaultDependencies=no`,
  `After=local-fs.target nftables.service`, `Before=network-pre.target`,
  `Wants=network-pre.target`; never after `firewalld.service`, never
  `flush ruleset`), and a marked block of `/etc/fstab` for OpenRC hosts.
- An optional SELinux `restorecon -F` after an install of binaries and
  units on a host that enforces SELinux.

Acceptance: units that pass a lint (`systemd-analyze verify` for the
systemd ones) and golden tests for systemd, OpenRC and runit.

## Premise

- Read: the body of GitHub #277; the files of `crates/pod-unit/src`. The
  issue says that `pod-unit` renders only systemd services; the crate has
  `launchd.rs`, `windows.rs` and `cron.rs` too.
- Not read: the needs of podinit (PodUtils/podinit#4).
- The work of branch `wip/lead` (commits e4a64331, aac62b15, 8f443eda,
  c15b4bbc, with the record commit aeebcd0c) is not on `main`. It adds
  `openrc.rs`, `runit.rs`, `s6.rs`, `svdir.rs`, `mount.rs`, `dropin.rs`,
  `nftables.rs`, `fstab.rs` and `install` hooks to `pod-unit` (about 1000
  lines under `crates/pod-unit`, with 8 golden files, `tests/inits.rs`,
  `tests/units.rs`, `tests/install_system.rs`) and 11 plants. The crate
  files that `main` changed since the branch point (`model.rs`,
  `systemd.rs`) merge with no conflict. The branch ran `cargo test -p
  pod-unit --all-features` and clippy; the whole workspace check was not
  run. A trial merge of the branch conflicts only in record files (see
  T-1669). Plan: merge the branch once for T-1667, T-1668 and T-1669
  (`git merge --no-ff origin/wip/lead`), build `pod-unit` and run its
  tests first (main's `install_ways.rs` and `service.rs` are new since
  the branch point, so a compile error is possible). Renumber the call
  C1681 and C1682 (calls of the relays on `main`) to the next free calls,
  in the decisions rows and in `crates/pod-unit/README.md`; renumber the
  entry T-3060 of the branch (T-3060 is a `pod-offline` entry on `main`)
  with `cargo todo next`, and the reference in the README of `pod-unit`.

## Approach

1. Add each init system as a renderer of the model of
   `crates/pod-unit/src/model.rs`, with golden tests.
2. Add the systemd unit kinds and the fstab block, then the hook.

## Prove

```sh
cargo test -p pod-unit --all-features
```

# T-1668: The installers: a body that runs only when the stream is whole, a check of the binary before it runs, a check of a signed offline bundle, a check of secret files (GitHub #277)

**Source:** GitHub #277 (the owner, 2026-11-28), part 2.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The ask, for `scripts/install/core.sh` and `scripts/install/core-net.sh`:

- Wrap the body in `main() { ... }; main "$@"`, so that a cut
  `curl | sh` stream never runs a part.
- Check the pins (architecture to SHA-256 and size) before the binary
  runs (`--version`); check `SHA256SUMS.sigstore.json` of an offline
  bundle before a safe extract (`--no-same-owner`, `</dev/null`).
- A POSIX helper that refuses a secret file with `mode & 0o077` not 0 or
  a symlink.

Acceptance: an installer cut at each byte before the last `main "$@"`
line does nothing; a binary with one changed byte fails before `execve`.

## Premise

- Read: the body of GitHub #277; the head of `scripts/install/core.sh`:
  a file must agree with its pin before it runs, and a project installer
  calls `inst_main "$@"` as its last line.
- Not measured: a cut of a stamped installer at each byte.
- The work of branch `wip/lead` (commits a1be3b2c, f704d6bd, c82c29df) is
  not on `main`. It changes `scripts/install/core.sh`, `core-net.sh`,
  `pins.py`, `podlab.sh`, `test.sh`, `test-cases.sh`, adds `core-files.sh`
  and `test-guards.sh`, nine plants and `docs/install.md`; no file of
  `scripts/install` changed on `main` since the branch point. The branch
  ran `scripts/install/test.sh` (35 passed, 2 skipped, no `podlab`) and
  `--case lint` with shellcheck. Plan: merge with the rest of `wip/lead`
  (see T-1667). Keep the list of `shellcheck` files of
  `scripts/agent/check.sh` from the branch (the one conflict there) and
  add the new files of `main`, if any. Renumber the entry T-3061 of the
  branch (T-3061 is a `pod-offline` entry on `main`) with `cargo todo
  next`; the calls C1710 to C1712 are free on `main`, and may stay.

## Approach

1. Write the test of a cut at each byte (`scripts/install/test-cases.sh`)
   and of a changed byte; fix what it shows.
2. Add the check of the offline bundle and the helper of secret files.

## Prove

```sh
sh scripts/install/test.sh
```

# T-1669: `pod-release`: a CA bundle of the host or of `--ca-bundle` for a proxy that opens TLS, with no switch that turns the check off (GitHub #277)

**Source:** GitHub #277 (the owner, 2026-11-28), part 3. The rollback floor of the same part is T-830.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The ask: `pod-release` takes a custom or corporate CA bundle
(`SSL_CERT_FILE`, or an explicit `--ca-bundle`) for a host behind a
proxy that opens TLS (L3), and never turns the check of TLS off. The
other half of the part, a signed floor of the version that refuses an
older signed release, is T-830.

## Premise

- Read: the body of GitHub #277. `crates/pod-tls/src/env_bundle.rs` reads
  `SSL_CERT_FILE`.
- Not read: whether the client of `pod-release` takes the bundle of
  `pod-tls`.
- The work of branch `wip/lead` (commits 421ea03d, 64c9f2be, 2e816e0b) is
  not on `main`. It changes `crates/pod-release/src/fetch.rs` (one commit
  of `main` touches it: no conflict), `tool/download.rs`, `Cargo.toml`
  (`rcgen` as a dev-dependency), the README, `pod-tls/src/env_bundle.rs`,
  and adds `tests/ca_bundle.rs` (145 lines) and the plant
  `release-plain-http-any-host`. The branch ran `cargo test -p
  pod-release -p pod-tls --all-features` (0 failed) and clippy. Plan:
  merge with the rest of `wip/lead` (see T-1667). The merge conflicts only
  in `TODO/INDEX.md`, `docs/HANDOFF.md`, `docs/decisions.md`,
  `docs/design.md` and `scripts/agent/check.sh`: keep both sides, take
  each entry whole from the branch, then run `cargo todo counts` and
  `cargo todo check`. The calls C1670 and C1671 are free on `main` and may
  stay. Regenerate `Cargo.lock` after the merge (`rcgen`).

## Approach

1. Read the client of `pod-release`. When it takes the trust of
   `pod-tls`, write a test with a bundle in `SSL_CERT_FILE` and close the
   entry. Else make it take that trust and add `--ca-bundle`.

## Prove

```sh
cargo test -p pod-release --all-features
```

# T-1671: A distribution of PodUtils, its own kernel and userland for each rung of podvm: a new sibling project (GitHub #278)

**Source:** GitHub #278 (the owner, 2026-11-28); the ruling "Q26: the proposals #275 to #278" (2026-12-01).
**Category:** research
**Milestone:** M8
**Priority:** P3
**Effort:** L
**Status:** done

## Problem

The proposal: a new sibling project (the working name `podos`) that
builds one distribution, its own kernel and userland from one source,
for each way that PodUtils runs a kernel. podvm picks how to run it,
podinit installs it, podnode keeps it current. The parts: one kernel tree
with several targets (native x86_64 and arm64, also the KVM guest; a PVM
guest and host from `virt-pvm/linux` branch `pvm-612`; `ARCH=um` with the
fixes of `flyinghorse0510/pocket_vm`; a WebAssembly target, not
researched); tuning built in (zstd and zsmalloc for zswap, BBR and
`sch_fq`, MGLRU, THP `madvise`); one userland as two images that share
base layers (a trusted host image and the untrusted `agent-box`); OCI,
erofs and ext4 forms from one build; publication as in GitHub #236
(ghcr.io, SHA-256, attested, reproducible). The limits that the issue
gives: written from limited knowledge; PVM is out of tree; each number
comes from one guest of 2 vCPU and 3.8 GB.

## Premise

- Read: the body of GitHub #278.
- The owner (2026-12-01): #278 is a project of its own.
- Not read: the references of the issue (Azathothas/ToolKit#46, #47,
  PodUtils/podinit#4 to #7, PodUtils/podvm#715).

## Approach

1. When the repository of the project exists, open a COORD issue to it
   with this proposal and the crates of podcrates that it can take
   (`pod-guest`, `pod-oci`, `pod-rootfs`).
2. Each ask of that project to podcrates becomes an entry here.

## Prove

```sh
cargo todo check
```

## Start condition

The owner creates the repository of the project and gives its ruling of the scope.

## Done

2026-12-01, this commit. `PodUtils/podos` exists, GitHub #278 transferred to
`PodUtils/podos#1` (marked `deleted` in `TODO/github.txt` and
`TODO/issues.md`, as #107 -> `PodUtils/podswarm#1`), and crate `podos` is
reserved on crates.io at `0.0.0` with Trusted Publishing enabled. Each ask
of `PodUtils/podos` to podcrates becomes a new entry here.

# T-1695: `pod-unit`: `Unit::state_dir` takes 64 characters while `Unit::name` takes 200 (PodUtils/podssh#369, ask 2)

**Source:** PodUtils/podssh#369 (COORD-156 of podssh, PodUtils/podssh@T-820), ask 2 (optional).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`Unit::name` takes up to `Unit::NAME_MAX` (200) characters; the check of
the state directory takes `NAME_SHORT` (64), so a long valid unit name
cannot be its `StateDirectory=`. The ask: check the state directory
against `Unit::NAME_MAX`, or make both agree.

## Premise

- Read: the body of PodUtils/podssh#369; `crates/pod-unit/src/model.rs`
  (`NAME_MAX` is 200; the check of the state directory uses
  `NAME_SHORT`, 64).

## Approach

Check the state directory against `Unit::NAME_MAX`, with a test of a
name of 200 characters. Answer PodUtils/podssh#369 with the tag.

## Prove

```sh
cargo test -p pod-unit --all-features
```

## Done

2026-12-02. Commit: see `git log` for T-1695.

- `Unit::check` takes a state directory of 1 to `Unit::NAME_MAX` (200)
  bytes of `A-Z a-z 0-9 _ . -`, as the name. The name of a secret keeps its
  bound of 64. The refusal says "give 1 to 200 of ...".
- `@` stays out of the state directory: the name takes it for a template
  unit of systemd, and podssh's state directories have none.
- Test: `a_state_directory_takes_the_bound_of_the_name`
  (`crates/pod-unit/tests/forms.rs`: a name of 200 bytes is its own
  `StateDirectory=`); `a_long_name_renders_for_each_manager_up_to_its_bound`
  refuses 201 bytes.
- Plant `scripts/plants/unit-t1695-state-dir-short-bound.plant`: run by
  hand in this worktree: caught.
- `cargo test -p pod-unit --all-features`: 63 passed, 0 failed. `cargo
  clippy -p pod-unit --all-targets --all-features -- -D warnings` and
  `cargo fmt --all --check`: clean.

# T-1733: `pod-actions-workflow`: an error of evaluation of one job ends that job with a reason, not the run (PodUtils/podrunner#383)

**Source:** PodUtils/podrunner#383 (COORD-151 of podrunner; author of the team; podrunner T-743, blocked on it).
**Category:** feature
**Milestone:** M8
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

`Run::expand` fails the whole run when the evaluation of one job fails,
and podrunner then exits 76. GitHub fails only that job and goes on with
the others. A dry run of podrunner has no outputs of jobs and stops the
same way at `fromJSON(needs.X.outputs.Y)`.

## Premise

- Read: PodUtils/podrunner#383; `crates/pod-actions-workflow/src/expand.rs`
  (`Run::expand`, the record of the end of a job).
- Not measured: each error of `expand_node` that belongs to one job.

## Approach

1. `Run::fail(job, reason)`: end one waiting job with the result
   `failure` and a reason; each job that needs it is skipped, as GitHub
   does, and each other job goes on.
2. Or an `Outcome` of `expand` that carries the failed job apart from the
   others; take the one form that fits the state machine of `Run`.
3. Tests: one job with an error of evaluation, a job that needs it, and
   an independent job; a dry run with no outputs.
4. Answer PodUtils/podrunner#383 with the tag that has it.

## Prove

```sh
cargo test -p pod-actions-workflow --all-features
```

## Done

2026-12-02, commits 54e6b7d, 5fa8957 and 1920a9b. The form is
`Run::stop(job, result, reason) -> Result<Ended, Error>`, not an
`Outcome` of `expand`: a dry run of podrunner needs `skipped`, and only the
caller knows which result it needs. An error of `Run::expand` that is not
`ErrorKind::Usage` changes nothing, so the job still waits; `stop` ends a
waiting job whose needs are done with `failure`, `cancelled` or `skipped`
(no `success`: the job did not run) through the same end as `finish`, so the
end of the last job of a called workflow ends its call. A job that needs it
sees the result: the default `success()` skips it, `always()` and
`failure()` run it, as GitHub does; each other job goes on. `Ended` shows
as `failure JOB: REASON` and `skipped JOB: a dry run has no outputs`.
`plan` does not change: it stays the check that fails at the first error.
Tests: `tests/stop.rs` (an error of one job, the jobs after it and an
independent job; a dry run with no outputs and the control with outputs;
the refusals of `stop`; a stopped job of a called workflow).
`cargo test -p pod-actions-workflow --all-features`: each test passed;
clippy clean. The plant `actions-workflow-stop-leaves-the-call` is caught.
The answer of PodUtils/podrunner#383 waits for the tag. T-1780 is the
finding of an error of the outputs of a call.

# T-1780: `pod-actions-workflow`: an error of the outputs of a called workflow leaves its call running, and the run never ends

**Source:** the work of T-1733 (a probe of `Run::finish`).
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

When the last job of a called workflow ends, `Run::end` evaluates
`on.workflow_call.outputs` (`end_scope`). When that evaluation fails (for
example `value: ${{ fromJSON('{') }}`), `finish`, `expand` (a skip) or
`stop` gives the error, but the job is already done and the calling job
stays `Calling`: `ready()` is empty and `is_finished()` is false. A caller
such as podrunner then waits for no job or exits.

## Premise

- Measured: a probe test with a call whose output does not evaluate:
  `finish("call/inner")` gave `InCalled { uses, Expression(Json(..)) }`,
  then `ready` was `[]`, `is_finished` false and `result("call")` none.
- Read: `Run::end` and `Run::end_scope` of
  `crates/pod-actions-workflow/src/expand.rs`.
- Not measured: what GitHub shows for an output of a called workflow
  that does not evaluate (the calling job fails, as for each other error of
  a job).

## Approach

1. In `Run::end`, an error of `end_scope` ends the scope with `failure`
   and no outputs, and the end goes on to the calling job, so the run
   goes on.
2. Give the error to the caller as the reason of the end of the calling
   job (an `Ended` of `failure CALLER: REASON`), not as an error of the
   call of `finish`, `expand` or `stop` for a different job.
3. Tests: the probe above ends with `call` failed and the job after it
   expanded; a plant that keeps the old stall.

## Prove

```sh
cargo test -p pod-actions-workflow --all-features --test stop
```

## Done

2026-12-02, commit `213eac1`. `Run::end` of
`crates/pod-actions-workflow/src/expand.rs` ends a scope whose outputs do
not evaluate with `failure` and no outputs, keeps the error (with the
`uses` of the call) on the scope, and goes on to the calling job. When the
calling job ends, the run keeps an `Ended` of `failure CALLER: ERROR` (the
errors of its cells, joined by "; "). The new `Run::take_ended()` gives
each such `Ended` once; `finish`, `expand` and `stop` of the last called
job give no error for it. The README and `docs/releases/v0.88.0.md` name
`take_ended`. The test
`an_output_of_a_call_that_does_not_evaluate_fails_the_call_and_the_run_goes_on`
of `tests/stop.rs` is the probe of the Premise: `finish("call/inner")` is
`Ok`, `result("call")` is `failure`, `take_ended` gives one line that
names `./.github/workflows/c.yml` and then none, and the run ends with
`skipped next` and `run after`. The plant
`actions-workflow-call-output-error-stalls` (the old `?`) is caught; the
patch of `actions-workflow-call-outputs-dropped` is rebuilt on the new
lines and is caught. `expand.rs` has 499 lines.

```sh
cargo test -p pod-actions-workflow --all-features --test stop
sh scripts/plant-each.sh actions-workflow-call-output-error-stalls
```

# T-1861: `pod-release` and the release index: the release tags `NAME-VERSION` of static-pkgs (PodUtils/static-pkgs#3)

**Source:** PodUtils/static-pkgs#3 (COORD-002 of static-pkgs; author of the team); the owner's ruling "static-pkgs: scope and signatures".
**Category:** feature
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A release of static-pkgs is the tag `NAME-VERSION` (or `NAME-VERSION.N`):
`qemu-11.1.3.1`, `node-26.14.0`. Three places refuse a tag that does not
start with `v` or a digit: `TAG` of `scripts/release-index.py`, the
`pattern` of `version` in `schemas/release-index.v1.schema.json`, and
`valid_tag` of `crates/pod-release/src/version.rs` (`Index::validate`,
`verify --tag`, `tags_of_api`). static-pkgs ships no `release-index.json`
until a tag takes its form.

## Premise

- Read: PodUtils/static-pkgs#3.

## Approach

1. Take `^[a-z][a-z0-9-]*-[0-9][0-9A-Za-z.+-]*$` beside the form of
   today, at most 64 characters, no `..`, in the three places.
2. Keep the identity rule of `Index::signed_as` (`release.yml` at
   `refs/tags/NAME-VERSION`).
3. A schema change follows `schemas/CHANGES.md`; the tests of each place.

## Prove

```sh
cargo test -p pod-release --all-features
python3 -I scripts/release-index.py --self-test
python3 -I scripts/check-schemas.py
```

## Done

2026-12-02, commits `a216693`, `589d665` and the schema commit `99c953d`. `valid_tag` of `crates/pod-release/src/version.rs` takes `NAME-VERSION` (`^[a-z][a-z0-9-]*-[0-9][0-9A-Za-z.+-]*$`) beside `vVERSION`, at most 64 characters and no `..`; `Index::check`, `verify --tag`, `tags_of_api` and `tags_of_atom` follow it. `Index::signed_as` is unchanged; `Version::of_tag` stays `vVERSION`, so the self-update takes no tag of static-pkgs (call C1052). `TAG` of `scripts/release-index.py` is a full match of the two forms (a line end after a tag no longer passes, a fix in place). `schemas/release-index.v1.schema.json`: the `pattern` of `version` has the second form and `maxLength` 64; `schemas/CHANGES.md` has the row `added` of `next`. Tests: `version::tests::a_tag_of_static_pkgs_is_a_tag`, `index::tests::an_index_of_a_tag_of_static_pkgs_is_read` (the schema, `read` and `signed_as` at `refs/tags/qemu-11.1.3.1`), the self-test of `release-index.py` (three tags of static-pkgs, four bad tags), `check-schemas.py` (13 schemas agree), and the plant `release-t1861-named-tag-refused`.

# T-1841: `scripts/ci/tpm-tests.sh` does not ask for the lines of the owner's password (T-1381), and the test of the simulator of the reference did not run

**Source:** T-1381, a finding.
**Category:** chore
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

T-1381 added `an_owner_with_a_password_makes_the_key_under_the_kept_storage_key`
to `crates/pod-tpm/tests/swtpm.rs` and `tests/mssim.rs`. Each prints two
lines ("with an owner's password and no kept storage key, one line said
both reasons"; "with an owner's password, the key was made under the
kept storage key and signed"). `scripts/ci/tpm-tests.sh` asks for each
line of the proof on each TPM, but not for these two, so a skip of the
test does not fail the lane. The test against swtpm passed on the host of
T-1381; the test against the simulator of the reference was not run
(`TPM2_HierarchyChangeAuth` and `TPM2_EvictControl` against it are not
measured).

## Premise

- Read: `scripts/ci/tpm-tests.sh` (the list of lines in its loop).
- Not measured: the simulator of the reference with the two commands.

## Approach

Add the two lines to the loop of `scripts/ci/tpm-tests.sh`, run the lane
(`sh scripts/ci/tpm-tests.sh`), and fix the test if the simulator answers
otherwise.

## Prove

```sh
sh scripts/ci/tpm-tests.sh
```

## Done

2026-12-02, commit 600b916. `scripts/ci/tpm-tests.sh` asks for the two lines of `an_owner_with_a_password_makes_the_key_under_the_kept_storage_key` on each TPM, so a skip of the test fails the lane. `sh scripts/ci/tpm-tests.sh` on Ubuntu 24.04 x86_64 (swtpm 0.7.3-0ubuntu5, libtpms 0.9.3-0ubuntu4, ms-tpm-20-ref at ee21db0, built in 18 s): exit 0; each of the two lines on swtpm and on ms-tpm-20-ref. `TPM2_HierarchyChangeAuth` and `TPM2_EvictControl` against the simulator of the reference answer as against swtpm: no change of the test.

# T-1920: `pod-tpm`: the harness of the simulator of the reference checks its command port and not its platform port, and one run of the lane waited 20 s for the platform port

**Source:** T-1340, a finding (a run of `scripts/ci/tpm-tests.sh`).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`sim::mssim` (`crates/pod-tpm/tests/sim/mod.rs`) starts the simulator of
the reference with `pod_testkit::listener::start`, which checks that the
simulator holds the command port. The platform port is the next port, and
nothing checks it: the harness connects to it until `START` (20 s). In one
run of `sh scripts/ci/tpm-tests.sh` on a loaded host (other builds, a
kill for lack of memory), `tests/mssim.rs`
`a_copy_of_the_key_file_does_not_load_in_another_tpm` failed with "the
simulator did not listen in time" and an empty log; the next run passed.
A port after the free port can be another process's, and a connection to
it is no proof that the simulator listens there.

## Premise

- Read: `crates/pod-tpm/tests/sim/mod.rs` (`mssim`, `wait_for`),
  `crates/pod-testkit/src/listener.rs` (`start`, `own_listener`).
- Not measured: why the platform port did not answer in that run (the
  log of the simulator was empty), and how often it fails.

## Approach

Check the platform port as the command port: `own_listener` of the child
at `port + 1` in the closure of `start`, so that a port pair that another
process holds takes a new port. Say the platform port in the failure. Run
`tests/mssim.rs` 20 times under load (`stress` of the CPU) and record the
count of failures.

## Prove

```sh
sh scripts/ci/tpm-tests.sh
```

## Done

2026-12-03, 0dee41f. `sim::mssim` (`crates/pod-tpm/tests/sim/mod.rs`)
waits in the closure of `pod_testkit::listener::start` until the child
itself holds the platform port (`own_listener` at `port + 1`). A child
that does not is killed, so `start` tries a new port pair; a command port
of 65535 has no platform port and takes a new pair too. The eprint line
and the final failure name the platform port and why. Test: the
simulator of the reference built from `ee21db0` with the bind to
127.0.0.1 of `scripts/ci/tpm-tests.sh`, `POD_TPM_TEST_MSSIM=required
cargo test -p pod-tpm --all-features --test mssim`: 8 passed; 20 runs
with six busy loops of the shell on four CPUs: 20 passed, 0 failed, no
new port pair needed. `cargo clippy -p pod-tpm --all-targets
--all-features -- -D warnings` passes. Not run here: the whole of
`sh scripts/ci/tpm-tests.sh` (it installs packages of Ubuntu as root and
builds the Go and tpm2-openssl parts, which this change does not touch).

# T-1971: `pod-unit`: the root check names Windows on each platform, and the probe runs `launchctl` on Linux (PodUtils/podnet#864)

**Source:** PodUtils/podnet#864 (COORD-163 of podnet, podnet@T-706 and podnet@T-708; author COLLABORATOR).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`install_system::need_admin` says "run it as root (such as with sudo), or as an administrator on Windows" on each platform. `install::probe` runs `launchctl print gui/UID` on Linux and joins its failure into the error of the probe.

## Premise

- Read: the ask.
- Not read: the code on `main`.

## Approach

1. Name only the current platform: the Windows words under `cfg(windows)`.
2. Probe `launchctl` only on `target_os = "macos"`.
3. A test of the words on Linux.

## Prove

```sh
cargo test -p pod-unit --all-features
```

## Done

2026-12-03, commit ac09680. `install_system::need_admin` says "run it as
root (such as with sudo)" on each platform but Windows, and "run it as an
administrator" on Windows. `install::probe` and `install::probe_system`
run `launchctl` on `target_os = "macos"` alone, so its fault is not in the
reasons of a probe on Linux (`probe_system` had the same defect: fixed in
place). Test: `the_root_check_and_the_probes_name_only_this_platform` in
`crates/pod-unit/tests/install_system.rs`; it and the adapted
`a_missing_program_is_said_in_the_words_of_the_system_alone` and
`a_form_of_the_user_alone_is_refused_for_the_system_and_a_probe_finds_the_manager`
failed on the code before the fix. `cargo test -p pod-unit --all-features`:
64 passed. Clippy with `-D warnings`: clean on Linux. Not run here: the
builds of Windows and macOS (CI runs them).

# T-2043: `pod-hostprobe`: parsers of the networks of a host: the nameservers of `resolv.conf`, the connected nets of the route tables, and the cloud by DMI (PodUtils/podnet#816 ask 3, PodUtils/podssh#381 ask 4)

**Source:** PodUtils/podnet#816 (COORD-148 of podnet, ask 3, podnet@T-635; author COLLABORATOR); PodUtils/podssh#381 (COORD-162 of podssh, ask 4, PodUtils/podssh@T-1095; author COLLABORATOR).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podnet: `podnet doctor --offline` prints the nameservers of `/etc/resolv.conf` in its row `local`. `pod-hostprobe` gives a count of the nameservers and of the default routes, but no list of addresses, so podnet reads the file itself. The ask: a function that gives the list (the addresses, in order, with the `search` and `options` lines if easy).

podssh: pure parsers of the connected networks of `/proc/net/route` and `/proc/net/ipv6_route`, of the `nameserver` lines of `resolv.conf`, and of the name of a cloud from the DMI files. podssh's copies are `PodUtils/podssh:crates/podssh-cli/src/routes_auto.rs` and `routes_auto_cloud.rs` (`dabbd0b`); `podssh-relay`'s `serve/ipv6.rs` parses `ipv6_route` too.

## Premise

- Read: both asks. `crates/pod-hostprobe/src/probes/network.rs:70` says "pub fn nameservers(text: &str) -> usize {": a count only. `default_v4` of the same file reads `/proc/net/route` for a default route alone.
- A second reader of the route table: `crates/pod-dns/src/route.rs:28` says "pub fn default_route_in(text: &str, ipv6: bool) -> bool {". No crate reads the DMI files.
- Not read: the copies of podssh and podnet.

## Approach

1. `pod_hostprobe::net::resolv(text) -> Resolv` (the `nameserver` addresses in order, the `search` names, the `options`); `p_resolver` counts from it.
2. `pod_hostprobe::net::routes_v4(text)` and `routes_v6(text)`: each connected net (destination, prefix, device, gateway, flags). `default_v4` and `pod_dns::route::default_route_in` use them, so one parser stays.
3. `pod_hostprobe::net::cloud(dmi_dir)`: the name of the cloud from `sys_vendor`, `product_name`, `bios_vendor` and `chassis_asset_tag`, by a table with the source of each row.
4. Table tests with texts of real hosts; no host file is read in a test.

## Prove

```sh
cargo test -p pod-hostprobe --all-features net
cargo test -p pod-dns --all-features route
```

## Done

2026-12-05, commit a1fc5799 and the next five (local branch `w-netp`). New module `pod_hostprobe::net` (`src/net.rs`, `src/net/cloud.rs`, `src/net/tests.rs`): `resolv(text) -> Resolv` (each `Nameserver { ip, zone }` in order, `search` of the last `search` or `domain` line, the words of each `options` line, `invalid`: the `nameserver` lines with no address; `used()` gives the first `MAXNS` = 3); `routes_v4(text)` and `routes_v6(text)` give each `Route { dest, prefix, gateway, device, flags, metric }`, with `is_default` (prefix 0, up, no reject) and `is_connected` (up, no next hop, no reject, cache or local entry, not `lo`), and `connected(&routes)`; `cloud::Dmi::read(dir)`, `Dmi::cloud()`, `Dmi::row()` and `cloud(dir)` by `cloud::TABLE` (18 rows, each with its source: AWS, GCP, Azure and OCI as podssh reads them, and nine clouds of `tools/ds-identify` of cloud-init). `probes::network::{nameservers, default_v4, default_v6}` and `pod_dns::route::default_route_in` use these parsers, so one parser of each file stays (call C1540: `pod-dns` takes `pod-hostprobe` on Linux alone). Tests: `net::tests::the_resolver_gives_the_nameservers_in_order_with_search_and_options`, `net::tests::a_malformed_nameserver_line_is_counted_and_passed_over`, `net::tests::the_routes_of_ipv4_give_the_connected_nets`, `net::tests::the_routes_of_ipv6_give_the_connected_nets`, `net::tests::the_dmi_files_name_the_cloud`, `net::tests::the_dmi_files_are_read_from_a_directory` (a directory of the test; no host file). `cargo test -p pod-hostprobe --all-features net` passes (12); `cargo test -p pod-dns --all-features route` passes (2); clippy of `pod-hostprobe`, `pod-dns` and `pod-link` with all targets and features is clean. Plants: `hostprobe-t2043-connected-keeps-local`, `hostprobe-t2043-zone-on-ipv4`, `hostprobe-t2043-mask-with-hole`, `hostprobe-t2043-hyperv-is-azure`; the patch of `hostprobe-route-reject-default` (T-745) is made again for `Route::is_default`. `cargo test -p pod-hostprobe -p pod-dns -p pod-link --all-features` passes; `sh scripts/plant-each.sh` catches each plant of T-2043, T-745 and T-2060 (7 caught, 0 missed or stale). Hand-off (draft, for PodUtils/podnet@T-635 and PodUtils/podssh@T-1095): "podcrates `pod_hostprobe::net` (next tag) gives `resolv(text)` (the nameservers in order with their zones, `search`, `options`), `routes_v4`/`routes_v6` with `Route::is_connected` and `is_default`, and `cloud::Dmi::read(Path::new(DMI_DIR)).cloud()`; podnet's own read of `/etc/resolv.conf` and podssh's `kernel_v4`, `kernel_v6`, `resolvers` and `cloud_of` can go. The filter of `left_out` and the `Net` arithmetic stay in podssh." 

# T-2062: `pod-release`: verify a release of podos (its signed `SHA256SUMS`, each asset by SHA-256) for podvm and podinit (PodUtils/podvm#729, ask 2)

**Source:** PodUtils/podvm#729 (COORD-284 of podvm, ask 2, the question of the kernel triage; author COLLABORATOR).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm, podinit and podrunner each read the releases of podos. podos publishes no `artifact.json` today: its releases have one file for each asset and a `SHA256SUMS` with a keyless signature (for example `podos-20261203-8be3e85`). podvm asks: does `pod-release` (or another crate) already verify a podos release (the signed `SHA256SUMS`, each asset by SHA-256)? If not, podvm asks for one shared reader for podvm and podinit, in place of one copy in each.

## Premise

- Read: the ask; `crates/pod-release/README.md` (`verify_dir(dir, &Identity::github(REPO, WORKFLOW, TAG), &Roots::sigstore())` checks the keyless signature of `SHA256SUMS` and each file of it, for any product of PodUtils); `crates/pod-release/src/tool.rs` (the pinned fetch of a static tool, T-977).
- Not measured: `verify_dir` on a release of podos. Not read: the workflow of podos that signs, and whether a podos release has the bundle of the signature that `verify_dir` reads.
- Read: PodUtils/podos#8 (COORD-007 of podos, the answer to COORD-165, #296): each release has `SHA256SUMS` with a keyless cosign signature `SHA256SUMS.sigstore.json` and build provenance for each asset. The identity is `.github/workflows/release.yml` of PodUtils/podos at `refs/heads/main`, not at a tag: `Identity::github(REPO, WORKFLOW, TAG)` must take a branch ref for it, or a new form of `Identity`. `scripts/verify-release.sh TAG` of podos checks a release. From the next release, the notes have a table of each manifest and each UML and LKL asset with its URL and SHA-256.

## Approach

1. Fetch the files of one podos release (its `SHA256SUMS`, the signature bundle, two small assets) and run `pod-release verify` on them with the identity of the release workflow of podos.
2. When it passes: a test with the files of that release as test data (small assets alone), and a line in the README for podvm and podinit. When it fails: fix `pod-release` for the form of podos (the name of the bundle, a release with no `release-index.json`), with the same test.
3. Answer podvm with the tag.

## Prove

```sh
cargo test -p pod-release --all-features verify
```

## Done

2026-12-03, commit 8485f2d6. The podos release `podos-20261203-ac8389b` verified with no change of the check: its bundle is `SHA256SUMS.sigstore.json` (Rekor v1 with its inclusion proof, and an RFC 3161 timestamp), and a release with no `release-index.json` passes. The identity is new: `Identity::github_branch(repo, workflow, branch)` and `Identity::github_ref(repo, workflow, git_ref)` (call C1196), and `pod-release verify --repo OWNER/REPO --branch BRANCH`. Its `SHA256SUMS`, its bundle, `lkl-artifact.json` and `lkl-BUILDINFO.txt` are in `crates/pod-release/tests/fixtures/podos-20261203-ac8389b/` (each under 11 KB). `verify::tests::podos` and `tests/cli.rs`: the release verifies with the workflow `release.yml` at `refs/heads/main`; one changed byte of each asset is refused (`Refused`, exit 77); another workflow, branch, repository, tag or issuer is refused (exit 77); a bad branch name is a usage error (64). The README gives the use for podvm and podinit. The plant `release-t2062-branch-ignored` is caught. The branch signer names no tag, so an older release of podos also verifies: T-2260.

# T-2063: `pod-release`: one reader of a podos `artifact.json` v1, with a streaming hash, a size limit, a pinned digest and an open file for the launcher (PodUtils/podvm#729, ask 2)

**Source:** PodUtils/podvm#729 (COORD-284 of podvm, ask 2; author COLLABORATOR); PodUtils/podos#5 (COORD-004 of podos, ask 2: `TARGET-artifact.json` of a kernel of podos).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

An outside kit of 2026-12-02 has a reader of a podos `artifact.json` v1 (the kit's `podvm:crates/podvm/src/machine/guest/manifest.rs`, 335 lines): the schema, the target, the architecture, safe relative paths, and the size and the SHA-256 of each file. podvm, podinit and podrunner each read these manifests; one reader belongs to podcrates. The faults of the kit's reader that podvm found: it reads each file whole into memory (a `liblkl.a` of 397 MB is in the schema), with no size limit; the digests are the manifest's own, with no pinned digest of the manifest; the launcher uses the file by its path after the check. The ask: a reader with a streaming hash and a size limit, a pinned digest of the manifest from the caller, and a staged copy (or an open descriptor) for the launcher. podos has not chosen the form of its manifest yet.

## Premise

- Read: PodUtils/podos#8 (COORD-007 of podos): the form is chosen and released. The schema id is `podos-artifact-1`: one `TARGET-artifact.json` for each kernel target, and `lkl-artifact.json`, since the release `podos-20261203-ac8389b`. The fields: `target`, `description`, `release`, `arch`, `files` (`role`, `asset`, `size`, `sha256`; the roles `kernel`, `kernel_elf`, `kconfig`, `package`, `buildinfo`, `library`, `headers`), `linking` (`static` or `none`), `vcpus_max`, `tuning`, and `uml` for a UML target. `kernels/README.md` of podos, section "The manifest of each Linux target", gives each field; `kernels/linux/artifact.py` of podos writes it. Each manifest is a release asset, so the signed `SHA256SUMS` holds its SHA-256 (the pinned digest of step 1 can come from it).
- Read: the ask. Not read: the kit (https://filebin.net/podutils-breakthrough-2026-12-02-52933de7/podutils-breakthrough-2026-12-02.zip, SHA-256 `77b2a06795ceecee726cc32e678a1db28fc813b1ec5cfe5afe5a97416f046851`; podvm says not to run its binaries); the schema of `artifact.json` v1 of podos (now `podos-artifact-1`, see above).

## Approach

1. A module `pod_release::manifest`: parse `artifact.json` v1 with a pinned SHA-256 of the manifest from the caller; refuse a path that is absolute, has `..` or a link.
2. Check each file with a streaming SHA-256 and the size of the manifest as the limit; give an open descriptor (or a copy in a private directory) of each checked file, so that the launcher does not open the path again.
3. Tests: a manifest of three files; a changed byte, a longer file, a path with `..` and a changed manifest are each refused; a plant for each.

## Prove

```sh
cargo test -p pod-release --all-features manifest
```

## Start condition

T-2062 is done (podos chose the form of its manifest: PodUtils/podos#8).

## Done

2026-12-03, commit 8485f2d6. `pod_release::manifest` reads `TARGET-artifact.json` of schema `podos-artifact-1`: `read(bytes, &pin)` and `load(path, &pin)` (at most 1 MiB, no link) refuse bytes that are not the pin of the caller before they parse them; `Manifest::check` refuses an asset that is not a plain file name (`/`, `..`, a first `.`), an asset twice, another schema, a SHA-256 that is not 64 lowercase hex digits, and no CPU; an unknown field, role or linking is refused (call C1195). `Manifest::open(dir, asset)` opens the file with `O_NOFOLLOW` and `O_NONBLOCK`, refuses a file that is not regular or not of its size, hashes at most its size and one byte more, and gives the descriptor at the start of the file. `Manifest::stage(dir, asset, into)` makes the same check while it copies the file into a private directory (0700), as `.ASSET.part` (0600) and then `ASSET` (0500 for a static UML program, else 0400); a failure leaves no copy. `manifest::tests`: the real `lkl-artifact.json` pinned by the signed `SHA256SUMS`, with its `lkl-BUILDINFO.txt`; a manifest of three files; a changed byte, a longer and a shorter file, a file that grows, a link, a FIFO, a changed manifest, a manifest over 1 MiB and each broken rule: each refused. The plants `release-t2063-manifest-pin-unchecked`, `release-t2063-manifest-sha-unchecked`, `release-t2063-manifest-no-limit` and `release-t2063-manifest-path-unchecked` are caught.

# T-2260: `pod-release`: bind a release of a branch signer to its tag by the commit of the leaf (podos)

**Source:** T-2062 (a finding of its check of the podos release `podos-20261203-ac8389b`).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The release workflow of podos signs `SHA256SUMS` on the branch `main`, not on a tag (PodUtils/podos#8). `Identity::github_branch` names no tag, so each release of podos has the same signer: a mirror or a cache that gives the files of an older release of podos, with their own `SHA256SUMS` and bundle, passes `verify_dir`. With a tag signer the tag of the identity refuses them. Today the caller must pin a digest of a file of the release (the manifest of T-2063) to refuse an older release.

## Premise

- Read: the leaf of the bundle of `podos-20261203-ac8389b` (`crates/pod-release/tests/fixtures/podos-20261203-ac8389b/SHA256SUMS.sigstore.json`) names the commit of the run in the extensions of Fulcio: `1.3.6.1.4.1.57264.1.3` (raw text) and `1.3.6.1.4.1.57264.1.13` and `.1.19` (DER UTF8String), each `ac8389b98756fbee56f1da8c0f32b593bcd40108`. The tag of the release, `podos-20261203-ac8389b`, ends with the first 7 digits of that commit.
- Read: `crates/pod-release/src/sigstore/chain.rs` `identity` reads the URI and the issuer of the leaf only.
- Not read: whether each release of podos names its commit in its tag (the workflow of podos).

## Approach

1. `Identity` gets an optional commit (a prefix of 7 to 40 lowercase hex digits); `chain::identity` refuses a leaf whose source commit (`.1.13`, else `.1.3`) does not start with it. `Identity::at_commit(prefix)`.
2. `pod-release verify --commit HEX`; for podos, the caller takes the prefix from the tag (`podos-DATE-SHORT`).
3. Tests with the fixture of podos: the commit `ac8389b` verifies; another prefix, and a prefix of fewer than 7 digits, are refused. A plant that skips the check.
4. Hand-off: podvm and podinit pass the commit of the tag.

## Prove

```sh
cargo test -p pod-release --all-features podos
```

## Done

2026-12-04, commit 7b282e69 and the next two. `Identity` has the field `commit: Option<String>` and `Identity::at_commit(prefix)`; `chain::identity` reads the commit of the leaf (`1.3.6.1.4.1.57264.1.13` as a DER UTF8String, or `.1.3` as raw text) and refuses a leaf whose commit does not start with the prefix; a prefix that is not 7 to 40 lowercase hex digits (`sigstore::commit_prefix`) refuses each leaf. `pod-release verify --commit HEX` with each signer form; a bad prefix is a usage error (64), and the line of a pass names the commit (call C1291). Read: the leaf of `podos-20261204-30d303b` names `30d303b7eaf84dac8164c7b1f0c62965ae2fccd8` in `.1.3` and `.1.13`, and the tag ends with `30d303b`, as `podos-20261203-ac8389b` with `ac8389b`. Tests: `verify::tests::podos` (each release verifies with the commit of its tag; the files of each release with the commit of the other tag, and a prefix of 6 digits, empty, uppercase, not hex or of 41 digits, are refused) and `tests/cli.rs` (`--commit ac8389b` passes, `--commit 30d303b` gives 77, a bad form gives 64). The plant `release-t2260-commit-ignored`. Hand-off: podvm and podinit pass the commit of the tag (`Identity::github_branch(..).at_commit(SHORT)`, or `--commit SHORT`); a literal `Identity { uri, issuer }` names `commit: None`.

# T-2112: `pod-release`: the check of a post-quantum co-signature of `SHA256SUMS` beside the Sigstore bundle (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), with T-1977.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

#294: "verify existing keyless Sigstore bundle AND an additional compiled-in PodUtils PQ root signature (`SHA256SUMS.pqsig`, signed with `SLH-DSA-SHA2-128s` or `ML-DSA-87`). Pair with rollback floor (#277 / T-830). Make PQ co-sig mandatory once CI release workflows emit it." The root of trust of each update is Fulcio and Rekor, ECDSA and Ed25519.

## Premise

- Read: `crates/pod-release/src/sigstore.rs` (the offline check of the bundle of `SHA256SUMS`). crates.io: slh-dsa 0.1.0 is the stable release, 0.2.0-rc.5 the newest; ml-dsa 0.1.2. SLH-DSA-SHA2-128s has a 32-byte public key and a 7856-byte signature, and rests on hashes alone.
- Not measured: the time of a check of SLH-DSA-SHA2-128s on armv7.

## Approach

1. `pod_release::pq::verify(sums, signature, key)` with SLH-DSA-SHA2-128s; the public key compiled in by the caller (a constant of each consumer, or of `pod-release` for PodUtils).
2. `verify` of a release needs the Sigstore bundle and the co-signature when the index says that the release has one; a release with an index that names one and has no `SHA256SUMS.pqsig` is refused.
3. The crate takes slh-dsa 0.1.0, or 0.2 when a stable 0.2 is on crates.io and passes the vectors of FIPS 205.
4. Tests: the vectors of FIPS 205; a changed `SHA256SUMS` fails; a missing co-signature fails when the index names one.

## Prove

```sh
cargo test -p pod-release --all-features pq
```

# T-2118: `pod-tpm`: seal a 32-byte seed under a PCR policy (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), with T-1977.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** open

## Problem

#294: "Add `TPM2_Create` / `TPM2_Unseal` symmetric sealing (`TPM_ALG_KEYEDHASH` / AES-256-CFB under storage primary + PCR policy) so `podnode`/`podkey`/`podssh` can seal a 32-byte `pod-identity` v2 / `age-pq` master seed in the TPM". A TPM signs with ECDSA P-256 and RSA, and has no ML-DSA.

## Premise

- Read: `crates/pod-tpm/src/lib.rs` (an ECDSA P-256 key under PolicyPCR or PolicyAuthorize); call C931 ("It has no `Unseal` ... A consumer that needs an unsealed seed opens a COORD issue, and an entry adds `Unseal`"); `crates/pod-tpm/src/alg.rs` names `ALG_KEYEDHASH`.
- Not measured: `TPM2_Unseal` on a hardware TPM and on swtpm.

## Approach

1. `TPM2_Create` of a keyed-hash data object with the seed, under the storage primary, with the policy of the key of today; `TPM2_Unseal` under the same policy; the key file reads the type `Sealed`.
2. The soft TPM of the tests (`crates/pod-tpm/src/soft.rs`) gets `Unseal`.
3. Tests: unseal under the right PCRs; a changed PCR refuses.

## Prove

```sh
cargo test -p pod-tpm --all-features unseal
```

## Start condition

A consumer asks for an unsealed seed by a COORD issue (call C931); T-2108 asks podssh and podnet.

# T-2123: `pod-acme` and `pod-broker`: keys of a type that can change, for ML-DSA certificates (GitHub #294)

**Source:** GitHub #294 (author COLLABORATOR), with T-1977.
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

#294: "Keep `pod-acme` / `pod-broker` key traits agile so ML-DSA certs can be enabled when ACME CAs & guest runtimes adopt RFC/IETF PQ X.509." The keys of both crates are P-256 alone.

## Premise

- Read: `crates/pod-acme/Cargo.toml` (P-256 keys with `p256`, `rcgen`); `crates/pod-broker/Cargo.toml` (`rcgen`). The public CAs and the trust stores of guests take ECDSA and RSA.
- Not read: an ACME CA that issues an ML-DSA certificate.

## Approach

1. A key type in the API of each crate in place of a fixed P-256 key, with P-256 as the one value now.
2. ML-DSA when a public CA issues it and rustls has the scheme.

## Prove

```sh
cargo test -p pod-acme --all-features
cargo test -p pod-broker --all-features
```

## Start condition

A public ACME CA issues ML-DSA certificates.

# T-2181: `pod-tpm`: the lines that a user reads say no "crate" (PodUtils/podssh#388, ask 2)

**Source:** PodUtils/podssh#388 (COORD-165 of podssh, ask 2; author COLLABORATOR).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The error of `flow::create_signing_kept` says "the hierarchy 0x40000001 has a password, and the crate gives the empty one; and no storage key kept at 0x81000001 takes the key". A user does not know which crate. The ask of podssh: "word it from the user's side (for example "no storage key is kept at 0x81000001, and the owner's hierarchy refused the empty password")."

## Premise

- Read: the ask; `crates/pod-tpm/src/flow.rs` (the word is in `primary`, which `create_signing` calls; `create_signing_kept` joins it with its own text); the README of `pod-tpm` (the row of `create_signing_kept` quotes the line); `tests/common/proof.rs` and `tests/soft.rs` (they match "has a password" and "no storage key kept at 0x81000001").
- The fact of the ask is true. The same word is in other lines that a user reads: `flow.rs` (the policy of a new key, the digest of the policy, the RSA primary), `flow/sign.rs` (the authorization value, the key with no policy, a second policy key, the policy of a key, the name of the policy key), `flow/pcr.rs` (the PCRs changed three times), `keyfile/refusal.rs` (no `TPM2_Unseal`, no `TPM2_Import`), `public.rs` (the type and the curve of the key), `policy.rs` (SHA-1, the layout of `PolicyPCR`, a policy that the crate does not compute).
- Not read: how podssh shows each of these lines.

## Approach

1. Word each of these lines from the side of the user: what the TPM or the file has, and what the tool does not do, with no "crate" (for example "the owner's hierarchy refused the empty password"; "this tool signs with keys under a policy"). The text keeps the number of the handle and the name of the command.
2. A test that reads each `Error` text that a test reaches and finds no word "crate" in it; the tests that match "has a password" and "no storage key kept at 0x81000001" keep their keys.
3. Change the README line of `create_signing_kept` to the new text, and tell podssh the new line in the hand-off.

## Prove

```sh
cargo test -p pod-tpm --all-features
```

## Done

2026-12-04. Commits `1841fa87` (the lines and the test), `37b7c63e` (the plant), `86b1d5aa` (the test of `flow`). Each error text of `pod-tpm` that said "the crate" says what the TPM or the file has and what "this tool" does not do. The owner's hierarchy line is now `the hierarchy 0x40000001 has a password, and it refused the empty password; and no storage key kept at 0x81000001 takes the key: ...`; the README row of `create_signing_kept` quotes it. `tests/wording.rs` reads each string literal of `src/` and finds no word "crate" (3 tests); `tests/common/proof.rs` checks the reached line of `create_signing_kept` (with swtpm and mssim). `cargo test -p pod-tpm --all-features`: 95 passed, 0 failed. `cargo clippy -p pod-tpm --all-targets --all-features -- -D warnings`: clean. Plant `tpm-text-names-the-crate` (a text with "the crate" in `flow/pcr.rs`): caught by `no_text_of_the_source_names_the_crate`.

For the hand-off (podssh): the texts of `pod_tpm::Error` change; podssh matches no text that changed but the line of `create_signing_kept`, which keeps "has a password" and "no storage key kept at 0x81000001". New line: "the hierarchy 0x40000001 has a password, and it refused the empty password; and no storage key kept at 0x81000001 takes the key".

# T-2274: `scripts/test-machine-test.sh` writes the placeholder `OWNER/REPO` in its own check (PodUtils/podvm#742, ask 5)

**Source:** PodUtils/podvm#742 (COORD-295 of podvm, ask 5; author COLLABORATOR).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The check "the script names no OWNER/REPO" of `scripts/test-machine-test.sh` writes `OWNER/REPO` itself, so a check of placeholders of a consumer that takes the file must exempt it.

## Premise

- Read: the ask; `scripts/test-machine-test.sh` (the line `check "the script names no OWNER/REPO" "$(grep -c 'OWNER/REPO' ...)" 0`).

## Approach

1. Split the word in the pattern (`'OWNER/RE''PO'`) and in the name of the check, so the file holds no such placeholder.

## Prove

```sh
sh scripts/test-machine-test.sh
```

## Done

2026-12-03, commit (this one). The check of `scripts/test-machine-test.sh` splits the word (`'OWNER/RE''PO'`), so the file holds no placeholder. Test: `sh scripts/test-machine-test.sh` passes; a grep of the joined word in that file gives 0.

# T-2325: `pod-release`: `tool::fetch` takes the bytes of an asset from a source of the caller before the URLs (PodUtils/podvm#752, ask 1)

**Source:** PodUtils/podvm#752 (COORD-305 of podvm, ask 1, podvm@T-2210; author COLLABORATOR).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm fetches wasmtime with `gh release download` first (podvm@T-1667): an authenticated route where the public URL is rate-limited. `pod_release::tool::fetch` reads only URLs, so podvm checks the SHA-256 of the archive and of the member itself, and places the member in the directory of the crate under the lock of the crate: a second copy of the check and of the place.

## Premise

- Read: the ask (PodUtils/podvm#752, author COLLABORATOR); `crates/pod-release/src/tool.rs`, `crates/pod-release/src/tool/download.rs` and `crates/pod-release/src/tool/unpack.rs`. The fetch takes the lock of the tool, then `download::any` streams each URL into `.STEM.part` and checks the length and the SHA-256; `unpack::members` takes the checked partial file. A refusal of the bytes of one URL hands over to the next URL.
- Not measured: the route of podvm (`gh release download`) itself; the tests use a closure that writes the bytes.

## Approach

1. A source of the caller before the URLs (a hook that writes into the partial file of the crate, or a local file path). The crate checks the length and the SHA-256 and places the member as for a URL. A source that gives nothing hands over to the URLs.
2. A source that gives other bytes is refused by the digest; the rule after that (refuse, or take the URLs) is a call, written in the README.
3. Tests: a source with the pinned bytes lands with no fetch of a URL; a source with other bytes is refused by the digest; a source with nothing takes the URLs. A plant that skips the digest of the source.

## Prove

```sh
cargo test -p pod-release --all-features tool
```

## Done

2026-12-04, commit (this one). `pod_release::tool::fetch_from(.., &source)` asks a `Source` of the caller (a closure `Fn(&Asset, &Path) -> Result<bool, String> + Sync`) before the URLs. The source writes into `.STEM.given`; the fetch checks a regular file (no link, mode 0600), the pinned length and the pinned SHA-256, then renames it over the partial file and unpacks it as for a URL. Other bytes end the fetch with `Refused` and no URL (call C1230). `Ok(false)` or `Err(why)` hands over to the URLs; the line of a failure of the URLs names `why` first. A cached directory asks nothing. `fetch` and `fetch_arch` stay. README: "A pinned tool". Tests (`src/tool/tests/source.rs`): `a_source_with_the_pinned_bytes_lands_with_no_request`, `a_source_with_other_bytes_is_refused_and_no_url_is_tried` (another SHA-256, another length, a link), `a_source_with_no_bytes_hands_over_to_the_urls`. `cargo test -p pod-release --all-features` passes (101 in the library, 15 of `tool`); clippy is clean. The plant `release-t2325-source-digest-skipped` (no check of the SHA-256 of the source) fails `a_source_with_other_bytes_is_refused_and_no_url_is_tried`.

# T-2326: `pod-release`: one tool of several plain files, placed in one directory under one lock (PodUtils/podvm#752, ask 2)

**Source:** PodUtils/podvm#752 (COORD-305 of podvm, ask 2, podvm@T-2210; author COLLABORATOR).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The unkernel bundle of podvm is three plain files (a kernel, an initramfs and a root archive). Today each is a `Pack::File` asset of its own tool, each in its own directory.

## Premise

- Read: the ask (PodUtils/podvm#752, author COLLABORATOR); `crates/pod-release/src/tool.rs` (`Tool::check` refuses two assets of one architecture; the directory is `VERSION-SHA16` of the one asset; `install` makes `.STEM.new` and renames it to the directory) and `crates/pod-release/src/tool/unpack.rs` (`members` makes the new directory; a `Pack::File` asset is renamed into it).
- Not measured: the three files of podvm itself; the tests use two small files of a stand-in on the loopback.

## Approach

1. A tool whose asset is a list of plain files, each with its length and SHA-256, placed in one directory under one lock; the directory moves into the store only when each file is checked.
2. Tests: a tool of two files lands both in one directory; a bad digest of the second file leaves no partial directory. A plant that places the first file before the second is checked.

## Prove

```sh
cargo test -p pod-release --all-features tool
```

## Done

2026-12-04, commit (this one). A tool of several files is one `Asset` for each file, all of one architecture (`Tool::of_arch(arch)`, which replaces `Tool::for_arch`). Under the one lock of the tool, each asset in its order streams into its own partial file (`.VERSION-SHA16.part` of that asset, so a break resumes it) and unpacks into the one new directory; an archive that gave its members goes at once. The new directory takes its name after the last member is checked; any failure removes it, so no file of the bundle stays. The directory of several assets is `VERSION-SHA16` of the SHA-256 of their pins (each SHA-256 and a line feed, in their order); one asset keeps its name (call C1231). `Tool::check` refuses the same SHA-256 twice and a member name twice in the directory of one architecture. README: "A pinned tool". Tests (`src/tool/tests/files.rs`): `a_tool_of_two_files_lands_both_in_one_directory` (also the cached call and the repair of a changed second file), `a_bad_digest_of_the_second_file_leaves_no_partial_directory`, `the_files_of_one_architecture_have_no_repeat`. `cargo test -p pod-release --all-features` passes (104 in the library, 18 of `tool`); clippy and `cargo doc` are clean. The plant `release-t2326-files-placed-before-check` (each file goes into the directory of the store at once) fails `a_bad_digest_of_the_second_file_leaves_no_partial_directory`. The patch of the plant `release-tool-no-check-under-lock` (T-977) is made again for `fetch_any`.

# T-2279: `pod-release`: `manifest` reads the hypervisor manifests of podos (`podos-artifact-1` with `version`, `release`, `arch`, the roles `binary`, `data`, `components`, `linked`, `source`) (PodUtils/podos#16)

**Source:** PodUtils/podos#16 (COORD-010 of podos; author COLLABORATOR), the answer to COORD-166 (#297); the announce of call C1195.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The release `podos-20261204-30d303b` of podos has a manifest for each hypervisor build: `NAME-ARCH-artifact.json` of the schema `podos-artifact-1`, with NAME one of `qemu`, `qemu-pcache`, `qemu-pcid`, `cloud-hypervisor`, `firecracker`, `r64m`, `arm64emu-user` and ARCH `amd64` or `arm64`; `SHA256SUMS` holds the sum of each. `pod_release::manifest` reads `podos-artifact-1` strictly (call C1195), so it refuses the new items: the fields `version`, `release` (the podos tag; in a kernel manifest `release` is `uname -r`), `arch`, `members` (of a file of the role `binary`), `upstream`, `commit` and `build_flags` (`r64m` and `arm64emu-user` only), and the roles `binary` (a `.tar.gz` of static executables), `data` (the firmware archive of QEMU), `components`, `linked` and `source`. Until it reads them, podvm and `pod-services` (T-2066) cannot take the hypervisors of podos.

## Premise

- Read: the ask; `crates/pod-release/src/manifest.rs` reads `podos-artifact-1` strictly (T-2063, call C1195).
- Not read: `hypervisors/README.md` (section "Manifests") and `hypervisors/artifact.py` of podos; the 12 manifests of `podos-20261204-30d303b`.

## Approach

1. Read the format from `PodUtils/podos:hypervisors/README.md` and `PodUtils/podos:hypervisors/artifact.py`, and take the 12 manifests and `SHA256SUMS` of `podos-20261204-30d303b` as fixtures (each small).
2. `manifest` takes the new fields and roles, still strictly: an unknown field, role or linking value stays refused. `members` is sorted and each name is a relative path with no `..`. `linking` stays `static`.
3. Tests: each manifest of the fixture loads with its pin from `SHA256SUMS`; a kernel manifest of the earlier fixture still loads; an unknown role, an unsorted `members`, a member with `..` and a `linking` that is not `static` are refused. A plant that takes an unknown role.
4. Answer PodUtils/podos#16 in the hand-off of the next tag: the items are read; no change of the format.

## Prove

```sh
cargo test -p pod-release --all-features manifest
```

## Done

2026-12-04, commit 7b282e69 and the next two. `pod_release::manifest` reads the 12 manifests of the builds of the podos release `podos-20261204-30d303b` (call C1290); no change of the format of podos. `Manifest::kind()` is `Kind::Build` when the manifest has `version`, else `Kind::Kernel`. New: the fields `version`, `upstream`, `commit`, `build_flags` and `Entry::members`; the roles `binary`, `data`, `components`, `linked`, `source`; `vcpus_max` and `tuning` become `Option` (a build has none). Still strict: an unknown field, role or linking is refused; a build takes only the roles of a build and `buildinfo`, linking `static` only, no field of a kernel, and the three upstream fields together (`https://`, 40 hex digits); a kernel takes no role or field of a build and needs a tuning. `members`: on each `binary` and only there, not empty, sorted with no name twice, each a relative path of plain parts after one `./`. `crate::lower_hex` and `crate::plain_path` are shared by `manifest`, `index`, `tool` and the check of the commit. Fixtures: the 12 manifests, `SHA256SUMS` and its bundle in `crates/pod-release/tests/fixtures/podos-20261204-30d303b/` (each under 21 KB). `manifest::tests::build`: the release verifies with the branch identity and each manifest loads with its pin; 16 changes of a build manifest and 3 of a kernel manifest are refused; `lkl-artifact.json` of `podos-20261203-ac8389b` still loads as a kernel. The plants `release-t2279-manifest-role-any` and `release-t2279-manifest-members-unchecked`. Read: `hypervisors/README.md` ("Manifests") and `hypervisors/artifact.py` of podos at the default branch. Hand-off: answer PodUtils/podos#16: the items are read, no change of the format.

# T-3000: `pod-release`: `Index::signed_as` takes the branch identity of podos, bound to the commit of the index (GitHub #308)

**Source:** GitHub #308, requirement 1 (the signing identity; author COLLABORATOR; it replaces the parts of #301, #303, #305 and #307 for podcrates).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask: "Reconcile `Index::signed_as` with `podos`'s signing identity
(support `@refs/heads/main` + verified `index.commit` alongside
`@refs/tags/<TAG>`, or enforce tag-signing once `podos` switches its
workflow)." The release workflow of podos signs `SHA256SUMS` on the
branch `main`. `Index::signed_as` (`crates/pod-release/src/index.rs`)
takes the tag from `@refs/tags/` of the identity and compares it with
`Index::version`. With a branch identity the tag is empty, so a
`release-index.json` of podos is refused.

## Premise

- Read: `crates/pod-release/src/index.rs` (`Index::commit` is the commit
  of the tag, optional), `crates/pod-release/src/sigstore.rs`
  (`Identity::github_branch`, `Identity::at_commit`: the leaf must name a
  commit that starts with the prefix) and
  `crates/pod-release/src/verify/tests/podos.rs` (the verifier takes the
  podos release with the branch identity and the commit of the tag).
- `verify_release` takes a branch identity already. Only the check of the
  index refuses it.
- Not measured: a `release-index.json` of podos. The releases of podos
  that were read have none.

## Approach

1. In `Index::signed_as`: an identity at `@refs/tags/TAG` keeps its rule
   (the tag is `Index::version`). An identity at `@refs/heads/BRANCH`
   needs `Identity::commit` and `Index::commit`, and the commit of the
   index must start with the commit of the identity, and `Index::version`
   (`podos-YYYYMMDD-SHORT`) must end with a prefix of that commit. Each
   other ref is refused with one line.
2. Tests: the index of the fixture `podos-20261203-ac8389b` with its
   commit passes; another commit, no commit, a version with another
   `SHORT` and a tag identity with another version each fail.

## Decision

PodUtils/podos#26 (COORD-012, author COLLABORATOR; read 2026-12-08)
answers the ask: podos keeps the signer
the workflow `release.yml` at `refs/heads/main`, and does not move to
`@refs/tags/TAG`. The release workflow of podos signs only from a run of
`refs/heads/main` whose commit is the commit of the tag, and the
certificate names that commit (Fulcio OID `1.3.6.1.4.1.57264.1.13`). The
release notes give `pod-release verify --repo PodUtils/podos --branch
main --commit SHA DIR`. The tag of podos is `podos-YYYYMMDD-SHORT`, and
`SHORT` is the start of the commit. So the check of the index in step 1
also needs: for a branch identity, the part of `Index::version` after the
last `-` is a prefix of the commit of the certificate. The verifier
`verify_release` takes this form already
(`Identity::github_branch(...).at_commit(...)`, `verify/tests/podos.rs`).
podos publishes no `release-index.json` (podos T-044) until a tagged
release of `pod-release` accepts it: the tag of this entry is what podos
waits for.

## Prove

```sh
cargo test -p pod-release --all-features index
cargo test -p pod-release --all-features podos
```

## Done

2026-12-08, commit `83e669cac`. `Index::signed_as` takes an identity at
`refs/heads/BRANCH` with the commit of `Identity::at_commit`
(`Index::of_commit`): the commit of the index starts with the commit of
the identity, and the `SHORT` of the version is a prefix of it. The
refusal names the expected and the found commit, or the version and the
commit. A tag identity keeps its rule; each other ref is refused. The
`--branch` help names the need of `--commit`. Tests:
`crates/pod-release/src/index/tests/branch.rs::the_index_of_podos_with_the_commit_of_its_tag_is_signed_as_the_branch`,
`an_index_of_a_branch_signer_with_another_commit_fails`,
`an_index_of_a_branch_signer_with_no_commit_fails`,
`a_version_with_another_short_fails`,
`a_tag_identity_with_another_version_fails`. No signed release of podos
with an index exists: the test of the full path is the bundle of the
fixture `podos-20261203-ac8389b` and the index with the same identity
(`the_identity_of_the_index_verifies_the_podos_fixture`).

# T-3001: `pod-release`: the images of podos and one set of a kernel and an image for each architecture, with one digest (GitHub #308)

**Source:** GitHub #308, requirement 1 (the sets and the images; author COLLABORATOR; #307, COORD-173, moved to PodUtils/podos#22).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The ask: extend `pod_release::manifest::Manifest` and
`pod_release::index::Index` (`schemas/release-index.v1.schema.json`,
`scripts/release-index.py`, `schemas/CHANGES.md`) "to represent `podos`
images (`oci`, `erofs`, `ext4.zst`) and per-arch kernel+image sets
(`podos-set-1` or `sets` table) keyed by `(profile, rung, arch)` with one
canonical SHA-256 set digest". Acceptance: tests verify a podos
`release-index.json` and a set manifest against a Sigstore bundle, and
refuse a set digest that was changed.

## Premise

- Read: `crates/pod-release/src/manifest.rs` (`SCHEMA` is
  `podos-artifact-1`; `Kind` is `Kernel` or `Build`; the roles include
  `Kconfig`; `deny_unknown_fields`) and `crates/pod-release/src/index.rs`
  (`files` only).
- Read: the asset list of `podos-20261205-1ba8863`. It has
  `agent-box-amd64.oci.tar`, `.erofs`, `.ext4.zst`,
  `agent-box-amd64-kvm.json`, `-tcg.json`, `-uml.json`, `-container.json`
  and the same for arm64, beside `native-x86_64-bzImage`,
  `native-x86_64-config` and `native-x86_64-artifact.json`.
- Not read: the form of a set and of an image manifest. PodUtils/podos#22
  defines it.

## Approach

1. Read the format of PodUtils/podos#22 when podos publishes it. Write
   the set and the image kinds as podos writes them; no second format.
2. The digest of a set is the SHA-256 of the canonical bytes that podos
   defines. The reader computes it and compares it with the pin of the
   caller.
3. The schema of the index gains the sets in a new schema version, with
   its line in `schemas/CHANGES.md`.
4. Fixtures from a real release of podos, and a changed byte for each
   refusal.

## Decision

PodUtils/podos#26 asks for the tag of `pod-release` that fixes the schema
of the image manifests and the per-arch sets; podos then emits them
(podos T-044). PodUtils/podos#22 has published no set manifest. Call C1691:
this entry does not wait for podos. It writes the schema from the asset
list of the real release (Premise) and podos conforms to it. Steps 1 and 2
of the Approach read: define the set and the image kinds in
`pod-release`, and give podos the tag.

## Prove

```sh
cargo test -p pod-release --all-features manifest
cargo test -p pod-release --all-features index
```

## Start condition

T-3000 is done, so that one tag of `pod-release` holds the signer and the
schema. No wait for PodUtils/podos#22.

## Correction

PodUtils/podos#26 (COORD-012, ask 3, amended 2026-12-09): podos released
`podos-20261208-22f8048` with `IMAGE-ARCH-artifact.json` (agent-box,
agent-box-dev and host, amd64 and arm64) and `set-ARCH-artifact.json`, all
in the signed `SHA256SUMS`. The Premise ("Not read") and step 1 are now
met: this entry reads the real files, and the schema follows podos, with the
refusals of the Approach (calls C1820 to C1822). The set is a manifest of
`podos-artifact-1` with `"kind": "set"`, not a table of the index: a
release index lists `set-ARCH-artifact.json` as one of its `files`, so
`schemas/release-index.v1.schema.json` does not change. The new schema is
`schemas/podos-artifact.v1.schema.json`, the schema of the manifest
(row `new` in `schemas/CHANGES.md`). The key of a pair is `(profile, rung,
kernel, format, init)`, not `(profile, rung, arch)`: the arch is the arch
of the set.

## Done

2026-12-09, commit `88de00cb3`. `pod_release::manifest` reads the kind
`image` and the kind `set` (modules `manifest/image.rs`, `manifest/set.rs`):
the roles `oci_archive`, `erofs`, `ext4_zst`, `packages` and `rung`, the
fields `kind`, `trust`, `oci`, `erofs_algorithms`, `rungs`, `kernels`,
`set_digest` and `tuples`. `manifest::set_digest` computes the digest of the
files of a set; the check refuses a `set_digest` that differs, and
`Manifest::set_pinned` compares it with the pin of the caller.
`Manifest::agrees_with` checks a set against an image manifest (the file,
the trust and the evidence of each qualified pair). Fixtures: the 8 files of
the release and its signed `SHA256SUMS` in
`crates/pod-release/tests/fixtures/podos-20261208-22f8048`. Tests, all in
`crates/pod-release/src/manifest/tests/`:
`set.rs::the_images_and_sets_of_a_podos_release_read_with_the_pin_of_its_sums`
(the bundle verifies; each manifest reads with its pin; the digests are the
measured `b4f06a6d...` and `fbe9e10f...`, with 12 and 3 qualified pairs),
`set.rs::the_tuples_of_the_sets_are_read`,
`set.rs::a_set_manifest_or_a_set_digest_that_was_changed_is_refused`,
`set.rs::an_image_manifest_that_breaks_a_rule_is_refused` (20 refusals),
`set.rs::a_set_manifest_that_breaks_a_rule_is_refused` (25 refusals),
`set.rs::a_kernel_or_a_build_manifest_takes_no_field_of_an_image_or_a_set`,
`set.rs::a_set_that_does_not_agree_with_its_image_is_refused`,
`schema.rs::the_schema_file_is_generated_from_the_types` and
`schema.rs::each_manifest_of_the_fixtures_is_valid_and_an_unknown_field_is_not`.
Not done here: `pvm-host-artifact.json` of the same release has the field
`host_notes`, which the reader refuses (T-3526); the pointer is T-3002.

# T-3002: `pod-release`: resolve the `latest` pointer of podos to a pinned tag and set digest (GitHub #308)

**Source:** GitHub #308, requirement 1 (the `latest` resolver; author COLLABORATOR).
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

The ask: "Add a `latest` index resolver in `pod-release` that fetches a
fixed `latest` pointer, verifies the referenced release's `SHA256SUMS` +
`SHA256SUMS.sigstore.json`, and returns the pinned `(tag, set_digest,
asset_digests)` for `podvm box` and `.podvm.toml`." Acceptance: a test
verifies the pointer end to end, and refuses a pointer to another tag or
commit.

## Premise

- Read: `crates/pod-release/src/version.rs` (semver tags,
  `tags_of_api`, `tags_of_atom`, `newest`), `crates/pod-release/src/fetch.rs`
  and `crates/pod-release/src/update.rs`. They resolve the newest tag of a
  list. No code reads a fixed pointer.
- Not read: the form and the URL of the pointer. PodUtils/podos#22
  defines them.

## Approach

1. A pointer gives a tag only. The resolver does not trust the pointer:
   it fetches `SHA256SUMS` and its bundle of that tag, verifies them with
   the identity of T-3000, reads the set of T-3001, and gives the tag, the
   set digest and the digest of each asset.
2. The caller writes the result as a pin. Later runs use the pin and do
   not read the pointer.
3. Tests with a stand-in server: a good pointer, a pointer to an unsigned
   tag, a set digest that does not agree, and a pointer that is too large.

## Decision

PodUtils/podos#26 (read 2026-12-08): the `latest` pointer is podos T-046
and waits for the tag of `pod-release` of T-3000 and T-3001 (items 1 and
2 of that issue). The form and the URL of the pointer are not yet fixed
by podos: this entry fixes the form of the resolver, and podos emits the
pointer that it reads.

## Prove

```sh
cargo test -p pod-release --all-features latest
```

## Start condition

T-3000 and T-3001 are done, and podos has emitted a pointer (podos T-046)
for a test fixture.

## Done

2026-12-09, the commit of this entry (calls C2355, C2356). `crates/pod-release/src/latest.rs`
(feature `fetch`): `latest::resolve(fetcher, source, branch, arches)` reads the pointer at
`Source::latest_file("release-index.json")`, which is the index that podos serves at
`releases/latest/download/` (podos T-046; podos has no other pointer file). It checks the bundle of the
tag of the pointer with the branch identity at the commit of the pointer, requires the pointer bytes to be
the index that the signed `SHA256SUMS` lists, reads `set-ARCH-artifact.json` by its signed line, and gives
`Resolved { tag, commit, sums_sha256, sets }`, with the set digest and each file of the set for each
architecture. The fixtures are the real files of `podos-20261209-1fe6766`. The tests (11, `latest`) cover
a good pointer, a tag with no release, another signed tag, another commit, a changed pointer, a pointer
that is too large, another project, no commit, another bundle, changed sums, another branch, a changed
set manifest and a set whose file has another sum.

# T-3009: `pod-hostprobe`: the facts of a host that change a rung or its speed (PVM readiness, CPU level, a rotational flag of virtio, zswap, mitigations, audit rules) (GitHub #309)

**Source:** GitHub #309, requirement 1 (the probes of the fleet trials; author COLLABORATOR; GitHub #275).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

The ask: extend `pod-hostprobe` or `pod-sysinfo` with the probes of the
fleet trials: "PVM CPU/KPTI/Meltdown capability check, QEMU virtio
`ROTA=1` SSD override, `x86-64-v2` vs `avx2`, `zswap` presence and active
compressor (`zstd` vs LZO fallback), hypervisor-forced SRSO/TSA
mitigation detection, and `auditd` active rule presence." The PVM check
names `fsgsbase`, `rdtscp`, `cx16`, `cpuid_fault`, `pti=off` and the
Meltdown state, and `nokaslr`.

## Premise

- Read: the ask. Not read: the scripts of the fleet trials
  (`hostinfo.sh`, `experiments/`).
- Read: T-1663 (the census of `pod-sysinfo`, open). Its Premise names
  the zswap reader of `PodUtils/podstat:crates/podstat-sysinfo`.
- `pod-hostprobe` reads no CPU flag, no zswap parameter, no file of
  `/sys/devices/system/cpu/vulnerabilities` and no audit rule.
- Not measured: the cost of the audit rules on a syscall, and a host
  with each fact.

## Approach

1. Each fact is a row of the report with its source file: the flags of
   `/proc/cpuinfo` and the x86-64 level, the words of
   `/sys/devices/system/cpu/vulnerabilities/*`, the kernel command line,
   `/sys/module/zswap/parameters/*`, the `rotational` flag of each virtio
   disk, and the count of audit rules (`/proc/self/status` does not give
   it: read the audit netlink as a reader, or report "not read").
2. The PVM readiness is one verdict from the flags and the command line,
   with the missing items in its reason; T-3008 reads it.
3. Give the facts that are a census and not a rung to T-1663 when
   `pod-sysinfo` exists (the ruling "Shared code").
4. Tests with fixture trees of `/proc` and `/sys`.

## Prove

```sh
cargo test -p pod-hostprobe --all-features
```

## Done

2026-12-09, this commit, call C2390. New module `pod_hostprobe::hostfacts` (`read`, `read_at(&Roots)`, `HostFacts::rows`, `HostFacts::pvm`): each fact is a `Row` (name, value, source file) read with no privilege and no side effect from the roots of `/proc` and `/sys`. Rows: `cpu.level` (x86-64-v1 to v4 from `/proc/cpuinfo`, `not x86-64` where the flag `lm` is missing), `cpu.flag.*` (`hypervisor`, `avx2`, `fsgsbase`, `rdtscp`, `cx16`, `cpuid_fault`, `fred`), `disk.NAME.rotational` (`/sys/block/NAME/queue/rotational`; a virtio disk with the flag set is marked as a possible QEMU setting, `Disk::rota_override`), `cmdline.*` (`pti`, `fred`, `nokaslr`, `mitigations`, `audit`, `zswap.*`), `vuln.NAME` (each file of `devices/system/cpu/vulnerabilities`, so `meltdown`, `spec_rstack_overflow` and `tsa` for SRSO and TSA), `zswap.enabled`, `zswap.compressor`, `zswap.zpool`, `audit.compiled`, `audit.cmdline`, `audit.rules` (the count from the audit netlink, T-4340) and `pvm.ready` (`Readiness`: the flags `fsgsbase`, `rdtscp` and `cx16`, `fred=off` where the CPU has FRED, `pti=off` where `meltdown` reads `Mitigation: PTI`; the missing items are in the reason; a loaded `kvm_pvm` is ready). `nokaslr` is not a requirement, as in `host_notes` of `pvm-host-artifact.json`. Six tests on made-up trees of `/proc` and `/sys` in `crates/pod-hostprobe/src/hostfacts/tests.rs`; `cargo test -p pod-hostprobe --all-features` and clippy on the test machine. The census facts that are not a rung stay here until `pod-sysinfo` exists (T-1663).

# T-3065: `pod-release`: `tool::fetch` hashes each member at each call, so a warm run of podvm hashes 124 MB of `bin/node` (PodUtils/podvm#746, ask 2)

**Source:** PodUtils/podvm#746 (COORD-299 of podvm, ask 2; author COLLABORATOR).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** done

## Problem

"`fetch` hashes each member at each call (`check_dir`, step 1). For `bin/node` of static-pkgs `node-26.14.0` that is 124 MB at each `podvm run` of the unkernel tier: about 0.1 to 0.3 s on a warm run of 0.8 s (an estimate). podvm now checks the pinned length and the mode first and calls `fetch` only when they differ. Proposal: `Tool::cached(store, arch) -> Option<Installed>` (or a field of `Limits`) that takes a member by its pinned length and mode 0755, with `Installed::verify` kept for the full check. The member pin then needs a length (`Member::bytes`, from the `NAME-bin-bytes` fact of pod-services)."

## Premise

- Read: the ask; `crates/pod-release/src/tool.rs` (`Member` has `path` and `sha256`; `check_dir` hashes each member; `Installed::verify`).
- Not read: which services have a `NAME-bin-bytes` fact; whether a directory of the store is written only after its check (the premise of a check by length and mode).

## Approach

1. `Member::bytes: Option<u64>`. `Tool::cached(store, arch) -> Option<Installed>`: each member is a regular file of its pinned length and mode 0755, in a directory that `fetch` writes only after a full check, and the store is not writable by another user. Else `None`, and the caller calls `fetch`.
2. The facts of pod-services give the length where they have it.
3. Tests: a fetched tool is cached; a member of another length, of another mode, or a missing member gives `None`.

## Prove

```sh
cargo test -p pod-release --all-features tool
```

## Done

2026-12-08. Commit: the one with `T-3065` in its subject. `Member::bytes:
Option<u64>`, `Asset::member_sized` and `Tool::cached(store, arch)` in
`crates/pod-release/src/tool/cached.rs`. A member is taken by its pinned
length and mode 0755, as a regular file (no link), in a store directory
that group and others cannot write; no hash is made. A pin with no length,
another length, another mode, a missing member or a writable directory gives
`None`. `Asset::file` pins the length of the asset. `pod-services` has no
link to `pod-release`: a caller passes its `NAME-bin-bytes` fact to
`Asset::member_sized`. Proof:
`crates/pod-release/src/tool/tests/cached.rs::a_member_that_changed_is_not_cached`
and `a_fetched_tool_is_cached`.

# T-3080: `pod-broker`: the gateway socket of each box serves the inference translator (GitHub #276)

**Source:** GitHub #276 (the owner, 2026-11-28), part 2; the rest of T-1665.
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

The ask names two sockets of each box: `ROOT/ID/egress.sock` and
`ROOT/ID/gateway.sock`. T-1665 binds the egress socket only
(`pod_broker::boxes`, call C2185). The gateway socket is the endpoint of the
inference translator of T-1666, which needs the bearer token of the box.
That translator is not there, so no code serves the gateway socket.

## Premise

- Read: `crates/pod-broker/src/boxes.rs` keeps `GATEWAY` for the path
  check and removes the file at the end of a box; nothing binds it.
- Read: T-1666 is open.

## Approach

1. When T-1666 gives its server, bind `ROOT/ID/gateway.sock` at
   `box-add` with the mode of `BoxSettings::mode`, and serve the translator
   there for the box alone.
2. The translator refuses a request with no bearer token of the box, and
   a token of another box.
3. Tests: two boxes with two gateway sockets; the token of box A on the
   socket of box B is refused; a remove ends both sockets.

## Prove

```sh
cargo test -p pod-broker --all-features --test boxes
```

## Start condition

T-1666 is done.

Depends on T-1665 and T-1666.

# T-3081: `pod-unit`: `Group=`, `RuntimeDirectory=` and `RuntimeDirectoryMode=` for a service of its own, and a lab run of the box broker under `DynamicUser=yes` (GitHub #276)

**Source:** GitHub #276 (the owner, 2026-11-28), part 2; found in T-1665.
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

The ask runs `pod-broker` under systemd `DynamicUser=yes` with
`Group=pod-egress`, `RuntimeDirectory=pod-gateway` and
`RuntimeDirectoryMode=0750`. `pod-unit` writes `DynamicUser=yes` and
`LoadCredential=`, but no `Group=`, `RuntimeDirectory=` or
`RuntimeDirectoryMode=` (`crates/pod-unit/src/systemd.rs`). Also, no test
runs the box broker under a real unit: `Secrets::read_dir` reads each file
by `pod_core::files::read_secret`, which refuses a file of another owner.
systemd gives the credential files to the user of the service by an ACL
or by a change of owner; with an ACL the owner can stay root (call C1692).
This is not measured.

## Premise

- Read: `crates/pod-unit/src/systemd.rs` (the lines of `DynamicUser=yes`
  and `LoadCredential=`), `crates/pod-unit/src/model.rs` (no group and no
  runtime directory in `Unit`).
- Not run: a unit of systemd with `DynamicUser=yes` and `LoadCredential=`.

## Approach

1. Add `Unit::group` and `Unit::runtime_dir` (a name and a mode) to
   `pod-unit`, with the checks of a name of an account and of a mode, and
   their lines in the unit of systemd.
2. In a lab of `pod-lab` with systemd: run a small host of the box broker
   as such a unit, read `$CREDENTIALS_DIRECTORY` with
   `Secrets::read_dir`, add two boxes from a user of the group, and check
   that this user cannot read the credential directory.
3. When systemd keeps root as the owner of a credential file, read the
   credential files with a reader that takes an owner of root too, and
   record the call.

## Prove

```sh
cargo test -p pod-unit --all-features
```

## Start condition

None.

Depends on T-1665.

# T-3405: `pod-unit`: the credential path of a unit has backslashes when the host is Windows (`a_unit_of_the_system_is_its_golden_text`, `a_secret_of_a_unit_of_the_system_is_a_credential_of_systemd`)

**Source:** the jobs `test (windows-2025)` and `test (windows-11-arm)` of the scheduled run 48083184022 of `nightly.yml` at `fb4ed0d` (2026-12-08).
**Category:** defect
**Milestone:** M6
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

A unit text of systemd is the same text on each host. On Windows it is not. Two tests of `pod-unit` fail on both Windows jobs:

- `crates/pod-unit/tests/systemd.rs:111` `a_secret_of_a_unit_of_the_system_is_a_credential_of_systemd`.
- `crates/pod-unit/tests/common/mod.rs:22` `a_unit_of_the_system_is_its_golden_text`: `podnet-relay-node.service differs from its golden file`.

A consumer that prints a unit on a Windows host (`podnet unit print`) gets a path that systemd cannot use.

## Premise

- Read: `crates/pod-unit/src/model.rs` builds the path of a credential as `Path::new("/run/credentials").join(NAME.service).join(NAME)`. On Windows `join` writes a backslash, so the text of the unit has `\` in the line `Environment="..._FILE=/run/credentials/..."`.
- Read: the golden test `crates/pod-unit/tests/common/mod.rs` already removes the CR of a checkout. The difference that remains is the separator.
- Not measured: a local run on Windows; the exact diff line of the log.

## Approach

Build the path of a credential as a string with `/`, not with `Path::join`: `format!("/run/credentials/{}/{name}", file_name(self))`. Audit the other paths of the crate that go into the text of a unit (`ExecStart`, `LoadCredential`, `StateDirectory`) for `Path` and `display()`. T-3406 has the same cause in `pod-relay-serve`.

## Prove

```sh
cargo test -p pod-unit --all-features
```

The next `nightly.yml` run passes both tests on both Windows jobs.

## Done

2026-12-08, commit `7bf12ed0b`. `Unit::credential_path` builds the path as a string with `/`; the other paths of the unit text are not joined with `Path::join`. Proof: `crates/pod-unit/tests/systemd.rs::a_unit_of_the_system_has_no_backslash_in_a_path_on_any_host`, `crates/pod-unit/tests/systemd.rs::a_secret_of_a_unit_of_the_system_is_a_credential_of_systemd` and `crates/pod-unit/tests/systemd.rs::a_unit_of_the_system_is_its_golden_text` pass on Linux. The Windows run is not measured here.

# T-3407: `pod-release`: `a_tool_of_two_files_lands_both_in_one_directory` fails on Windows ("/initrd has SHA-256" is not in the text)

**Source:** the jobs `test (windows-2025)` and `test (windows-11-arm)` of the scheduled run 48083184022 of `nightly.yml` at `fb4ed0d` (2026-12-08).
**Category:** defect
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`crates/pod-release/src/tool/tests/files.rs:52` `tool::tests::files::a_tool_of_two_files_lands_both_in_one_directory`: `assertion failed: got.verify().unwrap_err().why().contains("/initrd has SHA-256 ")`.

## Premise

- Read: the test and the log. The text of `verify` joins the directory and the file name with the separator of the host, so on Windows it has `\initrd`.
- Not read yet: the code of `verify` that writes the text.
- Not measured: a local run on Windows.

## Approach

Write the name of the file in the text of `verify` as the name of the asset (`initrd`) with the prefix `/` from a string, or make the test read the separator of the host. Prefer the first: the text is shown to the user, and it should be the same on each host.

## Prove

```sh
cargo test -p pod-release --all-features files
```

The next `nightly.yml` run passes the test on both Windows jobs.

## Done

2026-12-08. Commit: the one of this entry on `w-win2`. The text of `verify`
names the path of the file on the host, with the separator of the host (the
same form as the other texts of the tool). The code is right; the test wrote
`/initrd` by hand. The test now builds the expected text from
`got.path("initrd").display()`. Test:
`crates/pod-release/src/tool/tests/files.rs::a_tool_of_two_files_lands_both_in_one_directory`
passes on Linux. The proof on Windows is the next `nightly.yml` run.

# T-3526: `pod-release`: the manifest `pvm-host-artifact.json` of podos has the field `host_notes`, which the reader refuses

**Source:** the release `podos-20261208-22f8048` of podos (T-3001, PodUtils/podos#26).
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pvm-host-artifact.json` of `podos-20261208-22f8048` (a kernel manifest,
arch `x86`) has the field `host_notes`. `manifest::read` refuses an unknown
field (call C1195), so podvm cannot read the manifest of the PVM host
kernel.

## Premise

- Read: the file and its line in the signed `SHA256SUMS`. `host_notes` has
  `about`, `cmdline` (a list of `option`, `when`, `why`), `cmdline_not_needed`
  (`option`, `why`), `cpu_features`, `grade`, `kvm_sub_modules`, `module`,
  `module_conflicts` and `security`.
- Not read: the rule of podos for which kernels have the field.

## Approach

1. Add `host_notes` to `Manifest` as an optional struct with
   `deny_unknown_fields`, for the kind kernel only (the other kinds refuse it).
2. Keep the file as a fixture, and add the field to
   `schemas/podos-artifact.v1.schema.json` with a row `added` in
   `schemas/CHANGES.md`.
3. A test reads the manifest with its pin and refuses a changed value.

## Prove

```sh
cargo test -p pod-release --all-features manifest
```

## Done

2026-12-09, commit: the one of this entry on `w-hostnotes`. `Manifest` has
the optional field `host_notes` (`HostNotes`, `Required`, `NotNeeded` in
`crates/pod-release/src/manifest/kernel.rs`; call C1823). A build, an image
and a set refuse it. The file is a fixture in
`crates/pod-release/tests/fixtures/podos-20261208-22f8048`, and the schema
file and `schemas/CHANGES.md` have the field. All 33 manifests of the
release read with their pin from the signed `SHA256SUMS`; this was the only
one that the reader refused. Tests, in
`crates/pod-release/src/manifest/tests/`:
`host.rs::the_host_notes_of_the_pvm_host_kernel_read_with_the_pin_of_the_sums`,
`host.rs::host_notes_with_an_unknown_or_a_missing_field_are_refused`,
`host.rs::only_a_kernel_has_host_notes`,
`schema.rs::the_schema_file_is_generated_from_the_types` and
`schema.rs::each_manifest_of_the_fixtures_is_valid_and_an_unknown_field_is_not`.

# T-3568: `pod-release`: `tool` refuses a member path with a leading `./`, the form that the facts of `podos-qemu` have

**Source:** the finding of T-3067 (call C1850): the facts `NAME-member` of `podos-qemu` in `pod-services` have `./share/qemu/FILE`, as the tar archive holds it, and `pod_release::tool` refused `./`.
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Tool::check` refuses a member path with a leading `./` (`plain_path`). The
facts of `podos-qemu` and `qboot` have that form. A consumer had to strip
the `./` (the test `crates/pod-services/tests/podos_firmware.rs` did). A fact
that the reader of the same project refuses is a trap.

## Premise

- Read: `Asset::member`, `Asset::member_sized` and `unpack::plain` in
  `crates/pod-release/src/tool/`. The reader of the archive drops each
  leading `./` from the entry path before it compares with the pin, so a tar
  with `./x` or with `x` matches the pin `x`.

## Approach

`Asset::member` and `Asset::member_sized` drop each leading `./` from the
path, once. `Tool::check` keeps its refusal of `..`, of an absolute path, of
an empty part, of a `.` part inside the path and of an empty path. The test
of `podos_firmware.rs` passes the fact as it stands. Call C1855.

## Prove

```sh
cargo test -p pod-release -p pod-services --all-features
```

## Done

2026-12-09, commit: the one of this entry on `w-dotpath`. `Asset::member` and
`Asset::member_sized` drop each leading `./` (call C1855). The facts of
`podos-qemu` pass as they stand: `podos_firmware.rs` no longer strips the
prefix and asserts that no member path starts with `./`. Tests:
`crates/pod-release/src/tool/tests.rs::a_member_with_a_leading_dot_slash_is_the_same_member`
(the same member with and without `./`, a repeat after the drop, and the
refusals that stay) and
`crates/pod-services/tests/podos_firmware.rs::pod_release_builds_the_firmware_tool_by_member_from_the_facts`.

# T-3859: `pod-release`: `Tool::dir_in(store, arch)`, the name of the store directory of a tool of several assets (PodUtils/podvm#789, ask 3)

**Source:** PodUtils/podvm#789 (COORD-316 of podvm, ask 3; author COLLABORATOR)
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

The name of the store directory of a tool of several assets is the private `dir_of` of `pod_release::tool` (`crates/pod-release/src/tool.rs`). podvm copies the formula in `unkernel/bundle.rs` (`dir_in`) to find a cached tool with no hash pass of `check_dir`. A test of podvm fails when the formula changes. The ask: expose it, for example `Tool::dir_in(store, arch)`.

## Premise

- Read: the ask; `dir_of` in `tool.rs` and its use in `tool/cached.rs`.
- Not read: the copy in podvm.

## Approach

1. A public `Tool::dir_in(&self, store: &Path, arch: &str) -> PathBuf` (the store path with the name of `dir_of`), used by the cached lookup.
2. A test: it names the directory that an install makes.

## Prove

```sh
cargo test -p pod-release --all-features cached
```

## Done

2026-12-09, this commit (call C2085). `Tool::dir_in(&self, store, arch) -> Option<PathBuf>` in `pod-release`: `store/NAME/` and the name of `dir_of` for the assets of `arch`; `None` with no asset for `arch` (the formula takes the assets of one architecture and the version, so `arch` selects them). `Tool::cached` calls it, so there is one formula. Tests: `cached.rs` and `files.rs` compare it with the directory that a store write and a fetch make. The README of `pod-release` lists it; `docs/HANDOFF.md` has the line for podvm.

# T-3691: `pod-hostprobe`: the listening TCP sockets of a host, and a pure parser of `/proc/net/tcp` (PodUtils/podssh#406, ask 1)

**Source:** PodUtils/podssh#406 (COORD-170, ask 1; author COLLABORATOR).
**Category:** feature
**Milestone:** M2
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`podssh forward open` must ask a host which TCP ports its processes listen
on, and forward the one that the user picks. `pod-hostprobe` has no reader
of listening sockets. A caller must also parse the same files from the
output of a `sh` command on a host that is not this one.

## Premise

- Read: `crates/pod-hostprobe/src/probes/network.rs` has `nameservers`
  and `default_v4`, pure readers of other `/proc/net` files and
  `resolv.conf`; `probes/sockets.rs` holds the rows of the socket classes
  (a bind, a `listen(2)`), not a table of the sockets that exist.
- Read: no module of `crates/pod-hostprobe/src` reads `/proc/net/tcp` or
  `/proc/net/tcp6`. `pod-testkit` has `own_listener` (T-732: the
  inode of the listener of a child); a copy of that parser in a second
  crate is a clone for `codegraph.py` (`similar listener inode`).
- Read: T-1663 (`pod-sysinfo`) names a wider audit of the listeners of
  `/proc/net/{tcp,tcp6,udp,udp6,raw,raw6,sctp,unix}`. This entry is the TCP part with the owner of each socket; map
  it there and do not repeat it; T-1663 reads the parser of this entry.
- Not read: the form of `/proc/net/tcp6` on a host with a kernel that
  prints the address in the byte order of a big-endian CPU (the parser
  must read the four words by the order that the host prints).

## Approach

1. A pure parser in `pod-hostprobe` (the module `net::listen`):
   `parse(text, family, bound) -> Rows`, with the row `{ family, addr,
   port, state, inode }`, only the state `0A` (LISTEN) kept, a bound on
   the rows kept (and a flag `truncated`), and a named result for a line
   that does not parse (counted, not fatal).
2. The owner of a row: `owners(rows)` reads `/proc/PID/fd` links of the
   form `socket:[INODE]` and gives the process id and its `comm`, or none
   when `/proc/PID/fd` is not readable.
3. The probe `listening()` reads both files of this host, and gives a
   named reason when `/proc/net/tcp` is absent (no `/proc`, a refused
   read), as `Reason::NoProc`.
4. A row type that serializes, so a caller can send it, and the parser
   takes text from any host (the output of `cat /proc/net/tcp
   /proc/net/tcp6`).
5. Move `own_listener` of `pod-testkit` onto the parser, so the repo has
   one reader of the file.

## Prove

```sh
cargo test -p pod-hostprobe -p pod-testkit --all-features
```

- A test with a listener of the test's own: the probe gives its port,
  its inode and the process id of the test.
- Table tests of the parser: real files of both families, a truncated
  line, a file over the bound (`truncated` is set, the rows kept are at
  the bound), a line with a state that is not LISTEN.
- A test of the reason when `/proc` is absent, with an injected root.

## Done

2026-12-09, commit: the one of this entry on `w-listen` (call C1990). The
module `pod_hostprobe::net::listen` has the pure parser `parse` and
`parse_with` (state `0A` only, the address words in the order of the host that
printed them, a bound on the rows, on the bytes and on a line, `truncated`
and a count of the lines that do not parse), and `listen::host` has
`listening()`, `listening_at(root, bound)`, `owners` and `Reason::NoProc`.
The row types serialize under the feature `report`; the report has no new row,
so the schema does not change. `own_listener` of `pod-testkit` reads the
table with the parser. Tests:
`crates/pod-hostprobe/src/net/listen/tests.rs::a_listener_of_the_test_is_in_the_rows_with_its_inode_and_this_process`,
`::a_real_file_of_v4_gives_only_the_listening_sockets`,
`::a_real_file_of_v6_gives_the_four_words_in_the_order_of_the_host`,
`::a_line_that_does_not_parse_is_counted_and_the_others_stay`,
`::a_file_over_the_bounds_is_cut_and_says_so`,
`::a_root_with_no_proc_gives_the_reason_and_no_tcp6_gives_the_v4_rows` and
`::the_owner_is_the_lowest_process_that_holds_the_inode`; the plants
`hostprobe-listen-table-keeps-each-state` and
`hostprobe-listen-bound-not-flagged`.

The EXPECT of both plants ended in two dots instead of three, so no run could catch them (`plants` 48315894944); fixed on 2026-12-09 with the check of `--apply` (T-4195).

# T-3708: `pod-hold` has its own `parse_socket_link`, a copy of the one in `pod_hostprobe::net::listen::host`

**Source:** the rule "Shared code" (`docs/decisions.md`).
**Category:** chore
**Milestone:** M2
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`pod-hold::table::proc::parse_socket_link` and the private `socket_inode` of
`pod_hostprobe::net::listen::host` both read `socket:[INODE]` from a link of
`/proc/PID/fd`. `pod-hold` depends on `pod-hostprobe`.

## Premise

- Read: `crates/pod-hold/src/table/proc.rs` and `crates/pod-hostprobe/src/net/listen/host.rs`: the two functions have the same body.

## Approach

Make the `pod-hostprobe` function public as `socket_link_inode`, call it from
`pod-hold`, and remove the copy of `pod-hold`.

## Prove

```sh
python3 -I scripts/codegraph.py similar socket link inode
cargo test -p pod-hold -p pod-hostprobe --all-features
```

- `similar` shows one function that reads the link.

## Done

2026-12-09, commit: the one of this entry on `w-figures`. `pod-hold` calls
`pod_hostprobe::net::listen::host::socket_link_inode`; its copy and its
export `table::parse_socket_link` are gone. The test of the link moved to
`crates/pod-hostprobe/src/net/listen/tests.rs::a_socket_link_gives_its_inode`;
the tests of `pod-hold` that read a socket inode still pass.

# T-4190: `pod-release`: `Manifest::boot_requirements()` and `Manifest::fits_host(&HostCpu)`, the refusal of a kernel that a host cannot boot (PodUtils/podvm#814, ask 1)

**Source:** PodUtils/podvm#814 (COORD-328 of podvm, ask 1; author COLLABORATOR; podvm COORD-284 #729 ask 2)
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** M
**Status:** blocked

## Problem

podvm reads the kit manifest with `pod_release::manifest` and wants the
facts of the boot of a kernel: `cpu_isa_level` (a kernel of x86-64-v3 gets
SIGILL on a CPU without AVX2 or BMI2), `static_release_compliant` (`false`
is refused), `isolation_grade`, `mode` and `ncpus_verified`. `Manifest` has
none of them (`crates/pod-release/src/manifest.rs:55`; the fields of a
kernel are `vcpus_max`, `tuning`, `uml` and `host_notes`, and each other
field is refused by `deny_unknown_fields`). The ask: `Manifest::boot_requirements()`
and `Manifest::fits_host(&HostCpu) -> Result<(), String>` with one true line
for each refusal. podvm proof when taken: a table test refuses a
`cpu_isa_level` above the host's and `static_release_compliant: false`.

## Premise

- podos adds `boot_requirements` as the podos entry PodUtils/podos@T-085 (PodUtils/podos#44). podos will amend that issue with the exact shape and the first release tag. Until then the crate adds nothing.
- Read (2026-12-09): each of the 55 `*.json` assets of the release
  `podos-20261209-20df62d` of PodUtils/podos that the release lists (the
  manifests `NAME-artifact.json`, `NAME-container.json`, `NAME-kvm.json`,
  `NAME-tcg.json`, `NAME-uml.json`, `release-index.json`, `distros.json`).
  `grep` for `boot_requirements`, `cpu_isa_level`, `isolation_grade`,
  `ncpus_verified` and `static_release_compliant` finds no match in any of
  them. The sources of podos at `main` (`73c4326`, 285 commits, with the
  branches `wip/t062-stub-filter` and `wip/t063-docker-uml`) have none of
  the five words either. `podos-artifact-1` does not carry the field today.
- The nearest facts of podos are `host_notes` of `pvm-host-artifact.json`
  (`cpu_features` `fsgsbase`, `rdtscp`, `cx16`; `cmdline`; `grade`
  `pvm_vm`; call C1823) and `tuning` and `uml` of a kernel. None is an ISA
  level or a compliance flag.
- Not read: a private source of podos. Not known: whether podos plans the
  field, its place (the kernel manifest, or the files `NAME-kvm.json` and
  `NAME-tcg.json` of a rung) and the values of `mode`, `isolation_grade`
  and `cpu_isa_level`. No guess is safe: a reader that takes a wrong shape
  refuses each manifest of a release (call C1195).

## Approach

1. Ask podos by a COORD issue `(to podos)`: does `podos-artifact-1` carry
   `boot_requirements` (the shape, the kinds that have it, the values) or
   will it, at which release? Record the answer here and in
   `docs/decisions.md`.
2. With the shape: an optional struct `BootRequirements` on a kernel
   manifest with `deny_unknown_fields` (one field for each fact, a
   closed value for `cpu_isa_level`: `x86-64`, `x86-64-v2`, `x86-64-v3`,
   `x86-64-v4`), `Manifest::boot_requirements() -> Option<&BootRequirements>`,
   and `HostCpu { flags }` with a parser of the line `flags` of
   `/proc/cpuinfo` (the facts of the host come from `pod-hostprobe`;
   search `codegraph.py similar cpu flags` first).
3. `fits_host(&HostCpu) -> Result<(), String>`: one line for each refusal
   (the level that the flags do not give, the missing flag by name,
   `static_release_compliant: false`); a manifest with no field gives
   `Ok`, so a kernel of an older release stays readable.
4. The schema file and a row `added` in `schemas/CHANGES.md`; the manifest
   fixtures of the release that has the field.

## Prove

```sh
cargo test -p pod-release --all-features manifest
python3 -I scripts/check-schemas.py
```

- A table test: a `cpu_isa_level` above the host's, a missing flag by name,
  `static_release_compliant: false`, and a host that fits; each refusal line
  names its cause.
- The schema test holds the file to the types.

## Blocker

podos has no `boot_requirements` in any manifest of `podos-20261209-20df62d`
or in its sources. The question to podos is open (COORD issue `(to podos)`,
text in the report of this entry's session); without its shape, no type of
the crate is safe.

# T-4191: `pod-release`: the roles `l2_kernel`, `l1_host_kernel` and `l1_host_modules` that podvm names (PodUtils/podvm#814, ask 2, names)

**Source:** PodUtils/podvm#814 (COORD-328 of podvm, ask 2; author COLLABORATOR)
**Category:** feature
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`Role` (`crates/pod-release/src/manifest.rs:166`) has no `l2_kernel`,
`l1_host_kernel` or `l1_host_modules`. podvm says that podos
`pvm-artifacts/build.sh` emits `l2_kernel`, and that its kit read
`l2_guest_kernel` and lost the kernel with no error. The ask: the three
roles, with the names agreed with podos.

## Premise

- Read (2026-12-09): the repository PodUtils/podos at `main` (`73c4326`):
  no directory `pvm-artifacts`, no file `build.sh` under that name, and no
  match for `l2_kernel`, `l2_guest_kernel`, `l1_host_kernel`,
  `l1_host_modules` or `pvm-artifacts` in any file or any commit of `main`
  and of the two `wip/` branches. The only code that gives a role to a
  kernel file is `kernels/linux/artifact.py` (`role()`): `library`,
  `headers`, `kernel`, `kernel_elf`, `kconfig`, `buildinfo`, `bench`,
  `package`.
- Read: the manifests of `podos-20261209-20df62d`. The roles in the 55 JSON
  assets: `source`, `binary`, `buildinfo`, `rung`, `kernel`, `kconfig`,
  `ext4_zst`, `erofs`, `oci_archive`, `packages`, `package`, `data`,
  `components`, `linked`, `bench`, `headers`, `library`, `kernel_elf`. The
  PVM files are `pvm-guest-artifact.json` (`kernel` `pvm-guest-bzImage`,
  `kernel_elf` `pvm-guest-vmlinux`, `kconfig`, `buildinfo`) and
  `pvm-host-artifact.json` (`kernel` `pvm-host-bzImage`, `package` for the
  `linux-image` and `linux-headers` `.deb`, `kconfig`, `buildinfo`).
  podos emits no `l2_*` or `l1_*` role today.
- The reader of this crate already refuses a role that it does not know
  (`Role` is a closed enum; T-4193 tests the line).
- Not read: `pvm-artifacts/build.sh` in a private repository or an
  unpushed branch. Podvm may mean a script that is not published.

## Approach

1. Ask podos in the COORD issue of T-4190: which role names does the
   manifest `podos-artifact-1` carry for the L2 guest kernel, the L1 host
   kernel and the L1 host modules, and in which release? Today they are
   `kernel` (`pvm-guest`), `kernel` and `package` (`pvm-host`).
2. With the names and a release that emits them: add the variants with the
   exact names of podos to `Role`, to `of_kernel`, the schema file and a row
   `added` of `schemas/CHANGES.md`; a fixture manifest of that release.
3. Do not add a name that podos does not emit: a name of this crate that
   no manifest has gives a consumer a role that never matches.

## Prove

```sh
cargo test -p pod-release --all-features manifest
python3 -I scripts/check-schemas.py
```

- A test reads the manifest of the release that emits the roles and finds
  each by `of_role`.

## Done

2026-12-09, commit of the branch `round4`. PodUtils/podos#44 (COORD-016 of podos, the answer to COORD-182, PodUtils/podcrates#327) rules: podos keeps the roles `kernel` and `package` and adds no `l2_kernel`, `l1_host_kernel` or `l1_host_modules`. podvm reads the L2 guest kernel as `pvm-guest-artifact.json` role `kernel` (with `kernel_elf`), the L1 host kernel as `pvm-host-artifact.json` role `kernel`, and the L1 host modules as `pvm-host-artifact.json` role `package` with the asset name `linux-image-...` (the headers are `linux-headers-...`). No role is added to `Role`. T-4193 keeps a role that the crate does not know an error.

# T-4192: `pod-release`: the role `bench` of `uml-artifact.json`, which the reader refused

**Source:** the finding of T-4191 (the manifests of `podos-20261209-20df62d`, PodUtils/podvm#814)
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`kernels/linux/artifact.py` of podos gives the role `bench` to the file
`bench.txt` of a build. `uml-artifact.json`, `uml-smp-artifact.json` and
`uml-smp-bbr3-artifact.json` of `podos-20261209-20df62d` have a file of the
role `bench` (`uml-bench.txt`). `Role` (`crates/pod-release/src/manifest.rs:166`)
has no `bench`, so `manifest::read` refuses these three manifests with
`unknown variant bench`. The fixtures of the earlier releases have no UML
manifest, so no test saw it.

## Premise

- Read: the three manifests and `artifact.py`. Each has one `bench` file
  next to `buildinfo`, `kconfig` and `kernel`.
- Not measured: the reader on the other 52 manifests of the release by a
  run; the roles of each were compared with `Role` by reading.

## Approach

1. Add `Role::Bench` (`bench`), a role of a kernel (`of_kernel`); no other
   kind takes it.
2. The schema file and a row `added` at `next` in `schemas/CHANGES.md`.
3. Keep `uml-artifact.json` and `pvm-guest-artifact.json` of the release as
   fixtures (`tests/fixtures/podos-20261209-20df62d`); the schema test
   validates each.

## Prove

```sh
cargo test -p pod-release --all-features manifest
python3 -I scripts/check-schemas.py
```

## Done

2026-12-09, commit: the one of this entry on `w-roles` (call C2270).
`Role::Bench` is a role of a kernel (`of_kernel`); the schema file and the row
`added` of `schemas/CHANGES.md` (at `next`) have it. The fixtures
`tests/fixtures/podos-20261209-20df62d/uml-artifact.json` and
`pvm-guest-artifact.json` are the real manifests of the release. Test:
`crates/pod-release/src/manifest/tests/roles.rs::the_bench_file_of_a_user_mode_linux_kernel_has_the_role_bench`;
`schema.rs` validates both fixtures.

# T-4193: `pod-release`: a role that podos does not emit is an error with its name, and a test holds it (PodUtils/podvm#814, ask 2, unknown role)

**Source:** PodUtils/podvm#814 (COORD-328 of podvm, ask 2)
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podvm asks that an unknown role of the bundle is an error, not a skipped
file: its kit read `l2_guest_kernel` and lost the kernel with no error.
`Role` is a closed enum with `rename_all = "snake_case"`
(`crates/pod-release/src/manifest.rs:166`) and `read` (`crates/pod-release/src/manifest.rs:274`) maps a
failed parse to `Error::Refused`, so the ask holds already; no test holds
the line that names the role.

## Premise

- Read: `manifest::read` and the tests of `tests/build.rs` (a role of a
  kernel in a build is refused). Not read before: a test of a role name
  that is in no kind.
- The text of the refusal is `the manifest is not podos-artifact-1:
  unknown variant `ROLE`, expected one of ...`; it names the role.

## Approach

1. A table test in `crates/pod-release/src/manifest/tests/roles.rs`: the
   names `l2_guest_kernel`, `l2_kernel`, `l1_host_kernel`, `l1_host_modules`,
   a name of another case and an empty name are each refused with the name
   in the line.
2. No change of the reader.

## Prove

```sh
cargo test -p pod-release --all-features manifest::tests::roles
```

## Done

2026-12-09, commit: the one of this entry on `w-roles` (call C2273). Test:
`crates/pod-release/src/manifest/tests/roles.rs::an_unknown_role_is_an_error_that_names_the_role`
(six names, each refused with `unknown variant` and the name);
`::the_pvm_guest_kernel_has_the_roles_that_podos_emits` holds the roles of
`pvm-guest`. No change of the reader.

# T-4330: `pod-manual`: a `PAGER` that cannot start (`PAGER=nonexistent`) falls to the built-in pager with no line, while `PAGER=false` gets a line and the text (PodUtils/podssh#425)

**Source:** PodUtils/podssh#425 (COORD-186 of podssh), COLLABORATOR; from the seventh outside pass of podssh.
**Category:** defect
**Milestone:** M8
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`crates/pod-manual/src/pager.rs`, `show_with`, the `Err(_)` arm of `run_program`: a program that does not start goes to the built-in pager with no line. A program that starts and fails (T-1412) gets `end.words(..)` and the text with no pager. The setting is wrong in both cases, and only one says so.

## Premise

- Read: `crates/pod-manual/src/pager.rs` (`show_with`), T-1412, the copy of podssh#425.
- Not measured: a real terminal; the tests use the seam `show_with` with buffers.

## Approach

1. In the `Err(e)` arm, write one line on `err`, then the text on `out`, as the `failed()` arm does (the helper `unpaged`). For `NotFound`: "The pager X was not found. The text follows with no pager." Else: "The pager X did not start (CAUSE). The text follows with no pager." (`not_started_words`).
2. Tests: `PAGER=nonexistent` writes the line and the whole text; a cause other than `NotFound` gives the cause.
3. README of `pod-manual` and the module text tell the new rule. HANDOFF: draft lines for podssh (drops its own check in `PodUtils/podssh:crates/podssh-cli/src/pager.rs`), podnet, podvm and podrunner.

## Prove

```sh
cargo test -p pod-manual --all-features --lib pager
cargo clippy -p pod-manual --all-targets --all-features -- -D warnings
cargo fmt --all --check
```

## Done

2026-12-09, commit `59c6f4b9`: `show_with` writes one line on `err` when the pager does not start (`not_started_words`: "The pager X was not found. The text follows with no pager." for `NotFound`, else the cause), then the whole text unpaged, as for a pager that fails (T-1412); one helper `unpaged` serves both. Tests `a_pager_that_is_not_found_writes_one_line_and_the_text` and `a_pager_that_cannot_start_for_another_cause_gives_the_cause` in `crates/pod-manual/src/pager/tests.rs`; `cargo test -p pod-manual --all-features --lib pager` (23 passed) and clippy on the test machine.

# T-4340: `pod-hostprobe`: `hostfacts` gives `audit.rules` as `not read`; read the count of audit rules through the audit netlink

**Source:** T-3009 (GitHub #309, requirement 1, `auditd` active rule presence).
**Category:** feature
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`hostfacts::HostFacts::rows` reports `audit.rules` as `not read`. `/proc` and `/sys` give no count of audit rules, and the audit netlink (`NETLINK_AUDIT`, `AUDIT_LIST_RULES`) needs `CAP_AUDIT_CONTROL`.

## Premise

- Read: T-3009, `crates/pod-hostprobe/src/hostfacts/kernel.rs` (`Audit`).
- Not measured: the answer of `AUDIT_LIST_RULES` as a user with no capabilities (an error is expected), and a host with rules.

## Approach

1. Add a reader that sends `AUDIT_LIST_RULES` on a raw netlink socket (the `sys` module has the raw calls) and counts the replies. `Audit::rules` is `Option<usize>`: `None` on `EPERM`, and the row keeps `not read` with the errno.
2. Tests: a made-up reply buffer for the count; the `EPERM` case on a host with no capability.

## Prove

```sh
cargo test -p pod-hostprobe --all-features --lib hostfacts
```

## Done

2026-12-09, this commit. New file `crates/pod-hostprobe/src/hostfacts/auditnl.rs`: `rules()` opens a raw `NETLINK_AUDIT` socket, sends `AUDIT_LIST_RULES` (1013), waits with `ppoll` (1 s for each reply, at most 4096 reads) and counts the records until `NLMSG_DONE`. The pure `feed(buf, &mut count)` parses one datagram: it counts the 1013 records, stops at `NLMSG_DONE`, refuses `NLMSG_ERROR` with its errno (a code of 0 is skipped) and refuses a cut header, a length below 16 or a length past the buffer, with no panic. `Refusal` is `Errno`, `Malformed` or `NoAnswer`. `Audit` has `rules: Option<usize>` and `rules_reason: Option<String>`; `Audit::read_rules` fills them, and `hostfacts::read` calls it. `read_at` does not ask the netlink, so a test on a made-up tree does not depend on its host. The row `audit.rules` is the count, or `not read` with the source `audit netlink: EPERM` (or `no answer`, `malformed reply`, `audit netlink (not asked)`). Three new tests with made-up buffers; example `crates/pod-hostprobe/examples/hostfacts.rs`. On this host (root with `CAP_AUDIT_CONTROL`) the row is `0`. Commands: `cargo fmt --all --check`, `cargo clippy -p pod-hostprobe --all-targets --all-features -- -D warnings`, `cargo test -p pod-hostprobe --all-features` (296 lib tests pass), `cargo run -p pod-hostprobe --example hostfacts`.

# T-4367: `pod-hostprobe`: the pure parser of `/proc/net/tcp` builds on each OS (PodUtils/podssh#427)

**Source:** PodUtils/podssh#427 (COORD-188), T-3691.
**Category:** feature
**Milestone:** M2
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`pod-hostprobe` had the crate attribute `#![cfg(target_os = "linux")]`, so `pod_hostprobe::net::listen::{parse, parse_with}` (T-3691) did not exist in a build for Windows or macOS. podssh reads the rows of `/proc/net/tcp` and `/proc/net/tcp6` of the far host on a client that runs on any OS.

## Premise

- Read: `crates/pod-hostprobe/src/lib.rs`, `src/net.rs`, `src/net/{cloud,local,listen}.rs`, `src/net/listen/host.rs`.
- `net` and `net::listen` (but `listen::host`) use `std` only: no `crate::sys`, no libc call. `listen::host` uses `crate::sys::Errno` and reads `/proc`.
- The types of `listen` derive serde with the feature `report`; serde was a dependency of the Linux target only.

## Approach

1. Remove the crate attribute. Give each module and item of `lib.rs` but `net` the attribute `#[cfg(target_os = "linux")]`; `report` needs Linux and the feature.
2. `net::listen::host` and the tests of `net::listen` (they use `host`) keep the gate. The rest of `net` has none.
3. `serde`, `serde_json` and `schemars` move to the plain dependencies (still optional), so `--features report` builds the types of `listen` on each OS.
4. The example `hostfacts` has a `main` for Linux and a `main` that prints a line on another OS, so `cargo check --all-targets` passes there.
5. CI: the job `check-os` runs `cargo check --workspace --all-targets --all-features` on macOS and Windows; it covers the new surface.

## Prove

```sh
cargo check -p pod-hostprobe --target x86_64-pc-windows-gnu --all-features --all-targets
cargo check -p pod-hostprobe --target aarch64-apple-darwin --all-features --all-targets
cargo clippy -p pod-hostprobe --all-targets --all-features -- -D warnings
cargo test -p pod-hostprobe --all-features
```

## Done

2026-12-10, this commit. The crate attribute is gone; `lib.rs` gates each module and item but `net` by `target_os = "linux"`, `net::listen::host` and the tests of `listen` keep the gate, and the serde dependencies are not gated. `parse`, `parse_with`, `Family`, `Order`, `Parsed` and `Listener` build on each OS, with the feature `report` too. Call C2416. Commands: the four of Prove with `RUSTFLAGS="-D warnings"` for the two checks: all pass (298 lib tests and the integration tests pass on Linux). Not measured: a run on a Windows or macOS host (`check-os` of CI checks the build; the parser tests run on Linux).

# T-4368: `pod-hostprobe`: a reader of the memory that a host leaves: `memory::{meminfo, room, room_up, left}` (PodUtils/podvm#819)

**Source:** PodUtils/podvm#819 (COORD-332; author COLLABORATOR).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm keeps its own readers of `MemAvailable` and `MemTotal` of `/proc/meminfo`, and of the room of a cgroup2 (`memory.max` less `memory.current`) from the cgroup of the caller up to the root (`boxes/size.rs`, `run/tmpfs.rs`). `pod_hostprobe::usage` reads the use of a cgroup, not the room that is left, and no crate reads `/proc/meminfo`. A sibling that sizes a guest or a pool (podrunner, podnet) needs the same rule.

## Premise

- Read: the ask; `crates/pod-hostprobe/src/usage.rs` (`bytes` parses a number of bytes), `crates/pod-hostprobe/src/hostfacts.rs` (readers that take a root).
- `python3 -I scripts/codegraph.py similar meminfo cgroup memory max current` finds no reader of the room.
- Not read: the copies in podvm.

## Approach

1. A module `pod_hostprobe::memory` (Linux only, as the other host modules). Parsers of text: `meminfo(text) -> Meminfo { total, available }` (kB times 1024, checked; `None` for an absent field, not a number, another unit or an overflow) and `own_cgroup(text)` (the `0::PATH` line; absolute; no `..`).
2. Readers that take a root: `room(dir)` (`memory.max` less `memory.current`, saturating at 0; `None` for `max` or a file that is missing) and `room_up(root, own)` (the least room from `own` up to `root`; `None` for a path with `..`).
3. `left()` reads this host and gives the least of `MemAvailable` and `room_up`.
4. Tests on made-up trees under the temporary directory.

## Prove

```sh
cargo test -p pod-hostprobe --all-features memory
```

## Done

2026-12-10, this commit. `crates/pod-hostprobe/src/memory.rs` has `Meminfo`, `meminfo`, `own_cgroup`, `room`, `room_up`, `left` and the constants `CGROUP_ROOT`, `MEMORY_MAX`, `MEMORY_CURRENT`; the number parse reuses `usage::bytes`. Eight tests hold the parsers on good and bad text, `room` on `max` and on numbers (and the saturation at 0), `room_up` on a tree of three levels where the middle level is the least, the refusal of `..` and of a relative path. Command: the Prove line passes. Not measured: a run under a cgroup2 limit on a host.

# T-4369: `pod-enter`: the rule `binds_host_proc` is public as `pod_enter::binds_host_proc` (PodUtils/podvm#818)

**Source:** PodUtils/podvm#818 (COORD-331, a take of `v0.92.0`; author COLLABORATOR).
**Category:** feature
**Milestone:** M6
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

`ns_optional::binds_host_proc` decides that the child binds the host's `/proc` after a refused fresh proc. It is `pub` in a private module and has no re-export, so `run/proc_mount.rs` of podvm keeps a copy of the rule. `calls_for_bind` and `devpts_instance` of the same module are exported already.

## Premise

- Read: `crates/pod-enter/src/ns_optional.rs`, the `pub use ns_optional` of `lib.rs`, the ask.
- Not read: the copy in `run/proc_mount.rs` of podvm.

## Approach

1. Add `binds_host_proc` to the `pub use ns_optional::{...}` of `lib.rs`.
2. Give the function a doc that names its inputs (the errno of the fresh proc, the user namespace of the rung, the root of the caller, the PID namespace of the entry).
3. A test through the crate path.

## Prove

```sh
cargo test -p pod-enter --all-features binds_host_proc
```

## Done

2026-12-10, this commit. `pod_enter::binds_host_proc(e, user, caller_root, pid)` is exported; its test `binds_host_proc_is_public` calls it by the crate path. Command: the Prove line passes. podvm drops `run/proc_mount.rs` at its take (the draft line is in `docs/HANDOFF.md`).

# T-4615: `pod-broker`: the test of the Go client takes each program with the name `go` for the Go toolchain

**Source:** the full check of v0.99.0 on a plain machine, 2026-12-29.
**Category:** defect
**Milestone:** M8
**Priority:** P3
**Effort:** S
**Status:** partial

## Problem

`go_takes_the_bundle_by_ssl_cert_file` fails on a host whose `go` is another program: `go build: Go: Unknown option: build`.

## Premise

- Measured: the image of the machine has a program `/usr/bin/go` that answers `go version` with `Go: Unknown option: version`.
- Read: `need` in `crates/pod-broker/tests/clients/mod.rs` looks for the name in `PATH` alone.

## Approach

`need_go` asks `go version` first. With another answer the test writes its skip line, as on a host with no `go`.
`scripts/ci/broker-clients-tests.sh` makes a skip a failure, so `ci` still runs the client.

## Prove

```sh
cargo test -p pod-broker --all-features --test tls_clients go
```
