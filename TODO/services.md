

# T-930: `pod-services`: the Syncthing relay DVWOU27 moved to 61.223.4.2; cloudflared 2026.11.1 changed `quick_tunnel.go` (services 44282821174)

**Source:** the scheduled run 44282821174 of `services.yml` at `4161d8d`: two `MOVED` lines and one `FAILED` line.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

- `MOVED syncthing-relay http-json`: the endpoint `relay-dvwou27` of `crates/pod-services/services/syncthing-relay.toml` is `1.168.112.83`; the service gives the host `61.223.4.2` (source: https://relays.syncthing.net/endpoint/full).
- `MOVED cloudflare-tunnel-edge github-files`: `cmd/cloudflared/tunnel/quick_tunnel.go` of the fact `cloudflared-files` is `637457fc...` at `2026.10.7`; the service gives `9cdabc42...` at `2026.11.1`.
- `FAILED node-xhttp-193-160-208-240 proxy-banner`: the TLS handshake at `193.160.208.240:443` ended with an EOF.

## Premise

- Read: the log of the job `watch`; `quick_tunnel.go` at both tags (the mirror of the forge): the one change is that a quick tunnel no longer sets the protocol to `quic` when the user gives none, so the protocol stays `auto`. `pod-cloudflare` has `Protocol::Auto` as its default, so no change of code follows.
- The same file sets `HaConnections` to 1 for a quick tunnel, at both tags. `Config::default()` of `pod-cloudflare` has `ha_connections: 2` (T-915 saw the second leg). That difference is T-931.
- The `FAILED` line: the new dispatch of `services.yml` with `service=node-xhttp-193-160-208-240` (run 44284797019, 2026-11-18) passed: a failure of the host of the run, no fault of the node.

## Approach

Set the host of `relay-dvwou27` to `61.223.4.2` with the read date 2026-11-18 (the device id stays). Set the sum of `quick_tunnel.go` to `9cdabc42...`, the tag of the measure to `2026.11.1`, and the read date.

## Prove

```sh
cargo test -p pod-services --all-features
```

A dispatch of `services.yml` with `service=syncthing-relay` and `service=cloudflare-tunnel-edge` gives `holds`.

## Done

2026-11-18: `crates/pod-services/services/syncthing-relay.toml`: the endpoint `relay-dvwou27` is `61.223.4.2` (read 2026-11-18). The pin of cloudflared moves to `2026.11.1` (`518d7f7`, released 2026-11-17) in `crates/pod-cloudflare/src/cloudflare/cloudflared-pin.txt` and in the facts `cloudflared-tag`, `cloudflared-commit`, `cloudflared-released` and `cloudflared-files`: each pinned file has the same sum at `2026.11.1` but `quick_tunnel.go` (read through the mirror of the forge: 9 of 10 the same, and `connection/protocol.go` the same). The one change of `quick_tunnel.go` (no forced `quic` for a quick tunnel) asks nothing of `pod-cloudflare`, whose default is `Protocol::Auto`. A test that read the old tag as text reads `speaks()` now; the test of the date reads 2026-11-17. The `FAILED` node passed on a new dispatch (run 44284797019). `cargo test -p pod-services --all-features` and `cargo test -p pod-cloudflare --all-features --lib` (195) pass. The tests: `crates/pod-services/tests/api.rs::a_fact_is_read_by_its_type` (the date of the pin) and `speaks_names_the_tag_of_the_pin` of `crates/pod-cloudflare/src/cloudflare/mod.rs` (the tag).

# T-1093: `services.yml` 45009160652: three `.xyz` RDAP records refused, three Trojan nodes gone, the Syncthing relay DVWOU27 at a new address, and two hosts dark to the runner

**Source:** the scheduled run 45009160652 of `services.yml` at `50aa5e0b` (2026-11-22, job `watch` 137167379735), the scheduled run before it, 44891418606 (2026-11-21, job `watch` 136807841812), and the scheduled run after it, 45159148662 at `23248f8` (2026-11-23, job `watch` 137639710258).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The step "Each watch" gave `210 hold, 0 skipped, 2 first with no answer, 7 moved or failed`:

- `FAILED node-trojan-66-163-112-121 proxy-banner`: "could not connect to 66.163.112.121:443: Connection refused (os error 111)".
- `FAILED freedos-image http-sha256`: "connecting to download.freedos.org:443 timed out after 29s".
- `FAILED localtunnel tls-name`: "connecting to localtunnel.me:443 timed out after 29s".
- `FAILED gosuda-portal rdap`, `FAILED openbare-xyz rdap`, `FAILED opentunnel rdap`: "https://rdap.centralnic.com/xyz/domain/NAME answered HTTP 403; https://rdap.org/domain/NAME answered HTTP 403".
- `MOVED syncthing-relay http-json`: "endpoint relay-dvwou27 is 61.223.4.2; the service gives host "1.168.95.18" (source: url https://relays.syncthing.net/endpoint/full, read 2026-11-18)".

The run of 2026-11-21 gave `214 hold, 0 skipped, 2 first with no answer, 3 moved or failed`: `FAILED (first no answer)` for `node-trojan-66-163-112-121` ("tls handshake eof") and `freedos-image` (the same time-out), `FAILED localtunnel tls-name` (the same time-out), `FAILED temp-sh http-status` (T-1034), and `MOVED syncthing-relay` for the relay YIRRKOD (not in the pool at that read). The three `rdap` watches held on 2026-11-21.

The run of 2026-11-23 gave `214 hold, 0 skipped, 1 first with no answer, 4 moved or failed`: `FAILED` for `node-trojan-66-163-112-121`, `node-trojan-169-197-140-218` and `node-trojan-216-238-104-154` (each "Connection refused (os error 111)"), `FAILED (first no answer) node-trojan-45-63-30-142` ("tls handshake eof"), and the same `MOVED syncthing-relay` line. `freedos-image`, `localtunnel tls-name` and the three `rdap` watches held.

## Premise

- Read: the logs of both jobs through the mirror of the forge; the scheduled runs 44715667153 (2026-11-20), 44282821174 (2026-11-18) and 44067490108 (2026-11-17); `crates/pod-services-watch/src/rdap.rs`; T-685, T-855 and T-930.
- RDAP, measured here on 2026-11-23: `https://rdap.centralnic.com/xyz/domain/openbare.xyz` and `.../opentunnel.xyz` answer 403 (an HTML page of nginx), also with the user agent of the watch; `https://rdap.org/domain/openbare.xyz` answers 302 to the same URL. On 2026-11-15 the same URL answered 200 here (T-685). Thus the registry refuses more than one cloud range, on more than one day. IANA's list of the registrar ids (`https://www.iana.org/assignments/registrar-ids/registrar-ids-1.csv`) gives the RDAP base of each registrar: 1068 (NameCheap) `https://rdap.namecheap.com/`, 1910 (Cloudflare) `https://rdap.cloudflare.com/rdap/v1/`. The registrar of `gosunuts.xyz` and `openbare.xyz` is 1068, of `opentunnel.xyz` 1910 (the registry's id `D...-CNIC` and the registrar, read through `who-dat.as93.net`). Here, `https://rdap.namecheap.com/domain/openbare.xyz` answers 200 with the event `registrar expiration` 2027-01-17 alone, `.../gosunuts.xyz` 2027-03-01; `https://rdap.cloudflare.com/rdap/v1/domain/opentunnel.xyz` answers 200 with `expiration` 2028-03-30. Each date is the date of the run of 2026-11-21.
- `node-trojan-66-163-112-121`: no answer on two scheduled runs in a row (2026-11-21 a TLS handshake that ended, 2026-11-22 a refused connect); it held on 2026-11-20. The link is still in the list of barry-far (4 lines with `@66.163.112.121:`, read 2026-11-23); the lists are made by a robot and keep dead nodes. The proxy of this sandbox resets a connect to an IP literal: no read of the node here.
- `syncthing-relay`: the pool (`https://relays.syncthing.net/endpoint/full`, read here 2026-11-23) gives DVWOU27 (the same device id, `providedBy=xlionjuan`, `globalLimitBps=3000000`, location TW) at `relay://1.168.95.18:443`, with `startTime` 2026-11-18T16:28:17Z and `uptimeSeconds` 408506 (4.7 days). Its address was `1.168.114.174` until 2026-11-12, `1.168.112.83` until 2026-11-16 (T-790), `61.223.4.2` until 2026-11-18 (T-930), and is `1.168.95.18` now: the relay restarts at each new address. YIRRKOD is in the pool again at `85.121.51.152:443`, as the file says.
- `node-trojan-169-197-140-218` and `node-trojan-216-238-104-154`: a refused connect on two scheduled runs in a row (2026-11-22 first no answer, 2026-11-23 `FAILED`); the four nodes that a refused connect or an ended handshake met are of the same lists and the same form of link.
- `localtunnel` and `freedos-image`: see T-1096.

## Approach

- RDAP: a second source, as the Done of T-685 says. A new optional argument `registrar` of the watch `rdap` (the IANA id of the registrar). Where the registry's server and `rdap.org` give no record, the watch reads the RDAP base of the registrar from IANA's list of the registrar ids and asks it; it takes `expiration`, else `registrar expiration`. The line of the run keeps the refusals. The three `.xyz` watches name their registrar. A test with a stand-in, and a plant.
- `node-trojan-66-163-112-121`, `node-trojan-169-197-140-218` and `node-trojan-216-238-104-154`: each leaves as `node-trojan-167-88-61-175` left (T-855): its file, the count of the rows `node-*` in `crates/pod-services/README.md` (6 to 3); the next hand-off tells podssh (PodUtils/podssh@T-574). `node-trojan-45-63-30-142` stays: its first no answer waits for the next scheduled run (call C153).
- `syncthing-relay`: the relay DVWOU27 leaves the set by call C104 (up 7 days or more at the read; it was up 4.7 days) and the new call C901 (a relay at a new address leaves the set). Its endpoint and its fact go; the count of the README row goes from 25 to 24. Its consumers (podssh, PodUtils/podssh@T-571; podnet) read the set at the next tag.

## Prove

```sh
cargo test -p pod-services-watch --all-features --test watches -- apis::rdap
cargo test -p pod-services --all-features
sh scripts/plant-each.sh services-rdap-registrar
```

A dispatch of `services.yml` with `kind=rdap`, and with `service=syncthing-relay`, gives `holds`.

## Done

2026-11-23. `crates/pod-services-watch/src/rdap.rs`: the optional argument `registrar` (an IANA registrar id); where the registry's server and `rdap.org` give no record, the watch reads the RDAP base of the registrar from IANA's list of the registrar ids (`Bases::rdap_registrars`) and asks it; the event `expiration`, else `registrar expiration`; a record after a refusal keeps the refusals in its line. `gosuda-portal` and `openbare-xyz` name the registrar 1068, `opentunnel` 1910. The test `apis::rdap_reads_the_registrar_where_each_server_refuses` (`crates/pod-services-watch/tests/watches/apis.rs`; it fails on the code before the fix, which has no argument `registrar`) and the plant `services-rdap-registrar` (`scripts/plants/services-rdap-registrar.plant`); the patch of the plant `services-rdap-any-end` follows the new lines. `node-trojan-66-163-112-121`, `node-trojan-169-197-140-218` and `node-trojan-216-238-104-154` left (their files; the README row `node-*` counts 3). The relay DVWOU27 left `syncthing-relay` by calls C104 and C901 (the README row counts 24). Here, through the proxy of this sandbox: `cargo run -q -p pod-services-watch -- --kind rdap --service openbare-xyz --service gosuda-portal --service opentunnel` gives 3 hold, each read at the registrar's server after the two 403 answers (`gosunuts.xyz` until 2027-03-01, `openbare.xyz` until 2027-01-17, `opentunnel.xyz` until 2028-03-30). `cargo test -p pod-services-watch -p pod-services --all-features` passes (182 tests) and clippy of both crates is clean. The consumers podssh (PodUtils/podssh@T-574, PodUtils/podssh@T-571) and podnet read the smaller sets at the next tag. A dispatch of `services.yml` with `kind=rdap` checks the registrar's servers from a runner.

# T-1096: `pod-services`: `localtunnel.me` and `download.freedos.org` give no answer to the runners of GitHub on each run, but answer other networks

**Source:** the scheduled runs of `services.yml` 44715667153 (2026-11-20), 44891418606 (2026-11-21) and 45009160652 (2026-11-22), found in T-1093.
**Category:** measurement
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`localtunnel tls-name` timed out on the TCP connect to `localtunnel.me:443` (29 s) on three scheduled runs in a row (first no answer on 2026-11-20, then `FAILED`). `freedos-image http-sha256` timed out on the TCP connect to `download.freedos.org:443` on two runs in a row (2026-11-21 and 2026-11-22). Both held on 2026-11-17 and 2026-11-18; `freedos-image` held on 2026-11-20. The rule of call C153 holds only the first day of no answer: a host that drops the address ranges of the runners makes each scheduled run red, and the other findings hide behind it. The consumers that fetch these hosts on a runner of GitHub meet the same: podvm downloads the FreeDOS zip (`PodUtils/podvm experiments/369-windows-tcg-dos.sh`), podssh opens localtunnel tunnels.

## Premise

- Measured here on 2026-11-23 through the proxy of this sandbox: `https://localtunnel.me/` answers 302, and `https://download.freedos.org/1.4/FD14-LiteUSB.zip` answers 200 with 17671175 bytes and the SHA-256 of the fact (`857dcd2e...`). Through `fetch.web.pkgforge.dev` (the egress of Cloudflare): `localtunnel.me` answers 503 "Tunnel Unavailable" from its own server (`x-localtunnel-status`), and its certificate (`domain.web.pkgforge.dev`) is valid for `localtunnel.me` until 2027-02-08. DNS over HTTPS (`dns.google`): `localtunnel.me` A `193.34.76.44`, `download.freedos.org` A `173.236.240.244` (DreamHost), and no AAAA for `download.freedos.org`: no fault of IPv6.
- The same zip (17671175 bytes) is on the archive of the FreeDOS project at ibiblio (`https://www.ibiblio.org/pub/micro/pc-stuff/freedos/files/distributions/1.4/FD14-LiteUSB.zip`, read here 2026-11-23: 200, the same length).
- Not measured: a connect from a runner by hand. This sandbox cannot dispatch a workflow.

## Approach

1. The coordinator dispatches `services.yml` with `service=localtunnel` and `service=freedos-image`: a fourth read from a runner, at another time of the day.
2. When the time-outs stay: `freedos-image` gets a second endpoint at ibiblio with its own `http-sha256` watch and the same sum, and podvm gets the mirror as a fallback in the hand-off. For a host that drops the runners and answers other networks, a watch argument (for example `runner-dark = "REASON"`) makes a no answer a `skipped` line with the reason (as the skips of `pod-services-watch`), while each other failure stays a failure; record it as a call. When a dispatch holds, the time-outs were of the host; close with that run.

## Prove

```sh
cargo test -p pod-services --all-features
cargo test -p pod-services-watch --all-features
```

A dispatch of `services.yml` with `service=localtunnel` and `service=freedos-image` passes.

## Correction

2026-11-23, no change of code. The scheduled run 45159148662 of `services.yml` at `23248f8` (2026-11-23, job `watch` 137639710258) gave `holds freedos-image http-sha256: the SHA-256 of https://download.freedos.org/1.4/FD14-LiteUSB.zip is the fact's` and `holds localtunnel tls-name: localtunnel.me verified at localtunnel.me:443`. The time-outs of 2026-11-20 to 2026-11-22 were of the hosts or of their routes to the runners, not a block of the runners that stays; the watches stay as they are. Time-outs of the same watches on three scheduled runs in a row reopen this entry with step 2 of the Approach.

2026-12-09, the run 48222721244 of `services.yml` (workflow_dispatch at `174bb1e`, job `watch`) gave `FAILED freedos-image http-sha256: GET https://download.freedos.org/1.4/FD14-LiteUSB.zip: opening the connection: connecting to download.freedos.org:443 timed out after 29s`. The watch times out again, as in the Premise. The fix stays as step 2 of the Approach.

# T-1150: `pod-services-watch`: a watch of the facts of RFC 5780 of a STUN server (OTHER-ADDRESS, CHANGE-REQUEST, RESPONSE-PORT)

**Source:** the review of PodUtils/podcrates#256 (T-802).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

`easybell-stun` has the facts `rfc5780` and `response-port`
(`crates/pod-services/services/easybell-stun.toml`), and `pod-natprobe`
takes a server with `rfc5780 = true` for the tests of filtering. Its only
watch is `stun-binding`, which checks a Binding success. No watch checks
that the server still gives OTHER-ADDRESS, answers a CHANGE-REQUEST from
the other address and port, and sends to the port of RESPONSE-PORT. The
fact `response-port` comes from a measurement of the author of
PodUtils/podcrates#256 alone, which this session cannot repeat (no UDP way
out).

## Premise

- Read: `crates/pod-services-watch/src/stun.rs` (the watch `stun-binding`);
  `crates/pod-turn/src/stun_nat.rs` (`NatRequestBuilder`, the readers of
  OTHER-ADDRESS and RESPONSE-ORIGIN); the list
  pradt2/always-online-stun:valid_nat_testing_hosts.txt (read 2026-11-24:
  `stun.easybell.de:3478`; the list checks OTHER-ADDRESS only).
- Measured 2026-11-24 from this session: `stun.easybell.de` A
  `138.201.243.186` (`dns.google`); a UDP Binding request got no answer (no
  UDP way out).
- Not measured: the answers of easybell to CHANGE-REQUEST and
  RESPONSE-PORT.

## Approach

1. A watch kind `stun-rfc5780` (arguments `endpoint`, `facts`): a Binding
   request; the answer has OTHER-ADDRESS with another IP and another port,
   and RESPONSE-ORIGIN equal to the source of the datagram. Then a
   request with CHANGE-REQUEST 0x06 to the primary address gets its answer
   from OTHER-ADDRESS, and one with 0x02 from the other port of the
   primary IP. With the fact `response-port`, a request with RESPONSE-PORT
   from a socket gets its answer at a second socket of the run.
2. A stand-in of two loopback sockets (two ports of 127.0.0.1) proves the
   watch, and a plant that skips the check of the source must fail its
   test.
3. Add the watch to `easybell-stun.toml`, the kind to the table of
   `crates/pod-services/README.md`, and the hosts to row L19 of
   `docs/live-calls.md`.

## Prove

```sh
cargo test -p pod-services-watch --all-features stun_rfc5780
cargo test -p pod-services --all-features
sh scripts/plant-each.sh --apply
```

A dispatch of `services.yml` with `service=easybell-stun` passes.

# T-1223: `services.yml` 45394042840: the Syncthing relay WMYMARB at a new address, the Trojan node `node-trojan-45-63-30-142` gone, and two hosts with a first no answer

**Source:** the scheduled run 45394042840 of `services.yml` at `6d3f754` (2026-11-24, job `watch` 138444977173).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The step "Each watch" gave `213 hold, 0 skipped, 2 first with no answer, 2 moved or failed`:

- `MOVED syncthing-relay http-json`: the endpoint `relay-wmymarb` of `crates/pod-services/services/syncthing-relay.toml` is `189.146.18.236`; the service gives the host `187.142.242.141` (source: https://relays.syncthing.net/endpoint/full, read 2026-11-12).
- `FAILED node-trojan-45-63-30-142 proxy-banner`: "TLS for connectwithemployerstohireyouridealteam.com at 45.63.30.142:443: tls handshake eof". The run of 2026-11-23 gave `FAILED (first no answer)` for the same node and the same text (T-1093).
- `FAILED (first no answer) node-trojan-64-176-7-205 proxy-banner`: "64.176.7.205:443: connecting to 64.176.7.205:443 timed out after 29s".
- `FAILED (first no answer) freedos-image http-sha256`: "connecting to download.freedos.org:443 timed out after 29s".

`temp-sh http-status` held: `https://temp.sh/upload answered 405` (T-1034).

## Premise

- Read: the log of the job (the URL of the log from the GitHub MCP tool); `crates/pod-services/services/syncthing-relay.toml`; T-1093, T-1096; call C901.
- `syncthing-relay`: the pool (`https://relays.syncthing.net/endpoint/full`, read here 2026-11-24) gives the device WMYMARB (`providedBy=TacosAlPastor`, no rate limit, location MX) at `relay://187.142.242.141:443`, with `startTime` 2026-09-23 and `uptimeSeconds` 5328936 (61.7 days). The start time is the same as at the read of 2026-11-12 (49 days then): the relay did not restart, only its address changed. Call C901 removes a relay at a new address because the restart resets the uptime; here the uptime is far over the 7 days of call C104, so the relay stays with its new host.
- `node-trojan-45-63-30-142`: no answer on two scheduled runs in a row with the same text (2026-11-23 first no answer, 2026-11-24 `FAILED`). The link is still in the list of barry-far (7 lines with `@45.63.30.142:` or `@64.176.7.205:`, read here 2026-11-24): the lists are made by a robot and keep dead nodes. The proxy of this sandbox resets a connect to an IP literal: no read of the node here.
- `node-trojan-64-176-7-205`: a first no answer. It held on 2026-11-23. The rule of call C153 waits for the next scheduled run.
- `freedos-image`: a first no answer. It held on 2026-11-23 (T-1096) and timed out on 2026-11-21 and 2026-11-22. T-1096 reopens at three runs in a row; the tally is 3 of the last 4 runs, not in a row.

## Approach

- `syncthing-relay`: set the host of `relay-wmymarb` to `187.142.242.141` with the read date 2026-11-24 and the uptime of 61 days in its note (the device id stays).
- `node-trojan-45-63-30-142` leaves as `node-trojan-167-88-61-175` left (T-855) and the three nodes of T-1093: its file, and the count of the row `node-*` in `crates/pod-services/README.md` (3 to 2). The next hand-off tells podssh (PodUtils/podssh@T-574), the consumer of the nodes. Two files `node-*` stay: `node-trojan-64-176-7-205` and `node-xhttp-193-160-208-240`.
- `node-trojan-64-176-7-205` and `freedos-image` wait for the next scheduled run. When `node-trojan-64-176-7-205` fails again, it leaves in the same way. When `freedos-image` times out on the next run too, T-1096 reopens with its step 2.

## Prove

```sh
cargo test -p pod-services -p pod-services-watch --all-features
cargo run -q -p pod-services-watch -- --service syncthing-relay
```

## Done

2026-11-24. `crates/pod-services/services/syncthing-relay.toml`: the endpoint `relay-wmymarb` is `187.142.242.141` (read 2026-11-24, up 61 days) and the note of its fact names the new host. The file of the node `node-trojan-45-63-30-142` is gone; the row `node-*` of `crates/pod-services/README.md` counts 2. `cargo test -p pod-services -p pod-services-watch --all-features` passes, and `--service syncthing-relay` gives `holds` (24 endpoints). The tests: `each_syncthing_relay_is_an_ip_literal_on_443_with_its_device_id` and `the_watch_of_the_syncthing_relays_holds_each_endpoint_to_the_pool` (`crates/pod-services/tests/syncthing.rs`) and `a_proxy_node_link_is_a_form_that_podssh_reads` (`crates/pod-services/tests/public_carriers.rs`). The consumers: podssh (PodUtils/podssh@T-571, PodUtils/podssh#209) and podnet read the relay set, and podssh reads the nodes; they take the change at the next tag. Commit: see `git log` for T-1223.

# T-1415: `services.yml` 45603028501: the Trojan node `node-trojan-64-176-7-205` gone, and the mailbox of magic-wormhole with an HTTP 500

**Source:** the scheduled run 45603028501 of `services.yml` at `cd7cb5a` (2026-11-25, job `watch` 139166564269).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The step "Each watch" gave `214 hold, 0 skipped, 0 first with no answer, 2 moved or failed`:

- `FAILED magic-wormhole-mailbox websocket-upgrade`: "wss://relay.magic-wormhole.io/v1 refused the upgrade: HTTP 500: Internal Server Error".
- `FAILED node-trojan-64-176-7-205 proxy-banner`: "64.176.7.205:443: connecting to 64.176.7.205:443 timed out after 29s".

## Premise

- Read: the log of the job (`gh run view 45603028501 --log-failed`); `crates/pod-services/services/magic-wormhole-mailbox.toml`; T-1223; calls C153 and C155.
- `node-trojan-64-176-7-205`: it held on 2026-11-23, gave a first no answer on 2026-11-24 (T-1223) and timed out again on 2026-11-25. The last scheduled run had a failure of the same class, so by call C153 the failure is a finding. T-1223 says that the node leaves in this case.
- `magic-wormhole-mailbox`: an HTTP 500 is an answer of the server, not a no answer (call C155), so call C153 does not give it a first failure: the run is red at the first one. The host and the path did not move: the watch `github-file` of the same service holds, and `public_relay.py` of upstream still names `relay.magic-wormhole.io`. The run by hand from this sandbox (`cargo run -q -p pod-services-watch -- --service magic-wormhole-mailbox`, 2026-11-25) gave the same text: `FAILED ... HTTP 500: Internal Server Error`, and the `github-file` watch held. A server on the host answers, so the service is not gone. The cause of the 500 on the upgrade is not known here: it can be a fault of the server of the host, or a change in the way that it takes an upgrade. One read from two hosts is not enough to call it a change of the service.

## Approach

- `node-trojan-64-176-7-205` leaves as `node-trojan-45-63-30-142` left (T-1223): its file, and the count of the row `node-*` in `crates/pod-services/README.md` (2 to 1). One file `node-*` of the kind `proxy-node` stays besides the node `node-xhttp-193-160-208-240`. The next hand-off tells podssh (PodUtils/podssh@T-574), the consumer of the nodes.
- `magic-wormhole-mailbox` keeps its file. The rule for the next scheduled run: when the `websocket-upgrade` watch gives a 5xx again on the next run, this entry reopens with step 2: read the upgrade with the mailbox client `pod-wormhole` against the host, and compare it with `leastauthority-mailbox`. When the watch holds, the 500 was a fault of the moment and this entry stays done. When the host gives no answer, or its upstream file names another host, the file changes by call C153.

## Prove

```sh
cargo test -p pod-services -p pod-services-watch --all-features
cargo run -q -p pod-services-watch -- --service magic-wormhole-mailbox
```

## Done

2026-11-25. The file of the node `node-trojan-64-176-7-205` is gone, and the row `node-*` of `crates/pod-services/README.md` counts 1. `magic-wormhole-mailbox` is not changed; its watch still gives HTTP 500 from this sandbox, and the next scheduled run decides by the rule in the Approach. `cargo test -p pod-services -p pod-services-watch --all-features` is the proof; the tests are `a_proxy_node_link_is_a_form_that_podssh_reads` (`crates/pod-services/tests/public_carriers.rs`) and the tests of the catalog. The consumer: podssh (PodUtils/podssh@T-574) reads the nodes and takes the change at the next tag. Commit: see `git log` for T-1415.

2026-11-26: the scheduled run 45805546683 held `magic-wormhole-mailbox`; the 500 was a fault of the moment.

# T-1513: `services.yml` 45805546683: the Tailscale DERP region 24 gone, and the runner pin of GitHub Actions past 30 days with no newer release

**Source:** the scheduled run 45805546683 of `services.yml` at `d5f0451` (2026-11-26, job `watch`).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The step "Each watch" gave `213 hold, 0 skipped, 0 first with no answer, 2 moved or failed`:

- `MOVED tailscale-derp http-json`: the hosts `derp24b.tailscale.com`, `derp24c.tailscale.com` and `derp24d.tailscale.com` are endpoints of `crates/pod-services/services/tailscale-derp.toml`; the service gives no such `HostName` at `/Regions`.
- `MOVED github-actions-runner github-release`: `runner-tag` is v2.338.2; the service gives a release of 31 days, past 30; the newest is v2.338.2 (source read 2026-11-11).

`magic-wormhole-mailbox` held on this run (`websocket-upgrade` upgraded).

## Premise

- Read: the log of the job (`gh run view 45805546683 --log-failed`); `crates/pod-services/services/tailscale-derp.toml`; `crates/pod-services/services/github-actions-runner.toml`; `crates/pod-services-watch/src/github.rs`; T-1415.
- `tailscale-derp`: the map `https://login.tailscale.com/derpmap/default` (read here 2026-11-26 through `fetch.web.pkgforge.dev` and direct) has 27 regions and 93 nodes. Region 24 (Honolulu) is not in it: the ids go 1 to 23 and 25 to 28. The map also has one node that the file did not have: `derp14e.tailscale.com` in region 14 (Amsterdam). The file had 95 endpoints, so the count is 95 - 3 + 1 = 93.
- `github-actions-runner`: the newest release of `actions/runner` is v2.338.2, published 2026-10-26 (read here 2026-11-26). No newer runner exists. The rule of GitHub (an update within 30 days of a new release) cannot apply to a pin that is the newest release. The watch computes the age from the day of publication of the pin, not from the read date of the fact, so a new read date alone does not make the watch hold: after 30 days the watch fails on each run until a new release comes, with no change of the service. This is a defect of the watch `github-release`.

## Approach

- `tailscale-derp.toml`: remove the three endpoints `hnl-1`, `hnl-2` and `hnl-3`; add `ams-4` for `derp14e.tailscale.com` (read 2026-11-26). Change the count in `crates/pod-services/README.md` (93 in 27 regions) and in the test `the_tailscale_fleet_holds_the_four_servers_and_a_watch_of_the_hosts`.
- `crates/pod-services-watch/src/github.rs`: the watch `github-release` holds when the pin is the newest release, at any age. It fails by age only when a newer release exists. A test covers the case.
- `github-actions-runner.toml`: the read date of the facts is 2026-11-26; the comment of the file states the rule.
- The consumers: podssh and podnet read the DERP set and take the change at the next tag. The runner pin has no new value: the runner image of podrunner and podvm keeps v2.338.2.

## Prove

```sh
cargo test -p pod-services -p pod-services-watch --all-features
cargo run -q -p pod-services-watch -- --service tailscale-derp
cargo run -q -p pod-services-watch -- --service github-actions-runner
```

## Done

2026-11-26. `crates/pod-services/services/tailscale-derp.toml`: the endpoints of region 24 (`hnl-1` to `hnl-3`) are gone, `ams-4` (`derp14e.tailscale.com`) is new, and the set counts 93 endpoints in 27 regions (`crates/pod-services/README.md` and `the_tailscale_fleet_holds_the_four_servers_and_a_watch_of_the_hosts` in `crates/pod-services/tests/api.rs` say 93). `crates/pod-services-watch/src/github.rs`: `github-release` holds when the pin is the newest release; the test `github_release_wants_a_young_pin` (`crates/pod-services-watch/tests/watches/apis.rs`) covers a pin that is the newest and past the age. `github-actions-runner.toml`: `runner-tag` stays v2.338.2 (still the newest on 2026-11-26), with the new read date. The consumers: podssh and podnet read the DERP set and take the change at the next tag. Commit: see `git log` for T-1513.

# T-1660: `services.yml`: `hostc` now holds `PROTOCOL_VERSION = 6`; the watch holds 5

**Source:** the scheduled run `services` 46410735238 at `04c5d29d` (2026-11-30, job `watch`).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The watch gives: "FAILED hostc http-text:
https://raw.githubusercontent.com/akazwz/hostc/HEAD/packages/protocol/src/constants.ts
does not hold "export const PROTOCOL_VERSION = 5;"". The file now
says `export const PROTOCOL_VERSION = 6;`, with the comment "Bumped on
any incompatible wire change. Client and server must match exactly."

## Premise

- Read: the log of the run; `crates/pod-services/services/hostc.toml`.
- Not read: the change of the wire of hostc from 5 to 6; whether a crate
  of podcrates speaks the hostc wire.

## Approach

1. Read the commits of hostc that changed the version, and each crate of
   podcrates that speaks to hostc.
2. When a crate speaks the wire, port the change and its test. Then set
   the watch to the new value.

## Prove

```sh
cargo run -q -p pod-services-watch -- --service hostc
```

## Done

2026-12-02. No crate of podcrates speaks the wire of hostc: only the catalog entry `crates/pod-services/services/hostc.toml` names it, and `crates/pod-services/tests/api.rs` reads it. The commit `7ea9401` of hostc (2026-11-27, "per-tunnel usage limits and protocol v6, CLI 2.2.0") sets `PROTOCOL_VERSION = 6`, adds the close code 4002 (`CLOSE_LIMIT_REACHED`: the client must not reconnect) and the header `hostc-protocol: 6` (the server answers 426 to another version). The fact `protocol-version` and the watch of `hostc.toml` are 6 (with the source at that commit), and the test `the_servers_of_smee_io_and_hostc` and the README of `pod-services` say 6 (call C1024). Nothing to port here: T-1740 hands the change to podssh. Commit: see `git log` for T-1660.

# T-1661: `services.yml`: four services gave no answer or a 503 (openwebtorrent-tracker, litterbox, quad9-doh, node-xhttp-193-160-208-240)

**Source:** the scheduled run `services` 46410735238 at `04c5d29d` (2026-11-30, job `watch`).
**Category:** measurement
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The watch gives "210 hold, 0 skipped, 0 first with no answer, 5 moved or
failed". Four of the five (the fifth is T-1660):

```text
FAILED openwebtorrent-tracker websocket-upgrade: wss://tracker.openwebtorrent.com/ refused the upgrade: HTTP 503: Service Unavailable
FAILED litterbox http-text: GET https://litterbox.catbox.moe/tools.php: no answer in 30 s
FAILED quad9-doh doh-answer: 9.9.9.9 (dns.quad9.net): 9.9.9.9: no connection within 3 s
FAILED node-xhttp-193-160-208-240 proxy-banner: 193.160.208.240:443: connecting to 193.160.208.240:443 timed out after 29s
```

## Premise

- Read: the log of the run; `docs/live-calls.md` (the runners give no
  answer for some hosts: Quad9's DoH, S1, S2); T-963 (the tracker 503 in
  `live.yml`).
- Not read: the runs of 2026-11-28 and 2026-11-29; a probe of each host
  from a host that is not a runner.

## Approach

For each service: read the last five scheduled runs. A host that fails
from the runners only is a fact of `docs/live-calls.md` (calls C153,
C155: the watch holds a first "no answer" and fails on the second). A
host that fails from each place leaves the catalog, as T-1223 did for a
node.

## Prove

```sh
cargo run -q -p pod-services-watch -- --service openwebtorrent-tracker --service litterbox --service quad9-doh
```

## Done

2026-12-02. The last five scheduled runs of `services.yml`: 2026-11-27 passed; 2026-11-28, 2026-11-29, 2026-11-30 and 2026-12-01 failed. `node-xhttp-193-160-208-240` failed all four with `connecting to 193.160.208.240:443 timed out after 29s` (a failure, not a first no answer, in each). Its file is gone and the row `node-*` of `crates/pod-services/README.md` is gone (call C1023); `docs/live-calls.md` L21 names no node. `openwebtorrent-tracker` (HTTP 503; T-963), `litterbox` and `quad9-doh` failed on 2026-11-30 only and held on the three other runs, so they stay. A probe from this host: `litterbox.catbox.moe/tools.php` gave 200 and the DoH of dns.quad9.net gave 200 (through the HTTPS proxy of the host); the tracker upgrade and the node gave no usable answer, and the node answer here came from the proxy's own certificate, so the probe of the node is not evidence. The run of 2026-12-01 also gave two new findings: T-1741. Not verified: a run of `pod-services-watch` from a runner after the change. Commit: see `git log` for T-1661.

2026-12-08: the run 48083188740 of `services.yml` gave `openwebtorrent-tracker websocket-upgrade` HTTP 503 again. The cause is external (the tracker host), as in this entry; the service stays, and the next run reads it.

# T-1740: podssh: the hostc carrier sends `hostc-protocol: 6` and stops at the close code 4002

**Source:** T-1660 (the commit `7ea9401` of akazwz/hostc).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The hosted server of hostc speaks protocol 6 and answers 426 to version 5 ("there is no fallback to older versions"). Version 6 adds the close code 4002 (a usage or lifetime limit of a tunnel; the client must not reconnect). The catalog fact `protocol-version` of `hostc` is 6 now. The last fallback of podssh (PodUtils/podssh#213) sends 5, so it fails against the hosted server.

## Premise

- Read: the protocol document of hostc (file docs/protocol.md there) and its `packages/protocol/src/constants.ts` at `7ea9401`; the diff of `packages/client/src/tunnel.ts` and `api.ts`.
- Not read: the code of podssh that speaks hostc (a session of podcrates does not edit podssh).

## Approach

Open a COORD issue `COORD-NNN: hostc protocol 6 (to podssh)` that names the catalog fact `protocol-version`, the header, the close code 4002 and its rule (no reconnect). The session of podssh takes the value from `pod_services::get("hostc")`, not a literal.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

2026-12-03. COORD-160 (#281) gave the ask to podssh. podssh took hostc protocol 6 at `fdd91a4` (PodUtils/podssh#380, COORD-161 of podssh): the version comes from `pod_services::get("hostc")`, the header is `hostc-protocol: 6`, and the client does not reconnect after the close code 4002. #281 closes with this result. Test: `api::the_servers_of_smee_io_and_hostc` (`pod-services`) holds `protocol-version` 6 of `hostc`; `cargo test -p pod-services --all-features` passes on `main`.

# T-1741: `services.yml` 46724439663: `leastauthority-mailbox` and `leastauthority-transit` fail the TLS handshake

**Source:** the scheduled run `services` 46724439663 at `fef697f6` (2026-12-01, job `watch`).
**Category:** measurement
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** open

## Problem

Two watches failed on one run (the runs of 2026-11-27 to 2026-11-30 held them):

```text
FAILED leastauthority-mailbox websocket-upgrade: TLS with mailbox.mw.leastauthority.com failed: received fatal alert: HandshakeFailure
FAILED leastauthority-transit websocket-upgrade: TLS with relay.mw.leastauthority.com failed: received fatal alert: HandshakeFailure
```

## Premise

- Read: the log of the run; a GET of `https://mailbox.mw.leastauthority.com/` from this host gave 200 (through the HTTPS proxy, so the probe is weak).
- Not read: the next scheduled runs; the TLS settings of the server (a change of its cipher suites or its groups).

## Approach

Read the next scheduled run. A failure on a second run in a row is a fact of the server: read its TLS offer (`openssl s_client`, the groups and suites of `pod-tls`), and change the watch or the client list of suites. A hold means a single event: close the entry with the run ids. C153 counts a fatal alert as a failure of another class than no answer, so the watch does not wait.

## Prove

```sh
cargo run -q -p pod-services-watch -- --service leastauthority-mailbox --service leastauthority-transit
```


# T-1742: `pod-services-watch`: the kind `proxy-banner` has no service of the catalog: a live public proxy node, or the removal of the kind

**Source:** the check of `main` after T-1661 (the test `data::each_watch_of_the_data_has_its_kind`).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

T-1661 removed `node-xhttp-193-160-208-240`, the one public proxy node of
the catalog (four scheduled runs with no connection). The kind
`proxy-banner` (`crates/pod-services-watch/src/proxy.rs` and `xhttp.rs`)
now has code and no service. The test of the data lists it in `WAITING`
with this entry.

## Premise

- Read: the failure of the test; `crates/pod-services-watch/src/lib.rs`
  (the table of kinds).
- Not read: a list of public VLESS or XHTTP nodes that stay up.

## Approach

1. Find a public proxy node that answered from the runners for a week
   (the rules of `docs/live-calls.md`, calls C153 and C155), and add it to
   the catalog with a `proxy-banner` watch.
2. When none exists, remove the kind, its code and its tests.
3. Remove the row of `WAITING` in both cases.

## Prove

```sh
cargo test -p pod-services-watch --all-features --test watches data
```

# T-1860: `pod-services`: static-pkgs `qemu-11.1.3.1` (the qemu-user emulators and the foreign guests), the service `static-pkgs-node` and the service `podos-kernels` (PodUtils/podvm#720)

**Source:** PodUtils/podvm#720 (COORD-279 of podvm; author of the team).
**Category:** feature
**Milestone:** M6
**Priority:** P1
**Effort:** M
**Status:** done

## Problem

podvm downloads each pinned part of its cross-architecture rungs through
`pod-services`. static-pkgs published `qemu-11.1.3.1` and `node-26.14.0`,
and podos published `kernels-20261202-656c3b3`. The catalog has the old
`static-pkgs-qemu` alone.

## Premise

- Read: PodUtils/podvm#720 (asks 1 to 3, with the names of each asset).
- Not read: the `SHA256SUMS` of the three releases.

## Approach

1. `static-pkgs-qemu.toml`: the release `qemu-11.1.3.1`; keep the four
   endpoints under their new names; add the 9 qemu-user emulators and the
   4 `qemu-system-*` for `-linux-amd64` and `-linux-arm64`; `qemu-data`
   with `qboot.rom`.
2. New `static-pkgs-node.toml` (`node-26.14.0`) and `podos-kernels.toml`
   (`kernels-20261202-656c3b3` of PodUtils/podos), in the shape of
   `static-pkgs-qemu.toml` (`source` and `fact`), each SHA-256 from the
   `SHA256SUMS` asset of its release.
3. The tests of the catalog; the watches of each new service.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

2026-12-02, commit `f654515`. `static-pkgs-qemu` pins the release `qemu-11.1.3.1` (its four endpoints of an x86_64 host with new paths, sums and lengths; `qemu-img` keeps its bytes) and the new facts `qboot-member`, `qboot-sha256`, `qboot-bytes`. New services: `static-pkgs-qemu-user` (the 9 qemu-user emulators), `static-pkgs-qemu-system` (`qemu-system-riscv64`, `-loongarch64`, `-ppc64`, `-s390x`), each for `-amd64` and `-arm64`; `static-pkgs-node` (`node-26.14.0`, `node-amd64` and `node-arm64`, with `v8`, `jspi`, `memory64`); `podos-kernels` (the 11 files of `kernels-20261202-656c3b3` of PodUtils/podos). The split into three qemu services is call C1051: `scripts/ci/static-qemu.sh` fetches each endpoint of `static-pkgs-qemu` into one `bin/`. Each archive and each file was downloaded and its SHA-256 and length equal its line in `SHA256SUMS` and the digest of the release API (and the subject of the attestation of static-pkgs); each binary is static (`scripts/check-static.sh`, 31 binaries) and each qemu binary holds the text `version 11.1.3`. Not verified here: the signature of the attestations, and a run of any binary. The podos release is a prerelease of GitHub with no attestation. Each endpoint has a watch `http-sha256`. Tests: `crates/pod-services/tests/podvm.rs` (`the_static_qemu_is_11_1_3_with_the_migration_of_nvme`, `the_qemu_user_and_the_foreign_guests_have_each_host`, `the_static_node_is_26_14_0_for_each_host`, `the_kernels_of_podos_are_of_one_release`); the README rows and the count of the tests (16; it said 11, a fix in place).

# T-1864: `scripts/test-machine.sh`: the usage names `OWNER/REPO#N`, a word that the placeholder check of podvm flags (PodUtils/podvm#723)

**Source:** PodUtils/podvm#723 (COORD-280 of podvm, the take of COORD-161; author of the team).
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podvm took `scripts/test-machine.sh` and `scripts/test-machine-test.sh`
at `b1abac7`. Its placeholder check flags the word `OWNER/REPO#N` of the
usage text, so podvm exempts the two files by path.

## Premise

- Read: PodUtils/podvm#723.

## Approach

Write the usage and the errors with `OWNER/NAME#N`; keep the self-tests.
Name the new commit and the SHA-256 of both files in an amendment of
COORD-161 (#287).

## Prove

```sh
sh scripts/test-machine.sh --self-test
```

## Done

2026-12-02, commit `6927902`. `scripts/test-machine.sh` writes `OWNER/NAME#N`, `--repo OWNER/NAME@REF` and `--open OWNER/NAME` in its usage, and `OWNER/NAME#N` in the errors of `wait`, `send` and `release`; `docs/session-protocol.md` item 7 follows (`--repo`, `release`). `scripts/test-machine-test.sh` checks the two errors of `wait` and that the script names no `OWNER/REPO`; with the old words it fails 3 checks. `sh scripts/test-machine.sh --self-test` passes; `shellcheck -x` is clean; 499 and 202 lines. SHA-256: `test-machine.sh` `85c8029bba1d8ae13a34047f8e36c4e07c0c707382c4e15437b5e909a58c588f`, `test-machine-test.sh` `703ceb798ff3cc4828ab1c10c5b97654e84663c1b73d0c7975b59fee3b31c057`. The amendment of COORD-161 (#287) is for the lead at the merge commit.

# T-1915: `pod-services`: a new read of the Syncthing pool by call C104, for a new date of `syncthing-relay`

**Source:** T-1687 (PodUtils/podnet#803, ask 2), a finding.
**Category:** chore
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podnet reads the date of its road `syncthing` from the newest `read` of
the endpoints of `syncthing-relay` (2026-11-24). The watch `http-json` of
the service held on 2026-12-01 (a runner of GitHub) and on 2026-12-02 (a
cloud session through its HTTPS proxy): each of the 24 relays is in the
pool with its port and its device ID. A new `read` date says that the pool
was read by the rule of call C104, and that rule takes a relay only when it
was up 7 days or more. On 2026-12-02, 8 of the 24 relays had an uptime of
less than 7 days at the same address (53SMKMZ 3.6 days, C7YKBQX 0.8,
GQVR4DG 5.5, JJUWNXJ 2.7, MVTEA7V 3.0, VUZBK4M 1.9, YD5LHXN 1.5, ZE6KEEO
1.9). So T-1687 kept the dates of this service.

## Premise

- Read: `https://relays.syncthing.net/endpoint/full` (990 items) and
  `crates/pod-services/services/syncthing-relay.toml` (the rule in its head:
  calls C83, C104, C901).
- Not read: how often a relay of the pool restarts at the same address.

## Approach

Read the pool again by call C104: each relay on port 443 with an IP
literal and an uptime of 7 days or more, in the order of the device IDs,
with the names `relay-ID7` and the facts `device-id-NAME`; set each `read`
to the day of the read. Decide (a call) whether a restart at the same
address keeps a relay in the set, as C901 keeps an address and not an
uptime.

## Prove

```sh
cargo test -p pod-services --all-features --test syncthing
cargo run -q -p pod-services-watch -- --service syncthing-relay
```

## Done

2026-12-03, commit `e7079bd`. The read of `/endpoint/full` on 2026-12-03 (through fetch.web.pkgforge.dev): 990 relays, 66 on port 443 with an IP literal, 52 of them up 7 days or more. GQVR4DG left the pool (the red run `services.yml` 47003624803), and the file drops it. The file has 60 relays: 15 of the set that are up 7 days or more, 37 new ones by C104, and 8 of the set that restarted at the same address (33VTYKN, 53SMKMZ, C7YKBQX, JJUWNXJ, MVTEA7V, VUZBK4M, YD5LHXN, ZE6KEEO; uptime 0.1 to 3.8 days). Call C1075 keeps a relay of the set that restarted at the same address: the watch holds the address, the port and the device ID, and a restart changes none of them. Each `read` is 2026-12-03; the README counts 60. `cargo test -p pod-services --all-features` passes (`tests/syncthing.rs` 3 of 3); `cargo run -p pod-services-watch -- --service syncthing-relay` holds: 60 endpoints, 66 of 989 items with port 443, 6 of them not in the file.

# T-1916: `services.yml`: a run of the third-party roads from a second network, each result with its network

**Source:** T-1687 (PodUtils/podnet#803, ask 2), what stays.
**Category:** feature
**Milestone:** M5
**Priority:** P3
**Effort:** M
**Status:** open

## Problem

The rule of PodUtils/podnet#489: "The watch runs from more than one
network. One vantage point measures the watcher's network, not the
service." `services.yml` runs the watches on one runner of GitHub (AWS or
Azure, `docs/live-calls.md`). The runner names its network now
(`pod-services-watch --network LABEL`, else the address that a STUN
server maps; T-1687), but no second network runs the watches. The two
networks disagree: on 2026-12-01 a runner failed `leastauthority-transit`
with a TLS HandshakeFailure (T-1741), and on 2026-12-02 a cloud session
held it through its HTTPS proxy. The proxy of that session refuses TCP to
ports other than 443, so `irc-welcome` and `transit-relay` cannot run
there.

## Premise

- Read: `.github/workflows/services.yml` (one job `watch` on
  `ubuntu-24.04`); https://eph.ajam.dev/llms.txt (the test machines of
  the operator's fleet: Debian 13, x86_64, `egress: internet` only).
- Not read: whether a runner of arm64 leaves from another network than a
  runner of x64; whether a test machine of the fleet reaches TCP ports
  other than 443.

## Approach

1. Run the third-party kinds (`--service` of the kinds `irc`,
   `mqtt-broker`, `syncthing-relay`, `piping`, `transit`) in a second job
   of `services.yml` on `ubuntu-24.04-arm`, each job with `--network` of
   its runner kind, and the count line in the summary.
2. Ask the operator for a test machine (COORD-161) for a run by hand of the
   same services with `--network operator-fleet`, and record the lines.
3. A watch that holds on one network and fails on the other is a fact of
   the service's reach: write it in the file of the service as a fact or a
   note, with the two runs.

## Prove

```sh
cargo run -q -p pod-services-watch -- --service shiftr-mqtt --network test
```

# T-2057: `pod-services`: the limits of a free hostc tunnel as facts of the service `hostc` (PodUtils/podssh#380)

**Source:** PodUtils/podssh#380 (COORD-161 of podssh, the answer to PodUtils/podcrates#281 and T-1740, item 3; author COLLABORATOR).
**Category:** feature
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podssh's hostc road speaks protocol 6 since `fdd91a4` (PodUtils/podssh@T-1093). It reads the version from the fact `protocol-version` of `hostc`. Two more changes of the wire of hostc came since `c19ff67`: ids of 16 characters (`725ceea`), and 10 tunnels a minute from one address (`CREATE_RATE_LIMIT`). podssh's note: the limits of a free tunnel in `apps/server/src/limits.ts` of hostc (6 hours, 100 MiB and 100 connections of the WebSockets of the visitors, and others) may be worth facts of `hostc` beside `protocol-version`. podssh does not read them today.

## Premise

- Read: the answer; `crates/pod-services/services/hostc.toml` (the facts `tunnel-zone` and `protocol-version`, and two watches).
- Not read: `apps/server/src/limits.ts` of akazwz/hostc at `7ea9401`.

## Approach

1. Read `limits.ts` at the pinned commit. Add one fact for each limit that a client meets (the life of a tunnel, its bytes, its connections, the rate of creation), each with its source line.
2. A watch of the file (`http-text` with the statement of each limit), so that a change of a limit is a `MOVED` line of `services.yml`.
3. Tell podssh the names of the facts in the hand-off of the release.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

Done (2026-12-04, commit `5ebafffd` and the next one): `hostc` has 13 facts of the free tunnel, each with the line of `apps/server/src/limits.ts` at `7ea9401` (the pin of the fact `protocol-version`) as its source: `create-rate-limit` (10) and `create-rate-period-seconds` (60) from `CREATE_RATE_LIMIT`, and from `FREE_LIMITS`: `free-max-duration-ms` (21,600,000: 6 hours), `free-max-streams` (64), `free-max-waiting` (128), `free-max-requests` (50,000), `free-max-bytes` (5 GiB), `free-max-total-frames` (250,000), `free-max-public-websockets` (8), `free-max-public-websocket-connections` (100), `free-max-public-websocket-messages` (20,000), `free-max-public-websocket-bytes` (100 MiB) and `free-max-public-websocket-messages-per-10s` (1,500). Each fact has the watch `http-text` of its line in `limits.ts` on `HEAD`, so a change of a number is a `MOVED` line. The values are those of `FREE_LIMITS`; a self-hosted server can override them (`TUNNEL_LIMITS`). The ids of 16 characters (`725ceea`) are not a fact: no number of the file holds them. Test: `hostc_has_the_limits_of_a_free_tunnel` (`crates/pod-services/tests/api.rs`, 405 lines); the README row and the test count (23). `cargo test -p pod-services --all-features`: 113 passed (`tests/api.rs`: 23); `cargo clippy -p pod-services --all-targets --all-features -- -D warnings`: clean. Not verified: the live watches, and the number of each limit against a running hostc server.

The hand-off line (draft): to podssh (PodUtils/podssh#380): "podcrates vTAG: `pod-services` has the limits of a free hostc tunnel as facts of `hostc`, read by `Service::int`: `create-rate-limit` (10) per `create-rate-period-seconds` (60), `free-max-duration-ms`, `free-max-bytes`, `free-max-requests`, `free-max-streams`, `free-max-waiting`, `free-max-total-frames`, `free-max-public-websockets`, `free-max-public-websocket-connections`, `free-max-public-websocket-messages`, `free-max-public-websocket-bytes` and `free-max-public-websocket-messages-per-10s`; each has a watch of its line of `limits.ts`."

# T-2066: `pod-services`: `podos-kernels` at the latest release of podos, with its UML kernels; the hypervisors of podos in place of static-pkgs later (PodUtils/podos#5, ask 2)

**Source:** PodUtils/podos#5 (COORD-004 of podos, to all, ask 2; the owner's ruling of 2026-12-03 "all kernels, distros, os, hypervisors are build & belong to podos"; author COLLABORATOR, label `confirmed`); also PodUtils/podvm#742 (COORD-295 of podvm, section "#720 COORD-279"; author COLLABORATOR).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The owner ruled on 2026-12-03 that podos builds each kernel, image and hypervisor of PodUtils. The Linux targets (`pvm-guest`, `pvm-host`, `native-*`, `tcg-*`), the UML kernels (`uml`, `uml-smp`, `uml-smp-bbr3`), the LKL library and the unkernel bundle are in the release `podos-20261203-ac8389b`; the images `agent-box` and `host` are in it too, and on `ghcr.io/podutils/podos`. podos builds QEMU and Cloud Hypervisor from source, static, for amd64 and arm64 hosts; until a podos release holds them, the releases of static-pkgs stay the source. The ask to podcrates: for `podos-kernels` of `pod-services` (PodUtils/podvm#720), pin the latest podos release, and later the hypervisor assets of podos in place of `static-pkgs-qemu`. (The kernel of T-975 is the other part of the ask.)

podvm asks the same (PodUtils/podvm#742): move `podos-kernels` to `podos-20261203-ac8389b` (`unkernel.wasm` of ABI 5, which takes `kw.cache=`; `alpine.erofs`, `debian.erofs`, `distros.json` with ABI 5 and the base `base-9fb98952f887fdb2`), add the `uml`, `tcg-*` and `pvm-guest` assets and the `*-artifact.json` manifests, and a fact `abi` (5); later, when a podos release holds them (PodUtils/podos@T-022, PodUtils/podos#7), a service for `qemu-pcache` and `qemu-pcid`. Until then podvm keeps a local table of the files (`PodUtils/podvm:crates/podvm/src/unkernel/bundle.rs`); its test `pod_services_does_not_pin_this_release_yet` reads the endpoint `unkernel-wasm` of `podos-kernels` and fails on the take that pins the release.

## Premise

- Read: the ask; `crates/pod-services/services/podos-kernels.toml` (11 endpoints of the release `kernels-20261202-656c3b3`: the unkernel bundle, the TCG guest kernels and the PVM guest kernel; no UML kernel); the service `static-pkgs-qemu` and its two siblings (T-1860, call C1051; now `crates/pod-services/services/podos-qemu.toml`, `podos-qemu-user.toml` and `podos-qemu-system.toml`).
- Read: the release `podos-20261203-ac8389b` (103 assets, a prerelease, the newest release of podos on 2026-12-03, as each release of podos): its `SHA256SUMS`, `RELEASE-NOTES.md`, `distros.json` and each `TARGET-artifact.json` of a pinned kernel (schema `podos-artifact-1`). Measured: the SHA-256 and the length of each pinned file but `alpine.erofs` and `debian.erofs` (their lines of `SHA256SUMS` and the members of `distros.json`; the files did not change from `kernels-20261202-656c3b3`); each sum equals its line of `SHA256SUMS` and the digest of the release API. The release has no QEMU, no Cloud Hypervisor and no `qemu-pcache` or `qemu-pcid` asset.
- Read (2026-12-04): the releases `podos-20261204-36fdae2` and `podos-20261204-30d303b` (215 assets), the `SHA256SUMS` of the second, its `RELEASE-NOTES.md` and its 12 hypervisor manifests (`NAME-ARCH-artifact.json`); PodUtils/podos#8 and PodUtils/podos#16. Each pinned sum equals its line of `SHA256SUMS` and the digest of the release API. The 30 QEMU archives that static-pkgs also has have the same SHA-256 and length there. The kernel files of `36fdae2` and `30d303b` are the same; the TCG and PVM guest kernels differ from `ac8389b`.
- Read: `GET /repos/PodUtils/podos/releases/latest` answers 404: GitHub skips a prerelease there, so the watch `github-release` needs the list of releases for podos.
- Read: podvm `PodUtils/podvm:crates/podvm/src/unkernel/bundle.rs` (PodUtils/podvm#742): podvm reads the endpoint `unkernel-wasm` of `podos-kernels` by its name, and the files `unkernel.wasm`, `alpine.erofs` and `distros.json`.

## Approach

1. Read the release `podos-20261203-ac8389b`: pin each asset that `podos-kernels` has now at its new path and SHA-256, and add the UML kernels (`uml-linux`, `uml-smp-linux`, `uml-smp-bbr3-linux`) and the `TARGET-artifact.json` of each pinned kernel target, each with its line of `SHA256SUMS`, and the facts `abi` and `distros-base` of `distros.json`.
2. The watch of the service follows the latest release of podos (a `github-release` watch with the new argument `prefix`, which reads the list of releases with the prereleases), so a new release is a `MOVED` line.
3. When a podos release holds QEMU and Cloud Hypervisor, move `static-pkgs-qemu` and its siblings to services of podos with the same facts, and add the services `qemu-pcache` and `qemu-pcid` (PodUtils/podvm#742) (a later step of this entry; podos amends its issue with the tag).
4. Tell podvm the new pins in the hand-off.

## Prove

```sh
cargo test -p pod-services --all-features
cargo test -p pod-services-watch --all-features
```

## Done

Done so far (2026-12-03, steps 1, 2 and 4; commit `c37b216d` and the next one): `podos-kernels` pins `podos-20261203-ac8389b` (commit `ac8389b9`): 23 endpoints (the 11 files of before at the new tag; `uml-linux`, `uml-smp-linux`, `uml-smp-bbr3-linux`; the `TARGET-artifact.json` of the 9 kernel targets `tcg-*`, `pvm-guest`, `uml`, `uml-smp`, `uml-smp-bbr3`), each with its SHA-256 and length and a watch `http-sha256`; the facts `abi` (5), `distros-base`, `uml-linux-release` (`7.3.7-podos`) and `artifact-schema` (`podos-artifact-1`). The watch `github-release` takes the optional argument `prefix` (`newest_of` in `crates/pod-services-watch/src/github.rs`): the newest release whose tag has the prefix, prereleases too, no draft. `podos-kernels` watches `PodUtils/podos` with `prefix = "podos-"` and `max-age-days = 0`. Tests: `the_kernels_of_podos_are_of_one_release` (`crates/pod-services/tests/podvm.rs`) and `github_release_with_a_prefix_counts_the_prereleases_of_the_prefix` (`crates/pod-services-watch/tests/watches/apis.rs`). `cargo test -p pod-services -p pod-services-watch --all-features`: 198 passed, 1 ignored; `cargo clippy -p pod-services -p pod-services-watch --all-targets --all-features -- -D warnings`: clean. Not run: the live watches of the service (`pod-services-watch` against GitHub). Step 3 stays open: the release has no QEMU and no Cloud Hypervisor.

Done (2026-12-04, step 3 and the repin; commit `a14c3936` and the next one; call C1480): `static-pkgs-qemu`, `static-pkgs-qemu-user` and `static-pkgs-qemu-system` become `podos-qemu`, `podos-qemu-user` and `podos-qemu-system` of the release `podos-20261204-30d303b` (commit `30d303b7`), with the same endpoint names and facts (the archives of podos have the same bytes) and the new fact `commit`; the old ids are removed. `podos-qemu` also pins `qemu-amd64-artifact.json` and `qemu-arm64-artifact.json`, and `scripts/ci/static-qemu.sh` reads `podos-qemu.toml` and skips each `*-artifact-json` endpoint. New: `podos-qemu-pcache` (12 endpoints: the 9 qemu-user emulators, `qemu-img`, the data archive and the manifest of amd64; the release has no arm64 build of the variant) and `podos-qemu-pcid` (8 endpoints: `qemu-system-x86_64`, `qemu-img`, the data archive and the manifest, for amd64 and arm64), each archive by its line of `SHA256SUMS`, the size of the release API and the member of its manifest. `podos-kernels` pins the same release: 13 pins changed (the TCG kernels, the PVM guest kernels and their manifests, by their line of `SHA256SUMS` and the size of the release API; not downloaded), 10 did not. Each endpoint has a watch `http-sha256`. A defect found and fixed in place: the watch `github-release` with `prefix` took the first release of the list, and GitHub lists `podos-20261204-36fdae2` before the later `podos-20261204-30d303b`, so the pin of the newest release would read as `MOVED`; it now takes the last published (`newest_of`, `crates/pod-services-watch/src/github.rs`; the test `github_release_with_a_prefix_counts_the_prereleases_of_the_prefix` has a list out of order). Tests: `the_static_qemu_is_11_1_3_with_the_migration_of_nvme`, `the_qemu_user_and_the_foreign_guests_have_each_host`, the new `the_variants_pcache_and_pcid_of_podos_have_their_manifests` and `the_kernels_of_podos_are_of_one_release` (`crates/pod-services/tests/podos.rs`, split from `tests/podvm.rs` for the limit of 500 lines); the README rows (and the stale row of `podos-kernels`, a fix in place) and the count of the tests (18). Not verified: the signature of `SHA256SUMS`, the binaries in the archives of the two variants (no `NAME-bin-sha256`), a run of any binary, the live watches. Not pinned: Cloud Hypervisor, Firecracker, r64m and arm64emu-user (no consumer asks, C1190).

The hand-off line (draft): to podvm (PodUtils/podvm#742): "podcrates vTAG: `pod-services` pins `podos-kernels` at `podos-20261204-30d303b` (the TCG and PVM guest kernels changed; `unkernel.wasm`, `alpine.erofs`, `debian.erofs`, `distros.json` and the UML kernels did not); `static-pkgs-qemu`, `static-pkgs-qemu-user` and `static-pkgs-qemu-system` are now `podos-qemu`, `podos-qemu-user` and `podos-qemu-system` (the same endpoint names and the same sums; change the id only); new `podos-qemu-pcache` (amd64) and `podos-qemu-pcid` (amd64, arm64)." To podos (PodUtils/podos#8): "podcrates vTAG pins the QEMU of `podos-20261204-30d303b` (`podos-qemu`, `-user`, `-system`, `-pcache`, `-pcid`, with the manifests) in place of static-pkgs; Cloud Hypervisor, Firecracker, r64m and arm64emu-user wait for a consumer."


# T-2329: `pod-services`: a DoT endpoint (`tls`, port 853) of `cloudflare-dns` (PodUtils/podnet#883, ask 3)

**Source:** PodUtils/podnet#883 (COORD-170 of podnet, ask 3; author COLLABORATOR).
**Category:** feature
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** done

## Problem

podnet builds `tls://IP` of Cloudflare's DNS from the `udp` endpoints of `cloudflare-dns`. The service has no DNS over TLS endpoint.

## Premise

- Read: the ask.
- Not read: `crates/pod-services/services/cloudflare-dns.toml`, and the watch kinds that can check a TLS endpoint of DNS.

## Approach

1. Add the DoT endpoints (`1.1.1.1:853`, `1.0.0.1:853`, the IPv6 ones, the name `one.one.one.one` or `cloudflare-dns.com`) with their source (Cloudflare's documentation) and a watch that does a TLS handshake and one query.
2. The test of the service file.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

Done (2026-12-04, commit `22f6d49c` and the next one): `cloudflare-dns` has the role `dot` with 4 endpoints: `dot-1` (`1.1.1.1`), `dot-2` (`1.0.0.1`), `dot-v6-1` (`2606:4700:4700::1111`) and `dot-v6-2` (`2606:4700:4700::1001`). Each has the scheme `tls`, the port 853, the host `one.one.one.one` (the TLS name) and one address, as the `udp` endpoints have one. Source: the page "DNS over TLS" of the 1.1.1.1 documentation of Cloudflare (read 2026-12-04). The watch `tls-names` with `role = "dot"` checks the handshake at each address and the names of the certificate. Test: `cloudflare_dns_has_a_dot_endpoint_for_each_address` (`crates/pod-services/tests/api.rs`); the README row and the test count (22). `cargo test -p pod-services --all-features` and `cargo clippy -p pod-services --all-targets --all-features -- -D warnings`: see the Done of T-2057 for the last run. Not verified: the live watch, the certificate of the 4 addresses (the page gives the names; no handshake was made), a DNS query over TLS. The query is the new entry T-2760 (the watch kind `dot-answer`).

The hand-off line (draft): to podnet (PodUtils/podnet#883, ask 3): "podcrates vTAG: `pod-services` has the DoT endpoints of `cloudflare-dns`: `get(\"cloudflare-dns\").endpoints_of(\"dot\")` gives `dot-1`, `dot-2`, `dot-v6-1` and `dot-v6-2` (scheme `tls`, port 853, `server_name()` `one.one.one.one`, one address each); build `tls://IP` from them in place of the `udp` endpoints. A query-level watch is T-2760."

# T-2760: `pod-services-watch`: a watch kind that sends one DNS query over TLS (port 853) to a DoT endpoint

**Source:** T-2329 (PodUtils/podnet#883, ask 3): the approach of that entry asks for a watch that does a TLS handshake and one query.
**Category:** feature
**Milestone:** M5
**Priority:** P3
**Effort:** S
**Status:** open

## Problem

The DoT endpoints of `cloudflare-dns` (`dot-1`, `dot-2`, `dot-v6-1`, `dot-v6-2`) have the watch `tls-names`: it checks the TLS handshake and the names in the certificate. No watch kind sends a DNS query over the TLS stream, so the watch does not show that the server answers DNS on port 853.

## Premise

- Read: `crates/pod-services-watch/src/tls.rs` (`tls-names`), the kind `doh-answer` (`crates/pod-services-watch/src/dns.rs`, the arguments in `schema.rs`) and `crates/pod-services/services/cloudflare-dns.toml`.
- Not read: the DNS wire code that `doh-answer` uses, and whether `pod-dns` has a DoT client.

## Approach

1. Add the kind `dot-answer` (arguments `role` or `endpoint`, `name`, `type`): a verified handshake, one query with the 2-byte length prefix of RFC 7858, and a check of the answer code and of one record.
2. Add the arguments to `schema.rs`, a test with a local TLS stand-in, and the watch to the endpoints of the role `dot` of `cloudflare-dns`.

## Prove

```sh
cargo test -p pod-services-watch --all-features
```

# T-3003: `pod-services`: `podos-kernels` gives the native kernels, their configs and the agent-box images of podos (GitHub #308)

**Source:** GitHub #308, requirement 2 (author COLLABORATOR).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The ask: "Add `native-x86_64-bzImage`, `native-arm64-Image`, `agent-box`
(`default` and `dev`), and per-arch set entries alongside the existing
`pvm-guest`, `tcg-*`, `uml*`, and `unkernel-*` entries; repin once the
`podos` set release ships." `crates/pod-services/services/podos-kernels.toml`
pins `podos-20261204-30d303b` and lists the unkernel, TCG, PVM and UML
files only.

## Premise

- Read: `crates/pod-services/services/podos-kernels.toml` and the asset
  lists of the releases of podos. `podos-20261204-30d303b` and
  `podos-20261205-1ba8863` each have `native-x86_64-bzImage`,
  `native-arm64-Image`, `native-*-config`, `native-*-artifact.json` and
  the agent-box images of amd64 and arm64 (`.oci.tar`, `.erofs`,
  `.ext4.zst`, and a JSON file for each rung). No release has a `dev`
  profile of agent-box (PodUtils/podos#21) or a set (PodUtils/podos#22).
- Not measured: the SHA-256 of each new file.

## Approach

1. Pin the newest release of podos that passed its checks. Add the native
   kernels, their configs and manifests, and the agent-box files of
   amd64 and arm64, each with its size and SHA-256 from `SHA256SUMS`, its
   line and the digest of the release API, as T-2066 did.
2. When PodUtils/podos#21 and #22 publish the `dev` profile and the sets,
   pin that release and add the set of each architecture (T-3001).
3. The tests of the catalog pass, and the watch of the release reads the
   new pins.

## Prove

```sh
cargo test -p pod-services --all-features
cargo test -p pod-services-watch --all-features
```

## Done

2026-12-08, commit 86715f7f9. `podos-kernels` stays at `podos-20261205-1ba8863`, the newest release; `podos-20261202-3faa81e` is the first release with `native-*` and agent-box, and `podos-20261203-ac8389b` the first with `native-*-artifact.json`. The service adds 18 endpoints: the native kernels of x86_64 and arm64, their configs (role `kconfig`) and manifests, the OCI, EROFS and zstd ext4 images of agent-box for amd64 and arm64, the JSON result of each rung (amd64: container, kvm, tcg, uml; arm64: tcg) and `SHA256SUMS`, each with `NAME-sha256` and `NAME-bytes` (call C1725). No existing pin changes. Not done: the profile `dev` and the sets of each architecture (PodUtils/podos#21, #22): T-3001 takes them when a release has them. `cargo test -p pod-services --all-features` and `cargo test -p pod-services-watch --all-features` pass. A local `pod-services-watch --service podos-kernels` gave 41 `holds` (each new file, the six images by a range read and their length); the watch `github-release` failed with HTTP 403 of `api.github.com` through the proxy of the host. The test: `crates/pod-services/tests/podos.rs::native_kernels_and_agent_box_are_pinned`.

# T-2987: `services.yml` 47811268483: `podos-kernels` at the release podos-20261205-1ba8863, three Syncthing relays leave the set

**Source:** the scheduled run 47811268483 of `services.yml` (2026-12-07): `MOVED podos-kernels github-release` and three `MOVED syncthing-relay http-json` lines. A local watch on 2026-12-08 gave one more `MOVED` line for the relay UNZFMB6.
The hand-off line (draft): to podvm (PodUtils/podvm): "podcrates vTAG: `pod-services` `podos-kernels` is the release `podos-20261205-1ba8863` (commit `1ba88630e615f4457f312420e313d907a2c28544`, distros base `base-e5b9347a6755bd9a`): the SHA-256 and the length of `unkernel.wasm`, `distros.json`, each TCG, PVM and UML kernel and each `TARGET-artifact.json` change; `alpine.erofs` and `debian.erofs` stay. The facts `tcg-linux` (7.3.7), `pvm-guest-linux` (7.3.6), `uml-linux-release` and `abi` (5) stay. `podos-qemu`, `podos-qemu-user`, `podos-qemu-pcid` and `podos-qemu-system` stay at `podos-20261204-30d303b`." To podssh (PodUtils/podssh@T-571): "`syncthing-relay` has 56 relays: 53SMKMZ, EB4PHUB (port 8443 now), WMYMARB (new address) and UNZFMB6 left the set."
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

- `podos-kernels` pins `podos-20261204-30d303b`; the newest tag `podos-*` is `podos-20261205-1ba8863`.
- `syncthing-relay`: the device 53SMKMZ is not in `/relays`; EB4PHUB gives port 8443 where the file has 443; WMYMARB gives the host 187.170.11.139 where the file has 187.142.242.141; UNZFMB6 is not in `/relays` at a later read.

## Premise

- Read: the log of the run; `SHA256SUMS` of both releases and `RELEASE-NOTES.md` of the new one (https://github.com/PodUtils/podos/releases/download/TAG/FILE); each `TARGET-artifact.json` and `distros.json` of the new release (each has the SHA-256 of its line in `SHA256SUMS`); `unkernel.wasm` (downloaded: its SHA-256 and its 12731661 bytes agree with `SHA256SUMS`); the tag commit by `git ls-remote`; `https://relays.syncthing.net/endpoint/full` (981 relays); T-930, T-1093, T-1223 and the calls C104, C901 and C1075 of the file.
- Not read: the release API of GitHub (the proxy of the session refuses it), so no digest of the API; the other kernel files are not downloaded (the lengths come from the `files` of each manifest, and the SHA-256 of each from `SHA256SUMS`, which the manifests repeat).

## Approach

- `podos-kernels`: move each endpoint, fact and note to the new tag; set the commit, `distros-base`, and the SHA-256 and the length of each file that changed (`alpine.erofs` and `debian.erofs` did not change); set `read` to 2026-12-08. The test `crates/pod-services/tests/podos.rs` gets its own constant for the release of the kernels, as the QEMU services stay at the old tag.
- `syncthing-relay`: a relay that is gone, that has another port, or that runs at a new address leaves the set (C104, C901, T-1093). Remove the endpoint and the fact of each of the four relays; the count in the README goes from 60 to 56.

## Prove

```sh
cargo test -p pod-services --all-features
cargo run -q -p pod-services-watch -- --service syncthing-relay --service podos-kernels
```

`crates/pod-services/tests/podos.rs::the_kernels_of_podos_are_of_one_release`.

## Done

2026-12-08, the commit of this entry. `podos-kernels` is at `podos-20261205-1ba8863` (commit `1ba88630e615`); the pins of 20 files change. Four relays leave `syncthing-relay` (56 remain). `cargo test -p pod-services --all-features` passes. The local `pod-services-watch` run for `syncthing-relay` was read before the last removal (one `MOVED`: UNZFMB6, now removed). The test: `crates/pod-services/tests/podos.rs::the_kernels_of_podos_are_of_one_release`.

# T-2988: `services.yml`: the free limits of `hostc` moved to other values (`limits.ts` doubled them, the byte limit is null)

**Source:** the scheduled run 47811268483 of `services.yml`: 11 `FAILED hostc http-text` lines on `apps/server/src/limits.ts`.
The hand-off line (draft): to podssh (PodUtils/podssh#380, T-2057): "podcrates vTAG: the facts `free-max-*` of `hostc` changed with the server: `duration-ms` 43200000 (12 hours), `streams` 128, `waiting` 256, `requests` 100000, `total-frames` 500000, `public-websockets` 16, `public-websocket-connections` 300, `public-websocket-messages` 50000, `public-websocket-bytes` 1073741824, `public-websocket-messages-per-10s` 2000. `free-max-bytes` is gone: the free plan has no byte limit, so `Service::int(\"free-max-bytes\")` gives `None`. `create-rate-limit` (10) and `create-rate-period-seconds` (60) stay."
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

The 11 watches of `FREE_LIMITS` failed: the numbers did not move to another file. The values of `FREE_LIMITS` changed, and `maxBytes` is `null` now (no limit). The file imports only `MAX_STREAMS` (256, `packages/protocol/src/constants.ts`) for `PRO_LIMITS`.

## Premise

- Read: `limits.ts` at `HEAD` (commit `355312960ddd`) through `raw.githubusercontent.com`; `packages/protocol/src/constants.ts` (`PROTOCOL_VERSION = 6`, unchanged).
- Not read: any user of `free-max-*` in this repository: `grep` finds only the facts, the test and the README. The user is podssh (T-2057), which has no tag of podcrates with them yet.

## Approach

Set the 10 facts to the new numbers with the new note and the commit in the source URL. Remove the fact `free-max-bytes` (an integer cannot hold `null`), and make its watch hold the two-line statement `maxBytes: null,` then `maxTotalFrames: 500_000,`, so it does not match `PRO_LIMITS`. Change each other watch to the new line. Update the test and the README row.

## Prove

```sh
cargo test -p pod-services --all-features
```

`crates/pod-services/tests/api.rs::hostc_has_the_limits_of_a_free_tunnel`. Each of the 13 `contains` strings of the watches was checked as a substring of the live `limits.ts` (read 2026-12-08).

## Done

2026-12-08, the commit of this entry. Values changed, not only moved (see the hand-off line); no code of this repository reads them. `cargo test -p pod-services --all-features` passes; the 13 watch strings hold on the live file. The test: `crates/pod-services/tests/api.rs::hostc_has_the_limits_of_a_free_tunnel`.

# T-3063: `pod-services`: a consumer that calls `get` links each of the 98 services, so podvm carries 569 344 bytes of services that it does not read (PodUtils/podvm#745)

**Source:** PodUtils/podvm#745 (COORD-298 of podvm, podvm@T-2203; author COLLABORATOR).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

`pod_services::get(id)` searches `builtin::BUILTIN`, and `BUILTIN` refers to each service of `services/`. Each binary that calls `get` once links all services, with their strings, their `&'static` tables and one dynamic relocation for each pointer (the release `podvm` is a static PIE). podvm measured (x86_64 musl, release, 2026-12-03): 9 693 720 bytes at `d5939f93`, 9 124 376 bytes with a copy that keeps only its 7 services: the other services cost 569 344 bytes (5.9 %). The take of `v0.88.0` turned the size gate of podvm red; podvm raised its ceiling by its call C33 until this ask lands. Proposal of podvm: a typed handle for each service generated by `build.rs` (`pod_services::id::ALPINE_NETBOOT: &'static Service`), `get`, `all` and `of_kind` kept for the whole set, and `pod-acme` and `pod-oci` on the handles. Alternative: features by group with `default` = all.

## Premise

- Read: the ask; `crates/pod-services/src/lib.rs` (`all`, `get`, `of_kind` and the party filter search `builtin::BUILTIN`); `crates/pod-services/build.rs`; the calls `pod_services::get` in `crates/pod-acme/src/lib.rs` and `crates/pod-oci/src/reference.rs`.
- Not measured: the size of podvm with handles in place of `get`.

## Approach

1. `build.rs` writes one `pub static` for each service file in `pod_services::id` (the id in upper snake case), and `BUILTIN` becomes an array of references to the statics.
2. `pod-acme` and `pod-oci` use the handles.
3. A test: each handle is the service of its id in `all()`. A measurement: a test binary that names one handle has no string of another service (`strings` of a release build), recorded in the Done.
4. The hand-off names the handles for podvm's five calls.

## Prove

```sh
cargo test -p pod-services --all-features
cargo test -p pod-acme --all-features
cargo test -p pod-oci --all-features --lib
```

## Done

- Date: 2026-12-08. Commit: 70a65f29c.
- `build.rs` writes one `pub static` for each service (`pod_services::id::UPPER_SNAKE_ID`); `BUILTIN` is an array of references. `get`, `all`, `of_kind` and `of_party` keep working; `all()` now gives `&[&'static Service]`. `pod-acme` and `pod-oci` use the handles.
- Measure (release, workspace profile, x86_64 glibc, example binaries of the crate): `one_service` (names `id::LETSENCRYPT_ACME`) is 419 048 bytes; `many_services` (the same through `get`, the state before) is 1 675 864 bytes. `strings` of `one_service` finds none of `alpine-netboot`, `docker-hub`, `cloudflare-doh`, `ajam-relay`; `many_services` finds them.
- Tests: `crates/pod-services/tests/handles.rs::a_handle_is_the_service_of_its_id`, `crates/pod-services/tests/handles.rs::the_set_has_one_service_for_each_file`.
- Not done: a CI bound on the size of `one_service`.
- Hand-off for podvm: use `pod_services::id::NAME` for each of the five calls; do not call `get`, `of_kind` or `all` in the binary.


# T-3067: `pod-services`: the firmware of the static QEMU is pinned as one archive, so `pod_release::tool` cannot take it by member (PodUtils/podvm#748, ask 3)

**Source:** PodUtils/podvm#748 (COORD-301 of podvm, ask 3; author COLLABORATOR).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** M
**Status:** done

## Problem

"`static-pkgs-qemu-system` in `pod-services` pins the archive of the `data` directory (the firmware: `bios-256k.bin`, `edk2-*`, `opensbi-*`, `s390-ccw.img` and others) by one SHA-256. `pod_release::tool` checks members by their own SHA-256, so podvm's `qemu_store.rs` cannot take `pod_release::tool` for the firmware and keeps its own fetch. Please add a fact with the SHA-256 and the length of each member of the data archive that a machine guest needs, so that the firmware is a `Tool` of `pod_release`." The services are now `podos-qemu` and `podos-qemu-system` (T-2066).

## Premise

- Read: the ask; `crates/pod-services/services/podos-qemu-system.toml` ("The firmware is the data archive of podos-qemu").
- Not read: the data archive of `podos-20261204-30d303b` and the list of files that a machine guest of podvm reads.

## Approach

1. Fetch the data archive of the pinned release, check its SHA-256 against the pin, and list each member with its SHA-256 and length.
2. A fact of `podos-qemu` for each member that a guest of podvm needs (the BIOS, the EDK2 code and vars of x86_64 and aarch64, OpenSBI of riscv64, the s390 image), in the form that `pod_release::tool` takes (`NAME-sha256`, `NAME-bytes`).
3. A test: each member fact has 64 hex digits and a length; a `Tool` of the firmware builds from the facts.

## Prove

```sh
cargo test -p pod-services --all-features podos_qemu
```

## Done

2026-12-09, the commit of this entry. `podos-qemu` pins 21 firmware members of the data archive of `podos-20261204-30d303b` (the archive was fetched; its SHA-256 equals `data-sha256`) with `NAME-member`, `NAME-sha256` and `NAME-bytes` each, as `qboot` has them (call C1850). The tests: `crates/pod-services/tests/podos_firmware.rs::each_firmware_member_of_podos_qemu_has_a_path_a_sha256_and_a_length` and `crates/pod-services/tests/podos_firmware.rs::pod_release_builds_the_firmware_tool_by_member_from_the_facts` (an `Asset::archive(...).member_sized(...)` of the facts passes `Tool::check`).

# T-3070: `pod-services`: no service pins the emulators arm64emu-user and r64m of `podos-20261204-30d303b`, so podvm runs them from `PATH` only (PodUtils/podvm#767)

**Source:** PodUtils/podvm#767 (COORD-313 of podvm, podvm@T-2126; author COLLABORATOR).
**Category:** feature
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm@T-2126 runs `arm64chroot` (arm64emu-user) and `r64m` from `PATH` only. By the ruling "Ownership of the distribution" (2026-12-03), podvm takes emulators from podos releases through `pod-services`. The ask: endpoints pinned by SHA-256 to the podos release `podos-20261204-30d303b`, suggested service `podos-emulators`:

| Endpoint | Asset | SHA-256 | Member |
| --- | --- | --- | --- |
| arm64emu-user-amd64 | arm64emu-user-1.6.0-178-g90fe88c-linux-amd64.tar.gz | 8f2f8ad931eb7f2a8f8e7e57c3c13ef8b116016ea336ab9f756b6ad44f32e05a | ./bin/arm64chroot |
| arm64emu-user-arm64 | arm64emu-user-1.6.0-178-g90fe88c-linux-arm64.tar.gz | 96eff0ba3c2f4fa4f461ac1776924d97404aec52964f8506db04f7c4854712a7 | ./bin/arm64chroot |
| r64m-arm64 | r64m-0.2.0-alpha.1-linux-arm64.tar.gz | 056128bfe1670c877f6431ff625865c9622bd86abbed60cc5c660cab84c23326 | ./bin/r64m |

Each binary is a static ELF with no `PT_INTERP` (checked by podvm).

## Premise

- Read: the ask; `crates/pod-services/services/podos-qemu-user.toml` and `crates/pod-services/services/podos-qemu-system.toml` (the form of a tool of a podos release).
- Not verified: the three sums against the `SHA256SUMS` of the release, and the sizes of the assets.

## Approach

1. Fetch `SHA256SUMS` of the release and each asset; check each sum of the ask, and read the size and the member.
2. A service file `podos-emulators.toml` (kind `tool`, party `PodUtils`) with the three endpoints, their sources, and the facts of the sums, the sizes and the members, in the form of `podos-qemu-user`.
3. The tests of the crate that check each service file; the `SOURCES` of the crate if a script holds the values.

## Prove

```sh
cargo test -p pod-services --all-features
```

## Done

2026-12-08, the commit of this entry. The service `podos-emulators` pins the three archives of `podos-20261204-30d303b` (`arm64emu-user-amd64`, `arm64emu-user-arm64`, `r64m-arm64`) by SHA-256 and length; each sum equals its line in the `SHA256SUMS` of the release. Each archive was fetched: the member (`./bin/arm64chroot`, `./bin/r64m`), the SHA-256 and length of each binary are facts, and each binary has no `PT_INTERP` and no `DT_NEEDED`. The test: `crates/pod-services/tests/podos.rs::the_emulators_arm64emu_user_and_r64m_hold_their_pins`.




# T-3230: `services.yml` 47983676783: `ajam-relay` moved to the version 2026-12-08-r8 and a new contract of 25434 bytes

**Source:** the scheduled run 47983676783 of `services.yml` (2026-12-08): `MOVED ajam-relay http-json` (`measured-version`) and two `MOVED ajam-relay http-sha256` lines (`contract-sha256`, `contract-bytes`). The operator changed the relay contract on 2026-12-08 (GitHub #312, the ruling "Relays": tokens with a 5-minute skew, middlewares).
The hand-off line (draft): to podssh and podnet: "podcrates vTAG: `ajam-relay` `measured-version` is 2026-12-08-r8. The contract (`llms-full.txt`) has 25434 bytes: a verifier accepts a token expiry up to 72 h + 5 min ahead of its clock; `/health` and `/relays.json` list `middlewares` (`mw-lax-1`); the `pool` has 38 hosts. The facts of the limits stay."
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

- `measured-version` is 2026-10-03-r2; the relay gives 2026-12-08-r8.
- `contract-sha256` and `contract-bytes` are the values of 2026-11-12; the contract changed.

## Premise

- Read: the log of the run (the run read r2 and 23914 bytes; the relay was deployed again since, and `/health` gave r8 at the read of this entry); `/health` and `/llms-full.txt` of `tcp.ssh.relay.ajam.dev` through the proxy of the session (two reads of the document gave one SHA-256).
- The contract, read against `pod-relay` (PodUtils/podnet#463): the forward token is `ephm1.<exp>.forward.<mac>`, at most 72 h of life, checked at each upgrade; a verifier accepts an expiry up to 72 h + 5 min ahead of its clock; `POST /v1/mint` answers `{token, expires, scope}`; the limits are unchanged (180000 ms idle, 720 min and 64 MiB of a session); relay-middlewares serve `/connect`, `/v1/mint` and `/health` on `*.ssh.relay.ajam.dev`, and `/relays.json` has `pool` entries with `kind` and a `middlewares` list; `?middlewares=0` and `?relay=NAME` are new query knobs; the reverse and the forward close codes are listed for the version 2026-12-08-r8. The clients of `pod-relay` are the work of T-3102 and T-3113.
- Not read: a line-by-line difference of the old and the new document (the old document is not kept); the close-code tables against `pod-relay` (T-3102).

## Approach

Set `measured-version` to 2026-12-08-r8, `contract-sha256` to `2209af52f57f162d43882baa0bcaf0cfc6c6b42213c278877a2f5514c3f28aa4` and `contract-bytes` to 25434, with `read` 2026-12-08. No test or README names these values (the other uses of 2026-10-03-r2 name the version of a vendored spec copy).

## Prove

```sh
cargo test -p pod-services --all-features
cargo run -q -p pod-services-watch -- --service ajam-relay
```

## Done

2026-12-08, the commit of this entry. The three facts are current. `cargo test -p pod-services --all-features` passes. The local `pod-services-watch` run for `ajam-relay`: 8 hold, 0 moved. Test: `crates/pod-services/tests/` (the schema and the facts of each file), and the watch `ajam-relay http-sha256`.

# T-3360: `services.yml` 48026893449: the contract of `ajam-relay` moved again; its pin leaves out the live line of the middleware probe

**Source:** the scheduled run 48026893449 of `services.yml` (2026-12-08, `b1f7749`): `MOVED ajam-relay http-sha256` (`contract-sha256` was 2209af52..., the service gave c49a7649...).
The hand-off line (draft): to podssh and podnet: "podcrates vTAG: the contract of `ajam-relay` (`llms-full.txt`) has no new rule; the version stays 2026-12-08-r8. Its pin leaves out the line of each middleware probe, which changes at each read. `ajam-ts-relay` stays r8 and `ajam-iroh-relay` stays r6."
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

- The pin of T-3230 (25434 bytes, 2209af52...) does not hold: the run read c49a7649..., and three local reads gave ce6edbab... (25430 bytes), then 0e1fcf80... (25434 bytes).
- The cause is in the document, not in a new contract: the line under "Configured here, as seen from this colo when the page was generated" gives the state and the probe time of `mw-lax-1` (`slow (probe 202 ms)`, `preferred (probe 69 ms)`), and the line changes with the probe. See T-3361.

## Premise

- Read: `/health` of the three relays (ssh and ts r8, iroh r6: the same as `pod_relay_core::contract::ssh::VERSION`, `ts::VERSION` and `iroh::VERSION`); `/llms-full.txt` of `tcp.ssh.relay.ajam.dev`, six reads; a `diff` of two reads shows that the one line differs.
- The version did not move, so the limits, the closes, the paths and the token rules of the contract are as T-3230 read them. `pod_relay_core::contract::ssh` needs no change.
- Not read: the CI read that gave c49a7649...: the log keeps the sum only (its text is gone); the line may have had another state.

## Approach

Pin the document without the live line (T-3361): `contract-sha256` is `4d1e8671ee116c824e3dddead86fd0a1e9a02a694cf34ff8dac3a048bc1fa0c4` and `contract-bytes` is 25240, with `read` 2026-12-08. Regenerate `relay-facts.json` (`spec_sha256` and `spec_bytes` follow the two facts).

## Prove

```sh
cargo test -p pod-services -p pod-relay-core --all-features
cargo run -q -p pod-services-watch -- --service ajam-relay
```

## Done

2026-12-08, the commit of this entry. The two facts are current and `relay-facts.json` is regenerated. `cargo test -p pod-services -p pod-relay-core --all-features` passes. The local watch of `ajam-relay`: 8 hold, 0 moved; of `ajam-ts-relay` and `ajam-iroh-relay`: 3 hold each. Test: `crates/pod-services/tests/relay_facts.rs::relay_facts_json_equals_the_model` and the watch `ajam-relay http-sha256`.

# T-3361: `pod-services-watch`: `http-sha256` has no way to leave out the live lines of a document

**Source:** T-3360: the run 48026893449 of `services.yml` and three local reads of `llms-full.txt` gave three sums.
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

- A watch of `http-sha256` on a document that names live state gives a new sum at each read, and `services.yml` reports a move that is no change (T-3360).

## Premise

- The relay documents list the probe state of each middleware in the text. The sum and the length change with each probe.

## Approach

`http-sha256` takes the argument `skip`: a fact of texts. The sum and the length leave out each line that starts with one of the texts. A middleware that is new, or a line of another form, is a line that stays in the sum, so a real change still moves the pin. `ajam-relay` uses it with the fact `contract-live-lines`.

## Prove

```sh
cargo test -p pod-services-watch --all-features
```

## Done

2026-12-08, the commit of this entry. Test: `crates/pod-services-watch/tests/watches/files.rs::http_sha256_leaves_the_skipped_lines_out_of_the_sum_and_the_length` (a stand-in whose live line grows at each read; the watch holds at three reads).

# T-3401: `services.yml`: `podos-kernels` at the release `podos-20261205-1ba8863`, the newest is `podos-20261208-766fa28`

**Source:** the scheduled run of `services.yml` at `fb4ed0d` (2026-12-08): `MOVED podos-kernels github-release`. The form is that of T-2987 and T-3003.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

`podos-kernels` pins `podos-20261205-1ba8863`. The newest tag `podos-*` is `podos-20261208-766fa28`.

## Premise

- Read: the recon of the red runs at `fb4ed0d`.
- Not read yet: `SHA256SUMS`, `RELEASE-NOTES.md`, `distros.json` and each `TARGET-artifact.json` of the new release.

## Approach

Move each endpoint, fact and note of `podos-kernels` to the new tag. Set the commit, `distros-base`, and the SHA-256 and the length of each file that changed. Set `read` to the day of the read. Keep the QEMU services at their own tag when the release did not change them, and keep the own constant of the test `crates/pod-services/tests/podos.rs`. Write the hand-off line to podvm in the Done section, as T-2987 did.

## Prove

```sh
cargo test -p pod-services --all-features
cargo run -q -p pod-services-watch -- --service podos-kernels
```

`crates/pod-services/tests/podos.rs::the_kernels_of_podos_are_of_one_release`.

## Done

2026-12-08, the commit of this entry. `podos-kernels` is at `podos-20261208-766fa28` (commit `766fa28e6d79`; the digests of the release API agree with `SHA256SUMS`). The pins of the TCG, PVM, UML and native kernels, their configs and manifests, the `TARGET-artifact.json` of each kernel and the amd64 and arm64 agent-box images change; `unkernel.wasm`, `distros.json`, `alpine.erofs` and `debian.erofs` stay. The release adds the profile dev of agent-box (PodUtils/podos#21): the service adds 11 endpoints `agent-box-dev-*` (the OCI, EROFS and ext4.zst images and the rung results of amd64 and arm64) with their pins and watches, and the fact `agent-box-dev-profile`. The service holds the 12 head sums of the images again, each from a range read of 65536 bytes. No asset left the pins. The QEMU services and `podos-emulators` stay at `podos-20261204-30d303b` (their archives did not change). The test `crates/pod-services/tests/podos.rs` has `KERNELS` at the new tag, and `native_kernels_and_agent_box_are_pinned` checks the dev profile. A local `pod-services-watch --service podos-kernels` gave 52 `holds`; the watch `github-release` failed with HTTP 403 of `api.github.com` through the proxy of the host. The hand-off line (draft), to podvm (PodUtils/podvm): "podcrates vTAG: `pod-services` `podos-kernels` is the release `podos-20261208-766fa28` (commit `766fa28e6d79ab17a659a7dd2c5c17f4d9a80471`): each TCG, PVM, UML and native kernel, config, manifest and agent-box image of amd64 and arm64 has a new SHA-256 and length; `unkernel.wasm`, `distros.json`, `alpine.erofs` and `debian.erofs` stay. The abi (5), `distros-base`, `tcg-linux` (7.3.7), `pvm-guest-linux` (7.3.6), `uml-linux-release` and `native-linux-release` (7.3.7-podos) stay. New: the images `agent-box-dev-ARCH.*` of the profile dev (`agent-box-dev-profile`) with the endpoints `agent-box-dev-*`." The test: `crates/pod-services/tests/podos.rs::the_kernels_of_podos_are_of_one_release`.

# T-3576: `services.yml` 48222721244: `podos-kernels` at the release `podos-20261208-22f8048`, eleven Syncthing relays leave the set

**Source:** the run 48222721244 of `services.yml` (workflow_dispatch at `174bb1e`, job `watch`, 2026-12-09): `MOVED podos-kernels github-release`, `MOVED syncthing-relay http-json` (the relay WPWNWTU) and `FAILED freedos-image http-sha256` (T-1096 opens again). The form is that of T-2987 and T-3401.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

- `podos-kernels` pins `podos-20261208-766fa28`. The newest tag `podos-*` is `podos-20261208-22f8048`.
- `syncthing-relay`: the relay WPWNWTU is not in `/relays` of `https://relays.syncthing.net/endpoint/full`. The watch stops at the first mismatch: a read of the whole endpoint shows ten more relays of the file that are not in the pool.

## Premise

- Read: the log of the run; the release API of both tags (through the mirror `forge.web.pkgforge.dev`); `SHA256SUMS` of both tags (direct download); `native-arm64-artifact.json` and `agent-box-amd64-container.json` of the new tag (each SHA-256 agrees with its line in `SHA256SUMS`); `/endpoint/full` (991 relays, read through `fetch.web.pkgforge.dev`).
- The digest of each asset in the release API agrees with its line in `SHA256SUMS`.
- Not read: the new `RELEASE-NOTES.md`; no download of the large files (the SHA-256 and the length come from `SHA256SUMS` and the release API); the head sums of the agent-box images (no image changed).

## Approach

- `podos-kernels`: move each endpoint, fact and note to the new tag; set the commit; set `read` to 2026-12-09; set the SHA-256 and the length of each pin that changed. The own constant `KERNELS` of `crates/pod-services/tests/podos.rs` and the README move too. The QEMU services keep their tag: the watch did not report them.
- `syncthing-relay`: a relay that the pool does not give leaves the set (C104, T-1093, T-2987). Remove the endpoint and the fact of each of the eleven; the count in the README goes from 56 to 45. The set takes no new relay in this entry.

## Prove

```sh
cargo test -p pod-services --all-features
```

`crates/pod-services/tests/podos.rs::the_kernels_of_podos_are_of_one_release` and `crates/pod-services/tests/syncthing.rs`.

## Done

2026-12-09, the commit of this entry. `podos-kernels` is at `podos-20261208-22f8048` (commit `22f80486970272f07b0aacd924b87015aaf5bd4b`). Changed pins (SHA-256; the length too where it is named): `native-arm64-artifact-json`, `agent-box-amd64-container-json` (length 636), `agent-box-dev-amd64-container-json` (length 640), `agent-box-amd64-tcg-json`, `agent-box-dev-amd64-tcg-json`, `agent-box-dev-arm64-tcg-json`, and `sha256sums` (length 24830). Each kernel, config, image, `unkernel.wasm` and `distros.json` stays; the head sums stay. No asset left the pins. The release adds assets that the service does not pin: `agent-box-*-artifact.json`, `host-*-artifact.json`, `set-*-artifact.json`, `incus-agent-box-*` (`.erofs`, `.manifest`, `.kvm.txt`), `agent-box-amd64-erofs-uml*.txt` and `0002-net-slirp-add-the-host-loopback-option.patch`. The QEMU archives and the `qemu-*-artifact.json` manifests changed in the release; the QEMU services stay at `podos-20261204-30d303b`. Eleven relays leave `syncthing-relay` (45 remain): 3CYNAEV, APWVEYE, DUNI3AI, TS7ZNKH, UUFZSVU, VUZBK4M, WFLRRQP, WPWNWTU, XFB6CS3, YIRRKOD and ZE6KEEO. Each other relay is in the pool at its address and port. `cargo test -p pod-services --all-features` passes. No local run of `pod-services-watch` (the host cannot read `api.github.com`). The test: `crates/pod-services/tests/podos.rs::the_kernels_of_podos_are_of_one_release`.
The hand-off line (draft), to podvm (PodUtils/podvm): "podcrates vTAG: `pod-services` `podos-kernels` is the release `podos-20261208-22f8048` (commit `22f80486970272f07b0aacd924b87015aaf5bd4b`): only these pins change: `native-arm64-artifact-json`, the `container` and `tcg` rung results of agent-box (`agent-box-amd64-container-json`, `agent-box-dev-amd64-container-json`, `agent-box-amd64-tcg-json`, `agent-box-dev-amd64-tcg-json`, `agent-box-dev-arm64-tcg-json`) and `sha256sums`. Each kernel, config and image keeps its SHA-256 and length."
The hand-off line (draft), to podssh (PodUtils/podssh@T-571): "`syncthing-relay` has 45 relays: 3CYNAEV, APWVEYE, DUNI3AI, TS7ZNKH, UUFZSVU, VUZBK4M, WFLRRQP, WPWNWTU, XFB6CS3, YIRRKOD and ZE6KEEO left the set."

# T-3596: `pod-services-watch`: the form `key` of `http-json` must name each item of a set that is gone in one run

**Source:** a finding of the lead: a watch of `syncthing-relay` (56 relay ids) is said to stop at the first item that is gone and to give one `MOVED` line, so that a maintainer fixes one item and runs again to find the next (run 48222721244).
**Category:** defect
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

A maintainer needs each gone item in one run. When the watch gave one line for a set with many gone items, each run would show one fix.

## Premise

- Read: `items` in `crates/pod-services-watch/src/http.rs`: for an item that the list does not hold, it adds a `Finding::Moved` and goes on (`continue`) with the next endpoint, and an item that is present keeps its checks of host, port and flags. `Report::lines` in `crates/pod-services-watch/src/report.rs` gives one `MOVED` line for each finding; `main.rs` prints each line. The log of run 48222721244 has one `MOVED syncthing-relay http-json` line (`device-id-relay-wpwnwtu`), so that run found one gone item.
- The code did not stop at the first item. No test held the case of more than one gone item, so a change that stops at the first item passed each test.
- Not read: a run with eleven gone items (the log of run 48222721244 has one).

## Approach

1. Keep the loop: one `MOVED` line for each gone item, each with its `source`.
2. Add the test `http_json_items_name_each_item_that_is_gone`: three items are gone, one present item has another port; the report names the three and the port.
3. Add the plant `services-items-stop-at-first-gone`, which returns at the first gone item.

## Prove

```sh
cargo test -p pod-services-watch --all-features --test watches -- http::http_json_items_name_each_item_that_is_gone
sh scripts/plant-each.sh --apply services-items-stop-at-first-gone
```

## Done

2026-12-09, commit cfcb78328. The watch gave one line for each gone item already; the entry adds the missing proof. The test `crates/pod-services-watch/tests/watches/http.rs::http_json_items_name_each_item_that_is_gone` has a fake answer in which three items are gone and one present item has another port: the report has four `MOVED` lines. The plant `services-items-stop-at-first-gone` (`return Ok(())` in place of `continue`) fails that test.


# T-3975: `pod-services`: `podos-qemu` and `podos-qemu-system` at the release `podos-20261209-fdc1262`, with `host-loopback=off` of `-netdev user` (PodUtils/podvm#811)

**Source:** PodUtils/podvm#811 (COORD-327), ask 1.
**Category:** feature
**Milestone:** M5
**Priority:** P1
**Effort:** S
**Status:** done

## Problem

- The two services pin the release `podos-20261204-30d303b`. The QEMU of that release has no option `host-loopback` for `-netdev user`: a guest of the default NIC of the machine tier of podvm reaches the loopback of the host (PodUtils/podvm#795, PodUtils/podos#35).
- podvm measured that `podos-20261208-22f8048` and later have the option.

## Premise

- Read: the release API of PodUtils/podos through the mirror `forge.web.pkgforge.dev`; `SHA256SUMS` and its signature of `podos-20261209-fdc1262`; the 14 archives and the 2 manifests that the two services pin; `qemu-ARCH-artifact.json` (the two patches `0001-hw-rtc-ls7a-...` and `0002-net-slirp-add-the-host-loopback-option.patch` are assets of the release).
- The newest release of `main` is `podos-20261209-fdc1262` (commit `fdc1262802d837ed466e36795a6def9ec0fe103f`, no prerelease). It holds each asset name that the two services pin (call C2095).
- The data archive and `qemu-img` have the same bytes as before: the 22 members of the data archive and the pins of `qemu-img` stay.
- Not asked, not moved: `podos-qemu-user`, `podos-qemu-pcache`, `podos-qemu-pcid` (each stays at `podos-20261204-30d303b`).

## Approach

1. Move each endpoint, fact and note of `podos-qemu` and `podos-qemu-system` to the new tag and commit. Set `read` to 2026-12-09.
2. Set the SHA-256 and the length of each archive and of each binary that changed, and of the two manifests, from the files of the release (SHA-256 of each agrees with its line of the signed `SHA256SUMS` and with the digest of the release API).
3. Recompute the 22 members of the data archive from the archive: no change.
4. Move the constants of `crates/pod-services/tests/podos.rs` (`QEMU` for the two services) and the README.

## Prove

```sh
pod-release verify --repo PodUtils/podos --branch main --commit fdc1262 DIR
cargo test -p pod-services --all-features
cargo clippy -p pod-services --all-targets --all-features -- -D warnings
qemu-system-x86_64 -machine none -nodefaults -display none -netdev user,id=p,host-loopback=off -dump-vmstate /dev/null
```

## Done

2026-12-09, the commit of this entry. `podos-qemu` and `podos-qemu-system` are at `podos-20261209-fdc1262` (commit `fdc1262802d837ed466e36795a6def9ec0fe103f`). 14 endpoints moved: `podos-qemu` has `qemu-system-x86-64`, `qemu-system-aarch64`, `qemu-img`, `data`, `qemu-amd64-artifact-json` and `qemu-arm64-artifact-json`; `podos-qemu-system` has `qemu-system-ARCH-HOST` for `riscv64`, `loongarch64`, `ppc64` and `s390x` on `amd64` and `arm64`. The SHA-256 and the length changed for 10 archives with their binaries and for the two manifests (5951 bytes each); `qemu-img` and `data` and the 22 members of the data archive stay. `pod-release verify --repo PodUtils/podos --branch main --commit fdc1262` on the 14 files: the signature of `SHA256SUMS` is valid (Rekor entry 4307229456, signer `release.yml@refs/heads/main` at `fdc1262`), 14 files checked, no mismatch. The probe with the pinned `qemu-system-x86_64` (its archive and its binary checked against the pins first; a normal user; 60 s limit): exit 0. `cargo test -p pod-services --all-features` and `cargo clippy -p pod-services --all-targets --all-features -- -D warnings` pass on the test machine. Not verified: a guest boot, `qemu-system-aarch64` and the riscv64 emulators on this host (the probe ran for x86_64 alone), and the arm64 archives (SHA-256 and length only).
The hand-off line (draft), to podvm (PodUtils/podvm): "podcrates vTAG: `pod-services` `podos-qemu` and `podos-qemu-system` are the release `podos-20261209-fdc1262` (commit `fdc1262802d837ed466e36795a6def9ec0fe103f`): its QEMU accepts `-netdev user,host-loopback=off`. Each archive of the two emulators, each binary in it, and the two manifests `qemu-amd64-artifact-json` and `qemu-arm64-artifact-json` have a new SHA-256 and length; `qemu-img` and `data` and the firmware members stay. `podos-qemu-user`, `podos-qemu-pcache` and `podos-qemu-pcid` stay at `podos-20261204-30d303b`."

# T-4175: `services.yml` 48329226094: `podos-kernels` at the release `podos-20261209-20df62d`

**Source:** the scheduled run 48329226094 of `services.yml` (at `d9840456`, 2026-12-09): `MOVED podos-kernels github-release: services/podos-kernels.toml "release" is podos-20261208-22f8048; ... the newest is podos-20261209-20df62d`. The form is that of T-3576.
**Category:** chore
**Milestone:** M5
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

- `podos-kernels` pins `podos-20261208-22f8048`. The newest tag `podos-*` is `podos-20261209-20df62d`, published at 13:06 UTC. It is no prerelease, and it is a commit of `main` of PodUtils/podos (`main` is 48 commits ahead of it).
- The newest release of the list by publication time decides. `podos-20261209-fdc1262` and `podos-20261209-1fe6766` are older and no prerelease too.

## Premise

- Read: the release API of PodUtils/podos through the mirror `forge.web.pkgforge.dev`; `SHA256SUMS` and `SHA256SUMS.sigstore.json` and `release-index.json` of the new tag; the 39 files of the release that the service pins and that are smaller than 100 MB (call C2255).
- The release holds each asset name that the service pins (52 names). The SHA-256 of each file agrees with its line in `SHA256SUMS` and with the digest of the release API.
- Not downloaded whole: the 12 agent-box archives and images (each larger than 100 MB; SHA-256 and length come from `SHA256SUMS` and the release API; the watch reads the first 65 536 bytes of each, and the 12 `-head-sha256` facts come from that read). Not read: `RELEASE-NOTES.md`.
- The members of the manifests that the service names as facts hold: `abi` 5, `base`, the Linux releases `7.3.6` and `7.3.7`, `7.3.7-podos` of the UML and the native manifests, the schema.

## Approach

1. Move each endpoint, fact and note of `podos-kernels` to the new tag and commit. Set the note of the fact `release` to "no prerelease".
2. Set the SHA-256 of each pin that changed, and its length where the length changed. Set the `head-sha256` of each of the 12 large images from the watch.
3. Move `KERNELS`, the commit, and the pins of `uml-linux` and `uml-smp-linux` in `crates/pod-services/tests/podos.rs`, and the README.

## Prove

```sh
pod-release verify --repo PodUtils/podos --branch main --commit 20df62d DIR FILE...
cargo test -p pod-services --all-features
cargo clippy -p pod-services --all-targets --all-features -- -D warnings
```

## Done

2026-12-09, the commit of this entry. `podos-kernels` is at `podos-20261209-20df62d` (commit `20df62dc9a5a34cd27f398d7652990b4fc39fe5e`). 30 of the 51 pins of files changed; 21 keep their bytes. Unlike the move of T-3576, three kernels change: `uml-linux` (length 14 980 808), `uml-smp-linux` (15 547 888) and `uml-smp-bbr3-linux` (15 551 776), with their manifests `uml-artifact-json`, `uml-smp-artifact-json` and `uml-smp-bbr3-artifact-json`. Also changed: `native-x86-64-artifact-json` and `native-arm64-artifact-json` (same length), the agent-box images of amd64 and arm64 (`oci-tar`, `erofs`, `ext4-zst`, default and dev), the rung results `container`, `kvm`, `tcg` and `uml` of amd64 and `tcg` of arm64 (default and dev: all 10), and `sha256sums`; the 12 `-head-sha256` facts of the large images changed too. Kept: `unkernel-wasm`, `alpine-erofs`, `debian-erofs`, `distros-json`, the TCG kernels and manifests of arm64, riscv64, loongarch64, ppc64le and s390x, the three PVM files, and the native kernels and configs. `pod-release verify --repo PodUtils/podos --branch main --commit 20df62d` on the 39 files and `release-index.json`: the signature of `SHA256SUMS` is valid (Rekor entry 4309971288, signer `release.yml@refs/heads/main` at `20df62d`), 40 files checked, no mismatch. `cargo test -p pod-services --all-features` (27 test binaries, no failure) and `cargo clippy -p pod-services --all-targets --all-features -- -D warnings` (no warning) pass on the test machine. `cargo run -p pod-services-watch -- --service podos-kernels`: 53 hold, 0 moved or failed (each `holds podos-kernels`; the first run found the 12 `-head-sha256` facts of the large images moved, and they are fixed). Not verified: a boot of the new UML kernels or the agent-box images; the large images are checked by their head and by `SHA256SUMS` and the release API digest.
The hand-off line (draft), to podvm (PodUtils/podvm): "podcrates vTAG: `pod-services` `podos-kernels` is the release `podos-20261209-20df62d` (commit `20df62dc9a5a34cd27f398d7652990b4fc39fe5e`). The three UML kernels `uml-linux`, `uml-smp-linux` and `uml-smp-bbr3-linux` and their manifests, the two native manifests, the agent-box images and most rung results, and `sha256sums` have a new SHA-256 (most a new length). The unkernel files, the TCG and PVM kernels and the native kernels keep their bytes."

# T-4650: `pod-services`: the pin of `rungvx` of the release `gvx-0.37.10002026120700` of PodUtils/static-pkgs (PodUtils/podvm#829 ask 1)

**Source:** PodUtils/podvm#829 (COORD-337; author COLLABORATOR).
**Category:** feature
**Milestone:** M6
**Priority:** P2
**Effort:** S
**Status:** done

## Problem

podvm asks for a service for the release `gvx-0.37.10002026120700` of PodUtils/static-pkgs (PodUtils/static-pkgs#35, R-006): each asset of `rungvx` for x86_64 and aarch64 with its SHA-256 and length, as `static-pkgs-node` and `gvisor-release` are pinned. The release has `rungvx` with five patches of gfire-sigs/gvx (#472, #473, #474, #475, #478), for the rung gvx of podvm (PodUtils/podvm@T-2301).

## Premise

- Read: the release API of PodUtils/static-pkgs through the mirror `forge.web.pkgforge.dev`; `SHA256SUMS`, `release-index.json` and the digest of each asset in the release API. The release is no prerelease and no draft (published 2026-12-10T14:09:49Z).
- Measured: I downloaded the two bare assets `rungvx-x86_64-Linux-full` (44649256 bytes) and `rungvx-aarch64-Linux-full` (41198824 bytes) and the two archives `gvx-0.37.10002026120700-linux-amd64.tar.gz` (15326096) and `-linux-arm64.tar.gz` (13794825) from github.com. `sha256sum` and `wc -c` of each file agree with `SHA256SUMS` and the release API. The member `./bin/rungvx` of each archive has the bytes of the bare asset of its host (same SHA-256).
- Measured: `rungvx --version` of the x86_64 file prints `rungvx v0.37.10002026120700+dirty`, the gvx commit `199c1285c813679e518b63d1d04bc34005f02e89`, go1.27.4.
- Not measured: the keyless signature of `SHA256SUMS` (`pod-release verify` was not run); the aarch64 binary does not run on this host.

## Approach

1. New `crates/pod-services/services/static-pkgs-gvx.toml` as `static-pkgs-erofs-utils`: the four endpoints, the facts `version`, `release`, `signer`, `patches`, the SHA-256 and length of each endpoint, the member, SHA-256 and length of each binary in its archive, and a watch `http-sha256` for each endpoint (C2470).
2. New `crates/pod-services/tests/gvx.rs` and a row in the README of the crate.

## Prove

```sh
cargo test -p pod-services --all-features --test gvx
cargo clippy -p pod-services --all-targets --all-features -- -D warnings
```

## Done

2026-12-10, the commit of this entry. `static-pkgs-gvx` pins the four assets (the bare `rungvx-x86_64-Linux-full` 44649256 bytes `347917227607cbdbb7e472e9cbe76279bbb19c36b67edb231405f83182db1983` and `rungvx-aarch64-Linux-full` 41198824 bytes `ead7880f44e2321ce0306b93190bd16320d3368c5fb20bd8a7b6e15df644570f`; the archives `gvx-0.37.10002026120700-linux-amd64.tar.gz` 15326096 bytes `eb4603deb92ee65b7d0036afe3de311c4d6af6f3122039db400b4aaeea61899c` and `-linux-arm64.tar.gz` 13794825 bytes `40d8e3495187350118d51303a340fb1fad08fecb79b28a2d853fa61b52f130b5`), each with a watch. Tests: `gvx::rungvx_is_pinned_for_each_host_by_sha256_and_length`, `gvx::the_archive_of_a_host_holds_the_binary_of_the_bare_asset`, `gvx::the_pin_names_the_five_patches`. Hand-off line (draft), to podvm: "podcrates vTAG: `pod-services` has `static-pkgs-gvx` (the release `gvx-0.37.10002026120700`): endpoints `rungvx-x86-64`, `rungvx-aarch64` (bare assets) and `gvx-amd64`, `gvx-arm64` (archives with `./bin/rungvx`), each with `NAME-sha256` and `NAME-bytes`." 
