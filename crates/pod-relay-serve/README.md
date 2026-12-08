# pod-relay-serve

The daemon of a middleware of the relays of PodUtils (the ruling
"Relays", GitHub #312; calls C1681, C1685 and C1755 to C1758). One
process serves the DERP relay and the iroh relay of a host, for each DNS
name of the host, and the binary `podrelay` runs it.

The roads are in the crates of their clients: the DERP road is
`pod-derp`'s feature `server`, the iroh road and its QUIC address
discovery are `pod-iroh`'s feature `server`, STUN is `pod-turn`'s feature
`stun-serve`. This crate holds the listeners, the routes, `/health`, the
budget and the binary. The road of the ssh contract comes with T-036.

## The ports

| Port | What |
| --- | --- |
| 443/tcp | TLS, HTTP/1.1, one certificate of the names. `/derp`, `/derp/probe`, `/derp/latency-check`, `/generate_204`: the DERP road. `/relay`, `/ping`: the iroh road. `/health`. A path of the ssh contract and the documents of the relays get `501` |
| 80/tcp | `/generate_204` (DERP's `CanPort80`), and `308` to HTTPS for each other path |
| 3478/udp | STUN, with a rate bound of each source |
| 7842/udp | the QUIC address discovery of iroh, with the same bound |

The caller binds each socket (`Daemon::serve_tls`,
`Daemon::serve_plain`, `udp::stun`, `udp::quic`). The pair of each name
is the caller's `pod_tls::server::Served`; `podrelay` fills it from files
or from ACME (`pod-acme`, TLS-ALPN-01 on port 443).

## `/health`

```json
{"ok": true, "paused": false,
 "roads": {"forward": false, "derp": true, "iroh": true},
 "versions": {"ssh": "...", "ts": "...", "iroh": "..."},
 "connections": {"open": 3, "cap": 2048, "refused": 0},
 "memory": {"resident_bytes": 22794240, "ceiling_bytes": 671088640, "over": false, "refused": 0},
 "derp_clients": 2,
 "derp_list": {"state": "ok", "keys": 12, "age_s": 40},
 "derp": {"links": 2, "accepted": 5, "refused": 1, "forwarded": 9120, "forwarded_bytes": 8834560,
          "dropped": {"no_peer": 0, "queue_full": 3, "write": 0}},
 "iroh": {"datagrams_received": 410, "datagrams_sent": 408, "datagrams_dropped": 2, "other_dropped": 0,
          "bytes_received": 512000, "bytes_sent": 509000, "accepts": 4, "disconnects": 2}}
```

The names of `roads` are `pod_relay_core::middleware::Relay::road`, and the
document is the shape that `pod_relay_core::middleware::judge` reads. A
road is true when the daemon serves it now: DERP needs a list of keys that
admits (a fresh copy of the feed), iroh needs its secrets. `forward` is
false until T-036. `ok` is false while the process is over its memory
ceiling. `derp` and `iroh` count what each road carried and
dropped since the start (`null` for a road that is off). A DERP packet is
dropped for no peer, for a full queue (512 packets or 256 KiB a client),
or for a failed write.

## The budget

* A cap of the open connections of all listeners (`--max-connections`,
  default 2048). A connection past it is closed at its accept, before
  its TLS. Each ticket lives as long as its stream, also where a road
  keeps the stream after the request.
* A memory ceiling (`--memory-ceiling`, default 640 MiB of a host of
  1 GB). The daemon reads its resident memory (`VmRSS`). Over it, a new
  WebSocket session gets its `101` and the close `1013` ("try again
  later"); DERP's raw upgrade gets `503`. The sessions that are up stay
  up. The unit sets `MemoryMax=` a quarter over the ceiling.

## `podrelay`

The binary needs the feature `cli`.

```sh
podrelay serve --name mw-1.ts.example --name mw-1.iroh.example --acme \
  --derp-keys-url https://ts.example/v1/middleware/derp-keys \
  --derp-keys-token /etc/podrelay/derp-bearer \
  --iroh-secret /etc/podrelay/iroh-secrets
podrelay print-unit --name mw-1.ts.example --acme --derp-open > podrelay.service
podrelay man --no-pager
```

Each secret is a file: the TLS key, the iroh secrets (one on each line,
the current one first) and the bearer of the DERP keys. A flag names the
file, else its variable (`PODRELAY_TLS_KEY_FILE`,
`PODRELAY_IROH_SECRET_FILE`, `PODRELAY_DERP_KEYS_TOKEN_FILE`), else the
credential of systemd (`$CREDENTIALS_DIRECTORY/tls-key`, `iroh-secret`,
`derp-keys-token`). `print-unit` writes a unit of the system with
`DynamicUser=yes`, its state in `/var/lib/podrelay`, each secret file as a
credential (no secret and no path of a secret in `ExecStart`),
`CAP_NET_BIND_SERVICE` alone and the hardening of `pod-unit`.

The help and the manual come from `pod-manual`: `man/podrelay.1` and
`man/llms.txt` are generated (`cargo test -p pod-relay-serve --features
cli -- --ignored write_the_generated_files`).

## Later work

* The road of the ssh contract, the resume buffers and their bound: T-036.
* `podrelay conform`: T-3110. `podrelay mint` and `podrelay docs`: T-3345.
* HTTP/2 on port 443: T-3346.
* A cap for each source address, and the close `1012` of each WebSocket at
  a planned stop: T-3347.
* The static binaries of the release, the installer and the lab: T-3348.

## Tests

* `tests/daemon.rs`: the daemon on the loopback with one certificate of
  two names. A DERP client of `pod-derp` and two iroh clients of
  iroh-relay's own code (each with a token) pass through the one listener;
  `/health` names each road; each name serves each road; a path of the
  ssh contract gets `501`; STUN answers; the cap closes the connection
  past it; over the ceiling a session gets `1013` and `/health` says
  `ok: false`.
* The unit tests of the routes, `/health`, the budget, port 80 and the
  unit; the binary's checks of its manual and of `print-unit`.

## Sources

New code over the roads of `pod-derp`, `pod-iroh` and `pod-turn`. The
ports and the budgets are the operator's spec of GitHub #312; `TCP_NODELAY`
on each accepted socket is PodUtils/podssh@b5355506.
