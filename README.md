# podcrates

The Rust crates that the PodUtils projects share: TLS, DNS, proxies,
WebSockets, the relay client and its resumable layer, the end-to-end
channel, WARP, the Cloudflare tunnel, file transfer and more.

The consumers are [podssh](https://github.com/PodUtils/podssh),
[podnet](https://github.com/PodUtils/podnet), podvm and podrunner. Each
crate links into a static binary on each target of the consumers.

## State

Each release has its notes in [docs/releases/](docs/releases/), and
[TODO/PROGRESS.md](TODO/PROGRESS.md) names the last one. A consumer takes a
crate by the git tag of this repository. The work record in
[TODO/](TODO/INDEX.md) holds each entry; `TODO/PROGRESS.md` has the state
and the work order of this repository; an ask of a consumer is an entry
in it. The asks of podswarm, and the rest of M8 (the
fleet) that no consumer needs, wait.

## The crates

Each name in `crates/` is in the table. A crate that has no mark is
planned. [docs/design.md](docs/design.md), section 4, gives the source and
the dependencies of each crate.

| Wave | Crates |
| --- | --- |
| M0 | `pod-todo` (exists), `pod-core` (exists), `pod-testkit` (exists), `pod-alloc` (exists) |
| M1 | `pod-identity` (exists), `pod-term` (exists), `pod-tls` (exists), `pod-proxy` (exists), `pod-dns` (exists), `pod-services` (exists), `pod-services-watch` (exists: the watches and their runner, `publish = false`), `pod-ws` (exists), `pod-h2` (exists: the fork of `h2` in `vendor/h2`), `pod-smoltcp` (exists: the fork of `smoltcp` in `vendor/smoltcp`), `pod-turn` (exists: the STUN codec and a TURN client) |
| M2 | `pod-quic` (exists), `pod-session` (exists), `pod-ways` (exists), `pod-e2e` (exists), `pod-shape` (exists), `pod-wormhole` (exists), `pod-netstack` (exists), `pod-wg` (exists), `pod-relay` (exists), `pod-link` (exists), `pod-natprobe` (exists) |
| M3 | `pod-transit` (exists), `pod-warp` (exists), `pod-cloudflare` (exists; T-030 open), `pod-devtunnel` (exists; T-386, the live run, open) |
| M4 | `pod-derp` (exists), `pod-piping` (exists), `pod-opentunnel` (exists), `pod-acme` (exists), `pod-egress` (exists), `pod-relay-core` (exists), `pod-relay-serve` (exists; T-3106, partial), `pod-iroh` (exists), `pod-tor` (exists), `pod-ts`, `pod-gsr` (exists), `pod-rdcleanpath` (exists; T-4514 open), `pod-portal` (exists; T-4522, partial), `pod-dial` (exists; T-4573, partial) |
| M6 | `pod-hostprobe` (exists), `pod-supervise` (exists), `pod-guest` (exists), `pod-oci` (exists), `pod-extract` (exists), `pod-rootfs` (exists), `pod-enter` (exists), `pod-beneath` (exists), `pod-gzip` (exists), `pod-gotmpl` (exists) |
| M7 | `pod-hold` (exists), `pod-incus` (exists), `pod-udf` (exists), `pod-microvm`, `pod-sud`, `pod-confine` (exists), `pod-netlab` (exists), `pod-pcap`, `pod-sandprobe`, `pod-qga` (exists) |
| M8 | `pod-broker` (exists), `pod-job` (exists), `pod-actions-expr` (exists), `pod-actions-workflow` (exists), `pod-actions-results` (exists), `pod-actions-store` (exists), `pod-lab` (exists), `pod-manual` (exists; T-700, partial), `pod-unit` (exists), `pod-control` (exists), `pod-cover` (exists), `pod-release` (exists), `pod-detach`, `pod-time` (exists), `pod-harness` (exists), `pod-tpm` (exists; T-1219 to T-1222 open), `pod-trial` (exists) |
| M9 | `pod-offline` (exists), `pod-sidecar` (exists) |

## Documents

| Document | What |
| --- | --- |
| [AGENTS.md](AGENTS.md) | the rules for each session |
| [docs/design.md](docs/design.md) | the rules of each crate, the crates and their sources, the traits, the targets, the procedure for one crate |
| [TODO/PROGRESS.md](TODO/PROGRESS.md) | the state, the work order and the questions for the owner |
| [docs/maintenance.md](docs/maintenance.md), [docs/development.md](docs/development.md) | the procedures, the tools, the rules of the code and the tests |
| [docs/decisions.md](docs/decisions.md) | the rulings of the owner, the calls and the questions |
| [SECURITY.md](SECURITY.md) | how to report a vulnerability |

## License

0BSD. See [LICENSE](LICENSE).
