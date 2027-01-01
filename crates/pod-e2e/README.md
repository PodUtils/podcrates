# pod-e2e

The end-to-end channel of podssh for the crates of podcrates and their
binaries: Noise XX (`Noise_XX_25519_ChaChaPoly_SHA256`, on snow 0.10,
pure Rust) over the bytes of a session, so that a relay carries
ciphertext only. Each end proves its key of `pod-identity`: the second
and the third message of the handshake carry the sender's Ed25519 key and
its signature of the Noise static key, encrypted. The operator learns the
node's key before it proves its own. The node then sends its verdict: let
in, or refused with the reason. Each message after it is data, or the
clean end of one direction (the half-close of TCP). A message that fails
its check (changed, dropped, repeated or out of order) ends the session,
and a stream that ends with no clean end is a cut.

The channel runs above the resumable layer of `pod-session`: one
handshake for each session, which a resume carries on. With it: the word
of the operator's proof (a route of the node, or the target of an exit),
a grant used once that the node checks before it dials, the gate of a
node's person after its door, the net's document that two ends give each
other, the tokens of one leg of a session, and the handover of a node's
channel to the binary that takes its place, from the same keys and
nonces. In place of the carry, the two ends can agree on a suite and take
records from the exporter of the handshake: keys for a label that only the
two ends hold, so that each hop between them (a relay, a peer of a mesh)
carries ciphertext only ([Records](#records)). Use the optional sealed envelope to send the destination
(host, port and service name) before application data. The forwarder
receives an opaque prelude and an identifier
([The envelope](#the-envelope)).

The source is podssh's `crates/podssh-relay/src/e2e/` at `74760e8`.
podssh `docs/design.md` and `SECURITY.md` give the design and what the
channel defends against.

## Connect an operator to a node

Run both ends on Tokio. Give the operator a trusted node key from
outside this connection. Check it before you send the operator proof.

```no_run
use pod_e2e::{Error, initiate};
use pod_identity::{Identity, PublicKey};
use tokio::io::{AsyncRead, AsyncWrite};

async fn connect<T, A>(link: T, app: A, me: &Identity, expected: PublicKey) -> Result<(), Error>
where
    T: AsyncRead + AsyncWrite + Unpin,
    A: AsyncRead + AsyncWrite + Unpin,
{
    let offer = initiate(link, me).await?;
    if offer.peer() != expected {
        offer.reject().await;
        return Err(Error::NodeKey("unexpected node".into()));
    }
    offer.accept(None).await?.carry(app).await
}
```

On the node, call `respond`. Check `Asked::peer` and `Asked::ask`.
Check any required grant before you call `admit`. Call `refuse` on
denial. For an admitted target call `channel.at_node().carry(target)`.
Treat `Error::Cut` as an incomplete exchange. Do not retry with a
plain stream after a key or handshake error.

## API

| Module | What |
| --- | --- |
| (root) | `MAGIC`, `PATTERN`, `PROLOGUE`, `MAX_MESSAGE`, `TAG`, `MAX_DATA`, `MAX_EARLY`, `MAX_GRANT`, `MAX_WORD`, `HANDSHAKE_LIMIT`, `VERDICT_LIMIT`, `VERDICT_STEP`; `Ask` (`of_route`, `read`, `word`, `route`, `exit`), `exit_word`; `Refusal`; `Error`; `initiate`, `initiate_with`, `First` (`new`, `bytes`, `answered`), `Offered` (`peer`, `net_unanswered`, `binding`, `accept`, `accept_granted`, `accept_early`, `reject`); `respond`, `respond_with`, `Asked` (`peer`, `route`, `ask`, `grant`, `binding`, `admit`, `admit_with`, `refuse`); `Binding`; `Channel` (`carry`, `carry_held`, `with_events`, `at_node`, `leg_seed`, `handshake_hash`, `exporter`, `agree`, `into_transport`, `bind`, `pair`), `Carried`, `Held`, `Start`, `Pair` (`new`, `named`, `bytes`); `Exporter`; `Destination` (`seal`, `open`, `host`, `port`, `service`, `authority`), `Sealed` (`id`, `bytes`, `prelude`), `Prelude` (`of`, `take`, `pass`, `id`, `bytes`), `Forwarder` (`new`, `route`, `forward`), `EnvelopeError`; `Hop` (`ALL`, `name`), `Knowledge` (`table`, `line`, `render`); `Inspect` (`new`, `observe`, `hop`, `fields`, `relay`, `render`), `Field` |
| `binding` | `Binding` (`of_hash`, `from_bytes`, `bytes`), `LABEL` |
| `exporter` | `Exporter` (`export`, `handshake_hash`, `is_initiator`, `records`), `RESERVED`, `MAX_EXPORT` |
| `record` | `Suite` (`ALL`, `name`, `id`, `of_id`), `agree`, `check_suites`; `Settings` (`DEFAULT`); `Records` (`seal`, `open`, `resume`, `replayed`, `epochs`, `counters`), `Opened`, `Record`, `Fault`; `Header` (`encode`, `parse`), `record_len`, `bucket`; `HEADER`, `VERSION`, `MAX_LENGTH`, `BUCKETS`, `PHASE`, `WINDOW`, `RESUME` |
| `envelope` | `Destination` (`seal`, `open`, `host`, `port`, `service`, `authority`), `Sealed` (`id`, `bytes`, `prelude`), `Prelude` (`of`, `take`, `pass`, `id`, `bytes`), `Forwarder` (`new`, `route`, `forward`), `EnvelopeError`; `VERSION`, `ID`, `NONCE`, `BODY`, `SIZE` |
| `knowledge` | `Hop` (`ALL`, `name`), `Knowledge` (`table`, `line`, `render`) |
| `inspect` | `Inspect` (`new`, `observe`, `hop`, `fields`, `relay`, `render`), `Field`, `id_of` |
| `ends` | `Node` (`identity`, `admit`, `door`, `events`, `redeem`, `vouched`, `leases`, `gate`, `docs`, `holds`, `chunk`; `new` with the admission and the door, `open_to_all`), `Admit`, `Door` (`new`, `changed`; [The door of an open session](#the-door-of-an-open-session)), `Redeem` (gives a `Redemption`: the `Credential`, a grant or a bearer, and the result, an `Issued`: `by`, the issuer, `serial`, and `line`), `Vouched` (gets a `Vouch`: `issuer`, `serial`, `holder`, `ask`); `serve_node`, `serve_routed`, `serve_asked`, `granted`, `opening` (gives an `Opening`: the operator's key that the handshake proved, and the node's key, while the node opens a target), `binding`, `TARGET_WAIT`, `NO_EXIT`, `GRANT_REFUSED`, `BEARER_REFUSED` (the words that the operator hears for each credential that the node refuses; the node's line says "refused a grant" or "refused a bearer", and "by a grant" or "by a bearer"); `operator`, `operator_to`, `operator_granted`, `operator_told`, `operator_bound`, `NO_NET`; `Operator` (`identity`, `route`, `docs`, `chunk`; `new`, `chunked`, `bound(app, check, mint, told)`, which is `operator_bound` with a chunk; `begin`), `Begun` (`first`, `bound`; [The first message](#the-first-message)); the kinds of the events `EVENT_*` |
| `person` | `Gate` (`new`, `with_times`, `times`, `standing`, `cross`), `Times` (`DEFAULT`), `Question`, `Answer`, `Asker`, `Pass`, `By` |
| `net` | `Docs` (`held`, `shares_with`, `take`), `Held` (`newer_than`), `OFFER` |
| `legs` | `token`, `digest`, `hex`, `unhex`, `offered`, `frame`, `Frames`, `WINDOW`, `LIFE_MS`, `OFFER`; `Leases` (`attach`, `issue`, `restore`, `spent`, `held`), `Lease` (`seed`, `hand_over`); `during`, `current`, `Taker` (`give`, `holds`, `pick`, `upgraded`, `refused`, `token_at`), `Pick` |
| `hold` | `Holds` (`holding`, `move_out`, `take_with`, `len`, `is_empty`), `Hold` (`is_asked`), `held`, `current`, `resume`, `HOLD_LIMIT`; `Socket`, `Taker`, `tcp`, `unprefixed` (the socket of a target at a move); `ChannelState` (`encode`, `decode`), `Stay` (`Admitted`, `Credential`, `UntilChange`), `state::{split, transport_of, VERSION, NO_STAY}` |
| `fuzzing` | feature `fuzzing`: `take_frames`, `verdict`, `verdict_body`, `net_part`, `net_bytes`, `proof`, `Proof`, `Answer`, `records` (the records of one end of an exporter of fixed keys) |

Each `Error` converts to a `pod_core::Failure` of the stage `Session`,
with the error as its cause:

| Error | Class |
| --- | --- |
| `Io` | the class of its `io::ErrorKind` (`Class::of_io`); the `io::Error` is its source |
| `Target` (a read of the node's target, or a write to it, failed in the carry of a channel `at_node`) | `Unavailable`, for each `io::ErrorKind`; the `io::Error` is its source |
| `NotChannel` (the peer does not speak the channel) | `Unsupported` |
| `Handshake`, `Tampered`, `Malformed` | `Protocol` |
| `Cut` (the stream ended before the clean end) | `Unavailable` |
| `Refused(NotAllowed)`, `Refused(Other)`, `NodeKey` (this end refused the node's key) | `Refused` |
| `Refused(NoTarget)` | `Unavailable` |
| `Timeout` | `Timeout` |
| `NoSuite` (the two ends share no suite of records) | `Config` |

A `record::Fault` converts to a `Failure` of the stage `Session`:
`ResumeExpired` and `Exhausted` (the layer is ended) are `Unavailable`,
each other is `Protocol`.

## The first message

The operator needs two round trips after the node's greeting: its first
message goes with the opening of the layer, and its first data goes with its
proof. Both are bytes that the node gets before it knows the operator.

| Step | Operator to node | Node to operator |
| --- | --- | --- |
| 0 | | the `GREETING` of the layer |
| 1 | `OPEN`, the magic, the first message (an ephemeral key) | `ACCEPT`, the magic, the second message (the node's key and its proof, encrypted) |
| 2 | the third message (the operator's key and its proof), then early data of `MAX_EARLY` bytes at most | the verdict, then the bytes of the target |

Each operator of `ends` sends its first data with its proof. The first message
goes with the opening of the layer in this order alone:

1. `Operator::begin` makes the first message. `Begun::first` gives its bytes.
2. `pod_session::client::start_early` sends them with the `OPEN`. Give the same
   bytes to each new try.
3. `Begun::bound` gives the stream for the layer and the future of the session.
   Its wait for the node starts there, so a long dial costs it nothing.

An operator that sends its first message after the `ACCEPT` (`Operator::bound`
in a session that started) takes one round trip more. A node reads both orders.

The order of the proofs stays: the operator checks the node's key before it
writes its own. The node opens its target and reads the early data only
after the operator's proof, the admission, the grant and the node's person.

### A replay of the first message

The first message is one ephemeral public key, and the offer of the net's
document. It has no key of the operator, no word, no grant and no data.

* The node makes a new ephemeral key for each session. A replay gets a second
  message that it cannot read, and it cannot write the third one. So it opens
  no session of the channel and no target.
* A replay costs the node the same as a new first message, which each peer
  can make. It gives an attacker nothing more.
* The early data is not in the first message. It is encrypted with the keys of
  the finished handshake, so a replay of it in another session fails its check.

### A peer that has proven nothing

Such a peer reached the node: it has the connect token of the pair or the
ticket, or it is the relay.

| Resource | Bound |
| --- | --- |
| The target | none is opened, and none gets a byte. A dial during the handshake would save the time of the dial only, and would let each such peer fill the places of an sshd (`MaxStartups`): it is not done |
| The time | `HANDSHAKE_LIMIT` (30 s) for each message that the node waits for |
| The processor | for each session: the key exchange of the layer, one new key and two exchanges of Noise. A message that fails its check ends the session |
| The memory of one session | the pipe to the channel (256 KiB each way) and one message of 64 KiB. The node reads the bytes as they come, so more of them are the next message, which fails its check |
| The number of sessions | the limit of the road: `maxSessions` of the relay; 256 links at a DERP server, 32 of one peer. The session takes nothing of the budget of the resumable layer before the node lets the operator in |
| The node's identity | the second message carries the node's key, encrypted for the sender of the first one. So each peer that reaches the node learns its key, and a relay that only reads does not. A peer with no token does not reach the node |

These bounds do not come from the order of the messages: the same peer could
send the same bytes one round trip later.

### The early data

* The operator sends `MAX_EARLY` (16 KiB) at most before the verdict, the
  head of each message counted.
* It goes only to a node whose key the operator accepted.
* A node that refuses the operator reads it and drops it: 256 KiB and 5 s at
  most. So the refusal reaches the operator before the end of the stream.
  A handover of the node ends that wait.
* A write of the early data that fails does not hide a refusal that came
  before it.
* A key that the door let in, and that then waits for the node's person or for
  a target, can send more than an honest operator. It has then the bound of
  each application that reads slowly (`pod_session::pump`).

## The binding of a grant

A grant can be for one channel alone (PodUtils/podssh#355). The binding is
SHA-256 of `LABEL` (`pod-e2e grant binding` and a zero byte) and the
handshake hash of Noise after the node's message: the operator has it
before it writes its proof, which carries the grant, and the node has it
before it reads that proof. The hash covers both ephemeral keys, so two
channels never share a binding.

| End | Where it gets the binding |
| --- | --- |
| The operator | `Offered::binding()` before `accept_granted`; `ends::operator_bound(app, identity, check, route, mint, docs, told)`, whose `mint` gets the node's key and the binding and gives the grant (async, within the node's wait for the proof, `HANDSHAKE_LIMIT`) |
| The node | `Asked::binding()`; `ends::binding()` inside the call of `Node::redeem`, `None` elsewhere |

The binding is not secret (a relay computes the hash), and it does not
cover the operator's key, which comes in the proof after it. A grant that
names it must carry a signature of a key that the node trusts, and must
name the operator's key: the bearer of `pod-relay`'s `grant::bearer` does
both. `Binding` compares in constant time, prints no byte in its `Debug`
output, and zeroes its bytes on drop. No byte of the wire changes.

## The door of an open session

`Node::admit` answers as a session opens. When its answers change (the owner
removes a member of the net), the caller calls `Node::door.changed()`. Each
open session then asks again, for what it asked as it opened:

| What let the session in | Who answers |
| --- | --- |
| The admission | `Node::admit`, for the operator's key |
| A grant or a bearer, and `Node::vouched` is set | `Node::vouched`, which gets a `Vouch`: the issuer, the serial, the holder and the ask, for a credential of the node's own key too |
| A grant or a bearer, and `Node::vouched` is `None` | the node's own key as the issuer: a yes. Another issuer: `Node::admit`, for the issuer's key |

`Node::redeem` names the issuer (`Issued::by`) of each credential that it
takes, and its serial (`Issued::serial`): `Some` for a grant, `None` for a
bearer, which has none. With `vouched`, the caller can also end the session of
a removed holder whose issuer stays, and the session of a revoked serial. With
no `vouched`, a revoked serial ends no open session. `pod-relay` reads the file
of revoked serials for it (`grant::Revoked`: `read` and `check`): keep the last
one that was read, and call `changed()` after a new one. A credential is not passed on: the issuer signs it
for one holder, and `redeem` judges the issuer itself.

| When | A no gives |
| --- | --- |
| Before the target opened (the node's person answers, or the target opens) | the operator hears `Refused(NotAllowed)`, or the words of its credential; the open is dropped; one event `e2e.refused` |
| While the session is open | the carry stops, the target closes, the operator's end is `Error::Cut`; one event `e2e.ended` with the key, the issuer of a credential, and the reason. The tokens of one leg go |
| As the next binary takes the session (`hold::resume`) | `resume` gives an error, whose words do not name the reason, as the operator can hear them; the target closes; one event `e2e.ended` |

A yes changes nothing. The rules for the caller:

* Give each `Node` of a process the same door (`Door::new()`, one time). A
  node with a door of its own is never asked. So `Door` has no default, and a
  literal of a `Node` must name it; `Node::new` takes it, and only `Node::open_to_all` makes its own.
  `changed()` gives the count of the listeners: the open sessions of the
  nodes, and the connections, the openings and the road of `pod_iroh::far`. A
  count below your open sessions shows a node with another door. A higher
  count does not prove that each node shares the door.
* `admit` and `vouched` run one time for each open session at a change, on
  the runtime. So they must be quick, and must not wait.
* Each error is a no, also the error for a list that cannot be read, and so is
  a panic. So keep the last good list, and call `changed()` only when the new list passed its
  check and answers.
* `changed()` waits for nothing. Do not call it from inside `admit` or
  `vouched`.
* `vouched` is asked as a session opens too, after `redeem` took the
  credential: a no refuses the operator, and the credential is used.
* `Node::gate` and `Node::redeem` are not asked again. A session outlives the
  window of the grant that opened it, as with a certificate of SSH. The check of a route by `pod-relay`
  (`Routes::grant`) is not asked again either: an admission that must end the
  session of a route refuses its `Ask::Route`.

What stays after a no, in the layer under the channel: a session that waits
for a resume keeps its slot, and its charge of the budget, until its resume
deadline. A resume before that deadline gives the operator the bytes that the
target sent before the removal, and then the end. No byte goes to the target.

The state of a handover (`ChannelState`, version 2) holds in `stay` the ask,
and the issuer and the serial of a credential. The next binary asks as it takes the session,
so make `admit` and `vouched` ready before `resume`. A state of version 1
says neither what let the session in nor what it asked. Such a session is not
asked, goes on, and ends at the first `changed()` after the handover. One
window stays, for version 1 alone: a key that was removed before or during
that handover keeps its session until that first `changed()`. A caller that
cannot accept the window calls `changed()` directly after the handover.
## Records

`Channel::agree(offer)` sends one message `SUITES` (type 5: one byte for
each suite, 1 `chacha20-poly1305`, 2 `aes-256-gcm`, in the sender's order)
and reads the peer's; the suite is the first of the initiator's offer that
the responder offers too, and with none `Error::NoSuite`.
`Channel::exporter()` gives the `Exporter`; `Exporter::records(suite,
settings, now)` gives the `Records` of this end, and
`Channel::into_transport()` gives the stream back for them. The layer is
sans-IO: the caller carries the bytes and gives the time.

A record is a header of 24 bytes (big-endian: `version` u8 (1), `type`
u8, `flags` u16, `stream` u32, `counter` u64, `length` u32, `pad` u16,
`reserved` u16 (0)), a body of `length` bytes (the payload, then `pad`
zero bytes) and a tag of 16 bytes. The header is the associated data. The
nonce is the 4-byte prefix of the sender's direction, then the counter.
The format is the one of PodUtils/podnet#472.

| Rule | Value |
| --- | --- |
| The keys | from the exporter, with the suite's name and the direction in the context; the key of each epoch and the secret of the next come from the secret of the epoch |
| The counter | each direction from 0, never back; `Fault::Exhausted` at its end |
| The rekey | after `rekey_records` (2^31), `rekey_bytes` (1 GiB) or `rekey_age` (1 h); bit 0 of the flags (`PHASE`) is the parity of the epoch; the receiver keeps the key before and the key after |
| The types and the flags | the type `0xFF` (`RESUME`) and bit 0 of the flags are the layer's; the rest are the caller's |
| The padding | with `pad` on, to 0, 128, 512, 1024 or 2048 bytes, and above them to the next multiple of 2048; a body is at most 16 MiB |
| The replay window | 1024 counters including the highest. A counter at or below `highest - WINDOW` gives `Fault::Stale`; a repeat in it `Fault::Replayed`, counted (`replayed`) |
| RESUME | `Records::resume` after a lost carrier: sealed under the resume key of its direction, with its number as the counter; the body is the token of its number (32 bytes), the counter that the sender waits for next (u64), a fresh prefix (4 bytes) for its records after it, and its epoch (u64). It opens once (a number at or above the lowest not used), within `resume_window` (10 min) after the last record that opened. A late one, or the third that fails, ends the layer (`Fault::ResumeExpired`). |

`Records::open` gives `Opened::Record` or `Opened::Resume { next }`: the
peer did not get this end's records from `next` on, and the caller sends
their payloads again in new records. A record that fails leaves the layer
as it was; the caller drops it or ends the link. A record sealed before a
RESUME that comes after it does not open. Compression (podnet's) runs
before the seal, and sets a flag of the caller.

### The suite check

`record::check_suites(initiator, responder)` compares two offers before a
`Records` exists: it gives the shared `Suite`, or `Error::NoSuite`. That
error is the class `Config` of its `pod_core::Failure`, whose exit code is
78 (KEY-3). An end calls it with the two offers and sends no record when it
fails.

## The envelope

The destination is not in the request path. Before any application byte,
the far end's host, port and service name are encoded, padded to one
bucket and sealed under a key of the session:
`Destination::seal(&channel, host, port, service)` gives a `Sealed`, and
`Destination::open(&channel, blob)` gives the `Destination` back. The relay
sees one fixed-size opaque blob and its identifier, never the host or the
service name.

`Channel::bind(pair)` mixes the pair that the relay advertises (its relay id
and pair id, `Pair::named` for two names) into the exporter of the
handshake. Call it at both ends, after the handshake and before the records
are made. The pair is also in the associated data of the envelope, so an
envelope of another session, an envelope under another pair, and a byte that
changed on its way each fail with `EnvelopeError::NotForThisSession`. A
relay that advertises one pair to one end and another pair to the other end
splices nothing.

| Part | Value |
| --- | --- |
| The size | `SIZE` = 301 bytes, the same for each destination: `VERSION` (1) u8, `ID` 16 bytes, `NONCE` 12 bytes, `BODY` 256 bytes, the tag 16 bytes |
| The key | from the exporter, the label `pod-e2e destination` and the pair in the context; ChaCha20-Poly1305, as the envelope comes before the agreement on the suite of the records |
| The identifier | from the exporter, the label `pod-e2e destination id`, the pair and the padded body: 16 bytes, in the clear, so that the relay routes by it |
| The nonce | from the exporter, the label `pod-e2e destination nonce`, the pair and the padded body |
| The associated data | `VERSION`, the identifier, and the 32 bytes of the pair |
| The body | the host's length in one byte, the host, the port (big-endian u16), the service's length in one byte, the service, then zero bytes to `BODY` |

`Prelude` is the blob as a relay carries it: `Prelude::take` reads one whole
prelude, `Prelude::pass` writes it, and `Prelude::id` gives the identifier
to route by. It has no method that gives a `Destination`. Only
`Destination::open` opens it, and that call needs the channel. `Forwarder`
carries the prelude: `forward(from, to)` reads one whole prelude and writes
it to the far end, `route(prelude)` gives the identifier, and no call takes
a key.

## What each hop learns

The table is data: `Knowledge::table(client, pair, peer, destination,
service)` gives one row for each hop, `Knowledge::line` renders a row, and
`Knowledge::render(&rows)` renders the issue's table. The exact statement:

* The first hop learns the client's address, the relay pair and the volume.
* The relay learns the relay pair and the volume.
* The far hop learns the relay pair, the volume, the destination, the
  service name and the identity of its peer.
* No hop before the far one learns the destination or the service name.
* No hop learns the plaintext or a key.

| Hop | Client address | Relay pair | Volume | Destination | Service | Peer identity |
| --- | --- | --- | --- | --- | --- | --- |
| first hop | the client's address | the advertised pair | yes | - | - | - |
| relay | - | the advertised pair | yes | - | - | - |
| far hop | - | the advertised pair | yes | the destination | the service | the peer's key |

`Inspect` gives the exchange as one hop sees it, the data of `tunnel
--inspect`. `Inspect::relay(prelude, wire)` takes only the prelude and the
bytes that the relay carries, and gives the prelude's identifier, the
prelude's size and SHA-256, and the bytes' size and SHA-256. It takes no
key, and it holds no plaintext: neither its rendered fields nor its `Debug`
output contain a destination, a plaintext or a key.

## Events

A node's lines go to its `Node::events` (a `pod_core::Events`), one kind
for each step; the text is the line of podssh.

| Kind | Level | When |
| --- | --- | --- |
| `e2e.handshake` | warn | a session ended in the channel's handshake |
| `e2e.refused` | warn | the node refused an operator: a no of its person that stands, its admission (also a change of it before the target opened), a grant that failed, its person |
| `e2e.grant` | info | a grant let a key in, or the node set a grant aside |
| `e2e.target` | warn | the target refused the operator, or did not answer within `TARGET_WAIT` |
| `e2e.in` | info | an operator came in, and by what (the door, a grant, a yes of the person, its cover) |
| `e2e.ended` | warn | a session ended with an error after the handshake, or the door lets its key in no more |
| `e2e.no-net` | info | at the operator's end (`operator_told`): the node gave no document of the net |
| `e2e.wait` | info | at each end: a write of the carry took no byte for 20 s ([Waits](#waits)) |

## Waits

The carry says each of its waits that holds, once for each wait, with the
rule and the time of the layer's pump (`pod_session::pump::STALL_AFTER`,
20 s; `session.stall` and `Note::Stall` of `pod-session`). A write that
takes no byte for 20 s gives one event `e2e.wait`. Each byte taken ends
the wait, and the next write starts a new one, which gives its own line
only after a new 20 s. The waits and their words:

| Wait | The line |
| --- | --- |
| The write to the application (a node's target) | `the application took no byte of the channel for 20 s, while L bytes wait for it; the channel read R bytes from the layer, U of them not yet opened, and wrote W bytes to the application` |
| The write to the layer | `the layer took no byte of the channel for 20 s, while L bytes wait for it; the channel read R bytes from the application and wrote W bytes to the layer` |

`L` is the bytes of the message that the write did not give; `U` is
the bytes from the layer behind that message, which the channel did not
decrypt. A read of the layer or of the application can wait with no
fault (a quiet peer, a user who types nothing), so it gives no line. Each step of the
handshake and the agreement of the suites has its limit
(`HANDSHAKE_LIMIT`, `VERDICT_LIMIT`), and the records are sans-IO, so they
have no wait of the channel.

So, when the layer says that its application took no byte while bytes
wait for it, and that application is the channel: a line `e2e.wait` of
the write to the application says that the channel's reader stopped; no
such line says that the channel held for a cause of its own, or did not
run.

Where the lines go: at a node, to `Node::events`, each text after `the
session of KEY: `, KEY the operator's key; at the operator, to `told` of
`operator_told`; for a channel of the caller's own,
`Channel::with_events(events)` before the carry. With no events, the
carry says nothing. podssh shows the operator's `e2e.wait` at `-v`, as
it shows `Note::Stall` of the layer.

## Features

No optional feature is on by default.

`fuzzing`: the readers of the frames, the verdict, the net's part and the
proof are public for the fuzz targets of `fuzz/` (`e2e_frame`,
`e2e_proof`), and so are the records of the two ends of an exporter of
fixed keys (`e2e_record`). No consumer turns it on.

## Settings

The crate reads no variable of the environment and keeps no process
state, but the task-local values of a session (the hold of a channel's
task, the mark of a granted target, the taker of an operator's tokens).

| Value | Where |
| --- | --- |
| The node's key, who can come in, the check of a grant or a bearer | `Node::identity`, `Node::admit`, `Node::redeem` |
| The word that the answers of the admission changed | `Node::door`: `Door::changed`, one door for each process |
| Whether an open session of a credential stays | `Node::vouched`; with none, by its issuer |
| Where a node's lines go | `Node::events` |
| Where the lines of the carry's waits go | `Node::events`; the operator: `told` of `operator_told`; a channel of the caller's own: `Channel::with_events` |
| The node's person: who answers, and the times | `Node::gate`: `Gate::new(asker)` or `Gate::with_times(asker, Times)` |
| The net's documents | `Node::docs`; the operator: the argument `docs` of `operator_told` and of `initiate_with` (`respond_with` for a node of the caller's own) |
| The most bytes of the application in one message that an end seals | `Node::chunk` (`MAX_DATA` by default; `pod_session::SLOW_CHUNK` on a slow link), which `serve_asked` and `hold::resume` apply, so a handover keeps it; the operator: `Operator::chunked`; a channel of the caller's own: `Channel::chunked`; `pod_relay::blocking` takes `OperatorLimits::chunk` |
| The holds of a node's channels for a handover | `Node::holds` (one `Holds` for each node, which its roads share); `Holds::holding(task)` where the channel's task starts; `Holds::move_out` to `Keeper::hand_over_with` of `pod-session`; `Holds::take_with(taker)` for a target of another crate (`pod_relay::reverse::tcp::socket` for a `Prefixed<pod_proxy::Stream>`); a tokio `TcpStream`, plain or `Prefixed`, moves with no taker |
| The tokens of one leg | `Node::leases`: `Leases::attach(frames)` with the node's socket to its role |
| The operator's taker of the tokens | `legs::during(session)` around the session |
| The records: padding, the rekey, the resume | `record::Settings` (`Settings::DEFAULT`), to `Exporter::records` |

The limits are constants: `HANDSHAKE_LIMIT` (30 s for each step),
`VERDICT_LIMIT` (130 s: a step and the question of a person),
`TARGET_WAIT` (20 s), `HOLD_LIMIT` (10 s), `MAX_GRANT` (8 KiB),
`Times::DEFAULT` (a question of 100 s, a cover of 120 s, a no that
stands 15 s).

## Parity

Against podssh `crates/podssh-relay` at `74760e8`:

| Capability of podssh | Here |
| --- | --- |
| `e2e/mod.rs`, `ask.rs`, `frame.rs`, `handshake.rs`, `channel.rs`, `channel/carry.rs` | [x] the root, `Ask`, the handshake, `Channel` |
| `e2e/ends.rs`: the node's `say` | [x] `Node::events`, the events `e2e.*` |
| `e2e/net.rs`: `install`, `installed` (a process global) | [x] `Node::docs`, and the argument `docs` of the operator |
| `e2e/hold/`: the registry of the holds (a process global), `impl Movable for DuplexStream` | [x] `hold::Holds` in `Node::holds`; `Holds::holding`, `Holds::move_out` |
| `e2e/legs.rs`, `legs_tests.rs`, `person.rs`, `person_tests.rs`, `hold/state.rs`, `hold/resume.rs` | [x] |
| `tests/e2e.rs`, `e2e_faults.rs`, `e2e_net.rs`, `e2e_harness/`, `routes.rs`, `person.rs` | [x] the same names |
| `tests/session_handover.rs`: the channel across a handover | [x] the same name |
| `tests/e2e_layered.rs` | in `pod-relay`: it runs `reverse::{Layered, E2e, Handler}` |
| the plants of `e2e/` (`t226-route-unmarked`, `t429-net-gossip`, `t615-seed-unread`, `t615-window-unmoved`, six of `t638`, `t643-no-net-unsaid`, `t668-nonce-reset`) | [x] `scripts/plants/e2e-*`; the three whose tests stay in podssh (`grant.rs`, `relay_serve_once.rs`) run `tests/door.rs` here |

Differences, with the choice:

* `initiate` and `respond` take no document of the net (podssh: the
  documents that the process installed); `initiate_with` and
  `respond_with` take the caller's.
* `operator_told` takes `docs`, and `told` hears an event
  (`e2e.no-net`), not a line. `told` is `FnMut`: it also hears each wait
  of the carry (`e2e.wait`).
* The words name no binary and no flag of a consumer: `NO_EXIT` has no
  `(podssh node --exit)`; `NO_NET` says "of an older release";
  `Error::NotChannel` says "an end with the channel off" (podssh:
  `--no-e2e`); a proof that an end cannot read is "not one that this end
  reads". `Error::NotChannel` keeps "podssh's end-to-end channel": it is
  the name of the protocol, as `MAGIC` is.
* The wire keeps `podssh-e2e/1` (the magic and the prologue),
  `podssh-net/1` (the offer of the net) and the label of a token of one
  leg: they name the protocol, so that the ends of each consumer speak to
  each other (call C47 for `pod-session`).
* `Error::Io` gives its `io::Error` as its source, so that
  `Failure::io_cause` finds it.

## Adoption map

### podssh

| Old | New |
| --- | --- |
| `podssh-relay/src/e2e/` | `src/e2e/mod.rs`: `pub use pod_e2e::*` and `pod_core::{Event, Events, NoEvents}`; `events(say)` (a node's events as podssh's lines) and `say(&node)` (podssh's own lines of a node through its events); `src/e2e/net.rs` (podssh's process documents: `install`, `installed`, and `process()`, a `Docs` that reads them at each call); `src/e2e/hold.rs` (podssh's process `Holds`: `holds()`, `holding(task)`, and podssh's `Movable` of the pipe, `holds().move_out`) |
| each `ends::Node { .., say, .. }` | `events: e2e::events(say)`, `docs: e2e::net::process()`, `holds: e2e::hold::holds()` |
| `Redemption::grant(..)` and `Redemption::bearer(..)` with a line | give the `grant::Redeemed` or the `grant::bearer::Verified` itself, not its text: `pod-relay` makes the `Issued` of each |
| each `ends::Node { .. }` of one process | `door: e2e::door()`, one process `Arc<ends::Door>` for all roads, beside `e2e::hold::holds()` |
| the watch of the net's list for the open sessions (PodUtils/podssh@T-1319: `net/live.rs`, its `Seat` in `channel.rs`) | keep the watch of the list's file; when a new list passed its check, call `e2e::door().changed()`. The session, its end and its line are the crate's |
| `(channel.say)(line)`, `channel.say.clone()` of a node | `e2e::say(&channel)` |
| `ends::operator_told(app, identity, check, route, grant, tell)` | `.., grant, e2e::net::installed(), tell)`, with `tell` of an `Event`; `tell` is `FnMut` and hears `e2e.no-net` once and each `e2e.wait`, so a `oneshot` sender does not fit: show each at `-v` |
| `ends::operator(..)` of the blocking facade | `ends::operator_told(.., None, None, e2e::net::installed(), \|_\| {})` |
| `Node::open_to_all(key, Arc::new(\|line\| ..))` | `Node::open_to_all(key, e2e::events(Arc::new(\|line\| ..)))`, or `Arc::new(e2e::NoEvents)` |
| `e2e::hold::holding(task)`, `hold::resume(..)`, `keeper.hand_over()` | the same calls of the glue |
| `e2e/legs_tests.rs`'s `crate::cache::valid_token` | the test here holds the rule |
| the tests `e2e.rs`, `e2e_faults.rs`, `e2e_net.rs`, `routes.rs`, `person.rs`, `session_handover.rs` | `tests/` here; podssh keeps `e2e_harness/` for `grant.rs`, `quick_exit.rs` and `e2e_layered.rs` |
| the thirteen plants of `e2e/` | `scripts/plants/e2e-*` here |
| the citations of the record of the removed files | `PodUtils/podssh:PATH`; the other documents name `PodUtils/podcrates:crates/pod-e2e/...` |
| `snow` in `podssh-relay/Cargo.toml` and in the workspace | `pod-e2e` (tag `v0.22.0`) |

`adoption/podssh/pod-e2e.patch` (at podssh `74760e8`) is the hand-off.

### podnet

podnet has no end-to-end channel now. No file of podnet is replaced, and
no file of podnet is frozen. The take adds `pod-e2e` above `pod-session`
on its relay road: a `Node` with podnet's key of `pod-identity`, its
events to podnet's lines, and the operator's end of `ends::operator`.

The record layer of podnet's link (PodUtils/podnet@T-298,
PodUtils/podnet@T-300, PodUtils/podnet@T-301) is `record` here: the
handshake between the two ends of the link, `Channel::agree` with the
suites of podnet's settings, `Exporter::records`, then the records over
the carrier. A suite that does not match is `Error::NoSuite` (exit 78);
`Fault::ResumeExpired` is podnet's `ResumeExpired` (exit 69). The
compression (PodUtils/podnet@T-299) runs before `Records::seal` and sets a
bit of the flags above bit 0.

## Tests

`cargo test -p pod-e2e`: the unit tests of each module (the words of a
proof, the frames, the verdict and its seed, the state of a handover and
the transport from its keys, the tokens of one leg, the net's part of a
proof, the gate of a person and the waits of the carry (`channel::stall`)
on tokio's paused clock, the classes of the
failures); and over duplex pipes and a stand-in relay that changes, drops,
repeats, moves and cuts frames: the cacophony vector of the pattern, no
plain text at the relay, each fault of a relay an end of the session, the
half-close, a peer with no channel, a replayed proof, the net's
documents, a node's routes and an exit's target, a node's person, a grant
at the door, the operator's seed of its tokens, and a session across a
handover with a TCP target on the loopback; the early data and what comes in
the place of the first message (`tests/early.rs`: the bound, no byte at a
target before the verdict or after a refusal, garbage, a replay); the door of
an open session
(`tests/live_door.rs`, `tests/live_door_handover.rs`, and in `pod-relay`
`tests/live_door.rs`); the exporter (the same key
at both ends, another for another label, another hash or other keys) and
the records (`tests/record.rs` and `record::tests`: each suite, a changed
byte, a repeat and a stale counter, a rekey by count, by bytes and by age,
the buckets, a RESUME used once, three failures and a late one, the epoch
of a RESUME, the agreement of the suites, a document of the net before
them); the envelope (`tests/envelope.rs` and `envelope::tests`: one size,
the far end opens it, another session or another pair is `NotForThisSession`,
an unbound channel has none, a forwarder carries it, the relay's view holds
no destination and no plaintext, and `check_suites` is the class `Config`
with exit 78); the hop-knowledge table (`tests/knowledge.rs`); and the rekey
ceilings of KEY-4 with a small ceiling that crosses. The plants are
`scripts/plants/e2e-*` (group `e2e`). The fuzz targets `e2e_frame`,
`e2e_proof`, `e2e_handover` and `e2e_record` read the frames, the verdict,
the net's part of a proof, a proof, the state of a handover, and the
records that a peer sends (T-510).

## Sources

`SOURCES` lists each imported file with its blob.
