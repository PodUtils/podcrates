# pod-relay-serve

The daemon of a middleware of the relays of PodUtils (the ruling
"Relays", GitHub #312; calls C1681, C1685 and C1755 to C1758). One
process serves the DERP relay, the iroh relay and the forward road of the
ssh relay of a host, for each DNS name of the host, and the binary
`podrelay` runs it.

The roads are in the crates of their clients: the DERP road is
`pod-derp`'s feature `server`, the iroh road and its QUIC address
discovery are `pod-iroh`'s feature `server`, STUN is `pod-turn`'s feature
`stun-serve`. This crate holds the listeners, the routes, `/health`, the
budget, the binary and the forward road of the ssh contract (`ssh`, over
the pure state of `pod_relay_core::ssh`; calls C1787 to C1790) with its
resumable layer, its egress through the host's proxy and its cleartext
road. The other roads of the ssh contract come with T-3368 and T-3369.

## The ports

| Port | What |
| --- | --- |
| 443/tcp | TLS, HTTP/2 and HTTP/1.1 by ALPN, one certificate of the names. `/derp`, `/derp/probe`, `/derp/latency-check`, `/generate_204`: the DERP road. `/relay`, `/ping`: the iroh road. `/connect/HOST/PORT`, `/t/TOKEN/connect/HOST/PORT`, `/v1/mint`: the forward road of the ssh contract. `/v1/layer/HOST/PORT`: the same road in the resumable layer. `/v1/pair`, `/v1/node/NAME`, `/v1/connect/NAME`, `/v1/status/NAME`, `/v1/stop/NAME`, `/v1/renew/NAME`, `/v1/rotate/NAME`, `/v1/halt/NAME`, `/v1/resume/NAME`: its reverse road. For renewal, send the node token or stop token in `X-Relay-Token` or `?token=`. `/v1/mailbox`: the mailbox of the pairing by a code. `/v1/leg/KEY`: a leg for a member of a net, where the road mints for keys. `/v1/http/open/HOST/PORT`, `/v1/http/s/ID/...`, `/v1/http/one/HOST/PORT`, `/v1/http/open-layer/HOST/PORT`, `/v1/http/one-layer/HOST/PORT`: its HTTP road, a session over plain requests where a proxy refuses the upgrade. `/trace`, `/v1/probe/drip`, `/v1/probe/anything`: its documents and probes. `/relays.json`: the shape of the relay of each name (the ssh road's, or the Worker's shape of the ts or iroh relay from `pod_relay_core::docs`). `/derpmap.json`: a `302` to the Worker's map at a name of the ts relay, else `404`. `/llms.txt`, `/llms-full.txt`: the documents of the relay of each name, from `pod_relay_core::docs`. `/health`. Another path of the ssh contract gets `501`. A request that comes on a connection that the HTTP road or a probe kept goes through the same router: a GET or a HEAD of HTTP/1.1 to `/derp/probe`, `/derp/latency-check`, `/generate_204` or `/ping`, with no body and no `Connection: close`, keeps its connection for 30 s, as derper's does (`pod_relay_core::ssh::routes::keeps_probe`). A connection whose first byte begins no TLS handshake takes the cleartext road (`--no-cleartext` turns it off). A ClientHello of a name that the owner publishes goes to its pair's node before any TLS of the daemon's (`ssh::published`) |
| 80/tcp | `/generate_204` (DERP's `CanPort80`), with the answer to the challenge of Tailscale and of iroh; it keeps its connection as on port 443. `308` to HTTPS for each other path, which ends the connection |
| 3478/udp | STUN, with a rate bound of each source |
| 7842/udp | the QUIC address discovery of iroh, with the same bound |

The caller binds each socket (`Daemon::serve_tls`,
`Daemon::serve_plain`, `udp::stun`, `udp::quic`). The pair of each name
is the caller's `pod_tls::server::Served`; `podrelay` fills it from files
or from ACME (`pod-acme`, TLS-ALPN-01 on port 443).

## The forward road

* `/connect/HOST/PORT` dials the target before the upgrade, then carries
  binary frames both ways with the limits of "The limits of a session".
* `/v1/layer/HOST/PORT` is the far end of the resumable layer
  (`pod-session`) for a target that speaks no layer: each WebSocket is one
  link, the target is dialed once after a new session's handshake, and it
  waits while the client's link is lost. A new session past the budget of
  replay buffers (`--resume-budget`, default 256 MiB) is refused in its
  handshake; a session with no link is kept `--resume-deadline` (default
  10 minutes). `--resume-host` names this process in the offer of the
  layer, where several processes share one name. The room of a new session
  is a `pod_session::keep::Place` of the keeper, from its handshake on.
* The targets go through the proxy of the host's `HTTPS_PROXY`,
  `ALL_PROXY` (and their lower-case forms), which `podrelay` reads at its
  start (`ssh::Egress::from_vars`): each checked address of a name is asked
  of the proxy, never the name, except with `--allow-private`, where the
  name goes as it came. The loopback and the hosts of `NO_PROXY` go
  directly. A refusal of the proxy is the road's `502` with its status; the
  client's words never name the proxy.
* The daemon's own fetches (ACME, the feed of DERP keys, the list of keys
  of `--mint keys:https://URL`) take one client of `podrelay`
  (`bin/podrelay/way.rs`): the same proxy variables, read once at the start
  (`https://` proxies too), the loopback and `NO_PROXY` directly, and the
  trust of `--ca-file FILE` in place of the default roots. `--ca-file`
  goes with `--acme`, `--mint keys:https://URL` or `--derp-keys-url` alone.
* The cleartext road, beside TLS on port 443, for a client whose proxy
  cuts TLS: `GET /health`, `POST /v1/mint?once=1` and `/connect/` with a
  token of one session in its header. Each other request gets `403`.
* The owner's sshd on port 443 (`--sshd ADDR:PORT`, `ssh::sshd`, beside
  the ssh road): a connection whose first four bytes are `SSH-`, peeked, goes
  to the sshd with each byte untouched; each other start goes to TLS or to
  the cleartext road. The sshd is dialed by the road's way out, with no
  policy of targets and no token. A client of an sshd that does not answer
  gets one line (`pod_relay_core::ssh::sshd::NO_SSHD`).
* The PROXY header of the owner's TCP balancers (`--proxy-protocol RANGES`,
  `ssh::proxy_header`, `Roads::proxy_protocol`): a connection from a
  balancer must begin with a header of version 1 or 2, read to its end and
  no further, and takes the place of the client that it names in the caps,
  the brake and the lines; a connection from another peer that begins with
  a header is closed (`relay.proxy`). A head that is no request of HTTP/1
  hears its status (`400`, `431`, `505`) with why.

## HTTP/2

The TLS listener offers `h2` before `http/1.1` by ALPN (`--no-http2`
offers `http/1.1` alone). A connection of `h2` takes HTTP/2 (`http2/`, over
`pod_relay_core::http2`): its SETTINGS offer the extended CONNECT of RFC
8441, 16 streams at once with a window of 1 MiB each, and a connection
with no stream for 120 s ends with a GOAWAY. Each stream is one request of
HTTP/1.1 to the same router, over a pipe in memory, so that each road
keeps its token, its checks, its brake and its lines:

* An extended CONNECT with `:protocol websocket` is the upgrade of its
  path, with a key of the daemon's own: its `101` is a `200`, with
  `Sec-WebSocket-Accept` where the client sent a key, and the frames of
  RFC 6455 cross the stream. A refusal is its status and words, or a
  reset (`CANCEL`) where the client sent a key, as undici fails at once
  on it. The client gets 2 s to end its side after the daemon's
  END_STREAM, else a reset.
* Another `:protocol` gets `501`, and a CONNECT with none `405`.
* A document, the mint and the reverse road's calls are answered whole,
  their bodies 64 KiB at most.
* `POST /v1/http/one/` and `/v1/http/one-layer/` run on their stream: the
  DATA up as chunks, the chunks down as DATA, the trailer `X-Close` of a
  planned stop as the stream's trailers.
* The rest of the HTTP road and the probes get `HTTP_1_1_REQUIRED`: they
  keep a connection as HTTP/1.1 gives it.

The paths of DERP and iroh go to the same router, but DERP's raw form
(`Upgrade: DERP`) is no WebSocket and needs HTTP/1.1. The DERP client of
`pod-derp` and the client of iroh-relay 1.6 reach a listener that offers
`h2` (`tests/daemon.rs`).

## The cover

`podrelay serve` with the ssh road alone shows a static site of
`pod-cover` on port 443 in place of the ssh relay, for each name of
`--name` (`ssh::cover::Cover`, `Ssh::cover`), with no flag (T-3693, call
C2000). With no `--cover`, the site is the built-in `Site::neutral()`: its
`Server` is `web` and no text of it names a protocol. `--cover DIR` (podssh
#225) shows a tree instead. `--no-cover` turns the cover off. A DERP or
iroh road, `--sshd` or no ssh road also turn the default cover off: `GET /`
then gives the page of the roads, and the daemon says so in its first line.
The cover decides each request before any road (`covered.rs`, over the table of
`pod_relay_core::ssh::routes`):

* A path of no road gets the site: its page, an asset, `robots.txt`, or
  its own 404, with the `Server` of `--cover-server` (default `web`).
* A document or a probe gets the site's 404: they move to the owner's
  socket of `--control-socket PATH` (`ssh::control`, mode 0600, which the
  daemon serves with no cover, `Daemon::serve_local`). With no socket,
  they stay off the public listener.
* A road of a token gets the site's 404 unless its request carries
  `X-Cover-Credential`: a credential that the pinned issuer key signed for
  this name, its window and this TLS connection's exporter, once
  (`pod_cover::wire`). `POST /v1/delegate` with a token gives one, bound
  to the connection, which goes on for the upgrade with `Connection:
  keep-alive`.
* The mint takes a POST with a body alone (`405`, `400`).
* The cleartext road is the site: each road there gets its 404.

`--cover-issuer-key FILE` (a credential of the unit) holds the seed of the
issuer's Ed25519 key in hexadecimal; `--cover-issuer-public HEX` pins a
key, with no secret where the operator signs elsewhere; with neither, each
start makes a key. `--cover-script FILE` reads the cover script of
`pod-cover` (its record sizes and timing, `Cover::first_records`); one with
no date, cover version or split policy stops the start (78). `--cover` goes
with the ssh road alone: DERP and iroh
clients carry no credential, and `--sshd` would name the relay (64). A
leaf of `--cert` or of ACME that names a wildcard, or no DNS name, stops
the start (78), with or without a cover; under `--cover DIR`, so do a leaf
that does not hold each `--name` and an ACME certificate that is not held
at the start. The cover by default does not apply these two rules.

The client's side of the credential is `pod_relay::cover` (feature
`cover`): `request_and_verify` asks `POST /v1/delegate` on an
authenticated connection, and checks the credential of the answer against
the issuer key that it carries, the name, the time and the exporter of the
connection (`pod_cover::delegate`). `connect` gets the credential of the
caller's key and sends the upgrade that carries it on the same connection.

## The mint for keys

`podrelay serve --mint WHOM` (podssh's flag) sets whom `/v1/mint` and
`/v1/pair` serve: `anyone` (the default), `nobody` (`503`: the owner gives
the tokens), the keys of a list (`ssh::Mint::Keys`), or the members of a
net (`ssh::Mint::Net`):

* `keys:FILE`: a file in the format of a node's allowlist
  (`pod_identity::allow`), read again for each request.
* `keys:https://URL`: the copy of a list that the URL serves
  (`ssh::keys::list::Fetched`), fetched before the daemon takes a
  connection, then each `--list-ttl` (300 s), 1 MiB at most, through three
  redirects to `https://` alone. A copy older than its TTL and
  `--list-stale` (3600 s) lets no key in. A line names the host of the URL
  alone.
* `net`: the members of the net's document of `--net FILE` (default
  `/var/lib/podrelay/net.doc`), the signed form that `podssh net` writes
  (`ssh::keys::NetFile`). The daemon reads the file and checks its owner's
  SSHSIG for each request (`pod_identity::net`), so that a member that a
  newer serial removed is refused at once. A member mints where the net's
  policy lets it reach `relay:*` (`pod_relay_core::ssh::keys::net`). A key
  that is no member hears neither the net's name nor its members. A host
  with no document that it can trust, or one that ended, does not start
  (78).
* `net,keys:FILE`: the members of the net and the keys of a list (a file
  or an `https://` URL).

A request of the contract's `{}` gets `401` with a challenge
(`WWW-Authenticate: podssh-key`); the client sends it again with its
Ed25519 key, the challenge and the key's signature of the `Host`, the path
and the challenge (`pod_relay_core::ssh::keys`, the message that
`pod_relay::keyed` signs). A challenge lives a minute and is taken once. A
key off the list, a signature that fails and a `Host` that is not the name
of the TLS get `403` with why. The sessions of a key's token count against
that key (`pod_relay_core::ssh::usage`), and each key has a share of the
table of pairs (`pod_relay_core::ssh::pairs::reserve`). `POST
/v1/leg/KEY` gives a member of the list a token of one leg to the pair
that the node's key KEY made, while that node is joined (`ssh::leg`).
`/health` says `mint`. A library caller can give the members of a net of
its own (`ssh::Mint::Net`, `ssh::keys::Members`).

## The published names

`Ssh::published` (`ssh::published::table`, rows of `NAME=PAIR`;
`pod_relay_core::ssh::published`) names DNS names that the owner
publishes to the nodes of its pairs. Before its own TLS, the listener
peeks at the ClientHello of each connection, within 10 s and 16 KiB: a
name of the table goes to the node of its pair with each byte untouched,
so that the node's own TLS answers it with its own certificate. The road
carries the connection as an operator's leg in its own process: the node
hears `open`, and its `ready` comes before any byte. A CA's validation of
a published name (`acme-tls/1`) goes to the node too. Each other
connection goes on as before: another name, an address, a hello cut
short, and the cleartext road. A pair that ended, or no node, closes the
connection, and a line says why. The flag `--publish` is not there
(T-3370); `--state` has the file of the pairs that it needs.

## The state and the nets

`podrelay serve --state DIR` keeps the pairs of the reverse road in a
directory of mode 0700 (`ssh::state::State`), so that a restart ends no pair:
a node joins again with its old one. Each file has the mode 0600, and each
write is whole and durable (`pod_core::files::replace`). A lock keeps a second
`podrelay` off the directory. A `pairs.json` that is damaged and each file
that the host does not let `podrelay` read (its mode, its user) stop the start
(78), with the repair. A damaged file of one net is set aside as `FILE.bad` with a warning:
each other net goes on, and that net takes no index from before the file was
written. With no `--state` the pairs are in memory.

`--nets WHOM` serves the nets of owners that the relay does not know before
(`docs/relay-nets.md`, `ssh::nets`): the signed list of each owner, read by its
members, whose nodes pair in the net and reach each other by legs that the
relay draws by key. WHOM is `anyone`, or `keys:FILE` with the keys of the
owners, read again for each list and each hour. A proof of a member names this
relay by a name of `--name`, so give each one (`Ssh::names`); the mint for keys
checks the same names. It is off by default, as it lets strangers use the relay. It needs
`--state`, turns the default cover off and is refused with `--cover`.
`--nets-lists N` (256) bounds the lists. `/relays.json` has the offer in
`nets`, and `/health` counts the lists, the floors and the pairs.

## The signed list

`podrelay serve --deployment NAME=HOST[:PORT][,HOST[:PORT]...]` (one flag
for each deployment) adds a deployment to a list that the ssh road signs
in each `/relays.json`, as `signed` (`Ssh::signed`,
`pod_relay::pool::signed::Signer`). The Ed25519 key of `--list-key FILE`
(default `/var/lib/podrelay/relay-list.key`, made when it is missing)
signs it; the list is signed again each day. A client that trusts the key
takes the deployments of the list after its default list.

## The limits of a session

| Flag of `podrelay serve` | What | Default | Member of `limits` of `/relays.json` |
| --- | --- | --- | --- |
| `--max-session-mib MIB` | the payload of a session, both ways together, 1 to 4096, or `unlimited` | no cap | `max_session_bytes`, and `max_reverse_session_bytes` for the reverse road |
| `--reverse-queue-mib MIB` | the bytes that wait for one slow operator of the reverse road, 1 to 64 | 8 | `reverse_queue_bytes` |
| `--session-hours HOURS` | the age of a forward session, 1 to 168 | 12 | `max_session_ms` |
| `--idle SECONDS` | the time of a forward connection with no payload, 1 to 86400 | 180 | `idle_timeout_ms` |
| `--connect SECONDS` | the dial of a target, 1 to 120 | 10 | `connect_timeout_ms` |
| `--keepalive SECONDS` | the interval of the empty frames to a forward client, 1 to 3600 | 25 | none |

* The byte cap holds on `/connect/`, on a link of `/v1/layer/`, on the HTTP
  road, on the split HTTP transport and on the reverse road. A session past
  it ends with `1009 session byte cap` (`413` on the split HTTP transport).
* No cap is 9007199254740991 in the document, the largest whole number that
  JavaScript holds exactly.
* The split HTTP transport ends a session after 60 s with no payload, also
  where `--idle` is more.
* `Ssh::limits` holds the limits of the forward road, and
  `reverse::Pairs::with_session_bytes` the cap of the reverse road.
* `docs/relay-limits.md` gives each limit, and what a client does at it.

### The queues of the reverse road

The road reads a node's socket at once, as it carries each session of the node.
So the bytes that an operator does not read wait in the daemon
(`reverse::queues`). Three bounds hold them, with the default ceiling of 640
MiB:

| Bound | Value | At the bound |
| --- | --- | --- |
| One operator | 8 MiB (`--reverse-queue-mib`), or what the sum leaves free under 320 MiB, and 1 MiB at least | its session ends: `1011 relay backpressure` |
| All operators, first mark | 320 MiB, half of `--memory-ceiling` | the bound of one operator falls to 1 MiB, so the slowest readers end first |
| All operators, second mark | 480 MiB, three quarters of `--memory-ceiling` | a frame that would wait behind another one ends its session; an empty queue still takes one frame |

| Operators that read nothing, each with a window of 6 MiB | Bytes that wait at most |
| --- | --- |
| 1 | 6 MiB |
| 16 | 96 MiB |
| 64 | about 330 MiB: past 52 full queues, a session ends when it holds more than the rest under 320 MiB, and 1 MiB stays for each other one |

A slow reader holds its own bytes alone, and never those of a node's other
session: each operator has a queue, and the writer to a node takes a turn for
each session. What the operators send to a node waits in 1 MiB for each node,
and the road stops to read an operator whose turn has not come.
`Pairs::with_queues` sets the queues of an embedder.

A node and an operator send messages of at most 64 KiB, with 32 bytes more for
the session of a node. The road reads a message of at most 256 KiB, also in
fragments, and 16 wait for the task of each socket. A larger one ends the
socket with `1009`.

`tests/reverse_rate.rs` measures one stream and four, each way, with 75 ms from
end to end, at the window of 768 KiB and at the published one. It takes about a
minute, needs no root and connects to the loopback alone:

```sh
cargo test --release -p pod-relay-serve --all-features --test reverse_rate -- --ignored --nocapture the_rate_of_one_stream_and_of_four
```

## `/health`

```json
{"ok": true, "paused": false,
 "roads": {"forward": false, "derp": true, "iroh": true, "reverse": false, "mailbox": false, "stun": true, "qad": true},
 "versions": {"ssh": "...", "ts": "...", "iroh": "..."},
 "connections": {"open": 3, "cap": 2048, "per_address": 256, "refused": 0},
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
admits (a fresh copy of the feed), iroh needs its secrets. `forward`
needs `--forward-secret`; `reverse` and `mailbox` come on with it, and
`mint` says whom the road mints for. `stun` and `qad` say that the daemon
has the UDP port of STUN and of QUIC address discovery. `ok`
is false while the process is over its memory ceiling. `derp` and `iroh` count what each road carried and
dropped since the start (`null` for a road that is off). A DERP packet is
dropped for no peer, for a full queue (512 packets or 256 KiB a client),
or for a failed write.

## The budget

* A cap of the open connections of all listeners (`--max-connections`,
  default 2048). A connection past it is closed at its accept, before
  its TLS. Each ticket lives as long as its stream, also where a road
  keeps the stream after the request.
* A cap of the open connections of one source address
  (`--max-connections-per-address`, default 256, podssh's; 0 is no cap),
  checked first: an IPv4 address, or the /64 of an IPv6 one
  (`pod_relay_core::ssh::slots`). A peer on the loopback is a proxy in
  front of the daemon and counts in all alone. The refusal is said once a
  minute for each address. `refused` of `/health` counts the closes of
  both caps; `/relays.json` names the two caps.
* A failed `accept` pauses the listener 100 ms, and is said once a minute.
* A memory ceiling (`--memory-ceiling`, default 640 MiB of a host of
  1 GB). The daemon reads its resident memory (`VmRSS`). Over it, a new
  WebSocket session gets its `101` and the close `1013` ("try again
  later"); DERP's raw upgrade gets `503`. The sessions that are up stay
  up. The unit sets `MemoryMax=` a quarter over the ceiling.

## A planned stop

At SIGTERM or SIGINT, `podrelay` stops its listeners and runs
`Daemon::stop`: each session of each road hears the stop in the words of
its road (`pod_relay_core::stop`), which its client tells apart from a
lost link.

* Each WebSocket of the ssh road gets the close `1012 relay restarting`:
  the forward road (also a session that waits for its first bytes with
  `?dial=lazy`), the resumable layer, the mailbox and the reverse road; a
  reverse socket gets the frames that wait for it first, for 1 s.
* Each session of the split and serial forms of the HTTP road ends with
  the same close, which the `410` of its next request tells (`X-Close:
  1012 relay restarting`). A session of the one-POST form ends its answer
  with the last chunk and the trailer `X-Close: 1012 relay restarting`,
  after the write that runs; `pod-relay`'s client reads it as that end.
* Each DERP client gets DERP's restart frame (`FrameRestarting`: connect
  again after 1 s, try for 5 s), then the close `1012 relay restarting`;
  the raw form (`Upgrade: DERP`) ends after the frame with no close code.
* Each iroh client gets the close `1012 relay restarting`: iroh-relay's
  server sends no message of a restart.

A session that starts after the stop began gets its close at once. The
stop waits 3 s at most for the clients' answers (`pod_core::stop`).

## Iroh's version 3

The iroh road offers the versions 3, 2 and 1 of iroh's relay protocol. A
client of version 3 signs the URL that it dialed; `podrelay serve` gives
the road `https://NAME/` of each `--name`, and `https://NAME:PORT/` where
the port of `--https` is not 443 (`pod_iroh::serve::urls_of`).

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

## `podrelay conform`

`podrelay conform HOST...` checks that each host keeps the contract of its
relay (`conform`). A name of the facts gives its relay and its kind (a
Worker or a middleware); a label `ssh`, `ts` or `iroh` of the name gives
the relay; else `RELAY=NAME`. Each check is one row: `pass`, `fail` with
the reason, or `not seen` with the reason. The exit code is 0 when no row
failed and each required row passed, else 1.

| Row | Relays | What passes |
| --- | --- | --- |
| `health` | each | `/health` passes the health judgement of the Workers (`pod_relay_core::middleware::judge`) |
| `llms.txt` | each | `200` and a title line |
| `contract version` | each | `/llms-full.txt` names a contract version. A newer one than that of this build passes with the remark "newer than this build". An older one passes with the parts that it can lack, and fails with the name of a part that the clients need |
| `close codes` | ssh, ts | each close of the contract is in a table or a list of `/llms-full.txt`: the reverse road's where the host has it, the Worker's own at a Worker, and none that is newer than the version of the host |
| `routes` | each | `/llms-full.txt` names each path that the clients use |
| `relays.json` | each | a JSON object with the fields that the clients read: the hosts of the pool, the options of the forward road; of ts and iroh, the service and the hosts |
| `limits` | ssh | each limit is a whole number over 0; the largest frame and the queue of the reverse road are not under what the clients send |
| `mint` | ssh, iroh | `POST /v1/mint` gives an `ephm1` token of the scope (optional: `503` and `401` are not seen) |
| `wrong token refused` | ssh, iroh | a token with a MAC of zeros gets `403` or `401` |
| `wrong scope refused` | ssh, iroh | the token of a host of the other relay is refused |
| `token opens a session` | ssh, iroh | the token of host A on host B, for each pair of one relay: `426` before the upgrade, a whole session with `--target`, an iroh login |
| `split http` | ssh | a malformed id at `/s/` gets the `400` of the road, marked `X-Relay-Answer` at a middleware, and the token is taken; with `--target`, a session brings the first bytes of the target (required where `/relays.json` offers the transport, else not seen) |
| `node token renews a pair` | ssh | a new pair: its node token renews it, its connect token gets `403`; the run stops the pair (optional: a relay with no pairs, or with no renewal, is not seen) |
| `limits in hello and ready` | ssh | `queueBytes` and `sessionBytes` in the `hello` to a node and in the `ready` to its operator are those of `/relays.json` (optional: a relay with no pairs, or that says neither, is not seen) |
| `DERP exchange` | ts | two new keys log in and a link carries bytes (`pod-derp`) |
| `iroh exchange` | iroh | two endpoints exchange a datagram (iroh-relay's client) |
| `STUN` | ts | a Binding success with a mapped address (a Worker: not seen) |
| `QUIC address discovery` | iroh | the server gives the observed address (a Worker: not seen) |

The run connects to the hosts given alone, directly: `--addr NAME=IP` pins
an address, `--ca-file` sets the trust, `--json` writes the rows as one
object.

## Later work

* The cover, the quick tunnel and the PROXY header of the ssh contract:
  T-3368. The meeting point of iroh, the DERP hub, the carrier and a file
  of the pairs: T-3369. The flag `--publish`, with a file of the pairs:
  T-3370.
* A live run of `podrelay conform` against the deployments: T-3110.
* The static binaries of the release, the installer and the lab: T-3348.

## Tests

* `tests/conform.rs`: `conform` against the daemon on the loopback, with
  STUN and QUIC address discovery on sockets of the test and a target that
  greets: each row of the three relays passes; a host given as the wrong
  relay fails its close codes, its `/relays.json` and its STUN.
* `tests/daemon.rs`: the daemon on the loopback with one certificate of
  two names. A DERP client of `pod-derp` and two iroh clients of
  iroh-relay's own code (each with a token) pass through the one listener;
  `/health` names each road; each name serves each road; the forward road
  mints a token and carries a target; the reverse road refuses a node
  with no token; `/trace`, `/relays.json` with the meeting points and
  `/llms.txt` of the relay of each name answer; `/relays.json` of the
  iroh and ts relays has the Worker's shape, and `/derpmap.json` of a ts
  name is a `302` to the Worker's map; STUN answers; the
  cap closes the connection
  past it; over the ceiling a session gets `1013` and `/health` says
  `ok: false`; a request of another road on a connection that the HTTP
  road kept takes its own road; a planned stop closes a forward session
  with `1012`, tells a DERP client with DERP's restart frame and ends an
  iroh client; two clients of iroh's version 3 meet at a name of the
  certificate.
* `tests/ssh_stop.rs` (podssh's `a_planned_stop_closes_each_socket_with_1012`
  of `relay_serve_contract.rs`): a planned stop closes each WebSocket of the
  ssh road with `1012` (forward, `?dial=lazy`, the layer, the mailbox, a
  node and an operator) and waits for each answer; a late upgrade gets its
  `1012` at once; the pair outlives the stop.
* `tests/ssh_forward.rs` and `tests/ssh_mint.rs` (podssh's
  `relay_serve_contract.rs`, `relay_serve_routes.rs`,
  `relay_serve_limits.rs`, `relay_serve_ipv6.rs`): the forward road on raw
  clients of the contract over plain TCP (`tests/ssh_harness/`): the bad
  target `400` before any resolver, the ranges, the idle cut, the byte
  cap, a session of 80 MiB at a road with no cap, the half-close, `1009` of a large frame, the `502` of an IPv6
  target with no route and its words in `/trace` and `/relays.json`, a
  target on `::1`, the mint of each scope and of one session, the
  three forms of a token, the order before the `426`, the brake.
* `tests/ssh_reverse.rs`, `tests/ssh_reverse_cap.rs`,
  `tests/ssh_reverse_halt.rs`, `tests/ssh_reverse_lost.rs`,
  `tests/ssh_reverse_spares.rs` (podssh's `relay_serve_reverse.rs`,
  `relay_serve_reverse_cap.rs`, `relay_serve_halt.rs`,
  `relay_serve_lost.rs`, `relay_serve_spares.rs`): `pod-relay`'s own node
  and operator, and raw sockets, against the reverse road
  (`tests/reverse_harness/`): two sessions whole, the bound of the queue of a
  slow operator, the renewal by each token and by the node itself, a
  planned stop's `1012`, a node's `close`
  that comes back to it, the byte cap in the node's line, a session of
  80 MiB at a road with no cap, the halt, a node whose TCP reset, the spares.
* `tests/ssh_reverse_replace.rs`: `?replace=1`: the older node hears `1001
  node replaced` and its operators `1011 node disconnected`; the `409` with
  its age and the `429` of a second replacement within 5 s; a stream of the
  layer that goes on whole when its node takes the place of its own dead
  socket; two nodes that both may replace, for a minute of a paused clock.
* `tests/ssh_keys.rs` (podssh's
  `a_key_past_its_share_hears_its_own_words_and_each_other_key_still_pairs`
  of `relay_serve_reverse.rs`): a road that mints for the keys of a list:
  the `401` and its challenge, the token of a key that opens the forward
  road, a proof taken once, a key off the list, a key past its share of the
  table of pairs, and a member's leg to the pair of a node's key, which one
  upgrade takes.
* `tests/ssh_net.rs` (podssh's `serve_net`): a road that mints for the
  members of a net: a member mints and pairs, a stranger gets `403` that
  names its key and not the net, and a member that the next serial removed
  is refused.
* `tests/ssh_cover.rs` and `tests/ssh_cover_credential.rs` (podssh's
  `relay_serve_cover.rs` and `relay_serve_cover_credential.rs`, with
  `tests/cover_rig/`): the site, an asset, `robots.txt` and its own 404,
  with no word of the relay in a body; the documents and the probes on the
  owner's socket; the mint under a cover; every row of the table of the
  routes; the cleartext road; a token's credential, bound to its connection;
  the pair's mint with a credential; the live upgrade with a good
  credential, and the site's 404 for another key, another name, a lapsed
  window, none, a replay and a credential already spent; the client's
  `pod_relay::cover::request_and_verify` gets a credential that opens the
  upgrade on its own connection, and a wrong token gets the site's 404;
  `pod_relay::cover::connect` opens a session with the credential of its
  own key.
* `tests/ssh_h2.rs` (podssh's `relay_serve_h2.rs`, with `tests/ssh_h2/`):
  eight sessions of `pod_ws::h2_road` share one TLS connection, 4 MiB each
  way; each refusal is a line with its client; OpenSSH's sshd says its
  version line on the road; a wrong token falls back to HTTP/1.1 and is
  refused there too; `/health` and the mint answer over HTTP/2, another
  `:protocol` gets `501` and a probe `HTTP_1_1_REQUIRED`; with no `h2`
  offered the upgrade takes the one connection; `pod_relay::open` takes
  the road; the one-POST form carries 4 MiB each way on one stream; a
  refused CONNECT is a reset with a key and a status without one; the
  mailbox and the resumable layer take an extended CONNECT.
  `tests/daemon.rs` offers `h2` too, and its DERP and iroh clients pass.
* `tests/ssh_sshd.rs` (podssh's `relay_serve_sshd.rs`): an SSH client's
  version line and 64 KiB after it reach a stand-in sshd whole, also a line
  in parts; OpenSSH's sshd answers on the daemon's port; HTTP beside it
  meets the cleartext road and TLS goes to TLS; with the cleartext road off
  SSH still reaches the sshd; a start short of `SSH-` reaches no sshd; with
  no sshd an SSH client meets the cleartext road's `400`; an sshd that does
  not answer gets the client its line and the owner the cause.
* `tests/ssh_proxy_header.rs` (podssh's `serve_proxy_header.rs`, with
  haproxy's headers): a balancer must send the header and no other peer may;
  the brake counts each client that the balancer names.
* `tests/ssh_published.rs` (podssh's `relay_serve_publish.rs`, with
  `tests/publish_harness/`): the daemon's TLS listener publishes a name to
  the node of a pair: a client of the name gets the node's server's leaf
  and its bytes back whole; the daemon's own name, an address, cleartext
  and a hello cut short stay the daemon's; TLS-ALPN-01 of each name goes
  to its owner; a pair with no node closes; the hellos of rustls are read
  as the daemon reads them.
* `tests/ssh_signed.rs`: `/relays.json` carries the signed list of the
  road, which `pod-relay`'s client verifies by the road's key.
* `tests/ssh_usage.rs` (podssh's `relay_serve_usage.rs`): each session of
  a key's token is charged to the key at its end, each way apart; a key
  past its budget is refused before the dial on `/connect/`, the layer and
  the HTTP road; keepalives and empty frames charge nothing.
* `tests/ssh_egress.rs` (the proxy parts of podssh's
  `relay_serve_contract.rs` and `relay_serve_ipv6.rs`): a stand-in CONNECT
  proxy (`tests/ssh_harness/proxy.rs`) gets the checked address, or the
  name where nothing is checked; the loopback goes directly; the proxy's
  refusal is the road's `502`, with no place and no credential; a refused
  target asks no proxy; the proxy decides IPv6; `/trace` names the leg of
  the proxy by its kind and says its refusal; `/relays.json` says that the
  proxy decides IPv6.
* `tests/ssh_layer.rs` (podssh's `session_relay_resume.rs`, with
  `tests/layer_harness/`): 32 MiB each way over 20 cuts with one dial of
  the target, also through OpenSSH where the host has it; the refusals
  before the upgrade; the offer of `/relays.json`, read as the client of
  `pod-relay` reads it, also through a name that two processes share; two
  processes behind one name; the refusal of a new
  session past the budget; the end of one direction.
* `tests/ssh_cleartext.rs` (podssh's `relay_serve_cleartext.rs`): the
  daemon's TLS listener behind a proxy that resets TLS: `pod_relay::open`
  falls to the cleartext road; a token of one session works once; no other
  token and no other request goes in cleartext; with the road off, no
  answer of HTTP.
* `tests/ssh_reverse_restart.rs` (podssh's `reverse_restart.rs`): a
  planned stop during two sessions of the layer through `pod-relay`'s node
  and operator; the road comes back with the pairs that it kept, and both
  sessions resume.
* `tests/ssh_reverse_relays.rs`: a stream of the layer of 40 MiB each way
  through one relay, past the cap of a session; a stream whose relay dies
  in its middle goes on over the other relay; a start with the first relay
  down, and with a first relay where the node is not joined; a new pair for
  a stream that runs; a program that ends with its stream. Each stream is
  compared by its digest.
* `tests/ssh_reverse_silent.rs`: the same over a relay that goes silent
  and keeps its sockets: the dropped leg, a spare past a relay whose way to
  the node is dead, two streams of one operator, and the backoff of legs
  that end soon.
* `tests/ways_doors.rs` and `tests/ways_roads.rs` (with
  `tests/ways_harness/`): the relay and the stand-in server of `pod-derp` as
  roads and doors of `pod-ways` on one keeper: a refusal that passes, a pair
  that ended, a renewal that fails, two hosts with one pair, a DERP home that
  went away; and two sealed sessions, one of 600 lines and one of 64 MiB each
  way, while each way goes silent and comes back. With `--ignored` also the loss of both
  ways, and the same over network namespaces with cuts by iptables.
* `tests/nets.rs`, `tests/nets_state.rs` and `tests/nets_client.rs`: the nets
  of a public relay request by request, their state across a restart, and
  `pod-relay`'s client over TLS.
* `tests/relay_limits.rs`: `docs/relay-limits.md` against the constants.
* `tests/ssh_mailbox.rs` (podssh's `pair_code.rs` at the role's mailbox):
  two ends of a code agree, a wrong code, a second use, a third end, an
  AppID that the mailbox does not serve.
* `tests/http_road.rs`, `tests/http_road_role.rs`, `tests/http_road_one.rs`
  and `tests/http_road_layer.rs` (podssh's tests of the HTTP road, with
  `tests/http_road_harness/`): `pod-relay`'s client carries 20 MiB each
  way in the split and serial forms, straight and through a stand-in of a
  proxy that holds bodies and answers, loses answers and cuts them; OpenSSH's
  sshd says its version line; the invariants 6 to 10 request by request;
  curl carries the one-POST form; the byte cap; a session of the resumable
  layer resumes on a second session of the road; a planned stop ends a
  session of each form with `1012`, the one-POST form in its trailer.
* `tests/probes.rs` (podssh's `relay_meet.rs`): three GETs of
  `/derp/latency-check`, the other probes and one in the absolute form on
  one TLS connection, then `/health` on it; a probe that asks the close or
  of HTTP/1.0 ends its connection; port 80 keeps `/generate_204` with
  iroh's challenge, and its redirect ends the connection.
* The unit tests of the routes, `/health`, the budget with the cap of each
  address (podssh's `slots.rs`), the stop of the pairs (podssh's
  `pairs_tests.rs`), port 80 and the
  unit, `/relays.json`, `/trace`, `/llms.txt` of each relay, and the
  probes on a clock that tokio holds (podssh's `probe_tests.rs`); the
  binary's checks of its manual and of `print-unit`.
* `bin/podrelay/way_tests.rs`: the daemon's own fetches through a
  stand-in proxy of the host: the list of keys of a URL asks the proxy for
  its name, with the trust of `--ca-file`; the default roots refuse the
  server's own CA; the loopback and `NO_PROXY` go directly; a proxy that
  cannot be read and a CA file with no root stop the start.

## Sources

New code over the roads of `pod-derp`, `pod-iroh` and `pod-turn`. The
ports and the budgets are the operator's spec of GitHub #312; `TCP_NODELAY`
on each accepted socket is PodUtils/podssh@b5355506. The forward road,
the reverse road and the mailbox (`src/ssh.rs`, `src/ssh/`) and their tests
come from podssh's `crates/podssh-relay/src/serve/` at `3d268a64`;
`SOURCES` names each file. The documents and the probes come from its
`docs.rs` and `probe.rs`; the text of `/llms.txt` and `/llms-full.txt` is
`pod_relay_core::docs`, not podssh's `spec_doc.rs`. The HTTP road keeps
its window up in `pod-relay`'s `http_road::window`, which the client
reads too. The reverse road reads and writes its frames
with the codecs of `pod-relay`'s own node, and keeps its pairs in
`pod_relay_core::ssh::pairs`.
