# The limits of the relay

This page is for a consumer whose machines reach each other through a relay
of the ssh contract. It gives each limit, its value, its scope, what the
client sees at the limit, and what the client does then. The values are
those of `podrelay serve` with its default flags, and of the clients of
`pod-relay` and `pod-session`. The test
`crates/pod-relay-serve/tests/relay_limits.rs` makes each value of a table
with an `Id` from the constants of the code, and fails when this page
differs.

A relay can have other values. `/relays.json` of a relay gives, in
`limits`, the values that are in force there. It is the truth for that
relay, and this page is not: read it before a long run.

| What | Member of `limits` | No cap |
| --- | --- | --- |
| Bytes of one forward session, both ways together | `max_session_bytes` | 9007199254740991 or more |
| Bytes of one session of the reverse road, both ways together | `max_reverse_session_bytes` | 9007199254740991 or more |
| Bytes that can wait at the relay for one receiver of the reverse road | `reverse_queue_bytes` | |
| Age of one forward session | `max_session_ms` | |
| Time of a forward session with no payload | `idle_timeout_ms` | |

A relay that does not give a member has a cap that the client does not
know. The value of `max_session_bytes` says nothing of the reverse road. A
relay that does not give `reverse_queue_bytes` holds 1 MiB. The default relay
gives each member: it has no cap of bytes, and a queue of 8 MiB.

A relay can also say these limits on the connection itself: `queueBytes` and
`sessionBytes` in the `hello` to a node and in the `ready` to an operator, and
the header `X-Relay-Session-Bytes` in the `101` of the forward road. A `podrelay`
does. A client then needs no read of `/relays.json`: its first copy has the
window of the relay. `docs/wire.md`, "Limits in the frames", has the order of the
sources and who may change the numbers.

`forward` of `/relays.json` gives the options of the forward road. The default
relay has `forward.taken`: a client with `?taken=frame` reads how much of its
upload the target took. It has no `forward.end`, so it takes no `?end=frame`. A
`podrelay` has both.

The owner of a `podrelay` changes its limits with `--max-session-mib` (both
roads), `--reverse-queue-mib`, `--session-hours`, `--idle`, `--connect`, `--keepalive`,
`--max-connections`, `--max-connections-per-address`, `--memory-ceiling`
and `--resume-budget`.

No limit of this page is a rate in bytes. The relay does not slow a
session on purpose, and each stream has the speed of its path.

## 1. What happens to one stream

The forward road (`/connect/HOST/PORT`) reaches a target that the relay
dials. The reverse road (`/v1/node/NAME`, `/v1/connect/NAME`) reaches a
machine with outgoing HTTPS alone: use it between two such machines. The
resumable layer of `pod-session` runs on both.

| Event | Forward, no layer | Reverse, no layer | Forward, layer (`/v1/layer/`) | Reverse, layer |
| --- | --- | --- | --- | --- |
| Any count of bytes, at a relay with no cap | goes on | goes on | goes on, with no move for bytes when the client knows that there is no cap | goes on, the same |
| The byte cap, at a relay that has one | the stream ends: `1009 session byte cap` | the stream ends: `1009 session byte cap` | goes on: the client moves the session to a new link before the cap | goes on, the same |
| 12 h | the stream ends: `1001 session time cap` | no cap of a session's age; the pair ends 72 h after it was made or renewed: `1001 pair expired` | goes on: the client moves the session before the cap | goes on, until the pair ends. A node of `pod-relay` renews its pair |
| The relay dies | the stream ends | the stream ends | the stream ends: the relay held the connection to the target | goes on over another relay where the node has a pair (section 4); with one relay, the client tries it again for 600 s while it does not answer |
| The relay restarts by plan | the stream ends: `1012 relay restarting` | the stream ends: `1012 relay restarting` | the stream ends | goes on over another relay where the node has a pair. With `--state DIR`, the node can join its saved pair again; with one relay and no saved state, it answers HTTP `403` for the old pair |

Where the stream goes on, a program on top of the layer sees no gap, no
repeated byte and no end. It sees a pause at a move and at a resume.

## 2. The limits of the relay

An exit code of this page is the code of the class of a failure of
`pod-core`. A Close after the `101` has no class: the program that uses
the library gives the code.

### One session

A session is one operator's leg, or one `/connect/` WebSocket.

| Id | Limit | Value | At the limit | What to do |
| --- | --- | --- | --- | --- |
| `forward-bytes` | payload of a forward session, both ways | no cap | at a relay with a cap: `1009 session byte cap` | use the layer where the relay has a cap |
| `reverse-bytes` | payload of a reverse session, both ways | no cap | at a relay with a cap: `1009 session byte cap` | use the layer where the relay has a cap |
| `forward-age` | age of a forward session | 12 h | `1001 session time cap` | use the layer |
| `forward-idle` | time of a forward session with no payload; an empty frame is not payload | 180 s | `1001 idle timeout` | use the layer: its `PING` is payload |
| `forward-connect` | dial of the target | 10 s | HTTP `502`, exit code 69 | check the target |
| `forward-frame` | one frame of a forward client | 256 KiB | `1009 frame larger than <n> bytes` | send smaller frames |
| `reverse-frame` | payload of one frame of an operator | 64 KiB | `1009 frame byte cap` | send smaller frames |
| `reverse-queue` | bytes that wait for a slow operator | 8 MiB | `1011 relay backpressure` | read faster, or use the layer with `Settings::on_the_pair` |
| `reverse-queue-least` | the same while the operators of the relay hold much (`relay-queues`), and at a relay that does not publish it | 1 MiB | `1011 relay backpressure` | nothing: the layer resumes, and keeps 768 KiB in flight for a minute |
| `reverse-queue-node` | bytes of all operators together that wait for a node | 1 MiB | `podrelay` stops to read the operators, a turn each; the default relay closes the slowest operator: `1011 relay backpressure`, and the node stays | at the default relay, `Several::sharing` for uploads at once to one node |
| `reverse-text-node` | bytes of control text that wait for a node or an operator | 256 KiB | `podrelay`: `1011 relay backpressure` | read the socket; a node of `pod-relay` does |
| `reverse-open` | answer of the node to a new session | 15 s | `1013 node open timeout` | try again |
| `reverse-messages` | messages of a name in a minute | off | `1013 reverse message rate cap` | wait, then connect again |

`podrelay` has no cap of messages. The default relay has one as an option,
and its contract says that production leaves it off.

### One pair, and its node

A pair is one name and three tokens at one relay. One node socket holds a
name: a second one gets HTTP `409`, with the age of the first one in seconds
in `X-Relay-Node-Age`. A node whose link was lost asks for the place of its
own older socket with `/v1/node/NAME?replace=1`: the older socket gets
`1001 node replaced`, the operators get `1011 node disconnected`, and a
stream of the layer goes on. A node that was replaced does not ask.

A renewal, `POST /v1/renew/NAME` with the node token or the stop token, moves
the end of the pair to 72 h from then. The three tokens stay, and no socket
hears of it. A node of `pod-relay` does this by itself at half of the life of
the pair (`Settings::renew`). A pair that ended cannot be renewed. A pair whose
maker asked for its end (`"ttl_s"`) keeps that end, whatever renews it.

| Id | Limit | Value | At the limit | What to do |
| --- | --- | --- | --- | --- |
| `pair-life` | life of a pair | 72 h | `1001 pair expired`, then HTTP `403`, exit code 77 | renew it with `POST /v1/renew/NAME` before its end, where the relay offers it; else make a new pair |
| `label-pairs` | pairs of one label | 64 | HTTP `429` with `Retry-After`, exit code 75 | revoke the label, or stop a pair of it |
| `owner-pairs` | pairs of one owner, all its labels together | 512 | the same | the same |
| `owner-token` | life of the token of an owner that asks for none | 168 h | HTTP `403`, exit code 77 | ask for the next one with the old one before its end, or with the key at a relay that mints for keys |
| `owner-token-most` | longest life of the token of an owner | 720 h | HTTP `400` | ask for less |
| `node-replace` | time between two replacements of the node of one name | 5 s | HTTP `429` with `Retry-After`, exit code 75; the node that is there stays | wait for the time of `Retry-After`; `pod-relay` does this |
| `token-life` | life of a forward token | 72 h | HTTP `403`, exit code 77 | mint again; `pod-relay` does this |
| `node-sessions` | sessions of one node at once | 64 | a podrelay sends `1011 node session cap`. An older relay can say `1011 node unavailable` | the operator tries another leg. Use fewer streams if every relay is full |
| `node-streams` | sessions of the layer that one node keeps, with a link or waiting for one | 16 | the layer ends the new session: `this node keeps 16 resumable sessions` and what holds them | raise the budget of `Layered` (4 MiB for each session) |

`node-streams` is the smaller one: a node with the default budget takes 16
streams of the layer, not 64. A session whose client is lost holds its
place until the client comes back, 600 s at most.

### One source address

An address is one IPv4 address, or one /64 of IPv6. Machines behind one
proxy or one NAT share one address, and share each limit of this table.

| Id | Limit | Value | At the limit | What to do |
| --- | --- | --- | --- | --- |
| `address-connections` | open connections of one address | 256 | the relay closes the connection before TLS: an exit code 69 | use fewer streams, a second relay, or ask the owner of the relay for a larger cap |
| `address-requests` | requests of `/v1/mint`, `/v1/pair`, `/v1/mailbox` and `/v1/leg`, and upgrades with a wrong forward token, together | 120 | HTTP `429` with `Retry-After`, exit code 75 | wait for the time of `Retry-After` |
| `address-window` | time over which `address-requests` counts | 60 s | | |

A new session, a move and a resume on the reverse road do not count
against `address-requests`. A relay that mints for keys (`--mint keys:FILE`)
takes two requests for each mint and each pair: the challenge and the proof.

A `podrelay` behind a balancer sees the address of the balancer. Then all
clients share one count of requests. The owner names the balancer with
`--proxy-protocol`.

### The whole relay

| Id | Limit | Value | At the limit | What to do |
| --- | --- | --- | --- | --- |
| `relay-connections` | open connections | 2048 | the relay closes the connection before TLS: an exit code 69 | use another relay |
| `relay-memory` | resident memory of the daemon | 640 MiB | a new session gets `1013 the relay is over its memory ceiling`, or HTTP `503`; the sessions that are up go on | use another relay |
| `relay-queues` | bytes that wait for all slow operators, half of `relay-memory` | 320 MiB | the bound of each one falls, to 1 MiB: the session with the most bytes ends first with `1011 relay backpressure` | nothing: the layer resumes |
| `relay-queues-most` | the same, three quarters of `relay-memory` | 480 MiB | an operator with bytes that wait takes no frame more: `1011 relay backpressure` | nothing: the layer resumes |
| `relay-pairs` | pairs at once | 4096 | HTTP `429` with `Retry-After`, exit code 75 | wait, or use another relay; stop the pairs that you do not use |
| `mailbox-message` | one message of a client of `/v1/mailbox` | 32 KiB | `podrelay`: `1009` | nothing: a pairing sends less |
| `mailbox-stored` | bytes that all codes together keep at `/v1/mailbox` | 32 MiB | `podrelay`: an `error` that asks to try again later | wait: a code lives 20 minutes at most |
| `relay-forward-streams` | sessions of the layer on the forward road | 64 | the layer refuses the new session (`BUSY`) | use `/connect/`, or another relay |
| `relay-http-sessions` | sessions of the HTTP road at once | 256 | HTTP `503` with `Retry-After`, exit code 75 | wait |
| `relay-stop` | time that a planned stop waits for its Closes | 3 s | `1012 relay restarting` | connect again |

## 3. The limits of the client

The layer moves a session before the relay's caps. Each move is one new leg,
and the old one ends after it: a stream has two legs for a moment.

| What the client knows of the byte cap | The move for bytes |
| --- | --- |
| The relay publishes no cap | none |
| The relay publishes a cap | three quarters of the cap, or less where the bytes in flight need more room |
| The relay publishes nothing | `layer-move-bytes`, which is safe under `unpublished-bytes` |

On the forward road, the client takes a cap above `unpublished-bytes` from
the default relay and from a relay that the user named, not from another
one. On the reverse road, the caller gives the cap to
`relay::reverse_move_bytes`; `relay::reverse_cap` gives what the relay
published. The move for the age is at each relay the same.

| Id | Limit | Value | At the limit | What to do |
| --- | --- | --- | --- | --- |
| `unpublished-bytes` | bytes that a client counts on for one session at a relay whose cap it does not know | 64 MiB | a client with no layer opens a new session before it | nothing |
| `layer-move-bytes` | bytes of one link, both ways, before a move, where the cap is not known | 48 MiB | the session moves | nothing |
| `layer-move-age` | age of one link before a move | 11 h | the session moves | nothing |
| `layer-window` | bytes in flight on the pair's road, with `Settings::on_the_pair`, at a relay that does not publish its queue | 768 KiB | the sender waits | read `/relays.json` one time a day, and keep it |
| `layer-window-published` | the same at a `podrelay`: three quarters of `reverse-queue`. A slow path has less in flight | 6 MiB | the sender waits | nothing |
| `layer-window-most` | the same at each relay, whatever it publishes | 6 MiB | the sender waits | nothing |
| `layer-dead` | silence of a link after which it is lost | 30 s | the session resumes on a new link | set `Settings::spare_links` for a new link after 1 s to 3 s |
| `layer-wait` | wait of both ends for a new link | 600 s | the stream ends, exit code 69 | start again; raise `Settings::resume_deadline` at the node |

### The speed of one stream

One stream carries its window in each round trip from end to end at most. The
path and the machines bound it too.

| Round trip | 768 KiB | 6 MiB |
| --- | --- | --- |
| 50 ms | 15.7 MB/s | 125.8 MB/s |
| 100 ms | 7.9 MB/s | 62.9 MB/s |
| 150 ms | 5.2 MB/s | 41.9 MB/s |

The window is of the sender. A new node sends 6 MiB to an operator of before,
and that operator sends 768 KiB to the node. A stream over two relays takes the
smaller window of the two at the operator, and that of the relay of its leg at
the node.

The larger window is the most, not what a stream always has in flight. The
sender measures its path with one `PING` for each round trip, and keeps what the
path delivers in that time and a queue of 40 ms to 75 ms. A link starts at
768 KiB, and doubles in each round trip once that much came back with no queue.
Measured with a round trip of 150 ms, an echo behind a bulk copy in the same
session took 0.32 s one way on 10 Mbit/s, where 6 MiB took over 4 s and 768 KiB
0.6 s. In the first second of a copy it takes as long as with 768 KiB there, and
0.37 s on 100 Mbit/s. A stream with no limit carried 38 MB/s. These numbers are
of one machine over the loopback, not of two machines over a real relay.
`crates/pod-session/README.md`, "The window follows the path", has the rule, its
table and what remains. `Settings::paced` turns the rule off. At a relay that
publishes no queue, or 1 MiB, the window is 768 KiB at each moment.

The echo and the copy are in order in one session, so the echo waits for that
queue in each case. A program that can open a second session for its keys does
so.

All uploads at once to one node share the queue of the node. At a relay that
closes an operator past it, the windows of all of them together have to stay under
that queue. `Several::sharing(N)` gives each of N sessions of one program its
part. Two operators that do not know of each other need a change of the layer
(T-4526) or of the relay.

## 4. A second relay

A pair belongs to one relay. With `--state DIR`, a restarted daemon reads unexpired pairs from disk.
So the node makes a pair at each of two relays and joins both. The session of
the layer is the node's, not the relay's, and it goes on over either relay.

1. The node makes one pair at each relay, and gives the operator's part of
   both to the operator. A relay that is down gives no pair: make that
   pair when the relay is back. Make each pair with no `once`: a stream
   opens more legs than one, and `Several` refuses a pair of one use.
2. The node makes one `Layered` handler, with settings of
   `Settings::on_the_pair`, and one more with `Layered::beside` for the
   second relay. The window of each follows what its own relay publishes. With no window, the replay buffer of 4 MiB meets a queue
   of 1 MiB at the relay (`reverse-queue`). `Layered::beside` gives that
   window itself; `Layered::new` does not. The node runs `reverse::run` for
   each pair.
3. The operator gives both parts to one `reverse::several::Several`. Give
   the known byte cap of each relay with its part (`Place::byte_cap`): the
   smallest one sets when a stream moves, and relays with no cap give no
   move for bytes. Where the part does not say it, the kept `/relays.json` of
   the relay does. Give the queue that each one published too
   (`Place::queue_bytes`): the smallest one sets the window. One `Several`
   serves all streams of the operator.
4. The operator calls `Several::start` one time for each stream, and
   `Session::carry` on what it gives. `carry` waits 2 s at most for the
   last leg, so that the program can exit after it.

| Event | What the operator does |
| --- | --- |
| The first relay is down at the start | the second relay starts at once when the first one refuses, or after 2 s of silence |
| The relay takes the leg, and the node is not joined there | the session starts on the next relay |
| No relay reaches the node at the start | `Several::start` ends after one round over the relays, with the words of each: call it again |
| The relay of a stream dies and its connection ends | the stream resumes on the other relay at once |
| The relay of a stream goes silent, or its way to the node is dead, and its connection stays | the stream resumes 1 s after `layer-dead`, or after 3 s to 5 s with `Settings::spare_links`: the same relay is asked first, for 2 s |
| A new leg ends less than 10 s after it took the stream | the next one waits: 1 s, then 2 s, up to 30 s, each with a random factor of 0.5 to 1.5 |
| The pair ends at one relay (`1001 pair expired`, `1001 operator stopped reverse relay`) | that relay is not asked again until it has a new pair; the stream goes on over the other one |
| The pair ends at each relay | by default the stream ends with each relay's reason. With `Several::wait_for_replacement`, it waits for a new pair until the shorter of the requested wait and the resume deadline |
| No relay answers in the middle of a stream | `Session::carry` tries again until `layer-wait` |

The node driver `reverse::several::node::Node::serve` maintains one pair per relay.
Its callback gives the relay index and operator part for each new pair.
Send the part to the operators through a private channel.
Each operator calls `Several::replace` with the part.

A node with end-to-end authentication registers the window of each live
session at every joined relay that offers tokens of one leg.
`Layered::beside_for` and `reverse::legs::start_at` bind each such
credential to the relay name, port and pair name. Each relay receives a
different digest for the same leg. Both ends must use the same relay name.
Each relay also has its own withdrawals. When its socket comes back, the node
withdraws there the tokens of the sessions that ended meanwhile. For a relay
that does not come back, the node keeps no more of them than it had sessions
there at the loss, and none when the pair is over.
`Several` itself opens its legs with the connect token of each pair.

After a restart without saved state, the relay has lost its pairs and `reverse::run`
ends with `Exit::Forbidden`. The node then makes a new pair there and
gives the new part to the operator, which calls `Several::replace` with it.
Each stream that runs then has two relays again; it stays on the relay that
carries it until the next loss. Without `Several::replace`, a stream that
runs has one relay from the restart on, and the loss of that one ends it.
The program carries the new part from the node to the operator: over a
stream that runs, for example.

A relay reads each byte of a stream that has no encryption of its own. A
relay in the middle of the first handshake of a session can also learn its
secret, and take the session over later on any relay. The secret refuses
only a reader of the logs of a relay. SSH in the stream keeps its bytes
secret and whole. Give each other stream the end-to-end channel: the
handler `reverse::E2e` inside `Layered` at the node, and the channel of
`pod-e2e` around the application at the operator. Use it also when both
relays are yours and other persons can administer one of them.

Use two relays on two hosts. Two names of one host are one relay.

## 5. The load of 49 machines

The numbers are for 29 machines of one team and 20 of a second one, all at
one relay and all behind one address. That is the worst case.

| Id | What | Value | Limit |
| --- | --- | --- | --- |
| `load-node-sockets` | node sockets of 49 machines | 49 | 256 of the address |
| `load-legs-left` | legs that then fit, all machines together | 207 | 256 of the address |
| `load-pairs` | requests when each machine makes one pair in one minute | 49 | 120 of the address |
| `load-pairs-keys` | the same at a relay that mints for keys | 98 | 120 of the address |
| `load-pairs-mints-keys` | the same, and each machine mints a forward token too | 196 | 120 of the address: over it |
| `load-mesh-20` | connections when each two of 20 machines hold one stream | 210 | 256 of the address |
| `load-mesh-29` | connections when each two of 29 machines hold one stream | 435 | 256 of the address: over it |
| `load-mesh-most` | the most machines behind one address that can do that | 22 | 256 of the address |
| `load-mesh-left` | connections that are then left for the second leg of a move | 3 | 256 of the address |
| `load-moves` | moves for bytes of a copy of 1 GiB, at a relay with a cap of 64 MiB, or with a cap that the client does not know | 21 | none |
| `load-moves-no-cap` | the same at a relay that publishes no cap | 0 | none |
| `load-queues` | bytes that can wait in the relay for one address, 8 MiB for each connection, under `relay-queues-most` | 480 MiB | 640 MiB of the relay |

- The caps of the whole relay are not near: 49 pairs of 4096, and 256
  connections of 2048.
- The cap of 256 connections is near only when many streams stay open at
  once. Open a stream when it is needed, and close it after.
- A start of all machines in one minute is near the brake at a relay that
  mints for keys. Spread the start over two minutes, and keep the pairs.
- One machine takes 16 streams of the layer (`node-streams`). A machine
  that all 28 others of its team use at once needs a larger budget.
- With two relays, each machine holds one node socket at each relay, so
  the numbers of one relay stay as they are. When one relay dies, its
  streams go to the other one: keep the sum of both under 256.
- With 22 machines in such a mesh, 253 of the 256 connections are in use.
  A move holds two legs for a moment, so more than three moves at once do
  not fit: the relay closes the connection of the fourth new leg, and the
  client tries again. Keep some connections free where the streams move.
- The moves do not count against the brake.
