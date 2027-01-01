# pod-session

The resumable layer of podssh for the crates of podcrates and their
binaries: a byte stream between two ends that outlives its link to a relay.
Each side numbers the bytes that it sends with 64-bit offsets from 0; the
first link sets the session's id and a 256-bit secret (X25519, HKDF-SHA-256);
after a loss the client proves the secret (HMAC-SHA-256) on a new link
through any road, and each side sends again from the other's received
offset. The layer has a replay buffer, a heartbeat, the move to a new link
before the limits of a relay, a spare link beside a link that went silent,
the end of one direction, a session that ends with its link, the far end's
sessions with their budget, and the handover of a far end's sessions to the
binary that takes its place. With it: UDP in a byte stream, the link over a
WebSocket of `pod-ws`, and the rule that reads a peer's JSON answer.

The source is podssh's `crates/podssh-relay`: `src/session/` (with
`handover/`), `src/udp/`, `src/answer.rs` and `src/transit/link.rs`, at
`c5636c9`. See [the session wire format](../../docs/wire.md) for the
records and the handshake.

## Run a client

Use a Tokio runtime with I/O and time enabled. Here the same TCP
listener serves each link. The application supplies a duplex stream.
Protect its contents separately. The layer does not encrypt them.

```no_run
use pod_session::{Ask, OsEntropy, Settings, client, resume};
use std::net::SocketAddr;
use tokio::{io::DuplexStream, net::TcpStream};

async fn connect(
    peer: SocketAddr, app: DuplexStream,
) -> Result<client::Outcome, Box<dyn std::error::Error>> {
    let link = TcpStream::connect(peer).await?;
    let settings = Settings { require_layer: true, ..Settings::default() };
    let client = client::start(link, Ask::New, settings, &mut OsEntropy).await?;
    let reconnect = move |_: &pod_session::Ended| async move {
        match TcpStream::connect(peer).await {
            Ok(link) => resume::Next::Link(link),
            Err(e) => resume::Next::Retry(e.to_string()),
        }
    };
    Ok(resume::run(client, app, reconnect, |_| {}, &mut OsEntropy).await)
}
```

Return `Next::Stop` for a permanent refusal. The driver performs the
resume handshake. Give it the new link before you read any bytes.
Check `Outcome::Layer(ended)` for `ended.end`. `End::GaveUp` carries
the cause of a failed resume. With the default `require_layer: false`,
also handle `Outcome::Plain`. Its optional error is a copy failure.
`Client::run` alone serves only the initial link.

On the server, keep one `keep::Keeper` across connections. Run
`far::serve` for each accepted link with that keeper and the same
budget. The opener supplies a target for a new session only.
Start `keep::sweep(&keeper, &started)` in the runtime. Use an
`Arc<Keeper<_>>` and an `AtomicBool` set to false for each keeper.
If you manage expiry yourself, call `keeper.expire().await` periodically.

## API

| Module | What |
| --- | --- |
| (root) | `Settings` (what one end offers and keeps), `FEATURES`, `KEEP`, `SHELL_FEATURES`; re-exports of the main types of the modules below |
| `Settings` | `features`, `replay_capacity`, `window`, `pair_window`, `paced`, `road`, `resume_deadline`, `client_deadline`, `wall_clock`, `chunk`, `move_bytes`, `move_age`, `spare_links`, `resumes`, `half_close`, `ping_every`, `dead_after` (the heartbeat of each link: 10 s and 30 s by default), `heartbeat`, `require_layer` (a client that needs the layer: a far end with no layer is `ClientError::NoLayer(Found)`, of the class `Protocol`); `quiet()`, `names()`, `beat()`, `for_profile(&Profile)` (module `profile`: the chunk, the heartbeat and the resume deadline under a `pod_core::Profile`; `SMALLEST_CHUNK`, `DATA_HEAD`), `on_the_pair()`, `with_pair_window(window)` (a client's window and a buffer as large), `has_own_window()`, `follows_path()`, `off_the_pair()`, `link(&Established)`, `under_cap(cap)` (a failure of the class `Usage` when `move_bytes` is above `resume::move_under` of the relay's cap) |
| `record`, `decode` | the records (`Record`, `Hello`, `Opening`, `Acceptance`, `Role`, `RefuseCode`), `Record::encode`, `Decoder` (whole records out of the bytes of a link), `decode_body`, the limits (`HEADER`, `MAX_BODY`, `MAX_DATA`, `MAX_REASON`, `MAGIC`, `VERSION`) |
| `offset`, `replay` | `Inbound`, `Outbound`; `Replay`, `capacity(value)`, `DEFAULT_CAPACITY`, `MAX_CAPACITY`, `PAIR_WINDOW`, `PAIR_WINDOW_MAX`, `pair_window(queue)` (the window at a relay that publishes how much it holds for a slow receiver), `NotKept` |
| `pace` | `Pace` (the bytes in flight of one link as its path takes them, sans-IO: `new(most)`, `window`, `base`, `sending`, `acknowledged`, `restart`, `moved(most)`), `START`, `FLOOR`, `ROOM_LEAST`, `ROOM_MOST`, `CHECK_EVERY`, `SLOW_ROUNDS`, `FORGET` |
| `secret` | `SessionId`, `Nonce`, `Proof`, `Secret`, `derive`, `prove`, `verify`; `Entropy`, `OsEntropy`, `NoRandom` of `pod-core` |
| `handshake` | `ClientHandshake`, `FarHandshake`, `Established`, `Ask`, `Step`, `HandshakeError` (sans-IO) |
| `link` | `Link` (a session past its handshake, record by record), `Event`, `LinkError`, `LinkParts` |
| `client`, `far` | the two ends over tokio streams: `client::start`, `client::start_early` (with the first bytes of the session; module `early`), `Client`, `Found`, `ClientError` (`NoLayer(Found)` with `Settings::require_layer`), `Outcome`, `Rewound` (`Rewound::new(first, link)`: the link with bytes that a router read given back first); `client::greeted` and `Greeted::unheard()` (`client::Unheard::Closed`, a read of 0 bytes before the first byte, of the class `Unavailable`; `Unheard::Silent`, no byte within `FIRST_BYTE_WAIT`, of the class `Timeout`); `far::accept`, `accept_with_room`, `serve`, `serve_admitted`, `serve_admitted_by` (the link named for the line of a resume), `Accepted` (`by(name)`, `link_name`), `FarError` |
| `early` | the first bytes of a session, which go with its `OPEN`: `EARLY_DATA` (16 KiB), `Early` (`new(app)`, `beside(dial)`, `held`, `first(&settings)`, `went(n)`: an application that is read while the dial runs), `ssh_line` ([The first bytes](#the-first-bytes)) |
| `pump` | one link of a session: `run`, `Carry`, `Watch` (`settled(&Settings)`, `beating(Beat)`, `paced(bool)`, `over(road)`, `window_now()`), `Beat` (`ping_every`, `dead_after`, `spare_quiet`), `End`, `Ended`, `PING_EVERY`, `DEAD_AFTER`, `PING_ANSWER` (the defaults of `Beat`) (a link whose far end answers no `PING` for 30 s while the session does not move is lost, also while the far end's own records come: PodUtils/podssh#283, ask 4) |
| `resume`, `beside`, `race` | the client's session across links (`resume::run`, `Next`, `Note`, `RESUME_DEADLINE`, `MOVE_BYTES`, `MOVE_AGE`; `after_mark(window)` and `move_under(cap, window)`: the bytes of the old leg of a move, below); the spare link (`spare_after`, `SpareWait`, `Position`, `SPARE_AFTER`, `SPARE_SOONEST`, `SPARE_QUIET`, `SPARE_EVERY`); the race of roads to one far end (`race`, `in_turn`, `each_timed`): a far end that closes the link before its first byte is "the far end closed the link before it said anything", and one that keeps silent for `client::FIRST_BYTE_WAIT` is "the far end said nothing within 30 s" |
| `keep`, `budget`, `sessions` | `Keeper` (the far end's sessions across links: `new`, `with_tell`, `census`, `reserve`, `admit`, `lent`, `next_road`, `run_new`, `run_resumed`, `end` (a session ends by the word of the caller, no resume takes it from the call on, and each hears the `CLOSE`), `hand_over`, `hand_over_with`, `take_over`), `keep::Place` (the place of a session in the budget), `keep::RESUME` (the kind of the line of each resume); `Census`, `Told`, `Tell`, `refusal`, `filling`, `holders` |
| `deadline`, `hearing`, `round_trip`, `once`, `half_close` | the deadline of each end, what the client heard, the round trip of a link, `once.v1`, `end.v1` |
| `pipe` | `pair(limit)`, `Pipe`: a bounded two-way pipe in memory between session layers; an empty direction releases its storage after a rest |
| `probe` | `Probe` (`greet`, `echo`, `upload`, `download`), `FEATURE` (`probe.v1`), `ECHOES`, `LAST_WITHOUT_DATA`, `MAX_BYTES`: a check of a link before OPEN (`docs/wire.md`, section 5); `far::accept` answers it |
| `door` | `Door` (`new`, `changed`, `changes`), `Changes` (`next`, `came`): the word that the answers of a node's admission changed; the nodes and the roads of a process share one |
| `handover` | `LayerState::{encode, decode}`, `Handed`, `Moved`, `Movable` (for `tokio::net::TcpStream`), `Moving`, `scope`, `current` |
| `shell` | `Record` (`new`, `allow_env`, `push_replay`, `check`, `encode`, `decode`), `Exit`, `Store` (`open`, `save`, `load`, `remove`, `list`, `adopt`), `Adopted`, `Restored`, `Refused`, `VERSION`, the bounds (`MAX_NAME`, `MAX_PATH`, `MAX_SOCKET`, `MAX_ENV`, `MAX_VAR_NAME`, `MAX_VAR_VALUE`, `MAX_REPLAY`, `MAX_RECORDS`, `MAX_FILE`) |
| `udp` | `codec` (`framed`, `encode`, `Decoder`, `Frames`, `MAX_DATAGRAM`), `flow` (`connect`, `probe`, `carry`, `NoFlow`, `FlowEnd`, `IDLE`) |
| `held` | `Held` (`settings()`, `jitter`, `first_wait`), `run(&Held, dial, app, note) -> HeldEnd` (`exit_code`), `jitter`, `PING_EVERY`, `DEAD_AFTER`, `JITTER`; `upgrade::Upgrade` (`file`, `command`, `headers`), `ws::WsDial` (`link`), `frames` (`frame`, `Unframer`, `Frames::serve`, `Left`, `MAX_FRAME`): the held link to a server that is not a relay (T-110) |
| `ws_link` | `Link::start(RelaySession, first)`, `Link::start_by(.., who)`: a byte stream over a WebSocket session of `pod-ws` |
| `answer` | `says_true`, `offers`, `kept`, `hint`, `dialect` |

A session protocol error converts to a `pod_core::Failure` of the stage `Session` with a
class: a busy far end is `TempFail`, a bad proof `Refused`, a forgotten
session `Unavailable`, a wrong version or role `Unsupported`, bytes that are
not records `Protocol`, a wait at its limit `Timeout`. `NoFlow` keeps the
failure of the resolver, and a host that refuses UDP is `Policy` at the stage
`Host`.

## The first bytes

A client that has the first bytes of its application gives them to
`client::start_early`. They go behind the `OPEN`, in one write, so the answer
to them comes with the `ACCEPT`: a round trip sooner. The client keeps them in
its replay buffer, and a resume sends them again where they were lost. A far
end that refuses the session drops them.

Give the application to the session after that without those bytes:

1. `Early::new(app)`, and `Early::beside(dial)` reads the application while
   the dial runs.
2. `client::start_early(link, settings, entropy, first)`, with `first` from
   the front of `Early::held`.
3. `Early::went(first.len())` when the start succeeded.

Rules for `first`:

* The layer does not prove its `DATA`. The relay can send the bytes that it
  saw again, in a session of its own, with this order and with the one before.
* A start that failed can have given them to the far end. A caller that starts
  again sends them twice. So it gives only bytes that do no harm twice: the
  first message of the channel above the layer (`pod-e2e`), or the first line
  of SSH (`early::ssh_line`), and never the start of another protocol.
* A caller that starts one time can give all that it holds and that its replay
  buffer keeps: `Early::first`.

## A preferred road

A caller that races roads of its own gives `resume::run_with_offers` its
`Roads`: a bounded receiver of offers, and the settings of a link on the
road that carries the session. `pod-ways` does it for its users. Send each
probe in order. Use `Offer::preferred` for a road that the caller ranks
above the current one. Use `Offer::answered` for a road of the same rank,
with the times of two fresh dials up to the greeting, made at the same
time. Do not give the round trip of the link that carries the session: it
holds the queue of the session's own bytes. The faster road must save 20
percent and 20 ms. Use `Offer::missed` for a failed dial. Use one road
number per road. Two consecutive links from the same road must greet. The
first probe closes without opening a session. The second uses the existing
session id and offsets. Both ends must support `better.v1` on the candidate
link.

The current link carries the session while the new one proves itself, for
at most 5 s. The client discards offers made within 60 s after each
voluntary attempt. A link loss can trigger a resume at once. With `Roads`,
`connect` bounds its own attempts, and the driver adds the deadline of the
session alone. With `resume::run`, the first byte has 6 s on the first try
after a loss, 12 s on the second, and 24 s thereafter, including dial time.
The rest of the handshake has up to 30 s within the session deadline.
The pause between tries varies randomly up to 5 s.

## Session byte limits

At `GiveUp::ByteLimit`, `Ended::sent` counts the bytes the session read
from the application. It excludes bytes still in the application pipe.
Replay does not increase the count. `delivered` counts bytes the session
wrote to the local application. `peer_delivered` gives the final count
from the other application side. For `Some(n)`, the peer did not deliver
`sent - n` bytes. For `None`, final delivery is unknown. A missing or
invalid final ACK gives `None`. A count of zero is `Some(0)`.

## The record of a shell session

A reboot ends each process, so no session of a live shell survives it.
`shell::Record` keeps what starts the shell again: the name, the working
directory, the allowed variables of the environment, the rows and columns of
the pty, the last [`MAX_REPLAY`](src/shell.rs) (256 KiB) bytes that the shell
wrote, the last exit status, and the path of the agent socket. The record
restores this, and no more:

* The caller starts a new shell in the working directory (`Restored::cwd_found`
  says whether it is still there), with the variables and the size.
* The caller shows the replay to the next client: the old screen.
* The caller makes the agent socket again at the path. The agent process and
  the keys in it are the caller's: the record holds the path only.
* The old process, its memory and its jobs do not come back.

The caller chooses the variables with `Record::allow_env` and the time of
each write: `Store::save` after a change of the directory, the size or the
exit, and at a bound of time for the replay. `Store::save` uses
`pod_core::files::replace_private`: the file is private (mode 0600) and
durable, and a reader sees the old file or the new one, whole.

`Store::open` makes the private directory and takes an exclusive lock on it
that ends with the process, so a reboot leaves no stale lock; a second holder
gets `Refused::Locked`. At its start, `serve` or `node` calls
`Store::adopt`: each record that reads is a `Restored`, and each refused file
is one line in `Adopted::refused`, with no effect on the others. A file of
another `VERSION`, a file that is cut short or damaged, a field past its
bound, a file of another user or open to others, and a file whose name is not
the record's name are refused. Each of the 256 records at most is read; each
field has a bound.

The file is JSON with `version` first; the replay is hexadecimal.

## The old leg of a move

The client moves the session when a leg carried `move_bytes`, both ways.
The leg then holds until the new leg greets, and it still carries bytes.
`resume::after_mark(window)` gives the most bytes past `move_bytes - 1`, and
`resume::move_under(cap, window)` gives the largest `move_bytes` whose old
leg stays under a relay's cap (`None` when no move fits).

| Part of the bound | Bytes |
| --- | --- |
| The far end's `DATA` in flight | The window includes record headers. Allow at least one full record for a resend. |
| One record that the local writer took before the hold | 64 KiB and 5 bytes |
| The far end's acknowledgements | 13 bytes for each full `link::ack_every(Some(window))` interval and 13 more |
| The handshake | 1296 |
| Small records during a hold of 100 s and a final `CLOSE` | 8 KiB and 1029 |

With the pair window of 768 KiB, the bound after the mark is 862659
bytes. The default move at 48 MiB fits under a cap of 64 MiB.
Under a cap of 1 MiB, the largest move is 185917 bytes. Under a cap
of 768 KiB, no move fits with that window. Use a smaller window.
Check the result with `Settings::under_cap`. A zero `move_bytes`
disables moves for bytes. Account separately for any headers the
carrier adds to the records.

## Features

None.

## Settings

The crate reads no variable of the environment and keeps no process
state, except the task-local id of `handover::scope`.

| Value | Where |
| --- | --- |
| The features, the replay buffer, the window and whether it follows the path, the deadlines, the move, the spare link, `--no-resume`, the end of one direction | `Settings` |
| The limits of the relay: the window of the pair's road (1 MiB held for a slow receiver), the bytes (a cap of 64 MiB where the relay is not known) and the age (12 h) of a session | `Settings::pair_window`, `move_bytes`, `move_age`; `Settings::under_cap(cap)` checks `move_bytes` |
| The value of the replay buffer of the consumer (podssh's `PODSSH_REPLAY_BUFFER`) | `replay::capacity(Option<&str>)` |
| Where the budget's lines go, and the words of what changes the budget | `Keeper::with_tell(Tell::new(events, change))`: the events `session.budget.refused` and `session.budget.filling` |
| Where the line of each resume goes | the same sink: the event `session.resume` (level `Info`), below |
| The resolver of a UDP flow | `udp::flow::connect(&dyn Resolve, ..)`, `probe(&dyn Resolve, ..)` |
| The move of a target at a handover | `Movable` for a TCP stream, or `Keeper::hand_over_with(move_out)` |
| The random bytes | an `Entropy` to each handshake |

## The window and the memory

On the pair's road a relay holds the bytes of a slow receiver, and ends the
link past its bound. So each end keeps a window of bytes with no
acknowledgement. The window is of the sender alone: the two ends of a session
can have different ones, and no record names it.

| What the relay publishes as `limits.reverse_queue_bytes` | `replay::pair_window` |
| --- | --- |
| Nothing, or 1 MiB | 768 KiB |
| 4 MiB | 3 MiB |
| 8 MiB or more | 6 MiB (`PAIR_WINDOW_MAX`) |

A window needs a replay buffer as large. A client carries one session, and
`Settings::with_pair_window` gives it the buffer. A far end charges each
session 4 MiB of its budget. It lends what the budget has left to the
sessions with a larger window (`Keeper::lent`), and takes a loan back when a
new session needs the bytes. With the budget of 64 MiB of a node:

| Sessions | Buffers of 6 MiB | Buffers of 4 MiB | In all |
| --- | --- | --- | --- |
| 1 | 1 | 0 | 6 MiB |
| 10 | 10 | 0 | 60 MiB |
| 12 | 8 | 4 | 64 MiB |
| 16 | 0 | 16 | 64 MiB |

## The window follows the path

The window of the road is the most. Where it is larger than 768 KiB, the bytes
in flight follow the path under it (`pace`), as the rest would only wait before
the slowest part of the path. The rule is of the sender alone, so the far end
can be one of before.

* The window is `rate * (base + room) + lump`: the larger rate of the last two
  rounds, the smallest round trip, a queue of half of that round trip from
  40 ms to 75 ms, and what a far end can hold back (64 KiB, or 200 ms of the
  rate). It is 64 KiB at least.
* A link starts at 768 KiB, and stays there until that window came back with no
  queue. Then it doubles, and each acknowledged byte makes room for two, so it
  doubles in each round trip. After the first sign of a queue it doubles only for
  a round that filled it with no queue.
* One `PING` for each round trip measures, once the bytes in flight, with the
  next record, reach 64 KiB, or half the window where that is less. A stream of
  small messages asks nothing and never grows. An answer that is late, or that
  never comes, stops no stream.
* When no round trip near the smallest one came for 5 s, or a queue stays for 4
  rounds, the queue runs empty for one round, and the smallest one is measured
  again. Two such measures in a row make it larger.
* A new link, a host that slept, and 10 s with no byte measure from the start.
  A move over the same relay does not: the new link keeps the smallest round
  trip and the rate, and starts with three quarters of the window. The client's
  caller says so with `resume::Next::SameRelay`, and a far end gives its relay a
  number (`Settings::road`).

Set `Settings::paced` to false to allow the whole window in flight. A
window of the caller's own, the 768 KiB of a relay that publishes nothing, and
the other roads follow nothing.

`tests/session_pace.rs` prints this table and asserts it with margins. Each cell
has the rate, and the delay of a small message in the same stream, one way: the
one that 95 of 100 messages stay under. The numbers are of a simulation.

| Path | 768 KiB | 6 MiB | The rule |
| --- | --- | --- | --- |
| 10 Mbit/s, 40 ms | 1.25 MB/s, 632 ms | 1.25 MB/s, 5036 ms | 1.24 MB/s, 136 ms |
| 100 Mbit/s, 150 ms | 4.9 MB/s, 145 ms | 12.5 MB/s, 430 ms | 12.3 MB/s, 157 ms |
| 1 Gbit/s, 150 ms | 5.0 MB/s, 205 ms | 41.7 MB/s, 148 ms | 41.7 MB/s, 126 ms |
| 10 Mbit/s, 290 ms | 1.25 MB/s, 507 ms | 1.25 MB/s, 4911 ms | 1.19 MB/s, 300 ms |
| 100 Mbit/s, 290 ms | 2.6 MB/s, 341 ms | 12.5 MB/s, 360 ms | 12.1 MB/s, 227 ms |
| 100, now 10 Mbit/s, 150 ms | 1.25 MB/s, 577 ms | 1.25 MB/s, 4981 ms | 1.21 MB/s, 271 ms |
| 10, now 100 Mbit/s, 150 ms | 4.9 MB/s, 120 ms | 12.5 MB/s, 430 ms | 12.3 MB/s, 157 ms |
| 100 Mbit/s, 40 ms, now 190 ms | 3.9 MB/s, 155 ms | 12.5 MB/s, 410 ms | 12.2 MB/s, 177 ms |
| 100 Mbit/s, 150 ms, 2 % lost | 4.1 MB/s, 223 ms | 12.5 MB/s, 559 ms | 10.7 MB/s, 412 ms |

Measured on one machine with 5 CPUs over the loopback, with 75 ms each way
(`crates/pod-relay-serve/tests/reverse_rate.rs`), the delay after the first
second of the copy:

| Path | 768 KiB | 6 MiB | The rule |
| --- | --- | --- | --- |
| 10 Mbit/s | 1.3 MB/s, 596 ms | 1.2 MB/s, over 4 s | 1.2 MB/s, 323 ms |
| 100 Mbit/s | 4.7 MB/s, 131 ms | 12.5 MB/s, 434 ms | 12.5 MB/s, 167 ms |
| No limit, one stream | 4.6 MB/s | 38.7 MB/s | 38.7 MB/s |
| No limit, four streams | 18.8 MB/s | 158.0 MB/s | 151.2 MB/s |

It is not measured between two machines over a real relay.

What remains:

* The bytes of a stream are in order, so nothing overtakes. A key press behind a
  copy takes one way of the path, the queue of 40 ms to 75 ms, and up to 64 KiB
  at the speed of the path: 52 ms at 10 Mbit/s, and 524 ms at 1 Mbit/s. With a
  loss it waits for the lost bytes too.
* In the first second of a copy a key press waits longer. On 10 Mbit/s it waits
  for the first 768 KiB, about 0.6 s, as with the fixed window. On 100 Mbit/s the
  window doubles one time too much before the first sign of a queue: 95 of 100
  messages took 374 ms at most over the whole run.
* When a path becomes slower, the bytes that are in flight then go first: 2 s
  from 100 to 10 Mbit/s at 150 ms. When its round trip becomes longer by more
  than the queue, the stream is slow for some seconds, until two measures show
  it.
* A move holds the stream while the new link opens. With two moves in 4 s, a
  stream carried 27 MB/s to 33 MB/s, and 38 MB/s with none.
* Streams that share a path can share it unevenly. Each one gets a fifth of its
  fair part at least in the tests; the least in the model is 0.31, with four on
  10 Mbit/s. Each one adds its own queue: with four on 100 Mbit/s, a small
  message waits 338 ms to 488 ms in the model, and 279 ms with 768 KiB for each.
* A program that can use a stream of its own for its keys does so. That stream
  does not wait behind the lost bytes of the copy, nor behind those that a slow
  target did not take.

## The place of a session in the budget

`far::serve`, `serve_admitted` and `serve_admitted_by` give a new session its
place under one lock with the count, before they dial its target. The place
goes back when the dial fails, when it takes more than `far::TARGET_LIMIT`, and
when the caller drops the future. A caller of `accept_with_room` takes the place
itself: `far::Room` gets the id of the session, `Keeper::reserve` gives the
`keep::Place`, and the caller holds it across `Keeper::run_new`.

* `Keeper::census` counts the place of a session whose target is dialed now, as
  one that a link carries (`Census::live`). So does the count in the refusal of
  the budget.
* `Keeper::kept`, which a status shows, does not count it: that session has no
  target. `kept` can thus be less than the count of a refusal.
* A session whose client is let in later takes its place when
  `Keeper::admit` lets the client in.
* A resume asks for no place: its session has one, also while its target is
  dialed. A session that a handover brings takes its place with no check of the
  budget.

## The line of each resume

The far end sends one event of the kind `session.resume` (`keep::RESUME`,
level `Info`) to the sink of `Keeper::with_tell` at each resume that
`Keeper::run_resumed` runs (PodUtils/podssh#283). A resume that takes its
session says:

```text
session 0187db18: resume 2 on relay session ID: the client has 1441792 bytes of this side, and this side sends 622592 bytes again; this side has 1671168 bytes of the client (1671168 in its ACCEPT), 0 of them not yet written to the target; it stopped the link of resume 1; room 1048576 in the replay buffer, a window of 786432 bytes
```

* `resume N`: the number of the resume, in the order of the handshakes of
  the far end (`Sessions`).
* `on NAME`: the caller's name of the link (`Accepted::by`,
  `far::serve_admitted_by`); pod-relay's node names the relay session.
  Absent when the caller gives none.
* `the client has X bytes of this side`: the client's received offset in
  its `PROOF`; `this side sends Y bytes again` from it.
* `this side has R bytes of the client (A in its ACCEPT)`: the far end's
  received offset when the resume took the session, and the offset that its
  `ACCEPT` gave the client. The client sends again from `A`, and its line
  "N bytes sent again" is its sent offset less `A`. `R` is more than `A`
  when the old link read on after the `ACCEPT`.
* `H of them not yet written to the target`: the bytes that wait for the
  target.
* What held the session: `no link carried the session`, `it stopped the
  first link`, or `it stopped the link of resume M`.
* `room R in the replay buffer, a window of W bytes`: what the reader of
  the target may send on the new link, once the resume took the session;
  `no window` where the road sets none.

A resume that does not take its session says `resume N on NAME did not take
it:` and why: `a newer link resumed the session (resume M); this resume gave
way`, `the session ended on its old link`, `the old link of the session did
not stop`, or the offsets that the far end no longer keeps.

The far end also sends one event of the kind `session.stall`
(`pump::STALL`, level `Info`) to the same sink when a wait of a link holds
for 20 s (`pump::STALL_AFTER`), once for each wait:

```text
session 0187db18: the reader of the target waits for room for 20 s; this side sent 5040486 bytes, the client acknowledged 4253952; the replay buffer keeps 786534 bytes, room 262042; a window of 786432 bytes; this side received 81920 bytes, 0 of them not yet written to the target
```

* `the reader of the target waits for room`: the replay buffer or the
  window is full, and no `ACK` came.
* `the reader of the target waits N s for the writer of the link`: the
  writer did not take the last batch.
* `the records sent again wait for room`: the bytes of a resume wait for
  the window.
* `the target sent no byte for N s, while it took B bytes of the client`:
  the reader of the target waits on the target. A target that took no byte
  in the wait gives no line.
* `the target took no byte for N s, while H bytes wait for it`: the writer
  of the target waits on the target, and the client's bytes stay held. An
  acknowledgement covers only the bytes written, so the client sees no
  acknowledgement of them.
* `this side received R bytes, H of them not yet written to the target`:
  the received offset, and the bytes held for the target.

The client says the same waits of its own link as `resume::Note::Stall`,
one note for each wait, with the words alone (`resume::run` gives each
note to its caller):

```text
the application took no byte for 20 s, while 31744 bytes wait for it; this side sent 0 bytes, the far end acknowledged 0; the replay buffer keeps 0 bytes, room 1048576; no window; this side received 32768 bytes, 31744 of them not yet written to the application
```

* `the application took no byte for N s, while H bytes wait for it`: the
  application of the client is slow, and the far end sees no
  acknowledgement of the bytes held. A link that lost the bytes gives no
  such note.
* `the reader of the application waits for room` and `the reader of the
  application waits N s for the writer of the link`: as at the far end.
* A quiet application of the client gives no note: a user who types
  nothing is not a wait.

## Parity

Against podssh `crates/podssh-relay` at `c5636c9`:

| Capability of podssh | Here |
| --- | --- |
| `session/`: records, offsets, secrets, handshakes, link, replay, pump, resume, move, spare, race, keep, budget, deadline, hearing, round trip, once, half close, sessions | [x] each module, with its tests |
| `session/handover/`, `keep/handover.rs` | [x] `handover`, `Keeper::hand_over`, `take_over`; `hand_over_with` is new |
| `session/replay.rs`: `CAPACITY_ENV` | podssh keeps the variable; `capacity` parses its value |
| `session/budget.rs`: `tell`, `say` (a process global) | [x] `Tell` of each `Keeper` |
| `udp/` | [x] `udp`; the resolver is the caller's |
| `answer.rs` | [x] `answer` |
| `transit/link.rs` | [x] `ws_link` |
| `tests/session_*.rs` (19 files), `tests/udp_framing.rs` | [x] the same names; the test of the handover with the channel is in `pod-e2e` |
| `tests/session_policy.rs`, `tests/session_relay_resume.rs` | `session_policy.rs` (the close table of the reverse road and the forward layer) is in `pod-relay`; `session_relay_resume.rs` runs the role and waits for `pod-relay-serve` |

Differences, with the choice:

* `Role` shows "a client", "a node", "a relay role" (podssh: "a podssh
  client", "a podssh node", "podssh serve").
* The refusal of the budget names the consumer's words (`Tell::change`);
  the default is "the resume deadline and the replay buffer of the node".
* The wire keeps `podssh-session` as its magic and in the labels of its
  keys: it is the name of the protocol, so that the ends of each consumer
  speak to each other.

## Adoption map

### podssh

| Old | New |
| --- | --- |
| `podssh-relay/src/session/` | `src/session.rs`: `pub use pod_session::*`, with podssh's `budget` (the sink of `node_flags.rs` and its words) and `handover` (podssh's own `Movable`, which the pipe of `e2e/hold` implements) |
| `budget::tell(..)`, `budget::say(..)` | the same functions of podssh's glue; each `Keeper::new` takes `.with_tell(session::budget::told())` |
| `Keeper::hand_over()` of a `DuplexStream` keeper | `keeper.hand_over_with(<A as session::handover::Movable>::move_out)` |
| `replay::CAPACITY_ENV` | podssh's constant `PODSSH_REPLAY_BUFFER` in `podssh-cli/src/layered.rs` |
| `podssh-relay/src/udp/` | `pub use pod_session::udp`; `flow::connect` and `flow::probe` take `&*podssh_ws::resolve::resolver()` |
| `podssh-relay/src/answer.rs` | `pub use pod_session::answer` |
| `podssh-relay/src/transit/link.rs` | `pub use pod_session::ws_link::*` |
| the tests `session_*.rs` and `udp_framing.rs` but `session_policy.rs` and `session_relay_resume.rs` | `tests/` here; `session_handover.rs` keeps the test with the channel |
| the plants `t151-*`, `t152-*`, `t154-*`, `t155-*`, `t168-*`, `t435-*`, `t586-*`, `t612-*`, `t632-*`, `t633-*`, `t668-replay-dropped` | `scripts/plants/session-*` here |
| the citations of the record of the removed files | `PodUtils/podssh:PATH`; each done entry whose Prove names a moved test target has a `## Correction` that names it |
| `podssh-relay/Cargo.toml` | `pod-session` (tag `v0.15.0`) |

`adoption/podssh/pod-session.patch` (at podssh `9975fe92`, after its
take of `pod-quic`) is the hand-off; it applies after the patch of
`pod-wormhole` (`pod-session.needs`).

### podnet

podnet has no resumable layer now (PodUtils/podnet T-086 takes it). No
file of podnet is replaced, and no file of podnet is frozen. The take adds
`pod-session` (and later `pod-e2e`) under its relay road: a session over
`ws_relay.rs`, `ws_link::Link` over a `pod_ws::RelaySession`, the variables
of the layer as rows of podnet's `src/manual/facts.rs`, and the budget's
lines through `Keeper::with_tell` to podnet's events.

## Tests

`cargo test -p pod-session`: the unit tests of each module, `tests/shell_record.rs` (the round trip of a record, its bounds, its refusals, and three records read again by a new process), the 20 test
files of podssh on duplex pipes and the loopback (a stand-in relay,
targets on `127.0.0.1:0`, the paused clock of tokio for the heartbeat and
the deadlines), and `tests/session_budget.rs` (what a closing session and
a closed one hold of the budget), `tests/session_budget_dial.rs` (the place
of a session while its target is dialed), `tests/session_resume_again.rs` and
`tests/session_resume_twice.rs` (the cases of PodUtils/podssh#283: a first
new link that ends before the greeting, then a resume about 1.1 s later,
with the old link ended or still alive at the far end; a spare beside a
stopped relay host, then a reset of each open link and a second resume at
once; bytes both ways, whole, and the far end's line of each resume),
`tests/session_heartbeat.rs` (with a far end whose own `PING`s come, but
which answers none of this side's), and `tests/session_spare_backoff.rs` (a
spare on a road that answers the handshake at once and holds each other
byte for 5 s or 13 s: the wait of the next spare doubles until a link
carries the bytes). `tests/session_pace.rs` and `tests/session_paced.rs` hold the window that
follows the path, over simulated paths and in the pump. The plants of podssh's layer are
`scripts/plants/session-*` (group `session`). The fuzz targets `session_record`, `session_handover` and
`udp_frame` read the records, the state of a handover and the UDP framing.

## Sources

`SOURCES` lists each imported file with its blob.
